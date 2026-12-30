#!/usr/bin/env python3
"""Prepare a patched copy of the pinned rustc's `rust-src` library tree in
`ports/target/rust-src-mind/` (`650-DEV-0017`) so `cargo -Z build-std=core,alloc,std,panic_abort`
cross-compiles standard Rust (`std`, including `edition = "2024"`) crates for
`x86_64-unknown-mind-std` and `aarch64-unknown-mind-std` over `libmind_posix.a`.

Also stages `ports/target/rust-src-mind/libc-patch/` (full upstream `libc` on build hosts plus
MIND Core `target_os = "mind"` declarations matching `ports/posix/` ABI) for `[patch.crates-io]`.
Kept strictly outside `02_build.sh` per issue 264.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import pathlib
import shutil
import subprocess
import sys

SCRIPT_Version = "650-DEV-0018-v3"

MIND_LIBC_RS = r'''//! MIND Core user-space `libc` declarations matching `ports/posix/` (`libmind_posix.a`, `650-DEV-0017`, `650-DEV-0018`).
#![allow(non_camel_case_types, non_upper_case_globals, non_snake_case, dead_code, unused_imports)]
use core::prelude::v1::*;

pub type c_char = core::ffi::c_char;
pub type c_schar = i8;
pub type c_uchar = u8;
pub type c_short = i16;
pub type c_ushort = u16;
pub type c_int = i32;
pub type c_uint = u32;
pub type c_long = i64;
pub type c_ulong = u64;
pub type c_longlong = i64;
pub type c_ulonglong = u64;
pub type size_t = usize;
pub type ssize_t = isize;
pub type intptr_t = isize;
pub type uintptr_t = usize;
pub type ptrdiff_t = isize;
pub type off_t = i64;
pub type mode_t = u32;
pub type pid_t = i32;
pub type uid_t = u32;
pub type gid_t = u32;
pub type clockid_t = i32;
pub type time_t = i64;
pub type suseconds_t = i64;
pub type socklen_t = u32;
pub type nfds_t = usize;
pub type sighandler_t = usize;
pub type rlim_t = u64;
pub type sa_family_t = u16;
pub type pthread_t = usize;
pub type pthread_key_t = u32;
pub type pthread_once_t = c_int;
pub type pthread_mutexattr_t = c_int;
pub type pthread_condattr_t = c_int;
pub type pthread_rwlockattr_t = c_int;

pub const AF_UNSPEC: c_int = 0;
pub const AF_UNIX: c_int = 1;
pub const AF_LOCAL: c_int = 1;
pub const AF_INET: c_int = 2;
pub const SOCK_STREAM: c_int = 1;
pub const SOCK_DGRAM: c_int = 2;
pub const SOCK_NONBLOCK: c_int = 0o4000;
pub const SOCK_CLOEXEC: c_int = 0o2000000;
pub const PTHREAD_CREATE_JOINABLE: c_int = 0;
pub const PTHREAD_CREATE_DETACHED: c_int = 1;
pub const PTHREAD_ONCE_INIT: pthread_once_t = 0;
pub const WNOHANG: c_int = 1;

pub const STDIN_FILENO: c_int = 0;
pub const STDOUT_FILENO: c_int = 1;
pub const STDERR_FILENO: c_int = 2;
pub const PATH_MAX: c_int = 4096;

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
pub const EMLINK: c_int = 31;
pub const EPIPE: c_int = 32;
pub const EDOM: c_int = 33;
pub const ERANGE: c_int = 34;
pub const EDEADLK: c_int = 35;
pub const ENAMETOOLONG: c_int = 36;
pub const ENOSYS: c_int = 38;
pub const ENOTEMPTY: c_int = 39;
pub const ELOOP: c_int = 40;
pub const EOVERFLOW: c_int = 75;
pub const ENOTSUP: c_int = 95;
pub const EOPNOTSUPP: c_int = 95;
pub const EAFNOSUPPORT: c_int = 97;
pub const EADDRINUSE: c_int = 98;
pub const EADDRNOTAVAIL: c_int = 99;
pub const ENOBUFS: c_int = 105;
pub const ECONNRESET: c_int = 104;
pub const ETIMEDOUT: c_int = 110;
pub const ECONNREFUSED: c_int = 111;
pub const EALREADY: c_int = 114;
pub const EINPROGRESS: c_int = 115;

pub const O_RDONLY: c_int = 0;
pub const O_WRONLY: c_int = 1;
pub const O_RDWR: c_int = 2;
pub const O_CREAT: c_int = 0o100;
pub const O_EXCL: c_int = 0o200;
pub const O_TRUNC: c_int = 0o1000;
pub const O_APPEND: c_int = 0o2000;
pub const O_NONBLOCK: c_int = 0o4000;
pub const O_SYNC: c_int = 0o4010000;
pub const O_DIRECTORY: c_int = 0o200000;
pub const O_NOFOLLOW: c_int = 0o400000;
pub const O_CLOEXEC: c_int = 0o2000000;
pub const AT_FDCWD: c_int = -100;
pub const AT_SYMLINK_NOFOLLOW: c_int = 0x100;

pub const F_DUPFD: c_int = 0;
pub const F_GETFD: c_int = 1;
pub const F_SETFD: c_int = 2;
pub const F_GETFL: c_int = 3;
pub const F_SETFL: c_int = 4;
pub const F_DUPFD_CLOEXEC: c_int = 1030;
pub const FD_CLOEXEC: c_int = 1;

pub const SEEK_SET: c_int = 0;
pub const SEEK_CUR: c_int = 1;
pub const SEEK_END: c_int = 2;
pub const SEEK_HOLE: c_int = 4;

pub const S_IFMT: mode_t = 0o170000;
pub const S_IFSOCK: mode_t = 0o140000;
pub const S_IFLNK: mode_t = 0o120000;
pub const S_IFREG: mode_t = 0o100000;
pub const S_IFBLK: mode_t = 0o060000;
pub const S_IFDIR: mode_t = 0o040000;
pub const S_IFCHR: mode_t = 0o020000;
pub const S_IFIFO: mode_t = 0o010000;

pub const PROT_NONE: c_int = 0;
pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const PROT_EXEC: c_int = 4;
pub const MAP_SHARED: c_int = 0x01;
pub const MAP_PRIVATE: c_int = 0x02;
pub const MAP_FIXED: c_int = 0x10;
pub const MAP_ANONYMOUS: c_int = 0x20;
pub const MAP_ANON: c_int = MAP_ANONYMOUS;
pub const MAP_NORESERVE: c_int = 0x4000;
pub const MAP_FAILED: *mut core::ffi::c_void = !0usize as *mut core::ffi::c_void;

pub const MADV_NORMAL: c_int = 0;
pub const MADV_DONTNEED: c_int = 4;
pub const MADV_FREE: c_int = 8;
pub const MADV_POPULATE_WRITE: c_int = 23;

pub const CLOCK_REALTIME: clockid_t = 0;
pub const CLOCK_MONOTONIC: clockid_t = 1;
pub const CLOCK_PROCESS_CPUTIME_ID: clockid_t = 2;
pub const CLOCK_THREAD_CPUTIME_ID: clockid_t = 3;

pub const _SC_PAGESIZE: c_int = 30;
pub const _SC_PAGE_SIZE: c_int = 30;
pub const _SC_NPROCESSORS_ONLN: c_int = 84;

pub const POLLIN: i16 = 0x0001;
pub const POLLOUT: i16 = 0x0004;
pub const POLLERR: i16 = 0x0008;
pub const POLLHUP: i16 = 0x0010;
pub const POLLNVAL: i16 = 0x0020;

pub const SOL_SOCKET: c_int = 1;
pub const SO_SNDBUF: c_int = 7;
pub const SO_RCVBUF: c_int = 8;
pub const SHUT_RD: c_int = 0;
pub const SHUT_WR: c_int = 1;
pub const SHUT_RDWR: c_int = 2;
pub const MSG_CTRUNC: c_int = 0x08;
pub const MSG_DONTWAIT: c_int = 0x40;
pub const MSG_NOSIGNAL: c_int = 0x4000;
pub const MSG_CMSG_CLOEXEC: c_int = 0x40000000;
pub const SCM_RIGHTS: c_int = 0x01;

pub const TIOCGWINSZ: c_ulong = 0x5413;
pub const FIONREAD: c_ulong = 0x541B;

pub const RLIMIT_STACK: c_int = 3;
pub const RLIMIT_CORE: c_int = 4;
pub const RLIMIT_NOFILE: c_int = 7;
pub const RLIM_INFINITY: rlim_t = !0u64;

pub const SIGABRT: c_int = 6;
pub const SIGBUS: c_int = 7;
pub const SIGSEGV: c_int = 11;
pub const SIG_DFL: sighandler_t = 0;
pub const SIG_IGN: sighandler_t = 1;
pub const SIG_ERR: sighandler_t = !0usize;

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct timespec {
    pub tv_sec: time_t,
    pub tv_nsec: c_long,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct iovec {
    pub iov_base: *mut core::ffi::c_void,
    pub iov_len: size_t,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct pollfd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct msghdr {
    pub msg_name: *mut core::ffi::c_void,
    pub msg_namelen: socklen_t,
    pub msg_iov: *mut iovec,
    pub msg_iovlen: size_t,
    pub msg_control: *mut core::ffi::c_void,
    pub msg_controllen: size_t,
    pub msg_flags: c_int,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct cmsghdr {
    pub cmsg_len: size_t,
    pub cmsg_level: c_int,
    pub cmsg_type: c_int,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct sockaddr {
    pub sa_family: sa_family_t,
    pub sa_data: [c_char; 14],
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct pthread_attr_t {
    pub stack_size: size_t,
    pub detach_state: c_int,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct pthread_mutex_t {
    pub kind: c_int,
    pub state: u32,
    pub owner: u32,
    pub count: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct pthread_cond_t {
    pub seq: u32,
    pub clock_id: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct pthread_rwlock_t {
    pub state: u32,
    pub writers_waiting: u32,
    pub writer_wake: u32,
    pub reader_wake: u32,
}

pub const PTHREAD_MUTEX_INITIALIZER: pthread_mutex_t =
    pthread_mutex_t { kind: 0, state: 0, owner: 0, count: 0 };
pub const PTHREAD_COND_INITIALIZER: pthread_cond_t =
    pthread_cond_t { seq: 0, clock_id: 0 };
pub const PTHREAD_RWLOCK_INITIALIZER: pthread_rwlock_t =
    pthread_rwlock_t { state: 0, writers_waiting: 0, writer_wake: 0, reader_wake: 0 };

pub const fn CMSG_ALIGN(len: usize) -> usize {
    (len + core::mem::size_of::<usize>() - 1) & !(core::mem::size_of::<usize>() - 1)
}

pub const unsafe fn CMSG_SPACE(length: c_uint) -> c_uint {
    (CMSG_ALIGN(core::mem::size_of::<cmsghdr>()) + CMSG_ALIGN(length as usize)) as c_uint
}

pub const unsafe fn CMSG_LEN(length: c_uint) -> c_uint {
    (CMSG_ALIGN(core::mem::size_of::<cmsghdr>()) + (length as usize)) as c_uint
}

pub unsafe fn CMSG_DATA(cmsg: *const cmsghdr) -> *mut c_uchar {
    cmsg.offset(1) as *mut c_uchar
}

pub unsafe fn CMSG_FIRSTHDR(mhdr: *const msghdr) -> *mut cmsghdr {
    if (*mhdr).msg_controllen >= core::mem::size_of::<cmsghdr>() {
        (*mhdr).msg_control as *mut cmsghdr
    } else {
        core::ptr::null_mut()
    }
}

pub unsafe fn CMSG_NXTHDR(mhdr: *const msghdr, cmsg: *const cmsghdr) -> *mut cmsghdr {
    if mhdr.is_null() || cmsg.is_null() || (*cmsg).cmsg_len < core::mem::size_of::<cmsghdr>() {
        return core::ptr::null_mut();
    }
    let base = (*mhdr).msg_control as *mut u8;
    let end = base.add((*mhdr).msg_controllen);
    let next = (cmsg as *mut u8).add(CMSG_ALIGN((*cmsg).cmsg_len));
    if next.add(core::mem::size_of::<cmsghdr>()) > end {
        return core::ptr::null_mut();
    }
    let nh = next as *mut cmsghdr;
    if next.add((*nh).cmsg_len) > end {
        return core::ptr::null_mut();
    }
    nh
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct winsize {
    pub ws_row: c_ushort,
    pub ws_col: c_ushort,
    pub ws_xpixel: c_ushort,
    pub ws_ypixel: c_ushort,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct rlimit {
    pub rlim_cur: rlim_t,
    pub rlim_max: rlim_t,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct stat {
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

extern "C" {
    pub fn malloc(size: size_t) -> *mut core::ffi::c_void;
    pub fn calloc(nobj: size_t, size: size_t) -> *mut core::ffi::c_void;
    pub fn realloc(p: *mut core::ffi::c_void, size: size_t) -> *mut core::ffi::c_void;
    pub fn free(p: *mut core::ffi::c_void);
    pub fn posix_memalign(memptr: *mut *mut core::ffi::c_void, align: size_t, size: size_t) -> c_int;

    pub fn strlen(cs: *const c_char) -> size_t;
    pub fn strndup(cs: *const c_char, n: size_t) -> *mut c_char;

    pub fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
    pub fn openat(dirfd: c_int, path: *const c_char, oflag: c_int, ...) -> c_int;
    pub fn close(fd: c_int) -> c_int;
    pub fn read(fd: c_int, buf: *mut core::ffi::c_void, count: size_t) -> ssize_t;
    pub fn write(fd: c_int, buf: *const core::ffi::c_void, count: size_t) -> ssize_t;
    pub fn pread(fd: c_int, buf: *mut core::ffi::c_void, count: size_t, offset: off_t) -> ssize_t;
    pub fn pwrite(fd: c_int, buf: *const core::ffi::c_void, count: size_t, offset: off_t) -> ssize_t;
    pub fn readv(fd: c_int, iov: *const iovec, iovcnt: c_int) -> ssize_t;
    pub fn writev(fd: c_int, iov: *const iovec, iovcnt: c_int) -> ssize_t;
    pub fn lseek(fd: c_int, offset: off_t, whence: c_int) -> off_t;
    pub fn fsync(fd: c_int) -> c_int;
    pub fn ftruncate(fd: c_int, length: off_t) -> c_int;
    pub fn dup(fd: c_int) -> c_int;
    pub fn dup2(src: c_int, dst: c_int) -> c_int;
    pub fn pipe(fds: *mut c_int) -> c_int;
    pub fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
    pub fn isatty(fd: c_int) -> c_int;
    pub fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    pub fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    pub fn poll(fds: *mut pollfd, nfds: nfds_t, timeout: c_int) -> c_int;

    pub fn mkdir(path: *const c_char, mode: mode_t) -> c_int;
    pub fn mkdirat(dirfd: c_int, path: *const c_char, mode: mode_t) -> c_int;
    pub fn unlink(path: *const c_char) -> c_int;
    pub fn rmdir(path: *const c_char) -> c_int;
    pub fn rename(oldname: *const c_char, newname: *const c_char) -> c_int;
    pub fn readlink(path: *const c_char, buf: *mut c_char, bufsz: size_t) -> ssize_t;
    pub fn readlinkat(dirfd: c_int, path: *const c_char, buf: *mut c_char, bufsz: size_t) -> ssize_t;

    pub fn stat(path: *const c_char, buf: *mut stat) -> c_int;
    pub fn lstat(path: *const c_char, buf: *mut stat) -> c_int;
    pub fn fstat(fd: c_int, buf: *mut stat) -> c_int;
    pub fn fstatat(dirfd: c_int, path: *const c_char, buf: *mut stat, flags: c_int) -> c_int;

    pub fn mmap(
        addr: *mut core::ffi::c_void,
        len: size_t,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: off_t,
    ) -> *mut core::ffi::c_void;
    pub fn munmap(addr: *mut core::ffi::c_void, len: size_t) -> c_int;
    pub fn mprotect(addr: *mut core::ffi::c_void, len: size_t, prot: c_int) -> c_int;
    pub fn madvise(addr: *mut core::ffi::c_void, len: size_t, advice: c_int) -> c_int;
    pub fn shm_open(name: *const c_char, oflag: c_int, mode: mode_t) -> c_int;
    pub fn shm_unlink(name: *const c_char) -> c_int;

    pub fn clock_gettime(clk_id: clockid_t, tp: *mut timespec) -> c_int;
    pub fn clock_getres(clk_id: clockid_t, tp: *mut timespec) -> c_int;
    pub fn nanosleep(rqtp: *const timespec, rmtp: *mut timespec) -> c_int;
    pub fn sched_yield() -> c_int;
    pub fn tzset();
    pub fn alarm(seconds: c_uint) -> c_uint;
    pub fn usleep(secs: c_uint) -> c_int;

    pub fn getentropy(buf: *mut core::ffi::c_void, buflen: size_t) -> c_int;
    pub fn getpid() -> pid_t;
    pub fn waitpid(pid: pid_t, status: *mut c_int, options: c_int) -> pid_t;
    pub fn kill(pid: pid_t, sig: c_int) -> c_int;
    pub fn sysconf(name: c_int) -> c_long;
    pub fn getrlimit(resource: c_int, rlim: *mut rlimit) -> c_int;
    pub fn setrlimit(resource: c_int, rlim: *const rlimit) -> c_int;
    pub fn getenv(name: *const c_char) -> *mut c_char;
    pub fn setenv(name: *const c_char, val: *const c_char, overwrite: c_int) -> c_int;
    pub fn unsetenv(name: *const c_char) -> c_int;
    pub fn signal(signum: c_int, handler: sighandler_t) -> sighandler_t;
    pub fn _exit(status: c_int) -> !;

    pub fn socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int;
    pub fn socketpair(domain: c_int, ty: c_int, protocol: c_int, sv: *mut c_int) -> c_int;
    pub fn send(socket: c_int, buf: *const core::ffi::c_void, len: size_t, flags: c_int) -> ssize_t;
    pub fn recv(socket: c_int, buf: *mut core::ffi::c_void, len: size_t, flags: c_int) -> ssize_t;
    pub fn sendmsg(fd: c_int, msg: *const msghdr, flags: c_int) -> ssize_t;
    pub fn recvmsg(fd: c_int, msg: *mut msghdr, flags: c_int) -> ssize_t;
    pub fn setsockopt(
        socket: c_int,
        level: c_int,
        name: c_int,
        value: *const core::ffi::c_void,
        option_len: socklen_t,
    ) -> c_int;
    pub fn getsockopt(
        socket: c_int,
        level: c_int,
        name: c_int,
        value: *mut core::ffi::c_void,
        option_len: *mut socklen_t,
    ) -> c_int;
    pub fn shutdown(socket: c_int, how: c_int) -> c_int;

    pub fn pthread_self() -> pthread_t;
    pub fn pthread_equal(t1: pthread_t, t2: pthread_t) -> c_int;
    pub fn pthread_attr_init(attr: *mut pthread_attr_t) -> c_int;
    pub fn pthread_attr_destroy(attr: *mut pthread_attr_t) -> c_int;
    pub fn pthread_attr_setstacksize(attr: *mut pthread_attr_t, stack_size: size_t) -> c_int;
    pub fn pthread_attr_setdetachstate(attr: *mut pthread_attr_t, state: c_int) -> c_int;
    pub fn pthread_create(
        native: *mut pthread_t,
        attr: *const pthread_attr_t,
        f: extern "C" fn(*mut core::ffi::c_void) -> *mut core::ffi::c_void,
        value: *mut core::ffi::c_void,
    ) -> c_int;
    pub fn pthread_join(native: pthread_t, value: *mut *mut core::ffi::c_void) -> c_int;
    pub fn pthread_detach(thread: pthread_t) -> c_int;
    pub fn pthread_exit(value: *mut core::ffi::c_void) -> !;
    pub fn pthread_once(control: *mut pthread_once_t, init: extern "C" fn()) -> c_int;
    pub fn pthread_key_create(key: *mut pthread_key_t, dtor: Option<unsafe extern "C" fn(*mut core::ffi::c_void)>) -> c_int;
    pub fn pthread_key_delete(key: pthread_key_t) -> c_int;
    pub fn pthread_getspecific(key: pthread_key_t) -> *mut core::ffi::c_void;
    pub fn pthread_setspecific(key: pthread_key_t, value: *const core::ffi::c_void) -> c_int;
    pub fn pthread_mutex_init(lock: *mut pthread_mutex_t, attr: *const pthread_mutexattr_t) -> c_int;
    pub fn pthread_mutex_destroy(lock: *mut pthread_mutex_t) -> c_int;
    pub fn pthread_mutex_lock(lock: *mut pthread_mutex_t) -> c_int;
    pub fn pthread_mutex_trylock(lock: *mut pthread_mutex_t) -> c_int;
    pub fn pthread_mutex_unlock(lock: *mut pthread_mutex_t) -> c_int;
    pub fn pthread_cond_init(cond: *mut pthread_cond_t, attr: *const pthread_condattr_t) -> c_int;
    pub fn pthread_cond_destroy(cond: *mut pthread_cond_t) -> c_int;
    pub fn pthread_cond_wait(cond: *mut pthread_cond_t, lock: *mut pthread_mutex_t) -> c_int;
    pub fn pthread_cond_timedwait(
        cond: *mut pthread_cond_t,
        lock: *mut pthread_mutex_t,
        abstime: *const timespec,
    ) -> c_int;
    pub fn pthread_cond_signal(cond: *mut pthread_cond_t) -> c_int;
    pub fn pthread_cond_broadcast(cond: *mut pthread_cond_t) -> c_int;
    pub fn pthread_rwlock_init(lock: *mut pthread_rwlock_t, attr: *const pthread_rwlockattr_t) -> c_int;
    pub fn pthread_rwlock_destroy(lock: *mut pthread_rwlock_t) -> c_int;
    pub fn pthread_rwlock_rdlock(lock: *mut pthread_rwlock_t) -> c_int;
    pub fn pthread_rwlock_tryrdlock(lock: *mut pthread_rwlock_t) -> c_int;
    pub fn pthread_rwlock_wrlock(lock: *mut pthread_rwlock_t) -> c_int;
    pub fn pthread_rwlock_trywrlock(lock: *mut pthread_rwlock_t) -> c_int;
    pub fn pthread_rwlock_unlock(lock: *mut pthread_rwlock_t) -> c_int;
}
'''

ALLOC_MIND_RS = r'''use crate::alloc::Layout;

unsafe extern "C" {
    fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
    fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
    fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
    fn __mind_posix_rust_realloc(ptr: *mut u8, old_size: usize, align: usize, new_size: usize) -> *mut u8;
}

#[inline]
pub unsafe fn alloc(layout: Layout) -> *mut u8 {
    unsafe { __mind_posix_rust_alloc(layout.size(), layout.align()) }
}

#[inline]
pub unsafe fn alloc_zeroed(layout: Layout) -> *mut u8 {
    unsafe { __mind_posix_rust_alloc_zeroed(layout.size(), layout.align()) }
}

#[inline]
pub unsafe fn dealloc(ptr: *mut u8, layout: Layout) {
    unsafe { __mind_posix_rust_dealloc(ptr, layout.size(), layout.align()) }
}

#[inline]
pub unsafe fn realloc(ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    unsafe { __mind_posix_rust_realloc(ptr, layout.size(), layout.align(), new_size) }
}
'''

ERROR_MIND_RS = r'''use crate::ffi::CStr;
use crate::fmt;
use crate::io::ErrorKind;

unsafe extern "C" {
    fn __errno_location() -> *mut i32;
    fn strerror(errnum: i32) -> *const core::ffi::c_char;
}

pub fn errno() -> i32 {
    unsafe { *__errno_location() }
}

pub fn is_interrupted(code: i32) -> bool {
    code == 4 // EINTR
}

pub fn decode_error_kind(code: i32) -> ErrorKind {
    match code {
        1 | 13 => ErrorKind::PermissionDenied,
        2 => ErrorKind::NotFound,
        4 => ErrorKind::Interrupted,
        11 => ErrorKind::WouldBlock,
        12 => ErrorKind::OutOfMemory,
        17 => ErrorKind::AlreadyExists,
        20 => ErrorKind::NotADirectory,
        21 => ErrorKind::IsADirectory,
        22 => ErrorKind::InvalidInput,
        28 => ErrorKind::StorageFull,
        29 => ErrorKind::NotSeekable,
        30 => ErrorKind::ReadOnlyFilesystem,
        32 => ErrorKind::BrokenPipe,
        35 => ErrorKind::Deadlock,
        38 | 95 => ErrorKind::Unsupported,
        39 => ErrorKind::DirectoryNotEmpty,
        98 => ErrorKind::AddrInUse,
        99 => ErrorKind::AddrNotAvailable,
        104 => ErrorKind::ConnectionReset,
        110 => ErrorKind::TimedOut,
        111 => ErrorKind::ConnectionRefused,
        _ => ErrorKind::Uncategorized,
    }
}

pub fn format_error(code: i32, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let ptr = unsafe { strerror(code) };
    if !ptr.is_null() {
        if let Ok(s) = unsafe { CStr::from_ptr(ptr) }.to_str() {
            return f.write_str(s);
        }
    }
    write!(f, "OS error {code}")
}
'''

RANDOM_MIND_RS = r'''unsafe extern "C" {
    fn getentropy(buf: *mut core::ffi::c_void, len: usize) -> i32;
}

pub fn fill_bytes(bytes: &mut [u8]) {
    for chunk in bytes.chunks_mut(256) {
        let rc = unsafe { getentropy(chunk.as_mut_ptr().cast(), chunk.len()) };
        assert_eq!(rc, 0, "MIND Core getentropy failed");
    }
}
'''

STDIO_MIND_RS = r'''use crate::io;

unsafe extern "C" {
    fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const core::ffi::c_void, count: usize) -> isize;
}

pub struct Stdin;
pub struct Stdout;
pub struct Stderr;

impl Stdin {
    pub const fn new() -> Stdin {
        Stdin
    }
}

impl io::Read for Stdin {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { read(0, buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }
}

impl Stdout {
    pub const fn new() -> Stdout {
        Stdout
    }
}

impl io::Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { write(1, buf.as_ptr().cast(), buf.len()) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stderr {
    pub const fn new() -> Stderr {
        Stderr
    }
}

impl io::Write for Stderr {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { write(2, buf.as_ptr().cast(), buf.len()) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub const STDIN_BUF_SIZE: usize = crate::sys::io::DEFAULT_BUF_SIZE;

pub fn is_ebadf(err: &io::Error) -> bool {
    err.raw_os_error() == Some(9)
}

pub fn panic_output() -> Option<impl io::Write> {
    Some(Stderr::new())
}
'''

TIME_MIND_RS = r'''use crate::time::Duration;

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

unsafe extern "C" {
    fn clock_gettime(clk_id: i32, tp: *mut Timespec) -> i32;
}

fn read_clock(clk_id: i32) -> Duration {
    let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
    let rc = unsafe { clock_gettime(clk_id, &mut ts) };
    if rc != 0 || ts.tv_sec < 0 {
        return Duration::ZERO;
    }
    Duration::new(ts.tv_sec as u64, (ts.tv_nsec.clamp(0, 999_999_999)) as u32)
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Instant(Duration);

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct SystemTime(Duration);

pub const UNIX_EPOCH: SystemTime = SystemTime(Duration::from_secs(0));

impl Instant {
    pub fn now() -> Instant {
        Instant(read_clock(1))
    }

    pub fn checked_sub_instant(&self, other: &Instant) -> Option<Duration> {
        self.0.checked_sub(other.0)
    }

    pub fn checked_add_duration(&self, other: &Duration) -> Option<Instant> {
        Some(Instant(self.0.checked_add(*other)?))
    }

    pub fn checked_sub_duration(&self, other: &Duration) -> Option<Instant> {
        Some(Instant(self.0.checked_sub(*other)?))
    }
}

impl SystemTime {
    pub const MAX: SystemTime = SystemTime(Duration::MAX);
    pub const MIN: SystemTime = SystemTime(Duration::ZERO);

    pub fn now() -> SystemTime {
        SystemTime(read_clock(0))
    }

    pub fn sub_time(&self, other: &SystemTime) -> Result<Duration, Duration> {
        self.0.checked_sub(other.0).ok_or_else(|| other.0 - self.0)
    }

    pub fn checked_add_duration(&self, other: &Duration) -> Option<SystemTime> {
        Some(SystemTime(self.0.checked_add(*other)?))
    }

    pub fn checked_sub_duration(&self, other: &Duration) -> Option<SystemTime> {
        Some(SystemTime(self.0.checked_sub(*other)?))
    }
}
'''

ARGS_MIND_RS = r'''use crate::ffi::{CStr, OsStr, OsString};
use crate::fmt;
use crate::os::mind_ext_bytes::OsStrMindExt;
use crate::vec::IntoIter;

unsafe extern "C" {
    fn __mind_posix_argc() -> i32;
    fn __mind_posix_argv() -> *const *const core::ffi::c_char;
}

pub struct Args {
    iter: IntoIter<OsString>,
}

pub fn args() -> Args {
    let mut list = Vec::new();
    let argc = unsafe { __mind_posix_argc() };
    let argv = unsafe { __mind_posix_argv() };
    if argc > 0 && !argv.is_null() {
        for i in 0..(argc as usize) {
            let p = unsafe { *argv.add(i) };
            if p.is_null() {
                break;
            }
            let bytes = unsafe { CStr::from_ptr(p) }.to_bytes();
            list.push(OsStr::from_mind_bytes(bytes).to_os_string());
        }
    }
    Args { iter: list.into_iter() }
}

impl fmt::Debug for Args {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.iter.as_slice().fmt(f)
    }
}

impl Iterator for Args {
    type Item = OsString;
    fn next(&mut self) -> Option<OsString> {
        self.iter.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}

impl DoubleEndedIterator for Args {
    fn next_back(&mut self) -> Option<OsString> {
        self.iter.next_back()
    }
}

impl ExactSizeIterator for Args {
    fn len(&self) -> usize {
        self.iter.len()
    }
}
'''

ENV_MIND_RS = r'''use crate::ffi::{CStr, CString, OsStr, OsString};
use crate::vec::IntoIter;
use crate::{fmt, io};

mod ffi {
    use core::ffi::c_char;
    unsafe extern "C" {
        pub static mut environ: *mut *mut c_char;
        pub fn getenv(name: *const c_char) -> *const c_char;
        pub fn setenv(name: *const c_char, val: *const c_char, overwrite: i32) -> i32;
        pub fn unsetenv(name: *const c_char) -> i32;
    }
}

fn os_to_cstring(s: &OsStr) -> Option<CString> {
    CString::new(s.as_encoded_bytes()).ok()
}

fn bytes_to_os(b: &[u8]) -> OsString {
    unsafe { OsString::from_encoded_bytes_unchecked(b.to_vec()) }
}

pub struct Env {
    iter: IntoIter<(OsString, OsString)>,
}

impl fmt::Debug for Env {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.iter.as_slice().fmt(f)
    }
}

impl Iterator for Env {
    type Item = (OsString, OsString);
    fn next(&mut self) -> Option<(OsString, OsString)> {
        self.iter.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}

pub fn env() -> Env {
    let mut pairs = Vec::new();
    unsafe {
        let mut cur = ffi::environ;
        if !cur.is_null() {
            while !(*cur).is_null() {
                let entry = CStr::from_ptr(*cur).to_bytes();
                if let Some(eq) = entry.iter().position(|&b| b == b'=') {
                    pairs.push((bytes_to_os(&entry[..eq]), bytes_to_os(&entry[eq + 1..])));
                }
                cur = cur.add(1);
            }
        }
    }
    Env { iter: pairs.into_iter() }
}

pub fn getenv(k: &OsStr) -> Option<OsString> {
    let ck = os_to_cstring(k)?;
    let ptr = unsafe { ffi::getenv(ck.as_ptr()) };
    if ptr.is_null() {
        None
    } else {
        Some(bytes_to_os(unsafe { CStr::from_ptr(ptr) }.to_bytes()))
    }
}

pub unsafe fn setenv(k: &OsStr, v: &OsStr) -> io::Result<()> {
    let ck = os_to_cstring(k).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let cv = os_to_cstring(v).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    if unsafe { ffi::setenv(ck.as_ptr(), cv.as_ptr(), 1) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub unsafe fn unsetenv(k: &OsStr) -> io::Result<()> {
    let ck = os_to_cstring(k).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    if unsafe { ffi::unsetenv(ck.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
'''

PATHS_MIND_RS = r'''use crate::ffi::{CStr, CString, OsStr, OsString};
use crate::path::{Path, PathBuf};
use crate::{fmt, io};

mod ffi {
    use core::ffi::c_char;
    unsafe extern "C" {
        pub fn getcwd(buf: *mut c_char, size: usize) -> *mut c_char;
        pub fn chdir(path: *const c_char) -> i32;
    }
}

pub fn getcwd() -> io::Result<PathBuf> {
    let mut buf = vec![0 as core::ffi::c_char; 1024];
    let p = unsafe { ffi::getcwd(buf.as_mut_ptr(), buf.len()) };
    if p.is_null() {
        return Err(io::Error::last_os_error());
    }
    let bytes = unsafe { CStr::from_ptr(p) }.to_bytes();
    Ok(PathBuf::from(unsafe { OsString::from_encoded_bytes_unchecked(bytes.to_vec()) }))
}

pub fn chdir(p: &Path) -> io::Result<()> {
    let c = CString::new(p.as_os_str().as_encoded_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    if unsafe { ffi::chdir(c.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub struct SplitPaths<'a> {
    iter: crate::iter::Map<
        crate::slice::Split<'a, u8, fn(&u8) -> bool>,
        fn(&'a [u8]) -> PathBuf,
    >,
}

pub struct SplitPathsRef<'a> {
    iter: crate::iter::Map<
        crate::slice::Split<'a, u8, fn(&u8) -> bool>,
        fn(&'a [u8]) -> &'a Path,
    >,
}

fn is_colon(b: &u8) -> bool {
    *b == b':'
}

fn bytes_to_pathbuf(b: &[u8]) -> PathBuf {
    PathBuf::from(unsafe { OsString::from_encoded_bytes_unchecked(b.to_vec()) })
}

fn bytes_to_path(b: &[u8]) -> &Path {
    Path::new(unsafe { OsStr::from_encoded_bytes_unchecked(b) })
}

pub fn split_paths(unparsed: &OsStr) -> SplitPaths<'_> {
    SplitPaths {
        iter: unparsed.as_encoded_bytes().split(is_colon as fn(&u8) -> bool).map(bytes_to_pathbuf),
    }
}

pub fn split_paths_ref(unparsed: &OsStr) -> Option<SplitPathsRef<'_>> {
    Some(SplitPathsRef {
        iter: unparsed.as_encoded_bytes().split(is_colon as fn(&u8) -> bool).map(bytes_to_path),
    })
}

impl<'a> Iterator for SplitPaths<'a> {
    type Item = PathBuf;
    fn next(&mut self) -> Option<PathBuf> {
        self.iter.next()
    }
}

impl<'a> Iterator for SplitPathsRef<'a> {
    type Item = &'a Path;
    fn next(&mut self) -> Option<&'a Path> {
        self.iter.next()
    }
}

#[derive(Debug)]
pub struct JoinPathsError;

pub fn join_paths<I, T>(paths: I) -> Result<OsString, JoinPathsError>
where
    I: Iterator<Item = T>,
    T: AsRef<OsStr>,
{
    let mut joined = Vec::new();
    for (i, path) in paths.enumerate() {
        let b = path.as_ref().as_encoded_bytes();
        if b.contains(&b':') {
            return Err(JoinPathsError);
        }
        if i > 0 {
            joined.push(b':');
        }
        joined.extend_from_slice(b);
    }
    Ok(unsafe { OsString::from_encoded_bytes_unchecked(joined) })
}

impl fmt::Display for JoinPathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        "path segment contains separator `:`".fmt(f)
    }
}

impl crate::error::Error for JoinPathsError {}

pub fn current_exe() -> io::Result<PathBuf> {
    Ok(PathBuf::from("/bin/app.elf"))
}

pub fn temp_dir() -> PathBuf {
    PathBuf::from("/ram")
}

pub fn home_dir() -> Option<PathBuf> {
    Some(PathBuf::from("/data"))
}
'''

FS_MIND_RS = r'''use crate::ffi::{CStr, CString, OsString};
use crate::fmt;
use crate::fs::TryLockError;
use crate::hash::{Hash, Hasher};
use crate::io::{self, BorrowedCursor, IoSlice, IoSliceMut, SeekFrom};
use crate::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, RawFd};
use crate::path::{Path, PathBuf};
pub use crate::sys::fs::common::{Dir, ExtraHomeDirs, ExtraMediaDirs};
use crate::sys::fd::FileDesc;
use crate::sys::time::{SystemTime, UNIX_EPOCH};
use crate::sys::{AsInner, AsInnerMut, FromInner, IntoInner, unsupported};
use crate::time::Duration;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub(super) struct RawStat {
    st_dev: u64,
    st_ino: u64,
    st_mode: u32,
    st_nlink: u32,
    st_uid: u32,
    st_gid: u32,
    st_rdev: u64,
    st_size: i64,
    st_blksize: i64,
    st_blocks: i64,
    st_mtime: i64,
    st_atime: i64,
    st_ctime: i64,
}

#[repr(C)]
pub(super) struct RawDirent {
    d_ino: u64,
    d_type: u8,
    d_name: [core::ffi::c_char; 256],
}

pub(super) enum RawDirStream {}

mod ffi {
    use core::ffi::c_char;
    use super::{RawDirStream, RawDirent, RawStat};
    unsafe extern "C" {
        pub fn open(path: *const c_char, flags: i32, mode: u32) -> i32;
        pub fn close(fd: i32) -> i32;
        pub fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize;
        pub fn write(fd: i32, buf: *const core::ffi::c_void, count: usize) -> isize;
        pub fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
        pub fn dup(fd: i32) -> i32;
        pub fn fsync(fd: i32) -> i32;
        pub fn ftruncate(fd: i32, length: i64) -> i32;
        pub fn stat(path: *const c_char, buf: *mut RawStat) -> i32;
        pub fn lstat(path: *const c_char, buf: *mut RawStat) -> i32;
        pub fn fstat(fd: i32, buf: *mut RawStat) -> i32;
        pub fn mkdir(path: *const c_char, mode: u32) -> i32;
        pub fn unlink(path: *const c_char) -> i32;
        pub fn rmdir(path: *const c_char) -> i32;
        pub fn rename(oldpath: *const c_char, newpath: *const c_char) -> i32;
        pub fn opendir(path: *const c_char) -> *mut RawDirStream;
        pub fn readdir(dirp: *mut RawDirStream) -> *const RawDirent;
        pub fn closedir(dirp: *mut RawDirStream) -> i32;
    }
}

fn path_to_c(p: &Path) -> io::Result<CString> {
    CString::new(p.as_os_str().as_encoded_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

pub struct File(FileDesc);

impl AsInner<FileDesc> for File {
    #[inline]
    fn as_inner(&self) -> &FileDesc {
        &self.0
    }
}

impl AsInnerMut<FileDesc> for File {
    #[inline]
    fn as_inner_mut(&mut self) -> &mut FileDesc {
        &mut self.0
    }
}

impl IntoInner<FileDesc> for File {
    fn into_inner(self) -> FileDesc {
        self.0
    }
}

impl FromInner<FileDesc> for File {
    fn from_inner(file_desc: FileDesc) -> Self {
        Self(file_desc)
    }
}

impl AsFd for File {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl AsRawFd for File {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
}

impl IntoRawFd for File {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_raw_fd()
    }
}

impl FromRawFd for File {
    unsafe fn from_raw_fd(raw_fd: RawFd) -> Self {
        Self(unsafe { FileDesc::from_raw_fd(raw_fd) })
    }
}

#[derive(Clone, Debug)]
pub struct FileAttr {
    raw: RawStat,
}

pub struct ReadDir {
    root: PathBuf,
    entries: crate::vec::IntoIter<DirEntry>,
}

#[derive(Clone, Debug)]
pub struct DirEntry {
    path: PathBuf,
    name: OsString,
    d_type: u8,
}

#[derive(Clone, Debug)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
    mode: u32,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct FileTimes {}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FilePermissions {
    mode: u32,
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct FileType {
    mode: u32,
}

#[derive(Debug)]
pub struct DirBuilder {}

impl FileAttr {
    pub fn size(&self) -> u64 {
        self.raw.st_size.max(0) as u64
    }
    pub fn perm(&self) -> FilePermissions {
        FilePermissions { mode: self.raw.st_mode }
    }
    pub fn file_type(&self) -> FileType {
        FileType { mode: self.raw.st_mode }
    }
    pub fn modified(&self) -> io::Result<SystemTime> {
        Ok(UNIX_EPOCH.checked_add_duration(&Duration::from_secs(self.raw.st_mtime.max(0) as u64)).unwrap_or(UNIX_EPOCH))
    }
    pub fn accessed(&self) -> io::Result<SystemTime> {
        Ok(UNIX_EPOCH.checked_add_duration(&Duration::from_secs(self.raw.st_atime.max(0) as u64)).unwrap_or(UNIX_EPOCH))
    }
    pub fn created(&self) -> io::Result<SystemTime> {
        Ok(UNIX_EPOCH.checked_add_duration(&Duration::from_secs(self.raw.st_ctime.max(0) as u64)).unwrap_or(UNIX_EPOCH))
    }
}

impl FilePermissions {
    pub fn readonly(&self) -> bool {
        (self.mode & 0o222) == 0
    }
    pub fn set_readonly(&mut self, readonly: bool) {
        if readonly {
            self.mode &= !0o222;
        } else {
            self.mode |= 0o200;
        }
    }
}

impl FileTimes {
    pub fn set_accessed(&mut self, _t: SystemTime) {}
    pub fn set_modified(&mut self, _t: SystemTime) {}
}

impl FileType {
    pub fn is_dir(&self) -> bool {
        (self.mode & 0o170000) == 0o040000
    }
    pub fn is_file(&self) -> bool {
        (self.mode & 0o170000) == 0o100000
    }
    pub fn is_symlink(&self) -> bool {
        (self.mode & 0o170000) == 0o120000
    }
}

impl fmt::Debug for ReadDir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadDir").field("root", &self.root).finish()
    }
}

impl Iterator for ReadDir {
    type Item = io::Result<DirEntry>;
    fn next(&mut self) -> Option<io::Result<DirEntry>> {
        self.entries.next().map(Ok)
    }
}

impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }
    pub fn file_name(&self) -> OsString {
        self.name.clone()
    }
    pub fn metadata(&self) -> io::Result<FileAttr> {
        stat(&self.path)
    }
    pub fn file_type(&self) -> io::Result<FileType> {
        match self.d_type {
            4 => Ok(FileType { mode: 0o040000 }),
            8 => Ok(FileType { mode: 0o100000 }),
            _ => self.metadata().map(|m| m.file_type()),
        }
    }
}

impl OpenOptions {
    pub fn new() -> OpenOptions {
        OpenOptions {
            read: false,
            write: false,
            append: false,
            truncate: false,
            create: false,
            create_new: false,
            mode: 0o666,
        }
    }
    pub fn read(&mut self, read: bool) { self.read = read; }
    pub fn write(&mut self, write: bool) { self.write = write; }
    pub fn append(&mut self, append: bool) { self.append = append; }
    pub fn truncate(&mut self, truncate: bool) { self.truncate = truncate; }
    pub fn create(&mut self, create: bool) { self.create = create; }
    pub fn create_new(&mut self, create_new: bool) { self.create_new = create_new; }
}

impl File {
    pub fn open(path: &Path, opts: &OpenOptions) -> io::Result<File> {
        let mut flags = match (opts.read, opts.write || opts.append) {
            (true, false) => 0,
            (false, true) => 1,
            (true, true) => 2,
            (false, false) => return Err(io::Error::from(io::ErrorKind::InvalidInput)),
        };
        if opts.append { flags |= 0o2000; }
        if opts.truncate { flags |= 0o1000; }
        if opts.create_new {
            flags |= 0o100 | 0o200;
        } else if opts.create {
            flags |= 0o100;
        }
        let c = path_to_c(path)?;
        let fd = unsafe { ffi::open(c.as_ptr(), flags, opts.mode) };
        if fd < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(unsafe { File::from_raw_fd(fd) })
        }
    }

    pub fn file_attr(&self) -> io::Result<FileAttr> {
        let mut raw = RawStat::default();
        if unsafe { ffi::fstat(self.as_raw_fd(), &mut raw) } == 0 {
            Ok(FileAttr { raw })
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub fn fsync(&self) -> io::Result<()> {
        if unsafe { ffi::fsync(self.as_raw_fd()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    pub fn datasync(&self) -> io::Result<()> {
        self.fsync()
    }

    pub fn lock(&self) -> io::Result<()> { unsupported() }
    pub fn lock_shared(&self) -> io::Result<()> { unsupported() }
    pub fn try_lock(&self) -> Result<(), TryLockError> { Err(TryLockError::Error(io::Error::UNSUPPORTED_PLATFORM)) }
    pub fn try_lock_shared(&self) -> Result<(), TryLockError> { Err(TryLockError::Error(io::Error::UNSUPPORTED_PLATFORM)) }
    pub fn unlock(&self) -> io::Result<()> { unsupported() }

    pub fn truncate(&self, size: u64) -> io::Result<()> {
        if unsafe { ffi::ftruncate(self.as_raw_fd(), size as i64) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }

    pub fn read_vectored(&self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(bufs)
    }

    pub fn is_read_vectored(&self) -> bool {
        true
    }

    pub fn read_buf(&self, cursor: BorrowedCursor<'_, u8>) -> io::Result<()> {
        self.0.read_buf(cursor)
    }

    pub fn write(&self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    pub fn write_vectored(&self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        self.0.write_vectored(bufs)
    }

    pub fn is_write_vectored(&self) -> bool {
        true
    }

    pub fn flush(&self) -> io::Result<()> {
        Ok(())
    }

    pub fn seek(&self, pos: SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }

    pub fn size(&self) -> Option<io::Result<u64>> {
        Some(self.file_attr().map(|a| a.size()))
    }

    pub fn tell(&self) -> io::Result<u64> {
        self.0.tell()
    }

    pub fn duplicate(&self) -> io::Result<File> {
        self.0.duplicate().map(File)
    }

    pub fn set_permissions(&self, _perm: FilePermissions) -> io::Result<()> {
        Ok(())
    }

    pub fn set_times(&self, _times: FileTimes) -> io::Result<()> {
        Ok(())
    }
}

impl DirBuilder {
    pub fn new() -> DirBuilder {
        DirBuilder {}
    }
    pub fn mkdir(&self, p: &Path) -> io::Result<()> {
        let c = path_to_c(p)?;
        if unsafe { ffi::mkdir(c.as_ptr(), 0o777) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

impl fmt::Debug for File {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("File").field("fd", &self.as_raw_fd()).finish()
    }
}

pub fn readdir(p: &Path) -> io::Result<ReadDir> {
    let c = path_to_c(p)?;
    let dirp = unsafe { ffi::opendir(c.as_ptr()) };
    if dirp.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut entries = Vec::new();
    loop {
        let ent = unsafe { ffi::readdir(dirp) };
        if ent.is_null() {
            break;
        }
        let bytes = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) }.to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        let name = unsafe { OsString::from_encoded_bytes_unchecked(bytes.to_vec()) };
        let mut child = p.to_path_buf();
        child.push(&name);
        entries.push(DirEntry {
            path: child,
            name,
            d_type: unsafe { (*ent).d_type },
        });
    }
    unsafe {
        let _ = ffi::closedir(dirp);
    }
    Ok(ReadDir { root: p.to_path_buf(), entries: entries.into_iter() })
}

pub fn unlink(p: &Path) -> io::Result<()> {
    let c = path_to_c(p)?;
    if unsafe { ffi::unlink(c.as_ptr()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

pub fn rename(old: &Path, new: &Path) -> io::Result<()> {
    let co = path_to_c(old)?;
    let cn = path_to_c(new)?;
    if unsafe { ffi::rename(co.as_ptr(), cn.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn set_perm(_p: &Path, _perm: FilePermissions) -> io::Result<()> { Ok(()) }
pub fn set_perm_nofollow(_p: &Path, _perm: FilePermissions) -> io::Result<()> { Ok(()) }
pub fn set_times(_p: &Path, _times: FileTimes) -> io::Result<()> { Ok(()) }
pub fn set_times_nofollow(_p: &Path, _times: FileTimes) -> io::Result<()> { Ok(()) }

pub fn rmdir(p: &Path) -> io::Result<()> {
    let c = path_to_c(p)?;
    if unsafe { ffi::rmdir(c.as_ptr()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

pub fn remove_dir_all(path: &Path) -> io::Result<()> {
    for entry in readdir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            remove_dir_all(&entry.path())?;
        } else {
            unlink(&entry.path())?;
        }
    }
    rmdir(path)
}

pub fn exists(path: &Path) -> io::Result<bool> {
    match stat(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn readlink(_p: &Path) -> io::Result<PathBuf> { unsupported() }
pub fn symlink(_original: &Path, _link: &Path) -> io::Result<()> { unsupported() }
pub fn link(_src: &Path, _dst: &Path) -> io::Result<()> { unsupported() }

pub fn stat(p: &Path) -> io::Result<FileAttr> {
    let c = path_to_c(p)?;
    let mut raw = RawStat::default();
    if unsafe { ffi::stat(c.as_ptr(), &mut raw) } == 0 {
        Ok(FileAttr { raw })
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn lstat(p: &Path) -> io::Result<FileAttr> {
    let c = path_to_c(p)?;
    let mut raw = RawStat::default();
    if unsafe { ffi::lstat(c.as_ptr(), &mut raw) } == 0 {
        Ok(FileAttr { raw })
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn canonicalize(p: &Path) -> io::Result<PathBuf> {
    let _ = stat(p)?;
    if p.is_absolute() {
        Ok(p.to_path_buf())
    } else {
        let mut cwd = crate::sys::paths::getcwd()?;
        cwd.push(p);
        Ok(cwd)
    }
}

pub fn copy(from: &Path, to: &Path) -> io::Result<u64> {
    let mut ropts = OpenOptions::new();
    ropts.read(true);
    let reader = File::open(from, &ropts)?;
    let mut wopts = OpenOptions::new();
    wopts.write(true);
    wopts.create(true);
    wopts.truncate(true);
    let writer = File::open(to, &wopts)?;
    let mut buf = vec![0u8; 16384];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let mut off = 0;
        while off < n {
            off += writer.write(&buf[off..n])?;
        }
        total += n as u64;
    }
    Ok(total)
}
'''

FD_MIND_RS = r'''#![unstable(reason = "not public", issue = "none", feature = "fd")]

use crate::cmp;
use crate::io::{self, BorrowedCursor, IoSlice, IoSliceMut, Read, SeekFrom};
use crate::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::sys::{AsInner, FromInner, IntoInner};

const IOV_MAX: usize = 1024;

#[derive(Debug)]
pub struct FileDesc {
    fd: OwnedFd,
}

impl FileDesc {
    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { libc::read(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    pub fn read_buf(&self, mut buf: BorrowedCursor<'_, u8>) -> io::Result<()> {
        if buf.capacity() == 0 {
            return Ok(());
        }
        let n = unsafe {
            libc::read(
                self.fd.as_raw_fd(),
                buf.as_mut().as_mut_ptr().cast(),
                buf.capacity(),
            )
        };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        unsafe { buf.advance(n as usize) };
        Ok(())
    }

    pub fn read_vectored(&self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        let ret = unsafe {
            libc::readv(
                self.as_raw_fd(),
                bufs.as_mut_ptr() as *const libc::iovec,
                cmp::min(bufs.len(), IOV_MAX) as libc::c_int,
            )
        };
        if ret < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(ret as usize)
        }
    }

    #[inline]
    pub fn is_read_vectored(&self) -> bool {
        true
    }

    pub fn read_to_end(&self, buf: &mut Vec<u8>) -> io::Result<usize> {
        let mut me = self;
        (&mut me).read_to_end(buf)
    }

    pub fn write(&self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { libc::write(self.fd.as_raw_fd(), buf.as_ptr().cast(), buf.len()) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    pub fn write_vectored(&self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        let ret = unsafe {
            libc::writev(
                self.as_raw_fd(),
                bufs.as_ptr() as *const libc::iovec,
                cmp::min(bufs.len(), IOV_MAX) as libc::c_int,
            )
        };
        if ret < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(ret as usize)
        }
    }

    #[inline]
    pub fn is_write_vectored(&self) -> bool {
        true
    }

    pub fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        let n = unsafe {
            libc::pread(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), offset as i64)
        };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    pub fn write_at(&self, buf: &[u8], offset: u64) -> io::Result<usize> {
        let n = unsafe {
            libc::pwrite(self.fd.as_raw_fd(), buf.as_ptr().cast(), buf.len(), offset as i64)
        };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    pub fn seek(&self, pos: SeekFrom) -> io::Result<u64> {
        let (whence, off) = match pos {
            SeekFrom::Start(n) => (libc::SEEK_SET, n as i64),
            SeekFrom::End(n) => (libc::SEEK_END, n),
            SeekFrom::Current(n) => (libc::SEEK_CUR, n),
        };
        let n = unsafe { libc::lseek(self.as_raw_fd(), off, whence) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as u64)
        }
    }

    pub fn tell(&self) -> io::Result<u64> {
        self.seek(SeekFrom::Current(0))
    }

    pub fn duplicate(&self) -> io::Result<FileDesc> {
        let nfd = unsafe { libc::fcntl(self.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 3) };
        if nfd < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(unsafe { FileDesc::from_raw_fd(nfd) })
        }
    }

    pub fn try_clone(&self) -> io::Result<FileDesc> {
        self.duplicate()
    }

    pub fn nonblocking(&self) -> io::Result<bool> {
        let fl = unsafe { libc::fcntl(self.as_raw_fd(), libc::F_GETFL) };
        if fl < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok((fl & libc::O_NONBLOCK) != 0)
        }
    }

    pub fn set_cloexec(&self) -> io::Result<()> {
        let rc = unsafe { libc::fcntl(self.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
        if rc < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        let fl = unsafe { libc::fcntl(self.as_raw_fd(), libc::F_GETFL) };
        if fl < 0 {
            return Err(io::Error::last_os_error());
        }
        let next = if nonblocking { fl | libc::O_NONBLOCK } else { fl & !libc::O_NONBLOCK };
        let rc = unsafe { libc::fcntl(self.as_raw_fd(), libc::F_SETFL, next) };
        if rc < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

impl<'a> Read for &'a FileDesc {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (**self).read(buf)
    }
}

impl IntoInner<OwnedFd> for FileDesc {
    fn into_inner(self) -> OwnedFd {
        self.fd
    }
}

impl FromInner<OwnedFd> for FileDesc {
    fn from_inner(owned_fd: OwnedFd) -> Self {
        Self { fd: owned_fd }
    }
}

impl FromRawFd for FileDesc {
    unsafe fn from_raw_fd(raw_fd: RawFd) -> Self {
        Self { fd: unsafe { OwnedFd::from_raw_fd(raw_fd) } }
    }
}

impl AsInner<OwnedFd> for FileDesc {
    #[inline]
    fn as_inner(&self) -> &OwnedFd {
        &self.fd
    }
}

impl AsFd for FileDesc {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl AsRawFd for FileDesc {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

impl IntoRawFd for FileDesc {
    fn into_raw_fd(self) -> RawFd {
        self.fd.into_raw_fd()
    }
}
'''

PIPE_MIND_RS = r'''use crate::io;
use crate::os::fd::FromRawFd;
use crate::sys::fd::FileDesc;

pub type Pipe = FileDesc;

pub fn pipe() -> io::Result<(Pipe, Pipe)> {
    let mut fds = [0i32; 2];
    let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        unsafe { Ok((Pipe::from_raw_fd(fds[0]), Pipe::from_raw_fd(fds[1]))) }
    }
}
'''

FUTEX_MIND_RS = r'''use crate::sync::atomic::Atomic;
use crate::time::Duration;

pub type Futex = Atomic<Primitive>;
pub type Primitive = u32;
pub type SmallFutex = Atomic<SmallPrimitive>;
pub type SmallPrimitive = u32;

unsafe extern "C" {
    fn __mind_futex_wait(addr: *const u32, expected: u32, timeout_ns: u64) -> i32;
    fn __mind_futex_wake(addr: *const u32, count: usize) -> i32;
}

pub fn futex_wait(futex: &Atomic<u32>, expected: u32, timeout: Option<Duration>) -> bool {
    let timeout_ns = match timeout {
        None => 0u64,
        Some(dur) => match u64::try_from(dur.as_nanos()) {
            Ok(0) => 1u64,
            Ok(ns) => ns,
            Err(_) => 0u64,
        },
    };
    let rc = unsafe { __mind_futex_wait(futex.as_ptr(), expected, timeout_ns) };
    rc != -2
}

#[inline]
pub fn futex_wake(futex: &Atomic<u32>) -> bool {
    unsafe { __mind_futex_wake(futex.as_ptr(), 1) > 0 }
}

#[inline]
pub fn futex_wake_all(futex: &Atomic<u32>) {
    unsafe {
        let _ = __mind_futex_wake(futex.as_ptr(), usize::MAX);
    }
}
'''

THREAD_MIND_RS = r'''use crate::ffi::CStr;
use crate::io;
use crate::mem::ManuallyDrop;
use crate::num::NonZero;
use crate::ptr;
use crate::thread::ThreadInit;
use crate::time::Duration;

pub const DEFAULT_MIN_STACK_SIZE: usize = 512 * 1024;

pub struct Thread {
    id: libc::pthread_t,
}

unsafe impl Send for Thread {}
unsafe impl Sync for Thread {}

impl Thread {
    pub unsafe fn new(stack: usize, init: Box<ThreadInit>) -> io::Result<Thread> {
        let data = Box::into_raw(init);
        let mut native: libc::pthread_t = 0;
        let mut attr = libc::pthread_attr_t { stack_size: 0, detach_state: 0 };
        unsafe {
            let _ = libc::pthread_attr_init(&mut attr);
            let _ = libc::pthread_attr_setstacksize(&mut attr, stack.max(DEFAULT_MIN_STACK_SIZE));
        }
        let ret = unsafe { libc::pthread_create(&mut native, &attr, thread_start, data.cast()) };
        unsafe {
            let _ = libc::pthread_attr_destroy(&mut attr);
        }
        return if ret != 0 {
            unsafe {
                drop(Box::from_raw(data));
            }
            Err(io::Error::from_raw_os_error(ret))
        } else {
            Ok(Thread { id: native })
        };

        extern "C" fn thread_start(main: *mut core::ffi::c_void) -> *mut core::ffi::c_void {
            let init = unsafe { Box::from_raw(main.cast::<ThreadInit>()) };
            let rust_start = init.init();
            rust_start();
            ptr::null_mut()
        }
    }

    pub fn join(self) {
        let id = ManuallyDrop::new(self).id;
        let ret = unsafe { libc::pthread_join(id, ptr::null_mut()) };
        assert_eq!(ret, 0, "failed to join thread: {}", io::Error::from_raw_os_error(ret));
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        unsafe {
            let _ = libc::pthread_detach(self.id);
        }
    }
}

pub fn available_parallelism() -> io::Result<NonZero<usize>> {
    match unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) } {
        n if n > 0 => Ok(unsafe { NonZero::new_unchecked(n as usize) }),
        0 => Err(io::Error::UNKNOWN_THREAD_COUNT),
        _ => Err(io::Error::last_os_error()),
    }
}

pub fn current_os_id() -> Option<u64> {
    Some(unsafe { libc::pthread_self() as u64 })
}

pub fn set_name(_name: &CStr) {}

pub fn yield_now() {
    unsafe {
        let _ = libc::sched_yield();
    }
}

pub fn sleep(dur: Duration) {
    let mut secs = dur.as_secs();
    let mut nsecs = dur.subsec_nanos() as libc::c_long;
    while secs > 0 || nsecs > 0 {
        let chunk_secs = secs.min(i64::MAX as u64);
        let req = libc::timespec { tv_sec: chunk_secs as libc::time_t, tv_nsec: nsecs };
        secs -= chunk_secs;
        nsecs = 0;
        unsafe {
            let _ = libc::nanosleep(&req, ptr::null_mut());
        }
    }
}
'''

GUARD_MIND_RS = r'''use crate::cell::Cell;
use crate::ptr;
use crate::sys::thread_local::destructors;

#[thread_local]
static REGISTERED: Cell<bool> = Cell::new(false);

unsafe extern "C" {
    fn __cxa_thread_atexit_impl(
        dtor: unsafe extern "C" fn(*mut core::ffi::c_void),
        obj: *mut core::ffi::c_void,
        dso_handle: *mut core::ffi::c_void,
    ) -> i32;
}

pub(crate) fn enable() {
    if !REGISTERED.replace(true) {
        unsafe {
            let _ = __cxa_thread_atexit_impl(run_dtors, ptr::null_mut(), ptr::null_mut());
        }
    }
}

unsafe extern "C" fn run_dtors(_: *mut core::ffi::c_void) {
    unsafe {
        destructors::run();
    }
    crate::rt::thread_cleanup();
}
'''

OS_UNIX_MIND_RS = r'''//! MIND Core POSIX-subset `std::os::unix` compatibility shim (`io`, `ffi`, `fs::FileExt`, `net::UnixStream::pair`)
//! over `libmind_posix.a` (`650-DEV-0018`).

pub mod io {
    #![stable(feature = "rust1", since = "1.0.0")]
    #[stable(feature = "rust1", since = "1.0.0")]
    pub use crate::os::fd::*;
}

pub mod ffi {
    #![stable(feature = "rust1", since = "1.0.0")]
    use crate::ffi::{OsStr, OsString};

    #[stable(feature = "rust1", since = "1.0.0")]
    pub trait OsStrExt {
        #[stable(feature = "rust1", since = "1.0.0")]
        fn from_bytes(slice: &[u8]) -> &Self;
        #[stable(feature = "rust1", since = "1.0.0")]
        fn as_bytes(&self) -> &[u8];
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl OsStrExt for OsStr {
        #[inline]
        fn from_bytes(slice: &[u8]) -> &OsStr {
            unsafe { OsStr::from_encoded_bytes_unchecked(slice) }
        }
        #[inline]
        fn as_bytes(&self) -> &[u8] {
            self.as_encoded_bytes()
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    pub trait OsStringExt {
        #[stable(feature = "rust1", since = "1.0.0")]
        fn from_vec(vec: Vec<u8>) -> Self;
        #[stable(feature = "rust1", since = "1.0.0")]
        fn into_vec(self) -> Vec<u8>;
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl OsStringExt for OsString {
        #[inline]
        fn from_vec(vec: Vec<u8>) -> OsString {
            unsafe { OsString::from_encoded_bytes_unchecked(vec) }
        }
        #[inline]
        fn into_vec(self) -> Vec<u8> {
            self.into_encoded_bytes()
        }
    }
}

pub mod fs {
    #![stable(feature = "rust1", since = "1.0.0")]
    use crate::fs::File;
    use crate::io;
    use crate::sys::AsInner;

    #[stable(feature = "rust1", since = "1.0.0")]
    pub trait FileExt {
        #[stable(feature = "rust1", since = "1.0.0")]
        fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize>;
        #[stable(feature = "rust1", since = "1.0.0")]
        fn write_at(&self, buf: &[u8], offset: u64) -> io::Result<usize>;

        #[stable(feature = "file_offset", since = "1.15.0")]
        fn read_exact_at(&self, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
            while !buf.is_empty() {
                match self.read_at(buf, offset) {
                    Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
                    Ok(n) => {
                        buf = &mut buf[n..];
                        offset += n as u64;
                    }
                    Err(ref e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }

        #[stable(feature = "file_offset", since = "1.15.0")]
        fn write_all_at(&self, mut buf: &[u8], mut offset: u64) -> io::Result<()> {
            while !buf.is_empty() {
                match self.write_at(buf, offset) {
                    Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                    Ok(n) => {
                        buf = &buf[n..];
                        offset += n as u64;
                    }
                    Err(ref e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl FileExt for File {
        fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
            self.as_inner().as_inner().read_at(buf, offset)
        }
        fn write_at(&self, buf: &[u8], offset: u64) -> io::Result<usize> {
            self.as_inner().as_inner().write_at(buf, offset)
        }
    }
}

pub mod net {
    #![stable(feature = "rust1", since = "1.0.0")]
    use crate::io::{self, IoSlice, IoSliceMut, Read, Write};
    use crate::net::Shutdown;
    use crate::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
    use crate::sys::fd::FileDesc;
    use crate::sys::{FromInner, IntoInner};

    #[derive(Debug)]
    #[stable(feature = "rust1", since = "1.0.0")]
    pub struct UnixStream(FileDesc);

    impl UnixStream {
        #[stable(feature = "rust1", since = "1.0.0")]
        pub fn pair() -> io::Result<(UnixStream, UnixStream)> {
            let mut fds = [0i32; 2];
            let rc = unsafe {
                libc::socketpair(
                    libc::AF_UNIX,
                    libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
                    0,
                    fds.as_mut_ptr(),
                )
            };
            if rc < 0 {
                Err(io::Error::last_os_error())
            } else {
                unsafe {
                    Ok((
                        UnixStream(FileDesc::from_raw_fd(fds[0])),
                        UnixStream(FileDesc::from_raw_fd(fds[1])),
                    ))
                }
            }
        }

        #[stable(feature = "rust1", since = "1.0.0")]
        pub fn try_clone(&self) -> io::Result<UnixStream> {
            self.0.duplicate().map(UnixStream)
        }

        #[stable(feature = "rust1", since = "1.0.0")]
        pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
            self.0.set_nonblocking(nonblocking)
        }

        #[stable(feature = "rust1", since = "1.0.0")]
        pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
            let how = match how {
                Shutdown::Read => libc::SHUT_RD,
                Shutdown::Write => libc::SHUT_WR,
                Shutdown::Both => libc::SHUT_RDWR,
            };
            if unsafe { libc::shutdown(self.0.as_raw_fd(), how) } < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl Read for UnixStream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
        fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
            self.0.read_vectored(bufs)
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl Read for &UnixStream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
        fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
            self.0.read_vectored(bufs)
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl Write for UnixStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }
        fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
            self.0.write_vectored(bufs)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl Write for &UnixStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }
        fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
            self.0.write_vectored(bufs)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl AsRawFd for UnixStream {
        fn as_raw_fd(&self) -> RawFd {
            self.0.as_raw_fd()
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl FromRawFd for UnixStream {
        unsafe fn from_raw_fd(fd: RawFd) -> UnixStream {
            UnixStream(unsafe { FileDesc::from_raw_fd(fd) })
        }
    }

    #[stable(feature = "rust1", since = "1.0.0")]
    impl IntoRawFd for UnixStream {
        fn into_raw_fd(self) -> RawFd {
            self.0.into_raw_fd()
        }
    }

    #[stable(feature = "io_safety", since = "1.63.0")]
    impl AsFd for UnixStream {
        fn as_fd(&self) -> BorrowedFd<'_> {
            self.0.as_fd()
        }
    }

    #[stable(feature = "io_safety", since = "1.63.0")]
    impl From<UnixStream> for OwnedFd {
        fn from(s: UnixStream) -> OwnedFd {
            s.0.into_inner()
        }
    }

    #[stable(feature = "io_safety", since = "1.63.0")]
    impl From<OwnedFd> for UnixStream {
        fn from(fd: OwnedFd) -> UnixStream {
            UnixStream(FileDesc::from_inner(fd))
        }
    }
}
'''


def replace_once(path: pathlib.Path, old: str, new: str) -> None:
    txt = path.read_text(encoding="utf-8")
    if old not in txt:
        raise RuntimeError(f"{path}: expected snippet not found:\n{old}")
    path.write_text(txt.replace(old, new, 1), encoding="utf-8")


def resolve_rustc_env(repo_root: pathlib.Path) -> dict[str, str]:
    env = dict(os.environ)
    tc_toml = repo_root / "rust-toolchain.toml"
    if not env.get("RUSTUP_TOOLCHAIN") and tc_toml.is_file():
        for line in tc_toml.read_text(encoding="utf-8").splitlines():
            s = line.strip()
            if s.startswith("channel"):
                parts = s.split('"')
                if len(parts) >= 2 and parts[1]:
                    env["RUSTUP_TOOLCHAIN"] = parts[1]
                    break
    return env


def main() -> int:
    parser = argparse.ArgumentParser(description="Stage MIND Core patched rust-src tree for -Z build-std")
    parser.add_argument("--out", default=None, help="Destination root (defaults to ports/target/rust-src-mind)")
    parser.add_argument("--print-root", action="store_true", help="Print prepared root path to stdout")
    args = parser.parse_args()

    tc_dir = pathlib.Path(__file__).resolve().parent
    ports_dir = tc_dir.parent
    repo_root = ports_dir.parent
    out_root = pathlib.Path(args.out).resolve() if args.out else (ports_dir / "target" / "rust-src-mind")

    env = resolve_rustc_env(repo_root)
    rustc_sysroot = pathlib.Path(
        subprocess.check_output(["rustc", "--print", "sysroot"], env=env, text=True).strip()
    )
    rustc_vv = subprocess.check_output(["rustc", "-vV"], env=env, text=True)
    src_rust = rustc_sysroot / "lib" / "rustlib" / "src" / "rust"
    if not (src_rust / "library" / "std" / "Cargo.toml").is_file():
        print(f"prepare_rust_std.py: rust-src not found at {src_rust}", file=sys.stderr)
        return 1

    self_hash = hashlib.sha256(pathlib.Path(__file__).read_bytes()).hexdigest()[:16]
    stamp_val = f"{SCRIPT_Version}:{self_hash}:{rustc_vv.strip()}"
    stamp_file = out_root / ".mind_rust_std_stamp"

    if stamp_file.is_file() and stamp_file.read_text(encoding="utf-8") == stamp_val:
        if args.print_root:
            print(out_root)
        return 0

    tmp_root = out_root.parent / f".rust-src-mind-tmp-{os.getpid()}"
    if tmp_root.exists():
        shutil.rmtree(tmp_root)
    tmp_root.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(src_rust / "library", tmp_root / "library", symlinks=True)

    std_src = tmp_root / "library" / "std" / "src"
    sys_dir = std_src / "sys"
    replace_once(
        std_src / "lib.rs",
        """#![cfg_attr(not(restricted_std), stable(feature = "rust1", since = "1.0.0"))]
