//! Package helper spawning over `loader.wit` `1.13.0` (`begin-helper`, `limit-cpu`, `grant`, `grant-memory`,
//! `watch`, `stop`, `program-of`), cross-process duplex IPC ring + endpoint channel (`mind_ipc_pair` /
//! `mind_ipc_adopt`), anonymous `CAP_KIND_MEMORY` shared-memory FDs (`mind_shm_create` / `mind_shm_adopt`), and
//! capability/IPC wrappers (`<sys/mind_helper.h>`, `264-KRN-0358`, `650-DEV-0018`).

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use mind::abi::{
    CAP_BADGE, CAP_GRANT, CAP_KEEP, CAP_KIND_ENDPOINT, CAP_KIND_MEMORY, CAP_KIND_NONE, CAP_READ, CAP_WRITE,
    EXIT_FAULT, EXIT_KILLED, HEAP_PAGE_SIZE, MSG_FLAG_CALL, MSG_FLAG_EXIT, MSG_FLAG_IRQ, PROT_READ, PROT_WRITE,
    SLOT_DYNAMIC, SLOT_FIRMWARE, SLOT_LOADER,
};
use mind::idl::loader;
use mind::ipc::{drop_cap, mint, reply, Endpoint, Message};
use mind::mem::{Mapping, Pages};
use mind::sys::Error as SysError;
use crate::errno_c::{
    fail_i32, set_errno, EACCES, EAGAIN, EBADF, EBUSY, ECHILD, EFAULT, EINVAL, EIO, EMFILE, ENOENT, ENOMEM, ENOSPC,
    ENOTSUP, EPIPE, ERANGE, ESRCH, ETIMEDOUT,
};
use crate::fd::{
    adopt_shm_slot_fd, clone_fd_kind, create_anonymous_shm_fd, install_fd_entry, DescKind, FdEntry, ShmObject,
    O_CLOEXEC, O_NONBLOCK, O_RDWR,
};
use crate::net_c::{POLLERR, POLLHUP, POLLIN, POLLOUT, SHUT_RD, SHUT_RDWR, SHUT_WR, SOCK_CLOEXEC, SOCK_NONBLOCK};
use crate::string_c::c_str_slice;
use crate::sync_lock::PosixMutex;

pub const MIND_HELPER_GRANT_SLOT: u8 = 1;
pub const MIND_HELPER_GRANT_ENDPOINT: u8 = 2;
pub const MIND_HELPER_GRANT_MEMORY: u8 = 3;
pub const MIND_HELPER_GRANT_IPC_FD: u8 = 4;
pub const MIND_HELPER_GRANT_SHM_FD: u8 = 5;

pub const MIND_HELPER_NO_WATCH: u16 = 1 << 0;
pub const WNOHANG: c_int = 1;

const CAP_ALL_MASK: u8 = CAP_READ | CAP_WRITE | CAP_GRANT | CAP_KEEP | CAP_BADGE;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MindHelperGrant {
    pub kind: u8,
    pub dst_slot: u8,
    pub rights: u8,
    pub reserved: u8,
    pub src: u64,
}

#[repr(C)]
pub struct MindHelperSpawn {
    pub helper_path: *const c_char,
    pub args: *const c_char,
    pub memory_mib: u16,
    pub flags: u16,
    pub cpu_budget_us: u32,
    pub cpu_period_us: u32,
    pub grants: *const MindHelperGrant,
    pub grant_count: usize,
}

const IPC_MAGIC: u32 = 0x4D49_5043; // "MIPC"
const IPC_PAGE_BYTES: usize = 65536;
const IPC_RING_CAP: usize = 28 * 1024;
const TAG_SCM_SHM: usize = 0x5343_4D5F_5348_4D31; // "SCM_SHM1"

#[repr(C)]
struct SharedIpcPage {
    magic: AtomicU32,
    side0_refs: AtomicU32,
    side1_refs: AtomicU32,
    side1_reserved_for_child: AtomicU32,
    side0_pid: AtomicU64,
    side1_pid: AtomicU64,
    rx_waiting: [AtomicU32; 2],
    scm_pending: [AtomicU32; 2],
    ab_closed_wr: AtomicU32,
    ba_closed_wr: AtomicU32,
    ab_head: AtomicU32,
    ab_tail: AtomicU32,
    ba_head: AtomicU32,
    ba_tail: AtomicU32,
    _pad: [u32; 16],
    ab_data: [u8; IPC_RING_CAP],
    ba_data: [u8; IPC_RING_CAP],
}

const _: () = assert!(core::mem::size_of::<SharedIpcPage>() <= IPC_PAGE_BYTES);

enum IpcBacking {
    Owned(Pages),
    Mapped(Mapping),
}

impl IpcBacking {
    fn base_ptr(&self) -> *mut SharedIpcPage {
        match self {
            Self::Owned(p) => p.address() as *mut SharedIpcPage,
            Self::Mapped(m) => m.address() as *mut SharedIpcPage,
        }
    }
}

/// One end (`side = 0` or `side = 1`) of a cross-process duplex byte + `CAP_KIND_MEMORY` channel.
pub struct CrossIpcEnd {
    backing: Arc<IpcBacking>,
    shm_cap: usize,
    rx_ep: Endpoint,
    tx_ep: Endpoint,
    peer_rx_ep_for_grant: Option<Endpoint>,
    owns_caps: bool,
    side: u8,
    nonblock: AtomicBool,
    local_shut_rd: AtomicBool,
    local_shut_wr: AtomicBool,
    io_lock_rx: PosixMutex<()>,
    io_lock_tx: PosixMutex<()>,
}

unsafe impl Send for CrossIpcEnd {}
unsafe impl Sync for CrossIpcEnd {}

impl Drop for CrossIpcEnd {
    fn drop(&mut self) {
        if self.owns_caps {
            let _ = drop_cap(self.shm_cap);
            let _ = drop_cap(self.rx_ep.0);
            let _ = drop_cap(self.tx_ep.0);
            if let Some(ep) = self.peer_rx_ep_for_grant {
                let _ = drop_cap(ep.0);
            }
        }
    }
}

impl CrossIpcEnd {
    #[inline]
    fn shared(&self) -> &SharedIpcPage {
        unsafe { &*self.backing.base_ptr() }
    }

