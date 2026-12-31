//! Shared-address-space threads and 32-bit word waits (`futex`, 650-KRN-0355).
use crate::abi::{
    SyscallMailbox, ERR_BUSY, SYSCALL_FUTEX_WAIT, SYSCALL_FUTEX_WAKE, SYSCALL_THREAD_EXIT,
    SYSCALL_THREAD_START,
};
use crate::sys::{call, call_on, check, current_mailbox, syscall, Result};
use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU32, Ordering};

/// Default user stack size for `spawn` (64 KiB, surrounded by unmapped guard pages).
pub const DEFAULT_STACK_BYTES: usize = 64 * 1024;

/// Waits while `*word == expected` (0 `timeout_ns`: wait without deadline; otherwise nanoseconds).
/// Returns `Err(Error::Other(ERR_BUSY))` immediately if `*word != expected`, or `Err(Error::Other(ERR_TIMEOUT))` on expiry.
pub fn futex_wait(word: &AtomicU32, expected: u32, timeout_ns: u64) -> Result<()> {
    check(syscall(SYSCALL_FUTEX_WAIT, word as *const AtomicU32 as usize, expected as usize, [timeout_ns as usize, 0, 0, 0]).result).map(drop)
}

/// Wakes up to `count` threads waiting on `word`; returns how many were woken.
pub fn futex_wake(word: &AtomicU32, count: usize) -> Result<usize> {
    check(call(SYSCALL_FUTEX_WAKE, word as *const AtomicU32 as usize, count))
}

/// Starts a raw thread in the caller's address space (`entry(arg)`), returning `(tid, mailbox)`.
/// # Safety
/// `entry` and `[stack_top - stack_size, stack_top)` must be valid in this address space (`stack_top % 16 == 0`),
/// and `entry` must terminate via `exit()` (`SYSCALL_THREAD_EXIT`) rather than returning.
pub unsafe fn start_raw(
    entry: extern "C" fn(usize) -> !,
    stack_top: usize,
    arg: usize,
    tls: u64,
    clear_tid: *mut u32,
) -> Result<(u64, *mut SyscallMailbox)> {
    crate::sys::enable_multithread();
    let raw = syscall(SYSCALL_THREAD_START, entry as usize, stack_top, [arg, tls as usize, clear_tid as usize, 0]);
    let tid = check(raw.result)? as u64;
    Ok((tid, raw.arg2 as *mut SyscallMailbox))
}

/// Terminates the calling thread (ending the whole task if no sibling threads remain).
pub fn exit() -> ! {
    let mb = current_mailbox();
    unsafe {
        let _ = call_on(mb, SYSCALL_THREAD_EXIT, 0, 0, [0; 4]);
    }
    loop { core::hint::spin_loop(); }
}

/// Three-state futex-backed mutual exclusion lock (`0` unlocked, `1` locked, `2` contended).
pub struct RawMutex {
    state: AtomicU32,
}

impl RawMutex {
    pub const fn new() -> Self { Self { state: AtomicU32::new(0) } }

    #[inline]
    pub fn try_lock(&self) -> bool {
        self.state.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_ok()
    }

    pub fn lock(&self) {
        if self.try_lock() { return; }
        self.lock_slow();
    }

    #[cold]
    fn lock_slow(&self) {
        let mut c = self.state.load(Ordering::Relaxed);
        if c == 0 {
            match self.state.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed) {
                Ok(_) => return,
                Err(v) => c = v,
            }
        }
        loop {
            if c == 2 || self.state.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed).is_err() {
                let res = futex_wait(&self.state, 2, 0);
                let _ = ERR_BUSY;
                let _ = res;
            }
            match self.state.swap(2, Ordering::Acquire) {
                0 => return,
                v => c = v,
            }
        }
    }

    #[inline]
    pub fn unlock(&self) {
        if self.state.swap(0, Ordering::Release) == 2 {
            let _ = futex_wake(&self.state, 1);
        }
    }
}

impl Default for RawMutex {
    fn default() -> Self { Self::new() }
}

/// Mutual exclusion lock backed by `RawMutex`.
pub struct Mutex<T> {
    raw: RawMutex,
    data: UnsafeCell<T>,
}

unsafe impl<T: Send> Sync for Mutex<T> {}
unsafe impl<T: Send> Send for Mutex<T> {}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Self { raw: RawMutex::new(), data: UnsafeCell::new(value) }
    }

    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.raw.lock();
        MutexGuard { mutex: self }
    }
}

pub struct MutexGuard<'a, T> {
    mutex: &'a Mutex<T>,
}

impl<T> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T { unsafe { &*self.mutex.data.get() } }
}

impl<T> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T { unsafe { &mut *self.mutex.data.get() } }
}

impl<T> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) { self.mutex.raw.unlock(); }
}

#[cfg(feature = "alloc")]
mod managed {
    use super::*;
    use crate::mem::Pages;
    use crate::sys::Error;
    use crate::thread_local::{self, Area};
    use alloc::sync::Arc;

