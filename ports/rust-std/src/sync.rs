//! `std::sync` (`Arc`, `Weak`, `Mutex`, `Condvar`, `RwLock`, `Once`, `OnceLock`, `atomic`) over `libmind_posix.a`
//! ABI-54 futex & `pthread_*` primitives (`650-DEV-0004`, `650-DEV-0018`).

pub use alloc::sync::{Arc, Weak};
use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
pub use core::sync::atomic;
use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;
use crate::pal::{self, CPthreadCond, CPthreadMutex, CPthreadRwLock, CTimespec};

pub type LockResult<Guard> = Result<Guard, ()>;

pub struct Mutex<T: ?Sized> {
    raw: UnsafeCell<CPthreadMutex>,
    data: UnsafeCell<T>,
}

unsafe impl<T: ?Sized + Send> Send for Mutex<T> {}
unsafe impl<T: ?Sized + Send> Sync for Mutex<T> {}

impl<T> Mutex<T> {
    pub const fn new(t: T) -> Self {
        Self {
            raw: UnsafeCell::new(CPthreadMutex { kind: 0, state: 0, owner: 0, count: 0 }),
            data: UnsafeCell::new(t),
        }
    }

    pub fn into_inner(self) -> LockResult<T> {
        Ok(self.data.into_inner())
    }
}

impl<T: ?Sized> Mutex<T> {
    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        let rc = unsafe { pal::pthread_mutex_lock(self.raw.get()) };
        if rc == 0 {
            Ok(MutexGuard { lock: self })
        } else {
            Err(())
        }
    }

    pub fn try_lock(&self) -> Result<MutexGuard<'_, T>, ()> {
        let rc = unsafe { pal::pthread_mutex_trylock(self.raw.get()) };
        if rc == 0 {
            Ok(MutexGuard { lock: self })
        } else {
            Err(())
        }
    }

    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        Ok(self.data.get_mut())
    }
}

pub struct MutexGuard<'a, T: ?Sized + 'a> {
    lock: &'a Mutex<T>,
}

impl<T: ?Sized> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T: ?Sized> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T: ?Sized> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        unsafe {
            let _ = pal::pthread_mutex_unlock(self.lock.raw.get());
        }
    }
}

pub struct Condvar {
    raw: UnsafeCell<CPthreadCond>,
}

unsafe impl Send for Condvar {}
unsafe impl Sync for Condvar {}

impl Condvar {
    pub const fn new() -> Self {
        Self { raw: UnsafeCell::new(CPthreadCond { seq: 0, clock_id: pal::CLOCK_MONOTONIC as u32 }) }
    }

    pub fn wait<'a, T>(&self, guard: MutexGuard<'a, T>) -> LockResult<MutexGuard<'a, T>> {
        let rc = unsafe { pal::pthread_cond_wait(self.raw.get(), guard.lock.raw.get()) };
        if rc == 0 { Ok(guard) } else { Err(()) }
    }

    pub fn wait_timeout<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        dur: Duration,
    ) -> LockResult<(MutexGuard<'a, T>, bool)> {
        let mut now = CTimespec::default();
        unsafe {
            let _ = pal::clock_gettime(pal::CLOCK_MONOTONIC, &mut now);
        }
        let total_ns = (now.tv_nsec as u64).saturating_add(u64::from(dur.subsec_nanos()));
        let abs = CTimespec {
            tv_sec: now
                .tv_sec
                .saturating_add(dur.as_secs() as i64)
                .saturating_add((total_ns / 1_000_000_000) as i64),
            tv_nsec: (total_ns % 1_000_000_000) as core::ffi::c_long,
        };
        let rc = unsafe { pal::pthread_cond_timedwait(self.raw.get(), guard.lock.raw.get(), &abs) };
        if rc == 0 {
            Ok((guard, false))
        } else if rc == pal::ETIMEDOUT {
            Ok((guard, true))
        } else {
            Err(())
        }
    }

    pub fn notify_one(&self) {
        unsafe {
            let _ = pal::pthread_cond_signal(self.raw.get());
        }
    }

    pub fn notify_all(&self) {
        unsafe {
            let _ = pal::pthread_cond_broadcast(self.raw.get());
        }
    }
}