    #[inline]
    pub fn is_nonblocking(&self) -> bool {
        self.nonblock.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn set_nonblocking(&self, nb: bool) {
        self.nonblock.store(nb, Ordering::Relaxed);
    }

    #[inline]
    pub fn get_flags(&self) -> c_int {
        O_RDWR | if self.is_nonblocking() { O_NONBLOCK } else { 0 }
    }

    pub fn on_fd_dup(&self) {
        let sh = self.shared();
        if self.side == 0 {
            sh.side0_refs.fetch_add(1, Ordering::AcqRel);
        } else {
            sh.side1_refs.fetch_add(1, Ordering::AcqRel);
        }
    }

    pub fn on_fd_close(&self) {
        let sh = self.shared();
        let prev = if self.side == 0 {
            sh.side0_refs.fetch_sub(1, Ordering::AcqRel)
        } else {
            sh.side1_refs.fetch_sub(1, Ordering::AcqRel)
        };
        if prev <= 1 {
            if self.side == 0 {
                sh.ab_closed_wr.store(1, Ordering::Release);
            } else {
                sh.ba_closed_wr.store(1, Ordering::Release);
            }
            self.wake_peer();
        }
    }

    pub fn shutdown(&self, how: c_int) {
        let sh = self.shared();
        if how == SHUT_RD || how == SHUT_RDWR {
            self.local_shut_rd.store(true, Ordering::Release);
        }
        if how == SHUT_WR || how == SHUT_RDWR {
            self.local_shut_wr.store(true, Ordering::Release);
            if self.side == 0 {
                sh.ab_closed_wr.store(1, Ordering::Release);
            } else {
                sh.ba_closed_wr.store(1, Ordering::Release);
            }
            self.wake_peer();
        }
    }

    #[inline]
    fn peer_dead(&self) -> bool {
        let sh = self.shared();
        let (refs, pid) = if self.side == 0 {
            (sh.side1_refs.load(Ordering::Acquire), sh.side1_pid.load(Ordering::Acquire))
        } else {
            (sh.side0_refs.load(Ordering::Acquire), sh.side0_pid.load(Ordering::Acquire))
        };
        if refs == 0 {
            return true;
        }
        if pid != 0 && !mind::process::alive(pid) {
            return true;
        }
        false
    }

    #[inline]
    fn peer_closed_write(&self) -> bool {
        if self.peer_dead() {
            return true;
        }
        let sh = self.shared();
        if self.side == 0 {
            sh.ba_closed_wr.load(Ordering::Acquire) != 0
        } else {
            sh.ab_closed_wr.load(Ordering::Acquire) != 0
        }
    }

    #[inline]
    fn wake_peer(&self) {
        let peer_idx = if self.side == 0 { 1 } else { 0 };
        if self.shared().rx_waiting[peer_idx].swap(0, Ordering::AcqRel) != 0 {
            let _ = self.tx_ep.send_timeout(&Message::new(0, 0), 1);
        }
    }

    #[inline]
    pub fn readable_bytes(&self) -> usize {
        let sh = self.shared();
        let (head, tail) = if self.side == 0 {
            (sh.ba_head.load(Ordering::Acquire) as usize, sh.ba_tail.load(Ordering::Acquire) as usize)
        } else {
            (sh.ab_head.load(Ordering::Acquire) as usize, sh.ab_tail.load(Ordering::Acquire) as usize)
        };
        tail.wrapping_sub(head).min(IPC_RING_CAP)
    }

    #[inline]
    pub fn has_pending_scm(&self) -> bool {
        let dir = if self.side == 0 { 1 } else { 0 };
        self.shared().scm_pending[dir].load(Ordering::Acquire) > 0
    }

    #[inline]
    fn writable_bytes(&self) -> usize {
        let sh = self.shared();
        let (head, tail) = if self.side == 0 {
            (sh.ab_head.load(Ordering::Acquire) as usize, sh.ab_tail.load(Ordering::Acquire) as usize)
        } else {
            (sh.ba_head.load(Ordering::Acquire) as usize, sh.ba_tail.load(Ordering::Acquire) as usize)
        };
        let used = tail.wrapping_sub(head).min(IPC_RING_CAP);
        IPC_RING_CAP.saturating_sub(used)
    }

    pub fn poll_events(&self, events: i16) -> i16 {
        let mut rev = 0i16;
        let avail = self.readable_bytes();
        let hup = self.peer_closed_write();
        if (events & POLLIN) != 0 && (avail > 0 || self.has_pending_scm() || hup) {
            rev |= POLLIN;
        }
        if hup {
            rev |= POLLHUP;
        }
        if self.peer_dead() {
            if (events & POLLOUT) != 0 {
                rev |= POLLERR;
            }
        } else if (events & POLLOUT) != 0 && !self.local_shut_wr.load(Ordering::Acquire) && self.writable_bytes() > 0 {
            rev |= POLLOUT;
        }
        rev
    }

    pub fn read_bytes(&self, dst: &mut [u8], nonblock: bool) -> Result<usize, c_int> {
        if dst.is_empty() || self.local_shut_rd.load(Ordering::Acquire) {
            return Ok(0);
        }
        let my_idx = self.side as usize;
        loop {
            {
                let _rx = self.io_lock_rx.lock();
                let sh = self.shared();
                let (head_atom, tail_atom, ring_ptr) = if self.side == 0 {
                    (&sh.ba_head, &sh.ba_tail, sh.ba_data.as_ptr())
                } else {
                    (&sh.ab_head, &sh.ab_tail, sh.ab_data.as_ptr())
                };
                let head = head_atom.load(Ordering::Relaxed) as usize;
                let tail = tail_atom.load(Ordering::Acquire) as usize;
                let avail = tail.wrapping_sub(head).min(IPC_RING_CAP);
                if avail > 0 {
                    let take = dst.len().min(avail);
                    let start = head % IPC_RING_CAP;
                    let first = take.min(IPC_RING_CAP - start);
                    unsafe {
                        ptr::copy_nonoverlapping(ring_ptr.add(start), dst.as_mut_ptr(), first);
                        if take > first {
                            ptr::copy_nonoverlapping(ring_ptr, dst.as_mut_ptr().add(first), take - first);
                        }
                    }
                    head_atom.store(head.wrapping_add(take) as u32, Ordering::Release);
                    drop(_rx);
                    self.wake_peer();
                    return Ok(take);
                }
                if self.peer_closed_write() {
                    return Ok(0);
                }
                if nonblock {
                    return Err(EAGAIN);
                }
            }
            self.shared().rx_waiting[my_idx].store(1, Ordering::SeqCst);
            if self.readable_bytes() == 0 && !self.peer_closed_write() && !self.has_pending_scm() {
                let _ = self.rx_ep.recv_timeout(0, 5);
            }
            self.shared().rx_waiting[my_idx].store(0, Ordering::Release);
        }
    }

    pub fn write_bytes(&self, src: &[u8], nonblock: bool) -> Result<usize, c_int> {
        if self.local_shut_wr.load(Ordering::Acquire) || self.peer_dead() {
            return Err(EPIPE);
        }
        if src.is_empty() {
            return Ok(0);
        }
        let my_idx = self.side as usize;
        let mut written = 0usize;
        loop {
            {
                let _tx = self.io_lock_tx.lock();
                if self.peer_dead() {
                    return if written > 0 { Ok(written) } else { Err(EPIPE) };
                }
                let sh = self.shared();
                let (head_atom, tail_atom, ring_ptr) = if self.side == 0 {
                    (&sh.ab_head, &sh.ab_tail, sh.ab_data.as_ptr() as *mut u8)
                } else {
                    (&sh.ba_head, &sh.ba_tail, sh.ba_data.as_ptr() as *mut u8)
                };
                let head = head_atom.load(Ordering::Acquire) as usize;
                let tail = tail_atom.load(Ordering::Relaxed) as usize;
                let used = tail.wrapping_sub(head).min(IPC_RING_CAP);
                let space = IPC_RING_CAP.saturating_sub(used);
                if space > 0 {
                    let chunk = (src.len() - written).min(space);
                    let start = tail % IPC_RING_CAP;
                    let first = chunk.min(IPC_RING_CAP - start);
                    unsafe {
                        ptr::copy_nonoverlapping(src.as_ptr().add(written), ring_ptr.add(start), first);
                        if chunk > first {
                            ptr::copy_nonoverlapping(src.as_ptr().add(written + first), ring_ptr, chunk - first);
                        }
                    }
                    tail_atom.store(tail.wrapping_add(chunk) as u32, Ordering::Release);
                    written += chunk;
                    drop(_tx);
                    self.wake_peer();
                    if written >= src.len() || nonblock {
                        return Ok(written);
                    }
                    continue;
                }
                if nonblock {
                    return if written > 0 { Ok(written) } else { Err(EAGAIN) };
                }
            }
            self.shared().rx_waiting[my_idx].store(1, Ordering::SeqCst);
            if self.writable_bytes() == 0 && !self.peer_dead() {
                let _ = self.rx_ep.recv_timeout(0, 5);
            }
            self.shared().rx_waiting[my_idx].store(0, Ordering::Release);
        }
    }

    pub fn send_scm_shm_fds(&self, fds: &[c_int]) -> Result<(), c_int> {
        if fds.is_empty() {
            return Ok(());
        }
        let mut caps_to_send: Vec<(usize, usize, bool)> = Vec::with_capacity(fds.len());
        for &fd in fds {
            match clone_fd_kind(fd) {
                Some(DescKind::Shm(shm_arc)) => {
                    let shm = shm_arc.lock();
                    let Some(cap) = shm.cap() else {
                        return Err(EINVAL);
                    };
                    caps_to_send.push((cap, shm.visible_size, shm.writable));
                }
                Some(_) => return Err(ENOTSUP),
                None => return Err(EBADF),
            }
        }
        let dir = self.side as usize;
        self.shared().scm_pending[dir].fetch_add(caps_to_send.len() as u32, Ordering::AcqRel);
        self.wake_peer();
        for (cap, vis_size, writable) in caps_to_send {
            let rights = if writable { CAP_READ | CAP_WRITE | CAP_GRANT } else { CAP_READ };
            let packed = (vis_size & ((1usize << 62) - 1)) | if writable { 1usize << 62 } else { 0 };
            let msg = Message::new(TAG_SCM_SHM, packed).with_cap(cap, rights);
            if self.tx_ep.call_timeout(&msg, 0, 5_000).is_err() {
                self.shared().scm_pending[dir].fetch_sub(1, Ordering::AcqRel);
                return Err(EPIPE);
            }
        }
        Ok(())
    }

    pub fn recv_scm_shm_fds(&self, cloexec: bool) -> Result<Vec<c_int>, c_int> {
        let dir = if self.side == 0 { 1 } else { 0 };
        let mut received_fds = Vec::new();
        while self.shared().scm_pending[dir].load(Ordering::Acquire) > 0 {
            let _slot_guard = SCM_RECV_SLOT_LOCK.lock();
            let Some(tmp_slot) = find_free_fixed_slot() else {
                return Err(EMFILE);
            };
            let rec = match self.rx_ep.recv_timeout(tmp_slot, 5_000) {
                Ok(r) => r,
                Err(_) => return Err(EAGAIN),
            };
            if !rec.cap_received || rec.data[0] != TAG_SCM_SHM {
                if rec.cap_received {
                    let _ = drop_cap(tmp_slot);
                }
                if rec.is_call {
                    let _ = reply(&Message::new(0, 0));
                }
                continue;
            }
            let vis_size = rec.data[1] & ((1usize << 62) - 1);
            let writable = (rec.data[1] & (1usize << 62)) != 0;
            let info = mind::dev::cap_info(tmp_slot);
            let cap_bytes = if info.0 == CAP_KIND_MEMORY { info.2 } else { 0 };
            let actual_writable = writable && (info.1 & (CAP_WRITE as usize)) != 0;
            let rights = if actual_writable {
                CAP_READ | CAP_WRITE | if (info.1 & (CAP_GRANT as usize)) != 0 { CAP_GRANT } else { 0 }
            } else {
                CAP_READ
            };
            let dyn_res = mint(tmp_slot, rights, 0, 0);
            let _ = drop_cap(tmp_slot);
            if rec.is_call {
                let _ = reply(&Message::new(0, 0));
            }
            self.shared().scm_pending[dir].fetch_sub(1, Ordering::AcqRel);
            drop(_slot_guard);

            let Ok(dyn_cap) = dyn_res else {
                for fd in received_fds {
                    let _ = crate::fd::close(fd);
                }
                return Err(ENOMEM);
            };
            let obj = ShmObject::from_adopted_cap(dyn_cap, cap_bytes, vis_size.min(cap_bytes), actual_writable);
            match install_fd_entry(3, FdEntry { kind: DescKind::Shm(Arc::new(PosixMutex::new(obj))), cloexec }) {
                Ok(fd) => received_fds.push(fd),
                Err(e) => {
                    for fd in received_fds {
                        let _ = crate::fd::close(fd);
                    }
                    return Err(e);
                }
            }
        }
        Ok(received_fds)
    }

    fn grant_into_session(&self, session: u32, dst_slot: u8) -> Result<(), c_int> {
        if self.side != 1 {
            return Err(EINVAL);
        }
        if dst_slot == 0 || (dst_slot as usize) + 2 >= SLOT_DYNAMIC {
            return Err(EINVAL);
        }
        if [dst_slot as usize, dst_slot as usize + 1, dst_slot as usize + 2].contains(&SLOT_FIRMWARE) {
            return Err(EACCES);
        }
        let child_rx = self.rx_ep.0;
        let child_tx_src = self.tx_ep.0;
        let tx_only = mint(child_tx_src, CAP_WRITE | CAP_GRANT, 0, 0).map_err(map_sys_err)?;
        let r1 = loader::grant_memory(Endpoint::LOADER, session, dst_slot, self.shm_cap);
        let r2 = if matches!(r1, Ok(Ok(()))) {
            loader::grant(Endpoint::LOADER, session, dst_slot + 1, child_rx)
        } else {
            Ok(Ok(()))
        };
        let r3 = if matches!(r1, Ok(Ok(()))) && matches!(r2, Ok(Ok(()))) {
            loader::grant(Endpoint::LOADER, session, dst_slot + 2, tx_only)
        } else {
            Ok(Ok(()))
        };
        let _ = drop_cap(tx_only);
        check_loader_res(r1)?;
        check_loader_res(r2)?;
        check_loader_res(r3)?;
        Ok(())
    }

    fn bind_spawned_child(&self, child_pid: u64) {
        let sh = self.shared();
        sh.side1_refs.fetch_add(1, Ordering::AcqRel);
        sh.side1_reserved_for_child.store(1, Ordering::Release);
        sh.side1_pid.store(child_pid, Ordering::Release);
    }
}

static SCM_RECV_SLOT_LOCK: PosixMutex<()> = PosixMutex::new(());

fn find_free_fixed_slot() -> Option<usize> {
    for slot in (1..SLOT_DYNAMIC).rev() {
        if slot == SLOT_FIRMWARE || slot == SLOT_LOADER {
            continue;
        }
        if mind::dev::cap_info(slot).0 == CAP_KIND_NONE {
            return Some(slot);
        }
    }
    None
}

fn map_sys_err(e: SysError) -> c_int {
    match e {
        SysError::Invalid => EINVAL,
        SysError::NoSlot => EMFILE,
        SysError::Rights => EACCES,
        SysError::NotFound => ESRCH,
        SysError::Peer => EPIPE,
        SysError::NoMemory => ENOMEM,
        SysError::Other(code) if code == mind::abi::ERR_TIMEOUT => ETIMEDOUT,
        SysError::Other(code) if code == mind::abi::ERR_BUSY => EBUSY,
        SysError::Other(code) if code == mind::abi::ERR_LIMIT => ENOSPC,
        SysError::Other(_) => EIO,
    }
}

fn map_loader_err(e: loader::Error) -> c_int {
    match e {
        loader::Error::NotFound => ENOENT,
        loader::Error::Invalid => EINVAL,
        loader::Error::NoMemory => ENOMEM,
        loader::Error::Limit => ENOSPC,
        loader::Error::Busy | loader::Error::Sessions => EBUSY,
        loader::Error::Rights => EACCES,
        loader::Error::Unreadable => EIO,
    }
}

fn check_loader_res<T>(res: Result<Result<T, loader::Error>, SysError>) -> Result<T, c_int> {
    match res {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(le)) => Err(map_loader_err(le)),
        Err(se) => Err(map_sys_err(se)),
    }
}

