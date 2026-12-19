//! Single-threaded `<pthread.h>` compatibility layer for 650-DEV-0002 Phase A (`pthread_self`, `pthread_once`,
//! normal and recursive mutexes, rwlocks, thread-specific `pthread_key_*` with POSIX 4-iteration destructor rounds,
//! and honest `ENOSYS` on `pthread_create` until `KRN`'s multi-thread task lands, MC-12.3).

use core::cell::UnsafeCell;
use core::ffi::{c_int, c_void};
use core::ptr;
use crate::errno_c::{EAGAIN, EBUSY, EDEADLK, EINVAL, ENOMEM, ENOSYS, EPERM, ETIMEDOUT};

pub type PthreadT = usize;
pub type PthreadKeyT = u32;
pub type PthreadOnceT = c_int;

pub const PTHREAD_KEYS_MAX: usize = 128;
pub const PTHREAD_DESTRUCTOR_ITERATIONS: usize = 4;

pub const PTHREAD_MUTEX_NORMAL: c_int = 0;
pub const PTHREAD_MUTEX_RECURSIVE: c_int = 1;
pub const PTHREAD_MUTEX_ERRORCHECK: c_int = 2;
pub const PTHREAD_MUTEX_DEFAULT: c_int = PTHREAD_MUTEX_NORMAL;

#[repr(C)]
pub struct PthreadMutexAttr {
    pub kind: c_int,
}

#[repr(C)]
pub struct PthreadMutex {
    pub kind: c_int,
    pub count: u32,
}

#[repr(C)]
pub struct PthreadCond {
    pub seq: u32,
}

#[repr(C)]
pub struct PthreadRwLock {
    pub state: i32, // 0 unlocked, >0 readers, -1 writer
}

#[derive(Clone, Copy)]
struct KeySlot {
    in_use: bool,
    dtor: Option<unsafe extern "C" fn(*mut c_void)>,
    value: *mut c_void,
}

impl KeySlot {
    const EMPTY: Self = Self { in_use: false, dtor: None, value: ptr::null_mut() };
}

pub struct KeyTable {
    slots: [KeySlot; PTHREAD_KEYS_MAX],
}

impl KeyTable {
    pub const fn new() -> Self {
        Self { slots: [KeySlot::EMPTY; PTHREAD_KEYS_MAX] }
    }

    pub fn create(&mut self, dtor: Option<unsafe extern "C" fn(*mut c_void)>) -> Result<PthreadKeyT, c_int> {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if !slot.in_use {
                *slot = KeySlot { in_use: true, dtor, value: ptr::null_mut() };
                return Ok(i as PthreadKeyT);
            }
        }
        Err(EAGAIN)
    }

    pub fn delete(&mut self, key: PthreadKeyT) -> c_int {
        let Some(slot) = self.slots.get_mut(key as usize) else {
            return EINVAL;
        };
        if !slot.in_use {
            return EINVAL;
        }
        *slot = KeySlot::EMPTY;
        0
    }

    pub fn set(&mut self, key: PthreadKeyT, val: *mut c_void) -> c_int {
        let Some(slot) = self.slots.get_mut(key as usize) else {
            return EINVAL;
        };
        if !slot.in_use {
            return EINVAL;
        }
        slot.value = val;
        0
    }

    pub fn get(&self, key: PthreadKeyT) -> *mut c_void {
        match self.slots.get(key as usize) {
            Some(slot) if slot.in_use => slot.value,
            _ => ptr::null_mut(),
        }
    }

    /// Runs registered thread-specific data destructors up to `PTHREAD_DESTRUCTOR_ITERATIONS` passes per POSIX.
    pub unsafe fn run_destructors(&mut self) {
        for _ in 0..PTHREAD_DESTRUCTOR_ITERATIONS {
            let mut ran_any = false;
            for i in 0..PTHREAD_KEYS_MAX {
                if self.slots[i].in_use && !self.slots[i].value.is_null() {
                    if let Some(dtor) = self.slots[i].dtor {
                        let val = core::mem::replace(&mut self.slots[i].value, ptr::null_mut());
                        ran_any = true;
                        dtor(val);
                    }
                }
            }
            if !ran_any {
                break;
            }
        }
    }
}

struct GlobalKeys(UnsafeCell<KeyTable>);
unsafe impl Sync for GlobalKeys {}
static KEYS: GlobalKeys = GlobalKeys(UnsafeCell::new(KeyTable::new()));

