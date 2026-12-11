//! Minimal `"C"` / `"POSIX"` `<locale.h>` implementation (`setlocale`, `localeconv`) for ported C11/C++23 code
//! (650-DEV-0004). Only the deterministic `"C"` / `"POSIX"` / `""` (UTF-8 C) locale is supported.

use core::ffi::{c_char, c_int};
use core::ptr;
use crate::string_c::c_str_slice;

pub const LC_CTYPE: c_int = 0;
pub const LC_NUMERIC: c_int = 1;
pub const LC_TIME: c_int = 2;
pub const LC_COLLATE: c_int = 3;
pub const LC_MONETARY: c_int = 4;
pub const LC_MESSAGES: c_int = 5;
pub const LC_ALL: c_int = 6;

#[repr(C)]
pub struct Lconv {
    pub decimal_point: *mut c_char,
    pub thousands_sep: *mut c_char,
    pub grouping: *mut c_char,
    pub int_curr_symbol: *mut c_char,
    pub currency_symbol: *mut c_char,
    pub mon_decimal_point: *mut c_char,
    pub mon_thousands_sep: *mut c_char,
    pub mon_grouping: *mut c_char,
    pub positive_sign: *mut c_char,
    pub negative_sign: *mut c_char,
    pub int_frac_digits: c_char,
    pub frac_digits: c_char,
    pub p_cs_precedes: c_char,
    pub p_sep_by_space: c_char,
    pub n_cs_precedes: c_char,
    pub n_sep_by_space: c_char,
    pub p_sign_posn: c_char,
    pub n_sign_posn: c_char,
}

unsafe impl Sync for Lconv {}

static DOT_STR: &[u8] = b".\0";
static EMPTY_STR: &[u8] = b"\0";
static C_LOCALE_STR: &[u8] = b"C\0";

static C_LCONV: Lconv = Lconv {
    decimal_point: DOT_STR.as_ptr() as *mut c_char,
    thousands_sep: EMPTY_STR.as_ptr() as *mut c_char,
    grouping: EMPTY_STR.as_ptr() as *mut c_char,
    int_curr_symbol: EMPTY_STR.as_ptr() as *mut c_char,
    currency_symbol: EMPTY_STR.as_ptr() as *mut c_char,
    mon_decimal_point: EMPTY_STR.as_ptr() as *mut c_char,
    mon_thousands_sep: EMPTY_STR.as_ptr() as *mut c_char,
    mon_grouping: EMPTY_STR.as_ptr() as *mut c_char,
    positive_sign: EMPTY_STR.as_ptr() as *mut c_char,
    negative_sign: EMPTY_STR.as_ptr() as *mut c_char,
    int_frac_digits: 127,
    frac_digits: 127,
    p_cs_precedes: 127,
    p_sep_by_space: 127,
    n_cs_precedes: 127,
    n_sep_by_space: 127,
    p_sign_posn: 127,
    n_sign_posn: 127,
};

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char {
    if !(LC_CTYPE..=LC_ALL).contains(&category) {
        return ptr::null_mut();
    }
    if locale.is_null() {
        return C_LOCALE_STR.as_ptr() as *mut c_char;
    }
    match c_str_slice(locale) {
        Some("" | "C" | "POSIX" | "C.UTF-8") => C_LOCALE_STR.as_ptr() as *mut c_char,
        _ => ptr::null_mut(),
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn localeconv() -> *mut Lconv {
    &C_LCONV as *const Lconv as *mut Lconv
}
