// The stack's frame ring served over a FullMAC radio (net.wit 1.2, 205-NET-0149): the frames held for the stack go into it and the
// stack's own go to the radio, so that a frame costs the stack no call. No kernel here: host tests.
use crate::fullmac::{Radio, Station};
use crate::netring::{Ring, FRAME_MAX, SLOTS};
use alloc::vec::Vec;
use dot11::station::{State, ETHERNET_MAX};
use dot11::Error;

/// The stack's frames handed to the radio in one turn at most: its events and received frames wait meanwhile.
pub const SEND_FRAMES: usize = 8;
/// A ring without a kick for this long is not served: received frames go back to `receive` (net.wit 1.2).
pub const IDLE_MS: u64 = 1000;

/// Frames received for the stack, oldest first, until it asks or its ring has room.
pub struct Queue<const N: usize> { frames: Vec<u8>, lens: [usize; N], head: usize, count: usize }

impl<const N: usize> Queue<N> {
    pub fn new() -> Self { Self { frames: alloc::vec![0; N * ETHERNET_MAX], lens: [0; N], head: 0, count: 0 } }
    pub fn count(&self) -> usize { self.count }
    pub fn push(&mut self, frame: &[u8]) -> bool {
        if self.count == N { return false; }
        let at = (self.head + self.count) % N;
        self.frames[at * ETHERNET_MAX..at * ETHERNET_MAX + frame.len()].copy_from_slice(frame);
        self.lens[at] = frame.len();
        self.count += 1;
        true
    }
    fn front(&self) -> Option<&[u8]> { (self.count > 0).then(|| &self.frames[self.head * ETHERNET_MAX..self.head * ETHERNET_MAX + self.lens[self.head]]) }
    fn drop_front(&mut self) { self.head = (self.head + 1) % N; self.count -= 1; }
    pub fn pop(&mut self, out: &mut [u8; ETHERNET_MAX]) -> Option<usize> {
        let front = self.front()?;
        let len = front.len();
        out[..len].copy_from_slice(front);
        self.drop_front();
        Some(len)
    }
    /// Its frames into the ring while that has room; what has none stays here.
    pub fn deliver(&mut self, ring: &Ring) -> usize {
        let mut moved = 0;
        while self.front().is_some_and(|frame| ring.deliver(frame)) { self.drop_front(); moved += 1; }
        moved
    }
}

/// Every frame the stack queued, let go unsent: a new link is up, and they were meant for the network before it.
pub fn forget(ring: &Ring) -> usize {
    let mut out = [0u8; FRAME_MAX];
    (0..SLOTS).take_while(|_| ring.take_sent(&mut out).is_some()).count()
}

/// What a turn did with the stack's frames: `sent` to the radio or held behind a busy one, `dropped`, and `gone` once the radio did not answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sent { pub sent: usize, pub dropped: usize, pub gone: bool }

/// The stack's frames from the ring to the radio. Once the radio is busy the rest waits in the ring; without a link all of them are
/// dropped, as a later link may be another network's.
pub fn send(ring: &Ring, station: &mut Station, now: u64, radio: &mut dyn Radio) -> Sent {
    let (mut out, mut result) = ([0u8; FRAME_MAX], Sent::default());
    if station.state() != State::Joined { result.dropped = forget(ring); return result; }
    for _ in 0..SEND_FRAMES {
        if station.holding() > 0 { break; }
        let Some(frame) = ring.take_sent(&mut out) else { break };
        // No length, or a checksum asked of a card that completes none.
        if frame.len == 0 || frame.start != 0 || frame.offset != 0 { result.dropped += 1; continue; }
        match station.send(&out[..frame.len], now, radio) {
            Ok(()) => result.sent += 1,
            Err(Error::NoDevice) => { result.dropped += 1; result.gone = true; break; }
            Err(_) => result.dropped += 1,
        }
    }
    result
}
