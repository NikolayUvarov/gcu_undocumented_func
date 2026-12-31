// When a playback ring ran dry (551-DRV-0010): a writer whose next buffer comes just after the last one was played made a
// gap one can hear; a longer pause is the sound's own.

const JOIN_MS: u64 = 200; // a buffer this soon after the ring went empty continues the same sound
const DONE_MS: u64 = 1000; // empty this long: the sound is over, and what it lost is said

#[derive(Default)]
pub struct Dry { played: u32, since: Option<u64>, gaps: u32, longest: u64 }

/// What a finished sound was: buffers played, the times the ring ran dry within it, the longest of them in ms.
#[derive(Debug, PartialEq, Eq)]
pub struct Told { pub buffers: u32, pub gaps: u32, pub longest_ms: u64 }

impl Dry {
    /// `buffers` more were played; `left` wait in the ring. Gives the finished sound once.
    pub fn played(&mut self, now: u64, buffers: usize, left: usize) -> Option<Told> {
        self.played += buffers as u32;
        if left > 0 || self.played == 0 { self.since = None; return None; }
        let since = *self.since.get_or_insert(now);
        if now - since < DONE_MS { return None; }
        let told = Told { buffers: self.played, gaps: self.gaps, longest_ms: self.longest };
        *self = Self::default();
        Some(told)
    }
    /// A buffer comes into the ring.
    pub fn queued(&mut self, now: u64) {
        if let Some(gap) = self.since.take().map(|since| now - since).filter(|&gap| gap < JOIN_MS) { self.gaps += 1; self.longest = self.longest.max(gap); }
    }
}
