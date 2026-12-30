//! Bytes read out of DMA memory by whole words (205-DRV-0167). Where a controller does not see the caches that memory is
//! mapped uncached, and each load goes to the bus: a copy to an address of another alignment loads single bytes there on
//! aarch64, 41 KiB in 4 ms on the A733. No system calls: tests/usb_words_host.rs.

const HELD: usize = 1024;
#[repr(align(16))]
struct Held([u8; HELD]);

/// `from` (on an 8-byte boundary, as every DMA buffer is) in pieces, each first copied to aligned memory of the cache.
pub fn pieces(from: &[u8], mut each: impl FnMut(&[u8])) {
    let mut held = Held([0; HELD]);
    for part in from.chunks(HELD) {
        held.0[..part.len()].copy_from_slice(part);
        each(&held.0[..part.len()]);
    }
}

/// `from` into `out`, of the same length.
pub fn copy(out: &mut [u8], from: &[u8]) {
    let mut at = 0;
    pieces(from, |piece| { out[at..at + piece.len()].copy_from_slice(piece); at += piece.len(); });
}
