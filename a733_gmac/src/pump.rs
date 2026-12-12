// The stack's frame ring served (idl/net.wit 1.2, 213-DRV-0130): held received frames go into it and the frames the
// stack queued there go to the card, so a visit of the stack costs no call while nothing moves. No kernel here: host tests.
use crate::rings::MAX_FRAME;

/// Received frames held for the stack at most.
pub const HELD: usize = crate::rings::RX_SLOTS;

// Stay responsive while replies are expected, then resume the quiet poll rate.
pub fn poll_ms(now: u64, last_traffic: Option<u64>) -> u32 {
    if last_traffic.is_some_and(|last| now.saturating_sub(last) < 12) { 1 } else { 5 }
}

/// The received frames the driver holds, oldest first; frame `i` is in `buffer[i * MAX_FRAME..]` the caller keeps.
pub struct Held { lengths: [usize; HELD], head: usize, count: usize }

impl Held {
    pub const fn new() -> Self { Self { lengths: [0; HELD], head: 0, count: 0 } }

    pub fn count(&self) -> usize { self.count }

    /// Keeps a received frame; false when HELD frames wait already or it is longer than MAX_FRAME.
    pub fn push(&mut self, buffer: &mut [u8], frame: &[u8]) -> bool {
        if self.count == HELD || frame.len() > MAX_FRAME || buffer.len() < HELD * MAX_FRAME { return false; }
        let slot = (self.head + self.count) % HELD;
        buffer[slot * MAX_FRAME..slot * MAX_FRAME + frame.len()].copy_from_slice(frame);
        self.lengths[slot] = frame.len(); self.count += 1;
        true
    }

    /// The oldest frame, left held.
    pub fn front<'a>(&self, buffer: &'a [u8]) -> Option<&'a [u8]> {
        if self.count == 0 { return None; }
        buffer.get(self.head * MAX_FRAME..self.head * MAX_FRAME + self.lengths[self.head])
    }

    /// Lets the oldest frame go.
    pub fn pop(&mut self) {
        if self.count != 0 { self.head = (self.head + 1) % HELD; self.count -= 1; }
    }
}

impl Default for Held { fn default() -> Self { Self::new() } }

/// The stack's ring as the driver uses it (libmind's netring::Ring, in shared.rs).
pub trait Shared {
    /// Queues a received frame; false while the ring is full.
    fn deliver(&self, frame: &[u8]) -> bool;
    /// The oldest frame to send: Some(Some(length)) one to send, Some(None) a slot that cannot be sent (no length, or a
    /// checksum asked of a card that completes none), None while nothing waits.
    fn take(&self, out: &mut [u8; MAX_FRAME]) -> Option<Option<usize>>;
}

/// The card's transmit side.
pub trait Card {
    /// Whether a frame can be queued now: the card running, its link up and a descriptor free.
    fn ready(&mut self) -> bool;
    /// Queues a frame to send; false if the card refused it.
    fn queue(&mut self, frame: &[u8]) -> bool;
}

/// What one pump moved: frames into the ring, frames to the card, and frames the stack queued that were dropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved { pub delivered: usize, pub sent: usize, pub dropped: usize }

/// Held frames into the ring while it has room, then the stack's frames to the card while the card is ready; a frame
/// the card cannot take yet stays in the ring.
pub fn pump(held: &mut Held, buffer: &[u8], shared: &impl Shared, card: &mut impl Card) -> Moved {
    let mut moved = Moved::default();
    while let Some(frame) = held.front(buffer) {
        if !shared.deliver(frame) { break; }
        held.pop(); moved.delivered += 1;
    }
    let mut out = [0u8; MAX_FRAME];
    for _ in 0..64 {
        if !card.ready() { break; }
        match shared.take(&mut out) {
            None => break,
            Some(Some(length)) if card.queue(&out[..length]) => moved.sent += 1,
            Some(_) => moved.dropped += 1,
        }
    }
    moved
}
