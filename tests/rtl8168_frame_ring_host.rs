//! Host tests of rtl8168's frame ring service (213-DRV-0130): the held received frames, and the pump between them, the
//! card and the stack's ring (libmind's netring, the file the stack uses).
#[path = "../libmind/src/netring.rs"]
mod netring;
#[path = "../rtl8168/src/rings.rs"]
#[allow(dead_code)]
mod rings;
#[path = "../rtl8168/src/pump.rs"]
mod pump;
#[path = "../rtl8168/src/shared.rs"]
mod shared;

use netring::{Ring, BYTES, SLOTS};
use pump::{pump, Card, Held, Moved, HELD};
use rings::{Rings, DMA_BYTES, MAX_FRAME};
use std::alloc::{alloc_zeroed, dealloc, Layout};

#[repr(align(4096))]
struct Region([u8; BYTES]);

fn region() -> Box<Region> { Box::new(Region([0; BYTES])) }
fn shared_ring(region: &mut Region) -> Ring { let r = unsafe { Ring::new(region.0.as_mut_ptr()) }; r.reset(); r }
fn frame(n: u8, len: usize) -> Vec<u8> { (0..len).map(|i| n.wrapping_add(i as u8)).collect() }
fn buffer() -> Vec<u8> { vec![0; HELD * MAX_FRAME] }

// A card that takes frames while its link is up and it has room, and records them.
struct Fake { link: bool, room: usize, refuse: bool, sent: Vec<Vec<u8>> }
impl Fake { fn new(room: usize) -> Self { Self { link: true, room, refuse: false, sent: Vec::new() } } }
impl Card for Fake {
    fn ready(&mut self) -> bool { self.link && self.room > 0 }
    fn queue(&mut self, frame: &[u8]) -> bool {
        if self.refuse { return false; }
        self.room -= 1; self.sent.push(frame.to_vec()); true
    }
}

// The card's real descriptor rings in host memory, as the driver's Transmit queues to them.
struct Dma { base: *mut u8, rings: Rings }
impl Dma {
    fn new() -> Self {
        let base = unsafe { alloc_zeroed(Layout::from_size_align(DMA_BYTES, 256).unwrap()) };
        assert!(!base.is_null());
        let rings = unsafe { Rings::initialize(base, DMA_BYTES, 0x1200_0000).unwrap() };
        Self { base, rings }
    }
}
impl Drop for Dma { fn drop(&mut self) { unsafe { dealloc(self.base, Layout::from_size_align(DMA_BYTES, 256).unwrap()) } } }
impl Card for Dma {
    fn ready(&mut self) -> bool { self.rings.tx_pending() < rings::SLOTS }
    fn queue(&mut self, frame: &[u8]) -> bool { self.rings.send(frame).is_ok() }
}

#[test]
fn held_frames_keep_their_order_and_one_past_the_limit_is_refused() {
    let (mut held, mut buffer) = (Held::new(), buffer());
    for round in 0..3u8 {
        for n in 0..HELD as u8 { assert!(held.push(&mut buffer, &frame(round * 40 + n, 60 + n as usize))); }
        assert!(!held.push(&mut buffer, &frame(99, 60)));
        assert_eq!(held.count(), HELD);
        for n in 0..HELD as u8 {
            assert_eq!(held.front(&buffer), Some(&frame(round * 40 + n, 60 + n as usize)[..]));
            held.pop();
        }
        assert_eq!(held.front(&buffer), None);
    }
    assert!(!held.push(&mut buffer, &frame(1, MAX_FRAME + 1)));
    assert!(held.push(&mut buffer, &frame(1, MAX_FRAME)));
}

