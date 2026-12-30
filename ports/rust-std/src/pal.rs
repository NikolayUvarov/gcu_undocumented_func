//! Raw `extern "C"` bindings to `libmind_posix.a` (`ports/posix/`) + stateless `GlobalAlloc` and panic handler
//! so Rust `staticlib` and binary crates share `libmind_posix.a`'s single heap and fd/socket/clock state (650-DEV-0004).

use core::alloc::{GlobalAlloc, Layout};
use core::ffi::{c_char, c_int, c_long, c_uint, c_void};

pub const O_RDONLY: c_int = 0x00000;
pub const O_WRONLY: c_int = 0x00001;
pub const O_RDWR: c_int = 0x00002;
pub const O_CREAT: c_int = 0x00040;
pub const O_EXCL: c_int = 0x00080;
pub const O_TRUNC: c_int = 0x00200;
pub const O_APPEND: c_int = 0x00400;
pub const O_NONBLOCK: c_int = 0x00800;

pub const F_GETFL: c_int = 3;
pub const F_SETFL: c_int = 4;

pub const SEEK_SET: c_int = 0;
pub const SEEK_CUR: c_int = 1;
pub const SEEK_END: c_int = 2;

pub const S_IFMT: u32 = 0o170000;
pub const S_IFDIR: u32 = 0o040000;
pub const S_IFREG: u32 = 0o100000;

pub const DT_DIR: u8 = 4;
pub const DT_REG: u8 = 8;

pub const CLOCK_REALTIME: c_int = 0;
pub const CLOCK_MONOTONIC: c_int = 1;

pub const AF_INET: c_int = 2;
pub const SOCK_STREAM: c_int = 1;
pub const SOCK_DGRAM: c_int = 2;
pub const IPPROTO_TCP: c_int = 6;
pub const TCP_NODELAY: c_int = 1;

pub const SHUT_RD: c_int = 0;
pub const SHUT_WR: c_int = 1;
pub const SHUT_RDWR: c_int = 2;

pub const _SC_NPROCESSORS_ONLN: c_int = 84;

pub const ENOENT: c_int = 2;
pub const EINTR: c_int = 4;
pub const EBADF: c_int = 9;
pub const EAGAIN: c_int = 11;
pub const ENOMEM: c_int = 12;
pub const EACCES: c_int = 13;
pub const EEXIST: c_int = 17;
pub const ENOTDIR: c_int = 20;
pub const EISDIR: c_int = 21;
pub const EINVAL: c_int = 22;
pub const EPIPE: c_int = 32;
pub const ENOSYS: c_int = 38;
pub const ENOTSUP: c_int = 95;
pub const EADDRINUSE: c_int = 98;
pub const EADDRNOTAVAIL: c_int = 99;
pub const ENETUNREACH: c_int = 101;
pub const ECONNABORTED: c_int = 103;
pub const ECONNRESET: c_int = 104;
pub const ENOTCONN: c_int = 107;
pub const ETIMEDOUT: c_int = 110;
pub const ECONNREFUSED: c_int = 111;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CStat {
    pub st_dev: u64,
    pub st_ino: u64,
    pub st_mode: u32,
    pub st_nlink: u32,
    pub st_uid: u32,
    pub st_gid: u32,
    pub st_rdev: u64,
    pub st_size: i64,
    pub st_blksize: i64,
    pub st_blocks: i64,
    pub st_mtime: i64,
    pub st_atime: i64,
    pub st_ctime: i64,
}

#[repr(C)]
pub struct CDirent {
    pub d_ino: u64,
    pub d_type: u8,
    pub d_name: [c_char; 256],
}

