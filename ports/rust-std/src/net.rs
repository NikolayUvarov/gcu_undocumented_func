//! `std::net` (`Ipv4Addr`, `SocketAddrV4`, `TcpStream`, `TcpListener`, `UdpSocket`, `lookup_host`) over
//! `libmind_posix.a` sockets (650-DEV-0004).

use alloc::ffi::CString;
use alloc::format;
use alloc::vec::Vec;
use core::ffi::{c_int, c_void};
use core::fmt;
use core::mem::size_of;
use core::ptr;
use crate::io::{self, Error, ErrorKind, Read, Write};
use crate::pal::{self, CAddrinfo, CInAddr, CSockaddr, CSockaddrIn};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ipv4Addr([u8; 4]);

impl Ipv4Addr {
    pub const LOCALHOST: Self = Self([127, 0, 0, 1]);
    pub const UNSPECIFIED: Self = Self([0, 0, 0, 0]);

    pub const fn new(a: u8, b: u8, c: u8, d: u8) -> Self {
        Self([a, b, c, d])
    }

    pub const fn octets(&self) -> [u8; 4] {
        self.0
    }

    pub const fn to_bits(self) -> u32 {
        u32::from_be_bytes(self.0)
    }

    pub const fn from_bits(bits: u32) -> Self {
        Self(bits.to_be_bytes())
    }
}

impl fmt::Display for Ipv4Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}.{}", self.0[0], self.0[1], self.0[2], self.0[3])
    }
}

impl fmt::Debug for Ipv4Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SocketAddrV4 {
    ip: Ipv4Addr,
    port: u16,
}

impl SocketAddrV4 {
    pub const fn new(ip: Ipv4Addr, port: u16) -> Self {
        Self { ip, port }
    }

    pub const fn ip(&self) -> &Ipv4Addr {
        &self.ip
    }

    pub const fn port(&self) -> u16 {
        self.port
    }

    fn to_raw(self) -> CSockaddrIn {
        CSockaddrIn {
            sin_family: pal::AF_INET as u16,
            sin_port: self.port.to_be(),
            sin_addr: CInAddr { s_addr: u32::from_ne_bytes(self.ip.octets()) },
            sin_zero: [0; 8],
        }
    }

    fn from_raw(raw: &CSockaddrIn) -> Self {
        Self {
            ip: Ipv4Addr(raw.sin_addr.s_addr.to_ne_bytes()),
            port: u16::from_be(raw.sin_port),
        }
    }
}

impl fmt::Display for SocketAddrV4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.ip, self.port)
    }
}

impl fmt::Debug for SocketAddrV4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

pub trait ToSocketAddrs {
    fn to_socket_addrs(&self) -> io::Result<Vec<SocketAddrV4>>;
}

impl ToSocketAddrs for SocketAddrV4 {
    fn to_socket_addrs(&self) -> io::Result<Vec<SocketAddrV4>> {
        Ok(alloc::vec![*self])
    }
}

impl ToSocketAddrs for (&str, u16) {
    fn to_socket_addrs(&self) -> io::Result<Vec<SocketAddrV4>> {
        lookup_host(self.0, self.1)
    }
}

impl ToSocketAddrs for str {
    fn to_socket_addrs(&self) -> io::Result<Vec<SocketAddrV4>> {
        let Some((host, port_str)) = self.rsplit_once(':') else {
            return Err(Error::new(ErrorKind::InvalidInput, "expected host:port"));
        };
        let port: u16 = port_str
            .parse()
            .map_err(|_| Error::new(ErrorKind::InvalidInput, "invalid port number"))?;
        lookup_host(host, port)
    }
}

impl ToSocketAddrs for &str {
    fn to_socket_addrs(&self) -> io::Result<Vec<SocketAddrV4>> {
        (**self).to_socket_addrs()
    }
}

