//! When the card's interrupt is listened to, and how long the driver waits with it (205-DRV-0196). No kernel here: host tests.
use crate::rings::{RX_SLOTS, TX_SLOTS};

/// Channel 0's interrupts taken: a frame received, a fatal bus error, and the summaries of the normal and the abnormal ones.
pub const ENABLED: u32 = 1 << 6 | 1 << 12 | 1 << 14 | 1 << 15;
/// With nothing under way: the link is read over MDIO every 500 ms, and that alone is timed.
pub const QUIET_MS: u32 = 100;
/// With work no interrupt tells of: frames held for a ring of the stack's that had no room, a transmit ring half full, or a stream.
pub const WORK_MS: u32 = 1;
/// The frames received are counted over this long, and the count says whether a stream runs.
pub const WINDOW_MS: u64 = 2;
/// Frames in a window: from here on they come more than one a wake, so an interrupt each would only cost.
pub const STREAM: usize = 8;
/// From here on a millisecond's frames could fill the receive ring, and the pass itself takes many at once.
pub const FLOOD: usize = RX_SLOTS / 2;
/// Interrupts in a row that nothing explains before the driver goes back to asking the card by itself.
pub const EMPTY_RUN: u32 = 8;

pub fn wait_ms(held_for_ring: usize, sending: usize, stream: bool) -> u32 { if held_for_ring > 0 || sending >= TX_SLOTS / 2 || stream { WORK_MS } else { QUIET_MS } }

/// Whether the line stays quiet for a stream: the card is then read every WORK_MS, and rings again once the stream thins or floods.
#[derive(Default)]
pub struct Stream { since: u64, frames: usize, runs: bool }
impl Stream {
    pub const fn new() -> Self { Self { since: 0, frames: 0, runs: false } }
    /// A pass at `now` read `frames`: whether a stream runs.
    pub fn pass(&mut self, now: u64, frames: usize) -> bool {
        self.frames += frames;
        let spent = now.saturating_sub(self.since);
        if spent >= WINDOW_MS {
            // A window left open by a long wait says nothing of a rate: only its own share counts.
            let share = (self.frames as u64 * WINDOW_MS / spent) as usize;
            self.runs = (STREAM..FLOOD).contains(&share);
            (self.since, self.frames) = (now, 0);
        }
        self.runs
    }
}

/// The line's account: what the card's status said since the line was last let through.
#[derive(Default)]
pub struct Line { seen: u32, run: u32 }
impl Line {
    pub const fn new() -> Self { Self { seen: 0, run: 0 } }
    /// A pass read `status` and cleared it: an interrupt already on its way finds nothing more, and is explained by this.
    pub fn pass(&mut self, status: u32) { self.seen |= status & ENABLED; }
    /// The line rang, and the pass after it is over: whether it may ring again.
    pub fn rang(&mut self) -> bool {
        self.run = if core::mem::take(&mut self.seen) == 0 { self.run + 1 } else { 0 };
        self.run < EMPTY_RUN
    }
}