    #[repr(C)]
    struct Packet<F, T> {
        alive: AtomicU32,
        stack_low: usize,
        stack_high: usize,
        func: UnsafeCell<Option<F>>,
        out: UnsafeCell<Option<T>>,
    }
    unsafe impl<F: Send, T: Send> Send for Packet<F, T> {}
    unsafe impl<F: Send, T: Send> Sync for Packet<F, T> {}

    extern "C" fn entry_trampoline<F, T>(arg: usize, mailbox: *mut SyscallMailbox) -> !
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let packet = unsafe { Arc::from_raw(arg as *const Packet<F, T>) };
        let slot = crate::sys::register_stack(packet.stack_low, packet.stack_high, mailbox);
        let f = unsafe { (*packet.func.get()).take().unwrap() };
        let value = f();
        unsafe { *packet.out.get() = Some(value); }
        drop(packet);
        if let Some(s) = slot { crate::sys::unregister_stack(s); }
        unsafe {
            let _ = call_on(mailbox, SYSCALL_THREAD_EXIT, 0, 0, [0; 4]);
        }
        loop { core::hint::spin_loop(); }
    }

    pub struct JoinHandle<T> {
        tid: u64,
        wait_fn: fn(&JoinHandle<T>),
        take_fn: unsafe fn(&mut JoinHandle<T>) -> T,
        drop_fn: unsafe fn(*const ()),
        raw_ptr: *const (),
        stack: Option<Pages>,
        tls: Option<Area>,
    }
    unsafe impl<T: Send> Send for JoinHandle<T> {}

    impl<T> JoinHandle<T> {
        pub fn tid(&self) -> u64 { self.tid }

        pub fn join(mut self) -> T {
            (self.wait_fn)(&self);
            let value = unsafe { (self.take_fn)(&mut self) };
            drop(self.stack.take());
            drop(self.tls.take());
            value
        }
    }

    impl<T> Drop for JoinHandle<T> {
        fn drop(&mut self) {
            if !self.raw_ptr.is_null() {
                let ptr = core::mem::replace(&mut self.raw_ptr, core::ptr::null());
                // Detached without `join`: keep stack/TLS mapped if the thread is still alive.
                let still_alive = unsafe { (*(ptr as *const AtomicU32)).load(Ordering::Acquire) != 0 };
                if still_alive {
                    if let Some(s) = self.stack.take() { core::mem::forget(s); }
                    if let Some(t) = self.tls.take() { core::mem::forget(t); }
                }
                unsafe { (self.drop_fn)(ptr); }
            }
        }
    }

    pub fn spawn<F, T>(f: F) -> Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        spawn_with_stack(DEFAULT_STACK_BYTES, f)
    }

    pub fn spawn_with_stack<F, T>(stack_bytes: usize, f: F) -> Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let size = stack_bytes.max(16 * 1024).checked_next_multiple_of(4096).ok_or(Error::Invalid)?;
        let stack = Pages::new_small(size).ok_or(Error::NoMemory)?;
        let tls = if thread_local::template().memsz != 0 {
            Some(Area::allocate().ok_or(Error::NoMemory)?)
        } else {
            None
        };
        let tp = tls.as_ref().map_or(0, |a| a.pointer() as u64);
        let (low, high) = (stack.address(), stack.address() + stack.len());
        let packet: Arc<Packet<F, T>> = Arc::new(Packet {
            alive: AtomicU32::new(1),
            stack_low: low,
            stack_high: high,
            func: UnsafeCell::new(Some(f)),
            out: UnsafeCell::new(None),
        });
        let clear_tid = core::ptr::addr_of!(packet.alive) as usize;
        let child_raw = Arc::into_raw(Arc::clone(&packet));
        crate::sys::enable_multithread();
        let entry_addr = entry_trampoline::<F, T> as *const () as usize;
        let raw = syscall(SYSCALL_THREAD_START, entry_addr, high, [child_raw as usize, tp as usize, clear_tid, 0]);
        let tid = match check(raw.result) {
            Ok(tid) => tid as u64,
            Err(e) => {
                unsafe { drop(Arc::from_raw(child_raw)); }
                return Err(e);
            }
        };
        fn wait_impl<F, T>(h: &JoinHandle<T>) {
            let p = unsafe { &*(h.raw_ptr as *const Packet<F, T>) };
            while p.alive.load(Ordering::Acquire) != 0 {
                let _ = futex_wait(&p.alive, 1, 0);
            }
        }
        unsafe fn take_impl<F, T>(h: &mut JoinHandle<T>) -> T {
            let ptr = core::mem::replace(&mut h.raw_ptr, core::ptr::null()) as *const Packet<F, T>;
            let arc = Arc::from_raw(ptr);
            (*arc.out.get()).take().unwrap()
        }
        unsafe fn drop_impl<F, T>(ptr: *const ()) {
            drop(Arc::from_raw(ptr as *const Packet<F, T>));
        }
        let parent_raw = Arc::into_raw(packet) as *const ();
        Ok(JoinHandle {
            tid,
            wait_fn: wait_impl::<F, T>,
            take_fn: take_impl::<F, T>,
            drop_fn: drop_impl::<F, T>,
            raw_ptr: parent_raw,
            stack: Some(stack),
            tls,
        })
    }
}

#[cfg(feature = "alloc")]
pub use managed::{spawn, spawn_with_stack, JoinHandle};