pub fn lookup_host(host: &str, port: u16) -> io::Result<Vec<SocketAddrV4>> {
    let chost = CString::new(host).map_err(|_| Error::new(ErrorKind::InvalidInput, "NUL in hostname"))?;
    let cserv = CString::new(format!("{}", port)).unwrap();
    let hints = CAddrinfo {
        ai_flags: 0,
        ai_family: pal::AF_INET,
        ai_socktype: pal::SOCK_STREAM,
        ai_protocol: 0,
        ai_addrlen: 0,
        ai_addr: ptr::null_mut(),
        ai_canonname: ptr::null_mut(),
        ai_next: ptr::null_mut(),
    };
    let mut res: *mut CAddrinfo = ptr::null_mut();
    let rc = unsafe { pal::getaddrinfo(chost.as_ptr(), cserv.as_ptr(), &hints, &mut res) };
    if rc != 0 || res.is_null() {
        return Err(Error::new(ErrorKind::Other, "getaddrinfo failed"));
    }
    let mut out = Vec::new();
    unsafe {
        let mut cur = res;
        while !cur.is_null() {
            if (*cur).ai_family == pal::AF_INET && !(*cur).ai_addr.is_null() {
                let sin = &*((*cur).ai_addr as *const CSockaddrIn);
                out.push(SocketAddrV4::from_raw(sin));
            }
            cur = (*cur).ai_next;
        }
        pal::freeaddrinfo(res);
    }
    if out.is_empty() {
        Err(Error::new(ErrorKind::NotFound, "no IPv4 address resolved"))
    } else {
        Ok(out)
    }
}

fn set_fd_nonblocking(fd: c_int, nonblocking: bool) -> io::Result<()> {
    unsafe {
        let flags = pal::fcntl(fd, pal::F_GETFL, 0);
        if flags < 0 {
            return Err(Error::last_os_error());
        }
        let next = if nonblocking { flags | pal::O_NONBLOCK } else { flags & !pal::O_NONBLOCK };
        if pal::fcntl(fd, pal::F_SETFL, next as usize) < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shutdown {
    Read,
    Write,
    Both,
}

pub struct TcpStream {
    fd: c_int,
}

impl TcpStream {
    pub fn connect<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let addrs = addr.to_socket_addrs()?;
        let mut last_err = Error::new(ErrorKind::InvalidInput, "no addresses");
        for target in addrs {
            let fd = unsafe { pal::socket(pal::AF_INET, pal::SOCK_STREAM, 0) };
            if fd < 0 {
                return Err(Error::last_os_error());
            }
            let raw = target.to_raw();
            let rc = unsafe { pal::connect(fd, &raw as *const CSockaddrIn as *const CSockaddr, size_of::<CSockaddrIn>() as u32) };
            if rc == 0 {
                return Ok(Self { fd });
            }
            last_err = Error::last_os_error();
            unsafe {
                let _ = pal::close(fd);
            }
        }
        Err(last_err)
    }

    pub fn as_raw_fd(&self) -> c_int {
        self.fd
    }

    pub fn set_nodelay(&self, nodelay: bool) -> io::Result<()> {
        let val: c_int = c_int::from(nodelay);
        let rc = unsafe {
            pal::setsockopt(
                self.fd,
                pal::IPPROTO_TCP,
                pal::TCP_NODELAY,
                &val as *const c_int as *const c_void,
                size_of::<c_int>() as u32,
            )
        };
        if rc == 0 { Ok(()) } else { Err(Error::last_os_error()) }
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        set_fd_nonblocking(self.fd, nonblocking)
    }

    pub fn peer_addr(&self) -> io::Result<SocketAddrV4> {
        let mut raw = CSockaddrIn::default();
        let mut len = size_of::<CSockaddrIn>() as u32;
        if unsafe { pal::getpeername(self.fd, &mut raw as *mut CSockaddrIn as *mut CSockaddr, &mut len) } == 0 {
            Ok(SocketAddrV4::from_raw(&raw))
        } else {
            Err(Error::last_os_error())
        }
    }

    pub fn local_addr(&self) -> io::Result<SocketAddrV4> {
        let mut raw = CSockaddrIn::default();
        let mut len = size_of::<CSockaddrIn>() as u32;
        if unsafe { pal::getsockname(self.fd, &mut raw as *mut CSockaddrIn as *mut CSockaddr, &mut len) } == 0 {
            Ok(SocketAddrV4::from_raw(&raw))
        } else {
            Err(Error::last_os_error())
        }
    }

    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        let flag = match how {
            Shutdown::Read => pal::SHUT_RD,
            Shutdown::Write => pal::SHUT_WR,
            Shutdown::Both => pal::SHUT_RDWR,
        };
        if unsafe { pal::shutdown(self.fd, flag) } == 0 {
            Ok(())
        } else {
            Err(Error::last_os_error())
        }
    }
}

impl Read for TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = unsafe { pal::recv(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len(), 0) };
        if n < 0 { Err(Error::last_os_error()) } else { Ok(n as usize) }
    }
}

