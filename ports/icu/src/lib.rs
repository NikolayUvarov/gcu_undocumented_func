#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the ICU 75.1 (`uc` + `i18n`) C ABI
//! (`ports/icu/`, `libicuuc.a`, `<unicode/*.h>`) for MIND Core ports (`650-DEV-0012`).

extern crate alloc;

pub mod unicode_core;

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_char;
use core::ptr;
use unicode_core::{
    char_direction, char_mirror, char_type, combining_class, compose_pair, compute_breaks,
    decimal_digit_value, east_asian_width, fold_case_char, fold_case_expand, normalize_utf16,
    reorder_visual_indices, script_of, tolower_char, totitle_char, toupper_char, utf16_to_utf32,
    utf16_to_utf8, utf32_to_utf16, utf8_to_utf16, BidiClass, BidiDir, BidiParagraph, Boundary,
    BreakKind, CharsetKind, CodecError, NormForm, U_COMBINING_SPACING_MARK, U_CONTROL_CHAR,
    U_DECIMAL_DIGIT_NUMBER, U_LETTER_NUMBER, U_LINE_SEPARATOR, U_LOWERCASE_LETTER,
    U_MODIFIER_LETTER, U_OTHER_LETTER, U_PARAGRAPH_SEPARATOR, U_SPACE_SEPARATOR, U_SURROGATE,
    U_TITLECASE_LETTER, U_UNASSIGNED, U_UPPERCASE_LETTER,
};

#[cfg(target_os = "none")]
mod target_rt {
    use core::alloc::{GlobalAlloc, Layout};

    extern "C" {
        fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
        fn __mind_posix_rust_realloc(
            ptr: *mut u8,
            old_size: usize,
            align: usize,
            new_size: usize,
        ) -> *mut u8;
        fn abort() -> !;
    }

    struct PosixSharedHeap;

    unsafe impl GlobalAlloc for PosixSharedHeap {
        #[inline(never)]
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc_zeroed(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            __mind_posix_rust_dealloc(ptr, layout.size(), layout.align());
        }

        #[inline(never)]
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            __mind_posix_rust_realloc(ptr, layout.size(), layout.align(), new_size)
        }
    }

    #[global_allocator]
    static ALLOC: PosixSharedHeap = PosixSharedHeap;

    #[panic_handler]
    fn on_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
        unsafe { abort() }
    }
}

pub type UChar = u16;
pub type UChar32 = i32;
pub type UBool = i8;
pub type UErrorCode = i32;
pub type UBiDiLevel = u8;

pub const U_STRING_NOT_TERMINATED_WARNING: UErrorCode = -124;
pub const U_ZERO_ERROR: UErrorCode = 0;
pub const U_ILLEGAL_ARGUMENT_ERROR: UErrorCode = 1;
pub const U_MISSING_RESOURCE_ERROR: UErrorCode = 2;
pub const U_INVALID_TABLE_FILE: UErrorCode = 14;
pub const U_BUFFER_OVERFLOW_ERROR: UErrorCode = 15;
pub const U_UNSUPPORTED_ERROR: UErrorCode = 16;
pub const U_INVALID_CHAR_FOUND: UErrorCode = 10;
pub const U_TRUNCATED_CHAR_FOUND: UErrorCode = 11;

#[inline]
fn err_failed(err: *mut UErrorCode) -> bool {
    if err.is_null() {
        return true;
    }
    unsafe { *err > U_ZERO_ERROR }
}

#[inline]
fn set_err(err: *mut UErrorCode, code: UErrorCode) {
    if !err.is_null() {
        unsafe {
            *err = code;
        }
    }
}

fn map_codec_err(e: CodecError) -> UErrorCode {
    match e {
        CodecError::InvalidChar => U_INVALID_CHAR_FOUND,
        CodecError::TruncatedChar => U_TRUNCATED_CHAR_FOUND,
    }
}

unsafe fn read_uchar_slice<'a>(ptr: *const UChar, len: i32) -> &'a [UChar] {
    if ptr.is_null() || len == 0 {
        return &[];
    }
    if len > 0 {
        return core::slice::from_raw_parts(ptr, len as usize);
    }
    let mut n = 0usize;
    while *ptr.add(n) != 0 {
        n += 1;
    }
    core::slice::from_raw_parts(ptr, n)
}

unsafe fn read_char_slice<'a>(ptr: *const c_char, len: i32) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        return &[];
    }
    let bptr = ptr as *const u8;
    if len > 0 {
        return core::slice::from_raw_parts(bptr, len as usize);
    }
    let mut n = 0usize;
    while *bptr.add(n) != 0 {
        n += 1;
    }
    core::slice::from_raw_parts(bptr, n)
}

unsafe fn write_uchars_terminated(
    dest: *mut UChar,
    capacity: i32,
    data: &[UChar],
    err: *mut UErrorCode,
) -> i32 {
    let out_len = data.len() as i32;
    if capacity < 0 || (capacity > 0 && dest.is_null()) {
        set_err(err, U_ILLEGAL_ARGUMENT_ERROR);
        return out_len;
    }
    if out_len > capacity {
        if !dest.is_null() && capacity > 0 {
            ptr::copy_nonoverlapping(data.as_ptr(), dest, capacity as usize);
        }
        set_err(err, U_BUFFER_OVERFLOW_ERROR);
        return out_len;
    }
    if !dest.is_null() && !data.is_empty() {
        ptr::copy_nonoverlapping(data.as_ptr(), dest, data.len());
    }
    if out_len < capacity && !dest.is_null() {
        *dest.add(data.len()) = 0;
    } else if out_len == capacity {
        set_err(err, U_STRING_NOT_TERMINATED_WARNING);
    }
    out_len
}

unsafe fn write_bytes_terminated(
    dest: *mut c_char,
    capacity: i32,
    data: &[u8],
    err: *mut UErrorCode,
) -> i32 {
    let out_len = data.len() as i32;
    if capacity < 0 || (capacity > 0 && dest.is_null()) {
        set_err(err, U_ILLEGAL_ARGUMENT_ERROR);
        return out_len;
    }
    if out_len > capacity {
        if !dest.is_null() && capacity > 0 {
            ptr::copy_nonoverlapping(data.as_ptr(), dest as *mut u8, capacity as usize);
        }
        set_err(err, U_BUFFER_OVERFLOW_ERROR);
        return out_len;
    }
    if !dest.is_null() && !data.is_empty() {
        ptr::copy_nonoverlapping(data.as_ptr(), dest as *mut u8, data.len());
    }
    if out_len < capacity && !dest.is_null() {
        *(dest as *mut u8).add(data.len()) = 0;
    } else if out_len == capacity {
        set_err(err, U_STRING_NOT_TERMINATED_WARNING);
    }
    out_len
}