struct WatchedHelper {
    pid: u64,
    exited_wstatus: Option<c_int>,
}

struct HelperWatchTable {
    ep: Option<Endpoint>,
    children: Vec<WatchedHelper>,
}

static WATCH_TABLE: PosixMutex<HelperWatchTable> = PosixMutex::new(HelperWatchTable {
    ep: None,
    children: Vec::new(),
});

fn ensure_watch_endpoint(tbl: &mut HelperWatchTable) -> Result<Endpoint, c_int> {
    if let Some(ep) = tbl.ep {
        return Ok(ep);
    }
    let ep = Endpoint::create().map_err(map_sys_err)?;
    tbl.ep = Some(ep);
    Ok(ep)
}

fn reason_to_wstatus(reason: usize) -> c_int {
    match reason & 0xFF {
        EXIT_KILLED => 9, // SIGKILL
        EXIT_FAULT => 11, // SIGSEGV
        _ => (((reason >> 8) & 0xFF) as c_int) << 8,
    }
}

fn record_exit_notice(tbl: &mut HelperWatchTable, pid: u64, reason: usize) {
    let wst = reason_to_wstatus(reason);
    if let Some(entry) = tbl.children.iter_mut().find(|c| c.pid == pid) {
        entry.exited_wstatus = Some(wst);
    } else {
        tbl.children.push(WatchedHelper { pid, exited_wstatus: Some(wst) });
    }
}

