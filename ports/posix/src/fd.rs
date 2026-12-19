//! Thread-safe file descriptor table (`0/1/2` console, `VfsFile`, `VfsDir`, futex-backed `Pipe` & `UnixPair` with
//! `SCM_RIGHTS` ancillary FD queue, `CAP_KIND_MEMORY`-backed `Shm`, and cross-process `CrossIpc`), filesystem calls
//! over `mind::fs`, and process identity queries (`650-DEV-0002`, `650-DEV-0018`).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_long, c_uint, c_void};
use core::ptr;
use core::sync::atomic::{AtomicU32, Ordering};
use mind::abi::{
    CAP_GRANT, CAP_KIND_MEMORY, CAP_READ, CAP_WRITE, HEAP_PAGE_SIZE, SLOT_NETWORK, SYSCALL_READ_INPUT,
};
use mind::fs::{self, Dir, File, MODE_CREATE, MODE_NEW, MODE_TRUNCATE, MODE_WRITE};
use mind::idl::socket;
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};
use mind::thread::{futex_wait, futex_wake};
use crate::arena::PAGE_SIZE;
use crate::errno_c::{
    fail, fail_i32, set_errno, EACCES, EAGAIN, EBADF, EEXIST, EFAULT, EFBIG, EINVAL, EIO, EISDIR, EMFILE, ENAMETOOLONG,
    ENOENT, ENOMEM, ENOSPC, ENOSYS, ENOTDIR, ENOTEMPTY, ENOTTY, EPIPE, EROFS, ESPIPE, EXDEV,
};
use crate::helper_c::CrossIpcEnd;
use crate::path_util::{resolve_path, to_posix_display};
use crate::pipe_buf::{PipeBuffer, PipeOutcome};
use crate::string_c::c_str_slice;
use crate::sync_lock::PosixMutex;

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
    pub file: core::mem::ManuallyDrop<File>,
    pub locks: Vec<(u64, u64, i16)>,
}

impl Drop for OpenVfsFile {
    fn drop(&mut self) {
        let _vfs = VFS_LOCK.lock();
        unsafe { core::mem::ManuallyDrop::drop(&mut self.file) };
    }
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
    pub peer: Option<(u32, u16)>,
    pub listening: bool,
    pub connecting: bool,
    pub eof: bool,
    pub rx_buf: VecDeque<u8>,
    pub udp_queue: VecDeque<(u32, u16, Vec<u8>)>,
    pub recv_timeout_ms: Option<u32>,
}

/// Thread-safe in-process byte + `SCM_RIGHTS` FD channel with futex wakeup (`pipe`, `pipe2`, `socketpair`).
pub struct PipeChannel {
    pub inner: PosixMutex<(PipeBuffer, VecDeque<Vec<FdEntry>>)>,
    pub wake_seq: AtomicU32,
}

impl PipeChannel {
    pub fn new() -> Self {
        Self {
            inner: PosixMutex::new((PipeBuffer::new(), VecDeque::new())),
            wake_seq: AtomicU32::new(0),
        }
    }

    #[inline]
    pub fn notify_all(&self) {
        self.wake_seq.fetch_add(1, Ordering::Release);
        let _ = futex_wake(&self.wake_seq, usize::MAX);
    }
}

/// Kernel `CAP_KIND_MEMORY`-backed shared-memory object (`shm_open`, `mind_shm_create`, `mind_shm_adopt`).
pub struct ShmObject {
    backing: Option<Pages>,
    adopted_view: Option<Mapping>,
    cap: Option<usize>,
    cap_bytes: usize,
    pub visible_size: usize,
    pub writable: bool,
    pub offset: usize,
}

impl ShmObject {
    pub fn new_empty(writable: bool) -> Self {
        Self {
            backing: None,
            adopted_view: None,
            cap: None,
            cap_bytes: 0,
            visible_size: 0,
            writable,
            offset: 0,
        }
    }

    pub fn from_adopted_cap(cap: usize, cap_bytes: usize, visible_size: usize, writable: bool) -> Self {
        Self {
            backing: None,
            adopted_view: None,
            cap: Some(cap),
            cap_bytes,
            visible_size: visible_size.min(cap_bytes),
            writable,
            offset: 0,
        }
    }

    pub fn cap(&self) -> Option<usize> {
        self.cap
    }

    pub fn cap_bytes(&self) -> usize {
        self.cap_bytes
    }

    pub fn resize(&mut self, new_len: usize) -> Result<(), c_int> {
        if !self.writable {
            return Err(EACCES);
        }
        if new_len == 0 {
            let vis = self.visible_size;
            if let Some(ref mut pages) = self.backing {
                let plen = pages.len();
                pages.as_mut_slice()[..vis.min(plen)].fill(0);
            }
            self.visible_size = 0;
            if self.offset > 0 {
                self.offset = 0;
            }
            return Ok(());
        }
        let Some(aligned) = new_len.checked_next_multiple_of(HEAP_PAGE_SIZE) else {
            return Err(ENOMEM);
        };
        if aligned <= self.cap_bytes && self.cap.is_some() {
            let old_vis = self.visible_size;
            if new_len < old_vis {
                if let Some(slice) = self.as_mut_slice_full() {
                    slice[new_len..old_vis].fill(0);
                }
            }
            self.visible_size = new_len;
            self.offset = self.offset.min(new_len);
            return Ok(());
        }
        let Some(mut fresh) = Pages::new(aligned) else {
            return Err(ENOMEM);
        };
        let copy_len = self.visible_size.min(new_len);
        if copy_len > 0 {
            if let Some(old_slice) = self.as_slice_full() {
                fresh.as_mut_slice()[..copy_len].copy_from_slice(&old_slice[..copy_len]);
            }
        }
        let Ok(new_cap) = fresh.share() else {
            return Err(ENOMEM);
        };
        if let Some(old_cap) = self.cap.take() {
            let _ = mind::ipc::drop_cap(old_cap);
        }
        self.adopted_view = None;
        self.backing = Some(fresh);
        self.cap = Some(new_cap);
        self.cap_bytes = aligned;
        self.visible_size = new_len;
        self.offset = self.offset.min(new_len);
        Ok(())
    }

