//! File descriptor table (`0/1/2` console, `VfsFile`, `VfsDir`, `Pipe`, `NetSocket`), filesystem calls over `mind::fs`
//! and process identity queries (650-DEV-0002 Phase A).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{RefCell, UnsafeCell};
use core::ffi::{c_char, c_int, c_long, c_uint, c_void};
use core::ptr;
use mind::abi::{SLOT_NETWORK, SYSCALL_READ_INPUT};
use mind::fs::{self, Dir, File, MODE_CREATE, MODE_NEW, MODE_TRUNCATE, MODE_WRITE};
use mind::idl::socket;
use mind::ipc::Endpoint;
use mind::mem::Pages;
use crate::arena::PAGE_SIZE;
use crate::errno_c::{
    fail, fail_i32, set_errno, EACCES, EAGAIN, EBADF, EEXIST, EFAULT, EFBIG, EINVAL, EIO, EISDIR, EMFILE, ENAMETOOLONG,
    ENOENT, ENOMEM, ENOSPC, ENOSYS, ENOTDIR, ENOTEMPTY, ENOTTY, EPIPE, EROFS, ESPIPE, EXDEV,
};
use crate::path_util::{resolve_path, to_posix_display};
use crate::pipe_buf::{PipeBuffer, PipeOutcome};
use crate::string_c::c_str_slice;

pub const MAX_FDS: usize = 256;

pub const O_RDONLY: c_int = 0;
pub const O_WRONLY: c_int = 1;
pub const O_RDWR: c_int = 2;
pub const O_ACCMODE: c_int = 3;
pub const O_CREAT: c_int = 0x0040;
pub const O_EXCL: c_int = 0x0080;
pub const O_TRUNC: c_int = 0x0200;
pub const O_APPEND: c_int = 0x0400;
pub const O_NONBLOCK: c_int = 0x0800;
pub const O_DIRECTORY: c_int = 0x10000;
pub const O_CLOEXEC: c_int = 0x80000;

pub const AT_FDCWD: c_int = -100;
pub const AT_REMOVEDIR: c_int = 0x200;

pub const F_DUPFD: c_int = 0;
pub const F_GETFD: c_int = 1;
pub const F_SETFD: c_int = 2;
pub const F_GETFL: c_int = 3;
pub const F_SETFL: c_int = 4;
pub const F_GETLK: c_int = 5;
pub const F_SETLK: c_int = 6;
pub const F_SETLKW: c_int = 7;
pub const F_DUPFD_CLOEXEC: c_int = 1030;
pub const FD_CLOEXEC: c_int = 1;

pub const F_RDLCK: i16 = 0;
pub const F_WRLCK: i16 = 1;
pub const F_UNLCK: i16 = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Flock {
    pub l_type: i16,
    pub l_whence: i16,
    pub l_start: i64,
    pub l_len: i64,
    pub l_pid: c_int,
}

pub const SEEK_SET: c_int = 0;
pub const SEEK_CUR: c_int = 1;
pub const SEEK_END: c_int = 2;

pub const S_IFMT: u32 = 0o170000;
pub const S_IFDIR: u32 = 0o040000;
pub const S_IFCHR: u32 = 0o020000;
pub const S_IFIFO: u32 = 0o010000;
pub const S_IFREG: u32 = 0o100000;
pub const S_IFSOCK: u32 = 0o140000;

pub const DT_UNKNOWN: u8 = 0;
pub const DT_DIR: u8 = 4;
pub const DT_REG: u8 = 8;

/// Architecture-independent `struct stat` matching `ports/posix/include/sys/stat.h`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stat {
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
#[derive(Clone, Copy)]
pub struct Dirent {
    pub d_ino: u64,
    pub d_type: u8,
    pub d_name: [c_char; 256],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Iovec {
    pub iov_base: *mut c_void,
    pub iov_len: usize,
}

pub struct OpenVfsFile {
    pub path: String,
    pub flags: c_int,
    pub offset: usize,
    pub file: File,
    pub locks: Vec<(u64, u64, i16)>,
}

#[derive(Clone)]
pub struct DirItem {
    pub name: String,
    pub is_dir: bool,
    pub ino: u64,
}

pub struct OpenVfsDir {
    pub path: String,
    pub items: Vec<DirItem>,
    pub index: usize,
    pub current: Dirent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SockProto {
    Tcp,
    Udp,
}

pub struct NetSocketState {
    pub proto: SockProto,
    pub handle: Option<u32>,
    pub flags: c_int,
    pub local_port: u16,
    pub peer: Option<(u32, u16)>, // host-order IPv4, host-order port
    pub listening: bool,
    pub connecting: bool,
    pub eof: bool,
    pub rx_buf: VecDeque<u8>,
    pub udp_queue: VecDeque<(u32, u16, Vec<u8>)>,
    pub recv_timeout_ms: Option<u32>,
}

#[derive(Clone)]
pub enum DescKind {
    ConsoleIn,
    ConsoleOut,
    File(Rc<RefCell<OpenVfsFile>>),
    Dir(Rc<RefCell<OpenVfsDir>>),
    PipeRead { pipe: Rc<RefCell<PipeBuffer>>, flags: c_int },
    PipeWrite { pipe: Rc<RefCell<PipeBuffer>>, flags: c_int },
    UnixPair { rx: Rc<RefCell<PipeBuffer>>, tx: Rc<RefCell<PipeBuffer>>, flags: c_int },
    Socket(Rc<RefCell<NetSocketState>>),
}

#[derive(Clone)]
pub struct FdEntry {
    pub kind: DescKind,
    pub cloexec: bool,
}

pub struct PosixIoState {
    pub cwd: String,
    pub umask_bits: u32,
    pub fds: [Option<FdEntry>; MAX_FDS],
}

impl PosixIoState {
    fn new() -> Self {
        const NONE: Option<FdEntry> = None;
        let mut fds = [NONE; MAX_FDS];
        fds[0] = Some(FdEntry { kind: DescKind::ConsoleIn, cloexec: false });
        fds[1] = Some(FdEntry { kind: DescKind::ConsoleOut, cloexec: false });
        fds[2] = Some(FdEntry { kind: DescKind::ConsoleOut, cloexec: false });
        Self { cwd: String::from("ram:"), umask_bits: 0o022, fds }
    }

