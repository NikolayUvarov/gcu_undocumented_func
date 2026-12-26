//! A TCP connection's segments handed to a card more than once, told by their sequence numbers alone (000-NET-0140): how
//! many, when, and how long the connection had sent nothing before. The times are uptime, as a radio's own lines are, so
//! a segment sent again finds its frame there. No content and no sequence number is kept past the connection.
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

pub const TIMES: usize = 6;
/// Segments of one repeat follow each other at once: a time is kept only for the first of them.
const APART_MS: u64 = 10;
const NONE: u64 = u64::MAX;

/// What of a segment takes sequence numbers.
#[derive(Clone, Copy)]
pub struct Segment { pub sequence: u32, pub data: u32, pub syn: bool, pub fin: bool }
impl Segment { fn length(&self) -> u32 { self.data + self.syn as u32 + self.fin as u32 } }

/// One connection's sends since its first; `since` is counted from its last acknowledged byte (`clear`).
pub struct Sent { next: AtomicU64, start: AtomicU32, last: AtomicU64, again: AtomicU32, times: [AtomicU64; TIMES], kept: AtomicU32 }

impl Sent {
    #[allow(clippy::declare_interior_mutable_const)]
    pub const NEW: Self = Self { next: AtomicU64::new(NONE), start: AtomicU32::new(0), last: AtomicU64::new(0), again: AtomicU32::new(0), times: [const { AtomicU64::new(0) }; TIMES], kept: AtomicU32::new(0) };

    /// Another connection takes this place.
    pub fn reset(&self) { self.next.store(NONE, Relaxed); self.clear(); }
    /// Bytes were acknowledged: what was sent again before that is told no more.
    pub fn clear(&self) { self.again.store(0, Relaxed); self.kept.store(0, Relaxed); }

    /// A segment handed over at `now`: when it or its start was handed over before, the milliseconds since the last one.
    pub fn note(&self, segment: Segment, now: u64) -> Option<u64> {
        let length = segment.length();
        if length == 0 { return None; } // an acknowledgement alone
        let end = segment.sequence.wrapping_add(length);
        let next = self.next.load(Relaxed);
        // A SYN from another number begins another connection on the same ports.
        if next == NONE || segment.syn && self.start.load(Relaxed) != segment.sequence {
            self.clear();
            self.start.store(segment.sequence, Relaxed); self.next.store(end as u64, Relaxed); self.last.store(now, Relaxed);
            return None;
        }
        let before = segment.sequence.wrapping_sub(next as u32) as i32;
        if end.wrapping_sub(next as u32) as i32 > 0 { self.next.store(end as u64, Relaxed); }
        let waited = now.saturating_sub(self.last.swap(now, Relaxed));
        if before >= 0 { return None; }
        self.again.fetch_add(1, Relaxed);
        let kept = self.kept.load(Relaxed) as usize;
        if kept < TIMES && (kept == 0 || now.saturating_sub(self.times[kept - 1].load(Relaxed)) >= APART_MS) {
            self.times[kept].store(now, Relaxed);
            self.kept.store(kept as u32 + 1, Relaxed);
        }
        Some(waited)
    }

    pub fn read(&self) -> Repeats {
        let kept = self.kept.load(Relaxed) as usize;
        Repeats { again: self.again.load(Relaxed), times: core::array::from_fn(|i| if i < kept { self.times[i].load(Relaxed) } else { 0 }), kept }
    }
}

/// The segments sent again since the last acknowledged byte, and when the first `kept` repeats began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeats { pub again: u32, pub times: [u64; TIMES], pub kept: usize }

impl core::fmt::Display for Repeats {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.again == 0 { return f.write_str("NONE SENT AGAIN"); }
        write!(f, "{} SENT AGAIN, AT UPTIME", self.again)?;
        for (index, at) in self.times[..self.kept.min(TIMES)].iter().enumerate() { write!(f, "{} {}.{:03}", if index == 0 { "" } else { "," }, at / 1000, at % 1000)?; }
        f.write_str(" S")
    }
}
