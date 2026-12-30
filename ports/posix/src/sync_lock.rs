//! Internal synchronization primitives for `mind_posix` (`650-DEV-0018`): futex-backed `PosixRawMutex` and
//! `PosixMutex<T>` on MIND Core (`target_os = "none"`), with an atomic fallback when `tests/posix_host.rs` compiles
//! subset modules on the host.

use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};

#[cfg(target_os = "none")]
pub struct PosixRawMutex(mind::thread::RawMutex);

#[cfg(target_os = "none")]
impl PosixRawMutex {
    pub const fn new() -> Self {
        Self(mind::thread::RawMutex::new())
    }
    #[inline]
    pub fn lock(&self) {
        self.0.lock();
    }
    #[inline]
    pub fn unlock(&self) {
        self.0.unlock();
    }
}

#[cfg(not(target_os = "none"))]
pub struct PosixRawMutex(core::sync::atomic::AtomicBool);

#[cfg(not(target_os = "none"))]
impl PosixRawMutex {
    pub const fn new() -> Self {
        Self(core::sync::atomic::AtomicBool::new(false))
    }
    #[inline]
    pub fn lock(&self) {
        while self
            .0
            .compare_exchange_weak(
                false,
                true,
                core::sync::atomic::Ordering::Acquire,
                core::sync::atomic::Ordering::Relaxed,
            )
            .is_err()
        {
            core::hint::spin_loop();
        }
    }
    #[inline]
    pub fn unlock(&self) {
        self.0.store(false, core::sync::atomic::Ordering::Release);
    }
}

pub struct PosixMutex<T> {
    raw: PosixRawMutex,
    data: UnsafeCell<T>,
}

unsafe impl<T: Send> Send for PosixMutex<T> {}
unsafe impl<T: Send> Sync for PosixMutex<T> {}

impl<T> PosixMutex<T> {
    pub const fn new(val: T) -> Self {
        Self { raw: PosixRawMutex::new(), data: UnsafeCell::new(val) }
    }

    #[inline]
    pub fn lock(&self) -> PosixMutexGuard<'_, T> {
        self.raw.lock();
        PosixMutexGuard { mtx: self }
    }
}

pub struct PosixMutexGuard<'a, T> {
    mtx: &'a PosixMutex<T>,
}

impl<T> Deref for PosixMutexGuard<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        unsafe { &*self.mtx.data.get() }
    }
}

impl<T> DerefMut for PosixMutexGuard<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.mtx.data.get() }
    }
}

impl<T> Drop for PosixMutexGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        self.mtx.raw.unlock();
    }
}
