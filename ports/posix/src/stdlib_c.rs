//! C11 / POSIX `<stdlib.h>` heap allocation (`malloc`/`calloc`/`realloc`/`free`/`posix_memalign`/`aligned_alloc`),
//! numeric parsing, `qsort`, `bsearch` and PRNG (650-DEV-0002 Phase A).

use alloc::vec::Vec;
use core::alloc::Layout;
use core::ffi::{c_char, c_int, c_long, c_longlong, c_ulong, c_ulonglong, c_void};
use core::ptr;
use mind::abi::{SYSCALL_ALLOC, SYSCALL_FREE};
use mind::heap::{Heap, PageSource};
use crate::errno_c::{set_errno, EINVAL, ENOMEM, ERANGE};
use crate::sync_lock::PosixMutex;

struct PosixKernelPages;
impl PageSource for PosixKernelPages {
    fn alloc(&mut self, bytes: usize) -> usize {
        mind::sys::call(SYSCALL_ALLOC, bytes, 0)
    }
    fn free(&mut self, address: usize, _bytes: usize) {
        mind::sys::call(SYSCALL_FREE, address, 0);
    }
}

static POSIX_HEAP: PosixMutex<Heap<PosixKernelPages>> = PosixMutex::new(Heap::new(PosixKernelPages));

#[inline]
unsafe fn raw_heap_alloc(layout: Layout) -> *mut u8 {
    POSIX_HEAP.lock().alloc(layout)
}

#[inline]
unsafe fn raw_heap_alloc_zeroed(layout: Layout) -> *mut u8 {
    let p = raw_heap_alloc(layout);
    if !p.is_null() {
        ptr::write_bytes(p, 0, layout.size());
    }
    p
}

#[inline]
unsafe fn raw_heap_dealloc(p: *mut u8, layout: Layout) {
    POSIX_HEAP.lock().dealloc(p, layout);
}

const HEADER_MAGIC: usize = 0x4D49_4E44_414C_4C43;

#[repr(C)]
struct AllocHeader {
    magic: usize,
    raw_base: usize,
    total_bytes: usize,
    heap_align: usize,
    user_align: usize,
    user_bytes: usize,
}

