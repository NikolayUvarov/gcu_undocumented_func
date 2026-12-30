//! `std::io`-compatible traits, error types, buffered streams, and console handles over `libmind_posix.a`
//! (650-DEV-0004).

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_int, c_void, CStr};
use core::fmt;
use crate::pal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    NotFound,
    PermissionDenied,
    ConnectionRefused,
    ConnectionReset,
    ConnectionAborted,
    NotConnected,
    AddrInUse,
    AddrNotAvailable,
    NetworkUnreachable,
    BrokenPipe,
    AlreadyExists,
    WouldBlock,
    NotADirectory,
    IsADirectory,
    InvalidInput,
    InvalidData,
    TimedOut,
    WriteZero,
    Interrupted,
    Unsupported,
    UnexpectedEof,
    OutOfMemory,
    Other,
}

#[derive(Clone, Debug)]
pub struct Error {
    kind: ErrorKind,
    code: Option<i32>,
    msg: Option<&'static str>,
}

impl Error {
    pub const fn new(kind: ErrorKind, msg: &'static str) -> Self {
        Self { kind, code: None, msg: Some(msg) }
    }

    pub fn from_raw_os_error(code: i32) -> Self {
        let kind = match code {
            pal::ENOENT => ErrorKind::NotFound,
            pal::EACCES => ErrorKind::PermissionDenied,
            pal::ECONNREFUSED => ErrorKind::ConnectionRefused,
            pal::ECONNRESET => ErrorKind::ConnectionReset,
            pal::ECONNABORTED => ErrorKind::ConnectionAborted,
            pal::ENOTCONN => ErrorKind::NotConnected,
            pal::EADDRINUSE => ErrorKind::AddrInUse,
            pal::EADDRNOTAVAIL => ErrorKind::AddrNotAvailable,
            pal::ENETUNREACH => ErrorKind::NetworkUnreachable,
            pal::EPIPE => ErrorKind::BrokenPipe,
            pal::EEXIST => ErrorKind::AlreadyExists,
            pal::EAGAIN => ErrorKind::WouldBlock,
            pal::ENOTDIR => ErrorKind::NotADirectory,
            pal::EISDIR => ErrorKind::IsADirectory,
            pal::EINVAL | pal::EBADF => ErrorKind::InvalidInput,
            pal::ETIMEDOUT => ErrorKind::TimedOut,
            pal::EINTR => ErrorKind::Interrupted,
            pal::ENOSYS | pal::ENOTSUP => ErrorKind::Unsupported,
            pal::ENOMEM => ErrorKind::OutOfMemory,
            _ => ErrorKind::Other,
        };
        Self { kind, code: Some(code), msg: None }
    }

    pub fn last_os_error() -> Self {
        Self::from_raw_os_error(pal::last_errno())
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn raw_os_error(&self) -> Option<i32> {
        self.code
    }
}

impl From<ErrorKind> for Error {
    fn from(kind: ErrorKind) -> Self {
        Self { kind, code: None, msg: None }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(m) = self.msg {
            return f.write_str(m);
        }
        if let Some(c) = self.code {
            unsafe {
                let p = pal::strerror(c as c_int);
                if !p.is_null() {
                    if let Ok(s) = CStr::from_ptr(p).to_str() {
                        return write!(f, "{} (os error {})", s, c);
                    }
                }
            }
            return write!(f, "os error {}", c);
        }
        write!(f, "{:?}", self.kind)
    }
}

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekFrom {
    Start(u64),
    End(i64),
    Current(i64),
}

pub trait Read {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize>;

