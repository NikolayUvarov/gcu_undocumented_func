//! C11 `<ctype.h>` character classification and case conversion (650-DEV-0002 Phase A).

use core::ffi::c_int;

#[no_mangle]
pub extern "C" fn isalpha(c: c_int) -> c_int {
    c_int::from((c as u32) < 128 && (c as u8).is_ascii_alphabetic())
}

#[no_mangle]
pub extern "C" fn isdigit(c: c_int) -> c_int {
    c_int::from((c as u32) < 128 && (c as u8).is_ascii_digit())
}

#[no_mangle]
pub extern "C" fn isalnum(c: c_int) -> c_int {
    c_int::from((c as u32) < 128 && (c as u8).is_ascii_alphanumeric())
}

#[no_mangle]
pub extern "C" fn isspace(c: c_int) -> c_int {
    c_int::from(matches!(c as u8, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) && (c as u32) < 128)
}

#[no_mangle]
pub extern "C" fn isblank(c: c_int) -> c_int {
    c_int::from(matches!(c as u8, b' ' | b'\t') && (c as u32) < 128)
}

#[no_mangle]
pub extern "C" fn isupper(c: c_int) -> c_int {
    c_int::from((c as u32) < 128 && (c as u8).is_ascii_uppercase())
}

#[no_mangle]
pub extern "C" fn islower(c: c_int) -> c_int {
    c_int::from((c as u32) < 128 && (c as u8).is_ascii_lowercase())
}

#[no_mangle]
pub extern "C" fn isxdigit(c: c_int) -> c_int {
    c_int::from((c as u32) < 128 && (c as u8).is_ascii_hexdigit())
}

#[no_mangle]
pub extern "C" fn isprint(c: c_int) -> c_int {
    c_int::from((0x20..0x7F).contains(&c))
}

#[no_mangle]
pub extern "C" fn isgraph(c: c_int) -> c_int {
    c_int::from((0x21..0x7F).contains(&c))
}

#[no_mangle]
pub extern "C" fn iscntrl(c: c_int) -> c_int {
    c_int::from((0..0x20).contains(&c) || c == 0x7F)
}

#[no_mangle]
pub extern "C" fn ispunct(c: c_int) -> c_int {
    c_int::from((c as u32) < 128 && (c as u8).is_ascii_punctuation())
}

#[no_mangle]
pub extern "C" fn tolower(c: c_int) -> c_int {
    if (c as u32) < 128 {
        c_int::from((c as u8).to_ascii_lowercase())
    } else {
        c
    }
}

#[no_mangle]
pub extern "C" fn toupper(c: c_int) -> c_int {
    if (c as u32) < 128 {
        c_int::from((c as u8).to_ascii_uppercase())
    } else {
        c
    }
}
