//! UTF-8 / UTF-32 / UTF-16 wide-character and multibyte C11/POSIX library (`<wchar.h>`, `<wctype.h>`, `<uchar.h>`,
//! `<stdlib.h>` multibyte helpers) in `#![no_std]` Rust (650-DEV-0006).

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int, c_long, c_longlong, c_uint, c_ulong, c_ulonglong, VaList};
use core::ptr;
use crate::errno_c::{set_errno, EILSEQ, EINVAL, ERANGE};

pub const WEOF: u32 = 0xFFFF_FFFF;
pub const ERR_SEQ: usize = usize::MAX; // (size_t)-1
pub const INCOMPLETE_SEQ: usize = usize::MAX - 1; // (size_t)-2
pub const STORED_SURROGATE: usize = usize::MAX - 2; // (size_t)-3

const STATE_UTF16_TRAIL: u32 = 0x8000_0000;
const STATE_UTF16_LEAD: u32 = 0x4000_0000;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct MbState {
    pub count: u32,
    pub value: u32,
}

struct GlobalMbState(UnsafeCell<MbState>);
unsafe impl Sync for GlobalMbState {}

static MBRTOWC_STATE: GlobalMbState = GlobalMbState(UnsafeCell::new(MbState { count: 0, value: 0 }));
static WCRTOMB_STATE: GlobalMbState = GlobalMbState(UnsafeCell::new(MbState { count: 0, value: 0 }));
static MBRTOC16_STATE: GlobalMbState = GlobalMbState(UnsafeCell::new(MbState { count: 0, value: 0 }));
static C16RTOMB_STATE: GlobalMbState = GlobalMbState(UnsafeCell::new(MbState { count: 0, value: 0 }));
static MBRTOC32_STATE: GlobalMbState = GlobalMbState(UnsafeCell::new(MbState { count: 0, value: 0 }));
static C32RTOMB_STATE: GlobalMbState = GlobalMbState(UnsafeCell::new(MbState { count: 0, value: 0 }));

#[inline]
fn min_codepoint_for_len(seq_len: u32) -> u32 {
    match seq_len {
        1 => 0,
        2 => 0x80,
        3 => 0x800,
        4 => 0x1_0000,
        _ => u32::MAX,
    }
}

/// Pure safe Rust streaming UTF-8 -> UTF-32 decoder matching C11 `mbrtowc`.
pub fn utf8_mbrtowc_step(input: &[u8], state: &mut MbState) -> Result<(Option<u32>, usize), ()> {
    if (state.count & (STATE_UTF16_TRAIL | STATE_UTF16_LEAD)) != 0 || (state.count & 0xFF) > 3 {
        return Err(());
    }
    if input.is_empty() {
        return Ok((None, INCOMPLETE_SEQ));
    }

    let mut idx = 0usize;
    let (mut rem, seq_len, mut acc) = if state.count == 0 {
        let b0 = input[0];
        idx = 1;
        if b0 < 0x80 {
            *state = MbState::default();
            let cp = u32::from(b0);
            return Ok((Some(cp), if cp == 0 { 0 } else { 1 }));
        } else if (0xC2..=0xDF).contains(&b0) {
            (1u32, 2u32, u32::from(b0 & 0x1F))
        } else if (0xE0..=0xEF).contains(&b0) {
            (2u32, 3u32, u32::from(b0 & 0x0F))
        } else if (0xF0..=0xF4).contains(&b0) {
            (3u32, 4u32, u32::from(b0 & 0x07))
        } else {
            return Err(());
        }
    } else {
        let rem = state.count & 0xFF;
        let seq_len = (state.count >> 8) & 0xFF;
        if !(2..=4).contains(&seq_len) || rem >= seq_len {
            return Err(());
        }
        (rem, seq_len, state.value)
    };

    while rem > 0 && idx < input.len() {
        let b = input[idx];
        if (b & 0xC0) != 0x80 {
            return Err(());
        }
        acc = (acc << 6) | u32::from(b & 0x3F);
        rem -= 1;
        idx += 1;

        // Early rejection of overlong 3-byte/4-byte prefixes, UTF-16 surrogates, or > U+10FFFF after 2nd byte.
        let seen = seq_len - rem;
        if seen == 2 {
            if seq_len == 3 && (acc < 0x20 || (0x360..=0x37F).contains(&acc)) {
                return Err(());
            }
            if seq_len == 4 && !(0x10..=0x4F).contains(&acc) {
                return Err(());
            }
        }
    }

    if rem > 0 {
        state.count = (seq_len << 8) | rem;
        state.value = acc;
        return Ok((None, INCOMPLETE_SEQ));
    }

    if acc < min_codepoint_for_len(seq_len) || (0xD800..=0xDFFF).contains(&acc) || acc > 0x10_FFFF {
        return Err(());
    }
    *state = MbState::default();
    Ok((Some(acc), if acc == 0 { 0 } else { idx }))
}