pub unsafe fn run_all_key_destructors() {
    (*KEYS.0.get()).run_destructors();
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn pthread_self() -> PthreadT {
    1
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn pthread_equal(a: PthreadT, b: PthreadT) -> c_int {
    c_int::from(a == b)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_once(
    once_control: *mut PthreadOnceT,
    init_routine: Option<unsafe extern "C" fn()>,
) -> c_int {
    if once_control.is_null() {
        return EINVAL;
    }
    let Some(f) = init_routine else {
        return EINVAL;
    };
    if *once_control == 0 {
        *once_control = 1;
        f();
        *once_control = 2;
    }
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutexattr_init(attr: *mut PthreadMutexAttr) -> c_int {
    if attr.is_null() {
        return EINVAL;
    }
    (*attr).kind = PTHREAD_MUTEX_NORMAL;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutexattr_destroy(attr: *mut PthreadMutexAttr) -> c_int {
    if attr.is_null() { EINVAL } else { 0 }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutexattr_settype(attr: *mut PthreadMutexAttr, kind: c_int) -> c_int {
    if attr.is_null() || !matches!(kind, PTHREAD_MUTEX_NORMAL | PTHREAD_MUTEX_RECURSIVE | PTHREAD_MUTEX_ERRORCHECK) {
        return EINVAL;
    }
    (*attr).kind = kind;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutex_init(mutex: *mut PthreadMutex, attr: *const PthreadMutexAttr) -> c_int {
    if mutex.is_null() {
        return EINVAL;
    }
    let kind = if attr.is_null() { PTHREAD_MUTEX_NORMAL } else { (*attr).kind };
    *mutex = PthreadMutex { kind, count: 0 };
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutex_destroy(mutex: *mut PthreadMutex) -> c_int {
    if mutex.is_null() {
        return EINVAL;
    }
    if (*mutex).count != 0 {
        return EBUSY;
    }
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutex_lock(mutex: *mut PthreadMutex) -> c_int {
    if mutex.is_null() {
        return EINVAL;
    }
    if (*mutex).count == 0 {
        (*mutex).count = 1;
        0
    } else if (*mutex).kind == PTHREAD_MUTEX_RECURSIVE {
        (*mutex).count = (*mutex).count.checked_add(1).ok_or(EAGAIN).unwrap_or(0);
        if (*mutex).count == 0 { EAGAIN } else { 0 }
    } else {
        EDEADLK
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutex_trylock(mutex: *mut PthreadMutex) -> c_int {
    if mutex.is_null() {
        return EINVAL;
    }
    if (*mutex).count == 0 {
        (*mutex).count = 1;
        0
    } else if (*mutex).kind == PTHREAD_MUTEX_RECURSIVE {
        (*mutex).count += 1;
        0
    } else {
        EBUSY
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_mutex_unlock(mutex: *mut PthreadMutex) -> c_int {
    if mutex.is_null() {
        return EINVAL;
    }
    if (*mutex).count == 0 {
        return EPERM;
    }
    (*mutex).count -= 1;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_cond_init(cond: *mut PthreadCond, _attr: *const c_void) -> c_int {
    if cond.is_null() {
        return EINVAL;
    }
    (*cond).seq = 0;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_cond_destroy(cond: *mut PthreadCond) -> c_int {
    if cond.is_null() { EINVAL } else { 0 }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_cond_signal(cond: *mut PthreadCond) -> c_int {
    if cond.is_null() {
        return EINVAL;
    }
    (*cond).seq = (*cond).seq.wrapping_add(1);
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_cond_broadcast(cond: *mut PthreadCond) -> c_int {
    pthread_cond_signal(cond)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_cond_wait(_cond: *mut PthreadCond, _mutex: *mut PthreadMutex) -> c_int {
    EDEADLK
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_cond_timedwait(
    _cond: *mut PthreadCond,
    _mutex: *mut PthreadMutex,
    _abstime: *const c_void,
) -> c_int {
    ETIMEDOUT
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_rwlock_init(rw: *mut PthreadRwLock, _attr: *const c_void) -> c_int {
    if rw.is_null() {
        return EINVAL;
    }
    (*rw).state = 0;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_rwlock_destroy(rw: *mut PthreadRwLock) -> c_int {
    if rw.is_null() { EINVAL } else { 0 }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_rwlock_rdlock(rw: *mut PthreadRwLock) -> c_int {
    if rw.is_null() {
        return EINVAL;
    }
    if (*rw).state < 0 {
        return EDEADLK;
    }
    (*rw).state += 1;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_rwlock_tryrdlock(rw: *mut PthreadRwLock) -> c_int {
    if rw.is_null() {
        return EINVAL;
    }
    if (*rw).state < 0 {
        return EBUSY;
    }
    (*rw).state += 1;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_rwlock_wrlock(rw: *mut PthreadRwLock) -> c_int {
    if rw.is_null() {
        return EINVAL;
    }
    if (*rw).state != 0 {
        return EDEADLK;
    }
    (*rw).state = -1;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_rwlock_trywrlock(rw: *mut PthreadRwLock) -> c_int {
    if rw.is_null() {
        return EINVAL;
    }
    if (*rw).state != 0 {
        return EBUSY;
    }
    (*rw).state = -1;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_rwlock_unlock(rw: *mut PthreadRwLock) -> c_int {
    if rw.is_null() {
        return EINVAL;
    }
    if (*rw).state > 0 {
        (*rw).state -= 1;
        0
    } else if (*rw).state == -1 {
        (*rw).state = 0;
        0
    } else {
        EPERM
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_key_create(
    key: *mut PthreadKeyT,
    destructor: Option<unsafe extern "C" fn(*mut c_void)>,
) -> c_int {
    if key.is_null() {
        return EINVAL;
    }
    match (*KEYS.0.get()).create(destructor) {
        Ok(k) => {
            *key = k;
            0
        }
        Err(e) => e,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_key_delete(key: PthreadKeyT) -> c_int {
    (*KEYS.0.get()).delete(key)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_setspecific(key: PthreadKeyT, value: *const c_void) -> c_int {
    (*KEYS.0.get()).set(key, value as *mut c_void)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_getspecific(key: PthreadKeyT) -> *mut c_void {
    (*KEYS.0.get()).get(key)
}

/// Honest refusal of multi-thread creation in Phase A until `KRN` implements shared-address-space threads (MC-12.3).
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_create(
    _thread: *mut PthreadT,
    _attr: *const c_void,
    _start_routine: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    _arg: *mut c_void,
) -> c_int {
    let _ = ENOMEM;
    ENOSYS
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn pthread_join(_thread: PthreadT, _retval: *mut *mut c_void) -> c_int {
    ENOSYS
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn pthread_detach(_thread: PthreadT) -> c_int {
    ENOSYS
}
