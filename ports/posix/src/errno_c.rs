//! POSIX `errno` numbers and per-thread `PT_TLS` storage (`#[thread_local]` on ABI 54, `650-KRN-0354` / `650-DEV-0018`).

use core::ffi::c_int;

pub const EPERM: c_int = 1;
pub const ENOENT: c_int = 2;
pub const ESRCH: c_int = 3;
pub const EINTR: c_int = 4;
pub const EIO: c_int = 5;
pub const ENXIO: c_int = 6;
pub const E2BIG: c_int = 7;
pub const ENOEXEC: c_int = 8;
pub const EBADF: c_int = 9;
pub const ECHILD: c_int = 10;
pub const EAGAIN: c_int = 11;
pub const EWOULDBLOCK: c_int = 11;
pub const ENOMEM: c_int = 12;
pub const EACCES: c_int = 13;
pub const EFAULT: c_int = 14;
pub const EBUSY: c_int = 16;
pub const EEXIST: c_int = 17;
pub const EXDEV: c_int = 18;
pub const ENODEV: c_int = 19;
pub const ENOTDIR: c_int = 20;
pub const EISDIR: c_int = 21;
pub const EINVAL: c_int = 22;
pub const ENFILE: c_int = 23;
pub const EMFILE: c_int = 24;
pub const ENOTTY: c_int = 25;
pub const EFBIG: c_int = 27;
pub const ENOSPC: c_int = 28;
pub const ESPIPE: c_int = 29;
pub const EROFS: c_int = 30;
pub const EPIPE: c_int = 32;
pub const EDOM: c_int = 33;
pub const ERANGE: c_int = 34;
pub const EDEADLK: c_int = 35;
pub const ENAMETOOLONG: c_int = 36;
pub const ENOSYS: c_int = 38;
pub const ENOTEMPTY: c_int = 39;
pub const ELOOP: c_int = 40;
pub const EOVERFLOW: c_int = 75;
pub const EILSEQ: c_int = 84;
pub const ENOTSOCK: c_int = 88;
pub const EMSGSIZE: c_int = 90;
pub const ENOPROTOOPT: c_int = 92;
pub const EPROTONOSUPPORT: c_int = 93;
pub const ENOTSUP: c_int = 95;
pub const EOPNOTSUPP: c_int = 95;
pub const EAFNOSUPPORT: c_int = 97;
pub const EADDRINUSE: c_int = 98;
pub const EADDRNOTAVAIL: c_int = 99;
pub const ENETUNREACH: c_int = 101;
pub const ECONNABORTED: c_int = 103;
pub const ECONNRESET: c_int = 104;
pub const ENOBUFS: c_int = 105;
pub const EISCONN: c_int = 106;
pub const ENOTCONN: c_int = 107;
pub const ETIMEDOUT: c_int = 110;
pub const ECONNREFUSED: c_int = 111;
pub const EINPROGRESS: c_int = 115;

#[cfg(target_os = "none")]
#[thread_local]
static mut TLS_ERRNO: c_int = 0;

#[cfg(not(target_os = "none"))]
std::thread_local! {
    static HOST_ERRNO: core::cell::Cell<c_int> = const { core::cell::Cell::new(0) };
}

#[inline]
pub fn set_errno(code: c_int) {
    #[cfg(target_os = "none")]
    unsafe {
        TLS_ERRNO = code;
    }
    #[cfg(not(target_os = "none"))]
    HOST_ERRNO.with(|c| c.set(code));
}

#[inline]
pub fn get_errno() -> c_int {
    #[cfg(target_os = "none")]
    unsafe {
        TLS_ERRNO
    }
    #[cfg(not(target_os = "none"))]
    HOST_ERRNO.with(|c| c.get())
}

#[inline]
pub fn fail(code: c_int) -> isize {
    set_errno(code);
    -1
}

#[inline]
pub fn fail_i32(code: c_int) -> c_int {
    set_errno(code);
    -1
}

#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn __mind_errno_location() -> *mut c_int {
    core::ptr::addr_of_mut!(TLS_ERRNO)
}

#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn __errno_location() -> *mut c_int {
    core::ptr::addr_of_mut!(TLS_ERRNO)
}

pub fn error_message(code: c_int) -> &'static [u8] {
    match code {
        0 => b"Success\0",
        EPERM => b"Operation not permitted\0",
        ENOENT => b"No such file or directory\0",
        ESRCH => b"No such process\0",
        EINTR => b"Interrupted system call\0",
        EIO => b"Input/output error\0",
        EBADF => b"Bad file descriptor\0",
        ECHILD => b"No child processes\0",
        EAGAIN => b"Resource temporarily unavailable\0",
        ENOMEM => b"Cannot allocate memory\0",
        EACCES => b"Permission denied\0",
        EFAULT => b"Bad address\0",
        EBUSY => b"Device or resource busy\0",
        EEXIST => b"File exists\0",
        EXDEV => b"Invalid cross-device link\0",
        ENODEV => b"No such device\0",
        ENOTDIR => b"Not a directory\0",
        EISDIR => b"Is a directory\0",
        EINVAL => b"Invalid argument\0",
        EMFILE | ENFILE => b"Too many open files\0",
        ENOTTY => b"Inappropriate ioctl for device\0",
        EFBIG => b"File too large\0",
        ENOSPC => b"No space left on device\0",
        ESPIPE => b"Illegal seek\0",
        EROFS => b"Read-only file system\0",
        EPIPE => b"Broken pipe\0",
        EDOM => b"Numerical argument out of domain\0",
        ERANGE => b"Numerical result out of range\0",
        EDEADLK => b"Resource deadlock avoided\0",
        ENAMETOOLONG => b"File name too long\0",
        ENOSYS => b"Function not implemented\0",
        ENOTEMPTY => b"Directory not empty\0",
        ENOTSOCK => b"Socket operation on non-socket\0",
        ENOTSUP => b"Operation not supported\0",
        EAFNOSUPPORT => b"Address family not supported\0",
        EADDRINUSE => b"Address already in use\0",
        ECONNRESET => b"Connection reset by peer\0",
        ENOTCONN => b"Transport endpoint is not connected\0",
        ETIMEDOUT => b"Connection timed out\0",
        ECONNREFUSED => b"Connection refused\0",
        _ => b"Unknown error\0",
    }
}
