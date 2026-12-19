//! Minimal Itanium C++ ABI runtime symbols for freestanding `-fno-exceptions -fno-rtti` C++23 code linked against
//! `libmind_posix.a`: global `operator new` / `operator delete` (unsized, sized, and over-aligned C++17/C++23),
//! `__cxa_pure_virtual`, and single-threaded function-local static initialization guards (`__cxa_guard_*`)
//! (650-DEV-0002 Phase A).

use core::ffi::{c_int, c_void};
use core::ptr;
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

/// Itanium C++ ABI guard variable: byte 0 is 1 once initialized (on both x86_64 and aarch64 ABI variants, testing and
/// setting the low byte / word works identically in single-threaded Phase A).
#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_acquire(guard: *mut u64) -> c_int {
    let first_byte = guard as *mut u8;
    if *first_byte != 0 {
        0
    } else {
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_release(guard: *mut u64) {
    let first_byte = guard as *mut u8;
    *first_byte = 1;
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_abort(_guard: *mut u64) {}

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
