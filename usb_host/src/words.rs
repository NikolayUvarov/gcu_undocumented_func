//! Bytes read out of DMA memory by whole words (205-DRV-0167). Where a controller does not see the caches that memory is
//! mapped uncached, and each load goes to the bus: a copy to an address of another alignment loads single bytes there on
//! aarch64, 41 KiB in 4 ms on the A733; words of 8 bytes took 76 KiB there in 3 ms. No system calls:
//! tests/usb_words_host.rs.

const HELD: usize = 1024;
const WIDE: usize = 16;
#[repr(align(16))]
struct Held([u8; HELD]);

// `part` into `held` by loads of 16 bytes, a pair of registers on aarch64: the most one load takes there without the
// vector registers. The compiler's memcpy (common/mem_words.rs) loads 8.
fn load(held: &mut [u8], part: &[u8]) {
    let whole = if part.as_ptr() as usize % WIDE == 0 { part.len() / WIDE * WIDE } else { 0 };
    for at in (0..whole).step_by(WIDE) {
        // Within `part`, on a boundary of 16. Volatile, so the loop does not become a call to memcpy.
        let word = unsafe { core::ptr::read_volatile(part.as_ptr().add(at) as *const u128) };
        held[at..at + WIDE].copy_from_slice(&word.to_ne_bytes());
    }
    held[whole..part.len()].copy_from_slice(&part[whole..]);
}

/// `from` (on a 16-byte boundary, as a DMA buffer is) in pieces, each first loaded into aligned memory of the cache.
pub fn pieces(from: &[u8], mut each: impl FnMut(&[u8])) {
    let mut held = Held([0; HELD]);
    for part in from.chunks(HELD) {
        load(&mut held.0[..part.len()], part);
        each(&held.0[..part.len()]);
    }
}

/// `from` into `out`, of the same length.
pub fn copy(out: &mut [u8], from: &[u8]) {
    let mut at = 0;
    pieces(from, |piece| { out[at..at + piece.len()].copy_from_slice(piece); at += piece.len(); });
}