#[no_mangle]
pub extern "C" fn u_errorName(code: UErrorCode) -> *const c_char {
    let s: &'static [u8] = match code {
        -128 => b"U_USING_FALLBACK_WARNING\0",
        -127 => b"U_USING_DEFAULT_WARNING\0",
        -124 => b"U_STRING_NOT_TERMINATED_WARNING\0",
        0 => b"U_ZERO_ERROR\0",
        1 => b"U_ILLEGAL_ARGUMENT_ERROR\0",
        2 => b"U_MISSING_RESOURCE_ERROR\0",
        3 => b"U_INVALID_FORMAT_ERROR\0",
        4 => b"U_FILE_ACCESS_ERROR\0",
        5 => b"U_INTERNAL_PROGRAM_ERROR\0",
        7 => b"U_MEMORY_ALLOCATION_ERROR\0",
        8 => b"U_INDEX_OUTOFBOUNDS_ERROR\0",
        9 => b"U_PARSE_ERROR\0",
        10 => b"U_INVALID_CHAR_FOUND\0",
        11 => b"U_TRUNCATED_CHAR_FOUND\0",
        12 => b"U_ILLEGAL_CHAR_FOUND\0",
        14 => b"U_INVALID_TABLE_FILE\0",
        15 => b"U_BUFFER_OVERFLOW_ERROR\0",
        16 => b"U_UNSUPPORTED_ERROR\0",
        _ => b"U_UNKNOWN_ERROR\0",
    };
    s.as_ptr() as *const c_char
}

// ============================================================================
// `uchar.h`: Unicode Character Properties
// ============================================================================

#[no_mangle]
pub extern "C" fn u_charType(c: UChar32) -> i8 {
    if c < 0 {
        return U_UNASSIGNED as i8;
    }
    char_type(c as u32) as i8
}

#[no_mangle]
pub extern "C" fn u_charDirection(c: UChar32) -> i32 {
    if c < 0 {
        return BidiClass::ON as i32;
    }
    char_direction(c as u32) as i32
}

#[no_mangle]
pub extern "C" fn u_isalpha(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    let ct = char_type(c as u32);
    UBool::from(matches!(
        ct,
        U_UPPERCASE_LETTER
            | U_LOWERCASE_LETTER
            | U_TITLECASE_LETTER
            | U_MODIFIER_LETTER
            | U_OTHER_LETTER
    ))
}

#[no_mangle]
pub extern "C" fn u_isdigit(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    UBool::from(char_type(c as u32) == U_DECIMAL_DIGIT_NUMBER)
}

#[no_mangle]
pub extern "C" fn u_isalnum(c: UChar32) -> UBool {
    UBool::from(u_isalpha(c) != 0 || u_isdigit(c) != 0)
}

#[no_mangle]
pub extern "C" fn u_isspace(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    let u = c as u32;
    let ct = char_type(u);
    UBool::from(
        matches!(
            ct,
            U_SPACE_SEPARATOR | U_LINE_SEPARATOR | U_PARAGRAPH_SEPARATOR
        ) || matches!(u, 0x0009..=0x000D | 0x001C..=0x001F | 0x0085),
    )
}

