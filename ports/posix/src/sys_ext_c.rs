//! Extended POSIX process, terminal, resource-limit, password-entry, and filesystem `*at` helpers for ported
//! C/C++23 applications (`650-DEV-0017`, `650-DEV-0018`). `wait`/`waitpid` collect exit notices from watched package
//! helpers (`loader.wit` `1.13.0` `watch`, `<sys/mind_helper.h>`) without ambient `SLOT_CONTROL`; arbitrary ambient
//! `posix_spawn*` and filesystem links (`symlink`, `link`) fail honestly with `ENOSYS` (`MC-3.11`, `MC-12.3`).

use core::ffi::{c_char, c_int, c_uint, c_ulong, c_ushort, c_void};
use core::ptr;
use crate::errno_c::{fail, fail_i32, EBADF, EFAULT, EINVAL, ENOENT, ENOSYS, ENOTTY};
use crate::fd::{
    clone_fd_kind, fstat, rename, stat, DescKind, Stat, AT_FDCWD, F_GETFL, F_SETFL, MAX_FDS, O_NONBLOCK,
};
use crate::string_c::c_str_slice;
use crate::time_c::{Timespec, Timeval};

pub const RLIMIT_STACK: c_int = 3;
pub const RLIMIT_CORE: c_int = 4;
pub const RLIMIT_NOFILE: c_int = 7;
pub const RLIMIT_AS: c_int = 9;
pub const RLIM_INFINITY: u64 = u64::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rlimit {
    pub rlim_cur: u64,
    pub rlim_max: u64,
}

#[no_mangle]
pub unsafe extern "C" fn getrlimit(resource: c_int, rlim: *mut Rlimit) -> c_int {
    if rlim.is_null() {
        return fail_i32(EFAULT);
    }
    match resource {
        RLIMIT_NOFILE => {
            *rlim = Rlimit { rlim_cur: MAX_FDS as u64, rlim_max: MAX_FDS as u64 };
            0
        }
        RLIMIT_STACK => {
            *rlim = Rlimit { rlim_cur: 8 * 1024 * 1024, rlim_max: 8 * 1024 * 1024 };
            0
        }
        RLIMIT_CORE => {
            *rlim = Rlimit { rlim_cur: 0, rlim_max: 0 };
            0
        }
        RLIMIT_AS => {
            *rlim = Rlimit { rlim_cur: 1024 * 1024 * 1024, rlim_max: 1024 * 1024 * 1024 };
            0
        }
        _ => fail_i32(EINVAL),
    }
}

#[no_mangle]
pub unsafe extern "C" fn setrlimit(resource: c_int, rlim: *const Rlimit) -> c_int {
    if rlim.is_null() {
        return fail_i32(EFAULT);
    }
    match resource {
        RLIMIT_NOFILE | RLIMIT_STACK | RLIMIT_CORE | RLIMIT_AS => 0,
        _ => fail_i32(EINVAL),
    }
}

pub const TIOCGWINSZ: c_ulong = 0x5413;
pub const TIOCSWINSZ: c_ulong = 0x5414;
pub const FIONREAD: c_ulong = 0x541B;
pub const FIONBIO: c_ulong = 0x5421;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Winsize {
    pub ws_row: c_ushort,
    pub ws_col: c_ushort,
    pub ws_xpixel: c_ushort,
    pub ws_ypixel: c_ushort,
}

