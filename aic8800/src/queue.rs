//! Received Ethernet frames kept until the station takes them, one after another in a ring of bytes (205-DRV-0197): the
//! length in two bytes, then the frame, never split over the ring's end.
use crate::data::{Received, ETHERNET_HEADER, FRAME_MAX};

const LENGTH: usize = 2;
/// In place of a length: nothing more before the ring's end.
const TO_THE_START: u16 = 0xFFFF;
/// The most of the ring one frame takes, what is left empty before the ring's end included.
pub const ONE: usize = 2 * (LENGTH + FRAME_MAX);

pub struct Queue<'b> { bytes: &'b mut [u8], head: usize, used: usize, count: usize, pub dropped: u32, pub most: usize }

impl<'b> Queue<'b> {
    pub fn new(bytes: &'b mut [u8]) -> Self { Self { bytes, head: 0, used: 0, count: 0, dropped: 0, most: 0 } }

    pub fn count(&self) -> usize { self.count }
    pub fn free(&self) -> usize { self.bytes.len() - self.used }
    pub fn clear(&mut self) { (self.head, self.used, self.count) = (0, 0, 0); }

    /// A frame to the end; one longer than Ethernet's, or one there is no room for, is dropped and counted.
    pub fn push(&mut self, frame: &Received<'_>) {
        let length = ETHERNET_HEADER + frame.payload.len();
        let (need, size) = (LENGTH + length, self.bytes.len());
        let mut at = self.head + self.used;
        if at >= size { at -= size; }
        // The free bytes are in one piece where the frames in use reach round the end.
        let skipped = if at + need > size { size - at } else { 0 };
        if length > FRAME_MAX || skipped + need > self.free() { self.dropped = self.dropped.saturating_add(1); return; }
        if skipped > 0 {
            if skipped >= LENGTH { self.bytes[at..at + LENGTH].copy_from_slice(&TO_THE_START.to_le_bytes()); }
            self.used += skipped;
            at = 0;
        }
        self.bytes[at..at + LENGTH].copy_from_slice(&(length as u16).to_le_bytes());
        frame.ethernet(&mut self.bytes[at + LENGTH..at + need]);
        self.used += need;
        self.count += 1;
        self.most = self.most.max(self.count);
    }

    /// The oldest frame; it stays until `drop_first`.
    pub fn first(&mut self) -> Option<&[u8]> {
        if self.count == 0 { return None; }
        let left = self.bytes.len() - self.head;
        if left < LENGTH || self.bytes[self.head..self.head + LENGTH] == TO_THE_START.to_le_bytes() { (self.head, self.used) = (0, self.used - left); }
        let at = self.head + LENGTH;
        Some(&self.bytes[at..at + self.length()])
    }

    /// Past the frame `first` gave.
    pub fn drop_first(&mut self) {
        if self.first().is_none() { return; }
        let taken = LENGTH + self.length();
        (self.head, self.used, self.count) = (self.head + taken, self.used - taken, self.count - 1);
        if self.head == self.bytes.len() { self.head = 0; }
        if self.count == 0 { self.clear(); }
    }

    fn length(&self) -> usize { u16::from_le_bytes([self.bytes[self.head], self.bytes[self.head + 1]]) as usize }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::{vec, vec::Vec};

    fn frame(payload: &[u8]) -> Received<'_> { Received { dst: [1; 6], src: [2; 6], transmitter: [3; 6], ethertype: [8, 0], payload, protected: true, vif: 0, sta: 0 } }

    #[test]
    fn the_ring_gives_back_what_was_put_in_order_whatever_the_lengths() {
        for size in [2 * ONE, 2 * ONE + 1, 5 * ONE + 7] {
            let mut bytes = vec![0u8; size];
            let mut queue = Queue::new(&mut bytes);
            let mut model: VecDeque<Vec<u8>> = VecDeque::new();
            let (mut seed, mut dropped) = (0x1234_5678u32, 0);
            let mut next = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
            for step in 0..200_000u32 {
                if next() % 100 < if step / 500 % 2 == 0 { 60 } else { 35 } {
                    let length = if next() % 3 == 0 { next() as usize % 1501 } else { next() as usize % 80 };
                    let payload = vec![step as u8; length];
                    let (before, room) = (queue.count(), queue.free());
                    queue.push(&frame(&payload));
                    if queue.count() > before {
                        let mut whole = vec![0u8; 14 + length];
                        frame(&payload).ethernet(&mut whole).unwrap();
                        model.push_back(whole);
                    } else { dropped += 1; assert!(room < ONE, "{room} bytes free, and {length} not taken"); }
                } else {
                    assert_eq!(queue.first().map(<[u8]>::to_vec), model.front().cloned());
                    queue.drop_first();
                    model.pop_front();
                }
                assert_eq!((queue.count(), queue.dropped), (model.len(), dropped));
            }
            assert!(dropped > 0 && queue.most > 8);
        }
    }

    #[test]
    fn a_frame_longer_than_ethernets_is_not_kept() {
        let mut bytes = vec![0u8; 3 * ONE];
        let mut queue = Queue::new(&mut bytes);
        queue.push(&frame(&vec![0; 1501]));
        assert_eq!((queue.count(), queue.dropped, queue.free()), (0, 1, 3 * ONE));
        queue.push(&frame(&vec![7; 1500]));
        assert_eq!(queue.first().map(<[u8]>::len), Some(1514));
    }
}