    fn ensure_adopted_view(&mut self) -> bool {
        if self.backing.is_some() || self.adopted_view.is_some() {
            return true;
        }
        let Some(cap) = self.cap else {
            return false;
        };
        if let Ok(m) = Mapping::new(cap) {
            self.adopted_view = Some(m);
            true
        } else {
            false
        }
    }

    pub fn as_slice_full(&mut self) -> Option<&[u8]> {
        if let Some(ref p) = self.backing {
            return Some(p.as_slice());
        }
        if self.ensure_adopted_view() {
            return self.adopted_view.as_ref().map(|m| m.as_slice());
        }
        None
    }

    pub fn as_mut_slice_full(&mut self) -> Option<&mut [u8]> {
        if !self.writable {
            return None;
        }
        if let Some(ref mut p) = self.backing {
            return Some(p.as_mut_slice());
        }
        if self.ensure_adopted_view() {
            return self.adopted_view.as_mut().map(|m| m.as_mut_slice());
        }
        None
    }
}

impl Drop for ShmObject {
    fn drop(&mut self) {
        self.adopted_view = None;
        if let Some(c) = self.cap.take() {
            let _ = mind::ipc::drop_cap(c);
        }
        self.backing = None;
    }
}

#[derive(Clone)]
pub enum DescKind {
    ConsoleIn,
    ConsoleOut,
    File(Arc<PosixMutex<OpenVfsFile>>),
    Dir(Arc<PosixMutex<OpenVfsDir>>),
    PipeRead { pipe: Arc<PipeChannel>, flags: c_int },
    PipeWrite { pipe: Arc<PipeChannel>, flags: c_int },
    UnixPair { rx: Arc<PipeChannel>, tx: Arc<PipeChannel>, flags: c_int },
    Shm(Arc<PosixMutex<ShmObject>>),
    CrossIpc(Arc<CrossIpcEnd>),
    Socket(Arc<PosixMutex<NetSocketState>>),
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

    pub fn take_slot(&mut self, fd: c_int) -> Result<FdEntry, c_int> {
        if fd < 0 || (fd as usize) >= MAX_FDS {
            return Err(EBADF);
        }
        self.fds[fd as usize].take().ok_or(EBADF)
    }
}

pub fn drop_fd_entry(entry: FdEntry) {
    match entry.kind {
        DescKind::PipeRead { pipe, .. } => {
            let mut inner = pipe.inner.lock();
            inner.0.readers = inner.0.readers.saturating_sub(1);
            let drain: Vec<Vec<FdEntry>> =
                if inner.0.readers == 0 { inner.1.drain(..).collect() } else { Vec::new() };
            drop(inner);
            pipe.notify_all();
            for batch in drain {
                for sub in batch {
                    drop_fd_entry(sub);
                }
            }
        }
        DescKind::PipeWrite { pipe, .. } => {
            {
                let mut inner = pipe.inner.lock();
                inner.0.writers = inner.0.writers.saturating_sub(1);
            }
            pipe.notify_all();
        }
        DescKind::UnixPair { rx, tx, .. } => {
            let drain: Vec<Vec<FdEntry>> = {
                let mut r = rx.inner.lock();
                r.0.readers = r.0.readers.saturating_sub(1);
                if r.0.readers == 0 { r.1.drain(..).collect() } else { Vec::new() }
            };
            rx.notify_all();
            {
                let mut w = tx.inner.lock();
                w.0.writers = w.0.writers.saturating_sub(1);
            }
            tx.notify_all();
            for batch in drain {
                for sub in batch {
                    drop_fd_entry(sub);
                }
            }
        }
        DescKind::CrossIpc(end) => {
            end.on_fd_close();
        }
        DescKind::Socket(sock) => {
            if Arc::strong_count(&sock) == 1 {
                if let Some(h) = sock.lock().handle.take() {
                    let _ = socket::close(Endpoint(SLOT_NETWORK), h);
                }
            }
        }
        _ => {}
    }
}

pub fn clone_entry_bump_refs(entry: &FdEntry, cloexec: bool) -> FdEntry {
    match &entry.kind {
        DescKind::PipeRead { pipe, .. } => pipe.inner.lock().0.readers += 1,
        DescKind::PipeWrite { pipe, .. } => pipe.inner.lock().0.writers += 1,
        DescKind::UnixPair { rx, tx, .. } => {
            rx.inner.lock().0.readers += 1;
            tx.inner.lock().0.writers += 1;
        }
        DescKind::CrossIpc(end) => end.on_fd_dup(),
        _ => {}
    }
    FdEntry { kind: entry.kind.clone(), cloexec }
}

