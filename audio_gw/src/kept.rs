//! A capture as the gateway keeps it for its reader, beside the device's DMA ring (000-DRV-0066, 205-DRV-0164): whole
//! buffers, the oldest first. The gateway takes what the ring completed every POLL_MS and at each message, so a reader
//! may be late by as long as this holds. No hardware and no clock of its own: tests/audio_kept_host.rs.

pub const BUFFER_BYTES: usize = 4096;
/// 256 buffers, 5461 ms of 48 kHz stereo. 64 still overflowed once in 10 runs on a host three times oversubscribed,
/// where the guest ran behind QEMU's sound (000-DRV-0066).
pub const KEPT_BYTES: usize = 256 * BUFFER_BYTES;

/// An overflow as the log tells it: how long before it the gateway last took from the ring and its reader last asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overflow { pub ring_ms: u64, pub looked_ms: u64, pub asked_ms: u64, pub kept: usize, pub room: usize }

/// `next`: the buffer written next; `count`: how many are kept; `gap`: nothing was kept since the last overflow, so more
/// that is lost widens the same gap; `lost`: an overflow not yet reported to the reader; `asked_ms`: when the reader last
/// asked; `said`: an overflow was told since then; `untold`: one to tell.
pub struct Kept { area: &'static mut [u8], next: usize, count: usize, gap: bool, lost: bool, asked_ms: u64, said: bool, untold: Option<Overflow> }

impl Kept {
    /// As many buffers as `area` holds, one at least.
    pub fn new(area: &'static mut [u8]) -> Self {
        assert!(area.len() >= BUFFER_BYTES);
        Self { area, next: 0, count: 0, gap: false, lost: false, asked_ms: 0, said: false, untold: None }
    }
    fn buffers(&self) -> usize { self.area.len() / BUFFER_BYTES }

    /// Nothing kept, nothing lost: a capture that ended leaves its sound to no later reader.
    pub fn clear(&mut self) { (self.next, self.count, self.gap, self.lost, self.said, self.untold) = (0, 0, false, false, false, None); }
    /// A capture starts at `now`.
    pub fn start(&mut self, now: u64) { self.clear(); self.asked_ms = now; }

    /// Copies the `ready` completed buffers of `ring` from buffer `tail` on, as many as there is room for; how many.
    pub fn take(&mut self, ring: &[u8], tail: usize, ready: usize) -> usize {
        let (size, slots) = (self.buffers(), ring.len() / BUFFER_BYTES);
        let take = ready.min(size - self.count);
        for i in 0..take {
            let (from, to) = ((tail + i) % slots * BUFFER_BYTES, (self.next + i) % size * BUFFER_BYTES);
            self.area[to..to + BUFFER_BYTES].copy_from_slice(&ring[from..from + BUFFER_BYTES]);
        }
        self.next = (self.next + take) % size;
        self.count += take;
        if take > 0 { self.gap = false; }
        take
    }

    /// The ring filled at `now`, `ring_ms` long and last taken from `looked_ms` ago. One gap in the kept sound is one
    /// overflow, however long; the log is told once until the reader asks again.
    pub fn overflow(&mut self, ring_ms: u64, looked_ms: u64, now: u64) {
        if core::mem::replace(&mut self.gap, true) { return; }
        self.lost = true;
        if self.said { return; }
        self.said = true;
        self.untold = Some(Overflow { ring_ms, looked_ms, asked_ms: now.saturating_sub(self.asked_ms), kept: self.count, room: self.buffers() });
    }
    /// An overflow the log was not told yet.
    pub fn untold(&mut self) -> Option<Overflow> { self.untold.take() }

    /// The kept capture into `out`, whole buffers, the oldest first; (bytes, an overflow since the last read).
    pub fn read(&mut self, out: &mut [u8], now: u64) -> (usize, bool) {
        (self.asked_ms, self.said) = (now, false);
        let size = self.buffers();
        let (take, first) = (self.count.min(out.len() / BUFFER_BYTES), (self.next + size - self.count) % size);
        for (i, buffer) in out.chunks_exact_mut(BUFFER_BYTES).take(take).enumerate() {
            let at = (first + i) % size * BUFFER_BYTES;
            buffer.copy_from_slice(&self.area[at..at + BUFFER_BYTES]);
        }
        self.count -= take;
        (take * BUFFER_BYTES, core::mem::take(&mut self.lost))
    }
}

/// The gateway's place in a ring the device writes round and round without stopping (HD Audio, the Allwinner codec):
/// the next buffer to take, those ready, the device's buffer at the last look and when that was.
#[derive(Default)]
pub struct Follower { tail: usize, ready: usize, seen: usize, looked_ms: u64 }

impl Follower {
    /// The device starts at the ring's first buffer at `now`.
    pub fn start(&mut self, now: u64) { *self = Self { looked_ms: now, ..Self::default() }; }

    /// The device is in buffer `at` of `ring` at `now`; what it completed goes to `kept`. A ring with one buffer or none
    /// left before the device is an overflow, as is one not looked at for its whole length `ring_ms`, which the position
    /// alone does not show: the buffers farthest from the device are taken, and what was before them is lost.
    pub fn follow(&mut self, ring: &[u8], at: usize, now: u64, ring_ms: u64, kept: &mut Kept) {
        let slots = ring.len() / BUFFER_BYTES;
        let away = now.saturating_sub(self.looked_ms);
        self.ready += (at + slots - self.seen) % slots;
        (self.seen, self.looked_ms) = (at, now);
        if self.ready >= slots - 1 || away >= ring_ms {
            (self.tail, self.ready) = ((at + 2) % slots, slots - 2);
            kept.overflow(ring_ms, away, now);
        }
        let took = kept.take(ring, self.tail, self.ready);
        self.tail = (self.tail + took) % slots;
        self.ready -= took;
    }
}