fn drain_pending_notices(ep: Endpoint, tbl: &mut HelperWatchTable) {
    while let Ok(rec) = ep.recv_timeout(0, 1) {
        if let Some(ex) = rec.exit {
            record_exit_notice(tbl, ex.pid, ex.reason);
        }
    }
}

fn pop_matching_exited(tbl: &mut HelperWatchTable, want_pid: Option<u64>) -> Option<(u64, c_int)> {
    let pos = tbl.children.iter().position(|c| {
        c.exited_wstatus.is_some() && want_pid.map_or(true, |p| c.pid == p)
    })?;
    let entry = tbl.children.swap_remove(pos);
    Some((entry.pid, entry.exited_wstatus.unwrap_or(0)))
}

fn has_matching_child(tbl: &HelperWatchTable, want_pid: Option<u64>) -> bool {
    tbl.children.iter().any(|c| want_pid.map_or(true, |p| c.pid == p))
}

#[no_mangle]
pub unsafe extern "C" fn mind_ipc_pair(sv: *mut c_int, flags: c_int) -> c_int {
    if sv.is_null() {
        return fail_i32(EFAULT);
    }
    let allowed = O_CLOEXEC | O_NONBLOCK | SOCK_CLOEXEC | SOCK_NONBLOCK;
    if (flags & !allowed) != 0 {
        return fail_i32(EINVAL);
    }
    let cloexec = (flags & (O_CLOEXEC | SOCK_CLOEXEC)) != 0;
    let nonblock = (flags & (O_NONBLOCK | SOCK_NONBLOCK)) != 0;

    let Some(mut pages) = Pages::new(IPC_PAGE_BYTES) else {
        return fail_i32(ENOMEM);
    };
    pages.as_mut_slice().fill(0);
    let Ok(shm_cap0) = pages.share() else {
        return fail_i32(ENOMEM);
    };
    let Ok(shm_cap1) = mint(shm_cap0, CAP_READ | CAP_WRITE | CAP_GRANT, 0, 0) else {
        let _ = drop_cap(shm_cap0);
        return fail_i32(ENOMEM);
    };
    let Ok(ep0_rx) = Endpoint::create() else {
        let _ = drop_cap(shm_cap1);
        let _ = drop_cap(shm_cap0);
        return fail_i32(EMFILE);
    };
    let Ok(ep1_rx) = Endpoint::create() else {
        let _ = drop_cap(ep0_rx.0);
        let _ = drop_cap(shm_cap1);
        let _ = drop_cap(shm_cap0);
        return fail_i32(EMFILE);
    };
    let Ok(ep0_tx_dup) = mint(ep1_rx.0, CAP_WRITE | CAP_GRANT, 0, 0) else {
        let _ = drop_cap(ep1_rx.0);
        let _ = drop_cap(ep0_rx.0);
        let _ = drop_cap(shm_cap1);
        let _ = drop_cap(shm_cap0);
        return fail_i32(EMFILE);
    };
    let Ok(ep1_tx_dup) = mint(ep0_rx.0, CAP_WRITE | CAP_GRANT, 0, 0) else {
        let _ = drop_cap(ep0_tx_dup);
        let _ = drop_cap(ep1_rx.0);
        let _ = drop_cap(ep0_rx.0);
        let _ = drop_cap(shm_cap1);
        let _ = drop_cap(shm_cap0);
        return fail_i32(EMFILE);
    };

    let backing = Arc::new(IpcBacking::Owned(pages));
    {
        let sh = &*backing.base_ptr();
        sh.magic.store(IPC_MAGIC, Ordering::Relaxed);
        sh.side0_refs.store(1, Ordering::Relaxed);
        sh.side1_refs.store(1, Ordering::Relaxed);
    }

    let end0 = Arc::new(CrossIpcEnd {
        backing: Arc::clone(&backing),
        shm_cap: shm_cap0,
        rx_ep: ep0_rx,
        tx_ep: Endpoint(ep0_tx_dup),
        peer_rx_ep_for_grant: None,
        owns_caps: true,
        side: 0,
        nonblock: AtomicBool::new(nonblock),
        local_shut_rd: AtomicBool::new(false),
        local_shut_wr: AtomicBool::new(false),
        io_lock_rx: PosixMutex::new(()),
        io_lock_tx: PosixMutex::new(()),
    });
    let end1 = Arc::new(CrossIpcEnd {
        backing,
        shm_cap: shm_cap1,
        rx_ep: ep1_rx,
        tx_ep: Endpoint(ep1_tx_dup),
        peer_rx_ep_for_grant: None,
        owns_caps: true,
        side: 1,
        nonblock: AtomicBool::new(nonblock),
        local_shut_rd: AtomicBool::new(false),
        local_shut_wr: AtomicBool::new(false),
        io_lock_rx: PosixMutex::new(()),
        io_lock_tx: PosixMutex::new(()),
    });

    let fd0 = match install_fd_entry(3, FdEntry { kind: DescKind::CrossIpc(end0), cloexec }) {
        Ok(fd) => fd,
        Err(e) => return fail_i32(e),
    };
    let fd1 = match install_fd_entry(3, FdEntry { kind: DescKind::CrossIpc(end1), cloexec }) {
        Ok(fd) => fd,
        Err(e) => {
            let _ = crate::fd::close(fd0);
            return fail_i32(e);
        }
    };
    *sv.add(0) = fd0;
    *sv.add(1) = fd1;
    0
}