static IO: PosixMutex<Option<PosixIoState>> = PosixMutex::new(None);
/// Serializes calls into `libmind::fs` and `libmind::process::log`, whose internal caches assume single-caller access.
static VFS_LOCK: PosixMutex<()> = PosixMutex::new(());
static CONSOLE_LOCK: PosixMutex<()> = PosixMutex::new(());
static SHM_REGISTRY: PosixMutex<Vec<(String, Arc<PosixMutex<ShmObject>>)>> = PosixMutex::new(Vec::new());

pub fn with_io<R>(f: impl FnOnce(&mut PosixIoState) -> R) -> R {
    let mut guard = IO.lock();
    if guard.is_none() {
        *guard = Some(PosixIoState::new());
    }
    f(guard.as_mut().unwrap())
}

pub fn clone_fd_entry(fd: c_int) -> Option<FdEntry> {
    with_io(|st| st.get(fd).cloned())
}

pub fn clone_fd_kind(fd: c_int) -> Option<DescKind> {
    with_io(|st| st.get(fd).map(|e| e.kind.clone()))
}

pub fn install_fd_entry(min_fd: usize, entry: FdEntry) -> Result<c_int, c_int> {
    with_io(|st| st.alloc_fd(min_fd, entry))
}

fn normalize_shm_name(raw: &str) -> Result<String, c_int> {
    let trimmed = raw.trim_start_matches('/');
    if trimmed.is_empty() || trimmed.len() > 255 || trimmed.contains('/') {
        return Err(EINVAL);
    }
    Ok(String::from(trimmed))
}

pub unsafe fn shm_open_impl(name: *const c_char, oflag: c_int, _mode: u32) -> c_int {
    let Some(raw) = c_str_slice(name) else {
        return fail_i32(EFAULT);
    };
    let key = match normalize_shm_name(raw) {
        Ok(k) => k,
        Err(e) => return fail_i32(e),
    };
    let acc = oflag & O_ACCMODE;
    if acc != O_RDONLY && acc != O_RDWR && acc != O_WRONLY {
        return fail_i32(EINVAL);
    }
    let writable = acc != O_RDONLY;
    let cloexec = (oflag & O_CLOEXEC) != 0;

    let obj_arc = {
        let mut reg = SHM_REGISTRY.lock();
        if let Some((_, found)) = reg.iter().find(|(k, _)| k == &key) {
            if (oflag & (O_CREAT | O_EXCL)) == (O_CREAT | O_EXCL) {
                return fail_i32(EEXIST);
            }
            let arc = Arc::clone(found);
            if (oflag & O_TRUNC) != 0 && writable {
                let _ = arc.lock().resize(0);
            }
            arc
        } else {
            if (oflag & O_CREAT) == 0 {
                return fail_i32(ENOENT);
            }
            let arc = Arc::new(PosixMutex::new(ShmObject::new_empty(true)));
            reg.push((key, Arc::clone(&arc)));
            arc
        }
    };

    let entry_obj = if writable {
        obj_arc
    } else {
        // Read-only view referencing a `CAP_READ`-minted capability of the same memory object if already sized.
        let mut src = obj_arc.lock();
        if let Some(c) = src.cap() {
            match mind::ipc::mint(c, CAP_READ, 0, 0) {
                Ok(ro_cap) => Arc::new(PosixMutex::new(ShmObject::from_adopted_cap(
                    ro_cap,
                    src.cap_bytes(),
                    src.visible_size,
                    false,
                ))),
                Err(_) => return fail_i32(ENOMEM),
            }
        } else {
            let _ = &mut *src;
            Arc::new(PosixMutex::new(ShmObject::new_empty(false)))
        }
    };

    match install_fd_entry(3, FdEntry { kind: DescKind::Shm(entry_obj), cloexec }) {
        Ok(fd) => fd,
        Err(e) => fail_i32(e),
    }
}

pub unsafe fn shm_unlink_impl(name: *const c_char) -> c_int {
    let Some(raw) = c_str_slice(name) else {
        return fail_i32(EFAULT);
    };
    let key = match normalize_shm_name(raw) {
        Ok(k) => k,
        Err(e) => return fail_i32(e),
    };
    let removed = {
        let mut reg = SHM_REGISTRY.lock();
        reg.iter().position(|(k, _)| k == &key).map(|pos| reg.swap_remove(pos))
    };
    if removed.is_some() {
        0
    } else {
        fail_i32(ENOENT)
    }
}

pub fn create_anonymous_shm_fd(size: usize, flags: c_int) -> Result<c_int, c_int> {
    let mut obj = ShmObject::new_empty(true);
    if size > 0 {
        obj.resize(size)?;
    }
    let cloexec = (flags & O_CLOEXEC) != 0;
    install_fd_entry(3, FdEntry { kind: DescKind::Shm(Arc::new(PosixMutex::new(obj))), cloexec })
}