#![cfg_attr(
    restricted_std,
    unstable(
        feature = "restricted_std",
        issue = "none",
        reason = "You have attempted to use a standard library built for a platform that it doesn't \\
            know how to support. Consider building it for a known environment, disabling it with \\
            `#![no_std]` or overriding this warning by enabling this feature."
    )
)]""",
        '#![stable(feature = "rust1", since = "1.0.0")]',
    )
    replace_once(
        tmp_root / "library" / "std" / "build.rs",
        '|| target_os == "vexos"',
        '|| target_os == "vexos"\n        || target_os == "mind"',
    )
    replace_once(
        tmp_root / "library" / "std" / "Cargo.toml",
        "    'cfg(target_has_reliable_f128_math)',\n]",
        "    'cfg(target_has_reliable_f128_math)',\n    'cfg(target_os, values(\"mind\"))',\n]",
    )

    # Expose `std::os::fd` and `std::os::unix` subset + `OsStrMindExt` on `target_os = "mind"`.
    replace_once(
        std_src / "os" / "mod.rs",
        '    target_os = "motor",\n    doc\n))]',
        '    target_os = "motor",\n    target_os = "mind",\n    doc\n))]',
    )
    replace_once(
        std_src / "os" / "fd" / "mod.rs",
        '#[cfg(not(target_os = "trusty"))]\nmod net;',
        '#[cfg(not(any(target_os = "trusty", target_os = "mind")))]\nmod net;',
    )
    replace_once(
        std_src / "os" / "fd" / "raw.rs",
        '#[cfg(target_os = "motor")]\nuse super::owned::OwnedFd;',
        '#[cfg(any(target_os = "motor", target_os = "mind"))]\nuse super::owned::OwnedFd;',
    )
    replace_once(
        std_src / "os" / "fd" / "owned.rs",
        '    target_os = "trusty",\n    target_os = "motor"\n)))]\nuse crate::sys::cvt;',
        '    target_os = "trusty",\n    target_os = "motor",\n    target_os = "mind"\n)))]\nuse crate::sys::cvt;',
    )
    replace_once(
        std_src / "os" / "fd" / "owned.rs",
        '        target_os = "trusty",\n        target_os = "motor"\n    )))]\n    #[stable(feature = "io_safety", since = "1.63.0")]\n    pub fn try_clone_to_owned(&self) -> io::Result<OwnedFd> {',
        '        target_os = "trusty",\n        target_os = "motor",\n        target_os = "mind"\n    )))]\n    #[stable(feature = "io_safety", since = "1.63.0")]\n    pub fn try_clone_to_owned(&self) -> io::Result<OwnedFd> {',
    )
    replace_once(
        std_src / "os" / "fd" / "owned.rs",
        '    #[cfg(target_os = "motor")]\n    #[stable(feature = "io_safety", since = "1.63.0")]\n    pub fn try_clone_to_owned(&self) -> io::Result<OwnedFd> {\n        let fd = moto_rt::fs::duplicate(self.as_raw_fd()).map_err(crate::sys::map_motor_error)?;\n        Ok(unsafe { OwnedFd::from_raw_fd(fd) })\n    }',
        '    #[cfg(target_os = "motor")]\n    #[stable(feature = "io_safety", since = "1.63.0")]\n    pub fn try_clone_to_owned(&self) -> io::Result<OwnedFd> {\n        let fd = moto_rt::fs::duplicate(self.as_raw_fd()).map_err(crate::sys::map_motor_error)?;\n        Ok(unsafe { OwnedFd::from_raw_fd(fd) })\n    }\n\n    #[cfg(target_os = "mind")]\n    #[stable(feature = "io_safety", since = "1.63.0")]\n    pub fn try_clone_to_owned(&self) -> io::Result<OwnedFd> {\n        let fd = unsafe { libc::fcntl(self.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 3) };\n        if fd < 0 { Err(io::Error::last_os_error()) } else { Ok(unsafe { OwnedFd::from_raw_fd(fd) }) }\n    }',
    )
    owned_path = std_src / "os" / "fd" / "owned.rs"
    owned_txt = owned_path.read_text(encoding="utf-8")
    for net_ty in ("TcpStream", "TcpListener", "UdpSocket"):
        for pat in (
            f'#[cfg(not(target_os = "trusty"))]\nimpl AsFd for crate::net::{net_ty}',
            f'#[cfg(not(target_os = "trusty"))]\nimpl From<crate::net::{net_ty}> for OwnedFd',
            f'#[cfg(not(target_os = "trusty"))]\nimpl From<OwnedFd> for crate::net::{net_ty}',
        ):
            if pat not in owned_txt:
                raise RuntimeError(f"owned.rs: expected pattern not found: {pat}")
            owned_txt = owned_txt.replace(
                pat,
                pat.replace(
                    '#[cfg(not(target_os = "trusty"))]',
                    '#[cfg(not(any(target_os = "trusty", target_os = "mind"))))]'.replace("))))", ")))"),
                ),
                1,
            )
    owned_path.write_text(owned_txt, encoding="utf-8")

    (std_src / "os" / "mind_unix.rs").write_text(OS_UNIX_MIND_RS, encoding="utf-8")
    os_mod = std_src / "os" / "mod.rs"
    os_mod_txt = os_mod.read_text(encoding="utf-8")
    os_mod.write_text(
        os_mod_txt
        + """
