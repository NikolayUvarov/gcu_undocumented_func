//! Itanium C++ ABI runtime symbols for freestanding `-fno-exceptions -fno-rtti` C++23 code linked against
//! `libmind_posix.a`: global `operator new` / `operator delete` (unsized, sized, and over-aligned C++17/C++23),
//! `__cxa_pure_virtual`, futex-backed thread-safe function-local static initialization guards (`__cxa_guard_*`),
//! and `PT_TLS` thread-local destructor registration (`__cxa_thread_atexit` / `__cxa_thread_atexit_impl`)
//! (`650-DEV-0002`, `650-DEV-0018`).

use core::ffi::{c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use mind::thread::{futex_wait, futex_wake};
use crate::crt::abort;
use crate::stdlib_c::{free, malloc, posix_memalign};

#[no_mangle]
pub unsafe extern "C" fn _Znwm(size: usize) -> *mut c_void {
    let p = malloc(size.max(1));
    if p.is_null() {
        abort();
    }
    p
}

#[no_mangle]
pub unsafe extern "C" fn _Znam(size: usize) -> *mut c_void {
    _Znwm(size)
}

#[no_mangle]
pub unsafe extern "C" fn _ZnwmSt11align_val_t(size: usize, align: usize) -> *mut c_void {
    let mut out: *mut c_void = ptr::null_mut();
    let eff_align = align.max(core::mem::size_of::<usize>()).next_power_of_two();
    if posix_memalign(&mut out, eff_align, size.max(1)) != 0 || out.is_null() {
        abort();
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn _ZnamSt11align_val_t(size: usize, align: usize) -> *mut c_void {
    _ZnwmSt11align_val_t(size, align)
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPv(ptr: *mut c_void) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPv(ptr: *mut c_void) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPvm(ptr: *mut c_void, _size: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPvm(ptr: *mut c_void, _size: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPvSt11align_val_t(ptr: *mut c_void, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPvSt11align_val_t(ptr: *mut c_void, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPvmSt11align_val_t(ptr: *mut c_void, _size: usize, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPvmSt11align_val_t(ptr: *mut c_void, _size: usize, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_pure_virtual() -> ! {
    mind::process::log(b"PURE VIRTUAL CALL\n");
    abort()
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_deleted_virtual() -> ! {
    mind::process::log(b"DELETED VIRTUAL CALL\n");
    abort()
}

/// Thread-safe Itanium C++ ABI & AArch64 ABI 64-bit static initialization guard (`650-DEV-0018`):
/// - Byte 0 (`done`: `AtomicU8`) is 0 before completion and 1 once initialized (matching compiler inline checks on
///   both `x86_64` `*(uint8_t*)g == 0` and `aarch64` `(*(uint8_t*)g & 1) == 0`).
/// - Bytes 4..8 (`lock`: `AtomicU32` at `(guard as *const u32).add(1)`) coordinate concurrent initializers via futex
///   (`0` = free, `1` = initializing, `2` = initializing with waiters, `3` = complete).
#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_acquire(guard: *mut u64) -> c_int {
    let done = &*(guard as *const AtomicU8);
    if done.load(Ordering::Acquire) != 0 {
        return 0;
    }
    let lock = &*((guard as *const AtomicU32).add(1));
    loop {
        if done.load(Ordering::Acquire) != 0 {
            return 0;
        }
        match lock.compare_exchange(0, 1, Ordering::Acquire, Ordering::Acquire) {
            Ok(_) => {
                if done.load(Ordering::Acquire) != 0 {
                    lock.store(3, Ordering::Release);
                    let _ = futex_wake(lock, usize::MAX);
                    return 0;
                }
                return 1;
            }
            Err(1) => {
                let _ = lock.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed);
                let _ = futex_wait(lock, 2, 0);
            }
            Err(2) => {
                let _ = futex_wait(lock, 2, 0);
            }
            Err(_) => {
                if done.load(Ordering::Acquire) != 0 {
                    return 0;
                }
                core::hint::spin_loop();
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_release(guard: *mut u64) {
    let done = &*(guard as *const AtomicU8);
    let lock = &*((guard as *const AtomicU32).add(1));
    done.store(1, Ordering::Release);
    if lock.swap(3, Ordering::Release) == 2 {
        let _ = futex_wake(lock, usize::MAX);
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_abort(guard: *mut u64) {
    let lock = &*((guard as *const AtomicU32).add(1));
    if lock.swap(0, Ordering::Release) == 2 {
        let _ = futex_wake(lock, 1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_thread_atexit_impl(
    func: Option<unsafe extern "C" fn(*mut c_void)>,
    obj: *mut c_void,
    _dso_symbol: *mut c_void,
) -> c_int {
    let Some(f) = func else {
        return 0;
    };
    crate::pthread_c::register_cxa_thread_dtor(f, obj)
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_thread_atexit(
    func: Option<unsafe extern "C" fn(*mut c_void)>,
    obj: *mut c_void,
    dso_symbol: *mut c_void,
) -> c_int {
    __cxa_thread_atexit_impl(func, obj, dso_symbol)
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_demangle(
    _mangled_name: *const core::ffi::c_char,
    _output_buffer: *mut core::ffi::c_char,
    _length: *mut usize,
    status: *mut c_int,
) -> *mut core::ffi::c_char {
    if !status.is_null() {
        *status = -2;
    }
    ptr::null_mut()
}