pub enum CDir {}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CTimespec {
    pub tv_sec: i64,
    pub tv_nsec: c_long,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CInAddr {
    pub s_addr: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CSockaddrIn {
    pub sin_family: u16,
    pub sin_port: u16,
    pub sin_addr: CInAddr,
    pub sin_zero: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CSockaddr {
    pub sa_family: u16,
    pub sa_data: [c_char; 14],
}

#[repr(C)]
pub struct CAddrinfo {
    pub ai_flags: c_int,
    pub ai_family: c_int,
    pub ai_socktype: c_int,
    pub ai_protocol: c_int,
    pub ai_addrlen: u32,
    pub ai_addr: *mut CSockaddr,
    pub ai_canonname: *mut c_char,
    pub ai_next: *mut CAddrinfo,
}

#[repr(C)]
pub struct CPthreadMutex {
    pub kind: c_int,
    pub state: u32,
    pub owner: u32,
    pub count: u32,
}

#[repr(C)]
pub struct CPthreadCond {
    pub seq: u32,
    pub clock_id: u32,
}

#[repr(C)]
pub struct CPthreadRwLock {
    pub state: u32,
    pub writers_waiting: u32,
    pub writer_wake: u32,
    pub reader_wake: u32,
}

#[repr(C)]
pub struct CPthreadAttr {
    pub stack_size: usize,
    pub detach_state: c_int,
}

extern "C" {
    pub fn __mind_errno_location() -> *mut c_int;
    pub fn strerror(errnum: c_int) -> *mut c_char;

    pub fn malloc(size: usize) -> *mut c_void;
    pub fn calloc(nmemb: usize, size: usize) -> *mut c_void;
    pub fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    pub fn free(ptr: *mut c_void);
    pub fn posix_memalign(memptr: *mut *mut c_void, alignment: usize, size: usize) -> c_int;

    pub fn exit(status: c_int) -> !;
    pub fn abort() -> !;
    pub fn getenv(name: *const c_char) -> *mut c_char;
    pub fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    pub fn unsetenv(name: *const c_char) -> c_int;

    pub fn open(pathname: *const c_char, flags: c_int, ...) -> c_int;
    pub fn close(fd: c_int) -> c_int;
    pub fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    pub fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    pub fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64;
    pub fn dup(oldfd: c_int) -> c_int;
    pub fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    pub fn fsync(fd: c_int) -> c_int;
    pub fn ftruncate(fd: c_int, length: i64) -> c_int;
    pub fn stat(pathname: *const c_char, statbuf: *mut CStat) -> c_int;
    pub fn fstat(fd: c_int, statbuf: *mut CStat) -> c_int;
    pub fn mkdir(pathname: *const c_char, mode: u32) -> c_int;
    pub fn unlink(pathname: *const c_char) -> c_int;
    pub fn rmdir(pathname: *const c_char) -> c_int;
    pub fn rename(oldpath: *const c_char, newpath: *const c_char) -> c_int;
    pub fn chdir(path: *const c_char) -> c_int;
    pub fn getcwd(buf: *mut c_char, size: usize) -> *mut c_char;
    pub fn getpid() -> c_int;
    pub fn sysconf(name: c_int) -> c_long;

    pub fn opendir(name: *const c_char) -> *mut CDir;
    pub fn readdir(dirp: *mut CDir) -> *mut CDirent;
    pub fn closedir(dirp: *mut CDir) -> c_int;

    pub fn clock_gettime(clk_id: c_int, tp: *mut CTimespec) -> c_int;
    pub fn nanosleep(req: *const CTimespec, rem: *mut CTimespec) -> c_int;
    pub fn getrandom(buf: *mut c_void, buflen: usize, flags: c_uint) -> isize;

    pub fn socket(domain: c_int, sock_type: c_int, protocol: c_int) -> c_int;
    pub fn bind(sockfd: c_int, addr: *const CSockaddr, addrlen: u32) -> c_int;
    pub fn listen(sockfd: c_int, backlog: c_int) -> c_int;
    pub fn accept(sockfd: c_int, addr: *mut CSockaddr, addrlen: *mut u32) -> c_int;
    pub fn connect(sockfd: c_int, addr: *const CSockaddr, addrlen: u32) -> c_int;
    pub fn send(sockfd: c_int, buf: *const c_void, len: usize, flags: c_int) -> isize;
    pub fn sendto(
        sockfd: c_int,
        buf: *const c_void,
        len: usize,
        flags: c_int,
        dest_addr: *const CSockaddr,
        addrlen: u32,
    ) -> isize;
    pub fn recv(sockfd: c_int, buf: *mut c_void, len: usize, flags: c_int) -> isize;
    pub fn recvfrom(
        sockfd: c_int,
        buf: *mut c_void,
        len: usize,
        flags: c_int,
        src_addr: *mut CSockaddr,
        addrlen: *mut u32,
    ) -> isize;
    pub fn shutdown(sockfd: c_int, how: c_int) -> c_int;
    pub fn setsockopt(sockfd: c_int, level: c_int, optname: c_int, optval: *const c_void, optlen: u32) -> c_int;
    pub fn getpeername(sockfd: c_int, addr: *mut CSockaddr, addrlen: *mut u32) -> c_int;
    pub fn getsockname(sockfd: c_int, addr: *mut CSockaddr, addrlen: *mut u32) -> c_int;
    pub fn getaddrinfo(
        node: *const c_char,
        service: *const c_char,
        hints: *const CAddrinfo,
        res: *mut *mut CAddrinfo,
    ) -> c_int;
    pub fn freeaddrinfo(res: *mut CAddrinfo);

    pub fn pthread_attr_init(attr: *mut CPthreadAttr) -> c_int;
    pub fn pthread_attr_destroy(attr: *mut CPthreadAttr) -> c_int;
    pub fn pthread_attr_setstacksize(attr: *mut CPthreadAttr, stacksize: usize) -> c_int;
    pub fn pthread_create(
        thread: *mut usize,
        attr: *const CPthreadAttr,
        start_routine: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        arg: *mut c_void,
    ) -> c_int;
    pub fn pthread_join(thread: usize, retval: *mut *mut c_void) -> c_int;
    pub fn pthread_detach(thread: usize) -> c_int;
    pub fn pthread_self() -> usize;
    pub fn sched_yield() -> c_int;

    pub fn pthread_mutex_lock(mutex: *mut CPthreadMutex) -> c_int;
    pub fn pthread_mutex_trylock(mutex: *mut CPthreadMutex) -> c_int;
    pub fn pthread_mutex_unlock(mutex: *mut CPthreadMutex) -> c_int;
    pub fn pthread_cond_wait(cond: *mut CPthreadCond, mutex: *mut CPthreadMutex) -> c_int;
    pub fn pthread_cond_timedwait(
        cond: *mut CPthreadCond,
        mutex: *mut CPthreadMutex,
        abstime: *const CTimespec,
    ) -> c_int;
    pub fn pthread_cond_signal(cond: *mut CPthreadCond) -> c_int;
    pub fn pthread_cond_broadcast(cond: *mut CPthreadCond) -> c_int;
    pub fn pthread_rwlock_rdlock(rwlock: *mut CPthreadRwLock) -> c_int;
    pub fn pthread_rwlock_wrlock(rwlock: *mut CPthreadRwLock) -> c_int;
    pub fn pthread_rwlock_unlock(rwlock: *mut CPthreadRwLock) -> c_int;
    pub fn pthread_once(once_control: *mut c_int, init_routine: unsafe extern "C" fn()) -> c_int;
    pub fn __mind_futex_wait(addr: *const u32, expected: u32, timeout_ns: u64) -> c_int;
    pub fn __mind_futex_wake(addr: *const u32, count: usize) -> c_int;

    pub fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
    pub fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
    pub fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
    pub fn __mind_posix_rust_realloc(ptr: *mut u8, old_size: usize, align: usize, new_size: usize) -> *mut u8;
}

#[inline]
pub fn last_errno() -> c_int {
    unsafe { *__mind_errno_location() }
}

/// Stateless allocator delegating directly to `libmind_posix.a`'s exact `GlobalAlloc` (`__mind_posix_rust_*`),
/// ensuring zero header mismatch even if LLVM inlines `GlobalAlloc` methods inside a guest `staticlib` codegen unit.
pub struct PosixAllocator;

unsafe impl GlobalAlloc for PosixAllocator {
    #[inline(never)]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        __mind_posix_rust_alloc(layout.size(), layout.align())
    }

    #[inline(never)]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        __mind_posix_rust_alloc_zeroed(layout.size(), layout.align())
    }

    #[inline(never)]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        __mind_posix_rust_dealloc(ptr, layout.size(), layout.align());
    }

    #[inline(never)]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        __mind_posix_rust_realloc(ptr, layout.size(), layout.align(), new_size)
    }
}

#[cfg(all(feature = "runtime", target_os = "none"))]
#[global_allocator]
static GLOBAL_POSIX_ALLOC: PosixAllocator = PosixAllocator;

#[cfg(all(feature = "runtime", target_os = "none"))]
#[panic_handler]
fn mind_std_panic(info: &core::panic::PanicInfo<'_>) -> ! {
    struct FdStderr;
    impl core::fmt::Write for FdStderr {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            unsafe {
                let _ = write(2, s.as_ptr() as *const c_void, s.len());
            }
            Ok(())
        }
    }
    let mut err = FdStderr;
    let _ = core::fmt::Write::write_fmt(&mut err, format_args!("RUST PANIC: {}\n", info));
    unsafe { abort() }
}
