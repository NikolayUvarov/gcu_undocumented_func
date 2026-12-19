//! POSIX sockets (`AF_INET` TCP/UDP over `SLOT_NETWORK` `idl/socket.wit`), `getaddrinfo`/`freeaddrinfo`, `poll` and
//! `select` (650-DEV-0002 Phase A).

use alloc::collections::VecDeque;
use alloc::format;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::ffi::{c_char, c_int, c_uint, c_void};
use core::ptr;
use mind::abi::{CAP_KIND_ENDPOINT, SLOT_NETWORK};
use mind::idl::socket;
use mind::ipc::Endpoint;
use crate::errno_c::{
    fail, fail_i32, set_errno, EACCES, EADDRINUSE, EAFNOSUPPORT, EAGAIN, EBADF, ECONNREFUSED, ECONNRESET, EFAULT,
    EINPROGRESS, EINVAL, EISCONN, EMSGSIZE, ENETUNREACH, ENOBUFS, ENOPROTOOPT, ENOTCONN, ENOTSOCK,
    EPROTONOSUPPORT, ETIMEDOUT,
};
use crate::fd::{io_state, DescKind, FdEntry, Iovec, NetSocketState, SockProto, MAX_FDS, O_CLOEXEC, O_NONBLOCK, O_RDWR};
use crate::pipe_buf::{PipeBuffer, PipeOutcome};
use crate::stdlib_c::{free, malloc};
use crate::string_c::{c_str_slice, strdup};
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
pub const SO_RCVTIMEO: c_int = 20;
pub const SO_SNDTIMEO: c_int = 21;
pub const TCP_NODELAY: c_int = 1;

