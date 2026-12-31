//! Bytes read out of DMA memory by wide loads (205-DRV-0167). Where a controller does not see the caches that memory is
//! mapped uncached, and each load goes to the bus on its own. 64 KiB on the A733 took 11 to 19 ms by single bytes, which
//! is what a copy to an address of another alignment loads on aarch64; 1.3 to 1.8 by words of 8 bytes, 0.7 to 1.0 by
//! pairs of them, 0.36 to 0.50 by pairs of vector registers. No system calls: tests/usb_words_host.rs.

const HELD: usize = 1024;
const WIDE: usize = 32;
#[repr(align(32))]
struct Held([u8; HELD]);

// 32 bytes at `from` to `to`, both on a boundary of 32. The compiler uses no vector register on this target, so none
// holds a value of its own; the kernel keeps them a task (250-KRN-0056).
#[cfg(all(target_arch = "aarch64", not(target_feature = "neon")))]
unsafe fn wide(from: *const u8, to: *mut u8) {
    core::arch::asm!(".arch_extension simd", "ldp q0, q1, [{from}]", "stp q0, q1, [{to}]", from = in(reg) from, to = in(reg) to, options(nostack, preserves_flags));
}
#[cfg(not(all(target_arch = "aarch64", not(target_feature = "neon"))))]
unsafe fn wide(from: *const u8, to: *mut u8) { (to as *mut [u128; 2]).write((from as *const [u128; 2]).read_volatile()); }

fn load(held: &mut Held, part: &[u8]) {
    let whole = if part.as_ptr() as usize % WIDE == 0 { part.len().min(HELD) / WIDE * WIDE } else { 0 };
    // Within both, on their boundaries.
    for at in (0..whole).step_by(WIDE) { unsafe { wide(part.as_ptr().add(at), held.0.as_mut_ptr().add(at)); } }
    held.0[whole..part.len()].copy_from_slice(&part[whole..]);
}

/// `from` in pieces, each first loaded into aligned memory of the cache: on a 32-byte boundary, as every DMA buffer is, or
/// by narrower loads.
pub fn pieces(from: &[u8], mut each: impl FnMut(&[u8])) {
    let mut held = Held([0; HELD]);
    for part in from.chunks(HELD) {
        load(&mut held, part);
        each(&held.0[..part.len()]);
    }
}

/// `from` into `out`, of the same length.
pub fn copy(out: &mut [u8], from: &[u8]) {
    let mut at = 0;
    pieces(from, |piece| { out[at..at + piece.len()].copy_from_slice(piece); at += piece.len(); });
}