    fn read_exact(&mut self, mut buf: &mut [u8]) -> Result<()> {
        while !buf.is_empty() {
            match self.read(buf) {
                Ok(0) => return Err(Error::new(ErrorKind::UnexpectedEof, "failed to fill whole buffer")),
                Ok(n) => buf = &mut buf[n..],
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn read_to_end(&mut self, out: &mut Vec<u8>) -> Result<usize> {
        let start_len = out.len();
        let mut chunk = [0u8; 4096];
        loop {
            match self.read(&mut chunk) {
                Ok(0) => return Ok(out.len() - start_len),
                Ok(n) => out.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn read_to_string(&mut self, out: &mut String) -> Result<usize> {
        let mut bytes = Vec::new();
        let n = self.read_to_end(&mut bytes)?;
        let s = core::str::from_utf8(&bytes).map_err(|_| Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8"))?;
        out.push_str(s);
        Ok(n)
    }
}

pub trait Write {
    fn write(&mut self, buf: &[u8]) -> Result<usize>;
    fn flush(&mut self) -> Result<()>;

    fn write_all(&mut self, mut buf: &[u8]) -> Result<()> {
        while !buf.is_empty() {
            match self.write(buf) {
                Ok(0) => return Err(Error::new(ErrorKind::WriteZero, "failed to write whole buffer")),
                Ok(n) => buf = &buf[n..],
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> Result<()> {
        struct Adaptor<'a, W: ?Sized + 'a> {
            inner: &'a mut W,
            err: Result<()>,
        }
        impl<W: Write + ?Sized> fmt::Write for Adaptor<'_, W> {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                match self.inner.write_all(s.as_bytes()) {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        self.err = Err(e);
                        Err(fmt::Error)
                    }
                }
            }
        }
        let mut out = Adaptor { inner: self, err: Ok(()) };
        match fmt::write(&mut out, args) {
            Ok(()) => Ok(()),
            Err(_) => {
                if out.err.is_err() {
                    out.err
                } else {
                    Err(Error::new(ErrorKind::Other, "formatter error"))
                }
            }
        }
    }
}

pub trait Seek {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64>;
    fn stream_position(&mut self) -> Result<u64> {
        self.seek(SeekFrom::Current(0))
    }
}

impl Read for &[u8] {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let amt = buf.len().min(self.len());
        let (a, b) = self.split_at(amt);
        buf[..amt].copy_from_slice(a);
        *self = b;
        Ok(amt)
    }
}

impl Write for Vec<u8> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

pub struct BufReader<R> {
    inner: R,
    buf: Vec<u8>,
    pos: usize,
    cap: usize,
}

impl<R: Read> BufReader<R> {
    pub fn new(inner: R) -> Self {
        Self::with_capacity(4096, inner)
    }

    pub fn with_capacity(capacity: usize, inner: R) -> Self {
        Self { inner, buf: alloc::vec![0u8; capacity.max(64)], pos: 0, cap: 0 }
    }

    pub fn into_inner(self) -> R {
        self.inner
    }

    pub fn read_line(&mut self, line: &mut String) -> Result<usize> {
        let mut raw = Vec::new();
        loop {
            if self.pos >= self.cap {
                self.cap = self.inner.read(&mut self.buf)?;
                self.pos = 0;
                if self.cap == 0 {
                    break;
                }
            }
            let b = self.buf[self.pos];
            self.pos += 1;
            raw.push(b);
            if b == b'\n' {
                break;
            }
        }
        let s = core::str::from_utf8(&raw).map_err(|_| Error::new(ErrorKind::InvalidData, "invalid UTF-8 line"))?;
        line.push_str(s);
        Ok(raw.len())
    }
}

impl<R: Read> Read for BufReader<R> {
    fn read(&mut self, out: &mut [u8]) -> Result<usize> {
        if self.pos < self.cap {
            let avail = (self.cap - self.pos).min(out.len());
            out[..avail].copy_from_slice(&self.buf[self.pos..self.pos + avail]);
            self.pos += avail;
            return Ok(avail);
        }
        if out.len() >= self.buf.len() {
            return self.inner.read(out);
        }
        self.cap = self.inner.read(&mut self.buf)?;
        self.pos = 0;
        let avail = self.cap.min(out.len());
        out[..avail].copy_from_slice(&self.buf[..avail]);
        self.pos = avail;
        Ok(avail)
    }
}

pub struct BufWriter<W: Write> {
    inner: Option<W>,
    buf: Vec<u8>,
}

impl<W: Write> BufWriter<W> {
    pub fn new(inner: W) -> Self {
        Self::with_capacity(4096, inner)
    }

    pub fn with_capacity(capacity: usize, inner: W) -> Self {
        Self { inner: Some(inner), buf: Vec::with_capacity(capacity.max(64)) }
    }

    fn flush_buf(&mut self) -> Result<()> {
        if !self.buf.is_empty() {
            if let Some(w) = self.inner.as_mut() {
                w.write_all(&self.buf)?;
            }
            self.buf.clear();
        }
        Ok(())
    }
}

impl<W: Write> Write for BufWriter<W> {
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        if self.buf.len() + data.len() > self.buf.capacity() {
            self.flush_buf()?;
        }
        if data.len() >= self.buf.capacity() {
            self.inner.as_mut().unwrap().write(data)
        } else {
            self.buf.extend_from_slice(data);
            Ok(data.len())
        }
    }

    fn flush(&mut self) -> Result<()> {
        self.flush_buf()?;
        self.inner.as_mut().unwrap().flush()
    }
}

impl<W: Write> Drop for BufWriter<W> {
    fn drop(&mut self) {
        let _ = self.flush_buf();
    }
}

pub struct Stdout;
pub struct Stderr;

pub fn stdout() -> Stdout {
    Stdout
}

pub fn stderr() -> Stderr {
    Stderr
}

impl Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let n = unsafe { pal::write(1, buf.as_ptr() as *const c_void, buf.len()) };
        if n < 0 { Err(Error::last_os_error()) } else { Ok(n as usize) }
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Write for Stderr {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let n = unsafe { pal::write(2, buf.as_ptr() as *const c_void, buf.len()) };
        if n < 0 { Err(Error::last_os_error()) } else { Ok(n as usize) }
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

#[doc(hidden)]
pub fn _print_stdout(args: fmt::Arguments<'_>) {
    let _ = stdout().write_fmt(args);
}

#[doc(hidden)]
pub fn _print_stderr(args: fmt::Arguments<'_>) {
    let _ = stderr().write_fmt(args);
}
