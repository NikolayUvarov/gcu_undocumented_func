//! When the card's interrupt is listened to, and how long the driver waits with it (205-DRV-0196). No kernel here: host tests.
use crate::rings::TX_SLOTS;

/// Channel 0's interrupts taken: a frame received, a fatal bus error, and the summaries of the normal and the abnormal ones.
pub const ENABLED: u32 = 1 << 6 | 1 << 12 | 1 << 14 | 1 << 15;
/// With nothing under way: the link is read over MDIO every 500 ms, and that alone is timed.
pub const QUIET_MS: u32 = 100;
/// With work no interrupt tells of: frames held for a ring of the stack's that had no room, or a transmit ring half full.
pub const WORK_MS: u32 = 1;
/// Interrupts in a row that nothing explains before the driver goes back to asking the card by itself.
pub const EMPTY_RUN: u32 = 8;

pub fn wait_ms(held_for_ring: usize, sending: usize) -> u32 { if held_for_ring > 0 || sending >= TX_SLOTS / 2 { WORK_MS } else { QUIET_MS } }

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