#[no_mangle]
pub extern "C" fn u_isUWhiteSpace(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    let u = c as u32;
    if let Some(ch) = char::from_u32(u) {
        UBool::from(ch.is_whitespace())
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn u_isupper(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    UBool::from(char_type(c as u32) == U_UPPERCASE_LETTER)
}

#[no_mangle]
pub extern "C" fn u_islower(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    UBool::from(char_type(c as u32) == U_LOWERCASE_LETTER)
}

#[no_mangle]
pub extern "C" fn u_iscntrl(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    let ct = char_type(c as u32);
    UBool::from(matches!(
        ct,
        U_CONTROL_CHAR | U_LINE_SEPARATOR | U_PARAGRAPH_SEPARATOR
    ))
}

#[no_mangle]
pub extern "C" fn u_isprint(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    let ct = char_type(c as u32);
    UBool::from(!matches!(
        ct,
        U_UNASSIGNED
            | U_CONTROL_CHAR
            | U_LINE_SEPARATOR
            | U_PARAGRAPH_SEPARATOR
            | U_SURROGATE
    ))
}

#[no_mangle]
pub extern "C" fn u_isblank(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    let u = c as u32;
    UBool::from(u == 0x0009 || char_type(u) == U_SPACE_SEPARATOR)
}

#[no_mangle]
pub extern "C" fn u_isdefined(c: UChar32) -> UBool {
    if c < 0 {
        return 0;
    }
    UBool::from(char_type(c as u32) != U_UNASSIGNED)
}

#[no_mangle]
pub extern "C" fn u_tolower(c: UChar32) -> UChar32 {
    if c < 0 {
        return c;
    }
    tolower_char(c as u32) as UChar32
}

#[no_mangle]
pub extern "C" fn u_toupper(c: UChar32) -> UChar32 {
    if c < 0 {
        return c;
    }
    toupper_char(c as u32) as UChar32
}

#[no_mangle]
pub extern "C" fn u_totitle(c: UChar32) -> UChar32 {
    if c < 0 {
        return c;
    }
    totitle_char(c as u32) as UChar32
}

#[no_mangle]
pub extern "C" fn u_foldCase(c: UChar32, _options: u32) -> UChar32 {
    if c < 0 {
        return c;
    }
    fold_case_char(c as u32) as UChar32
}

#[no_mangle]
pub extern "C" fn u_charDigitValue(c: UChar32) -> i32 {
    if c < 0 {
        return -1;
    }
    decimal_digit_value(c as u32).map_or(-1, |d| d as i32)
}

#[no_mangle]
pub extern "C" fn u_getCombiningClass(c: UChar32) -> u8 {
    if c < 0 {
        return 0;
    }
    combining_class(c as u32)
}

#[no_mangle]
pub extern "C" fn u_charMirror(c: UChar32) -> UChar32 {
    if c < 0 {
        return c;
    }
    char_mirror(c as u32) as UChar32
}

#[no_mangle]
pub extern "C" fn u_hasBinaryProperty(c: UChar32, which: i32) -> UBool {
    if c < 0 {
        return 0;
    }
    let u = c as u32;
    let res = match which {
        0 => u_isalpha(c) != 0 || matches!(char_type(u), U_LETTER_NUMBER | U_COMBINING_SPACING_MARK),
        1 => matches!(u, 0x0030..=0x0039 | 0x0041..=0x0046 | 0x0061..=0x0066),
        2 => matches!(u, 0x061C | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069),
        3 => char_mirror(u) != u,
        4 => char_type(u) == unicode_core::U_DASH_PUNCTUATION,
        5 => matches!(u, 0x00AD | 0x200B..=0x200F | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF),
        22 => u_islower(c) != 0,
        30 => u_isupper(c) != 0,
        31 => u_isUWhiteSpace(c) != 0,
        57 => matches!(u, 0x2600..=0x27BF | 0x1F300..=0x1FAFF),
        _ => false,
    };
    UBool::from(res)
}

#[no_mangle]
pub extern "C" fn u_getIntPropertyValue(c: UChar32, which: i32) -> i32 {
    if c < 0 {
        return 0;
    }
    let u = c as u32;
    match which {
        0x1000 => char_direction(u) as i32,
        0x1002 => combining_class(u) as i32,
        0x1004 => east_asian_width(u),
        0x1005 => char_type(u) as i32,
        0x100A => script_of(u),
        w if (0..0x1000).contains(&w) => i32::from(u_hasBinaryProperty(c, w)),
        _ => 0,
    }
}

#[no_mangle]
pub extern "C" fn uscript_getScript(codepoint: UChar32, err: *mut UErrorCode) -> i32 {
    if err_failed(err) {
        return unicode_core::USCRIPT_INVALID_CODE;
    }
    if !(0..=0x10FFFF).contains(&codepoint) {
        set_err(err, U_ILLEGAL_ARGUMENT_ERROR);
        return unicode_core::USCRIPT_INVALID_CODE;
    }
    script_of(codepoint as u32)
}

// ============================================================================
// `utf8.h`: `utf8_nextCharSafeBody`
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn utf8_nextCharSafeBody(
    s: *const u8,
    pi: *mut i32,
    length: i32,
    c: UChar32,
    _strict: UBool,
) -> UChar32 {
    if s.is_null() || pi.is_null() {
        return -1;
    }
    let start = (*pi - 1).max(0) as usize;
    let b0 = c as u8;
    let limit = if length < 0 {
        start + 4
    } else {
        length as usize
    };
    let rem = limit.saturating_sub(start);
    let need = if (0xC2..=0xDF).contains(&b0) {
        2
    } else if (0xE0..=0xEF).contains(&b0) {
        3
    } else if (0xF0..=0xF4).contains(&b0) {
        4
    } else {
        return -1;
    };
    if rem < need {
        return -1;
    }
    let slice = core::slice::from_raw_parts(s.add(start), need);
    match utf8_to_utf16(slice) {
        Ok(u16s) => {
            if let Ok(u32s) = utf16_to_utf32(&u16s) {
                if let Some(&cp) = u32s.first() {
                    *pi = (start + need) as i32;
                    return cp as UChar32;
                }
            }
            -1
        }
        Err(_) => -1,
    }
}

// ============================================================================
// `ustring.h`: UTF-16 String Operations & UTF-8/UTF-32 Conversions
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn u_strlen(s: *const UChar) -> i32 {
    if s.is_null() {
        return 0;
    }
    let mut n = 0i32;
    while *s.add(n as usize) != 0 {
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn u_strcpy(dst: *mut UChar, src: *const UChar) -> *mut UChar {
    if dst.is_null() || src.is_null() {
        return dst;
    }
    let mut i = 0usize;
    loop {
        let ch = *src.add(i);
        *dst.add(i) = ch;
        if ch == 0 {
            break;
        }
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn u_strncpy(dst: *mut UChar, src: *const UChar, n: i32) -> *mut UChar {
    if dst.is_null() || src.is_null() || n <= 0 {
        return dst;
    }
    let count = n as usize;
    let mut i = 0usize;
    while i < count {
        let ch = *src.add(i);
        *dst.add(i) = ch;
        i += 1;
        if ch == 0 {
            while i < count {
                *dst.add(i) = 0;
                i += 1;
            }
            break;
        }
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn u_strcmp(s1: *const UChar, s2: *const UChar) -> i32 {
    if s1 == s2 {
        return 0;
    }
    let mut i = 0usize;
    loop {
        let a = *s1.add(i);
        let b = *s2.add(i);
        if a != b || a == 0 {
            return (a as i32) - (b as i32);
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn u_strncmp(s1: *const UChar, s2: *const UChar, n: i32) -> i32 {
    if n <= 0 || s1 == s2 {
        return 0;
    }
    for i in 0..(n as usize) {
        let a = *s1.add(i);
        let b = *s2.add(i);
        if a != b || a == 0 {
            return (a as i32) - (b as i32);
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn u_strchr(s: *const UChar, c: UChar) -> *mut UChar {
    if s.is_null() {
        return ptr::null_mut();
    }
    let mut i = 0usize;
    loop {
        let cur = *s.add(i);
        if cur == c {
            return s.add(i) as *mut UChar;
        }
        if cur == 0 {
            return ptr::null_mut();
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn u_memcpy(
    dest: *mut UChar,
    src: *const UChar,
    count: i32,
) -> *mut UChar {
    if !dest.is_null() && !src.is_null() && count > 0 {
        ptr::copy_nonoverlapping(src, dest, count as usize);
    }
    dest
}

#[no_mangle]
pub unsafe extern "C" fn u_memmove(
    dest: *mut UChar,
    src: *const UChar,
    count: i32,
) -> *mut UChar {
    if !dest.is_null() && !src.is_null() && count > 0 {
        ptr::copy(src, dest, count as usize);
    }
    dest
}

#[no_mangle]
pub unsafe extern "C" fn u_memset(dest: *mut UChar, c: UChar, count: i32) -> *mut UChar {
    if !dest.is_null() && count > 0 {
        for i in 0..(count as usize) {
            *dest.add(i) = c;
        }
    }
    dest
}

#[no_mangle]
pub unsafe extern "C" fn u_memcmp(
    buf1: *const UChar,
    buf2: *const UChar,
    count: i32,
) -> i32 {
    if count <= 0 || buf1 == buf2 {
        return 0;
    }
    for i in 0..(count as usize) {
        let a = *buf1.add(i);
        let b = *buf2.add(i);
        if a != b {
            return (a as i32) - (b as i32);
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn u_strFromUTF8(
    dest: *mut UChar,
    destCapacity: i32,
    pDestLength: *mut i32,
    src: *const c_char,
    srcLength: i32,
    pErrorCode: *mut UErrorCode,
) -> *mut UChar {
    if err_failed(pErrorCode) {
        return ptr::null_mut();
    }
    if (src.is_null() && srcLength != 0) || destCapacity < 0 || (destCapacity > 0 && dest.is_null())
    {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null_mut();
    }
    let bytes = read_char_slice(src, srcLength);
    match utf8_to_utf16(bytes) {
        Ok(u16s) => {
            if !pDestLength.is_null() {
                *pDestLength = u16s.len() as i32;
            }
            let _ = write_uchars_terminated(dest, destCapacity, &u16s, pErrorCode);
            if *pErrorCode > U_ZERO_ERROR {
                ptr::null_mut()
            } else {
                dest
            }
        }
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn u_strToUTF8(
    dest: *mut c_char,
    destCapacity: i32,
    pDestLength: *mut i32,
    src: *const UChar,
    srcLength: i32,
    pErrorCode: *mut UErrorCode,
) -> *mut c_char {
    if err_failed(pErrorCode) {
        return ptr::null_mut();
    }
    if (src.is_null() && srcLength != 0) || destCapacity < 0 || (destCapacity > 0 && dest.is_null())
    {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null_mut();
    }
    let units = read_uchar_slice(src, srcLength);
    match utf16_to_utf8(units) {
        Ok(bytes) => {
            if !pDestLength.is_null() {
                *pDestLength = bytes.len() as i32;
            }
            let _ = write_bytes_terminated(dest, destCapacity, &bytes, pErrorCode);
            if *pErrorCode > U_ZERO_ERROR {
                ptr::null_mut()
            } else {
                dest
            }
        }
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn u_strFromUTF32(
    dest: *mut UChar,
    destCapacity: i32,
    pDestLength: *mut i32,
    src: *const UChar32,
    srcLength: i32,
    pErrorCode: *mut UErrorCode,
) -> *mut UChar {
    if err_failed(pErrorCode) {
        return ptr::null_mut();
    }
    if (src.is_null() && srcLength != 0) || destCapacity < 0 || (destCapacity > 0 && dest.is_null())
    {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null_mut();
    }
    let slice: &[i32] = if src.is_null() || srcLength == 0 {
        &[]
    } else if srcLength > 0 {
        core::slice::from_raw_parts(src, srcLength as usize)
    } else {
        let mut n = 0usize;
        while *src.add(n) != 0 {
            n += 1;
        }
        core::slice::from_raw_parts(src, n)
    };
    let mut cps = Vec::with_capacity(slice.len());
    for &v in slice {
        if v < 0 {
            set_err(pErrorCode, U_INVALID_CHAR_FOUND);
            return ptr::null_mut();
        }
        cps.push(v as u32);
    }
    match utf32_to_utf16(&cps) {
        Ok(u16s) => {
            if !pDestLength.is_null() {
                *pDestLength = u16s.len() as i32;
            }
            let _ = write_uchars_terminated(dest, destCapacity, &u16s, pErrorCode);
            if *pErrorCode > U_ZERO_ERROR {
                ptr::null_mut()
            } else {
                dest
            }
        }
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn u_strToUTF32(
    dest: *mut UChar32,
    destCapacity: i32,
    pDestLength: *mut i32,
    src: *const UChar,
    srcLength: i32,
    pErrorCode: *mut UErrorCode,
) -> *mut UChar32 {
    if err_failed(pErrorCode) {
        return ptr::null_mut();
    }
    if (src.is_null() && srcLength != 0) || destCapacity < 0 || (destCapacity > 0 && dest.is_null())
    {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null_mut();
    }
    let units = read_uchar_slice(src, srcLength);
    match utf16_to_utf32(units) {
        Ok(cps) => {
            let out_len = cps.len() as i32;
            if !pDestLength.is_null() {
                *pDestLength = out_len;
            }
            if out_len > destCapacity {
                set_err(pErrorCode, U_BUFFER_OVERFLOW_ERROR);
                return ptr::null_mut();
            }
            if !dest.is_null() {
                for (i, &cp) in cps.iter().enumerate() {
                    *dest.add(i) = cp as UChar32;
                }
                if out_len < destCapacity {
                    *dest.add(cps.len()) = 0;
                } else if out_len == destCapacity {
                    set_err(pErrorCode, U_STRING_NOT_TERMINATED_WARNING);
                }
            }
            dest
        }
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn u_strToLower(
    dest: *mut UChar,
    destCapacity: i32,
    src: *const UChar,
    srcLength: i32,
    _locale: *const c_char,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    if err_failed(pErrorCode) {
        return 0;
    }
    let units = read_uchar_slice(src, srcLength);
    let cps = match utf16_to_utf32(units) {
        Ok(v) => v,
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            return 0;
        }
    };
    let mut mapped = Vec::with_capacity(cps.len());
    for cp in cps {
        if let Some(ch) = char::from_u32(cp) {
            for lc in ch.to_lowercase() {
                mapped.push(lc as u32);
            }
        } else {
            mapped.push(cp);
        }
    }
    let u16s = utf32_to_utf16(&mapped).unwrap_or_default();
    write_uchars_terminated(dest, destCapacity, &u16s, pErrorCode)
}

#[no_mangle]
pub unsafe extern "C" fn u_strToUpper(
    dest: *mut UChar,
    destCapacity: i32,
    src: *const UChar,
    srcLength: i32,
    _locale: *const c_char,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    if err_failed(pErrorCode) {
        return 0;
    }
    let units = read_uchar_slice(src, srcLength);
    let cps = match utf16_to_utf32(units) {
        Ok(v) => v,
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            return 0;
        }
    };
    let mut mapped = Vec::with_capacity(cps.len());
    for cp in cps {
        if let Some(ch) = char::from_u32(cp) {
            for uc in ch.to_uppercase() {
                mapped.push(uc as u32);
            }
        } else {
            mapped.push(cp);
        }
    }
    let u16s = utf32_to_utf16(&mapped).unwrap_or_default();
    write_uchars_terminated(dest, destCapacity, &u16s, pErrorCode)
}

#[no_mangle]
pub unsafe extern "C" fn u_strFoldCase(
    dest: *mut UChar,
    destCapacity: i32,
    src: *const UChar,
    srcLength: i32,
    _options: u32,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    if err_failed(pErrorCode) {
        return 0;
    }
    let units = read_uchar_slice(src, srcLength);
    let cps = match utf16_to_utf32(units) {
        Ok(v) => v,
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            return 0;
        }
    };
    let mut mapped = Vec::with_capacity(cps.len());
    for cp in cps {
        fold_case_expand(cp, &mut mapped);
    }
    let u16s = utf32_to_utf16(&mapped).unwrap_or_default();
    write_uchars_terminated(dest, destCapacity, &u16s, pErrorCode)
}

// ============================================================================
// `unorm2.h`: NFC / NFD / NFKC / NFKD Normalization
// ============================================================================

#[repr(C)]
pub struct UNormalizer2 {
    form: NormForm,
    owned: bool,
}

static NFC_SINGLETON: UNormalizer2 = UNormalizer2 {
    form: NormForm::Nfc,
    owned: false,
};
static NFD_SINGLETON: UNormalizer2 = UNormalizer2 {
    form: NormForm::Nfd,
    owned: false,
};
static NFKC_SINGLETON: UNormalizer2 = UNormalizer2 {
    form: NormForm::Nfkc,
    owned: false,
};
static NFKD_SINGLETON: UNormalizer2 = UNormalizer2 {
    form: NormForm::Nfkd,
    owned: false,
};

#[no_mangle]
pub extern "C" fn unorm2_getNFCInstance(pErrorCode: *mut UErrorCode) -> *const UNormalizer2 {
    if err_failed(pErrorCode) {
        return ptr::null();
    }
    &NFC_SINGLETON
}

#[no_mangle]
pub extern "C" fn unorm2_getNFDInstance(pErrorCode: *mut UErrorCode) -> *const UNormalizer2 {
    if err_failed(pErrorCode) {
        return ptr::null();
    }
    &NFD_SINGLETON
}

#[no_mangle]
pub extern "C" fn unorm2_getNFKCInstance(pErrorCode: *mut UErrorCode) -> *const UNormalizer2 {
    if err_failed(pErrorCode) {
        return ptr::null();
    }
    &NFKC_SINGLETON
}

#[no_mangle]
pub extern "C" fn unorm2_getNFKDInstance(pErrorCode: *mut UErrorCode) -> *const UNormalizer2 {
    if err_failed(pErrorCode) {
        return ptr::null();
    }
    &NFKD_SINGLETON
}

#[no_mangle]
pub unsafe extern "C" fn unorm2_getInstance(
    _packageName: *const c_char,
    name: *const c_char,
    mode: i32,
    pErrorCode: *mut UErrorCode,
) -> *const UNormalizer2 {
    if err_failed(pErrorCode) {
        return ptr::null();
    }
    if name.is_null() {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null();
    }
    let name_bytes = read_char_slice(name, -1);
    let is_compat = name_bytes.eq_ignore_ascii_case(b"nfkc")
        || name_bytes.eq_ignore_ascii_case(b"nfkc_cf");
    let is_nfc = name_bytes.eq_ignore_ascii_case(b"nfc");
    if !is_compat && !is_nfc {
        set_err(pErrorCode, U_MISSING_RESOURCE_ERROR);
        return ptr::null();
    }
    let compose = mode == 0 || mode == 3;
    match (is_compat, compose) {
        (false, true) => &NFC_SINGLETON,
        (false, false) => &NFD_SINGLETON,
        (true, true) => &NFKC_SINGLETON,
        (true, false) => &NFKD_SINGLETON,
    }
}

#[no_mangle]
pub unsafe extern "C" fn unorm2_close(norm2: *mut UNormalizer2) {
    if !norm2.is_null() && (*norm2).owned {
        drop(Box::from_raw(norm2));
    }
}

#[no_mangle]
pub unsafe extern "C" fn unorm2_normalize(
    norm2: *const UNormalizer2,
    src: *const UChar,
    length: i32,
    dest: *mut UChar,
    capacity: i32,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    if err_failed(pErrorCode) {
        return 0;
    }
    if norm2.is_null() || (src.is_null() && length != 0) {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return 0;
    }
    let units = read_uchar_slice(src, length);
    match normalize_utf16(units, (*norm2).form) {
        Ok(out) => write_uchars_terminated(dest, capacity, &out, pErrorCode),
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn unorm2_isNormalized(
    norm2: *const UNormalizer2,
    s: *const UChar,
    length: i32,
    pErrorCode: *mut UErrorCode,
) -> UBool {
    if err_failed(pErrorCode) {
        return 0;
    }
    if norm2.is_null() || (s.is_null() && length != 0) {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return 0;
    }
    let units = read_uchar_slice(s, length);
    match normalize_utf16(units, (*norm2).form) {
        Ok(out) => UBool::from(out.as_slice() == units),
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn unorm2_quickCheck(
    norm2: *const UNormalizer2,
    s: *const UChar,
    length: i32,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    i32::from(unorm2_isNormalized(norm2, s, length, pErrorCode) != 0)
}

#[no_mangle]
pub unsafe extern "C" fn unorm2_composePair(
    norm2: *const UNormalizer2,
    a: UChar32,
    b: UChar32,
) -> UChar32 {
    if norm2.is_null() || a < 0 || b < 0 {
        return -1;
    }
    if matches!((*norm2).form, NormForm::Nfd | NormForm::Nfkd) {
        return -1;
    }
    compose_pair(a as u32, b as u32).map_or(-1, |cp| cp as UChar32)
}

#[no_mangle]
pub extern "C" fn unorm2_getCombiningClass(_norm2: *const UNormalizer2, c: UChar32) -> u8 {
    u_getCombiningClass(c)
}

// ============================================================================
// `ubidi.h`: UAX #9 Bidirectional Algorithm
// ============================================================================

pub struct UBiDi {
    para: BidiParagraph,
}

#[no_mangle]
pub extern "C" fn ubidi_open() -> *mut UBiDi {
    Box::into_raw(Box::new(UBiDi {
        para: BidiParagraph::new(),
    }))
}

#[no_mangle]
pub extern "C" fn ubidi_openSized(
    maxLength: i32,
    maxRunCount: i32,
    pErrorCode: *mut UErrorCode,
) -> *mut UBiDi {
    if err_failed(pErrorCode) {
        return ptr::null_mut();
    }
    if maxLength < 0 || maxRunCount < 0 {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null_mut();
    }
    ubidi_open()
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_close(pBiDi: *mut UBiDi) {
    if !pBiDi.is_null() {
        drop(Box::from_raw(pBiDi));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_setPara(
    pBiDi: *mut UBiDi,
    text: *const UChar,
    length: i32,
    paraLevel: UBiDiLevel,
    _embeddingLevels: *mut UBiDiLevel,
    pErrorCode: *mut UErrorCode,
) {
    if err_failed(pErrorCode) {
        return;
    }
    if pBiDi.is_null() || (text.is_null() && length != 0) {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return;
    }
    if paraLevel > unicode_core::UBIDI_MAX_EXPLICIT_LEVEL
        && paraLevel != unicode_core::UBIDI_DEFAULT_LTR
        && paraLevel != unicode_core::UBIDI_DEFAULT_RTL
    {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return;
    }
    let units = read_uchar_slice(text, length);
    (*pBiDi).para.set_para(units, paraLevel);
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getDirection(pBiDi: *const UBiDi) -> i32 {
    if pBiDi.is_null() {
        return BidiDir::Ltr as i32;
    }
    (*pBiDi).para.direction() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getParaLevel(pBiDi: *const UBiDi) -> UBiDiLevel {
    if pBiDi.is_null() {
        return 0;
    }
    (*pBiDi).para.para_level
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getLength(pBiDi: *const UBiDi) -> i32 {
    if pBiDi.is_null() {
        return 0;
    }
    (*pBiDi).para.text.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getProcessedLength(pBiDi: *const UBiDi) -> i32 {
    ubidi_getLength(pBiDi)
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getResultLength(pBiDi: *const UBiDi) -> i32 {
    ubidi_getLength(pBiDi)
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getLevelAt(pBiDi: *const UBiDi, charIndex: i32) -> UBiDiLevel {
    if pBiDi.is_null() || charIndex < 0 {
        return 0;
    }
    let bidi = &*pBiDi;
    bidi.para
        .levels
        .get(charIndex as usize)
        .copied()
        .unwrap_or(bidi.para.para_level)
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getLevels(
    pBiDi: *mut UBiDi,
    pErrorCode: *mut UErrorCode,
) -> *const UBiDiLevel {
    if err_failed(pErrorCode) || pBiDi.is_null() {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null();
    }
    (*pBiDi).para.levels.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getLogicalRun(
    pBiDi: *const UBiDi,
    logicalPosition: i32,
    pLogicalLimit: *mut i32,
    pLevel: *mut UBiDiLevel,
) {
    if pBiDi.is_null() || logicalPosition < 0 {
        return;
    }
    let (limit, lvl) = (*pBiDi).para.logical_run(logicalPosition as usize);
    if !pLogicalLimit.is_null() {
        *pLogicalLimit = limit as i32;
    }
    if !pLevel.is_null() {
        *pLevel = lvl;
    }
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_countRuns(pBiDi: *mut UBiDi, pErrorCode: *mut UErrorCode) -> i32 {
    if err_failed(pErrorCode) {
        return -1;
    }
    if pBiDi.is_null() {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return -1;
    }
    (*pBiDi).para.visual_runs.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_getVisualRun(
    pBiDi: *mut UBiDi,
    runIndex: i32,
    pLogicalStart: *mut i32,
    pLength: *mut i32,
) -> i32 {
    if pBiDi.is_null() || runIndex < 0 {
        return BidiDir::Ltr as i32;
    }
    let bidi = &*pBiDi;
    let Some(run) = bidi.para.visual_runs.get(runIndex as usize) else {
        return BidiDir::Ltr as i32;
    };
    if !pLogicalStart.is_null() {
        *pLogicalStart = run.logical_start as i32;
    }
    if !pLength.is_null() {
        *pLength = run.length as i32;
    }
    if (run.level & 1) == 0 {
        BidiDir::Ltr as i32
    } else {
        BidiDir::Rtl as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_reorderVisual(
    levels: *const UBiDiLevel,
    length: i32,
    indexMap: *mut i32,
) {
    if levels.is_null() || indexMap.is_null() || length <= 0 {
        return;
    }
    let lvls = core::slice::from_raw_parts(levels, length as usize);
    let map = reorder_visual_indices(lvls);
    for (i, &idx) in map.iter().enumerate() {
        *indexMap.add(i) = idx as i32;
    }
}

#[no_mangle]
pub unsafe extern "C" fn ubidi_writeReordered(
    pBiDi: *mut UBiDi,
    dest: *mut UChar,
    destSize: i32,
    options: u16,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    if err_failed(pErrorCode) {
        return 0;
    }
    if pBiDi.is_null() {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return 0;
    }
    let out = (*pBiDi).para.write_reordered(options);
    write_uchars_terminated(dest, destSize, &out, pErrorCode)
}

// ============================================================================
// `ubrk.h`: Break Iteration
// ============================================================================

pub struct UBreakIterator {
    kind: BreakKind,
    bounds: Vec<Boundary>,
    pos_idx: usize,
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_open(
    btype: i32,
    _locale: *const c_char,
    text: *const UChar,
    textLength: i32,
    status: *mut UErrorCode,
) -> *mut UBreakIterator {
    if err_failed(status) {
        return ptr::null_mut();
    }
    let kind = match btype {
        0 => BreakKind::Character,
        1 => BreakKind::Word,
        2 => BreakKind::Line,
        3 => BreakKind::Sentence,
        _ => {
            set_err(status, U_ILLEGAL_ARGUMENT_ERROR);
            return ptr::null_mut();
        }
    };
    let units = read_uchar_slice(text, textLength);
    let bounds = compute_breaks(units, kind);
    Box::into_raw(Box::new(UBreakIterator {
        kind,
        bounds,
        pos_idx: 0,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_close(bi: *mut UBreakIterator) {
    if !bi.is_null() {
        drop(Box::from_raw(bi));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_setText(
    bi: *mut UBreakIterator,
    text: *const UChar,
    textLength: i32,
    status: *mut UErrorCode,
) {
    if err_failed(status) {
        return;
    }
    if bi.is_null() || (text.is_null() && textLength != 0) {
        set_err(status, U_ILLEGAL_ARGUMENT_ERROR);
        return;
    }
    let units = read_uchar_slice(text, textLength);
    (*bi).bounds = compute_breaks(units, (*bi).kind);
    (*bi).pos_idx = 0;
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_first(bi: *mut UBreakIterator) -> i32 {
    if bi.is_null() {
        return -1;
    }
    (*bi).pos_idx = 0;
    (*bi).bounds.first().map_or(0, |b| b.offset as i32)
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_last(bi: *mut UBreakIterator) -> i32 {
    if bi.is_null() {
        return 0;
    }
    let b = &mut *bi;
    if b.bounds.is_empty() {
        return 0;
    }
    b.pos_idx = b.bounds.len() - 1;
    b.bounds[b.pos_idx].offset as i32
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_next(bi: *mut UBreakIterator) -> i32 {
    if bi.is_null() {
        return -1;
    }
    let b = &mut *bi;
    if b.pos_idx + 1 >= b.bounds.len() {
        return -1; // UBRK_DONE
    }
    b.pos_idx += 1;
    b.bounds[b.pos_idx].offset as i32
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_previous(bi: *mut UBreakIterator) -> i32 {
    if bi.is_null() {
        return -1;
    }
    let b = &mut *bi;
    if b.pos_idx == 0 {
        return -1;
    }
    b.pos_idx -= 1;
    b.bounds[b.pos_idx].offset as i32
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_current(bi: *const UBreakIterator) -> i32 {
    if bi.is_null() {
        return -1;
    }
    let b = &*bi;
    b.bounds.get(b.pos_idx).map_or(0, |x| x.offset as i32)
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_following(bi: *mut UBreakIterator, offset: i32) -> i32 {
    if bi.is_null() {
        return -1;
    }
    for (i, b) in (*bi).bounds.iter().enumerate() {
        if (b.offset as i32) > offset {
            (*bi).pos_idx = i;
            return b.offset as i32;
        }
    }
    (*bi).pos_idx = (*bi).bounds.len().saturating_sub(1);
    -1
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_preceding(bi: *mut UBreakIterator, offset: i32) -> i32 {
    if bi.is_null() {
        return -1;
    }
    for (i, b) in (*bi).bounds.iter().enumerate().rev() {
        if (b.offset as i32) < offset {
            (*bi).pos_idx = i;
            return b.offset as i32;
        }
    }
    (*bi).pos_idx = 0;
    -1
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_isBoundary(bi: *mut UBreakIterator, offset: i32) -> UBool {
    if bi.is_null() || offset < 0 {
        return 0;
    }
    for (i, b) in (*bi).bounds.iter().enumerate() {
        if b.offset as i32 == offset {
            (*bi).pos_idx = i;
            return 1;
        }
        if (b.offset as i32) > offset {
            (*bi).pos_idx = i;
            return 0;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn ubrk_getRuleStatus(bi: *mut UBreakIterator) -> i32 {
    if bi.is_null() {
        return 0;
    }
    let b = &*bi;
    b.bounds.get(b.pos_idx).map_or(0, |x| x.status)
}

// ============================================================================
// `ucnv.h`: Charset Conversion
// ============================================================================

pub struct UConverter {
    kind: CharsetKind,
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_open(
    converterName: *const c_char,
    err: *mut UErrorCode,
) -> *mut UConverter {
    if err_failed(err) {
        return ptr::null_mut();
    }
    let name_str = if converterName.is_null() {
        "UTF-8"
    } else {
        core::str::from_utf8(read_char_slice(converterName, -1)).unwrap_or("?")
    };
    let Some(kind) = CharsetKind::from_name(name_str) else {
        set_err(err, U_INVALID_TABLE_FILE);
        return ptr::null_mut();
    };
    Box::into_raw(Box::new(UConverter { kind }))
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_close(converter: *mut UConverter) {
    if !converter.is_null() {
        drop(Box::from_raw(converter));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_getName(
    converter: *const UConverter,
    err: *mut UErrorCode,
) -> *const c_char {
    if err_failed(err) || converter.is_null() {
        set_err(err, U_ILLEGAL_ARGUMENT_ERROR);
        return ptr::null();
    }
    (*converter).kind.canonical_cstr().as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn ucnv_reset(_converter: *mut UConverter) {}

#[no_mangle]
pub unsafe extern "C" fn ucnv_getMaxCharSize(converter: *const UConverter) -> i8 {
    if converter.is_null() {
        return 0;
    }
    (*converter).kind.min_max_char_size().1
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_getMinCharSize(converter: *const UConverter) -> i8 {
    if converter.is_null() {
        return 0;
    }
    (*converter).kind.min_max_char_size().0
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_toUChars(
    cnv: *mut UConverter,
    dest: *mut UChar,
    destCapacity: i32,
    src: *const c_char,
    srcLength: i32,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    if err_failed(pErrorCode) {
        return 0;
    }
    if cnv.is_null() || (src.is_null() && srcLength != 0) {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return 0;
    }
    let bytes = read_char_slice(src, srcLength);
    match (*cnv).kind.decode_to_utf16(bytes) {
        Ok(u16s) => write_uchars_terminated(dest, destCapacity, &u16s, pErrorCode),
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_fromUChars(
    cnv: *mut UConverter,
    dest: *mut c_char,
    destCapacity: i32,
    src: *const UChar,
    srcLength: i32,
    pErrorCode: *mut UErrorCode,
) -> i32 {
    if err_failed(pErrorCode) {
        return 0;
    }
    if cnv.is_null() || (src.is_null() && srcLength != 0) {
        set_err(pErrorCode, U_ILLEGAL_ARGUMENT_ERROR);
        return 0;
    }
    let units = read_uchar_slice(src, srcLength);
    match (*cnv).kind.encode_from_utf16(units) {
        Ok(bytes) => write_bytes_terminated(dest, destCapacity, &bytes, pErrorCode),
        Err(e) => {
            set_err(pErrorCode, map_codec_err(e));
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_toUnicode(
    converter: *mut UConverter,
    target: *mut *mut UChar,
    targetLimit: *const UChar,
    source: *mut *const c_char,
    sourceLimit: *const c_char,
    _offsets: *mut i32,
    _flush: UBool,
    err: *mut UErrorCode,
) {
    if err_failed(err) {
        return;
    }
    if converter.is_null() || target.is_null() || source.is_null() {
        set_err(err, U_ILLEGAL_ARGUMENT_ERROR);
        return;
    }
    let src_ptr = *source as *const u8;
    let src_len = (sourceLimit as usize).saturating_sub(src_ptr as usize);
    let dst_ptr = *target;
    let dst_cap = (targetLimit as usize).saturating_sub(dst_ptr as usize) / 2;
    let bytes = core::slice::from_raw_parts(src_ptr, src_len);
    match (*converter).kind.decode_to_utf16(bytes) {
        Ok(u16s) => {
            *source = sourceLimit;
            let copy_n = u16s.len().min(dst_cap);
            if copy_n > 0 {
                ptr::copy_nonoverlapping(u16s.as_ptr(), dst_ptr, copy_n);
                *target = dst_ptr.add(copy_n);
            }
            if u16s.len() > dst_cap {
                set_err(err, U_BUFFER_OVERFLOW_ERROR);
            }
        }
        Err(e) => set_err(err, map_codec_err(e)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ucnv_fromUnicode(
    converter: *mut UConverter,
    target: *mut *mut c_char,
    targetLimit: *const c_char,
    source: *mut *const UChar,
    sourceLimit: *const UChar,
    _offsets: *mut i32,
    _flush: UBool,
    err: *mut UErrorCode,
) {
    if err_failed(err) {
        return;
    }
    if converter.is_null() || target.is_null() || source.is_null() {
        set_err(err, U_ILLEGAL_ARGUMENT_ERROR);
        return;
    }
    let src_ptr = *source;
    let src_len = (sourceLimit as usize).saturating_sub(src_ptr as usize) / 2;
    let dst_ptr = *target as *mut u8;
    let dst_cap = (targetLimit as usize).saturating_sub(dst_ptr as usize);
    let units = core::slice::from_raw_parts(src_ptr, src_len);
    match (*converter).kind.encode_from_utf16(units) {
        Ok(bytes) => {
            *source = sourceLimit;
            let copy_n = bytes.len().min(dst_cap);
            if copy_n > 0 {
                ptr::copy_nonoverlapping(bytes.as_ptr(), dst_ptr, copy_n);
                *target = dst_ptr.add(copy_n) as *mut c_char;
            }
            if bytes.len() > dst_cap {
                set_err(err, U_BUFFER_OVERFLOW_ERROR);
            }
        }
        Err(e) => set_err(err, map_codec_err(e)),
    }
}

// ============================================================================
// `uloc.h`: Locale & BCP-47 Tag Parsing
// ============================================================================

static DEFAULT_LOCALE_CSTR: &[u8] = b"en_US_POSIX\0";

fn parse_locale_parts(raw: &str) -> (String, String, String) {
    let base = raw.split(&['@', '.'][..]).next().unwrap_or("");
    let mut parts = base.split(&['_', '-'][..]).filter(|p| !p.is_empty());
    let lang = parts
        .next()
        .unwrap_or("")
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .collect::<String>();
    let mut script = String::new();
    let mut country = String::new();
    for p in parts {
        if p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()) && script.is_empty() {
            let mut it = p.chars();
            if let Some(f) = it.next() {
                script.push(f.to_ascii_uppercase());
                for ch in it {
                    script.push(ch.to_ascii_lowercase());
                }
            }
        } else if ((p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
            || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit())))
            && country.is_empty()
        {
            country = p.chars().map(|c| c.to_ascii_uppercase()).collect();
        }
    }
    (lang, script, country)
}

#[no_mangle]
pub extern "C" fn uloc_getDefault() -> *const c_char {
    DEFAULT_LOCALE_CSTR.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn uloc_setDefault(_localeID: *const c_char, status: *mut UErrorCode) {
    if err_failed(status) {
        return;
    }
}

#[no_mangle]
pub unsafe extern "C" fn uloc_getLanguage(
    localeID: *const c_char,
    language: *mut c_char,
    languageCapacity: i32,
    err: *mut UErrorCode,
) -> i32 {
    if err_failed(err) {
        return 0;
    }
    let raw = if localeID.is_null() {
        "en_US"
    } else {
        core::str::from_utf8(read_char_slice(localeID, -1)).unwrap_or("en_US")
    };
    let (lang, _, _) = parse_locale_parts(raw);
    write_bytes_terminated(language, languageCapacity, lang.as_bytes(), err)
}

#[no_mangle]
pub unsafe extern "C" fn uloc_getScript(
    localeID: *const c_char,
    script: *mut c_char,
    scriptCapacity: i32,
    err: *mut UErrorCode,
) -> i32 {
    if err_failed(err) {
        return 0;
    }
    let raw = if localeID.is_null() {
        "en_US"
    } else {
        core::str::from_utf8(read_char_slice(localeID, -1)).unwrap_or("en_US")
    };
    let (_, scr, _) = parse_locale_parts(raw);
    write_bytes_terminated(script, scriptCapacity, scr.as_bytes(), err)
}

#[no_mangle]
pub unsafe extern "C" fn uloc_getCountry(
    localeID: *const c_char,
    country: *mut c_char,
    countryCapacity: i32,
    err: *mut UErrorCode,
) -> i32 {
    if err_failed(err) {
        return 0;
    }
    let raw = if localeID.is_null() {
        "en_US"
    } else {
        core::str::from_utf8(read_char_slice(localeID, -1)).unwrap_or("en_US")
    };
    let (_, _, ctry) = parse_locale_parts(raw);
    write_bytes_terminated(country, countryCapacity, ctry.as_bytes(), err)
}

#[no_mangle]
pub unsafe extern "C" fn uloc_canonicalize(
    localeID: *const c_char,
    name: *mut c_char,
    nameCapacity: i32,
    err: *mut UErrorCode,
) -> i32 {
    if err_failed(err) {
        return 0;
    }
    let raw = if localeID.is_null() {
        "en_US"
    } else {
        core::str::from_utf8(read_char_slice(localeID, -1)).unwrap_or("en_US")
    };
    let (lang, scr, ctry) = parse_locale_parts(raw);
    let mut out = lang;
    if !scr.is_empty() {
        out.push('_');
        out.push_str(&scr);
    }
    if !ctry.is_empty() {
        out.push('_');
        out.push_str(&ctry);
    }
    write_bytes_terminated(name, nameCapacity, out.as_bytes(), err)
}

#[no_mangle]
pub unsafe extern "C" fn uloc_toLanguageTag(
    localeID: *const c_char,
    langtag: *mut c_char,
    langtagCapacity: i32,
    _strict: UBool,
    err: *mut UErrorCode,
) -> i32 {
    if err_failed(err) {
        return 0;
    }
    let raw = if localeID.is_null() {
        "en_US"
    } else {
        core::str::from_utf8(read_char_slice(localeID, -1)).unwrap_or("en_US")
    };
    let (lang, scr, ctry) = parse_locale_parts(raw);
    let mut out = if lang.is_empty() {
        String::from("und")
    } else {
        lang
    };
    if !scr.is_empty() {
        out.push('-');
        out.push_str(&scr);
    }
    if !ctry.is_empty() {
        out.push('-');
        out.push_str(&ctry);
    }
    write_bytes_terminated(langtag, langtagCapacity, out.as_bytes(), err)
}

#[no_mangle]
pub unsafe extern "C" fn uloc_forLanguageTag(
    langtag: *const c_char,
    localeID: *mut c_char,
    localeIDCapacity: i32,
    parsedLength: *mut i32,
    err: *mut UErrorCode,
) -> i32 {
    if err_failed(err) {
        return 0;
    }
    if langtag.is_null() {
        set_err(err, U_ILLEGAL_ARGUMENT_ERROR);
        return 0;
    }
    let bytes = read_char_slice(langtag, -1);
    if !parsedLength.is_null() {
        *parsedLength = bytes.len() as i32;
    }
    uloc_canonicalize(langtag, localeID, localeIDCapacity, err)
}