#[no_mangle]
pub extern "C" fn mind_ipc_adopt(base_slot: u8, flags: c_int) -> c_int {
    if base_slot == 0 || (base_slot as usize) + 2 >= SLOT_DYNAMIC {
        return fail_i32(EINVAL);
    }
    let allowed = O_CLOEXEC | O_NONBLOCK | SOCK_CLOEXEC | SOCK_NONBLOCK;
    if (flags & !allowed) != 0 {
        return fail_i32(EINVAL);
    }
    let cloexec = (flags & (O_CLOEXEC | SOCK_CLOEXEC)) != 0;
    let nonblock = (flags & (O_NONBLOCK | SOCK_NONBLOCK)) != 0;

    let shm_slot = base_slot as usize;
    let rx_slot = shm_slot + 1;
    let tx_slot = shm_slot + 2;
    if mind::dev::cap_info(shm_slot).0 != CAP_KIND_MEMORY
        || mind::dev::cap_info(rx_slot).0 != CAP_KIND_ENDPOINT
        || mind::dev::cap_info(tx_slot).0 != CAP_KIND_ENDPOINT
    {
        return fail_i32(EBADF);
    }
    let Ok(mapping) = Mapping::new(shm_slot) else {
        return fail_i32(ENOMEM);
    };
    if mapping.len() < core::mem::size_of::<SharedIpcPage>() {
        return fail_i32(EINVAL);
    }
    let backing = Arc::new(IpcBacking::Mapped(mapping));
    let sh = unsafe { &*backing.base_ptr() };
    if sh.magic.load(Ordering::Acquire) != IPC_MAGIC {
        return fail_i32(EINVAL);
    }
    if sh.side1_reserved_for_child.swap(0, Ordering::AcqRel) == 0 {
        sh.side1_refs.fetch_add(1, Ordering::AcqRel);
    }

    let end = Arc::new(CrossIpcEnd {
        backing,
        shm_cap: shm_slot,
        rx_ep: Endpoint(rx_slot),
        tx_ep: Endpoint(tx_slot),
        peer_rx_ep_for_grant: None,
        owns_caps: false,
        side: 1,
        nonblock: AtomicBool::new(nonblock),
        local_shut_rd: AtomicBool::new(false),
        local_shut_wr: AtomicBool::new(false),
        io_lock_rx: PosixMutex::new(()),
        io_lock_tx: PosixMutex::new(()),
    });
    match install_fd_entry(3, FdEntry { kind: DescKind::CrossIpc(end), cloexec }) {
        Ok(fd) => fd,
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub extern "C" fn mind_shm_create(size: usize, flags: c_int) -> c_int {
    if (flags & !O_CLOEXEC) != 0 {
        return fail_i32(EINVAL);
    }
    match create_anonymous_shm_fd(size, flags) {
        Ok(fd) => fd,
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub extern "C" fn mind_shm_adopt(slot: u8, visible_size: usize, flags: c_int) -> c_int {
    if (flags & !O_CLOEXEC) != 0 {
        return fail_i32(EINVAL);
    }
    match adopt_shm_slot_fd(slot, visible_size, flags) {
        Ok(fd) => fd,
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_spawn_helper(spec: *const MindHelperSpawn, out_pid: *mut u64) -> c_int {
    if spec.is_null() {
        return fail_i32(EFAULT);
    }
    let sp = &*spec;
    let Some(helper_path) = c_str_slice(sp.helper_path) else {
        return fail_i32(EFAULT);
    };
    if helper_path.is_empty() || helper_path.len() > 128 {
        return fail_i32(EINVAL);
    }
    let args = if sp.args.is_null() {
        ""
    } else {
        let Some(a) = c_str_slice(sp.args) else {
            return fail_i32(EFAULT);
        };
        if a.len() > 1024 {
            return fail_i32(EINVAL);
        }
        a
    };
    if sp.grant_count > 0 && sp.grants.is_null() {
        return fail_i32(EFAULT);
    }
    if mind::dev::cap_info(SLOT_LOADER).0 != CAP_KIND_ENDPOINT {
        return fail_i32(EACCES);
    }

    let session = match check_loader_res(loader::begin_helper(Endpoint::LOADER, helper_path, args, sp.memory_mib)) {
        Ok(s) => s,
        Err(e) => return fail_i32(e),
    };

    let abort_and_fail = |err: c_int| -> c_int {
        let _ = loader::abort(Endpoint::LOADER, session);
        fail_i32(err)
    };

    if sp.cpu_budget_us != 0 || sp.cpu_period_us != 0 {
        if let Err(e) = check_loader_res(loader::limit_cpu(
            Endpoint::LOADER,
            session,
            sp.cpu_budget_us,
            sp.cpu_period_us,
        )) {
            return abort_and_fail(e);
        }
    }

    let grants = if sp.grant_count == 0 {
        &[][..]
    } else {
        core::slice::from_raw_parts(sp.grants, sp.grant_count)
    };

    let mut ipc_ends_to_bind: Vec<Arc<CrossIpcEnd>> = Vec::new();
    for g in grants {
        let dst = g.dst_slot;
        if dst == 0 || (dst as usize) >= SLOT_DYNAMIC {
            return abort_and_fail(EINVAL);
        }
        if (dst as usize) == SLOT_FIRMWARE {
            return abort_and_fail(EACCES);
        }
        let mask = if g.rights == 0 || g.rights == 0xFF { CAP_ALL_MASK } else { g.rights & CAP_ALL_MASK };
        match g.kind {
            MIND_HELPER_GRANT_SLOT | MIND_HELPER_GRANT_ENDPOINT | MIND_HELPER_GRANT_MEMORY => {
                let src = g.src as usize;
                let info = mind::dev::cap_info(src);
                match (g.kind, info.0) {
                    (MIND_HELPER_GRANT_ENDPOINT, k) if k != CAP_KIND_ENDPOINT => return abort_and_fail(EBADF),
                    (MIND_HELPER_GRANT_MEMORY, k) if k != CAP_KIND_MEMORY => return abort_and_fail(EBADF),
                    (MIND_HELPER_GRANT_SLOT, k) if k != CAP_KIND_ENDPOINT && k != CAP_KIND_MEMORY => {
                        return abort_and_fail(EBADF);
                    }
                    _ => {}
                }
                if info.0 == CAP_KIND_ENDPOINT {
                    let existing_rights = (info.2 as u8) & CAP_ALL_MASK;
                    let target_rights = mask & existing_rights;
                    let cap_to_lend = if target_rights != existing_rights {
                        match mint(src, target_rights, 0, 0) {
                            Ok(c) => Some(c),
                            Err(e) => return abort_and_fail(map_sys_err(e)),
                        }
                    } else {
                        None
                    };
                    let res = loader::grant(Endpoint::LOADER, session, dst, cap_to_lend.unwrap_or(src));
                    if let Some(c) = cap_to_lend {
                        let _ = drop_cap(c);
                    }
                    if let Err(e) = check_loader_res(res) {
                        return abort_and_fail(e);
                    }
                } else {
                    let existing_rights = (info.1 as u8) & (CAP_READ | CAP_WRITE | CAP_GRANT);
                    let target_rights = mask & existing_rights;
                    let cap_to_lend = if target_rights != existing_rights {
                        match mint(src, target_rights, 0, 0) {
                            Ok(c) => Some(c),
                            Err(e) => return abort_and_fail(map_sys_err(e)),
                        }
                    } else {
                        None
                    };
                    let res = loader::grant_memory(Endpoint::LOADER, session, dst, cap_to_lend.unwrap_or(src));
                    if let Some(c) = cap_to_lend {
                        let _ = drop_cap(c);
                    }
                    if let Err(e) = check_loader_res(res) {
                        return abort_and_fail(e);
                    }
                }
            }
            MIND_HELPER_GRANT_IPC_FD => {
                let fd = g.src as c_int;
                let Some(DescKind::CrossIpc(end)) = clone_fd_kind(fd) else {
                    return abort_and_fail(EBADF);
                };
                if let Err(e) = end.grant_into_session(session, dst) {
                    return abort_and_fail(e);
                }
                ipc_ends_to_bind.push(end);
            }
            MIND_HELPER_GRANT_SHM_FD => {
                let fd = g.src as c_int;
                let Some(DescKind::Shm(shm_arc)) = clone_fd_kind(fd) else {
                    return abort_and_fail(EBADF);
                };
                let shm = shm_arc.lock();
                let Some(cap) = shm.cap() else {
                    return abort_and_fail(EINVAL);
                };
                let info = mind::dev::cap_info(cap);
                let existing_rights = (info.1 as u8) & (CAP_READ | CAP_WRITE | CAP_GRANT);
                let target_rights = mask & existing_rights;
                let cap_to_lend = if target_rights != existing_rights {
                    match mint(cap, target_rights, 0, 0) {
                        Ok(c) => Some(c),
                        Err(e) => return abort_and_fail(map_sys_err(e)),
                    }
                } else {
                    None
                };
                let res = loader::grant_memory(Endpoint::LOADER, session, dst, cap_to_lend.unwrap_or(cap));
                if let Some(c) = cap_to_lend {
                    let _ = drop_cap(c);
                }
                if let Err(e) = check_loader_res(res) {
                    return abort_and_fail(e);
                }
            }
            _ => return abort_and_fail(EINVAL),
        }
    }

    let watched = (sp.flags & MIND_HELPER_NO_WATCH) == 0;
    if watched {
        let ep = {
            let mut tbl = WATCH_TABLE.lock();
            match ensure_watch_endpoint(&mut tbl) {
                Ok(e) => e,
                Err(err) => return abort_and_fail(err),
            }
        };
        if let Err(e) = check_loader_res(loader::watch(Endpoint::LOADER, session, ep.0)) {
            return abort_and_fail(e);
        }
    }

    let child_pid = match check_loader_res(loader::commit(Endpoint::LOADER, session)) {
        Ok(pid) => pid,
        Err(e) => return fail_i32(e),
    };

    for end in ipc_ends_to_bind {
        end.bind_spawned_child(child_pid);
    }

    if watched {
        let mut tbl = WATCH_TABLE.lock();
        if !tbl.children.iter().any(|c| c.pid == child_pid) {
            tbl.children.push(WatchedHelper { pid: child_pid, exited_wstatus: None });
        }
    }

    if !out_pid.is_null() {
        *out_pid = child_pid;
    }
    0
}

pub unsafe fn wait_helper_internal(want_pid: Option<u64>, wstatus: *mut c_int, options: c_int) -> Result<u64, c_int> {
    let nonhang = (options & WNOHANG) != 0;
    loop {
        let ep = {
            let mut tbl = WATCH_TABLE.lock();
            if let Some(ep) = tbl.ep {
                drain_pending_notices(ep, &mut tbl);
            }
            if let Some((done_pid, wst)) = pop_matching_exited(&mut tbl, want_pid) {
                if !wstatus.is_null() {
                    *wstatus = wst;
                }
                return Ok(done_pid);
            }
            for child in tbl.children.iter_mut() {
                if want_pid.map_or(true, |p| child.pid == p) && !mind::process::alive(child.pid) {
                    child.exited_wstatus = Some(0);
                }
            }
            if let Some((done_pid, wst)) = pop_matching_exited(&mut tbl, want_pid) {
                if !wstatus.is_null() {
                    *wstatus = wst;
                }
                return Ok(done_pid);
            }
            if !has_matching_child(&tbl, want_pid) {
                return Err(ECHILD);
            }
            if nonhang {
                return Ok(0);
            }
            let Some(ep) = tbl.ep else {
                return Err(ECHILD);
            };
            ep
        };

        if let Ok(rec) = ep.recv_timeout(0, 25) {
            if let Some(ex) = rec.exit {
                let mut tbl = WATCH_TABLE.lock();
                record_exit_notice(&mut tbl, ex.pid, ex.reason);
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_wait_helper(pid: u64, wstatus: *mut c_int, options: c_int) -> u64 {
    let want = if pid == 0 { None } else { Some(pid) };
    match wait_helper_internal(want, wstatus, options) {
        Ok(res_pid) => res_pid,
        Err(e) => {
            set_errno(e);
            u64::MAX
        }
    }
}

pub unsafe fn waitpid_impl(pid: c_int, wstatus: *mut c_int, options: c_int) -> c_int {
    let want = if pid <= 0 { None } else { Some(pid as u64) };
    match wait_helper_internal(want, wstatus, options) {
        Ok(0) => 0,
        Ok(done_pid) => done_pid.min(c_int::MAX as u64) as c_int,
        Err(e) => fail_i32(e),
    }
}

#[no_mangle]
pub extern "C" fn mind_stop_helper(pid: u64) -> c_int {
    if pid == 0 {
        return fail_i32(EINVAL);
    }
    if mind::dev::cap_info(SLOT_LOADER).0 != CAP_KIND_ENDPOINT {
        return fail_i32(EACCES);
    }
    match loader::stop(Endpoint::LOADER, pid) {
        Ok(Ok(())) => 0,
        Ok(Err(loader::Error::NotFound)) => fail_i32(ESRCH),
        Ok(Err(e)) => fail_i32(map_loader_err(e)),
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_program_of(pid: u64, buf: *mut c_char, buflen: usize) -> c_int {
    if buf.is_null() {
        return fail_i32(EFAULT);
    }
    if buflen == 0 {
        return fail_i32(EINVAL);
    }
    if mind::dev::cap_info(SLOT_LOADER).0 != CAP_KIND_ENDPOINT {
        return fail_i32(EACCES);
    }
    match loader::program_of(Endpoint::LOADER, pid) {
        Ok(Ok(text)) => {
            let s = text.as_str();
            if buflen <= s.len() {
                return fail_i32(ERANGE);
            }
            ptr::copy_nonoverlapping(s.as_ptr() as *const c_char, buf, s.len());
            *buf.add(s.len()) = 0;
            s.len() as c_int
        }
        Ok(Err(loader::Error::NotFound)) => fail_i32(ESRCH),
        Ok(Err(e)) => fail_i32(map_loader_err(e)),
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_cap_info(
    slot_or_handle: u64,
    out_kind: *mut u32,
    out_rights: *mut u32,
    out_size: *mut u64,
) -> c_int {
    let (kind, arg2, msg2) = mind::dev::cap_info(slot_or_handle as usize);
    if !out_kind.is_null() {
        *out_kind = kind as u32;
    }
    let (rights, size) = match kind {
        CAP_KIND_ENDPOINT => (msg2 as u32, 0u64),
        CAP_KIND_MEMORY => (arg2 as u32, msg2 as u64),
        _ => (arg2 as u32, msg2 as u64),
    };
    if !out_rights.is_null() {
        *out_rights = rights;
    }
    if !out_size.is_null() {
        *out_size = size;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn mind_endpoint_create(out_handle: *mut u64) -> c_int {
    if out_handle.is_null() {
        return fail_i32(EFAULT);
    }
    match Endpoint::create() {
        Ok(ep) => {
            *out_handle = ep.0 as u64;
            0
        }
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_cap_mint(handle: u64, rights: u8, out_handle: *mut u64) -> c_int {
    if out_handle.is_null() {
        return fail_i32(EFAULT);
    }
    let mask = if rights == 0xFF { CAP_ALL_MASK } else { rights & CAP_ALL_MASK };
    match mint(handle as usize, mask, 0, 0) {
        Ok(h) => {
            *out_handle = h as u64;
            0
        }
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

#[no_mangle]
pub extern "C" fn mind_cap_drop(handle: u64) -> c_int {
    match drop_cap(handle as usize) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

static RAW_SHM_PAGES: PosixMutex<Vec<Pages>> = PosixMutex::new(Vec::new());
static RAW_SHM_MAPPINGS: PosixMutex<Vec<Mapping>> = PosixMutex::new(Vec::new());

#[no_mangle]
pub unsafe extern "C" fn mind_shm_alloc(bytes: usize, out_addr: *mut *mut c_void, out_cap: *mut u64) -> c_int {
    if out_addr.is_null() || out_cap.is_null() {
        return fail_i32(EFAULT);
    }
    if bytes == 0 {
        return fail_i32(EINVAL);
    }
    let Some(aligned) = bytes.checked_next_multiple_of(HEAP_PAGE_SIZE) else {
        return fail_i32(ENOMEM);
    };
    let Some(mut pages) = Pages::new(aligned) else {
        return fail_i32(ENOMEM);
    };
    pages.as_mut_slice().fill(0);
    let Ok(cap) = pages.share() else {
        return fail_i32(ENOMEM);
    };
    let addr = pages.address() as *mut c_void;
    RAW_SHM_PAGES.lock().push(pages);
    *out_addr = addr;
    *out_cap = cap as u64;
    0
}

#[no_mangle]
pub unsafe extern "C" fn mind_shm_map_slot(
    slot: u8,
    prot: c_int,
    out_addr: *mut *mut c_void,
    out_len: *mut usize,
) -> c_int {
    if out_addr.is_null() || out_len.is_null() {
        return fail_i32(EFAULT);
    }
    let info = mind::dev::cap_info(slot as usize);
    if info.0 != CAP_KIND_MEMORY {
        return fail_i32(EBADF);
    }
    if (prot & PROT_WRITE as c_int) != 0 && (info.1 & (CAP_WRITE as usize)) == 0 {
        return fail_i32(EACCES);
    }
    let Ok(mapping) = Mapping::new(slot as usize) else {
        return fail_i32(ENOMEM);
    };
    let addr = mapping.address();
    let len = mapping.len();
    if (prot & PROT_WRITE as c_int) == 0 && (info.1 & (CAP_WRITE as usize)) != 0 {
        let target_prot = if (prot & PROT_READ as c_int) != 0 { PROT_READ } else { 0 };
        let _ = mind::mem::protect(addr, len, target_prot);
    }
    RAW_SHM_MAPPINGS.lock().push(mapping);
    *out_addr = addr as *mut c_void;
    *out_len = len;
    0
}

fn build_ipc_msg(cap_handle: u64, cap_rights: u8, d0: u64, d1: u64) -> Message {
    let mut msg = Message::new(d0 as usize, d1 as usize);
    if cap_handle != 0 {
        let mask = if cap_rights == 0 || cap_rights == 0xFF {
            CAP_ALL_MASK
        } else {
            cap_rights & CAP_ALL_MASK
        };
        msg = msg.with_cap(cap_handle as usize, mask);
    }
    msg
}

#[no_mangle]
pub extern "C" fn mind_ipc_send(
    ep_handle: u64,
    cap_handle: u64,
    cap_rights: u8,
    d0: u64,
    d1: u64,
    timeout_ms: u32,
) -> c_int {
    let msg = build_ipc_msg(cap_handle, cap_rights, d0, d1);
    match Endpoint(ep_handle as usize).send_timeout(&msg, timeout_ms) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_ipc_call(
    ep_handle: u64,
    cap_handle: u64,
    cap_rights: u8,
    in_d0: u64,
    in_d1: u64,
    out_d0: *mut u64,
    out_d1: *mut u64,
    timeout_ms: u32,
) -> c_int {
    let msg = build_ipc_msg(cap_handle, cap_rights, in_d0, in_d1);
    match Endpoint(ep_handle as usize).call_timeout(&msg, 0, timeout_ms) {
        Ok(rec) => {
            if !out_d0.is_null() {
                *out_d0 = rec.data[0] as u64;
            }
            if !out_d1.is_null() {
                *out_d1 = rec.data[1] as u64;
            }
            0
        }
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mind_ipc_recv(
    ep_handle: u64,
    recv_slot: u8,
    out_sender: *mut u64,
    out_badge: *mut u32,
    out_flags: *mut u32,
    out_d0: *mut u64,
    out_d1: *mut u64,
    timeout_ms: u32,
) -> c_int {
    if (recv_slot as usize) >= SLOT_DYNAMIC || (recv_slot as usize) == SLOT_FIRMWARE {
        return fail_i32(EINVAL);
    }
    match Endpoint(ep_handle as usize).recv_timeout(recv_slot as usize, timeout_ms) {
        Ok(rec) => {
            if !out_sender.is_null() {
                *out_sender = rec.sender;
            }
            if !out_badge.is_null() {
                *out_badge = u32::from(rec.badge);
            }
            if !out_flags.is_null() {
                let mut fl = 0u32;
                if rec.is_call {
                    fl |= MSG_FLAG_CALL as u32;
                }
                if rec.irq.is_some() {
                    fl |= MSG_FLAG_IRQ as u32;
                }
                if rec.exit.is_some() {
                    fl |= MSG_FLAG_EXIT as u32;
                }
                if rec.cap_received {
                    fl |= 1u32 << 16;
                }
                *out_flags = fl;
            }
            if !out_d0.is_null() {
                *out_d0 = rec.data[0] as u64;
            }
            if !out_d1.is_null() {
                *out_d1 = rec.data[1] as u64;
            }
            0
        }
        Err(e) => fail_i32(map_sys_err(e)),
    }
}

#[no_mangle]
pub extern "C" fn mind_ipc_reply(cap_handle: u64, cap_rights: u8, d0: u64, d1: u64) -> c_int {
    let msg = build_ipc_msg(cap_handle, cap_rights, d0, d1);
    match reply(&msg) {
        Ok(()) => 0,
        Err(e) => fail_i32(map_sys_err(e)),
    }
}
