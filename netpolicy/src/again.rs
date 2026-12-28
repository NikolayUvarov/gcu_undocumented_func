//! When a line whose host name has no address yet is looked up again (111-NET-0074, 000-NET-0139).

/// With no network the stack answers at once, so such a name is asked for at this pace.
pub const PENDING_MS: u64 = 2000;
/// The longest pause between two lookups that had no answer.
pub const LONGEST_MS: u64 = 256_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Again { at_ms: u64, pause_ms: u64 }
impl Again {
    /// The name waits for the network.
    pub fn network(now_ms: u64) -> Self { Self { at_ms: now_ms.saturating_add(PENDING_MS), pause_ms: 0 } }

    /// The name server said nothing: a lookup holds the broker while it waits, so each pause is twice the last.
    pub fn silent(last: Option<Self>, now_ms: u64) -> Self {
        let pause_ms = last.map_or(0, |l| l.pause_ms).saturating_mul(2).clamp(PENDING_MS, LONGEST_MS);
        Self { at_ms: now_ms.saturating_add(pause_ms), pause_ms }
    }

    pub fn due(&self, now_ms: u64) -> bool { now_ms >= self.at_ms }
    pub fn seconds(&self) -> u64 { self.pause_ms / 1000 }
}