pub fn adopt_shm_slot_fd(slot: u8, visible_size: usize, flags: c_int) -> Result<c_int, c_int> {
    let info = mind::dev::cap_info(slot as usize);
    if info.0 != CAP_KIND_MEMORY {
        return Err(EBADF);
    }
    let cap_bytes = mind::mem::size(slot as usize).unwrap_or(0);
    if cap_bytes == 0 {
        return Err(EINVAL);
    }
    let writable = (info.1 & (CAP_WRITE as usize)) != 0;
    let rights = if writable {
        CAP_READ | CAP_WRITE | if (info.1 & (CAP_GRANT as usize)) != 0 { CAP_GRANT } else { 0 }
    } else {
        CAP_READ
    };
    let dup_cap = mind::ipc::mint(slot as usize, rights, 0, 0).map_err(|_| ENOMEM)?;
    let vis = if visible_size == 0 { cap_bytes } else { visible_size.min(cap_bytes) };
    let obj = ShmObject::from_adopted_cap(dup_cap, cap_bytes, vis, writable);
    let cloexec = (flags & O_CLOEXEC) != 0;
    install_fd_entry(3, FdEntry { kind: DescKind::Shm(Arc::new(PosixMutex::new(obj))), cloexec })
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
    let _vfs = VFS_LOCK.lock();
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
    if dirfd == AT_FDCWD {
        return Ok(with_io(|st| st.cwd.clone()));
    }
    match clone_fd_kind(dirfd) {
        Some(DescKind::Dir(d)) => Ok(d.lock().path.clone()),
        Some(_) => Err(ENOTDIR),
        None => Err(EBADF),
    }
}

pub fn fd_is_readable_file(fd: c_int) -> bool {
    match clone_fd_kind(fd) {
        Some(DescKind::File(f)) => (f.lock().flags & O_ACCMODE) != O_WRONLY,
        _ => false,
    }
}

/// Reads `[offset, offset + want_len)` of a VFS file into a sealed read-only `CAP_KIND_MEMORY` capability of
/// `byte_len` bytes (`File::read_sealed` with `read_at` fallback; `264-KRN-0357`).
pub fn fd_read_sealed_file(fd: c_int, offset: usize, byte_len: usize, want_len: usize) -> Result<usize, ()> {
    let file_arc = match clone_fd_kind(fd) {
        Some(DescKind::File(f)) => f,
        _ => return Err(()),
    };
    let _vfs = VFS_LOCK.lock();
    let f = file_arc.lock();
    if want_len >= byte_len {
        if let Ok(sealed) = f.file.read_sealed(offset as u64, byte_len) {
            return Ok(sealed);
        }
    }
    let mut temp_pages = Pages::new(byte_len).ok_or(())?;
    let cap_len = want_len.min(temp_pages.len());
    if let Ok(share_cap) = temp_pages.share() {
        let filled = f.file.fill(offset as u64, share_cap);
        let _ = mind::ipc::revoke(share_cap);
        let _ = mind::ipc::drop_cap(share_cap);
        if filled.is_ok() {
            if cap_len < temp_pages.len() {
                temp_pages.as_mut_slice()[cap_len..].fill(0);
            }
            let obj = temp_pages.detach().map_err(|_| ())?;
            let ro = mind::ipc::mint(obj, CAP_READ, 0, 0).map_err(|_| ());
            let _ = mind::ipc::drop_cap(obj);
            return ro;
        }
    }
    f.file.read_at(offset, &mut temp_pages.as_mut_slice()[..cap_len]).map_err(|_| ())?;
    let obj = temp_pages.detach().map_err(|_| ())?;
    let ro = mind::ipc::mint(obj, CAP_READ, 0, 0).map_err(|_| ());
    let _ = mind::ipc::drop_cap(obj);
    ro
}

pub fn pipe_channel_read(chan: &PipeChannel, dst: &mut [u8], nonblock: bool) -> Result<usize, c_int> {
    if dst.is_empty() {
        return Ok(0);
    }
    loop {
        let seq = chan.wake_seq.load(Ordering::Acquire);
        {
            let mut inner = chan.inner.lock();
            match inner.0.read(dst) {
                PipeOutcome::Bytes(n) => {
                    drop(inner);
                    chan.notify_all();
                    return Ok(n);
                }
                PipeOutcome::Eof | PipeOutcome::BrokenPipe => return Ok(0),
                PipeOutcome::WouldBlock => {
                    if nonblock {
                        return Err(EAGAIN);
                    }
                }
            }
        }
        let _ = futex_wait(&chan.wake_seq, seq, 25_000_000);
    }
}

