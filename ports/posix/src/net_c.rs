//! Thread-safe POSIX sockets (`AF_INET` TCP/UDP over `SLOT_NETWORK` `idl/socket.wit`, `AF_UNIX` `socketpair` with
//! `SOL_SOCKET`/`SCM_RIGHTS` FD passing, and cross-process `CrossIpc` sockets), `getaddrinfo`/`freeaddrinfo`, `poll`
//! and `select` (`650-DEV-0002`, `650-DEV-0018`).

use alloc::collections::VecDeque;
use alloc::format;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_uint, c_void};
use core::ptr;
use mind::abi::{CAP_KIND_ENDPOINT, SLOT_NETWORK};
use mind::idl::socket;
use mind::ipc::Endpoint;
use crate::errno_c::{
    fail, fail_i32, set_errno, EACCES, EADDRINUSE, EAFNOSUPPORT, EAGAIN, EBADF, ECONNREFUSED, ECONNRESET, EFAULT,
    EINPROGRESS, EINVAL, EISCONN, EMSGSIZE, ENETUNREACH, ENOBUFS, ENOPROTOOPT, ENOTCONN, ENOTSOCK, ENOTSUP, EPIPE,
    EPROTONOSUPPORT, ETIMEDOUT,
};
use crate::fd::{
    clone_entry_bump_refs, clone_fd_entry, clone_fd_kind, close, drop_fd_entry, install_fd_entry, pipe_channel_read,
    pipe_channel_write, DescKind, FdEntry, Iovec, NetSocketState, PipeChannel, SockProto, MAX_FDS, O_CLOEXEC,
    O_NONBLOCK, O_RDWR,
};
use crate::stdlib_c::{free, malloc};
use crate::string_c::{c_str_slice, strdup};
use crate::sync_lock::PosixMutex;
use crate::time_c::Timeval;

pub const AF_UNSPEC: c_int = 0;
pub const AF_UNIX: c_int = 1;
pub const AF_INET: c_int = 2;

pub const SOCK_STREAM: c_int = 1;
pub const SOCK_DGRAM: c_int = 2;
pub const SOCK_NONBLOCK: c_int = 0o4000;
pub const SOCK_CLOEXEC: c_int = 0o2000000;

pub const IPPROTO_IP: c_int = 0;
pub const IPPROTO_TCP: c_int = 6;
pub const IPPROTO_UDP: c_int = 17;

pub const SOL_SOCKET: c_int = 1;
pub const SO_REUSEADDR: c_int = 2;
pub const SO_ERROR: c_int = 4;
pub const SO_SNDBUF: c_int = 7;
pub const SO_RCVBUF: c_int = 8;
pub const SO_RCVTIMEO: c_int = 20;
pub const SO_SNDTIMEO: c_int = 21;
pub const TCP_NODELAY: c_int = 1;

pub const SCM_RIGHTS: c_int = 0x01;

pub const MSG_PEEK: c_int = 0x02;
pub const MSG_CTRUNC: c_int = 0x08;
pub const MSG_DONTWAIT: c_int = 0x40;
pub const MSG_NOSIGNAL: c_int = 0x4000;
pub const MSG_CMSG_CLOEXEC: c_int = 0x4000_0000;

pub const SHUT_RD: c_int = 0;
pub const SHUT_WR: c_int = 1;
pub const SHUT_RDWR: c_int = 2;

pub const POLLIN: i16 = 0x0001;
pub const POLLPRI: i16 = 0x0002;
pub const POLLOUT: i16 = 0x0004;
pub const POLLERR: i16 = 0x0008;
pub const POLLHUP: i16 = 0x0010;
pub const POLLNVAL: i16 = 0x0020;

pub const EAI_BADFLAGS: c_int = -1;
pub const EAI_NONAME: c_int = -2;
pub const EAI_AGAIN: c_int = -3;
pub const EAI_FAIL: c_int = -4;
pub const EAI_FAMILY: c_int = -6;
pub const EAI_SOCKTYPE: c_int = -7;
pub const EAI_SERVICE: c_int = -8;
pub const EAI_MEMORY: c_int = -10;

