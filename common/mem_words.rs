//! memset, memcpy, memmove, memcmp and bcmp by words of 8 bytes, for the kernel and every program (000-KRN-0445).
// The compiler's own use `rep` on x86, whose start alone costs more than a short copy. The writes are volatile, so that
// the compiler does not turn a loop into a call to itself. Words are written on their boundary only.
// A section of their own, which the kernel's linker script keeps within one page: QEMU's TCG runs a loop that crosses a
// page's end more than ten times slower.
use core::ffi::c_void;
use core::ptr::{read_unaligned, read_volatile, write_volatile};

const WORD: usize = 8;
const FOUR: usize = 4 * WORD;

#[inline(always)]
unsafe fn copy_byte(to: *mut u8, from: *const u8, at: usize) { write_volatile(to.add(at), read_volatile(from.add(at))); }

// The word at `from`: x86 reads it anywhere at once; the aarch64 targets read one off its boundary byte by byte.
#[inline(always)]
unsafe fn word(from: *const u8) -> u64 {
    if cfg!(target_arch = "x86_64") || from as usize % WORD != 0 { read_unaligned(from as *const u64) } else { read_volatile(from as *const u64) }
}

// `N` words at `at`, all read before the first is written: the ranges may overlap (memmove).
#[inline(always)]
unsafe fn copy_words<const N: usize>(to: *mut u8, from: *const u8, at: usize) {
    let words: [u64; N] = core::array::from_fn(|n| word(from.add(at + n * WORD)));
    for (n, &w) in words.iter().enumerate() { write_volatile(to.add(at + n * WORD) as *mut u64, w); }
}

// Copies words from `i` on while the source is off its boundary and the destination on it; returns where it stopped. Each
// word of the source is loaded once, on its own boundary and only if all of it is in the range, and each word written is
// joined from two of them (000-KRN-0469). A load per byte is a bus access each in a driver's uncached DMA memory.
#[inline(always)]
unsafe fn copy_joined(to: *mut u8, from: *const u8, mut i: usize, n: usize) -> usize {
    let off = (from as usize + i) % WORD;
    if off == 0 || i + 2 * WORD > n { return i; }
    let (low, high) = (off as u32 * 8, (WORD - off) as u32 * 8);
    let mut held = 0;
    for b in 0..WORD - off { held |= (read_volatile(from.add(i + b)) as u64) << (b * 8); }
    while i + 2 * WORD - off <= n {
        let next = read_volatile(from.add(i + WORD - off) as *const u64);
        write_volatile(to.add(i) as *mut u64, held | next << high);
        (held, i) = (next >> low, i + WORD);
    }
    i
}

#[cfg_attr(not(test), no_mangle)]
#[cfg_attr(not(any(test, target_arch = "wasm64")), link_section = ".text.mem_words")]
pub unsafe extern "C" fn memset(to: *mut c_void, value: i32, n: usize) -> *mut c_void {
    let (at, byte, mut i) = (to as *mut u8, value as u8, 0);
    let word = byte as u64 * 0x0101_0101_0101_0101;
    while i < n && (at as usize + i) % WORD != 0 { write_volatile(at.add(i), byte); i += 1; }
    while i + FOUR <= n { for w in 0..4 { write_volatile(at.add(i + w * WORD) as *mut u64, word); } i += FOUR; }
    while i + WORD <= n { write_volatile(at.add(i) as *mut u64, word); i += WORD; }
    while i < n { write_volatile(at.add(i), byte); i += 1; }
    to
}

/// Upwards; the ranges may overlap where `to` lies below `from`.
#[cfg_attr(not(test), no_mangle)]
#[cfg_attr(not(any(test, target_arch = "wasm64")), link_section = ".text.mem_words")]
pub unsafe extern "C" fn memcpy(to: *mut c_void, from: *const c_void, n: usize) -> *mut c_void {
    let (d, s, mut i) = (to as *mut u8, from as *const u8, 0);
    while i < n && (d as usize + i) % WORD != 0 { copy_byte(d, s, i); i += 1; }
    if cfg!(any(test, target_arch = "aarch64")) { i = copy_joined(d, s, i, n); }
    while i + FOUR <= n { copy_words::<4>(d, s, i); i += FOUR; }
    while i + WORD <= n { copy_words::<1>(d, s, i); i += WORD; }
    while i < n { copy_byte(d, s, i); i += 1; }
    to
}

#[cfg_attr(not(test), no_mangle)]
#[cfg_attr(not(any(test, target_arch = "wasm64")), link_section = ".text.mem_words")]
pub unsafe extern "C" fn memmove(to: *mut c_void, from: *const c_void, n: usize) -> *mut c_void {
    let (d, s, mut i) = (to as *mut u8, from as *const u8, n);
    if (d as usize).wrapping_sub(s as usize) >= n { return memcpy(to, from, n); } // below, or past the end
    while i > 0 && (d as usize + i) % WORD != 0 { i -= 1; copy_byte(d, s, i); }
    while i >= FOUR { i -= FOUR; copy_words::<4>(d, s, i); }
    while i >= WORD { i -= WORD; copy_words::<1>(d, s, i); }
    while i > 0 { i -= 1; copy_byte(d, s, i); }
    to
}

#[cfg_attr(not(test), no_mangle)]
#[cfg_attr(not(any(test, target_arch = "wasm64")), link_section = ".text.mem_words")]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b, mut i) = (a as *const u8, b as *const u8, 0);
    while i + WORD <= n && word(a.add(i)) == word(b.add(i)) { i += WORD; }
    while i < n {
        let (x, y) = (read_volatile(a.add(i)), read_volatile(b.add(i)));
        if x != y { return x as i32 - y as i32; }
        i += 1;
    }
    0
}
#[cfg_attr(not(test), no_mangle)]
#[cfg_attr(not(any(test, target_arch = "wasm64")), link_section = ".text.mem_words")]
pub unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 { memcmp(a, b, n) }