    pub fn alloc_fd(&mut self, min_fd: usize, entry: FdEntry) -> Result<c_int, c_int> {
        for fd in min_fd..MAX_FDS {
            if self.fds[fd].is_none() {
                self.fds[fd] = Some(entry);
                return Ok(fd as c_int);
            }
        }
        Err(EMFILE)
    }

    pub fn get(&self, fd: c_int) -> Option<&FdEntry> {
        if fd < 0 {
            return None;
        }
        self.fds.get(fd as usize)?.as_ref()
    }

    pub fn close_slot(&mut self, fd: c_int) -> Result<(), c_int> {
        if fd < 0 || (fd as usize) >= MAX_FDS {
            return Err(EBADF);
        }
        let Some(entry) = self.fds[fd as usize].take() else {
            return Err(EBADF);
        };
        on_drop_entry(entry);
        Ok(())
    }
}

fn on_drop_entry(entry: FdEntry) {
    match entry.kind {
        DescKind::PipeRead { pipe, .. } => {
            if Rc::strong_count(&pipe) >= 1 {
                let mut p = pipe.borrow_mut();
                p.readers = p.readers.saturating_sub(1);
            }
        }
        DescKind::PipeWrite { pipe, .. } => {
            if Rc::strong_count(&pipe) >= 1 {
                let mut p = pipe.borrow_mut();
                p.writers = p.writers.saturating_sub(1);
            }
        }
        DescKind::UnixPair { rx, tx, .. } => {
            if Rc::strong_count(&rx) >= 1 {
                let mut p = rx.borrow_mut();
                p.readers = p.readers.saturating_sub(1);
            }
            if Rc::strong_count(&tx) >= 1 {
                let mut p = tx.borrow_mut();
                p.writers = p.writers.saturating_sub(1);
            }
        }
        DescKind::Socket(sock) => {
            // Close underlying netstack handle only when this was the last FD referencing it.
            if Rc::strong_count(&sock) == 1 {
                if let Some(h) = sock.borrow_mut().handle.take() {
                    let _ = socket::close(Endpoint(SLOT_NETWORK), h);
                }
            }
        }
        _ => {}
    }
}

struct GlobalIo(UnsafeCell<Option<PosixIoState>>);
unsafe impl Sync for GlobalIo {}
static IO: GlobalIo = GlobalIo(UnsafeCell::new(None));

pub fn io_state() -> &'static mut PosixIoState {
    unsafe {
        let slot = &mut *IO.0.get();
        if slot.is_none() {
            *slot = Some(PosixIoState::new());
        }
        slot.as_mut().unwrap()
    }
}

pub fn map_fs_err(e: fs::Error) -> c_int {
    match e {
        fs::Error::NotFound => ENOENT,
        fs::Error::Exists => EEXIST,
        fs::Error::NotEmpty => ENOTEMPTY,
        fs::Error::Invalid => EINVAL,
        fs::Error::Denied => EACCES,
        fs::Error::NoSpace => ENOSPC,
        fs::Error::ReadOnly => EROFS,
        fs::Error::Io | fs::Error::NoService | fs::Error::Conflict => EIO,
        fs::Error::Handles => EMFILE,
        fs::Error::Name => ENAMETOOLONG,
        fs::Error::NotDirectory => ENOTDIR,
        fs::Error::IsDirectory => EISDIR,
        fs::Error::NoMemory => ENOMEM,
    }
}

fn fat_modified_to_unix(modified: u32) -> i64 {
    if modified == 0 {
        return 946_684_800;
    }
    let (year, month, day, hour, min, sec) = fs::fat_time(modified);
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days * 86_400 + i64::from(hour) * 3600 + i64::from(min) * 60 + i64::from(sec)
}

fn metadata_to_stat(meta: fs::Metadata, path_hash: u64) -> Stat {
    let mode = if meta.is_dir { S_IFDIR | 0o755 } else { S_IFREG | 0o644 };
    let ts = fat_modified_to_unix(meta.modified);
    let sz = i64::from(meta.size);
    Stat {
        st_dev: 1,
        st_ino: path_hash.max(1),
        st_mode: mode,
        st_nlink: 1,
        st_uid: 0,
        st_gid: 0,
        st_rdev: 0,
        st_size: sz,
        st_blksize: 4096,
        st_blocks: (sz + 511) / 512,
        st_mtime: ts,
        st_atime: ts,
        st_ctime: ts,
    }
}

fn fnv1a(text: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn open_dir_state(resolved: &str) -> Result<OpenVfsDir, c_int> {
    let dir = Dir::open(resolved).map_err(map_fs_err)?;
    let mut items = Vec::new();
    items.push(DirItem { name: String::from("."), is_dir: true, ino: fnv1a(resolved) });
    items.push(DirItem { name: String::from(".."), is_dir: true, ino: fnv1a(resolved) ^ 1 });
    dir.list(|entry| {
        let name = String::from(entry.name_str());
        let ino = fnv1a(&name) ^ fnv1a(resolved);
        items.push(DirItem { name, is_dir: entry.is_dir, ino });
    })
    .map_err(map_fs_err)?;
    Ok(OpenVfsDir {
        path: String::from(resolved),
        items,
        index: 0,
        current: Dirent { d_ino: 0, d_type: DT_UNKNOWN, d_name: [0; 256] },
    })
}

fn base_for_at(dirfd: c_int) -> Result<String, c_int> {
    let st = io_state();
    if dirfd == AT_FDCWD {
        return Ok(st.cwd.clone());
    }
    match st.get(dirfd) {
        Some(FdEntry { kind: DescKind::Dir(d), .. }) => Ok(d.borrow().path.clone()),
        Some(_) => Err(ENOTDIR),
        None => Err(EBADF),
    }
}

pub fn fd_is_readable_file(fd: c_int) -> bool {
    match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::File(f), .. }) => (f.borrow().flags & O_ACCMODE) != O_WRONLY,
        _ => false,
    }
}

