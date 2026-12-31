//! The only caller of the system-call instruction (`arch::trap`): everything else in libmind is built on `syscall`.
use crate::abi::*;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

static MAILBOX: AtomicPtr<SyscallMailbox> = AtomicPtr::new(core::ptr::null_mut());
static MULTI: AtomicBool = AtomicBool::new(false);
static HOOK: AtomicUsize = AtomicUsize::new(0);

struct StackSlot {
    low: AtomicUsize,
    high: AtomicUsize,
    mb: AtomicUsize,
}
impl StackSlot {
    const NONE: Self = Self { low: AtomicUsize::new(0), high: AtomicUsize::new(0), mb: AtomicUsize::new(0) };
}
static STACKS: [StackSlot; THREADS_MAX] = [StackSlot::NONE; THREADS_MAX];

/// # Safety
/// `mailbox` is this process's mailbox, handed over by the kernel in `_start` (done by `entry!`).
pub unsafe fn init(mailbox: *mut SyscallMailbox) { MAILBOX.store(mailbox, Ordering::Relaxed); }

/// Installs a per-thread mailbox lookup hook (used by `mind_posix` once multiple threads run).
pub fn set_mailbox_hook(hook: fn() -> *mut SyscallMailbox) {
    HOOK.store(hook as usize, Ordering::Release);
    MULTI.store(true, Ordering::Release);
}

pub(crate) fn enable_multithread() { MULTI.store(true, Ordering::Release); }

#[cfg(any(test, feature = "alloc"))]
pub(crate) fn register_stack(low: usize, high: usize, mb: *mut SyscallMailbox) -> Option<usize> {
    MULTI.store(true, Ordering::Release);
    for (i, slot) in STACKS.iter().enumerate() {
        if slot.mb.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
            slot.low.store(low, Ordering::Relaxed);
            slot.high.store(high, Ordering::Relaxed);
            slot.mb.store(mb as usize, Ordering::Release);
            return Some(i);
        }
    }
    None
}

#[cfg(any(test, feature = "alloc"))]
pub(crate) fn unregister_stack(index: usize) {
    if index < STACKS.len() { STACKS[index].mb.store(0, Ordering::Release); }
}

// The place in STACKS of the stack the caller runs on: none for the first thread, and for one the runtime did not start.
fn caller() -> Option<usize> {
    let here = 0usize;
    let sp = core::ptr::addr_of!(here) as usize;
    STACKS.iter().position(|slot| slot.mb.load(Ordering::Acquire) > 1 && sp >= slot.low.load(Ordering::Relaxed) && sp < slot.high.load(Ordering::Relaxed))
}

/// Which of the program's threads calls, below THREADS_MAX + 1: 0 for the first and for any `mind::thread::spawn` did not
/// start, else the thread's own while it runs. For state a call keeps for its thread (`idl::wire`).
pub(crate) fn thread_index() -> usize {
    if !MULTI.load(Ordering::Acquire) { return 0; }
    caller().map_or(0, |i| i + 1)
}

/// Returns the calling thread's kernel mailbox pointer.
#[inline]
pub fn current_mailbox() -> *mut SyscallMailbox {
    if !MULTI.load(Ordering::Acquire) { return MAILBOX.load(Ordering::Relaxed); }
    let hook = HOOK.load(Ordering::Acquire);
    if hook != 0 {
        let f: fn() -> *mut SyscallMailbox = unsafe { core::mem::transmute(hook) };
        let mb = f();
        if !mb.is_null() { return mb; }
    }
    match caller() {
        Some(i) => STACKS[i].mb.load(Ordering::Acquire) as *mut SyscallMailbox,
        None => MAILBOX.load(Ordering::Relaxed),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Invalid, NoSlot, Rights, NotFound, Peer, NoMemory, Other(usize) }
pub type Result<T> = core::result::Result<T, Error>;

impl Error {
    pub fn code(self) -> usize {
        match self { Self::Invalid => ERR_INVALID, Self::NoSlot => ERR_NO_SLOT, Self::Rights => ERR_RIGHTS, Self::NotFound => ERR_NOT_FOUND, Self::Peer => ERR_PEER, Self::NoMemory => ERR_NO_MEMORY, Self::Other(code) => code }
    }
}

/// Converts a kernel or service reply (`usize::MAX - n`) into a `Result`.
pub fn check(value: usize) -> Result<usize> {
    match value {
        ERR_INVALID => Err(Error::Invalid), ERR_NO_SLOT => Err(Error::NoSlot), ERR_RIGHTS => Err(Error::Rights),
        ERR_NOT_FOUND => Err(Error::NotFound), ERR_PEER => Err(Error::Peer), ERR_NO_MEMORY => Err(Error::NoMemory),
        v if v >= ERR_FIRST => Err(Error::Other(v)),
        v => Ok(v),
    }
}

/// Mailbox contents after a call.
#[derive(Clone, Copy, Debug)]
pub struct Raw { pub result: usize, pub arg1: usize, pub arg2: usize, pub msg: [usize; 4] }

pub(crate) unsafe fn call_on(mb: *mut SyscallMailbox, number: usize, arg1: usize, arg2: usize, msg: [usize; 4]) -> Raw {
    core::ptr::write_volatile(mb, SyscallMailbox { syscall_num: number, arg1, arg2, result: 0, msg });
    crate::arch::trap();
    let out = core::ptr::read_volatile(mb);
    Raw { result: out.result, arg1: out.arg1, arg2: out.arg2, msg: out.msg }
}

#[inline(never)] // one copy a program: it finds the calling thread's mailbox (650-KRN-0355)
pub fn syscall(number: usize, arg1: usize, arg2: usize, msg: [usize; 4]) -> Raw {
    let mb = current_mailbox();
    if mb.is_null() { loop { core::hint::spin_loop(); } } // without entry! there is no way to call the kernel
    unsafe { call_on(mb, number, arg1, arg2, msg) }
}
/// Address of the read-only info page (BootInfo, arguments): the page just below the initial mailbox.
pub fn info_address() -> usize { MAILBOX.load(Ordering::Relaxed) as usize - 4096 }

pub fn call(number: usize, arg1: usize, arg2: usize) -> usize { syscall(number, arg1, arg2, [0; 4]).result }