/// Pure safe Rust UTF-32 -> UTF-8 encoder (`1..=4` bytes).
pub fn utf32_to_utf8(cp: u32, out: &mut [u8; 4]) -> Result<usize, ()> {
    if (0xD800..=0xDFFF).contains(&cp) || cp > 0x10_FFFF {
        return Err(());
    }
    if cp < 0x80 {
        out[0] = cp as u8;
        Ok(1)
    } else if cp < 0x800 {
        out[0] = 0xC0 | ((cp >> 6) as u8);
        out[1] = 0x80 | ((cp & 0x3F) as u8);
        Ok(2)
    } else if cp < 0x1_0000 {
        out[0] = 0xE0 | ((cp >> 12) as u8);
        out[1] = 0x80 | (((cp >> 6) & 0x3F) as u8);
        out[2] = 0x80 | ((cp & 0x3F) as u8);
        Ok(3)
    } else {
        out[0] = 0xF0 | ((cp >> 18) as u8);
        out[1] = 0x80 | (((cp >> 12) & 0x3F) as u8);
        out[2] = 0x80 | (((cp >> 6) & 0x3F) as u8);
        out[3] = 0x80 | ((cp & 0x3F) as u8);
        Ok(4)
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn __ctype_get_mb_cur_max() -> usize {
    4
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbsinit(ps: *const MbState) -> c_int {
    if ps.is_null() || ((*ps).count == 0 && (*ps).value == 0) {
        1
    } else {
        0
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbrtowc(pwc: *mut u32, s: *const c_char, n: usize, ps: *mut MbState) -> usize {
    let state = if ps.is_null() { &mut *MBRTOWC_STATE.0.get() } else { &mut *ps };
    if s.is_null() {
        let empty = [0u8; 1];
        return match utf8_mbrtowc_step(&empty, state) {
            Ok((_, rc)) => rc,
            Err(()) => {
                set_errno(EILSEQ);
                ERR_SEQ
            }
        };
    }
    let slice = core::slice::from_raw_parts(s as *const u8, n);
    match utf8_mbrtowc_step(slice, state) {
        Ok((Some(cp), rc)) => {
            if !pwc.is_null() {
                *pwc = cp;
            }
            rc
        }
        Ok((None, rc)) => rc,
        Err(()) => {
            set_errno(EILSEQ);
            ERR_SEQ
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbrlen(s: *const c_char, n: usize, ps: *mut MbState) -> usize {
    mbrtowc(ptr::null_mut(), s, n, ps)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcrtomb(s: *mut c_char, wc: u32, ps: *mut MbState) -> usize {
    let state = if ps.is_null() { &mut *WCRTOMB_STATE.0.get() } else { &mut *ps };
    if (state.count & (STATE_UTF16_TRAIL | STATE_UTF16_LEAD)) != 0 || state.count != 0 {
        *state = MbState::default();
    }
    if s.is_null() {
        *state = MbState::default();
        return 1;
    }
    let mut buf = [0u8; 4];
    match utf32_to_utf8(wc, &mut buf) {
        Ok(len) => {
            ptr::copy_nonoverlapping(buf.as_ptr() as *const c_char, s, len);
            len
        }
        Err(()) => {
            set_errno(EILSEQ);
            ERR_SEQ
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbsnrtowcs(
    dst: *mut u32,
    src: *mut *const c_char,
    nms: usize,
    len: usize,
    ps: *mut MbState,
) -> usize {
    if src.is_null() || (*src).is_null() {
        set_errno(EINVAL);
        return ERR_SEQ;
    }
    let state = if ps.is_null() { &mut *MBRTOWC_STATE.0.get() } else { &mut *ps };
    let mut cur = *src as *const u8;
    let mut rem_bytes = nms;
    let mut count = 0usize;

    while dst.is_null() || count < len {
        if rem_bytes == 0 {
            if !dst.is_null() {
                *src = cur as *const c_char;
            }
            return count;
        }
        // Bound per-character lookahead to 4 UTF-8 bytes without scanning past NUL.
        let max_look = rem_bytes.min(4);
        let mut chunk_len = 0usize;
        while chunk_len < max_look {
            let b = *cur.add(chunk_len);
            chunk_len += 1;
            if b == 0 {
                break;
            }
        }
        let slice = core::slice::from_raw_parts(cur, chunk_len);
        match utf8_mbrtowc_step(slice, state) {
            Ok((Some(0), _)) => {
                if !dst.is_null() {
                    *dst.add(count) = 0;
                    *src = ptr::null();
                }
                return count;
            }
            Ok((Some(cp), used)) => {
                if !dst.is_null() {
                    *dst.add(count) = cp;
                }
                cur = cur.add(used);
                rem_bytes -= used;
                count += 1;
            }
            Ok((None, INCOMPLETE_SEQ)) => {
                if !dst.is_null() {
                    *src = cur.add(chunk_len) as *const c_char;
                }
                return count;
            }
            _ => {
                if !dst.is_null() {
                    *src = cur as *const c_char;
                }
                set_errno(EILSEQ);
                return ERR_SEQ;
            }
        }
    }

    if !dst.is_null() {
        *src = cur as *const c_char;
    }
    count
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbsrtowcs(dst: *mut u32, src: *mut *const c_char, len: usize, ps: *mut MbState) -> usize {
    mbsnrtowcs(dst, src, usize::MAX / 2, len, ps)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsnrtombs(
    dst: *mut c_char,
    src: *mut *const u32,
    nwc: usize,
    len: usize,
    ps: *mut MbState,
) -> usize {
    if src.is_null() || (*src).is_null() {
        set_errno(EINVAL);
        return ERR_SEQ;
    }
    let _ = ps;
    let mut cur = *src;
    let mut wc_seen = 0usize;
    let mut written = 0usize;
    let mut tmp = [0u8; 4];

    while wc_seen < nwc {
        let wc = *cur;
        let Ok(enc_len) = utf32_to_utf8(wc, &mut tmp) else {
            if !dst.is_null() {
                *src = cur;
            }
            set_errno(EILSEQ);
            return ERR_SEQ;
        };
        if wc == 0 {
            if !dst.is_null() {
                if written + 1 > len {
                    *src = cur;
                    return written;
                }
                *dst.add(written) = 0;
                *src = ptr::null();
            }
            return written;
        }
        if !dst.is_null() {
            if written + enc_len > len {
                *src = cur;
                return written;
            }
            ptr::copy_nonoverlapping(tmp.as_ptr() as *const c_char, dst.add(written), enc_len);
        }
        written += enc_len;
        cur = cur.add(1);
        wc_seen += 1;
    }

    if !dst.is_null() {
        *src = cur;
    }
    written
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsrtombs(dst: *mut c_char, src: *mut *const u32, len: usize, ps: *mut MbState) -> usize {
    wcsnrtombs(dst, src, usize::MAX / 2, len, ps)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mblen(s: *const c_char, n: usize) -> c_int {
    if s.is_null() {
        return 0;
    }
    let mut st = MbState::default();
    match mbrtowc(ptr::null_mut(), s, n, &mut st) {
        ERR_SEQ | INCOMPLETE_SEQ => -1,
        k => k as c_int,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbtowc(pwc: *mut u32, s: *const c_char, n: usize) -> c_int {
    if s.is_null() {
        return 0;
    }
    let mut st = MbState::default();
    match mbrtowc(pwc, s, n, &mut st) {
        ERR_SEQ | INCOMPLETE_SEQ => -1,
        k => k as c_int,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wctomb(s: *mut c_char, wc: u32) -> c_int {
    if s.is_null() {
        return 0;
    }
    let mut st = MbState::default();
    match wcrtomb(s, wc, &mut st) {
        ERR_SEQ => -1,
        k => k as c_int,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbstowcs(pwcs: *mut u32, s: *const c_char, n: usize) -> usize {
    let mut p = s;
    let mut st = MbState::default();
    mbsrtowcs(pwcs, &mut p, n, &mut st)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstombs(s: *mut c_char, pwcs: *const u32, n: usize) -> usize {
    let mut p = pwcs;
    let mut st = MbState::default();
    wcsrtombs(s, &mut p, n, &mut st)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn btowc(c: c_int) -> u32 {
    if (0..=0x7F).contains(&c) {
        c as u32
    } else {
        WEOF
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn wctob(c: u32) -> c_int {
    if c <= 0x7F {
        c as c_int
    } else {
        -1
    }
}

/// `<uchar.h>` `mbrtoc16` (UTF-8 -> UTF-16, emitting surrogate pairs for U+10000..=U+10FFFF).
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbrtoc16(pc16: *mut u16, s: *const c_char, n: usize, ps: *mut MbState) -> usize {
    let state = if ps.is_null() { &mut *MBRTOC16_STATE.0.get() } else { &mut *ps };
    if state.count == STATE_UTF16_TRAIL {
        let trail = state.value as u16;
        *state = MbState::default();
        if !pc16.is_null() {
            *pc16 = trail;
        }
        return STORED_SURROGATE;
    }
    if s.is_null() {
        *state = MbState::default();
        return 0;
    }
    let slice = core::slice::from_raw_parts(s as *const u8, n);
    match utf8_mbrtowc_step(slice, state) {
        Ok((Some(cp), used)) => {
            if cp <= 0xFFFF {
                if !pc16.is_null() {
                    *pc16 = cp as u16;
                }
                used
            } else {
                let u = cp - 0x1_0000;
                let hi = (0xD800 + (u >> 10)) as u16;
                let lo = (0xDC00 + (u & 0x3FF)) as u16;
                if !pc16.is_null() {
                    *pc16 = hi;
                }
                state.count = STATE_UTF16_TRAIL;
                state.value = u32::from(lo);
                used
            }
        }
        Ok((None, rc)) => rc,
        Err(()) => {
            set_errno(EILSEQ);
            ERR_SEQ
        }
    }
}

/// `<uchar.h>` `c16rtomb` (UTF-16 -> UTF-8, combining surrogate pairs via `mbstate_t`).
#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn c16rtomb(s: *mut c_char, c16: u16, ps: *mut MbState) -> usize {
    let state = if ps.is_null() { &mut *C16RTOMB_STATE.0.get() } else { &mut *ps };
    if s.is_null() {
        if state.count == STATE_UTF16_LEAD {
            *state = MbState::default();
            set_errno(EILSEQ);
            return ERR_SEQ;
        }
        *state = MbState::default();
        return 1;
    }

    let cp = if state.count == STATE_UTF16_LEAD {
        let hi = state.value;
        *state = MbState::default();
        if !(0xDC00..=0xDFFF).contains(&c16) {
            set_errno(EILSEQ);
            return ERR_SEQ;
        }
        0x1_0000 + (((hi - 0xD800) << 10) | u32::from(c16 - 0xDC00))
    } else if (0xD800..=0xDBFF).contains(&c16) {
        state.count = STATE_UTF16_LEAD;
        state.value = u32::from(c16);
        return 0;
    } else if (0xDC00..=0xDFFF).contains(&c16) {
        set_errno(EILSEQ);
        return ERR_SEQ;
    } else {
        u32::from(c16)
    };

    let mut buf = [0u8; 4];
    match utf32_to_utf8(cp, &mut buf) {
        Ok(len) => {
            ptr::copy_nonoverlapping(buf.as_ptr() as *const c_char, s, len);
            len
        }
        Err(()) => {
            set_errno(EILSEQ);
            ERR_SEQ
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mbrtoc32(pc32: *mut u32, s: *const c_char, n: usize, ps: *mut MbState) -> usize {
    let state = if ps.is_null() { &mut *MBRTOC32_STATE.0.get() } else { &mut *ps };
    mbrtowc(pc32, s, n, state)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn c32rtomb(s: *mut c_char, c32: u32, ps: *mut MbState) -> usize {
    let state = if ps.is_null() { &mut *C32RTOMB_STATE.0.get() } else { &mut *ps };
    wcrtomb(s, c32, state)
}

// --- Wide string & memory primitives ---

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcslen(s: *const u32) -> usize {
    let mut n = 0usize;
    while *s.add(n) != 0 {
        n += 1;
    }
    n
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsnlen(s: *const u32, maxlen: usize) -> usize {
    let mut n = 0usize;
    while n < maxlen && *s.add(n) != 0 {
        n += 1;
    }
    n
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcscpy(dst: *mut u32, src: *const u32) -> *mut u32 {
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

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsncpy(dst: *mut u32, src: *const u32, n: usize) -> *mut u32 {
    let mut i = 0usize;
    while i < n {
        let ch = *src.add(i);
        *dst.add(i) = ch;
        i += 1;
        if ch == 0 {
            while i < n {
                *dst.add(i) = 0;
                i += 1;
            }
            break;
        }
    }
    dst
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcscat(dst: *mut u32, src: *const u32) -> *mut u32 {
    let dlen = wcslen(dst);
    wcscpy(dst.add(dlen), src);
    dst
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsncat(dst: *mut u32, src: *const u32, n: usize) -> *mut u32 {
    let dlen = wcslen(dst);
    let mut i = 0usize;
    while i < n {
        let ch = *src.add(i);
        if ch == 0 {
            break;
        }
        *dst.add(dlen + i) = ch;
        i += 1;
    }
    *dst.add(dlen + i) = 0;
    dst
}

#[inline]
fn cmp_wchar(a: u32, b: u32) -> c_int {
    #[cfg(target_arch = "x86_64")]
    {
        let sa = a as i32;
        let sb = b as i32;
        c_int::from(sa > sb) - c_int::from(sa < sb)
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        c_int::from(a > b) - c_int::from(a < b)
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcscmp(s1: *const u32, s2: *const u32) -> c_int {
    let mut i = 0usize;
    loop {
        let a = *s1.add(i);
        let b = *s2.add(i);
        if a != b || a == 0 {
            return cmp_wchar(a, b);
        }
        i += 1;
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsncmp(s1: *const u32, s2: *const u32, n: usize) -> c_int {
    for i in 0..n {
        let a = *s1.add(i);
        let b = *s2.add(i);
        if a != b || a == 0 {
            return cmp_wchar(a, b);
        }
    }
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcschr(s: *const u32, c: u32) -> *mut u32 {
    let mut i = 0usize;
    loop {
        let ch = *s.add(i);
        if ch == c {
            return s.add(i) as *mut u32;
        }
        if ch == 0 {
            return ptr::null_mut();
        }
        i += 1;
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsrchr(s: *const u32, c: u32) -> *mut u32 {
    let mut last: *mut u32 = ptr::null_mut();
    let mut i = 0usize;
    loop {
        let ch = *s.add(i);
        if ch == c {
            last = s.add(i) as *mut u32;
        }
        if ch == 0 {
            return last;
        }
        i += 1;
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsstr(haystack: *const u32, needle: *const u32) -> *mut u32 {
    let nlen = wcslen(needle);
    if nlen == 0 {
        return haystack as *mut u32;
    }
    let hlen = wcslen(haystack);
    if nlen > hlen {
        return ptr::null_mut();
    }
    for i in 0..=(hlen - nlen) {
        let mut ok = true;
        for j in 0..nlen {
            if *haystack.add(i + j) != *needle.add(j) {
                ok = false;
                break;
            }
        }
        if ok {
            return haystack.add(i) as *mut u32;
        }
    }
    ptr::null_mut()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcsspn(wcs: *const u32, accept: *const u32) -> usize {
    let mut n = 0usize;
    while *wcs.add(n) != 0 && !wcschr(accept, *wcs.add(n)).is_null() {
        n += 1;
    }
    n
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcscspn(wcs: *const u32, reject: *const u32) -> usize {
    let mut n = 0usize;
    while *wcs.add(n) != 0 && wcschr(reject, *wcs.add(n)).is_null() {
        n += 1;
    }
    n
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcspbrk(wcs: *const u32, accept: *const u32) -> *mut u32 {
    let mut i = 0usize;
    while *wcs.add(i) != 0 {
        if !wcschr(accept, *wcs.add(i)).is_null() {
            return wcs.add(i) as *mut u32;
        }
        i += 1;
    }
    ptr::null_mut()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstok(mut wcs: *mut u32, delim: *const u32, ptr_save: *mut *mut u32) -> *mut u32 {
    if wcs.is_null() {
        wcs = *ptr_save;
    }
    if wcs.is_null() {
        return ptr::null_mut();
    }
    wcs = wcs.add(wcsspn(wcs, delim));
    if *wcs == 0 {
        *ptr_save = ptr::null_mut();
        return ptr::null_mut();
    }
    let token = wcs;
    let end = token.add(wcscspn(token, delim));
    if *end == 0 {
        *ptr_save = ptr::null_mut();
    } else {
        *end = 0;
        *ptr_save = end.add(1);
    }
    token
}

#[cfg(target_os = "none")]
#[no_mangle]
pub unsafe extern "C" fn wcsdup(s: *const u32) -> *mut u32 {
    let len = wcslen(s) + 1;
    let p = crate::stdlib_c::malloc(len * 4) as *mut u32;
    if !p.is_null() {
        ptr::copy_nonoverlapping(s, p, len);
    }
    p
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wmemcpy(dst: *mut u32, src: *const u32, n: usize) -> *mut u32 {
    ptr::copy_nonoverlapping(src, dst, n);
    dst
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wmemmove(dst: *mut u32, src: *const u32, n: usize) -> *mut u32 {
    ptr::copy(src, dst, n);
    dst
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wmemset(wcs: *mut u32, wc: u32, n: usize) -> *mut u32 {
    for i in 0..n {
        *wcs.add(i) = wc;
    }
    wcs
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wmemcmp(s1: *const u32, s2: *const u32, n: usize) -> c_int {
    for i in 0..n {
        let a = *s1.add(i);
        let b = *s2.add(i);
        if a != b {
            return cmp_wchar(a, b);
        }
    }
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wmemchr(s: *const u32, c: u32, n: usize) -> *mut u32 {
    for i in 0..n {
        if *s.add(i) == c {
            return s.add(i) as *mut u32;
        }
    }
    ptr::null_mut()
}

// --- <wctype.h> character classification & case mapping ---

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswspace(wc: u32) -> c_int {
    c_int::from(matches!(
        wc,
        0x09..=0x0D | 0x20 | 0x85 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000
    ))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswblank(wc: u32) -> c_int {
    c_int::from(wc == 0x09 || wc == 0x20)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswdigit(wc: u32) -> c_int {
    c_int::from((u32::from(b'0')..=u32::from(b'9')).contains(&wc))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswxdigit(wc: u32) -> c_int {
    c_int::from(
        (u32::from(b'0')..=u32::from(b'9')).contains(&wc)
            || (u32::from(b'a')..=u32::from(b'f')).contains(&wc)
            || (u32::from(b'A')..=u32::from(b'F')).contains(&wc),
    )
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswupper(wc: u32) -> c_int {
    c_int::from(
        (u32::from(b'A')..=u32::from(b'Z')).contains(&wc)
            || (0x00C0..=0x00D6).contains(&wc)
            || (0x00D8..=0x00DE).contains(&wc)
            || (0x0410..=0x042F).contains(&wc)
            || wc == 0x0401,
    )
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswlower(wc: u32) -> c_int {
    c_int::from(
        (u32::from(b'a')..=u32::from(b'z')).contains(&wc)
            || (0x00DF..=0x00F6).contains(&wc)
            || (0x00F8..=0x00FF).contains(&wc)
            || (0x0430..=0x044F).contains(&wc)
            || wc == 0x0451,
    )
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswalpha(wc: u32) -> c_int {
    c_int::from(
        iswupper(wc) != 0
            || iswlower(wc) != 0
            || (0x0100..=0x02AF).contains(&wc)
            || (0x0370..=0x052F).contains(&wc)
            || (0x4E00..=0x9FFF).contains(&wc),
    )
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswalnum(wc: u32) -> c_int {
    c_int::from(iswalpha(wc) != 0 || iswdigit(wc) != 0)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswcntrl(wc: u32) -> c_int {
    c_int::from(wc < 0x20 || (0x7F..=0x9F).contains(&wc))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswprint(wc: u32) -> c_int {
    c_int::from(
        wc <= 0x10_FFFF
            && !(0xD800..=0xDFFF).contains(&wc)
            && iswcntrl(wc) == 0,
    )
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswgraph(wc: u32) -> c_int {
    c_int::from(iswprint(wc) != 0 && iswspace(wc) == 0)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswpunct(wc: u32) -> c_int {
    c_int::from(iswgraph(wc) != 0 && iswalnum(wc) == 0)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn towlower(wc: u32) -> u32 {
    if (u32::from(b'A')..=u32::from(b'Z')).contains(&wc) {
        wc + 32
    } else if (0x00C0..=0x00D6).contains(&wc) || (0x00D8..=0x00DE).contains(&wc) {
        wc + 32
    } else if (0x0410..=0x042F).contains(&wc) {
        wc + 32
    } else if wc == 0x0401 {
        0x0451
    } else {
        wc
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn towupper(wc: u32) -> u32 {
    if (u32::from(b'a')..=u32::from(b'z')).contains(&wc) {
        wc - 32
    } else if (0x00E0..=0x00F6).contains(&wc) || (0x00F8..=0x00FE).contains(&wc) {
        wc - 32
    } else if (0x0430..=0x044F).contains(&wc) {
        wc - 32
    } else if wc == 0x0451 {
        0x0401
    } else {
        wc
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wctype(name: *const c_char) -> c_uint {
    if name.is_null() {
        return 0;
    }
    let mut len = 0usize;
    while *name.add(len) != 0 {
        len += 1;
    }
    match core::slice::from_raw_parts(name as *const u8, len) {
        b"alnum" => 1,
        b"alpha" => 2,
        b"blank" => 3,
        b"cntrl" => 4,
        b"digit" => 5,
        b"graph" => 6,
        b"lower" => 7,
        b"print" => 8,
        b"punct" => 9,
        b"space" => 10,
        b"upper" => 11,
        b"xdigit" => 12,
        _ => 0,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn iswctype(wc: u32, desc: c_uint) -> c_int {
    match desc {
        1 => iswalnum(wc),
        2 => iswalpha(wc),
        3 => iswblank(wc),
        4 => iswcntrl(wc),
        5 => iswdigit(wc),
        6 => iswgraph(wc),
        7 => iswlower(wc),
        8 => iswprint(wc),
        9 => iswpunct(wc),
        10 => iswspace(wc),
        11 => iswupper(wc),
        12 => iswxdigit(wc),
        _ => 0,
    }
}

// --- Wide number conversions (`wcstol`, `wcstoul`, `wcstod`, ...) ---

fn wdigit_val(wc: u32) -> Option<u32> {
    if (u32::from(b'0')..=u32::from(b'9')).contains(&wc) {
        Some(wc - u32::from(b'0'))
    } else if (u32::from(b'a')..=u32::from(b'z')).contains(&wc) {
        Some(10 + (wc - u32::from(b'a')))
    } else if (u32::from(b'A')..=u32::from(b'Z')).contains(&wc) {
        Some(10 + (wc - u32::from(b'A')))
    } else {
        None
    }
}

unsafe fn parse_wide_uint(nptr: *const u32, endptr: *mut *mut u32, mut base: c_int) -> (u64, bool, bool) {
    let mut p = nptr;
    while iswspace(*p) != 0 {
        p = p.add(1);
    }
    let mut neg = false;
    if *p == u32::from(b'-') {
        neg = true;
        p = p.add(1);
    } else if *p == u32::from(b'+') {
        p = p.add(1);
    }

    if (base == 0 || base == 16)
        && *p == u32::from(b'0')
        && (*p.add(1) == u32::from(b'x') || *p.add(1) == u32::from(b'X'))
        && wdigit_val(*p.add(2)).is_some_and(|d| d < 16)
    {
        base = 16;
        p = p.add(2);
    } else if base == 0 {
        base = if *p == u32::from(b'0') { 8 } else { 10 };
    }

    if !(2..=36).contains(&base) {
        set_errno(EINVAL);
        if !endptr.is_null() {
            *endptr = nptr as *mut u32;
        }
        return (0, false, false);
    }

    let ubase = base as u64;
    let mut acc = 0u64;
    let mut any = false;
    let mut overflow = false;

    while let Some(d) = wdigit_val(*p) {
        if d >= (base as u32) {
            break;
        }
        any = true;
        p = p.add(1);
        if !overflow {
            match acc.checked_mul(ubase).and_then(|v| v.checked_add(u64::from(d))) {
                Some(next) => acc = next,
                None => overflow = true,
            }
        }
    }

    if !endptr.is_null() {
        *endptr = (if any { p } else { nptr }) as *mut u32;
    }
    (acc, neg, overflow)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstoll(nptr: *const u32, endptr: *mut *mut u32, base: c_int) -> c_longlong {
    let (acc, neg, overflow) = parse_wide_uint(nptr, endptr, base);
    if overflow {
        set_errno(ERANGE);
        return if neg { c_longlong::MIN } else { c_longlong::MAX };
    }
    if neg {
        let lim = (i64::MAX as u64) + 1;
        if acc > lim {
            set_errno(ERANGE);
            c_longlong::MIN
        } else if acc == lim {
            c_longlong::MIN
        } else {
            -(acc as c_longlong)
        }
    } else if acc > (i64::MAX as u64) {
        set_errno(ERANGE);
        c_longlong::MAX
    } else {
        acc as c_longlong
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstol(nptr: *const u32, endptr: *mut *mut u32, base: c_int) -> c_long {
    wcstoll(nptr, endptr, base) as c_long
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstoull(nptr: *const u32, endptr: *mut *mut u32, base: c_int) -> c_ulonglong {
    let (acc, neg, overflow) = parse_wide_uint(nptr, endptr, base);
    if overflow {
        set_errno(ERANGE);
        return c_ulonglong::MAX;
    }
    if neg {
        (0u64.wrapping_sub(acc)) as c_ulonglong
    } else {
        acc as c_ulonglong
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstoul(nptr: *const u32, endptr: *mut *mut u32, base: c_int) -> c_ulong {
    wcstoull(nptr, endptr, base) as c_ulong
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstod(nptr: *const u32, endptr: *mut *mut u32) -> f64 {
    let mut start = nptr;
    while iswspace(*start) != 0 {
        start = start.add(1);
    }
    let mut ascii = String::new();
    let mut p = start;
    while *p != 0 && *p < 0x80 && !matches!(*p as u8, b' ' | b'\t' | b'\n' | b'\r') {
        ascii.push(*p as u8 as char);
        p = p.add(1);
    }
    // Parse standard decimal/scientific float cleanly in pure Rust.
    let bytes = ascii.as_bytes();
    let mut k = 0usize;
    if k < bytes.len() && (bytes[k] == b'+' || bytes[k] == b'-') {
        k += 1;
    }
    let mut digits = 0usize;
    while k < bytes.len() && bytes[k].is_ascii_digit() {
        k += 1;
        digits += 1;
    }
    if k < bytes.len() && bytes[k] == b'.' {
        k += 1;
        while k < bytes.len() && bytes[k].is_ascii_digit() {
            k += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        if !endptr.is_null() {
            *endptr = nptr as *mut u32;
        }
        return 0.0;
    }
    if k < bytes.len() && (bytes[k] == b'e' || bytes[k] == b'E') {
        let save_k = k;
        k += 1;
        if k < bytes.len() && (bytes[k] == b'+' || bytes[k] == b'-') {
            k += 1;
        }
        let mut edigits = 0usize;
        while k < bytes.len() && bytes[k].is_ascii_digit() {
            k += 1;
            edigits += 1;
        }
        if edigits == 0 {
            k = save_k;
        }
    }
    let slice_str = &ascii[..k];
    let val = slice_str.parse::<f64>().unwrap_or(0.0);
    if !endptr.is_null() {
        *endptr = start.add(k) as *mut u32;
    }
    val
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn wcstof(nptr: *const u32, endptr: *mut *mut u32) -> f32 {
    wcstod(nptr, endptr) as f32
}

// --- `swprintf` / `vswprintf` ---

fn push_padded_wchars(out: &mut Vec<u32>, content: &[u32], width: usize, left_align: bool, zero_pad: bool) {
    let pad_ch = if zero_pad && !left_align { u32::from(b'0') } else { u32::from(b' ') };
    let pad = width.saturating_sub(content.len());
    if !left_align {
        for _ in 0..pad {
            out.push(pad_ch);
        }
    }
    out.extend_from_slice(content);
    if left_align {
        for _ in 0..pad {
            out.push(u32::from(b' '));
        }
    }
}

fn format_uint_wchars(mut val: u64, base: u64, upper: bool) -> Vec<u32> {
    let mut rev = Vec::new();
    if val == 0 {
        rev.push(u32::from(b'0'));
        return rev;
    }
    while val > 0 {
        let d = (val % base) as u8;
        let ch = if d < 10 {
            b'0' + d
        } else if upper {
            b'A' + (d - 10)
        } else {
            b'a' + (d - 10)
        };
        rev.push(u32::from(ch));
        val /= base;
    }
    rev.reverse();
    rev
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn vswprintf(wcs: *mut u32, maxlen: usize, format: *const u32, mut ap: VaList<'_>) -> c_int {
    if wcs.is_null() || maxlen == 0 || format.is_null() {
        return -1;
    }
    let flen = wcslen(format);
    let fmt = core::slice::from_raw_parts(format, flen);
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < fmt.len() {
        if fmt[i] != u32::from(b'%') {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= fmt.len() {
            break;
        }
        if fmt[i] == u32::from(b'%') {
            out.push(u32::from(b'%'));
            i += 1;
            continue;
        }

        let mut left_align = false;
        let mut zero_pad = false;
        let mut plus_sign = false;
        let mut alt_form = false;
        while i < fmt.len() {
            match fmt[i] {
                c if c == u32::from(b'-') => left_align = true,
                c if c == u32::from(b'0') => zero_pad = true,
                c if c == u32::from(b'+') => plus_sign = true,
                c if c == u32::from(b'#') => alt_form = true,
                c if c == u32::from(b' ') => {}
                _ => break,
            }
            i += 1;
        }

        let mut width = 0usize;
        if i < fmt.len() && fmt[i] == u32::from(b'*') {
            let w = ap.next_arg::<c_int>();
            if w < 0 {
                left_align = true;
                width = (-w) as usize;
            } else {
                width = w as usize;
            }
            i += 1;
        } else {
            while i < fmt.len() && (u32::from(b'0')..=u32::from(b'9')).contains(&fmt[i]) {
                width = width.saturating_mul(10).saturating_add((fmt[i] - u32::from(b'0')) as usize);
                i += 1;
            }
        }

        let mut precision: Option<usize> = None;
        if i < fmt.len() && fmt[i] == u32::from(b'.') {
            i += 1;
            if i < fmt.len() && fmt[i] == u32::from(b'*') {
                let p = ap.next_arg::<c_int>();
                precision = if p >= 0 { Some(p as usize) } else { None };
                i += 1;
            } else {
                let mut p = 0usize;
                while i < fmt.len() && (u32::from(b'0')..=u32::from(b'9')).contains(&fmt[i]) {
                    p = p.saturating_mul(10).saturating_add((fmt[i] - u32::from(b'0')) as usize);
                    i += 1;
                }
                precision = Some(p);
            }
        }

        let mut is_long = 0u8; // 0 = int, 1 = long/size_t, 2 = long long
        while i < fmt.len() {
            match fmt[i] {
                c if c == u32::from(b'l') => is_long = (is_long + 1).min(2),
                c if c == u32::from(b'z') || c == u32::from(b't') || c == u32::from(b'j') => is_long = 2,
                c if c == u32::from(b'h') => {}
                _ => break,
            }
            i += 1;
        }

        if i >= fmt.len() {
            break;
        }
        let spec = fmt[i];
        i += 1;

        match spec {
            c if c == u32::from(b'd') || c == u32::from(b'i') => {
                let sval: i64 = match is_long {
                    0 => i64::from(ap.next_arg::<c_int>()),
                    1 => ap.next_arg::<c_long>() as i64,
                    _ => ap.next_arg::<c_longlong>(),
                };
                let neg = sval < 0;
                let uval = if neg { (0u64).wrapping_sub(sval as u64) } else { sval as u64 };
                let mut digits = format_uint_wchars(uval, 10, false);
                if let Some(prec) = precision {
                    while digits.len() < prec {
                        digits.insert(0, u32::from(b'0'));
                    }
                    zero_pad = false;
                }
                if neg {
                    digits.insert(0, u32::from(b'-'));
                } else if plus_sign {
                    digits.insert(0, u32::from(b'+'));
                }
                push_padded_wchars(&mut out, &digits, width, left_align, zero_pad);
            }
            c if c == u32::from(b'u') || c == u32::from(b'x') || c == u32::from(b'X') || c == u32::from(b'o') => {
                let uval: u64 = match is_long {
                    0 => u64::from(ap.next_arg::<c_uint>()),
                    1 => ap.next_arg::<c_ulong>() as u64,
                    _ => ap.next_arg::<c_ulonglong>(),
                };
                let base = if c == u32::from(b'o') { 8 } else if c == u32::from(b'u') { 10 } else { 16 };
                let upper = c == u32::from(b'X');
                let mut digits = format_uint_wchars(uval, base, upper);
                if let Some(prec) = precision {
                    while digits.len() < prec {
                        digits.insert(0, u32::from(b'0'));
                    }
                    zero_pad = false;
                }
                if alt_form && uval != 0 {
                    if base == 16 {
                        digits.insert(0, u32::from(if upper { b'X' } else { b'x' }));
                        digits.insert(0, u32::from(b'0'));
                    } else if base == 8 && digits.first() != Some(&u32::from(b'0')) {
                        digits.insert(0, u32::from(b'0'));
                    }
                }
                push_padded_wchars(&mut out, &digits, width, left_align, zero_pad);
            }
            c if c == u32::from(b'p') => {
                let ptr_val = ap.next_arg::<usize>() as u64;
                let mut digits = format_uint_wchars(ptr_val, 16, false);
                digits.insert(0, u32::from(b'x'));
                digits.insert(0, u32::from(b'0'));
                push_padded_wchars(&mut out, &digits, width, left_align, false);
            }
            c if c == u32::from(b'c') => {
                let ch = ap.next_arg::<u32>();
                push_padded_wchars(&mut out, &[ch], width, left_align, false);
            }
            c if c == u32::from(b's') => {
                let mut wbuf = Vec::new();
                if is_long >= 1 {
                    let wp = ap.next_arg::<*const u32>();
                    if wp.is_null() {
                        for &b in b"(null)" {
                            wbuf.push(u32::from(b));
                        }
                    } else {
                        let max_c = precision.unwrap_or(usize::MAX);
                        let mut k = 0usize;
                        while k < max_c && *wp.add(k) != 0 {
                            wbuf.push(*wp.add(k));
                            k += 1;
                        }
                    }
                } else {
                    let cp = ap.next_arg::<*const c_char>();
                    if cp.is_null() {
                        for &b in b"(null)" {
                            wbuf.push(u32::from(b));
                        }
                    } else {
                        let mut blen = 0usize;
                        while *cp.add(blen) != 0 {
                            blen += 1;
                        }
                        let utf8 = core::slice::from_raw_parts(cp as *const u8, blen);
                        let mut st = MbState::default();
                        let mut off = 0usize;
                        let max_c = precision.unwrap_or(usize::MAX);
                        while off < utf8.len() && wbuf.len() < max_c {
                            match utf8_mbrtowc_step(&utf8[off..], &mut st) {
                                Ok((Some(wc), used)) if used > 0 => {
                                    wbuf.push(wc);
                                    off += used;
                                }
                                _ => {
                                    wbuf.push(0xFFFD);
                                    off += 1;
                                    st = MbState::default();
                                }
                            }
                        }
                    }
                }
                push_padded_wchars(&mut out, &wbuf, width, left_align, false);
            }
            c if c == u32::from(b'f') || c == u32::from(b'F') || c == u32::from(b'g') || c == u32::from(b'e') => {
                let fval = ap.next_arg::<f64>();
                let prec = precision.unwrap_or(6);
                let rendered = crate::format_c::format_args_slice(
                    b"%.*f",
                    &[crate::format_c::PrintfArg::Signed(prec as i64), crate::format_c::PrintfArg::Float(fval)],
                );
                let wdigits: Vec<u32> = rendered.into_iter().map(u32::from).collect();
                push_padded_wchars(&mut out, &wdigits, width, left_align, zero_pad);
            }
            other => out.push(other),
        }
    }

    if out.len() + 1 > maxlen {
        *wcs = 0;
        return -1;
    }
    ptr::copy_nonoverlapping(out.as_ptr(), wcs, out.len());
    *wcs.add(out.len()) = 0;
    out.len() as c_int
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn swprintf(wcs: *mut u32, maxlen: usize, format: *const u32, args: ...) -> c_int {
    vswprintf(wcs, maxlen, format, args)
}