pub const MSG_PEEK: c_int = 0x02;
pub const MSG_DONTWAIT: c_int = 0x40;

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
    pub s_addr: u32, // network byte order
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SockaddrIn {
    pub sin_family: SaFamilyT,
    pub sin_port: u16, // network byte order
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
    pub bits: [u64; 4], // 256 FDs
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

fn get_sock(fd: c_int) -> Result<Rc<RefCell<NetSocketState>>, c_int> {
    match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::Socket(s), .. }) => Ok(s.clone()),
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
    match io_state().alloc_fd(3, FdEntry { kind: DescKind::Socket(Rc::new(RefCell::new(state))), cloexec }) {
        Ok(fd) => fd,
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn bind(sockfd: c_int, addr: *const Sockaddr, addrlen: SocklenT) -> c_int {
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let (_ip, port) = match parse_sockaddr_in(addr, addrlen) {
        Ok(v) => v,
        Err(e) => return fail_i32(e),
    };
    let mut s = sock_rc.borrow_mut();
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
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    if !has_net_grant() {
        return fail_i32(EACCES);
    }
    let mut s = sock_rc.borrow_mut();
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
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let (listener, nonblock) = {
        let s = sock_rc.borrow();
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
                return match io_state().alloc_fd(3, FdEntry { kind: DescKind::Socket(Rc::new(RefCell::new(child))), cloexec }) {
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
    let sock_rc = match get_sock(sockfd) {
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
    let mut s = sock_rc.borrow_mut();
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
    if let Some(entry) = io_state().get(sockfd).cloned() {
        if let DescKind::UnixPair { tx, .. } = entry.kind {
            let src = if len == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, len) };
            return match tx.borrow_mut().write(src) {
                PipeOutcome::Bytes(n) => n as isize,
                PipeOutcome::WouldBlock => fail(EAGAIN),
                PipeOutcome::BrokenPipe | PipeOutcome::Eof => fail(crate::errno_c::EPIPE),
            };
        }
    }
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let data = if len == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, len) };
    let nonblock = (flags & MSG_DONTWAIT) != 0 || (sock_rc.borrow().flags & O_NONBLOCK) != 0;
    let proto = sock_rc.borrow().proto;

    match proto {
        SockProto::Tcp => {
            let mut s = sock_rc.borrow_mut();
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
            drop(s);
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
                match sock_rc.borrow().peer {
                    Some(p) => p,
                    None => return fail(ENOTCONN),
                }
            };
            let mut s = sock_rc.borrow_mut();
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
    if let Some(entry) = io_state().get(sockfd).cloned() {
        if let DescKind::UnixPair { rx, .. } = entry.kind {
            let dst = if len == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, len) };
            return match rx.borrow_mut().read(dst) {
                PipeOutcome::Bytes(n) => n as isize,
                PipeOutcome::Eof | PipeOutcome::BrokenPipe => 0,
                PipeOutcome::WouldBlock => fail(EAGAIN),
            };
        }
    }
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let dst = if len == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, len) };
    let peek = (flags & MSG_PEEK) != 0;
    let (proto, nonblock, timeout_ms) = {
        let s = sock_rc.borrow();
        (s.proto, (flags & MSG_DONTWAIT) != 0 || (s.flags & O_NONBLOCK) != 0, s.recv_timeout_ms)
    };
    let start_ms = mind::time::uptime_ms();

    match proto {
        SockProto::Tcp => loop {
            {
                let mut s = sock_rc.borrow_mut();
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
                let mut s = sock_rc.borrow_mut();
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

#[no_mangle]
pub unsafe extern "C" fn recv(sockfd: c_int, buf: *mut c_void, len: usize, flags: c_int) -> isize {
    recvfrom(sockfd, buf, len, flags, ptr::null_mut(), ptr::null_mut())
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
    let ab = Rc::new(RefCell::new(PipeBuffer::new()));
    let ba = Rc::new(RefCell::new(PipeBuffer::new()));
    let st = io_state();
    let fd0 = match st.alloc_fd(
        3,
        FdEntry {
            kind: DescKind::UnixPair { rx: ba.clone(), tx: ab.clone(), flags: fl },
            cloexec,
        },
    ) {
        Ok(fd) => fd,
        Err(e) => return fail_i32(e),
    };
    let fd1 = match st.alloc_fd(
        3,
        FdEntry {
            kind: DescKind::UnixPair { rx: ab, tx: ba, flags: fl },
            cloexec,
        },
    ) {
        Ok(fd) => fd,
        Err(e) => {
            let _ = st.close_slot(fd0);
            return fail_i32(e);
        }
    };
    *sv.add(0) = fd0;
    *sv.add(1) = fd1;
    0
}

#[no_mangle]
pub unsafe extern "C" fn sendmsg(sockfd: c_int, msg: *const Msghdr, flags: c_int) -> isize {
    if msg.is_null() {
        return fail(EFAULT);
    }
    let m = &*msg;
    if !m.msg_control.is_null() && m.msg_controllen > 0 {
        return fail(crate::errno_c::ENOSYS);
    }
    if m.msg_iov.is_null() && m.msg_iovlen > 0 {
        return fail(EFAULT);
    }
    let mut total = 0isize;
    for i in 0..m.msg_iovlen {
        let iov = &*m.msg_iov.add(i);
        if iov.iov_len == 0 {
            continue;
        }
        let n = sendto(
            sockfd,
            iov.iov_base,
            iov.iov_len,
            flags,
            m.msg_name as *const Sockaddr,
            m.msg_namelen,
        );
        if n < 0 {
            return if total > 0 { total } else { n };
        }
        total += n;
        if (n as usize) < iov.iov_len {
            break;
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
    m.msg_controllen = 0;
    m.msg_flags = 0;
    if m.msg_iov.is_null() && m.msg_iovlen > 0 {
        return fail(EFAULT);
    }
    let mut total = 0isize;
    for i in 0..m.msg_iovlen {
        let iov = &*m.msg_iov.add(i);
        if iov.iov_len == 0 {
            continue;
        }
        let mut namelen = m.msg_namelen;
        let n = recvfrom(
            sockfd,
            iov.iov_base,
            iov.iov_len,
            flags,
            m.msg_name as *mut Sockaddr,
            if m.msg_name.is_null() { ptr::null_mut() } else { &mut namelen },
        );
        if n < 0 {
            return if total > 0 { total } else { n };
        }
        if !m.msg_name.is_null() {
            m.msg_namelen = namelen;
        }
        total += n;
        if (n as usize) < iov.iov_len {
            break;
        }
    }
    total
}

#[no_mangle]
pub extern "C" fn shutdown(sockfd: c_int, how: c_int) -> c_int {
    if !matches!(how, SHUT_RD | SHUT_WR | SHUT_RDWR) {
        return fail_i32(EINVAL);
    }
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let mut s = sock_rc.borrow_mut();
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

#[no_mangle]
pub unsafe extern "C" fn setsockopt(
    sockfd: c_int,
    level: c_int,
    optname: c_int,
    optval: *const c_void,
    optlen: SocklenT,
) -> c_int {
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    if optval.is_null() {
        return fail_i32(EFAULT);
    }
    match (level, optname) {
        (SOL_SOCKET, SO_REUSEADDR | SO_SNDTIMEO) | (IPPROTO_TCP, TCP_NODELAY) => 0,
        (SOL_SOCKET, SO_RCVTIMEO) => {
            if (optlen as usize) < core::mem::size_of::<Timeval>() {
                return fail_i32(EINVAL);
            }
            let tv = &*(optval as *const Timeval);
            let ms = (tv.tv_sec.max(0) as u32)
                .saturating_mul(1000)
                .saturating_add((tv.tv_usec.max(0) / 1000) as u32);
            sock_rc.borrow_mut().recv_timeout_ms = if ms == 0 { None } else { Some(ms) };
            0
        }
        _ => fail_i32(ENOPROTOOPT),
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
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    if optval.is_null() || optlen.is_null() {
        return fail_i32(EFAULT);
    }
    if level == SOL_SOCKET && optname == SO_ERROR {
        if (*optlen as usize) < core::mem::size_of::<c_int>() {
            return fail_i32(EINVAL);
        }
        let mut s = sock_rc.borrow_mut();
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
    fail_i32(ENOPROTOOPT)
}

#[no_mangle]
pub unsafe extern "C" fn getpeername(sockfd: c_int, addr: *mut Sockaddr, addrlen: *mut SocklenT) -> c_int {
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    let peer = sock_rc.borrow().peer;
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
    let sock_rc = match get_sock(sockfd) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };
    write_sockaddr_in(0, sock_rc.borrow().local_port, addr, addrlen);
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
    let Some(entry) = io_state().get(fd).cloned() else {
        return POLLNVAL;
    };
    let mut rev: i16 = 0;
    match entry.kind {
        DescKind::ConsoleOut => {
            if (events & POLLOUT) != 0 {
                rev |= POLLOUT;
            }
        }
        DescKind::ConsoleIn => {}
        DescKind::File(_) | DescKind::Dir(_) => {
            rev |= events & (POLLIN | POLLOUT);
        }
        DescKind::PipeRead { pipe, .. } => {
            let p = pipe.borrow();
            if (events & POLLIN) != 0 && !p.readable_bytes().eq(&0) {
                rev |= POLLIN;
            }
            if p.poll_hup() {
                rev |= POLLHUP;
                if (events & POLLIN) != 0 {
                    rev |= POLLIN;
                }
            }
        }
        DescKind::PipeWrite { pipe, .. } => {
            let p = pipe.borrow();
            if p.readers == 0 {
                rev |= POLLERR;
            } else if (events & POLLOUT) != 0 && p.poll_writable() {
                rev |= POLLOUT;
            }
        }
        DescKind::UnixPair { rx, tx, .. } => {
            let r = rx.borrow();
            if (events & POLLIN) != 0 && r.readable_bytes() > 0 {
                rev |= POLLIN;
            }
            if r.poll_hup() {
                rev |= POLLHUP;
                if (events & POLLIN) != 0 {
                    rev |= POLLIN;
                }
            }
            drop(r);
            let w = tx.borrow();
            if w.readers == 0 {
                rev |= POLLERR;
            } else if (events & POLLOUT) != 0 && w.poll_writable() {
                rev |= POLLOUT;
            }
        }
        DescKind::Socket(sock) => {
            let mut s = sock.borrow_mut();
            match s.proto {
                SockProto::Tcp => {
                    if s.listening {
                        // Listening socket readiness is checked via non-blocking accept by caller; report POLLIN if asked.
                    } else if let Some(h) = s.handle {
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