pub fn pipe_channel_write(chan: &PipeChannel, src: &[u8], nonblock: bool) -> Result<usize, c_int> {
    if src.is_empty() {
        if chan.inner.lock().0.readers == 0 {
            return Err(EPIPE);
        }
        return Ok(0);
    }
    let mut done = 0usize;
    loop {
        let seq = chan.wake_seq.load(Ordering::Acquire);
        {
            let mut inner = chan.inner.lock();
            match inner.0.write(&src[done..]) {
                PipeOutcome::Bytes(n) => {
                    done += n;
                    drop(inner);
                    chan.notify_all();
                    if done >= src.len() || nonblock {
                        return Ok(done);
                    }
                    continue;
                }
                PipeOutcome::BrokenPipe | PipeOutcome::Eof => {
                    return if done > 0 { Ok(done) } else { Err(EPIPE) };
                }
                PipeOutcome::WouldBlock => {
                    if nonblock {
                        return if done > 0 { Ok(done) } else { Err(EAGAIN) };
                    }
                }
            }
        }
        let _ = futex_wait(&chan.wake_seq, seq, 25_000_000);
    }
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
            Ok(d) => match install_fd_entry(3, FdEntry { kind: DescKind::Dir(Arc::new(PosixMutex::new(d))), cloexec }) {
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

    let opened = {
        let _vfs = VFS_LOCK.lock();
        File::open_mode(&resolved, mode_bits)
    };
    match opened {
        Ok(file) => {
            let offset = if (flags & O_APPEND) != 0 { file.size() } else { 0 };
            let entry = FdEntry {
                kind: DescKind::File(Arc::new(PosixMutex::new(OpenVfsFile {
                    path: resolved,
                    flags,
                    offset,
                    file: core::mem::ManuallyDrop::new(file),
                    locks: Vec::new(),
                }))),
                cloexec,
            };
            match install_fd_entry(3, entry) {
                Ok(fd) => fd,
                Err(e) => fail_i32(e),
            }
        }
        Err(fs::Error::IsDirectory) if acc == O_RDONLY && (flags & (O_CREAT | O_TRUNC)) == 0 => match open_dir_state(&resolved) {
            Ok(d) => match install_fd_entry(3, FdEntry { kind: DescKind::Dir(Arc::new(PosixMutex::new(d))), cloexec }) {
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
    match with_io(|st| st.take_slot(fd)) {
        Ok(entry) => {
            drop_fd_entry(entry);
            0
        }
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize {
    if buf.is_null() && count > 0 {
        return fail(EFAULT);
    }
    let Some(kind) = clone_fd_kind(fd) else {
        return fail(EBADF);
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
            let _vfs = VFS_LOCK.lock();
            let mut f = f.lock();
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
        DescKind::Shm(s) => {
            let mut s = s.lock();
            let vis = s.visible_size;
            let off = s.offset;
            if off >= vis || dst.is_empty() {
                return 0;
            }
            let take = dst.len().min(vis - off);
            let Some(full) = s.as_slice_full() else {
                return fail(EIO);
            };
            dst[..take].copy_from_slice(&full[off..off + take]);
            s.offset = off + take;
            take as isize
        }
        DescKind::PipeRead { pipe, flags } => match pipe_channel_read(&pipe, dst, (flags & O_NONBLOCK) != 0) {
            Ok(n) => n as isize,
            Err(e) => fail(e),
        },
        DescKind::PipeWrite { .. } => fail(EBADF),
        DescKind::UnixPair { rx, flags, .. } => match pipe_channel_read(&rx, dst, (flags & O_NONBLOCK) != 0) {
            Ok(n) => n as isize,
            Err(e) => fail(e),
        },
        DescKind::CrossIpc(end) => match end.read_bytes(dst, end.is_nonblocking()) {
            Ok(n) => n as isize,
            Err(e) => fail(e),
        },
        DescKind::Socket(_) => crate::net_c::recv(fd, buf, count, 0),
    }
}

#[no_mangle]
pub unsafe extern "C" fn write(fd: c_int, buf: *const c_void, count: usize) -> isize {
    if buf.is_null() && count > 0 {
        return fail(EFAULT);
    }
    let Some(kind) = clone_fd_kind(fd) else {
        return fail(EBADF);
    };
    let src = if count == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, count) };
    match kind {
        DescKind::ConsoleOut => {
            if !src.is_empty() {
                let _g = CONSOLE_LOCK.lock();
                mind::process::log(src);
            }
            src.len() as isize
        }
        DescKind::ConsoleIn => fail(EBADF),
        DescKind::Dir(_) => fail(EISDIR),
        DescKind::File(f) => {
            let _vfs = VFS_LOCK.lock();
            let mut f = f.lock();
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
        DescKind::Shm(s) => {
            let mut s = s.lock();
            if !s.writable {
                return fail(EBADF);
            }
            if src.is_empty() {
                return 0;
            }
            let off = s.offset;
            let Some(end) = off.checked_add(src.len()) else {
                return fail(EFBIG);
            };
            if end > s.visible_size {
                if let Err(e) = s.resize(end) {
                    return fail(e);
                }
            }
            let Some(full) = s.as_mut_slice_full() else {
                return fail(EIO);
            };
            full[off..end].copy_from_slice(src);
            s.offset = end;
            src.len() as isize
        }
        DescKind::PipeRead { .. } => fail(EBADF),
        DescKind::PipeWrite { pipe, flags } => match pipe_channel_write(&pipe, src, (flags & O_NONBLOCK) != 0) {
            Ok(n) => n as isize,
            Err(e) => fail(e),
        },
        DescKind::UnixPair { tx, flags, .. } => match pipe_channel_write(&tx, src, (flags & O_NONBLOCK) != 0) {
            Ok(n) => n as isize,
            Err(e) => fail(e),
        },
        DescKind::CrossIpc(end) => match end.write_bytes(src, end.is_nonblocking()) {
            Ok(n) => n as isize,
            Err(e) => fail(e),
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
    let dst = if count == 0 { &mut [][..] } else { core::slice::from_raw_parts_mut(buf as *mut u8, count) };
    match clone_fd_kind(fd) {
        Some(DescKind::File(file_arc)) => {
            let _vfs = VFS_LOCK.lock();
            let f = file_arc.lock();
            if (f.flags & O_ACCMODE) == O_WRONLY {
                return fail(EBADF);
            }
            match f.file.read_at(offset as usize, dst) {
                Ok(n) => n as isize,
                Err(e) => fail(map_fs_err(e)),
            }
        }
        Some(DescKind::Shm(shm_arc)) => {
            let mut s = shm_arc.lock();
            let off = offset as usize;
            let vis = s.visible_size;
            if off >= vis || dst.is_empty() {
                return 0;
            }
            let take = dst.len().min(vis - off);
            let Some(full) = s.as_slice_full() else {
                return fail(EIO);
            };
            dst[..take].copy_from_slice(&full[off..off + take]);
            take as isize
        }
        Some(
            DescKind::PipeRead { .. }
            | DescKind::PipeWrite { .. }
            | DescKind::UnixPair { .. }
            | DescKind::CrossIpc(_)
            | DescKind::Socket(_),
        ) => fail(ESPIPE),
        _ => fail(EBADF),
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
    let src = if count == 0 { &[][..] } else { core::slice::from_raw_parts(buf as *const u8, count) };
    match clone_fd_kind(fd) {
        Some(DescKind::File(file_arc)) => {
            let _vfs = VFS_LOCK.lock();
            let mut f = file_arc.lock();
            if (f.flags & O_ACCMODE) == O_RDONLY {
                return fail(EBADF);
            }
            match f.file.write_at(offset as usize, src) {
                Ok(n) => n as isize,
                Err(e) => fail(map_fs_err(e)),
            }
        }
        Some(DescKind::Shm(shm_arc)) => {
            let mut s = shm_arc.lock();
            if !s.writable {
                return fail(EBADF);
            }
            if src.is_empty() {
                return 0;
            }
            let off = offset as usize;
            let Some(end) = off.checked_add(src.len()) else {
                return fail(EFBIG);
            };
            if end > s.visible_size {
                if let Err(e) = s.resize(end) {
                    return fail(e);
                }
            }
            let Some(full) = s.as_mut_slice_full() else {
                return fail(EIO);
            };
            full[off..end].copy_from_slice(src);
            src.len() as isize
        }
        Some(
            DescKind::PipeRead { .. }
            | DescKind::PipeWrite { .. }
            | DescKind::UnixPair { .. }
            | DescKind::CrossIpc(_)
            | DescKind::Socket(_),
        ) => fail(ESPIPE),
        _ => fail(EBADF),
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
    match clone_fd_kind(fd) {
        Some(DescKind::File(file_arc)) => {
            let mut f = file_arc.lock();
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
        Some(DescKind::Shm(shm_arc)) => {
            let mut s = shm_arc.lock();
            let base: i64 = match whence {
                SEEK_SET => 0,
                SEEK_CUR => s.offset as i64,
                SEEK_END => s.visible_size as i64,
                _ => {
                    set_errno(EINVAL);
                    return -1;
                }
            };
            let Some(next) = base.checked_add(offset).filter(|&p| p >= 0) else {
                set_errno(EINVAL);
                return -1;
            };
            s.offset = next as usize;
            next
        }
        Some(_) => {
            set_errno(ESPIPE);
            -1
        }
        None => {
            set_errno(EBADF);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn dup(oldfd: c_int) -> c_int {
    let Some(existing) = clone_fd_entry(oldfd) else {
        return fail_i32(EBADF);
    };
    let next = clone_entry_bump_refs(&existing, false);
    match install_fd_entry(0, next) {
        Ok(fd) => fd,
        Err(e) => {
            if let Some(again) = clone_fd_entry(oldfd) {
                drop_fd_entry(FdEntry { kind: again.kind, cloexec: false });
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
    let Some(existing) = clone_fd_entry(oldfd) else {
        return fail_i32(EBADF);
    };
    if oldfd == newfd {
        return newfd;
    }
    let bumped = clone_entry_bump_refs(&existing, false);
    let old_in_dst = with_io(|st| st.fds[newfd as usize].replace(bumped));
    if let Some(prev) = old_in_dst {
        drop_fd_entry(prev);
    }
    newfd
}

#[no_mangle]
pub unsafe extern "C" fn fcntl(fd: c_int, cmd: c_int, mut args: ...) -> c_int {
    let arg: usize = match cmd {
        F_DUPFD | F_DUPFD_CLOEXEC | F_SETFD | F_SETFL => args.next_arg::<c_int>() as usize,
        F_GETLK | F_SETLK | F_SETLKW => args.next_arg::<*mut Flock>() as usize,
        _ => 0,
    };
    let Some(existing) = clone_fd_entry(fd) else {
        return fail_i32(EBADF);
    };
    match cmd {
        F_DUPFD | F_DUPFD_CLOEXEC => {
            if arg >= MAX_FDS {
                return fail_i32(EINVAL);
            }
            let next = clone_entry_bump_refs(&existing, cmd == F_DUPFD_CLOEXEC);
            match install_fd_entry(arg, next) {
                Ok(nfd) => nfd,
                Err(e) => {
                    drop_fd_entry(FdEntry { kind: existing.kind, cloexec: false });
                    fail_i32(e)
                }
            }
        }
        F_GETFD => c_int::from(existing.cloexec) * FD_CLOEXEC,
        F_SETFD => {
            with_io(|st| {
                if let Some(slot) = st.fds[fd as usize].as_mut() {
                    slot.cloexec = (arg as c_int & FD_CLOEXEC) != 0;
                }
            });
            0
        }
        F_GETFL => match &existing.kind {
            DescKind::File(f) => f.lock().flags,
            DescKind::PipeRead { flags, .. } | DescKind::PipeWrite { flags, .. } | DescKind::UnixPair { flags, .. } => *flags,
            DescKind::CrossIpc(end) => end.get_flags(),
            DescKind::Shm(s) => {
                if s.lock().writable { O_RDWR } else { O_RDONLY }
            }
            DescKind::Socket(s) => s.lock().flags,
            DescKind::ConsoleIn | DescKind::Dir(_) => O_RDONLY,
            DescKind::ConsoleOut => O_WRONLY,
        },
        F_SETFL => {
            let nb = (arg as c_int) & O_NONBLOCK;
            with_io(|st| {
                if let Some(slot) = st.fds[fd as usize].as_mut() {
                    match &mut slot.kind {
                        DescKind::File(f) => {
                            let mut b = f.lock();
                            b.flags = (b.flags & !O_NONBLOCK) | nb;
                        }
                        DescKind::PipeRead { flags, .. }
                        | DescKind::PipeWrite { flags, .. }
                        | DescKind::UnixPair { flags, .. } => {
                            *flags = (*flags & !O_NONBLOCK) | nb;
                        }
                        DescKind::CrossIpc(end) => {
                            end.set_nonblocking(nb != 0);
                        }
                        DescKind::Socket(s) => {
                            let mut b = s.lock();
                            b.flags = (b.flags & !O_NONBLOCK) | nb;
                        }
                        _ => {}
                    }
                }
            });
            0
        }
        F_GETLK | F_SETLK | F_SETLKW => {
            let fl_ptr = arg as *mut Flock;
            if fl_ptr.is_null() {
                return fail_i32(EFAULT);
            }
            let DescKind::File(file_arc) = &existing.kind else {
                return fail_i32(EBADF);
            };
            let _vfs = VFS_LOCK.lock();
            let mut b = file_arc.lock();
            let fl = &mut *fl_ptr;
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
    let chan = Arc::new(PipeChannel::new());
    let rfd = match install_fd_entry(3, FdEntry { kind: DescKind::PipeRead { pipe: Arc::clone(&chan), flags: O_RDONLY | fl }, cloexec }) {
        Ok(fd) => fd,
        Err(e) => return fail_i32(e),
    };
    let wfd = match install_fd_entry(3, FdEntry { kind: DescKind::PipeWrite { pipe: chan, flags: O_WRONLY | fl }, cloexec }) {
        Ok(fd) => fd,
        Err(e) => {
            let _ = close(rfd);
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
    let cwd = with_io(|st| st.cwd.clone());
    let Ok(resolved) = resolve_path(&cwd, raw) else {
        return fail_i32(EINVAL);
    };
    let res = {
        let _vfs = VFS_LOCK.lock();
        fs::metadata(&resolved)
    };
    match res {
        Ok(meta) => {
            *statbuf = metadata_to_stat(meta, fnv1a(&resolved));
            0
        }
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn lstat(pathname: *const c_char, statbuf: *mut Stat) -> c_int {
    stat(pathname, statbuf)
}

#[no_mangle]
pub unsafe extern "C" fn fstat(fd: c_int, statbuf: *mut Stat) -> c_int {
    if statbuf.is_null() {
        return fail_i32(EFAULT);
    }
    let Some(kind) = clone_fd_kind(fd) else {
        return fail_i32(EBADF);
    };
    match kind {
        DescKind::ConsoleIn | DescKind::ConsoleOut => {
            *statbuf = Stat { st_dev: 1, st_ino: (fd as u64) + 1, st_mode: S_IFCHR | 0o666, st_nlink: 1, st_blksize: 4096, ..Stat::default() };
            0
        }
        DescKind::File(f) => {
            let _vfs = VFS_LOCK.lock();
            let b = f.lock();
            match b.file.metadata() {
                Ok(meta) => {
                    *statbuf = metadata_to_stat(meta, fnv1a(&b.path));
                    0
                }
                Err(e) => fail_i32(map_fs_err(e)),
            }
        }
        DescKind::Shm(s) => {
            let b = s.lock();
            let sz = b.visible_size as i64;
            *statbuf = Stat {
                st_dev: 2,
                st_ino: Arc::as_ptr(&s) as u64,
                st_mode: S_IFREG | if b.writable { 0o600 } else { 0o400 },
                st_nlink: 1,
                st_size: sz,
                st_blksize: 4096,
                st_blocks: (sz + 511) / 512,
                ..Stat::default()
            };
            0
        }
        DescKind::Dir(d) => {
            let b = d.lock();
            *statbuf = Stat { st_dev: 1, st_ino: fnv1a(&b.path).max(1), st_mode: S_IFDIR | 0o755, st_nlink: 2, st_blksize: 4096, ..Stat::default() };
            0
        }
        DescKind::PipeRead { pipe, .. } | DescKind::PipeWrite { pipe, .. } => {
            let avail = pipe.inner.lock().0.readable_bytes() as i64;
            *statbuf = Stat {
                st_dev: 1,
                st_ino: Arc::as_ptr(&pipe) as u64,
                st_mode: S_IFIFO | 0o600,
                st_nlink: 1,
                st_size: avail,
                st_blksize: 4096,
                ..Stat::default()
            };
            0
        }
        DescKind::UnixPair { rx, .. } => {
            let avail = rx.inner.lock().0.readable_bytes() as i64;
            *statbuf = Stat {
                st_dev: 1,
                st_ino: Arc::as_ptr(&rx) as u64,
                st_mode: S_IFSOCK | 0o600,
                st_nlink: 1,
                st_size: avail,
                st_blksize: 4096,
                ..Stat::default()
            };
            0
        }
        DescKind::CrossIpc(end) => {
            *statbuf = Stat {
                st_dev: 1,
                st_ino: Arc::as_ptr(&end) as u64,
                st_mode: S_IFSOCK | 0o600,
                st_nlink: 1,
                st_size: end.readable_bytes() as i64,
                st_blksize: 4096,
                ..Stat::default()
            };
            0
        }
        DescKind::Socket(s) => {
            *statbuf = Stat {
                st_dev: 1,
                st_ino: Arc::as_ptr(&s) as u64,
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
    match clone_fd_kind(fd) {
        Some(DescKind::File(file_arc)) => {
            let _vfs = VFS_LOCK.lock();
            let mut b = file_arc.lock();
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
        Some(DescKind::Shm(shm_arc)) => match shm_arc.lock().resize(length as usize) {
            Ok(()) => 0,
            Err(e) => fail_i32(e),
        },
        _ => fail_i32(EBADF),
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
pub unsafe extern "C" fn mkdirat(dirfd: c_int, pathname: *const c_char, _mode: u32) -> c_int {
    let Some(raw) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    let base = match base_for_at(dirfd) {
        Ok(b) => b,
        Err(e) => return fail_i32(e),
    };
    let Ok(resolved) = resolve_path(&base, raw) else {
        return fail_i32(EINVAL);
    };
    let _vfs = VFS_LOCK.lock();
    if fs::metadata(&resolved).is_ok() {
        return fail_i32(EEXIST);
    }
    match fs::mkdir(&resolved) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mkdir(pathname: *const c_char, mode: u32) -> c_int {
    mkdirat(AT_FDCWD, pathname, mode)
}

#[no_mangle]
pub unsafe extern "C" fn unlink(pathname: *const c_char) -> c_int {
    let Some(raw) = c_str_slice(pathname) else {
        return fail_i32(EFAULT);
    };
    let cwd = with_io(|st| st.cwd.clone());
    let Ok(resolved) = resolve_path(&cwd, raw) else {
        return fail_i32(EINVAL);
    };
    let _vfs = VFS_LOCK.lock();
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
    let cwd = with_io(|st| st.cwd.clone());
    let Ok(resolved) = resolve_path(&cwd, raw) else {
        return fail_i32(EINVAL);
    };
    let _vfs = VFS_LOCK.lock();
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
    let cwd = with_io(|st| st.cwd.clone());
    let (Ok(old_res), Ok(new_res)) = (resolve_path(&cwd, old_raw), resolve_path(&cwd, new_raw)) else {
        return fail_i32(EINVAL);
    };
    let (v1, _) = fs::split(&old_res);
    let (v2, _) = fs::split(&new_res);
    if !v1.eq_ignore_ascii_case(v2) {
        return fail_i32(EXDEV);
    }
    let _vfs = VFS_LOCK.lock();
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
    match clone_fd_kind(fd) {
        Some(DescKind::File(f)) => {
            let _vfs = VFS_LOCK.lock();
            match f.lock().file.flush() {
                Ok(()) => 0,
                Err(e) => fail_i32(map_fs_err(e)),
            }
        }
        Some(DescKind::Dir(d)) => {
            let path = d.lock().path.clone();
            let _vfs = VFS_LOCK.lock();
            match Dir::open(&path).and_then(|dir| dir.flush()) {
                Ok(()) => 0,
                Err(e) => fail_i32(map_fs_err(e)),
            }
        }
        Some(DescKind::ConsoleIn | DescKind::ConsoleOut | DescKind::Shm(_)) => 0,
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
    with_io(|st| {
        let prev = st.umask_bits;
        st.umask_bits = mask & 0o777;
        prev
    })
}

#[no_mangle]
pub unsafe extern "C" fn chmod(pathname: *const c_char, _mode: u32) -> c_int {
    let mut st = Stat::default();
    stat(pathname, &mut st)
}

#[no_mangle]
pub extern "C" fn fchmod(fd: c_int, _mode: u32) -> c_int {
    match clone_fd_kind(fd) {
        Some(DescKind::File(_) | DescKind::Dir(_) | DescKind::Shm(_)) => 0,
        Some(_) => fail_i32(EINVAL),
        None => fail_i32(EBADF),
    }
}

#[no_mangle]
pub unsafe extern "C" fn chdir(path: *const c_char) -> c_int {
    let Some(raw) = c_str_slice(path) else {
        return fail_i32(EFAULT);
    };
    let cwd = with_io(|st| st.cwd.clone());
    let Ok(resolved) = resolve_path(&cwd, raw) else {
        return fail_i32(EINVAL);
    };
    let meta = {
        let _vfs = VFS_LOCK.lock();
        fs::metadata(&resolved)
    };
    match meta {
        Ok(m) if m.is_dir => {
            with_io(|st| st.cwd = resolved);
            0
        }
        Ok(_) => fail_i32(ENOTDIR),
        Err(e) => fail_i32(map_fs_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn getcwd(buf: *mut c_char, size: usize) -> *mut c_char {
    let cwd = with_io(|st| st.cwd.clone());
    let disp = to_posix_display(&cwd);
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
    match clone_fd_kind(fd) {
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
    match clone_fd_kind(fd) {
        Some(DescKind::Dir(_)) => Box::into_raw(Box::new(DirStream { fd })),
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
    let dir_arc = match clone_fd_kind((*dirp).fd) {
        Some(DescKind::Dir(d)) => d,
        _ => {
            set_errno(EBADF);
            return ptr::null_mut();
        }
    };
    let mut d = dir_arc.lock();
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
    if let Some(DescKind::Dir(d)) = clone_fd_kind((*dirp).fd) {
        d.lock().index = 0;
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

/// Arbitrary POSIX `fork` does not exist on MIND Core (`MC-12.3`); package helpers spawn via `<sys/mind_helper.h>`.
#[no_mangle]
pub extern "C" fn fork() -> c_int {
    fail_i32(ENOSYS)
}