pub type SocklenT = u32;
pub type SaFamilyT = u16;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct InAddr {
    pub s_addr: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SockaddrIn {
    pub sin_family: SaFamilyT,
    pub sin_port: u16,
    pub sin_addr: InAddr,
    pub sin_zero: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Sockaddr {
    pub sa_family: SaFamilyT,
    pub sa_data: [c_char; 14],
}

#[repr(C)]
pub struct Addrinfo {
    pub ai_flags: c_int,
    pub ai_family: c_int,
    pub ai_socktype: c_int,
    pub ai_protocol: c_int,
    pub ai_addrlen: SocklenT,
    pub ai_addr: *mut Sockaddr,
    pub ai_canonname: *mut c_char,
    pub ai_next: *mut Addrinfo,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pollfd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FdSet {
    pub bits: [u64; 4],
}

#[repr(C)]
pub struct Msghdr {
    pub msg_name: *mut c_void,
    pub msg_namelen: SocklenT,
    pub msg_iov: *mut Iovec,
    pub msg_iovlen: usize,
    pub msg_control: *mut c_void,
    pub msg_controllen: usize,
    pub msg_flags: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Cmsghdr {
    pub cmsg_len: usize,
    pub cmsg_level: c_int,
    pub cmsg_type: c_int,
}

#[inline]
const fn cmsg_align(len: usize) -> usize {
    (len + core::mem::size_of::<usize>() - 1) & !(core::mem::size_of::<usize>() - 1)
}

#[inline]
const fn cmsg_len(data_len: usize) -> usize {
    cmsg_align(core::mem::size_of::<Cmsghdr>()) + data_len
}

#[inline]
const fn cmsg_space(data_len: usize) -> usize {
    cmsg_align(core::mem::size_of::<Cmsghdr>()) + cmsg_align(data_len)
}

const STACK: Endpoint = Endpoint(SLOT_NETWORK);

fn map_sock_err(e: socket::Error) -> c_int {
    match e {
        socket::Error::NoNetwork | socket::Error::Unreachable => ENETUNREACH,
        socket::Error::NoSocket => ENOTSOCK,
        socket::Error::Closed => ECONNRESET,
        socket::Error::Again => EAGAIN,
        socket::Error::Refused => ECONNREFUSED,
        socket::Error::Timeout => ETIMEDOUT,
        socket::Error::Invalid => EINVAL,
        socket::Error::Limit => ENOBUFS,
        socket::Error::NotFound => EADDRINUSE,
        socket::Error::Denied => EACCES,
    }
}

fn has_net_grant() -> bool {
    mind::dev::cap_info(SLOT_NETWORK).0 == CAP_KIND_ENDPOINT
}

fn get_sock(fd: c_int) -> Result<Arc<PosixMutex<NetSocketState>>, c_int> {
    match clone_fd_kind(fd) {
        Some(DescKind::Socket(s)) => Ok(s),
        Some(_) => Err(ENOTSOCK),
        None => Err(EBADF),
    }
}

unsafe fn parse_sockaddr_in(addr: *const Sockaddr, addrlen: SocklenT) -> Result<(u32, u16), c_int> {
    if addr.is_null() {
        return Err(EFAULT);
    }
    if (addrlen as usize) < core::mem::size_of::<SockaddrIn>() {
        return Err(EINVAL);
    }
    let sin = &*(addr as *const SockaddrIn);
    if c_int::from(sin.sin_family) != AF_INET {
        return Err(EAFNOSUPPORT);
    }
    Ok((u32::from_be(sin.sin_addr.s_addr), u16::from_be(sin.sin_port)))
}

unsafe fn write_sockaddr_in(ip_host: u32, port_host: u16, addr: *mut Sockaddr, addrlen: *mut SocklenT) {
    if addr.is_null() || addrlen.is_null() {
        return;
    }
    let sin = SockaddrIn {
        sin_family: AF_INET as SaFamilyT,
        sin_port: port_host.to_be(),
        sin_addr: InAddr { s_addr: ip_host.to_be() },
        sin_zero: [0; 8],
    };
    let avail = (*addrlen as usize).min(core::mem::size_of::<SockaddrIn>());
    ptr::copy_nonoverlapping(&sin as *const SockaddrIn as *const u8, addr as *mut u8, avail);
    *addrlen = core::mem::size_of::<SockaddrIn>() as SocklenT;
}

#[no_mangle]
pub extern "C" fn htons(hostshort: u16) -> u16 {
    hostshort.to_be()
}

#[no_mangle]
pub extern "C" fn ntohs(netshort: u16) -> u16 {
    u16::from_be(netshort)
}

#[no_mangle]
pub extern "C" fn htonl(hostlong: u32) -> u32 {
    hostlong.to_be()
}

#[no_mangle]
pub extern "C" fn ntohl(netlong: u32) -> u32 {
    u32::from_be(netlong)
}

pub fn parse_ipv4(text: &str) -> Option<u32> {
    let mut octets = [0u8; 4];
    let mut parts = text.split('.');
    for slot in &mut octets {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(octets))
}

#[no_mangle]
pub unsafe extern "C" fn inet_pton(af: c_int, src: *const c_char, dst: *mut c_void) -> c_int {
    if af != AF_INET {
        return fail_i32(EAFNOSUPPORT);
    }
    if src.is_null() || dst.is_null() {
        return fail_i32(EFAULT);
    }
    let Some(s) = c_str_slice(src) else {
        return 0;
    };
    match parse_ipv4(s) {
        Some(host_u32) => {
            *(dst as *mut u32) = host_u32.to_be();
            1
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn inet_ntop(af: c_int, src: *const c_void, dst: *mut c_char, size: SocklenT) -> *const c_char {
    if af != AF_INET {
        set_errno(EAFNOSUPPORT);
        return ptr::null();
    }
    if src.is_null() || dst.is_null() {
        set_errno(EFAULT);
        return ptr::null();
    }
    let bytes = u32::from_be(*(src as *const u32)).to_be_bytes();
    let text = format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]);
    if (size as usize) < text.len() + 1 {
        set_errno(ENOSPC_OR_RANGE);
        return ptr::null();
    }
    ptr::copy_nonoverlapping(text.as_ptr() as *const c_char, dst, text.len());
    *dst.add(text.len()) = 0;
    dst
}
const ENOSPC_OR_RANGE: c_int = 28;

#[no_mangle]
pub extern "C" fn socket(domain: c_int, sock_type: c_int, protocol: c_int) -> c_int {
    if domain != AF_INET {
        return fail_i32(EAFNOSUPPORT);
    }
    let base_type = sock_type & !(SOCK_NONBLOCK | SOCK_CLOEXEC);
    let proto = match (base_type, protocol) {
        (SOCK_STREAM, 0 | IPPROTO_TCP) => SockProto::Tcp,
        (SOCK_DGRAM, 0 | IPPROTO_UDP) => SockProto::Udp,
        (SOCK_STREAM | SOCK_DGRAM, _) => return fail_i32(EPROTONOSUPPORT),
        _ => return fail_i32(EINVAL),
    };
    let cloexec = (sock_type & SOCK_CLOEXEC) != 0 || (sock_type & O_CLOEXEC) != 0;
    let mut flags = O_RDWR;
    if (sock_type & SOCK_NONBLOCK) != 0 || (sock_type & O_NONBLOCK) != 0 {
        flags |= O_NONBLOCK;
    }
    let state = NetSocketState {
        proto,
        handle: None,
        flags,
        local_port: 0,
        peer: None,
        listening: false,
        connecting: false,
        eof: false,
        rx_buf: VecDeque::new(),
        udp_queue: VecDeque::new(),
        recv_timeout_ms: None,
    };
    match install_fd_entry(3, FdEntry { kind: DescKind::Socket(Arc::new(PosixMutex::new(state))), cloexec }) {
        Ok(fd) => fd,
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn bind(sockfd: c_int, addr: *const Sockaddr, addrlen: SocklenT) -> c_int {
    let sock_arc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let (_ip, port) = match parse_sockaddr_in(addr, addrlen) {
        Ok(v) => v,
        Err(e) => return fail_i32(e),
    };
    let mut s = sock_arc.lock();
    if s.proto == SockProto::Udp && s.handle.is_none() {
        if !has_net_grant() {
            return fail_i32(EACCES);
        }
        match socket::udp_open(STACK, port) {
            Ok(Ok(h)) => s.handle = Some(h),
            Ok(Err(e)) => return fail_i32(map_sock_err(e)),
            Err(_) => return fail_i32(ENETUNREACH),
        }
    }
    s.local_port = port;
    0
}

#[no_mangle]
pub extern "C" fn listen(sockfd: c_int, backlog: c_int) -> c_int {
    let sock_arc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    if !has_net_grant() {
        return fail_i32(EACCES);
    }
    let mut s = sock_arc.lock();
    if s.proto != SockProto::Tcp || s.local_port == 0 {
        return fail_i32(EINVAL);
    }
    let bl = backlog.clamp(1, 16) as u8;
    match socket::tcp_listen(STACK, s.local_port, bl) {
        Ok(Ok(h)) => {
            s.handle = Some(h);
            s.listening = true;
            0
        }
        Ok(Err(e)) => fail_i32(map_sock_err(e)),
        Err(_) => fail_i32(ENETUNREACH),
    }
}

#[no_mangle]
pub unsafe extern "C" fn accept4(sockfd: c_int, addr: *mut Sockaddr, addrlen: *mut SocklenT, flags: c_int) -> c_int {
    let sock_arc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let (listener, nonblock) = {
        let s = sock_arc.lock();
        if !s.listening {
            return fail_i32(EINVAL);
        }
        let Some(h) = s.handle else {
            return fail_i32(EINVAL);
        };
        (h, (s.flags & O_NONBLOCK) != 0)
    };
    loop {
        match socket::tcp_accept(STACK, listener) {
            Ok(Ok(acc)) => {
                write_sockaddr_in(acc.address, acc.port, addr, addrlen);
                let mut cflags = O_RDWR;
                if (flags & SOCK_NONBLOCK) != 0 || (flags & O_NONBLOCK) != 0 {
                    cflags |= O_NONBLOCK;
                }
                let cloexec = (flags & SOCK_CLOEXEC) != 0 || (flags & O_CLOEXEC) != 0;
                let child = NetSocketState {
                    proto: SockProto::Tcp,
                    handle: Some(acc.socket),
                    flags: cflags,
                    local_port: 0,
                    peer: Some((acc.address, acc.port)),
                    listening: false,
                    connecting: false,
                    eof: false,
                    rx_buf: VecDeque::new(),
                    udp_queue: VecDeque::new(),
                    recv_timeout_ms: None,
                };
                return match install_fd_entry(
                    3,
                    FdEntry { kind: DescKind::Socket(Arc::new(PosixMutex::new(child))), cloexec },
                ) {
                    Ok(fd) => fd,
                    Err(e) => {
                        let _ = socket::close(STACK, acc.socket);
                        fail_i32(e)
                    }
                };
            }
            Ok(Err(socket::Error::Again)) if nonblock => return fail_i32(EAGAIN),
            Ok(Err(socket::Error::Again)) => {
                mind::time::sleep(5);
            }
            Ok(Err(e)) => return fail_i32(map_sock_err(e)),
            Err(_) => return fail_i32(ENETUNREACH),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn accept(sockfd: c_int, addr: *mut Sockaddr, addrlen: *mut SocklenT) -> c_int {
    accept4(sockfd, addr, addrlen, 0)
}

#[no_mangle]
pub unsafe extern "C" fn connect(sockfd: c_int, addr: *const Sockaddr, addrlen: SocklenT) -> c_int {
    let sock_arc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let (ip, port) = match parse_sockaddr_in(addr, addrlen) {
        Ok(v) => v,
        Err(e) => return fail_i32(e),
    };
    if !has_net_grant() {
        return fail_i32(EACCES);
    }
    let mut s = sock_arc.lock();
    match s.proto {
        SockProto::Udp => {
            if s.handle.is_none() {
                match socket::udp_open(STACK, s.local_port) {
                    Ok(Ok(h)) => s.handle = Some(h),
                    Ok(Err(e)) => return fail_i32(map_sock_err(e)),
                    Err(_) => return fail_i32(ENETUNREACH),
                }
            }
            s.peer = Some((ip, port));
            0
        }
        SockProto::Tcp => {
            if s.peer.is_some() && !s.connecting {
                return fail_i32(EISCONN);
            }
            if (s.flags & O_NONBLOCK) != 0 {
                match socket::tcp_open(STACK, ip, port) {
                    Ok(Ok(h)) => {
                        s.handle = Some(h);
                        s.peer = Some((ip, port));
                        s.connecting = true;
                        fail_i32(EINPROGRESS)
                    }
                    Ok(Err(e)) => fail_i32(map_sock_err(e)),
                    Err(_) => fail_i32(ENETUNREACH),
                }
            } else {
                let wait_ms = s.recv_timeout_ms.unwrap_or(10_000);
                match socket::tcp_connect(STACK, ip, port, wait_ms) {
                    Ok(Ok(h)) => {
                        s.handle = Some(h);
                        s.peer = Some((ip, port));
                        s.connecting = false;
                        0
                    }
                    Ok(Err(e)) => fail_i32(map_sock_err(e)),
                    Err(_) => fail_i32(ENETUNREACH),
                }
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sendto(
    sockfd: c_int,
    buf: *const c_void,
    len: usize,
    flags: c_int,
    dest_addr: *const Sockaddr,
    addrlen: SocklenT,
) -> isize {
    if buf.is_null() && len > 0 {
        return fail(EFAULT);
    }
    let _ = flags & MSG_NOSIGNAL;
    match clone_fd_kind(sockfd) {
        Some(DescKind::UnixPair { tx, flags: fd_flags, .. }) => {
            let src = if len == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, len) };
            let nb = (flags & MSG_DONTWAIT) != 0 || (fd_flags & O_NONBLOCK) != 0;
            return match pipe_channel_write(&tx, src, nb) {
                Ok(n) => n as isize,
                Err(e) => fail(e),
            };
        }
        Some(DescKind::CrossIpc(end)) => {
            let src = if len == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, len) };
            let nb = (flags & MSG_DONTWAIT) != 0 || end.is_nonblocking();
            return match end.write_bytes(src, nb) {
                Ok(n) => n as isize,
                Err(e) => fail(e),
            };
        }
        Some(DescKind::Socket(sock_arc)) => {
            let data = if len == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, len) };
            let (proto, nonblock) = {
                let s = sock_arc.lock();
                (s.proto, (flags & MSG_DONTWAIT) != 0 || (s.flags & O_NONBLOCK) != 0)
            };
            match proto {
                SockProto::Tcp => {
                    let h = {
                        let mut s = sock_arc.lock();
                        let Some(h) = s.handle else {
                            return fail(ENOTCONN);
                        };
                        if s.connecting {
                            match socket::tcp_opened(STACK, h) {
                                Ok(Ok(())) => s.connecting = false,
                                Ok(Err(socket::Error::Again)) => return fail(EAGAIN),
                                Ok(Err(e)) => return fail(map_sock_err(e)),
                                Err(_) => return fail(ENETUNREACH),
                            }
                        }
                        h
                    };
                    if data.is_empty() {
                        return 0;
                    }
                    let chunk = data.len().min(4096);
                    loop {
                        match socket::tcp_send(STACK, h, &data[..chunk]) {
                            Ok(Ok(0)) | Ok(Err(socket::Error::Again)) if nonblock => return fail(EAGAIN),
                            Ok(Ok(0)) | Ok(Err(socket::Error::Again)) => {
                                mind::time::sleep(2);
                            }
                            Ok(Ok(n)) => return n as isize,
                            Ok(Err(e)) => return fail(map_sock_err(e)),
                            Err(_) => return fail(ENETUNREACH),
                        }
                    }
                }
                SockProto::Udp => {
                    if data.len() > 1472 {
                        return fail(EMSGSIZE);
                    }
                    let target = if !dest_addr.is_null() {
                        match parse_sockaddr_in(dest_addr, addrlen) {
                            Ok(t) => t,
                            Err(e) => return fail(e),
                        }
                    } else {
                        match sock_arc.lock().peer {
                            Some(p) => p,
                            None => return fail(ENOTCONN),
                        }
                    };
                    let mut s = sock_arc.lock();
                    if s.handle.is_none() {
                        match socket::udp_open(STACK, s.local_port) {
                            Ok(Ok(h)) => s.handle = Some(h),
                            Ok(Err(e)) => return fail(map_sock_err(e)),
                            Err(_) => return fail(ENETUNREACH),
                        }
                    }
                    let h = s.handle.unwrap();
                    match socket::udp_send(STACK, h, target.0, target.1, data) {
                        Ok(Ok(())) => data.len() as isize,
                        Ok(Err(e)) => fail(map_sock_err(e)),
                        Err(_) => fail(ENETUNREACH),
                    }
                }
            }
        }
        Some(_) => fail(ENOTSOCK),
        None => fail(EBADF),
    }
}

#[no_mangle]
pub unsafe extern "C" fn send(sockfd: c_int, buf: *const c_void, len: usize, flags: c_int) -> isize {
    sendto(sockfd, buf, len, flags, ptr::null(), 0)
}

#[no_mangle]
pub unsafe extern "C" fn recvfrom(
    sockfd: c_int,
    buf: *mut c_void,
    len: usize,
    flags: c_int,
    src_addr: *mut Sockaddr,
    addrlen: *mut SocklenT,
) -> isize {
    if buf.is_null() && len > 0 {
        return fail(EFAULT);
    }
    match clone_fd_kind(sockfd) {
        Some(DescKind::UnixPair { rx, flags: fd_flags, .. }) => {
            let dst = if len == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, len) };
            let nb = (flags & MSG_DONTWAIT) != 0 || (fd_flags & O_NONBLOCK) != 0;
            return match pipe_channel_read(&rx, dst, nb) {
                Ok(n) => n as isize,
                Err(e) => fail(e),
            };
        }
        Some(DescKind::CrossIpc(end)) => {
            let dst = if len == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, len) };
            let nb = (flags & MSG_DONTWAIT) != 0 || end.is_nonblocking();
            return match end.read_bytes(dst, nb) {
                Ok(n) => n as isize,
                Err(e) => fail(e),
            };
        }
        Some(DescKind::Socket(sock_arc)) => {
            let dst = if len == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, len) };
            let peek = (flags & MSG_PEEK) != 0;
            let (proto, nonblock, timeout_ms) = {
                let s = sock_arc.lock();
                (s.proto, (flags & MSG_DONTWAIT) != 0 || (s.flags & O_NONBLOCK) != 0, s.recv_timeout_ms)
            };
            let start_ms = mind::time::uptime_ms();

            match proto {
                SockProto::Tcp => loop {
                    {
                        let mut s = sock_arc.lock();
                        if !s.rx_buf.is_empty() {
                            let take = dst.len().min(s.rx_buf.len());
                            for (i, slot) in dst.iter_mut().take(take).enumerate() {
                                *slot = if peek { s.rx_buf[i] } else { s.rx_buf.pop_front().unwrap() };
                            }
                            if let Some((ip, port)) = s.peer {
                                write_sockaddr_in(ip, port, src_addr, addrlen);
                            }
                            return take as isize;
                        }
                        if s.eof {
                            return 0;
                        }
                        let Some(h) = s.handle else {
                            return fail(ENOTCONN);
                        };
                        if s.connecting {
                            match socket::tcp_opened(STACK, h) {
                                Ok(Ok(())) => s.connecting = false,
                                Ok(Err(socket::Error::Again)) if nonblock => return fail(EAGAIN),
                                Ok(Err(socket::Error::Again)) => {}
                                Ok(Err(e)) => return fail(map_sock_err(e)),
                                Err(_) => return fail(ENETUNREACH),
                            }
                        }
                        if !s.connecting {
                            let mut chunk = [0u8; 4096];
                            let ask = dst.len().clamp(1, 4096) as u32;
                            match socket::tcp_receive(STACK, h, ask, &mut chunk[..ask as usize]) {
                                Ok(Ok(n)) if n > 0 => {
                                    if peek {
                                        s.rx_buf.extend(&chunk[..n]);
                                        let take = dst.len().min(n);
                                        dst[..take].copy_from_slice(&chunk[..take]);
                                        return take as isize;
                                    } else {
                                        let take = dst.len().min(n);
                                        dst[..take].copy_from_slice(&chunk[..take]);
                                        if n > take {
                                            s.rx_buf.extend(&chunk[take..n]);
                                        }
                                        if let Some((ip, port)) = s.peer {
                                            write_sockaddr_in(ip, port, src_addr, addrlen);
                                        }
                                        return take as isize;
                                    }
                                }
                                Ok(Ok(_)) | Ok(Err(socket::Error::Again)) => {
                                    if nonblock {
                                        return fail(EAGAIN);
                                    }
                                }
                                Ok(Err(socket::Error::Closed)) => {
                                    s.eof = true;
                                    return 0;
                                }
                                Ok(Err(e)) => return fail(map_sock_err(e)),
                                Err(_) => return fail(ENETUNREACH),
                            }
                        }
                    }
                    if let Some(t_ms) = timeout_ms {
                        if mind::time::uptime_ms().saturating_sub(start_ms) >= (t_ms as usize) {
                            return fail(EAGAIN);
                        }
                    }
                    mind::time::sleep(2);
                },
                SockProto::Udp => loop {
                    {
                        let mut s = sock_arc.lock();
                        if let Some((ip, port, dgram)) = if peek {
                            s.udp_queue.front().cloned()
                        } else {
                            s.udp_queue.pop_front()
                        } {
                            write_sockaddr_in(ip, port, src_addr, addrlen);
                            let take = dst.len().min(dgram.len());
                            dst[..take].copy_from_slice(&dgram[..take]);
                            return take as isize;
                        }
                        let Some(h) = s.handle else {
                            return fail(ENOTCONN);
                        };
                        match socket::udp_receive(STACK, h) {
                            Ok(Ok(dg)) => {
                                let slice = dg.data.as_slice();
                                write_sockaddr_in(dg.address, dg.port, src_addr, addrlen);
                                let take = dst.len().min(slice.len());
                                dst[..take].copy_from_slice(&slice[..take]);
                                if peek {
                                    s.udp_queue.push_back((dg.address, dg.port, Vec::from(slice)));
                                }
                                return take as isize;
                            }
                            Ok(Err(socket::Error::Again)) if nonblock => return fail(EAGAIN),
                            Ok(Err(socket::Error::Again)) => {}
                            Ok(Err(e)) => return fail(map_sock_err(e)),
                            Err(_) => return fail(ENETUNREACH),
                        }
                    }
                    if let Some(t_ms) = timeout_ms {
                        if mind::time::uptime_ms().saturating_sub(start_ms) >= (t_ms as usize) {
                            return fail(EAGAIN);
                        }
                    }
                    mind::time::sleep(2);
                },
            }
        }
        Some(_) => fail(ENOTSOCK),
        None => fail(EBADF),
    }
}

#[no_mangle]
pub unsafe extern "C" fn recv(sockfd: c_int, buf: *mut c_void, len: usize, flags: c_int) -> isize {
    recvfrom(sockfd, buf, len, flags, ptr::null_mut(), ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn socketpair(domain: c_int, ty: c_int, protocol: c_int, sv: *mut c_int) -> c_int {
    if sv.is_null() {
        return fail_i32(EFAULT);
    }
    if domain != AF_UNIX {
        return fail_i32(EAFNOSUPPORT);
    }
    if protocol != 0 {
        return fail_i32(EPROTONOSUPPORT);
    }
    let base_ty = ty & !(SOCK_NONBLOCK | SOCK_CLOEXEC);
    if base_ty != SOCK_STREAM && base_ty != SOCK_DGRAM {
        return fail_i32(EINVAL);
    }
    let cloexec = (ty & SOCK_CLOEXEC) != 0;
    let fl = O_RDWR | if (ty & SOCK_NONBLOCK) != 0 { O_NONBLOCK } else { 0 };
    let ab = Arc::new(PipeChannel::new());
    let ba = Arc::new(PipeChannel::new());
    let fd0 = match install_fd_entry(
        3,
        FdEntry {
            kind: DescKind::UnixPair { rx: Arc::clone(&ba), tx: Arc::clone(&ab), flags: fl },
            cloexec,
        },
    ) {
        Ok(fd) => fd,
        Err(e) => return fail_i32(e),
    };
    let fd1 = match install_fd_entry(
        3,
        FdEntry {
            kind: DescKind::UnixPair { rx: ab, tx: ba, flags: fl },
            cloexec,
        },
    ) {
        Ok(fd) => fd,
        Err(e) => {
            let _ = close(fd0);
            return fail_i32(e);
        }
    };
    *sv.add(0) = fd0;
    *sv.add(1) = fd1;
    0
}

unsafe fn parse_scm_rights(control: *const c_void, controllen: usize) -> Result<Vec<c_int>, c_int> {
    if control.is_null() || controllen == 0 {
        return Ok(Vec::new());
    }
    let hdr_sz = core::mem::size_of::<Cmsghdr>();
    if controllen < hdr_sz {
        return Err(EINVAL);
    }
    let base = control as *const u8;
    let mut off = 0usize;
    let mut out = Vec::new();
    while off + hdr_sz <= controllen {
        let ch = ptr::read_unaligned(base.add(off) as *const Cmsghdr);
        if ch.cmsg_len < hdr_sz || off + ch.cmsg_len > controllen {
            return Err(EINVAL);
        }
        if ch.cmsg_level != SOL_SOCKET || ch.cmsg_type != SCM_RIGHTS {
            return Err(EINVAL);
        }
        let data_off = cmsg_align(hdr_sz);
        if ch.cmsg_len < data_off {
            return Err(EINVAL);
        }
        let payload_len = ch.cmsg_len - data_off;
        if payload_len % core::mem::size_of::<c_int>() != 0 {
            return Err(EINVAL);
        }
        let count = payload_len / core::mem::size_of::<c_int>();
        let fds_ptr = base.add(off + data_off) as *const c_int;
        for i in 0..count {
            out.push(ptr::read_unaligned(fds_ptr.add(i)));
        }
        let step = cmsg_align(ch.cmsg_len);
        if step == 0 {
            break;
        }
        off = off.saturating_add(step);
    }
    Ok(out)
}

unsafe fn write_scm_rights_cmsg(
    control_buf: *mut u8,
    control_cap: usize,
    fds: Vec<c_int>,
    out_controllen: &mut usize,
    out_flags: &mut c_int,
) {
    if fds.is_empty() {
        return;
    }
    let hdr_aligned = cmsg_align(core::mem::size_of::<Cmsghdr>());
    if control_buf.is_null() || control_cap < hdr_aligned + core::mem::size_of::<c_int>() {
        for fd in fds {
            let _ = close(fd);
        }
        *out_flags |= MSG_CTRUNC;
        return;
    }
    let max_fds = (control_cap - hdr_aligned) / core::mem::size_of::<c_int>();
    let fit = fds.len().min(max_fds);
    if fit < fds.len() {
        for &fd in &fds[fit..] {
            let _ = close(fd);
        }
        *out_flags |= MSG_CTRUNC;
    }
    let data_bytes = fit * core::mem::size_of::<c_int>();
    let hdr = Cmsghdr {
        cmsg_len: cmsg_len(data_bytes),
        cmsg_level: SOL_SOCKET,
        cmsg_type: SCM_RIGHTS,
    };
    ptr::write_unaligned(control_buf as *mut Cmsghdr, hdr);
    let data_ptr = control_buf.add(hdr_aligned) as *mut c_int;
    for (i, &fd) in fds[..fit].iter().enumerate() {
        ptr::write_unaligned(data_ptr.add(i), fd);
    }
    *out_controllen = cmsg_space(data_bytes).min(control_cap);
}

#[no_mangle]
pub unsafe extern "C" fn sendmsg(sockfd: c_int, msg: *const Msghdr, flags: c_int) -> isize {
    if msg.is_null() {
        return fail(EFAULT);
    }
    let m = &*msg;
    if m.msg_iov.is_null() && m.msg_iovlen > 0 {
        return fail(EFAULT);
    }
    let scm_fds = match parse_scm_rights(m.msg_control, m.msg_controllen) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };

    let kind = match clone_fd_kind(sockfd) {
        Some(k) => k,
        None => return fail(EBADF),
    };

    let mut prepared_unix_entries: Vec<FdEntry> = Vec::new();
    if !scm_fds.is_empty() {
        match &kind {
            DescKind::UnixPair { tx, .. } => {
                if tx.inner.lock().0.readers == 0 {
                    return fail(EPIPE);
                }
                let mut raw_entries = Vec::with_capacity(scm_fds.len());
                for &fd in &scm_fds {
                    let Some(e) = clone_fd_entry(fd) else {
                        return fail(EBADF);
                    };
                    raw_entries.push(e);
                }
                for e in &raw_entries {
                    prepared_unix_entries.push(clone_entry_bump_refs(e, false));
                }
            }
            DescKind::CrossIpc(_) => {}
            DescKind::Socket(_) => return fail(ENOTSUP),
            _ => return fail(ENOTSOCK),
        }
    }

    let mut total = 0isize;
    let mut had_nonempty_iov = false;
    for i in 0..m.msg_iovlen {
        let iov = &*m.msg_iov.add(i);
        if iov.iov_len == 0 {
            continue;
        }
        had_nonempty_iov = true;
        let n = sendto(
            sockfd,
            iov.iov_base,
            iov.iov_len,
            flags,
            m.msg_name as *const Sockaddr,
            m.msg_namelen,
        );
        if n < 0 {
            if total == 0 {
                for sub in prepared_unix_entries {
                    drop_fd_entry(sub);
                }
                return n;
            }
            break;
        }
        total += n;
        if (n as usize) < iov.iov_len {
            break;
        }
    }

    if !scm_fds.is_empty() {
        match kind {
            DescKind::UnixPair { tx, .. } => {
                tx.inner.lock().1.push_back(prepared_unix_entries);
                tx.notify_all();
                let _ = had_nonempty_iov;
            }
            DescKind::CrossIpc(end) => {
                if let Err(e) = end.send_scm_shm_fds(&scm_fds) {
                    return if total > 0 { total } else { fail(e) };
                }
            }
            _ => {}
        }
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn recvmsg(sockfd: c_int, msg: *mut Msghdr, flags: c_int) -> isize {
    if msg.is_null() {
        return fail(EFAULT);
    }
    let m = &mut *msg;
    let control_buf = m.msg_control as *mut u8;
    let control_cap = m.msg_controllen;
    m.msg_controllen = 0;
    m.msg_flags = 0;
    if m.msg_iov.is_null() && m.msg_iovlen > 0 {
        return fail(EFAULT);
    }
    let Some(kind) = clone_fd_kind(sockfd) else {
        return fail(EBADF);
    };

    let mut total = 0isize;
    let mut non_empty_iovs = 0usize;
    for i in 0..m.msg_iovlen {
        let iov = &*m.msg_iov.add(i);
        if iov.iov_len == 0 {
            continue;
        }
        non_empty_iovs += 1;
        let mut namelen = m.msg_namelen;
        let recv_flags = if total > 0 { flags | MSG_DONTWAIT } else { flags };
        let n = recvfrom(
            sockfd,
            iov.iov_base,
            iov.iov_len,
            recv_flags,
            m.msg_name as *mut Sockaddr,
            if m.msg_name.is_null() { ptr::null_mut() } else { &mut namelen },
        );
        if n < 0 {
            if total > 0 {
                break;
            }
            // If no bytes are ready yet on UnixPair/CrossIpc, check whether pure ancillary FDs are queued.
            let has_only_ancillary = match &kind {
                DescKind::UnixPair { rx, .. } => !rx.inner.lock().1.is_empty(),
                DescKind::CrossIpc(end) => end.has_pending_scm(),
                _ => false,
            };
            if !has_only_ancillary {
                return n;
            }
            break;
        }
        if !m.msg_name.is_null() {
            m.msg_namelen = namelen;
        }
        total += n;
        if (n as usize) < iov.iov_len {
            break;
        }
    }
    let _ = non_empty_iovs;

    let cloexec = (flags & MSG_CMSG_CLOEXEC) != 0;
    match kind {
        DescKind::UnixPair { rx, .. } => {
            let batch = rx.inner.lock().1.pop_front();
            if let Some(entries) = batch {
                let mut installed = Vec::with_capacity(entries.len());
                let mut hit_limit = false;
                for mut entry in entries {
                    entry.cloexec = cloexec;
                    if hit_limit {
                        drop_fd_entry(entry);
                        continue;
                    }
                    match install_fd_entry(3, entry) {
                        Ok(fd) => installed.push(fd),
                        Err(_) => {
                            hit_limit = true;
                            m.msg_flags |= MSG_CTRUNC;
                        }
                    }
                }
                write_scm_rights_cmsg(
                    control_buf,
                    control_cap,
                    installed,
                    &mut m.msg_controllen,
                    &mut m.msg_flags,
                );
            }
        }
        DescKind::CrossIpc(end) => {
            if end.has_pending_scm() {
                match end.recv_scm_shm_fds(cloexec) {
                    Ok(installed) => {
                        write_scm_rights_cmsg(
                            control_buf,
                            control_cap,
                            installed,
                            &mut m.msg_controllen,
                            &mut m.msg_flags,
                        );
                    }
                    Err(e) if total == 0 => return fail(e),
                    Err(_) => m.msg_flags |= MSG_CTRUNC,
                }
            }
        }
        _ => {}
    }

    total
}

#[no_mangle]
pub extern "C" fn shutdown(sockfd: c_int, how: c_int) -> c_int {
    if !matches!(how, SHUT_RD | SHUT_WR | SHUT_RDWR) {
        return fail_i32(EINVAL);
    }
    match clone_fd_kind(sockfd) {
        Some(DescKind::Socket(sock_arc)) => {
            let mut s = sock_arc.lock();
            if how == SHUT_RD || how == SHUT_RDWR {
                s.eof = true;
            }
            if how == SHUT_RDWR {
                if let Some(h) = s.handle.take() {
                    let _ = socket::close(STACK, h);
                }
            }
            0
        }
        Some(DescKind::UnixPair { rx, tx, .. }) => {
            if how == SHUT_RD || how == SHUT_RDWR {
                rx.inner.lock().0.writers = 0;
                rx.notify_all();
            }
            if how == SHUT_WR || how == SHUT_RDWR {
                tx.inner.lock().0.writers = 0;
                tx.notify_all();
            }
            0
        }
        Some(DescKind::CrossIpc(end)) => {
            end.shutdown(how);
            0
        }
        Some(_) => fail_i32(ENOTSOCK),
        None => fail_i32(EBADF),
    }
}

#[no_mangle]
pub unsafe extern "C" fn setsockopt(
    sockfd: c_int,
    level: c_int,
    optname: c_int,
    optval: *const c_void,
    optlen: SocklenT,
) -> c_int {
    if optval.is_null() {
        return fail_i32(EFAULT);
    }
    match clone_fd_kind(sockfd) {
        Some(DescKind::UnixPair { .. } | DescKind::CrossIpc(_)) => match (level, optname) {
            (SOL_SOCKET, SO_SNDBUF | SO_RCVBUF | SO_REUSEADDR | SO_SNDTIMEO | SO_RCVTIMEO) => 0,
            _ => fail_i32(ENOPROTOOPT),
        },
        Some(DescKind::Socket(sock_arc)) => match (level, optname) {
            (SOL_SOCKET, SO_REUSEADDR | SO_SNDTIMEO | SO_SNDBUF | SO_RCVBUF) | (IPPROTO_TCP, TCP_NODELAY) => 0,
            (SOL_SOCKET, SO_RCVTIMEO) => {
                if (optlen as usize) < core::mem::size_of::<Timeval>() {
                    return fail_i32(EINVAL);
                }
                let tv = &*(optval as *const Timeval);
                let ms = (tv.tv_sec.max(0) as u32)
                    .saturating_mul(1000)
                    .saturating_add((tv.tv_usec.max(0) / 1000) as u32);
                sock_arc.lock().recv_timeout_ms = if ms == 0 { None } else { Some(ms) };
                0
            }
            _ => fail_i32(ENOPROTOOPT),
        },
        Some(_) => fail_i32(ENOTSOCK),
        None => fail_i32(EBADF),
    }
}

#[no_mangle]
pub unsafe extern "C" fn getsockopt(
    sockfd: c_int,
    level: c_int,
    optname: c_int,
    optval: *mut c_void,
    optlen: *mut SocklenT,
) -> c_int {
    if optval.is_null() || optlen.is_null() {
        return fail_i32(EFAULT);
    }
    match clone_fd_kind(sockfd) {
        Some(DescKind::UnixPair { .. } | DescKind::CrossIpc(_)) => {
            if level == SOL_SOCKET && matches!(optname, SO_ERROR | SO_SNDBUF | SO_RCVBUF) {
                if (*optlen as usize) < core::mem::size_of::<c_int>() {
                    return fail_i32(EINVAL);
                }
                *(optval as *mut c_int) = if optname == SO_ERROR { 0 } else { 28 * 1024 };
                *optlen = core::mem::size_of::<c_int>() as SocklenT;
                return 0;
            }
            fail_i32(ENOPROTOOPT)
        }
        Some(DescKind::Socket(sock_arc)) => {
            if level == SOL_SOCKET && optname == SO_ERROR {
                if (*optlen as usize) < core::mem::size_of::<c_int>() {
                    return fail_i32(EINVAL);
                }
                let mut s = sock_arc.lock();
                let mut err = 0;
                if s.connecting {
                    if let Some(h) = s.handle {
                        match socket::tcp_opened(STACK, h) {
                            Ok(Ok(())) => s.connecting = false,
                            Ok(Err(socket::Error::Again)) => err = EINPROGRESS,
                            Ok(Err(e)) => {
                                s.connecting = false;
                                err = map_sock_err(e);
                            }
                            Err(_) => err = ENETUNREACH,
                        }
                    }
                }
                *(optval as *mut c_int) = err;
                *optlen = core::mem::size_of::<c_int>() as SocklenT;
                return 0;
            }
            if level == SOL_SOCKET && matches!(optname, SO_SNDBUF | SO_RCVBUF) {
                if (*optlen as usize) < core::mem::size_of::<c_int>() {
                    return fail_i32(EINVAL);
                }
                *(optval as *mut c_int) = 65536;
                *optlen = core::mem::size_of::<c_int>() as SocklenT;
                return 0;
            }
            fail_i32(ENOPROTOOPT)
        }
        Some(_) => fail_i32(ENOTSOCK),
        None => fail_i32(EBADF),
    }
}

#[no_mangle]
pub unsafe extern "C" fn getpeername(sockfd: c_int, addr: *mut Sockaddr, addrlen: *mut SocklenT) -> c_int {
    let sock_arc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let peer = sock_arc.lock().peer;
    match peer {
        Some((ip, port)) => {
            write_sockaddr_in(ip, port, addr, addrlen);
            0
        }
        None => fail_i32(ENOTCONN),
    }
}

#[no_mangle]
pub unsafe extern "C" fn getsockname(sockfd: c_int, addr: *mut Sockaddr, addrlen: *mut SocklenT) -> c_int {
    let sock_arc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let port = sock_arc.lock().local_port;
    write_sockaddr_in(0, port, addr, addrlen);
    0
}

#[no_mangle]
pub unsafe extern "C" fn getaddrinfo(
    node: *const c_char,
    service: *const c_char,
    hints: *const Addrinfo,
    res: *mut *mut Addrinfo,
) -> c_int {
    if res.is_null() {
        return EAI_FAIL;
    }
    *res = ptr::null_mut();
    if node.is_null() && service.is_null() {
        return EAI_NONAME;
    }

    let (mut socktype, mut proto) = (SOCK_STREAM, IPPROTO_TCP);
    if !hints.is_null() {
        let h = &*hints;
        if h.ai_family != AF_UNSPEC && h.ai_family != AF_INET {
            return EAI_FAMILY;
        }
        if h.ai_socktype == SOCK_DGRAM {
            socktype = SOCK_DGRAM;
            proto = IPPROTO_UDP;
        } else if h.ai_socktype != 0 && h.ai_socktype != SOCK_STREAM {
            return EAI_SOCKTYPE;
        }
    }

    let port: u16 = if service.is_null() {
        0
    } else {
        let Some(sv) = c_str_slice(service) else {
            return EAI_SERVICE;
        };
        match sv {
            "http" => 80,
            "https" => 443,
            _ => match sv.parse::<u16>() {
                Ok(p) => p,
                Err(_) => return EAI_SERVICE,
            },
        }
    };

    let host_ip: u32 = if node.is_null() {
        0
    } else {
        let Some(host_str) = c_str_slice(node) else {
            return EAI_NONAME;
        };
        if host_str.eq_ignore_ascii_case("localhost") {
            0x7F00_0001
        } else if let Some(ip) = parse_ipv4(host_str) {
            ip
        } else {
            if !has_net_grant() {
                return EAI_FAIL;
            }
            match socket::resolve(STACK, host_str, 0, 0, 5000) {
                Ok(Ok(ip)) => ip,
                Ok(Err(socket::Error::Timeout | socket::Error::Again)) => return EAI_AGAIN,
                Ok(Err(socket::Error::NotFound)) => return EAI_NONAME,
                _ => return EAI_FAIL,
            }
        }
    };

    let sin_ptr = malloc(core::mem::size_of::<SockaddrIn>()) as *mut SockaddrIn;
    if sin_ptr.is_null() {
        return EAI_MEMORY;
    }
    sin_ptr.write(SockaddrIn {
        sin_family: AF_INET as SaFamilyT,
        sin_port: port.to_be(),
        sin_addr: InAddr { s_addr: host_ip.to_be() },
        sin_zero: [0; 8],
    });

    let ai_ptr = malloc(core::mem::size_of::<Addrinfo>()) as *mut Addrinfo;
    if ai_ptr.is_null() {
        free(sin_ptr as *mut c_void);
        return EAI_MEMORY;
    }
    let canon = if !node.is_null() { strdup(node) } else { ptr::null_mut() };
    ai_ptr.write(Addrinfo {
        ai_flags: 0,
        ai_family: AF_INET,
        ai_socktype: socktype,
        ai_protocol: proto,
        ai_addrlen: core::mem::size_of::<SockaddrIn>() as SocklenT,
        ai_addr: sin_ptr as *mut Sockaddr,
        ai_canonname: canon,
        ai_next: ptr::null_mut(),
    });
    *res = ai_ptr;
    0
}

#[no_mangle]
pub unsafe extern "C" fn freeaddrinfo(mut res: *mut Addrinfo) {
    while !res.is_null() {
        let next = (*res).ai_next;
        if !(*res).ai_addr.is_null() {
            free((*res).ai_addr as *mut c_void);
        }
        if !(*res).ai_canonname.is_null() {
            free((*res).ai_canonname as *mut c_void);
        }
        free(res as *mut c_void);
        res = next;
    }
}

#[no_mangle]
pub extern "C" fn gai_strerror(errcode: c_int) -> *const c_char {
    let bytes: &'static [u8] = match errcode {
        0 => b"Success\0",
        EAI_BADFLAGS => b"Bad value for ai_flags\0",
        EAI_NONAME => b"Name or service not known\0",
        EAI_AGAIN => b"Temporary failure in name resolution\0",
        EAI_FAMILY => b"ai_family not supported\0",
        EAI_SOCKTYPE => b"ai_socktype not supported\0",
        EAI_SERVICE => b"Servname not supported\0",
        EAI_MEMORY => b"Memory allocation failure\0",
        _ => b"Non-recoverable failure in name resolution\0",
    };
    bytes.as_ptr() as *const c_char
}

fn poll_one_fd(fd: c_int, events: i16) -> i16 {
    if fd < 0 {
        return 0;
    }
    let Some(kind) = clone_fd_kind(fd) else {
        return POLLNVAL;
    };
    let mut rev: i16 = 0;
    match kind {
        DescKind::ConsoleOut => {
            if (events & POLLOUT) != 0 {
                rev |= POLLOUT;
            }
        }
        DescKind::ConsoleIn => {}
        DescKind::File(_) | DescKind::Dir(_) | DescKind::Shm(_) => {
            rev |= events & (POLLIN | POLLOUT);
        }
        DescKind::PipeRead { pipe, .. } => {
            let p = pipe.inner.lock();
            if (events & POLLIN) != 0 && (p.0.readable_bytes() > 0 || !p.1.is_empty()) {
                rev |= POLLIN;
            }
            if p.0.poll_hup() {
                rev |= POLLHUP;
                if (events & POLLIN) != 0 {
                    rev |= POLLIN;
                }
            }
        }
        DescKind::PipeWrite { pipe, .. } => {
            let p = pipe.inner.lock();
            if p.0.readers == 0 {
                rev |= POLLERR;
            } else if (events & POLLOUT) != 0 && p.0.poll_writable() {
                rev |= POLLOUT;
            }
        }
        DescKind::UnixPair { rx, tx, .. } => {
            {
                let r = rx.inner.lock();
                if (events & POLLIN) != 0 && (r.0.readable_bytes() > 0 || !r.1.is_empty()) {
                    rev |= POLLIN;
                }
                if r.0.poll_hup() {
                    rev |= POLLHUP;
                    if (events & POLLIN) != 0 {
                        rev |= POLLIN;
                    }
                }
            }
            let w = tx.inner.lock();
            if w.0.readers == 0 {
                rev |= POLLERR;
            } else if (events & POLLOUT) != 0 && w.0.poll_writable() {
                rev |= POLLOUT;
            }
        }
        DescKind::CrossIpc(end) => {
            rev |= end.poll_events(events);
        }
        DescKind::Socket(sock) => {
            let mut s = sock.lock();
            match s.proto {
                SockProto::Tcp => {
                    if !s.listening {
                        if let Some(h) = s.handle {
                            if s.connecting {
                                match socket::tcp_opened(STACK, h) {
                                    Ok(Ok(())) => {
                                        s.connecting = false;
                                        if (events & POLLOUT) != 0 {
                                            rev |= POLLOUT;
                                        }
                                    }
                                    Ok(Err(socket::Error::Again)) => {}
                                    _ => rev |= POLLERR | POLLHUP,
                                }
                            } else {
                                if (events & POLLOUT) != 0 && !s.eof {
                                    rev |= POLLOUT;
                                }
                                if (events & POLLIN) != 0 {
                                    if !s.rx_buf.is_empty() || s.eof {
                                        rev |= POLLIN;
                                        if s.eof {
                                            rev |= POLLHUP;
                                        }
                                    } else {
                                        let mut probe = [0u8; 2048];
                                        match socket::tcp_receive(STACK, h, 2048, &mut probe) {
                                            Ok(Ok(n)) if n > 0 => {
                                                s.rx_buf.extend(&probe[..n]);
                                                rev |= POLLIN;
                                            }
                                            Ok(Err(socket::Error::Closed)) => {
                                                s.eof = true;
                                                rev |= POLLIN | POLLHUP;
                                            }
                                            Ok(Ok(_)) | Ok(Err(socket::Error::Again)) => {}
                                            _ => rev |= POLLERR,
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                SockProto::Udp => {
                    if (events & POLLOUT) != 0 {
                        rev |= POLLOUT;
                    }
                    if (events & POLLIN) != 0 {
                        if !s.udp_queue.is_empty() {
                            rev |= POLLIN;
                        } else if let Some(h) = s.handle {
                            if let Ok(Ok(dg)) = socket::udp_receive(STACK, h) {
                                s.udp_queue.push_back((dg.address, dg.port, Vec::from(dg.data.as_slice())));
                                rev |= POLLIN;
                            }
                        }
                    }
                }
            }
        }
    }
    rev
}

#[no_mangle]
pub unsafe extern "C" fn poll(fds: *mut Pollfd, nfds: usize, timeout_ms: c_int) -> c_int {
    if nfds > 0 && fds.is_null() {
        return fail_i32(EFAULT);
    }
    if nfds > MAX_FDS * 4 {
        return fail_i32(EINVAL);
    }
    let slice = if nfds == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(fds, nfds) };
    let start = mind::time::uptime_ms();
    loop {
        let mut ready = 0;
        for pfd in slice.iter_mut() {
            pfd.revents = poll_one_fd(pfd.fd, pfd.events);
            if pfd.revents != 0 {
                ready += 1;
            }
        }
        if ready > 0 || timeout_ms == 0 {
            return ready;
        }
        if timeout_ms > 0 && mind::time::uptime_ms().saturating_sub(start) >= (timeout_ms as usize) {
            return 0;
        }
        mind::time::sleep(2);
    }
}

#[no_mangle]
pub unsafe extern "C" fn select(
    nfds: c_int,
    readfds: *mut FdSet,
    writefds: *mut FdSet,
    exceptfds: *mut FdSet,
    timeout: *mut Timeval,
) -> c_int {
    if nfds < 0 || (nfds as usize) > MAX_FDS {
        return fail_i32(EINVAL);
    }
    let mut pfds = Vec::new();
    for fd in 0..(nfds as usize) {
        let word = fd / 64;
        let bit = 1u64 << (fd % 64);
        let r = !readfds.is_null() && ((*readfds).bits[word] & bit) != 0;
        let w = !writefds.is_null() && ((*writefds).bits[word] & bit) != 0;
        let e = !exceptfds.is_null() && ((*exceptfds).bits[word] & bit) != 0;
        if r || w || e {
            let mut ev = 0i16;
            if r {
                ev |= POLLIN;
            }
            if w {
                ev |= POLLOUT;
            }
            pfds.push(Pollfd { fd: fd as c_int, events: ev, revents: 0 });
        }
    }
    let t_ms = if timeout.is_null() {
        -1
    } else {
        let tv = &*timeout;
        ((tv.tv_sec.max(0) * 1000) + (tv.tv_usec.max(0) / 1000)).min(i64::from(c_int::MAX)) as c_int
    };
    let rc = poll(pfds.as_mut_ptr(), pfds.len(), t_ms);
    if rc < 0 {
        return rc;
    }
    if !readfds.is_null() {
        (*readfds).bits = [0; 4];
    }
    if !writefds.is_null() {
        (*writefds).bits = [0; 4];
    }
    if !exceptfds.is_null() {
        (*exceptfds).bits = [0; 4];
    }
    let mut total_bits = 0;
    for pfd in &pfds {
        let fd = pfd.fd as usize;
        let (word, bit) = (fd / 64, 1u64 << (fd % 64));
        if !readfds.is_null() && (pfd.revents & (POLLIN | POLLHUP)) != 0 {
            (*readfds).bits[word] |= bit;
            total_bits += 1;
        }
        if !writefds.is_null() && (pfd.revents & POLLOUT) != 0 {
            (*writefds).bits[word] |= bit;
            total_bits += 1;
        }
        if !exceptfds.is_null() && (pfd.revents & (POLLERR | POLLNVAL)) != 0 {
            (*exceptfds).bits[word] |= bit;
            total_bits += 1;
        }
    }
    let _ = c_uint::MAX;
    total_bits
}
