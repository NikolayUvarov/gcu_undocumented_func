//! Honest static-build `<dlfcn.h>` implementation (`dlopen`, `dlsym`, `dlclose`, `dlerror`) (650-DEV-0005, MC-12.3).
//! MIND Core binaries are verified static-PIE ELFs with zero `DT_NEEDED` or runtime code loading (`kernel/src/elf.rs`),
//! so `dlopen` / `dlsym` return `NULL` and report the exact reason through `dlerror()`.

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int, c_void};
use core::ptr;

pub const RTLD_LAZY: c_int = 0x0001;
pub const RTLD_NOW: c_int = 0x0002;
pub const RTLD_GLOBAL: c_int = 0x0100;
pub const RTLD_LOCAL: c_int = 0x0000;

static DL_UNSUPPORTED_MSG: &[u8] =
    b"dlopen/dlsym: dynamic shared objects are unsupported on static-PIE MIND Core (MC-12.3)\0";

struct DlErrCell(UnsafeCell<Option<&'static [u8]>>);
unsafe impl Sync for DlErrCell {}
static DL_ERR: DlErrCell = DlErrCell(UnsafeCell::new(None));

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn dlopen(_filename: *const c_char, _flags: c_int) -> *mut c_void {
    *DL_ERR.0.get() = Some(DL_UNSUPPORTED_MSG);
    ptr::null_mut()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn dlsym(_handle: *mut c_void, _symbol: *const c_char) -> *mut c_void {
    *DL_ERR.0.get() = Some(DL_UNSUPPORTED_MSG);
    ptr::null_mut()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn dlclose(_handle: *mut c_void) -> c_int {
    *DL_ERR.0.get() = Some(DL_UNSUPPORTED_MSG);
    -1
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn dlerror() -> *mut c_char {
    match (*DL_ERR.0.get()).take() {
        Some(msg) => msg.as_ptr() as *mut c_char,
        None => ptr::null_mut(),
    }
}
