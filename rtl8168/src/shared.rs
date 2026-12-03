// The stack's frame ring (libmind's netring) as the pump's Shared; crate::netring is libmind's, or a host test's copy.
use crate::netring::{Ring, FRAME_MAX};
use crate::pump::Shared;
use crate::rings::MAX_FRAME;

// A frame the card takes fits a slot of the stack's ring, and a slot's frame fits the card.
const _: () = assert!(MAX_FRAME == FRAME_MAX);

impl Shared for Ring {
    fn deliver(&self, frame: &[u8]) -> bool { Ring::deliver(self, frame) }
    // This card completes no checksum (it offers no offload): a slot that asks for one is not sent.
    fn take(&self, out: &mut [u8; MAX_FRAME]) -> Option<Option<usize>> {
        self.take_sent(out).map(|frame| (frame.len != 0 && frame.start == 0 && frame.offset == 0).then_some(frame.len))
    }
}