unsafe fn alloc_with_align(size: usize, align: usize, zeroed: bool) -> *mut c_void {
    let real_size = size.max(1);
    let real_align = align.max(16);
    if !real_align.is_power_of_two() {
        set_errno(EINVAL);
        return ptr::null_mut();
    }
    let header_size = core::mem::size_of::<AllocHeader>();
    let heap_align = real_align.min(mind::heap::PAGE);
    let total = if real_align <= mind::heap::PAGE {
        let pad = header_size.next_multiple_of(real_align);
        let Some(t) = pad.checked_add(real_size) else {
            set_errno(ENOMEM);
            return ptr::null_mut();
        };
        t
    } else {
        let Some(t) = real_size.checked_add(real_align).and_then(|n| n.checked_add(header_size)) else {
            set_errno(ENOMEM);
            return ptr::null_mut();
        };
        t
    };
    let Ok(layout) = Layout::from_size_align(total, heap_align) else {
        set_errno(ENOMEM);
        return ptr::null_mut();
    };
    let base = if zeroed { raw_heap_alloc_zeroed(layout) } else { raw_heap_alloc(layout) };
    if base.is_null() {
        set_errno(ENOMEM);
        return ptr::null_mut();
    }
    let user_ptr = if real_align <= mind::heap::PAGE {
        base.add(header_size.next_multiple_of(real_align))
    } else {
        ((base as usize) + header_size).next_multiple_of(real_align) as *mut u8
    };
    let hdr_ptr = (user_ptr as *mut AllocHeader).sub(1);
    hdr_ptr.write(AllocHeader {
        magic: HEADER_MAGIC,
        raw_base: base as usize,
        total_bytes: total,
        heap_align,
        user_align: real_align,
        user_bytes: size,
    });
    user_ptr as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn malloc(size: usize) -> *mut c_void {
    alloc_with_align(size, 16, false)
}

#[no_mangle]
pub unsafe extern "C" fn calloc(nmemb: usize, size: usize) -> *mut c_void {
    let Some(total) = nmemb.checked_mul(size) else {
        set_errno(ENOMEM);
        return ptr::null_mut();
    };
    alloc_with_align(total, 16, true)
}

#[no_mangle]
pub unsafe extern "C" fn free(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    let hdr_ptr = (p as *mut AllocHeader).sub(1);
    let hdr = hdr_ptr.read();
    if hdr.magic != HEADER_MAGIC {
        return;
    }
    hdr_ptr.write(AllocHeader { magic: 0, raw_base: 0, total_bytes: 0, heap_align: 0, user_align: 0, user_bytes: 0 });
    if let Ok(layout) = Layout::from_size_align(hdr.total_bytes, hdr.heap_align) {
        raw_heap_dealloc(hdr.raw_base as *mut u8, layout);
    }
}

#[no_mangle]
pub unsafe extern "C" fn realloc(p: *mut c_void, new_size: usize) -> *mut c_void {
    if p.is_null() {
        return malloc(new_size);
    }
    if new_size == 0 {
        free(p);
        return malloc(0);
    }
    let hdr = ((p as *mut AllocHeader).sub(1)).read();
    if hdr.magic != HEADER_MAGIC {
        set_errno(EINVAL);
        return ptr::null_mut();
    }
    let next = alloc_with_align(new_size, hdr.user_align, false);
    if next.is_null() {
        return ptr::null_mut();
    }
    let copy_len = hdr.user_bytes.min(new_size);
    if copy_len > 0 {
        ptr::copy_nonoverlapping(p as *const u8, next as *mut u8, copy_len);
    }
    free(p);
    next
}

#[no_mangle]
pub unsafe extern "C" fn posix_memalign(memptr: *mut *mut c_void, alignment: usize, size: usize) -> c_int {
    if memptr.is_null() || alignment < core::mem::size_of::<usize>() || !alignment.is_power_of_two() {
        return EINVAL;
    }
    let ptr_out = alloc_with_align(size, alignment, false);
    if ptr_out.is_null() {
        return ENOMEM;
    }
    *memptr = ptr_out;
    0
}

#[no_mangle]
pub unsafe extern "C" fn aligned_alloc(alignment: usize, size: usize) -> *mut c_void {
    if !alignment.is_power_of_two() {
        set_errno(EINVAL);
        return ptr::null_mut();
    }
    alloc_with_align(size, alignment, false)
}

#[no_mangle]
pub unsafe extern "C" fn malloc_usable_size(p: *const c_void) -> usize {
    if p.is_null() {
        return 0;
    }
    let hdr_ptr = (p as *const AllocHeader).sub(1);
    let hdr = hdr_ptr.read();
    if hdr.magic != HEADER_MAGIC {
        return 0;
    }
    hdr.user_bytes
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8 {
    #[cfg(target_os = "none")]
    let _ = core::hint::black_box(mind::heap_stats as fn() -> mind::heap::Stats);
    let Ok(layout) = Layout::from_size_align(size, align) else {
        return ptr::null_mut();
    };
    if size == 0 {
        return align as *mut u8;
    }
    if align > mind::heap::PAGE {
        return alloc_with_align(size, align, false) as *mut u8;
    }
    raw_heap_alloc(layout)
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8 {
    let Ok(layout) = Layout::from_size_align(size, align) else {
        return ptr::null_mut();
    };
    if size == 0 {
        return align as *mut u8;
    }
    if align > mind::heap::PAGE {
        return alloc_with_align(size, align, true) as *mut u8;
    }
    raw_heap_alloc_zeroed(layout)
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_rust_dealloc(p: *mut u8, size: usize, align: usize) {
    if p.is_null() || size == 0 {
        return;
    }
    if align > mind::heap::PAGE {
        free(p as *mut c_void);
        return;
    }
    if let Ok(layout) = Layout::from_size_align(size, align) {
        raw_heap_dealloc(p, layout);
    }
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_rust_realloc(
    p: *mut u8,
    old_size: usize,
    align: usize,
    new_size: usize,
) -> *mut u8 {
    if new_size == 0 {
        __mind_posix_rust_dealloc(p, old_size, align);
        return align as *mut u8;
    }
    if p.is_null() || old_size == 0 {
        return __mind_posix_rust_alloc(new_size, align);
    }
    if align > mind::heap::PAGE {
        let next = alloc_with_align(new_size, align, false) as *mut u8;
        if !next.is_null() {
            ptr::copy_nonoverlapping(p, next, old_size.min(new_size));
            free(p as *mut c_void);
        }
        return next;
    }
    let Ok(old_layout) = Layout::from_size_align(old_size, align) else {
        return ptr::null_mut();
    };
    let Ok(new_layout) = Layout::from_size_align(new_size, align) else {
        return ptr::null_mut();
    };
    let next = raw_heap_alloc(new_layout);
    if !next.is_null() {
        ptr::copy_nonoverlapping(p, next, old_size.min(new_size));
        raw_heap_dealloc(p, old_layout);
    }
    next
}

#[no_mangle]
pub extern "C" fn abs(x: c_int) -> c_int {
    x.wrapping_abs()
}

#[no_mangle]
pub extern "C" fn labs(x: c_long) -> c_long {
    x.wrapping_abs()
}

#[no_mangle]
pub extern "C" fn llabs(x: c_longlong) -> c_longlong {
    x.wrapping_abs()
}

unsafe fn parse_unsigned(s: *const c_char, endptr: *mut *mut c_char, mut base: c_int) -> (u64, bool, bool) {
    if !(base == 0 || (2..=36).contains(&base)) {
        set_errno(EINVAL);
        if !endptr.is_null() {
            *endptr = s as *mut c_char;
        }
        return (0, false, false);
    }
    let mut p = s as *const u8;
    while matches!(*p, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) {
        p = p.add(1);
    }
    let mut neg = false;
    if *p == b'-' {
        neg = true;
        p = p.add(1);
    } else if *p == b'+' {
        p = p.add(1);
    }
    if (base == 0 || base == 16) && *p == b'0' && matches!(*p.add(1), b'x' | b'X') {
        let third = *p.add(2);
        let is_hex = third.is_ascii_hexdigit();
        if is_hex {
            base = 16;
            p = p.add(2);
        } else if base == 0 {
            base = 10;
        }
    } else if base == 0 {
        base = if *p == b'0' { 8 } else { 10 };
    }
    let radix = base as u64;
    let mut acc = 0u64;
    let mut any = false;
    let mut overflow = false;
    loop {
        let ch = *p;
        let digit = match ch {
            b'0'..=b'9' => u64::from(ch - b'0'),
            b'a'..=b'z' => u64::from(ch - b'a' + 10),
            b'A'..=b'Z' => u64::from(ch - b'A' + 10),
            _ => break,
        };
        if digit >= radix {
            break;
        }
        any = true;
        match acc.checked_mul(radix).and_then(|v| v.checked_add(digit)) {
            Some(v) => acc = v,
            None => overflow = true,
        }
        p = p.add(1);
    }
    if !endptr.is_null() {
        *endptr = if any { p as *mut c_char } else { s as *mut c_char };
    }
    (acc, neg, overflow)
}

#[no_mangle]
pub unsafe extern "C" fn strtoull(s: *const c_char, endptr: *mut *mut c_char, base: c_int) -> c_ulonglong {
    let (val, neg, overflow) = parse_unsigned(s, endptr, base);
    if overflow {
        set_errno(ERANGE);
        return c_ulonglong::MAX;
    }
    if neg { val.wrapping_neg() } else { val }
}

#[no_mangle]
pub unsafe extern "C" fn strtoul(s: *const c_char, endptr: *mut *mut c_char, base: c_int) -> c_ulong {
    strtoull(s, endptr, base) as c_ulong
}

#[no_mangle]
pub unsafe extern "C" fn strtoll(s: *const c_char, endptr: *mut *mut c_char, base: c_int) -> c_longlong {
    let (val, neg, overflow) = parse_unsigned(s, endptr, base);
    if neg {
        let limit = (i64::MAX as u64) + 1;
        if overflow || val > limit {
            set_errno(ERANGE);
            return i64::MIN;
        }
        if val == limit { i64::MIN } else { -(val as i64) }
    } else {
        if overflow || val > i64::MAX as u64 {
            set_errno(ERANGE);
            return i64::MAX;
        }
        val as i64
    }
}

#[no_mangle]
pub unsafe extern "C" fn strtol(s: *const c_char, endptr: *mut *mut c_char, base: c_int) -> c_long {
    strtoll(s, endptr, base) as c_long
}

#[no_mangle]
pub unsafe extern "C" fn atoi(s: *const c_char) -> c_int {
    strtol(s, ptr::null_mut(), 10) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn atol(s: *const c_char) -> c_long {
    strtol(s, ptr::null_mut(), 10)
}

#[no_mangle]
pub unsafe extern "C" fn atoll(s: *const c_char) -> c_longlong {
    strtoll(s, ptr::null_mut(), 10)
}

#[no_mangle]
pub unsafe extern "C" fn strtod(s: *const c_char, endptr: *mut *mut c_char) -> f64 {
    let mut p = s as *const u8;
    while matches!(*p, b' ' | b'\t' | b'\n' | b'\r') {
        p = p.add(1);
    }
    let start = p;
    if matches!(*p, b'+' | b'-') {
        p = p.add(1);
    }
    let mut digits = false;
    while (*p).is_ascii_digit() {
        digits = true;
        p = p.add(1);
    }
    if *p == b'.' {
        p = p.add(1);
        while (*p).is_ascii_digit() {
            digits = true;
            p = p.add(1);
        }
    }
    if digits && matches!(*p, b'e' | b'E') {
        let exp_p = p.add(1);
        let mut ep = exp_p;
        if matches!(*ep, b'+' | b'-') {
            ep = ep.add(1);
        }
        if (*ep).is_ascii_digit() {
            while (*ep).is_ascii_digit() {
                ep = ep.add(1);
            }
            p = ep;
        }
    }
    if !digits {
        if !endptr.is_null() {
            *endptr = s as *mut c_char;
        }
        return 0.0;
    }
    if !endptr.is_null() {
        *endptr = p as *mut c_char;
    }
    let slice = core::slice::from_raw_parts(start, p as usize - start as usize);
    core::str::from_utf8(slice).ok().and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0)
}

#[no_mangle]
pub unsafe extern "C" fn strtof(s: *const c_char, endptr: *mut *mut c_char) -> f32 {
    strtod(s, endptr) as f32
}

#[no_mangle]
pub unsafe extern "C" fn qsort(
    base: *mut c_void,
    nmemb: usize,
    size: usize,
    compar: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> c_int>,
) {
    let Some(cmp) = compar else { return };
    if base.is_null() || nmemb < 2 || size == 0 {
        return;
    }
    let bytes = base as *mut u8;
    let mut tmp = alloc::vec![0u8; size];
    let swap = |a: usize, b: usize, buf: &mut [u8]| {
        if a != b {
            let pa = bytes.add(a * size);
            let pb = bytes.add(b * size);
            ptr::copy_nonoverlapping(pa, buf.as_mut_ptr(), size);
            ptr::copy_nonoverlapping(pb, pa, size);
            ptr::copy_nonoverlapping(buf.as_ptr(), pb, size);
        }
    };
    // Deterministic in-place heapsort (`O(N log N)` worst-case, zero recursion stack risk).
    let sift_down = |mut root: usize, end: usize, buf: &mut [u8]| loop {
        let left = 2 * root + 1;
        if left >= end {
            break;
        }
        let mut largest = root;
        if cmp(bytes.add(largest * size) as *const c_void, bytes.add(left * size) as *const c_void) < 0 {
            largest = left;
        }
        let right = left + 1;
        if right < end && cmp(bytes.add(largest * size) as *const c_void, bytes.add(right * size) as *const c_void) < 0 {
            largest = right;
        }
        if largest == root {
            break;
        }
        swap(root, largest, buf);
        root = largest;
    };
    let mut start = nmemb / 2;
    while start > 0 {
        start -= 1;
        sift_down(start, nmemb, &mut tmp);
    }
    let mut end = nmemb;
    while end > 1 {
        end -= 1;
        swap(0, end, &mut tmp);
        sift_down(0, end, &mut tmp);
    }
}

#[no_mangle]
pub unsafe extern "C" fn bsearch(
    key: *const c_void,
    base: *const c_void,
    nmemb: usize,
    size: usize,
    compar: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> c_int>,
) -> *mut c_void {
    let Some(cmp) = compar else { return ptr::null_mut() };
    if key.is_null() || base.is_null() || size == 0 {
        return ptr::null_mut();
    }
    let bytes = base as *const u8;
    let (mut lo, mut hi) = (0usize, nmemb);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let elem = bytes.add(mid * size) as *const c_void;
        let ord = cmp(key, elem);
        if ord == 0 {
            return elem as *mut c_void;
        } else if ord < 0 {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    ptr::null_mut()
}

static RAND_STATE: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

#[no_mangle]
pub extern "C" fn srand(seed: u32) {
    RAND_STATE.store(u64::from(seed).max(1), core::sync::atomic::Ordering::Relaxed);
}

#[no_mangle]
pub extern "C" fn rand() -> c_int {
    let mut cur = RAND_STATE.load(core::sync::atomic::Ordering::Relaxed);
    loop {
        let next = cur.wrapping_mul(6364_1362_2384_6793_005).wrapping_add(1);
        match RAND_STATE.compare_exchange_weak(
            cur,
            next,
            core::sync::atomic::Ordering::Relaxed,
            core::sync::atomic::Ordering::Relaxed,
        ) {
            Ok(_) => return ((next >> 33) & 0x7FFF_FFFF) as c_int,
            Err(v) => cur = v,
        }
    }
}

// Keep `Vec` referenced when unused warnings could trigger in subset test builds.
const _: fn() = || {
    let _: Vec<u8> = Vec::new();
};