#[cfg(all(not(doc), target_os = "mind"))]
#[path = "mind_unix.rs"]
#[stable(feature = "rust1", since = "1.0.0")]
pub mod unix;

#[cfg(target_os = "mind")]
pub(crate) mod mind_ext_bytes {
    use crate::ffi::OsStr;
    pub(crate) trait OsStrMindExt {
        fn from_mind_bytes(b: &[u8]) -> &Self;
    }
    impl OsStrMindExt for OsStr {
        fn from_mind_bytes(b: &[u8]) -> &Self {
            unsafe { OsStr::from_encoded_bytes_unchecked(b) }
        }
    }
}
""",
        encoding="utf-8",
    )

    # 1. alloc
    (sys_dir / "alloc" / "mind.rs").write_text(ALLOC_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "alloc" / "mod.rs",
        '    target_os = "zkvm" => {\n        mod zkvm;\n        use zkvm as imp;\n    }\n}',
        '    target_os = "zkvm" => {\n        mod zkvm;\n        use zkvm as imp;\n    }\n    target_os = "mind" => {\n        mod mind;\n        use mind as imp;\n    }\n}',
    )

    # 2. io/error
    (sys_dir / "io" / "error" / "mind.rs").write_text(ERROR_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "io" / "error" / "mod.rs",
        '    any(target_os = "vexos", target_family = "wasm", target_os = "zkvm", target_os = "trusty") => {',
        '    target_os = "mind" => {\n        mod mind;\n        pub use mind::*;\n    }\n    any(target_os = "vexos", target_family = "wasm", target_os = "zkvm", target_os = "trusty") => {',
    )

    # 3. random
    (sys_dir / "random" / "mind.rs").write_text(RANDOM_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "random" / "mod.rs",
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::fill_bytes;\n    }',
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::fill_bytes;\n    }\n    target_os = "mind" => {\n        mod mind;\n        pub use mind::fill_bytes;\n    }',
    )

    # 4. stdio
    (sys_dir / "stdio" / "mind.rs").write_text(STDIO_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "stdio" / "mod.rs",
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::*;\n    }',
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::*;\n    }\n    target_os = "mind" => {\n        mod mind;\n        pub use mind::*;\n    }',
    )

    # 5. time
    (sys_dir / "time" / "mind.rs").write_text(TIME_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "time" / "mod.rs",
        '    target_os = "xous" => {\n        mod xous;\n        use xous as imp;\n    }',
        '    target_os = "xous" => {\n        mod xous;\n        use xous as imp;\n    }\n    target_os = "mind" => {\n        mod mind;\n        use mind as imp;\n    }',
    )

    # 6. args
    (sys_dir / "args" / "mind.rs").write_text(ARGS_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "args" / "mod.rs",
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::*;\n    }',
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::*;\n    }\n    target_os = "mind" => {\n        mod mind;\n        pub use mind::*;\n    }',
    )

    # 7. env
    (sys_dir / "env" / "mind.rs").write_text(ENV_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "env" / "mod.rs",
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::*;\n    }',
        '    target_os = "zkvm" => {\n        mod zkvm;\n        pub use zkvm::*;\n    }\n    target_os = "mind" => {\n        mod mind;\n        pub use mind::*;\n    }',
    )

    # 8. paths
    (sys_dir / "paths" / "mind.rs").write_text(PATHS_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "paths" / "mod.rs",
        '    target_os = "windows" => {\n        mod windows;\n        use windows as imp;\n    }',
        '    target_os = "windows" => {\n        mod windows;\n        use windows as imp;\n    }\n    target_os = "mind" => {\n        mod mind;\n        use mind as imp;\n    }',
    )

    # 9. fs
    (sys_dir / "fs" / "mind.rs").write_text(FS_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "fs" / "mod.rs",
        '    target_os = "vexos" => {\n        mod vexos;\n        use vexos as imp;\n    }',
        '    target_os = "vexos" => {\n        mod vexos;\n        use vexos as imp;\n    }\n    target_os = "mind" => {\n        mod mind;\n        use mind as imp;\n    }',
    )

    # 10. fd, pipe, and is_terminal
    (sys_dir / "fd" / "mind.rs").write_text(FD_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "fd" / "mod.rs",
        '    target_os = "motor" => {\n        mod motor;\n        pub use motor::*;\n    }',
        '    target_os = "motor" => {\n        mod motor;\n        pub use motor::*;\n    }\n    target_os = "mind" => {\n        mod mind;\n        pub use mind::*;\n    }',
    )
    (sys_dir / "pipe" / "mind.rs").write_text(PIPE_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "pipe" / "mod.rs",
        '    target_os = "motor" => {\n        mod motor;\n        pub use motor::{Pipe, pipe};\n    }',
        '    target_os = "motor" => {\n        mod motor;\n        pub use motor::{Pipe, pipe};\n    }\n    target_os = "mind" => {\n        mod mind;\n        pub use mind::{Pipe, pipe};\n    }',
    )
    replace_once(
        sys_dir / "io" / "mod.rs",
        '        any(target_family = "unix", target_os = "wasi") => {',
        '        any(target_family = "unix", target_os = "wasi", target_os = "mind") => {',
    )

    # 11. Native ELF `PT_TLS` thread_local (`target_thread_local` + `__cxa_thread_atexit_impl` guard, 650-KRN-0354)
    (sys_dir / "thread_local" / "guard" / "mind.rs").write_text(GUARD_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "thread_local" / "mod.rs",
        '        target_os = "solid_asp3" => {\n            mod solid;\n            pub(crate) use solid::enable;\n        }',
        '        target_os = "solid_asp3" => {\n            mod solid;\n            pub(crate) use solid::enable;\n        }\n        target_os = "mind" => {\n            mod mind;\n            pub(crate) use mind::enable;\n        }',
    )

    # 12. Futex synchronization (`Mutex`, `Condvar`, `RwLock`, `Once`, `Parker`, 650-KRN-0355)
    (sys_dir / "sync" / "futex" / "mind.rs").write_text(FUTEX_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "sync" / "futex" / "mod.rs",
        '    target_os = "hermit" => {\n        mod hermit;\n        pub use hermit::*;\n    }',
        '    target_os = "hermit" => {\n        mod hermit;\n        pub use hermit::*;\n    }\n    target_os = "mind" => {\n        mod mind;\n        pub use mind::*;\n    }',
    )
    for sync_sub in ("mutex", "condvar", "rwlock", "once", "thread_parking"):
        replace_once(
            sys_dir / "sync" / sync_sub / "mod.rs",
            '        target_os = "hermit",\n',
            '        target_os = "hermit",\n        target_os = "mind",\n',
        )

    # 13. Preemptive `std::thread` over `pthread_create` / `pthread_join` (650-KRN-0355) & `process::id()`
    (sys_dir / "thread" / "mind.rs").write_text(THREAD_MIND_RS, encoding="utf-8")
    replace_once(
        sys_dir / "thread" / "mod.rs",
        '    target_os = "xous" => {\n        mod xous;',
        '    target_os = "mind" => {\n        mod mind;\n        pub use mind::{DEFAULT_MIN_STACK_SIZE, Thread, available_parallelism, current_os_id, set_name, sleep, yield_now};\n    }\n    target_os = "xous" => {\n        mod xous;',
    )
    replace_once(
        sys_dir / "process" / "unsupported.rs",
        '    #[allow(dead_code)] // This variant exists only for the Debug impl\n    InheritFile(File),\n}',
        '    #[allow(dead_code)] // This variant exists only for the Debug impl\n    InheritFile(File),\n    #[allow(dead_code)]\n    FromPipe(ChildPipe),\n}',
    )
    replace_once(
        sys_dir / "process" / "unsupported.rs",
        'impl From<ChildPipe> for Stdio {\n    fn from(pipe: ChildPipe) -> Stdio {\n        pipe.diverge()\n    }\n}',
        'impl From<ChildPipe> for Stdio {\n    fn from(pipe: ChildPipe) -> Stdio {\n        Stdio::FromPipe(pipe)\n    }\n}',
    )
    replace_once(
        sys_dir / "process" / "unsupported.rs",
        'pub fn read_output(\n    out: ChildPipe,\n    _stdout: &mut Vec<u8>,\n    _err: ChildPipe,\n    _stderr: &mut Vec<u8>,\n) -> io::Result<()> {\n    match out.diverge() {}\n}\n\npub fn getpid() -> u32 {\n    panic!("no pids on this platform")\n}',
        'pub fn read_output(\n    _out: ChildPipe,\n    _stdout: &mut Vec<u8>,\n    _err: ChildPipe,\n    _stderr: &mut Vec<u8>,\n) -> io::Result<()> {\n    unsupported()\n}\n\npub fn getpid() -> u32 {\n    #[cfg(target_os = "mind")]\n    { unsafe { libc::getpid() as u32 } }\n    #[cfg(not(target_os = "mind"))]\n    { panic!("no pids on this platform") }\n}',
    )

    # 14. Patch vendored `libc` inside `rust-src`, point `std` at it directly, AND stage `libc-patch` (`version = "0.2.190"`)
    vendor_dir = tmp_root / "library" / "vendor"
    libc_dirs = sorted(vendor_dir.glob("libc-*"))
    if not libc_dirs:
        raise RuntimeError(f"no libc-* directory found under {vendor_dir}")
    libc_src = libc_dirs[0]
    replace_once(
        tmp_root / "library" / "std" / "Cargo.toml",
        'libc = { version = "',
        f'libc = {{ path = "../vendor/{libc_src.name}", version = "',
    )
    (libc_src / "src" / "mind.rs").write_text(MIND_LIBC_RS, encoding="utf-8")
    replace_once(
        libc_src / "src" / "lib.rs",
        "#![allow(unsafe_op_in_unsafe_fn)]",
        "#![allow(unsafe_op_in_unsafe_fn, unexpected_cfgs)]",
    )
    replace_once(
        libc_src / "src" / "lib.rs",
        "    } else {\n        // non-supported targets: empty...\n    }",
        '    } else if #[cfg(target_os = "mind")] {\n        mod mind;\n        pub use crate::mind::*;\n    } else {\n        // non-supported targets: empty...\n    }',
    )

    libc_patch = tmp_root / "libc-patch"
    shutil.copytree(libc_src, libc_patch, symlinks=True)
    cargo_toml = libc_patch / "Cargo.toml"
    ct_txt = cargo_toml.read_text(encoding="utf-8")
    ct_txt = ct_txt.replace('version = "0.2.189"', 'version = "0.2.190"', 1)
    cargo_toml.write_text(ct_txt, encoding="utf-8")

    stamp_tmp = tmp_root / ".mind_rust_std_stamp"
    stamp_tmp.write_text(stamp_val, encoding="utf-8")

    if out_root.exists():
        shutil.rmtree(out_root)
    tmp_root.rename(out_root)

    if args.print_root:
        print(out_root)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