impl Write for TcpStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = unsafe { pal::send(self.fd, buf.as_ptr() as *const c_void, buf.len(), 0) };
        if n < 0 { Err(Error::last_os_error()) } else { Ok(n as usize) }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for TcpStream {
    fn drop(&mut self) {
        unsafe {
            let _ = pal::close(self.fd);
        }
    }
}

pub struct TcpListener {
    fd: c_int,
}

impl TcpListener {
    pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let target = *addr
            .to_socket_addrs()?
            .first()
            .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "no bind address"))?;
        let fd = unsafe { pal::socket(pal::AF_INET, pal::SOCK_STREAM, 0) };
        if fd < 0 {
            return Err(Error::last_os_error());
        }
        let raw = target.to_raw();
        let ok = unsafe {
            pal::bind(fd, &raw as *const CSockaddrIn as *const CSockaddr, size_of::<CSockaddrIn>() as u32) == 0
                && pal::listen(fd, 16) == 0
        };
        if ok {
            Ok(Self { fd })
        } else {
            let err = Error::last_os_error();
            unsafe {
                let _ = pal::close(fd);
            }
            Err(err)
        }
    }

    pub fn accept(&self) -> io::Result<(TcpStream, SocketAddrV4)> {
        let mut raw = CSockaddrIn::default();
        let mut len = size_of::<CSockaddrIn>() as u32;
        let client = unsafe { pal::accept(self.fd, &mut raw as *mut CSockaddrIn as *mut CSockaddr, &mut len) };
        if client < 0 {
            Err(Error::last_os_error())
        } else {
            Ok((TcpStream { fd: client }, SocketAddrV4::from_raw(&raw)))
        }
    }

    pub fn local_addr(&self) -> io::Result<SocketAddrV4> {
        let mut raw = CSockaddrIn::default();
        let mut len = size_of::<CSockaddrIn>() as u32;
        if unsafe { pal::getsockname(self.fd, &mut raw as *mut CSockaddrIn as *mut CSockaddr, &mut len) } == 0 {
            Ok(SocketAddrV4::from_raw(&raw))
        } else {
            Err(Error::last_os_error())
        }
    }
}

impl Drop for TcpListener {
    fn drop(&mut self) {
        unsafe {
            let _ = pal::close(self.fd);
        }
    }
}

pub struct UdpSocket {
    fd: c_int,
}

impl UdpSocket {
    pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let target = *addr
            .to_socket_addrs()?
            .first()
            .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "no bind address"))?;
        let fd = unsafe { pal::socket(pal::AF_INET, pal::SOCK_DGRAM, 0) };
        if fd < 0 {
            return Err(Error::last_os_error());
        }
        let raw = target.to_raw();
        if unsafe { pal::bind(fd, &raw as *const CSockaddrIn as *const CSockaddr, size_of::<CSockaddrIn>() as u32) } == 0 {
            Ok(Self { fd })
        } else {
            let err = Error::last_os_error();
            unsafe {
                let _ = pal::close(fd);
            }
            Err(err)
        }
    }

    pub fn send_to<A: ToSocketAddrs>(&self, buf: &[u8], addr: A) -> io::Result<usize> {
        let target = *addr
            .to_socket_addrs()?
            .first()
            .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "no target address"))?;
        let raw = target.to_raw();
        let n = unsafe {
            pal::sendto(
                self.fd,
                buf.as_ptr() as *const c_void,
                buf.len(),
                0,
                &raw as *const CSockaddrIn as *const CSockaddr,
                size_of::<CSockaddrIn>() as u32,
            )
        };
        if n < 0 { Err(Error::last_os_error()) } else { Ok(n as usize) }
    }

    pub fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddrV4)> {
        let mut raw = CSockaddrIn::default();
        let mut len = size_of::<CSockaddrIn>() as u32;
        let n = unsafe {
            pal::recvfrom(
                self.fd,
                buf.as_mut_ptr() as *mut c_void,
                buf.len(),
                0,
                &mut raw as *mut CSockaddrIn as *mut CSockaddr,
                &mut len,
            )
        };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok((n as usize, SocketAddrV4::from_raw(&raw)))
        }
    }
}

impl Drop for UdpSocket {
    fn drop(&mut self) {
        unsafe {
            let _ = pal::close(self.fd);
        }
    }
}
