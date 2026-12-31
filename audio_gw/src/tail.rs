// A short piece of sound goes on where the one before it ended (205-DRV-0171): the rings of HDA and of the H5's codec are
// filled by whole buffers, and a piece shorter than one left silence after it. No system calls: tests/audio_tail_host.rs.
use crate::kept::BUFFER_BYTES;

/// How far ahead of the place the DMA shows a piece may still be put: what the DMA may have fetched already, and the
/// time to write it. 5 ms of 48 kHz stereo.
pub const MARGIN: usize = 1024;

/// The buffer filled last and the bytes in it, until the DMA has played it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tail(Option<(usize, usize)>);
impl Tail {
    /// Buffer `buffer` was queued with `bytes` in it, silence after them.
    pub fn queued(&mut self, buffer: usize, bytes: usize) { self.0 = Some((buffer, bytes)); }

    /// The DMA is done with `buffer`.
    pub fn played(&mut self, buffer: usize) { if self.0.is_some_and(|(last, _)| last == buffer) { self.0 = None; } }

    /// Where in a ring of `buffers`, played at byte `at`, a piece of `bytes` goes on: at most to its buffer's end, and
    /// none where that is full or the DMA has come too near. The place given counts as filled.
    pub fn take(&mut self, buffers: usize, at: usize, bytes: usize) -> Option<core::ops::Range<usize>> {
        let (buffer, filled) = self.0?;
        let (ring, place) = (buffers * BUFFER_BYTES, buffer * BUFFER_BYTES + filled);
        let ahead = (place + ring - at % ring) % ring; // more than a ring less a buffer: the DMA went past it
        let bytes = bytes.min(BUFFER_BYTES.saturating_sub(filled));
        if bytes == 0 || !(MARGIN..=ring - BUFFER_BYTES).contains(&ahead) { return None; }
        self.0 = Some((buffer, filled + bytes));
        Some(place..place + bytes)
    }
}
