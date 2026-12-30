//! C11 / POSIX `<string.h>` and `<strings.h>` routines beyond `compiler_builtins` (`memcpy`/`memmove`/`memset`/
//! `memcmp`/`strlen` come from `compiler-builtins-mem`) (650-DEV-0002 Phase A).

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use crate::errno_c::{error_message, set_errno, EINVAL, ENOMEM, ERANGE};
use crate::stdlib_c::malloc;

pub unsafe fn c_strlen(s: *const c_char) -> usize {
    let mut n = 0usize;
    while *s.add(n) != 0 {
        n += 1;
    }
    n
}

pub unsafe fn c_str_slice<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    let len = c_strlen(s);
    let bytes = core::slice::from_raw_parts(s as *const u8, len);
    core::str::from_utf8(bytes).ok()
}

#[no_mangle]
pub unsafe extern "C" fn strlen(s: *const c_char) -> usize {
    c_strlen(s)
}

#[no_mangle]
pub unsafe extern "C" fn strnlen(s: *const c_char, maxlen: usize) -> usize {
    let mut n = 0usize;
    while n < maxlen && *s.add(n) != 0 {
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn memchr(s: *const c_void, c: c_int, n: usize) -> *mut c_void {
    let target = (c & 0xFF) as u8;
    let bytes = s as *const u8;
    for i in 0..n {
        if *bytes.add(i) == target {
            return bytes.add(i) as *mut c_void;
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn memrchr(s: *const c_void, c: c_int, n: usize) -> *mut c_void {
    let target = (c & 0xFF) as u8;
    let bytes = s as *const u8;
    let mut i = n;
    while i > 0 {
        i -= 1;
        if *bytes.add(i) == target {
            return bytes.add(i) as *mut c_void;
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn strcpy(dst: *mut c_char, src: *const c_char) -> *mut c_char {
    let len = c_strlen(src);
    ptr::copy_nonoverlapping(src, dst, len + 1);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn strncpy(dst: *mut c_char, src: *const c_char, n: usize) -> *mut c_char {
    let mut i = 0usize;
    while i < n && *src.add(i) != 0 {
        *dst.add(i) = *src.add(i);
        i += 1;
    }
    while i < n {
        *dst.add(i) = 0;
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn strcat(dst: *mut c_char, src: *const c_char) -> *mut c_char {
    let dlen = c_strlen(dst);
    let slen = c_strlen(src);
    ptr::copy_nonoverlapping(src, dst.add(dlen), slen + 1);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn strncat(dst: *mut c_char, src: *const c_char, n: usize) -> *mut c_char {
    let dlen = c_strlen(dst);
    let slen = strnlen(src, n);
    ptr::copy_nonoverlapping(src, dst.add(dlen), slen);
    *dst.add(dlen + slen) = 0;
    dst
}

#[no_mangle]
pub unsafe extern "C" fn strcmp(a: *const c_char, b: *const c_char) -> c_int {
    let mut i = 0usize;
    loop {
        let ca = *a.add(i) as u8;
        let cb = *b.add(i) as u8;
        if ca != cb || ca == 0 {
            return c_int::from(ca) - c_int::from(cb);
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> c_int {
    for i in 0..n {
        let ca = *a.add(i) as u8;
        let cb = *b.add(i) as u8;
        if ca != cb || ca == 0 {
            return c_int::from(ca) - c_int::from(cb);
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn strcasecmp(a: *const c_char, b: *const c_char) -> c_int {
    let mut i = 0usize;
    loop {
        let ca = (*a.add(i) as u8).to_ascii_lowercase();
        let cb = (*b.add(i) as u8).to_ascii_lowercase();
        if ca != cb || ca == 0 {
            return c_int::from(ca) - c_int::from(cb);
        }
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn strncasecmp(a: *const c_char, b: *const c_char, n: usize) -> c_int {
    for i in 0..n {
        let ca = (*a.add(i) as u8).to_ascii_lowercase();
        let cb = (*b.add(i) as u8).to_ascii_lowercase();
        if ca != cb || ca == 0 {
            return c_int::from(ca) - c_int::from(cb);
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn strchr(s: *const c_char, c: c_int) -> *mut c_char {
    let target = (c & 0xFF) as u8;
    let mut p = s as *const u8;
    loop {
        let ch = *p;
        if ch == target {
            return p as *mut c_char;
        }
        if ch == 0 {
            return ptr::null_mut();
        }
        p = p.add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn strrchr(s: *const c_char, c: c_int) -> *mut c_char {
    let target = (c & 0xFF) as u8;
    let mut last: *mut c_char = ptr::null_mut();
    let mut p = s as *const u8;
    loop {
        let ch = *p;
        if ch == target {
            last = p as *mut c_char;
        }
        if ch == 0 {
            return last;
        }
        p = p.add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn strstr(haystack: *const c_char, needle: *const c_char) -> *mut c_char {
    let nlen = c_strlen(needle);
    if nlen == 0 {
        return haystack as *mut c_char;
    }
    let hlen = c_strlen(haystack);
    if nlen > hlen {
        return ptr::null_mut();
    }
    let hbytes = core::slice::from_raw_parts(haystack as *const u8, hlen);
    let nbytes = core::slice::from_raw_parts(needle as *const u8, nlen);
    for i in 0..=(hlen - nlen) {
        if &hbytes[i..i + nlen] == nbytes {
            return haystack.add(i) as *mut c_char;
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn strspn(s: *const c_char, accept: *const c_char) -> usize {
    let accept_slice = core::slice::from_raw_parts(accept as *const u8, c_strlen(accept));
    let mut n = 0usize;
    while *s.add(n) != 0 {
        if !accept_slice.contains(&(*s.add(n) as u8)) {
            break;
        }
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn strcspn(s: *const c_char, reject: *const c_char) -> usize {
    let reject_slice = core::slice::from_raw_parts(reject as *const u8, c_strlen(reject));
    let mut n = 0usize;
    while *s.add(n) != 0 {
        if reject_slice.contains(&(*s.add(n) as u8)) {
            break;
        }
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn strpbrk(s: *const c_char, accept: *const c_char) -> *mut c_char {
    let idx = strcspn(s, accept);
    if *s.add(idx) != 0 {
        s.add(idx) as *mut c_char
    } else {
        ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn strdup(s: *const c_char) -> *mut c_char {
    let len = c_strlen(s);
    let out = malloc(len + 1) as *mut c_char;
    if out.is_null() {
        set_errno(ENOMEM);
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(s, out, len + 1);
    out
}

#[no_mangle]
pub unsafe extern "C" fn strndup(s: *const c_char, n: usize) -> *mut c_char {
    let len = strnlen(s, n);
    let out = malloc(len + 1) as *mut c_char;
    if out.is_null() {
        set_errno(ENOMEM);
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(s, out, len);
    *out.add(len) = 0;
    out
}

#[no_mangle]
pub unsafe extern "C" fn strtok_r(s: *mut c_char, delim: *const c_char, saveptr: *mut *mut c_char) -> *mut c_char {
    let mut cur = if !s.is_null() { s } else { *saveptr };
    if cur.is_null() {
        return ptr::null_mut();
    }
    cur = cur.add(strspn(cur, delim));
    if *cur == 0 {
        *saveptr = ptr::null_mut();
        return ptr::null_mut();
    }
    let end = cur.add(strcspn(cur, delim));
    if *end == 0 {
        *saveptr = ptr::null_mut();
    } else {
        *end = 0;
        *saveptr = end.add(1);
    }
    cur
}

struct StrtokCell(UnsafeCell<*mut c_char>);
unsafe impl Sync for StrtokCell {}
static STRTOK_SAVE: StrtokCell = StrtokCell(UnsafeCell::new(ptr::null_mut()));

#[no_mangle]
pub unsafe extern "C" fn strtok(s: *mut c_char, delim: *const c_char) -> *mut c_char {
    strtok_r(s, delim, STRTOK_SAVE.0.get())
}

#[no_mangle]
pub extern "C" fn strerror(errnum: c_int) -> *mut c_char {
    error_message(errnum).as_ptr() as *mut c_char
}

#[no_mangle]
pub unsafe extern "C" fn strerror_r(errnum: c_int, buf: *mut c_char, buflen: usize) -> c_int {
    if buf.is_null() || buflen == 0 {
        return EINVAL;
    }
    let msg = error_message(errnum);
    if msg.len() > buflen {
        ptr::copy_nonoverlapping(msg.as_ptr() as *const c_char, buf, buflen - 1);
        *buf.add(buflen - 1) = 0;
        return ERANGE;
    }
    ptr::copy_nonoverlapping(msg.as_ptr() as *const c_char, buf, msg.len());
    0
}