pub fn fd_fill_or_read(fd: c_int, offset: usize, pages: &mut Pages, want_len: usize) -> Result<(), ()> {
    let file_rc = match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::File(f), .. }) => f.clone(),
        _ => return Err(()),
    };
    let borrowed = file_rc.borrow();
    if let Ok(share_cap) = pages.share() {
        let filled = borrowed.file.fill(offset as u64, share_cap);
        let _ = mind::ipc::drop_cap(share_cap);
        if filled.is_ok() {
            return Ok(());
        }
    }
    let cap_len = want_len.min(pages.len());
    let slice = &mut pages.as_mut_slice()[..cap_len];
    borrowed.file.read_at(offset, slice).map(drop).map_err(|_| ())
}

pub fn fd_pread_exact(fd: c_int, offset: usize, dst: &mut [u8]) -> Result<usize, ()> {
    let file_rc = match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::File(f), .. }) => f.clone(),
        _ => return Err(()),
    };
    let borrowed = file_rc.borrow();
    dst.fill(0);
    borrowed.file.read_at(offset, dst).map_err(|_| ())
}

pub unsafe fn openat_mode(dirfd: c_int, pathname: *const c_char, flags: c_int, _mode: u32) -> c_int {
    let Some(raw_path) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    let base = match base_for_at(dirfd) {
        Ok(b) => b,
        Err(e) => return fail_i32(e),
    };
    let Ok(resolved) = resolve_path(&base, raw_path) else {
        return fail_i32(EINVAL);
    };
    let cloexec = (flags & O_CLOEXEC) != 0;
    if (flags & O_DIRECTORY) != 0 {
        if (flags & O_ACCMODE) != O_RDONLY {
            return fail_i32(EISDIR);
        }
        return match open_dir_state(&resolved) {
            Ok(d) => match io_state().alloc_fd(3, FdEntry { kind: DescKind::Dir(Rc::new(RefCell::new(d))), cloexec }) {
                Ok(fd) => fd,
                Err(e) => fail_i32(e),
            },
            Err(e) => fail_i32(e),
        };
    }

    let acc = flags & O_ACCMODE;
    if acc != O_RDONLY && acc != O_WRONLY && acc != O_RDWR {
        return fail_i32(EINVAL);
    }
    let mut mode_bits = 0u8;
    if acc != O_RDONLY {
        mode_bits |= MODE_WRITE;
    }
    if (flags & O_CREAT) != 0 {
        mode_bits |= MODE_CREATE;
    }
    if (flags & O_TRUNC) != 0 && acc != O_RDONLY {
        mode_bits |= MODE_TRUNCATE;
    }
    if (flags & (O_CREAT | O_EXCL)) == (O_CREAT | O_EXCL) {
        mode_bits |= MODE_NEW;
    }

    match File::open_mode(&resolved, mode_bits) {
        Ok(file) => {
            let offset = if (flags & O_APPEND) != 0 { file.size() } else { 0 };
            let entry = FdEntry {
                kind: DescKind::File(Rc::new(RefCell::new(OpenVfsFile {
                    path: resolved,
                    flags,
                    offset,
                    file,
                    locks: Vec::new(),
                }))),
                cloexec,
            };
            match io_state().alloc_fd(3, entry) {
                Ok(fd) => fd,
                Err(e) => fail_i32(e),
            }
        }
        Err(fs::Error::IsDirectory) if acc == O_RDONLY && (flags & (O_CREAT | O_TRUNC)) == 0 => match open_dir_state(&resolved) {
            Ok(d) => match io_state().alloc_fd(3, FdEntry { kind: DescKind::Dir(Rc::new(RefCell::new(d))), cloexec }) {
                Ok(fd) => fd,
                Err(e) => fail_i32(e),
            },
            Err(e) => fail_i32(e),
        },
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

pub unsafe fn open_mode(pathname: *const c_char, flags: c_int, mode: u32) -> c_int {
    openat_mode(AT_FDCWD, pathname, flags, mode)
}

#[no_mangle]
pub unsafe extern "C" fn openat(dirfd: c_int, pathname: *const c_char, flags: c_int, mut args: ...) -> c_int {
    let mode = if (flags & O_CREAT) != 0 { args.next_arg::<u32>() } else { 0 };
    openat_mode(dirfd, pathname, flags, mode)
}

#[no_mangle]
pub unsafe extern "C" fn open(pathname: *const c_char, flags: c_int, mut args: ...) -> c_int {
    let mode = if (flags & O_CREAT) != 0 { args.next_arg::<u32>() } else { 0 };
    openat_mode(AT_FDCWD, pathname, flags, mode)
}

#[no_mangle]
pub unsafe extern "C" fn creat(pathname: *const c_char, mode: u32) -> c_int {
    openat_mode(AT_FDCWD, pathname, O_WRONLY | O_CREAT | O_TRUNC, mode)
}

#[no_mangle]
pub extern "C" fn close(fd: c_int) -> c_int {
    match io_state().close_slot(fd) {
        Ok(()) => 0,
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize {
    if buf.is_null() && count > 0 {
        return fail(EFAULT);
    }
    let kind = match io_state().get(fd) {
        Some(e) => e.kind.clone(),
        None => return fail(EBADF),
    };
    let dst = if count == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, count) };
    match kind {
        DescKind::ConsoleIn => {
            if dst.is_empty() {
                return 0;
            }
            let ev = mind::sys::call(SYSCALL_READ_INPUT, 0, 0);
            let ch = (ev & 0xFF) as u8;
            if ch == 0 {
                return 0;
            }
            dst[0] = ch;
            1
        }
        DescKind::ConsoleOut => fail(EBADF),
        DescKind::Dir(_) => fail(EISDIR),
        DescKind::File(f) => {
            let mut f = f.borrow_mut();
            if (f.flags & O_ACCMODE) == O_WRONLY {
                return fail(EBADF);
            }
            match f.file.read_at(f.offset, dst) {
                Ok(n) => {
                    f.offset += n;
                    n as isize
                }
                Err(e) => fail(map_fs_err(e)),
            }
        }
        DescKind::PipeRead { pipe, flags } => match pipe.borrow_mut().read(dst) {
            PipeOutcome::Bytes(n) => n as isize,
            PipeOutcome::Eof => 0,
            PipeOutcome::WouldBlock => {
                if (flags & O_NONBLOCK) != 0 {
                    fail(EAGAIN)
                } else {
                    // Single-threaded Phase A: an empty pipe with an open in-process writer cannot gain bytes while
                    // blocked here, so return EAGAIN instead of deadlocking forever.
                    fail(EAGAIN)
                }
            }
            PipeOutcome::BrokenPipe => 0,
        },
        DescKind::PipeWrite { .. } => fail(EBADF),
        DescKind::UnixPair { rx, .. } => match rx.borrow_mut().read(dst) {
            PipeOutcome::Bytes(n) => n as isize,
            PipeOutcome::Eof | PipeOutcome::BrokenPipe => 0,
            PipeOutcome::WouldBlock => fail(EAGAIN),
        },
        DescKind::Socket(_) => crate::net_c::recv(fd, buf, count, 0),
    }
}

#[no_mangle]
pub unsafe extern "C" fn write(fd: c_int, buf: *const c_void, count: usize) -> isize {
    if buf.is_null() && count > 0 {
        return fail(EFAULT);
    }
    let kind = match io_state().get(fd) {
        Some(e) => e.kind.clone(),
        None => return fail(EBADF),
    };
    let src = if count == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, count) };
    match kind {
        DescKind::ConsoleOut => {
            if !src.is_empty() {
                mind::process::log(src);
            }
            src.len() as isize
        }
        DescKind::ConsoleIn => fail(EBADF),
        DescKind::Dir(_) => fail(EISDIR),
        DescKind::File(f) => {
            let mut f = f.borrow_mut();
            if (f.flags & O_ACCMODE) == O_RDONLY {
                return fail(EBADF);
            }
            if (f.flags & O_APPEND) != 0 {
                f.offset = f.file.size();
            }
            let off = f.offset;
            match f.file.write_at(off, src) {
                Ok(n) => {
                    f.offset += n;
                    n as isize
                }
                Err(e) => fail(map_fs_err(e)),
            }
        }
        DescKind::PipeRead { .. } => fail(EBADF),
        DescKind::PipeWrite { pipe, .. } => match pipe.borrow_mut().write(src) {
            PipeOutcome::Bytes(n) => n as isize,
            PipeOutcome::WouldBlock => fail(EAGAIN),
            PipeOutcome::BrokenPipe | PipeOutcome::Eof => fail(EPIPE),
        },
        DescKind::UnixPair { tx, .. } => match tx.borrow_mut().write(src) {
            PipeOutcome::Bytes(n) => n as isize,
            PipeOutcome::WouldBlock => fail(EAGAIN),
            PipeOutcome::BrokenPipe | PipeOutcome::Eof => fail(EPIPE),
        },
        DescKind::Socket(_) => crate::net_c::send(fd, buf, count, 0),
    }
}