impl Default for Condvar {
    fn default() -> Self {
        Self::new()
    }
}

pub struct RwLock<T: ?Sized> {
    raw: UnsafeCell<CPthreadRwLock>,
    data: UnsafeCell<T>,
}

unsafe impl<T: ?Sized + Send> Send for RwLock<T> {}
unsafe impl<T: ?Sized + Send + Sync> Sync for RwLock<T> {}

impl<T> RwLock<T> {
    pub const fn new(t: T) -> Self {
        Self {
            raw: UnsafeCell::new(CPthreadRwLock {
                state: 0,
                writers_waiting: 0,
                writer_wake: 0,
                reader_wake: 0,
            }),
            data: UnsafeCell::new(t),
        }
    }
}

impl<T: ?Sized> RwLock<T> {
    pub fn read(&self) -> LockResult<RwLockReadGuard<'_, T>> {
        if unsafe { pal::pthread_rwlock_rdlock(self.raw.get()) } == 0 {
            Ok(RwLockReadGuard { lock: self })
        } else {
            Err(())
        }
    }

    pub fn write(&self) -> LockResult<RwLockWriteGuard<'_, T>> {
        if unsafe { pal::pthread_rwlock_wrlock(self.raw.get()) } == 0 {
            Ok(RwLockWriteGuard { lock: self })
        } else {
            Err(())
        }
    }
}

pub struct RwLockReadGuard<'a, T: ?Sized + 'a> {
    lock: &'a RwLock<T>,
}

impl<T: ?Sized> Deref for RwLockReadGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T: ?Sized> Drop for RwLockReadGuard<'_, T> {
    fn drop(&mut self) {
        unsafe {
            let _ = pal::pthread_rwlock_unlock(self.lock.raw.get());
        }
    }
}

pub struct RwLockWriteGuard<'a, T: ?Sized + 'a> {
    lock: &'a RwLock<T>,
}

impl<T: ?Sized> Deref for RwLockWriteGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T: ?Sized> DerefMut for RwLockWriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T: ?Sized> Drop for RwLockWriteGuard<'_, T> {
    fn drop(&mut self) {
        unsafe {
            let _ = pal::pthread_rwlock_unlock(self.lock.raw.get());
        }
    }
}

pub struct Once {
    state: AtomicU32,
}

impl Once {
    pub const fn new() -> Self {
        Self { state: AtomicU32::new(0) }
    }

    pub fn call_once<F: FnOnce()>(&self, f: F) {
        if self.state.load(Ordering::Acquire) == 2 {
            return;
        }
        loop {
            match self.state.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => {
                    f();
                    self.state.store(2, Ordering::Release);
                    unsafe {
                        let _ = pal::__mind_futex_wake(self.state.as_ptr(), usize::MAX);
                    }
                    return;
                }
                Err(2) => return,
                Err(_) => unsafe {
                    let _ = pal::__mind_futex_wait(self.state.as_ptr(), 1, 0);
                },
            }
        }
    }

    pub fn is_completed(&self) -> bool {
        self.state.load(Ordering::Acquire) == 2
    }
}

pub struct OnceLock<T> {
    once: Once,
    val: UnsafeCell<Option<T>>,
}

unsafe impl<T: Send + Sync> Sync for OnceLock<T> {}
unsafe impl<T: Send> Send for OnceLock<T> {}

impl<T> OnceLock<T> {
    pub const fn new() -> Self {
        Self { once: Once::new(), val: UnsafeCell::new(None) }
    }

    pub fn get(&self) -> Option<&T> {
        if self.once.is_completed() {
            unsafe { (*self.val.get()).as_ref() }
        } else {
            None
        }
    }

    pub fn set(&self, value: T) -> Result<(), T> {
        let mut slot = Some(value);
        self.once.call_once(|| unsafe {
            *self.val.get() = slot.take();
        });
        match slot {
            None => Ok(()),
            Some(v) => Err(v),
        }
    }

    pub fn get_or_init<F: FnOnce() -> T>(&self, f: F) -> &T {
        self.once.call_once(|| unsafe {
            *self.val.get() = Some(f());
        });
        unsafe { (*self.val.get()).as_ref().unwrap() }
    }
}