#[no_mangle]
pub unsafe extern "C" fn ioctl(fd: c_int, request: c_ulong, mut args: ...) -> c_int {
    let Some(kind) = clone_fd_kind(fd) else {
        return fail_i32(EBADF);
    };
    match request {
        TIOCGWINSZ => {
            let ws = args.next_arg::<*mut Winsize>();
            if ws.is_null() {
                return fail_i32(EFAULT);
            }
            match kind {
                DescKind::ConsoleIn | DescKind::ConsoleOut => {
                    *ws = Winsize { ws_row: 25, ws_col: 80, ws_xpixel: 640, ws_ypixel: 400 };
                    0
                }
                _ => fail_i32(ENOTTY),
            }
        }
        TIOCSWINSZ => match kind {
            DescKind::ConsoleIn | DescKind::ConsoleOut => 0,
            _ => fail_i32(ENOTTY),
        },
        FIONREAD => {
            let out = args.next_arg::<*mut c_int>();
            if out.is_null() {
                return fail_i32(EFAULT);
            }
            let avail = match kind {
                DescKind::PipeRead { pipe, .. } => pipe.inner.lock().0.readable_bytes() as c_int,
                DescKind::UnixPair { rx, .. } => rx.inner.lock().0.readable_bytes() as c_int,
                DescKind::CrossIpc(end) => end.readable_bytes() as c_int,
                DescKind::Socket(s) => s.lock().rx_buf.len() as c_int,
                _ => 0,
            };
            *out = avail;
            0
        }
        FIONBIO => {
            let flag_ptr = args.next_arg::<*const c_int>();
            if flag_ptr.is_null() {
                return fail_i32(EFAULT);
            }
            let cur = crate::fd::fcntl(fd, F_GETFL);
            if cur < 0 {
                return cur;
            }
            let next = if *flag_ptr != 0 { cur | O_NONBLOCK } else { cur & !O_NONBLOCK };
            crate::fd::fcntl(fd, F_SETFL, next)
        }
        _ => fail_i32(ENOTTY),
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Termios {
    pub c_iflag: u32,
    pub c_oflag: u32,
    pub c_cflag: u32,
    pub c_lflag: u32,
    pub c_line: u8,
    pub c_cc: [u8; 32],
    pub c_ispeed: u32,
    pub c_ospeed: u32,
}

#[no_mangle]
pub unsafe extern "C" fn tcgetattr(fd: c_int, termios_p: *mut Termios) -> c_int {
    if termios_p.is_null() {
        return fail_i32(EFAULT);
    }
    let Some(kind) = clone_fd_kind(fd) else {
        return fail_i32(EBADF);
    };
    match kind {
        DescKind::ConsoleIn | DescKind::ConsoleOut => {
            *termios_p = Termios::default();
            0
        }
        _ => fail_i32(ENOTTY),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tcsetattr(fd: c_int, _optional_actions: c_int, termios_p: *const Termios) -> c_int {
    if termios_p.is_null() {
        return fail_i32(EFAULT);
    }
    let Some(kind) = clone_fd_kind(fd) else {
        return fail_i32(EBADF);
    };
    match kind {
        DescKind::ConsoleIn | DescKind::ConsoleOut => 0,
        _ => fail_i32(ENOTTY),
    }
}

#[no_mangle]
pub unsafe extern "C" fn cfmakeraw(termios_p: *mut Termios) {
    if !termios_p.is_null() {
        (*termios_p).c_iflag = 0;
        (*termios_p).c_oflag = 0;
        (*termios_p).c_lflag = 0;
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Utimbuf {
    pub actime: i64,
    pub modtime: i64,
}

#[no_mangle]
pub unsafe extern "C" fn utime(filename: *const c_char, _times: *const Utimbuf) -> c_int {
    let mut st = Stat::default();
    stat(filename, &mut st)
}

#[no_mangle]
pub unsafe extern "C" fn utimes(filename: *const c_char, _times: *const Timeval) -> c_int {
    let mut st = Stat::default();
    stat(filename, &mut st)
}

#[no_mangle]
pub unsafe extern "C" fn utimensat(dirfd: c_int, pathname: *const c_char, _times: *const Timespec, flags: c_int) -> c_int {
    let mut st = Stat::default();
    fstatat(dirfd, pathname, &mut st, flags)
}

#[no_mangle]
pub extern "C" fn tzset() {}

#[no_mangle]
pub extern "C" fn alarm(_seconds: c_uint) -> c_uint {
    0
}

#[no_mangle]
pub extern "C" fn setpwent() {}

#[no_mangle]
pub extern "C" fn endpwent() {}

#[no_mangle]
pub extern "C" fn getpwent() -> *mut Passwd {
    ptr::null_mut()
}

#[no_mangle]
pub extern "C" fn sched_yield() -> c_int {
    mind::time::sleep(0);
    0
}

#[repr(C)]
pub struct Passwd {
    pub pw_name: *mut c_char,
    pub pw_passwd: *mut c_char,
    pub pw_uid: c_uint,
    pub pw_gid: c_uint,
    pub pw_gecos: *mut c_char,
    pub pw_dir: *mut c_char,
    pub pw_shell: *mut c_char,
}

static PW_NAME: &[u8] = b"mind\0";
static PW_PASS: &[u8] = b"x\0";
static PW_DIR: &[u8] = b"/ram\0";
static PW_SHELL: &[u8] = b"/shell\0";

static mut STATIC_PW: Passwd = Passwd {
    pw_name: ptr::null_mut(),
    pw_passwd: ptr::null_mut(),
    pw_uid: 0,
    pw_gid: 0,
    pw_gecos: ptr::null_mut(),
    pw_dir: ptr::null_mut(),
    pw_shell: ptr::null_mut(),
};

unsafe fn init_static_pw() -> *mut Passwd {
    STATIC_PW.pw_name = PW_NAME.as_ptr() as *mut c_char;
    STATIC_PW.pw_passwd = PW_PASS.as_ptr() as *mut c_char;
    STATIC_PW.pw_uid = 0;
    STATIC_PW.pw_gid = 0;
    STATIC_PW.pw_gecos = PW_NAME.as_ptr() as *mut c_char;
    STATIC_PW.pw_dir = PW_DIR.as_ptr() as *mut c_char;
    STATIC_PW.pw_shell = PW_SHELL.as_ptr() as *mut c_char;
    &raw mut STATIC_PW
}

#[no_mangle]
pub unsafe extern "C" fn getpwuid(uid: c_uint) -> *mut Passwd {
    if uid == 0 {
        init_static_pw()
    } else {
        ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn getpwnam(name: *const c_char) -> *mut Passwd {
    match c_str_slice(name) {
        Some("mind" | "root") => init_static_pw(),
        _ => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn getpwuid_r(
    uid: c_uint,
    pwd: *mut Passwd,
    _buf: *mut c_char,
    _buflen: usize,
    result: *mut *mut Passwd,
) -> c_int {
    if pwd.is_null() || result.is_null() {
        return EFAULT;
    }
    if uid == 0 {
        let src = &*init_static_pw();
        *pwd = Passwd {
            pw_name: src.pw_name,
            pw_passwd: src.pw_passwd,
            pw_uid: 0,
            pw_gid: 0,
            pw_gecos: src.pw_gecos,
            pw_dir: src.pw_dir,
            pw_shell: src.pw_shell,
        };
        *result = pwd;
        0
    } else {
        *result = ptr::null_mut();
        ENOENT
    }
}

#[no_mangle]
pub unsafe extern "C" fn fstatat(dirfd: c_int, pathname: *const c_char, statbuf: *mut Stat, _flags: c_int) -> c_int {
    if statbuf.is_null() || pathname.is_null() {
        return fail_i32(EFAULT);
    }
    let Some(raw) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    if raw.is_empty() && dirfd >= 0 {
        return fstat(dirfd, statbuf);
    }
    if dirfd == AT_FDCWD || raw.starts_with('/') {
        return stat(pathname, statbuf);
    }
    let Some(kind) = clone_fd_kind(dirfd) else {
        return fail_i32(EBADF);
    };
    let base = match kind {
        DescKind::Dir(d) => d.lock().path.clone(),
        DescKind::File(f) => f.lock().path.clone(),
        _ => return fail_i32(EBADF),
    };
    let Ok(resolved) = crate::path_util::resolve_path(&base, raw) else {
        return fail_i32(EINVAL);
    };
    let Ok(cstr) = alloc::ffi::CString::new(crate::path_util::to_posix_display(&resolved)) else {
        return fail_i32(EINVAL);
    };
    stat(cstr.as_ptr(), statbuf)
}

#[no_mangle]
pub unsafe extern "C" fn renameat(
    olddirfd: c_int,
    oldpath: *const c_char,
    newdirfd: c_int,
    newpath: *const c_char,
) -> c_int {
    if olddirfd == AT_FDCWD && newdirfd == AT_FDCWD {
        return rename(oldpath, newpath);
    }
    fail_i32(ENOSYS)
}

#[no_mangle]
pub unsafe extern "C" fn readlink(_pathname: *const c_char, _buf: *mut c_char, _bufsiz: usize) -> isize {
    fail(EINVAL)
}

#[no_mangle]
pub unsafe extern "C" fn readlinkat(
    _dirfd: c_int,
    _pathname: *const c_char,
    _buf: *mut c_char,
    _bufsiz: usize,
) -> isize {
    fail(EINVAL)
}

#[no_mangle]
pub unsafe extern "C" fn symlink(_target: *const c_char, _linkpath: *const c_char) -> c_int {
    fail_i32(ENOSYS)
}

#[no_mangle]
pub unsafe extern "C" fn link(_oldpath: *const c_char, _newpath: *const c_char) -> c_int {
    fail_i32(ENOSYS)
}

#[no_mangle]
pub unsafe extern "C" fn chown(pathname: *const c_char, _owner: c_uint, _group: c_uint) -> c_int {
    let mut st = Stat::default();
    stat(pathname, &mut st)
}

#[no_mangle]
pub unsafe extern "C" fn lchown(pathname: *const c_char, owner: c_uint, group: c_uint) -> c_int {
    chown(pathname, owner, group)
}

#[no_mangle]
pub extern "C" fn fchown(fd: c_int, _owner: c_uint, _group: c_uint) -> c_int {
    let mut st = Stat::default();
    unsafe { fstat(fd, &mut st) }
}

#[no_mangle]
pub unsafe extern "C" fn waitpid(pid: c_int, wstatus: *mut c_int, options: c_int) -> c_int {
    crate::helper_c::waitpid_impl(pid, wstatus, options)
}

#[no_mangle]
pub unsafe extern "C" fn wait(wstatus: *mut c_int) -> c_int {
    waitpid(-1, wstatus, 0)
}

#[repr(C)]
pub struct PosixSpawnFileActions {
    pub _opaque: usize,
}

#[repr(C)]
pub struct PosixSpawnAttr {
    pub _opaque: usize,
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawn_file_actions_init(fa: *mut PosixSpawnFileActions) -> c_int {
    if fa.is_null() {
        return EINVAL;
    }
    (*fa)._opaque = 0;
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawn_file_actions_destroy(fa: *mut PosixSpawnFileActions) -> c_int {
    if fa.is_null() { EINVAL } else { 0 }
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawn_file_actions_addclose(_fa: *mut PosixSpawnFileActions, _fd: c_int) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawn_file_actions_adddup2(
    _fa: *mut PosixSpawnFileActions,
    _fd: c_int,
    _newfd: c_int,
) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawn_file_actions_addopen(
    _fa: *mut PosixSpawnFileActions,
    _fd: c_int,
    _path: *const c_char,
    _oflag: c_int,
    _mode: u32,
) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawn_file_actions_addchdir_np(
    _fa: *mut PosixSpawnFileActions,
    _path: *const c_char,
) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawnattr_init(attr: *mut PosixSpawnAttr) -> c_int {
    if attr.is_null() {
        return EINVAL;
    }
    (*attr)._opaque = 0;
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawnattr_destroy(attr: *mut PosixSpawnAttr) -> c_int {
    if attr.is_null() { EINVAL } else { 0 }
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawnattr_setflags(_attr: *mut PosixSpawnAttr, _flags: i16) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawnattr_setsigdefault(_attr: *mut PosixSpawnAttr, _sigdefault: *const c_void) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawnattr_setsigmask(_attr: *mut PosixSpawnAttr, _sigmask: *const c_void) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawnattr_setpgroup(_attr: *mut PosixSpawnAttr, _pgroup: c_int) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawn(
    _pid: *mut c_int,
    _path: *const c_char,
    _file_actions: *const PosixSpawnFileActions,
    _attrp: *const PosixSpawnAttr,
    _argv: *const *mut c_char,
    _envp: *const *mut c_char,
) -> c_int {
    ENOSYS
}

#[no_mangle]
pub unsafe extern "C" fn posix_spawnp(
    _pid: *mut c_int,
    _file: *const c_char,
    _file_actions: *const PosixSpawnFileActions,
    _attrp: *const PosixSpawnAttr,
    _argv: *const *mut c_char,
    _envp: *const *mut c_char,
) -> c_int {
    ENOSYS
}