#[no_mangle]
pub unsafe extern "C" fn pread(fd: c_int, buf: *mut c_void, count: usize, offset: i64) -> isize {
    if offset < 0 {
        return fail(EINVAL);
    }
    if buf.is_null() && count > 0 {
        return fail(EFAULT);
    }
    let file_rc = match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::File(f), .. }) => f.clone(),
        Some(FdEntry { kind: DescKind::PipeRead { .. } | DescKind::PipeWrite { .. } | DescKind::Socket(_), .. }) => {
            return fail(ESPIPE)
        }
        _ => return fail(EBADF),
    };
    let f = file_rc.borrow();
    if (f.flags & O_ACCMODE) == O_WRONLY {
        return fail(EBADF);
    }
    let dst = if count == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, count) };
    match f.file.read_at(offset as usize, dst) {
        Ok(n) => n as isize,
        Err(e) => fail(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn pwrite(fd: c_int, buf: *const c_void, count: usize, offset: i64) -> isize {
    if offset < 0 {
        return fail(EINVAL);
    }
    if buf.is_null() && count > 0 {
        return fail(EFAULT);
    }
    let file_rc = match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::File(f), .. }) => f.clone(),
        Some(FdEntry { kind: DescKind::PipeRead { .. } | DescKind::PipeWrite { .. } | DescKind::Socket(_), .. }) => {
            return fail(ESPIPE)
        }
        _ => return fail(EBADF),
    };
    let mut f = file_rc.borrow_mut();
    if (f.flags & O_ACCMODE) == O_RDONLY {
        return fail(EBADF);
    }
    let src = if count == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, count) };
    match f.file.write_at(offset as usize, src) {
        Ok(n) => n as isize,
        Err(e) => fail(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn readv(fd: c_int, iov: *const Iovec, iovcnt: c_int) -> isize {
    if iovcnt < 0 || (iovcnt > 0 && iov.is_null()) {
        return fail(EINVAL);
    }
    let mut total = 0isize;
    for i in 0..(iovcnt as usize) {
        let vec = *iov.add(i);
        if vec.iov_len == 0 {
            continue;
        }
        let n = read(fd, vec.iov_base, vec.iov_len);
        if n < 0 {
            return if total > 0 { total } else { n };
        }
        total += n;
        if (n as usize) < vec.iov_len {
            break;
        }
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn writev(fd: c_int, iov: *const Iovec, iovcnt: c_int) -> isize {
    if iovcnt < 0 || (iovcnt > 0 && iov.is_null()) {
        return fail(EINVAL);
    }
    let mut total = 0isize;
    for i in 0..(iovcnt as usize) {
        let vec = *iov.add(i);
        if vec.iov_len == 0 {
            continue;
        }
        let n = write(fd, vec.iov_base, vec.iov_len);
        if n < 0 {
            return if total > 0 { total } else { n };
        }
        total += n;
        if (n as usize) < vec.iov_len {
            break;
        }
    }
    total
}

#[no_mangle]
pub extern "C" fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64 {
    let file_rc = match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::File(f), .. }) => f.clone(),
        Some(_) => {
            set_errno(ESPIPE);
            return -1;
        }
        None => {
            set_errno(EBADF);
            return -1;
        }
    };
    let mut f = file_rc.borrow_mut();
    let base: i64 = match whence {
        SEEK_SET => 0,
        SEEK_CUR => f.offset as i64,
        SEEK_END => f.file.size() as i64,
        _ => {
            set_errno(EINVAL);
            return -1;
        }
    };
    let Some(next) = base.checked_add(offset).filter(|&p| p >= 0) else {
        set_errno(EINVAL);
        return -1;
    };
    f.offset = next as usize;
    next
}

fn clone_entry_bump_refs(entry: &FdEntry, cloexec: bool) -> FdEntry {
    match &entry.kind {
        DescKind::PipeRead { pipe, .. } => pipe.borrow_mut().readers += 1,
        DescKind::PipeWrite { pipe, .. } => pipe.borrow_mut().writers += 1,
        DescKind::UnixPair { rx, tx, .. } => {
            rx.borrow_mut().readers += 1;
            tx.borrow_mut().writers += 1;
        }
        _ => {}
    }
    FdEntry { kind: entry.kind.clone(), cloexec }
}

#[no_mangle]
pub extern "C" fn dup(oldfd: c_int) -> c_int {
    let st = io_state();
    let Some(existing) = st.get(oldfd).cloned() else {
        return fail_i32(EBADF);
    };
    let next = clone_entry_bump_refs(&existing, false);
    match st.alloc_fd(0, next) {
        Ok(fd) => fd,
        Err(e) => {
            // Undo ref bump if table was full.
            if let Some(slot) = st.get(oldfd) {
                match &slot.kind {
                    DescKind::PipeRead { pipe, .. } => pipe.borrow_mut().readers -= 1,
                    DescKind::PipeWrite { pipe, .. } => pipe.borrow_mut().writers -= 1,
                    DescKind::UnixPair { rx, tx, .. } => {
                        rx.borrow_mut().readers -= 1;
                        tx.borrow_mut().writers -= 1;
                    }
                    _ => {}
                }
            }
            fail_i32(e)
        }
    }
}

#[no_mangle]
pub extern "C" fn dup2(oldfd: c_int, newfd: c_int) -> c_int {
    if newfd < 0 || (newfd as usize) >= MAX_FDS {
        return fail_i32(EBADF);
    }
    let st = io_state();
    let Some(existing) = st.get(oldfd).cloned() else {
        return fail_i32(EBADF);
    };
    if oldfd == newfd {
        return newfd;
    }
    let _ = st.close_slot(newfd);
    st.fds[newfd as usize] = Some(clone_entry_bump_refs(&existing, false));
    newfd
}

#[no_mangle]
pub unsafe extern "C" fn fcntl(fd: c_int, cmd: c_int, mut args: ...) -> c_int {
    let arg: usize = match cmd {
        F_DUPFD | F_DUPFD_CLOEXEC | F_SETFD | F_SETFL => args.next_arg::<c_int>() as usize,
        F_GETLK | F_SETLK | F_SETLKW => args.next_arg::<*mut Flock>() as usize,
        _ => 0,
    };
    let st = io_state();
    let Some(existing) = st.get(fd).cloned() else {
        return fail_i32(EBADF);
    };
    match cmd {
        F_DUPFD | F_DUPFD_CLOEXEC => {
            if arg >= MAX_FDS {
                return fail_i32(EINVAL);
            }
            let next = clone_entry_bump_refs(&existing, cmd == F_DUPFD_CLOEXEC);
            match st.alloc_fd(arg, next) {
                Ok(nfd) => nfd,
                Err(e) => fail_i32(e),
            }
        }
        F_GETFD => c_int::from(existing.cloexec) * FD_CLOEXEC,
        F_SETFD => {
            if let Some(slot) = st.fds[fd as usize].as_mut() {
                slot.cloexec = (arg as c_int & FD_CLOEXEC) != 0;
            }
            0
        }
        F_GETFL => match &existing.kind {
            DescKind::File(f) => f.borrow().flags,
            DescKind::PipeRead { flags, .. } | DescKind::PipeWrite { flags, .. } | DescKind::UnixPair { flags, .. } => *flags,
            DescKind::Socket(s) => s.borrow().flags,
            DescKind::ConsoleIn | DescKind::Dir(_) => O_RDONLY,
            DescKind::ConsoleOut => O_WRONLY,
        },
        F_SETFL => {
            let nb = (arg as c_int) & O_NONBLOCK;
            if let Some(slot) = st.fds[fd as usize].as_mut() {
                match &mut slot.kind {
                    DescKind::File(f) => {
                        let mut b = f.borrow_mut();
                        b.flags = (b.flags & !O_NONBLOCK) | nb;
                    }
                    DescKind::PipeRead { flags, .. }
                    | DescKind::PipeWrite { flags, .. }
                    | DescKind::UnixPair { flags, .. } => {
                        *flags = (*flags & !O_NONBLOCK) | nb;
                    }
                    DescKind::Socket(s) => {
                        let mut b = s.borrow_mut();
                        b.flags = (b.flags & !O_NONBLOCK) | nb;
                    }
                    _ => {}
                }
            }
            0
        }
        F_GETLK | F_SETLK | F_SETLKW => {
            let fl_ptr = arg as *mut Flock;
            if fl_ptr.is_null() {
                return fail_i32(EFAULT);
            }
            let DescKind::File(file_rc) = &existing.kind else {
                return fail_i32(EBADF);
            };
            let mut b = file_rc.borrow_mut();
            let fl = unsafe { &mut *fl_ptr };
            let base: i64 = match c_int::from(fl.l_whence) {
                SEEK_SET => 0,
                SEEK_CUR => b.offset as i64,
                SEEK_END => b.file.metadata().map(|m| i64::from(m.size)).unwrap_or(b.file.size() as i64),
                _ => return fail_i32(EINVAL),
            };
            let Some(raw_start) = base.checked_add(fl.l_start) else {
                return fail_i32(EINVAL);
            };
            let (start, end_excl) = if fl.l_len == 0 {
                if raw_start < 0 {
                    return fail_i32(EINVAL);
                }
                (raw_start as u64, u64::MAX)
            } else if fl.l_len > 0 {
                if raw_start < 0 {
                    return fail_i32(EINVAL);
                }
                let s = raw_start as u64;
                (s, s.saturating_add(fl.l_len as u64))
            } else {
                let Some(s) = raw_start.checked_add(fl.l_len) else {
                    return fail_i32(EINVAL);
                };
                if s < 0 {
                    return fail_i32(EINVAL);
                }
                (s as u64, raw_start as u64)
            };

            if cmd == F_GETLK {
                if !matches!(fl.l_type, F_RDLCK | F_WRLCK) {
                    return fail_i32(EINVAL);
                }
                // Single-process POSIX advisory lock table: locks held by this same process never block itself.
                fl.l_type = F_UNLCK;
                return 0;
            }

            let acc = b.flags & O_ACCMODE;
            match fl.l_type {
                F_RDLCK => {
                    if acc == O_WRONLY {
                        return fail_i32(EBADF);
                    }
                }
                F_WRLCK => {
                    if acc == O_RDONLY {
                        return fail_i32(EBADF);
                    }
                }
                F_UNLCK => {}
                _ => return fail_i32(EINVAL),
            }

            let mut updated = Vec::new();
            for &(ls, le, lt) in &b.locks {
                if le <= start || ls >= end_excl {
                    updated.push((ls, le, lt));
                } else {
                    if ls < start {
                        updated.push((ls, start, lt));
                    }
                    if le > end_excl {
                        updated.push((end_excl, le, lt));
                    }
                }
            }
            if fl.l_type != F_UNLCK && start < end_excl {
                updated.push((start, end_excl, fl.l_type));
            }
            b.locks = updated;
            0
        }
        _ => fail_i32(EINVAL),
    }
}

#[no_mangle]
pub unsafe extern "C" fn pipe2(pipefd: *mut c_int, flags: c_int) -> c_int {
    if pipefd.is_null() {
        return fail_i32(EFAULT);
    }
    if (flags & !(O_CLOEXEC | O_NONBLOCK)) != 0 {
        return fail_i32(EINVAL);
    }
    let cloexec = (flags & O_CLOEXEC) != 0;
    let fl = flags & O_NONBLOCK;
    let buf = Rc::new(RefCell::new(PipeBuffer::new()));
    let st = io_state();
    let rfd = match st.alloc_fd(3, FdEntry { kind: DescKind::PipeRead { pipe: buf.clone(), flags: O_RDONLY | fl }, cloexec }) {
        Ok(fd) => fd,
        Err(e) => return fail_i32(e),
    };
    let wfd = match st.alloc_fd(3, FdEntry { kind: DescKind::PipeWrite { pipe: buf, flags: O_WRONLY | fl }, cloexec }) {
        Ok(fd) => fd,
        Err(e) => {
            let _ = st.close_slot(rfd);
            return fail_i32(e);
        }
    };
    *pipefd.add(0) = rfd;
    *pipefd.add(1) = wfd;
    0
}

#[no_mangle]
pub unsafe extern "C" fn pipe(pipefd: *mut c_int) -> c_int {
    pipe2(pipefd, 0)
}

#[no_mangle]
pub unsafe extern "C" fn stat(pathname: *const c_char, statbuf: *mut Stat) -> c_int {
    if statbuf.is_null() {
        return fail_i32(EFAULT);
    }
    let Some(raw) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    let Ok(resolved) = resolve_path(&io_state().cwd, raw) else {
        return fail_i32(EINVAL);
    };
    match fs::metadata(&resolved) {
        Ok(meta) => {
            *statbuf = metadata_to_stat(meta, fnv1a(&resolved));
            0
        }
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn lstat(pathname: *const c_char, statbuf: *mut Stat) -> c_int {
    // FAT and MIND Core VFS have no symbolic links.
    stat(pathname, statbuf)
}

#[no_mangle]
pub unsafe extern "C" fn fstat(fd: c_int, statbuf: *mut Stat) -> c_int {
    if statbuf.is_null() {
        return fail_i32(EFAULT);
    }
    let Some(entry) = io_state().get(fd).cloned() else {
        return fail_i32(EBADF);
    };
    match entry.kind {
        DescKind::ConsoleIn | DescKind::ConsoleOut => {
            *statbuf = Stat { st_dev: 1, st_ino: (fd as u64) + 1, st_mode: S_IFCHR | 0o666, st_nlink: 1, st_blksize: 4096, ..Stat::default() };
            0
        }
        DescKind::File(f) => {
            let b = f.borrow();
            match b.file.metadata() {
                Ok(meta) => {
                    *statbuf = metadata_to_stat(meta, fnv1a(&b.path));
                    0
                }
                Err(e) => fail_i32(map_fs_err(e)),
            }
        }
        DescKind::Dir(d) => {
            let b = d.borrow();
            *statbuf = Stat { st_dev: 1, st_ino: fnv1a(&b.path).max(1), st_mode: S_IFDIR | 0o755, st_nlink: 2, st_blksize: 4096, ..Stat::default() };
            0
        }
        DescKind::PipeRead { pipe, .. } | DescKind::PipeWrite { pipe, .. } => {
            *statbuf = Stat {
                st_dev: 1,
                st_ino: Rc::as_ptr(&pipe) as u64,
                st_mode: S_IFIFO | 0o600,
                st_nlink: 1,
                st_size: pipe.borrow().readable_bytes() as i64,
                st_blksize: 4096,
                ..Stat::default()
            };
            0
        }
        DescKind::UnixPair { rx, .. } => {
            *statbuf = Stat {
                st_dev: 1,
                st_ino: Rc::as_ptr(&rx) as u64,
                st_mode: S_IFSOCK | 0o600,
                st_nlink: 1,
                st_size: rx.borrow().readable_bytes() as i64,
                st_blksize: 4096,
                ..Stat::default()
            };
            0
        }
        DescKind::Socket(s) => {
            *statbuf = Stat {
                st_dev: 1,
                st_ino: Rc::as_ptr(&s) as u64,
                st_mode: S_IFSOCK | 0o600,
                st_nlink: 1,
                st_blksize: 4096,
                ..Stat::default()
            };
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn ftruncate(fd: c_int, length: i64) -> c_int {
    if length < 0 {
        return fail_i32(EINVAL);
    }
    if length > i64::from(u32::MAX) {
        return fail_i32(EFBIG);
    }
    let file_rc = match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::File(f), .. }) => f.clone(),
        _ => return fail_i32(EBADF),
    };
    let mut b = file_rc.borrow_mut();
    if (b.flags & O_ACCMODE) == O_RDONLY {
        return fail_i32(EINVAL);
    }
    match b.file.truncate(length as usize) {
        Ok(()) => {
            if b.offset > (length as usize) {
                b.offset = length as usize;
            }
            0
        }
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn truncate(pathname: *const c_char, length: i64) -> c_int {
    if length < 0 {
        return fail_i32(EINVAL);
    }
    let fd = open_mode(pathname, O_WRONLY, 0);
    if fd < 0 {
        return -1;
    }
    let rc = ftruncate(fd, length);
    let _ = close(fd);
    rc
}

#[no_mangle]
pub unsafe extern "C" fn access(pathname: *const c_char, _mode: c_int) -> c_int {
    let mut st = Stat::default();
    stat(pathname, &mut st)
}

#[no_mangle]
pub unsafe extern "C" fn mkdir(pathname: *const c_char, _mode: u32) -> c_int {
    let Some(raw) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    let Ok(resolved) = resolve_path(&io_state().cwd, raw) else {
        return fail_i32(EINVAL);
    };
    if fs::metadata(&resolved).is_ok() {
        return fail_i32(EEXIST);
    }
    match fs::mkdir(&resolved) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn unlink(pathname: *const c_char) -> c_int {
    let Some(raw) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    let Ok(resolved) = resolve_path(&io_state().cwd, raw) else {
        return fail_i32(EINVAL);
    };
    if let Ok(meta) = fs::metadata(&resolved) {
        if meta.is_dir {
            return fail_i32(EISDIR);
        }
    }
    match fs::remove(&resolved) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn rmdir(pathname: *const c_char) -> c_int {
    let Some(raw) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    let Ok(resolved) = resolve_path(&io_state().cwd, raw) else {
        return fail_i32(EINVAL);
    };
    match fs::metadata(&resolved) {
        Ok(meta) if !meta.is_dir => return fail_i32(ENOTDIR),
        Err(e) => return fail_i32(map_fs_err(e)),
        _ => {}
    }
    match fs::remove(&resolved) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn rename(oldpath: *const c_char, newpath: *const c_char) -> c_int {
    let (Some(old_raw), Some(new_raw)) = (c_str_slice(oldpath), c_str_slice(newpath)) else {
        return fail_i32(EFAULT);
    };
    let cwd = io_state().cwd.clone();
    let (Ok(old_res), Ok(new_res)) = (resolve_path(&cwd, old_raw), resolve_path(&cwd, new_raw)) else {
        return fail_i32(EINVAL);
    };
    let (v1, _) = fs::split(&old_res);
    let (v2, _) = fs::split(&new_res);
    if !v1.eq_ignore_ascii_case(v2) {
        return fail_i32(EXDEV);
    }
    // POSIX `rename` atomically replaces an existing destination file if present.
    if let Ok(meta) = fs::metadata(&new_res) {
        if !meta.is_dir {
            let _ = fs::remove(&new_res);
        }
    }
    match fs::rename(&old_res, &new_res) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub extern "C" fn fsync(fd: c_int) -> c_int {
    match io_state().get(fd).cloned().map(|e| e.kind) {
        Some(DescKind::File(f)) => match f.borrow().file.flush() {
            Ok(()) => 0,
            Err(e) => fail_i32(map_fs_err(e)),
        },
        Some(DescKind::Dir(d)) => match Dir::open(&d.borrow().path).and_then(|dir| dir.flush()) {
            Ok(()) => 0,
            Err(e) => fail_i32(map_fs_err(e)),
        },
        Some(DescKind::ConsoleIn | DescKind::ConsoleOut) => 0,
        Some(_) => fail_i32(EINVAL),
        None => fail_i32(EBADF),
    }
}

#[no_mangle]
pub extern "C" fn fdatasync(fd: c_int) -> c_int {
    fsync(fd)
}

#[no_mangle]
pub extern "C" fn umask(mask: u32) -> u32 {
    let st = io_state();
    let prev = st.umask_bits;
    st.umask_bits = mask & 0o777;
    prev
}

/// FAT/VFS-honest `chmod`: verifies `pathname` exists within the granted VFS scope (FAT stores no POSIX mode bits).
#[no_mangle]
pub unsafe extern "C" fn chmod(pathname: *const c_char, _mode: u32) -> c_int {
    let mut st = Stat::default();
    stat(pathname, &mut st)
}

/// FAT/VFS-honest `fchmod`: verifies `fd` refers to a valid open file or directory.
#[no_mangle]
pub extern "C" fn fchmod(fd: c_int, _mode: u32) -> c_int {
    match io_state().get(fd).map(|e| &e.kind) {
        Some(DescKind::File(_) | DescKind::Dir(_)) => 0,
        Some(_) => fail_i32(EINVAL),
        None => fail_i32(EBADF),
    }
}

#[no_mangle]
pub unsafe extern "C" fn chdir(path: *const c_char) -> c_int {
    let Some(raw) = c_str_slice(path) else {
        return fail_i32(EFAULT);
    };
    let st = io_state();
    let Ok(resolved) = resolve_path(&st.cwd, raw) else {
        return fail_i32(EINVAL);
    };
    match fs::metadata(&resolved) {
        Ok(meta) if meta.is_dir => {
            st.cwd = resolved;
            0
        }
        Ok(_) => fail_i32(ENOTDIR),
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn getcwd(buf: *mut c_char, size: usize) -> *mut c_char {
    let disp = to_posix_display(&io_state().cwd);
    let need = disp.len() + 1;
    if !buf.is_null() {
        if size < need {
            set_errno(crate::errno_c::ERANGE);
            return ptr::null_mut();
        }
        ptr::copy_nonoverlapping(disp.as_ptr() as *const c_char, buf, disp.len());
        *buf.add(disp.len()) = 0;
        buf
    } else {
        let alloc_len = if size == 0 { need } else { size };
        if alloc_len < need {
            set_errno(crate::errno_c::ERANGE);
            return ptr::null_mut();
        }
        let out = crate::stdlib_c::malloc(alloc_len) as *mut c_char;
        if out.is_null() {
            return ptr::null_mut();
        }
        ptr::copy_nonoverlapping(disp.as_ptr() as *const c_char, out, disp.len());
        *out.add(disp.len()) = 0;
        out
    }
}

#[no_mangle]
pub extern "C" fn isatty(fd: c_int) -> c_int {
    match io_state().get(fd).map(|e| &e.kind) {
        Some(DescKind::ConsoleIn | DescKind::ConsoleOut) => 1,
        Some(_) => {
            set_errno(ENOTTY);
            0
        }
        None => {
            set_errno(EBADF);
            0
        }
    }
}

/// `DIR` handle returned by `opendir`.
pub struct DirStream {
    fd: c_int,
}

#[no_mangle]
pub unsafe extern "C" fn opendir(name: *const c_char) -> *mut DirStream {
    let fd = open_mode(name, O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0);
    if fd < 0 {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(DirStream { fd }))
}

#[no_mangle]
pub unsafe extern "C" fn fdopendir(fd: c_int) -> *mut DirStream {
    match io_state().get(fd) {
        Some(FdEntry { kind: DescKind::Dir(_), .. }) => Box::into_raw(Box::new(DirStream { fd })),
        Some(_) => {
            set_errno(ENOTDIR);
            ptr::null_mut()
        }
        None => {
            set_errno(EBADF);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn readdir(dirp: *mut DirStream) -> *mut Dirent {
    if dirp.is_null() {
        set_errno(EBADF);
        return ptr::null_mut();
    }
    let dir_rc = match io_state().get((*dirp).fd) {
        Some(FdEntry { kind: DescKind::Dir(d), .. }) => d.clone(),
        _ => {
            set_errno(EBADF);
            return ptr::null_mut();
        }
    };
    let mut d = dir_rc.borrow_mut();
    if d.index >= d.items.len() {
        return ptr::null_mut();
    }
    let item = d.items[d.index].clone();
    d.index += 1;
    d.current.d_ino = item.ino.max(1);
    d.current.d_type = if item.is_dir { DT_DIR } else { DT_REG };
    d.current.d_name = [0; 256];
    let n = item.name.len().min(255);
    ptr::copy_nonoverlapping(item.name.as_ptr() as *const c_char, d.current.d_name.as_mut_ptr(), n);
    &mut d.current as *mut Dirent
}

#[no_mangle]
pub unsafe extern "C" fn rewinddir(dirp: *mut DirStream) {
    if dirp.is_null() {
        return;
    }
    if let Some(FdEntry { kind: DescKind::Dir(d), .. }) = io_state().get((*dirp).fd) {
        d.borrow_mut().index = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn closedir(dirp: *mut DirStream) -> c_int {
    if dirp.is_null() {
        return fail_i32(EBADF);
    }
    let boxed = Box::from_raw(dirp);
    close(boxed.fd)
}

#[no_mangle]
pub unsafe extern "C" fn dirfd(dirp: *mut DirStream) -> c_int {
    if dirp.is_null() {
        return fail_i32(EINVAL);
    }
    (*dirp).fd
}

#[no_mangle]
pub extern "C" fn getpid() -> c_int {
    1
}

#[no_mangle]
pub extern "C" fn getppid() -> c_int {
    1
}

#[no_mangle]
pub extern "C" fn getuid() -> c_uint {
    0
}

#[no_mangle]
pub extern "C" fn geteuid() -> c_uint {
    0
}

#[no_mangle]
pub extern "C" fn getgid() -> c_uint {
    0
}

#[no_mangle]
pub extern "C" fn getegid() -> c_uint {
    0
}

pub const _SC_PAGESIZE: c_int = 30;
pub const _SC_OPEN_MAX: c_int = 4;
pub const _SC_NPROCESSORS_ONLN: c_int = 84;
pub const _SC_PHYS_PAGES: c_int = 85;
pub const _SC_AVPHYS_PAGES: c_int = 86;

#[no_mangle]
pub extern "C" fn sysconf(name: c_int) -> c_long {
    match name {
        _SC_PAGESIZE => PAGE_SIZE as c_long,
        _SC_OPEN_MAX => MAX_FDS as c_long,
        _SC_PHYS_PAGES | _SC_AVPHYS_PAGES => 32768,
        _SC_NPROCESSORS_ONLN => {
            let info_addr = mind::sys::info_address();
            if info_addr != 0 {
                let info = unsafe { &*(info_addr as *const mind::abi::BootInfo) };
                (info.cpu_count.max(1)) as c_long
            } else {
                1
            }
        }
        _ => {
            set_errno(EINVAL);
            -1
        }
    }
}

/// Honest `ENOSYS` stubs for process creation until `KRN` adds package-scoped helper spawning (MC-12.3).
#[no_mangle]
pub extern "C" fn fork() -> c_int {
    fail_i32(ENOSYS)
}