#[test]
fn held_frames_go_into_the_ring_in_order_and_a_full_ring_keeps_the_rest() {
    let mut region = region();
    let ring = shared_ring(&mut region);
    let (mut held, mut buffer, mut card) = (Held::new(), buffer(), Fake::new(0));
    for n in 0..(SLOTS - 10) as u8 { assert!(ring.deliver(&frame(200, 60 + n as usize))); }
    for n in 0..HELD as u8 { assert!(held.push(&mut buffer, &frame(n, 64 + n as usize))); }
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card), Moved { delivered: 10, sent: 0, dropped: 0 });
    assert_eq!(held.count(), HELD - 10);
    let mut out = [0u8; MAX_FRAME];
    for n in 0..(SLOTS - 10) as u8 {
        let got = ring.receive(&mut out).unwrap();
        assert_eq!(&out[..got.len], &frame(200, 60 + n as usize)[..]);
    }
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card), Moved { delivered: HELD - 10, sent: 0, dropped: 0 });
    for n in 0..HELD as u8 {
        let got = ring.receive(&mut out).unwrap();
        assert_eq!(&out[..got.len], &frame(n, 64 + n as usize)[..]);
    }
    assert!(ring.receive(&mut out).is_none());
    assert_eq!(held.count(), 0);
}

#[test]
fn frames_the_stack_queued_go_to_the_card_in_order() {
    let mut region = region();
    let ring = shared_ring(&mut region);
    let (mut held, buffer, mut card) = (Held::new(), buffer(), Fake::new(64));
    let frames: Vec<Vec<u8>> = (0..5).map(|n| frame(n, 60 + 300 * n as usize)).collect();
    for f in &frames { assert!(ring.send(f, 0, 0)); }
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card), Moved { delivered: 0, sent: 5, dropped: 0 });
    assert_eq!(card.sent, frames);
    assert!(!ring.sending());
}

#[test]
fn a_card_not_ready_leaves_the_frames_in_the_ring_for_the_next_pump() {
    let mut region = region();
    let ring = shared_ring(&mut region);
    let (mut held, buffer, mut card) = (Held::new(), buffer(), Fake::new(2));
    let frames: Vec<Vec<u8>> = (0..5).map(|n| frame(n, 100)).collect();
    for f in &frames { assert!(ring.send(f, 0, 0)); }
    card.link = false;
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card), Moved::default());
    assert!(ring.sending());
    card.link = true;
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card).sent, 2);
    assert!(ring.sending());
    card.room = 10;
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card).sent, 3);
    assert_eq!(card.sent, frames);
    assert!(!ring.sending());
}

#[test]
fn a_slot_asking_for_a_checksum_or_refused_by_the_card_is_dropped_and_the_next_sent() {
    let mut region = region();
    let ring = shared_ring(&mut region);
    let (mut held, buffer, mut card) = (Held::new(), buffer(), Fake::new(64));
    assert!(ring.send(&frame(1, 80), 34, 16));
    assert!(ring.send(&frame(2, 90), 0, 0));
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card), Moved { delivered: 0, sent: 1, dropped: 1 });
    assert_eq!(card.sent, vec![frame(2, 90)]);
    card.refuse = true;
    assert!(ring.send(&frame(3, 90), 0, 0));
    assert_eq!(pump(&mut held, &buffer, &ring, &mut card), Moved { delivered: 0, sent: 0, dropped: 1 });
    assert!(!ring.sending());
}

#[test]
fn the_cards_descriptor_rings_take_the_stacks_frames_until_they_are_full() {
    let mut region = region();
    let ring = shared_ring(&mut region);
    let (mut held, buffer, mut dma) = (Held::new(), buffer(), Dma::new());
    // A frame shorter than Ethernet's header is refused by the card and dropped; the full-size one is sent.
    assert!(ring.send(&frame(7, 10), 0, 0));
    assert!(ring.send(&frame(8, MAX_FRAME), 0, 0));
    assert_eq!(pump(&mut held, &buffer, &ring, &mut dma), Moved { delivered: 0, sent: 1, dropped: 1 });
    assert_eq!(dma.rings.tx_pending(), 1);
    let mut sent = 1;
    while sent < rings::SLOTS {
        let batch = (rings::SLOTS - sent).min(SLOTS);
        for n in 0..batch { assert!(ring.send(&frame(n as u8, 60), 0, 0)); }
        assert_eq!(pump(&mut held, &buffer, &ring, &mut dma).sent, batch);
        sent += batch;
    }
    assert_eq!(dma.rings.tx_pending(), rings::SLOTS);
    assert!(ring.send(&frame(9, 60), 0, 0));
    assert_eq!(pump(&mut held, &buffer, &ring, &mut dma), Moved::default());
    assert!(ring.sending());
}
