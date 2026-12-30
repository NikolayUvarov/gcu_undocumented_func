//! audio_gw's kept capture (kept.rs; 000-DRV-0066, 205-DRV-0164): the copy a reader reads from, and the gateway's place
//! in a ring the device writes round and round, against a device of numbered buffers. What a late reader and a late
//! gateway lose, that it is said, and said once; that nothing of an ended capture is left.
#[path = "../audio_gw/src/kept.rs"]
mod kept;
use kept::{Follower, Kept, Overflow, BUFFER_BYTES};

const SLOTS: usize = 16;
const BUFFER_MS: u64 = 21; // 1024 frames at 48 kHz
const RING_MS: u64 = 341;

fn copy(buffers: usize) -> Kept { Kept::new(Box::leak(vec![0u8; buffers * BUFFER_BYTES].into_boxed_slice())) }

// The device: buffer k of the capture is filled with its number, in slot k % SLOTS; the one being written is spoilt.
struct Device { ring: Vec<u8>, written: u32 }
impl Device {
    fn new() -> Self { Self { ring: vec![0; SLOTS * BUFFER_BYTES], written: 0 } }
    fn write(&mut self, buffers: u32) {
        for _ in 0..buffers {
            let at = self.written as usize % SLOTS * BUFFER_BYTES;
            for word in self.ring[at..at + BUFFER_BYTES].chunks_exact_mut(4) { word.copy_from_slice(&self.written.to_le_bytes()); }
            self.written += 1;
            let at = self.at() * BUFFER_BYTES;
            self.ring[at..at + BUFFER_BYTES].fill(0xFF);
        }
    }
    fn at(&self) -> usize { self.written as usize % SLOTS }
}

struct Bench { device: Device, follower: Follower, kept: Kept, now: u64 }
impl Bench {
    fn new(buffers: usize) -> Self {
        let mut b = Self { device: Device::new(), follower: Follower::default(), kept: copy(buffers), now: 1000 };
        b.start();
        b
    }
    fn start(&mut self) { self.kept.start(self.now); self.follower.start(self.now); }
    // `buffers` more captured, then the gateway looks.
    fn look(&mut self, buffers: u32) {
        self.device.write(buffers);
        self.now += buffers as u64 * BUFFER_MS;
        self.follower.follow(&self.device.ring, self.device.at(), self.now, RING_MS, &mut self.kept);
    }
    fn read(&mut self, buffers: usize) -> (Vec<u32>, bool) {
        let mut out = vec![0u8; buffers * BUFFER_BYTES];
        let (bytes, lost) = self.kept.read(&mut out, self.now);
        assert_eq!(bytes % BUFFER_BYTES, 0);
        (out[..bytes].chunks_exact(BUFFER_BYTES).map(|b| {
            let k = u32::from_le_bytes(b[..4].try_into().unwrap());
            assert!(b.chunks_exact(4).all(|w| w == k.to_le_bytes()), "buffer {k} is whole");
            k
        }).collect(), lost)
    }
}

#[test]
fn a_reader_in_time_gets_every_buffer_once_in_order() {
    let mut b = Bench::new(8);
    let mut got = Vec::new();
    for step in 0..500u32 {
        b.look(step % 5);
        let (buffers, lost) = b.read(3 + step as usize % 4);
        assert!(!lost);
        got.extend(buffers);
    }
    assert_eq!(got, (0..got.len() as u32).collect::<Vec<_>>());
    assert!(got.len() as u32 + 8 >= b.device.written);
    assert_eq!(b.kept.untold(), None);
}

#[test]
fn a_reader_late_by_more_than_the_ring_loses_nothing() {
    let mut b = Bench::new(256);
    for _ in 0..250 { b.look(1); } // 5.2 s, 15 rings
    let (got, lost) = b.read(256);
    assert_eq!((got, lost), ((0..250).collect(), false));
    assert_eq!(b.kept.untold(), None);
}

#[test]
fn a_reader_later_than_the_copy_loses_what_came_after_it_and_is_told_once() {
    let mut b = Bench::new(32);
    for _ in 0..100 { b.look(1); }
    let told = b.kept.untold().expect("the overflow is told");
    assert_eq!(told, Overflow { ring_ms: RING_MS, looked_ms: BUFFER_MS, asked_ms: 47 * BUFFER_MS, kept: 32, room: 32 });
    b.look(1);
    assert_eq!(b.kept.untold(), None, "once until the reader asks again");
    let (got, lost) = b.read(64);
    assert_eq!((got, lost), ((0..32).collect(), true), "the oldest are kept");
    b.look(1);
    let (got, lost) = b.read(64);
    assert!(!lost, "one gap is one overflow");
    assert_eq!(got, (88..102).collect::<Vec<_>>(), "then the ring's latest, without the two next to the device");
    for _ in 0..100 { b.look(1); }
    assert!(b.kept.untold().is_some(), "the next overflow is told again");
}

#[test]
fn a_gateway_late_by_a_ring_says_so_though_the_position_looks_near() {
    let mut b = Bench::new(64);
    b.look(3);
    b.look(SLOTS as u32 + 1); // the position moved by one
    assert_eq!(b.kept.untold().map(|o| o.looked_ms), Some(17 * BUFFER_MS));
    let (got, lost) = b.read(64);
    assert!(lost);
    assert_eq!(got, [0, 1, 2].into_iter().chain(6..20).collect::<Vec<_>>());
}

#[test]
fn a_ring_filled_to_its_last_buffer_is_an_overflow() {
    let mut b = Bench::new(64);
    b.look(SLOTS as u32 - 2);
    assert_eq!(b.read(64), ((0..14).collect(), false));
    b.look(SLOTS as u32 - 1);
    let (got, lost) = b.read(64);
    assert!(lost, "the device may already be in the oldest");
    assert_eq!(got, (15..29).collect::<Vec<_>>());
}

#[test]
fn a_capture_that_ended_leaves_nothing() {
    let mut b = Bench::new(32);
    for _ in 0..100 { b.look(1); }
    b.kept.clear();
    assert_eq!(b.read(64), (vec![], false));
    assert_eq!(b.kept.untold(), None);
    b.device = Device::new();
    b.start();
    b.look(4);
    assert_eq!(b.read(64), ((0..4).collect(), false), "the next capture starts with its own first buffer");
}

#[test]
fn a_read_smaller_than_a_buffer_takes_none() {
    let mut b = Bench::new(8);
    b.look(2);
    let mut out = vec![0u8; BUFFER_BYTES - 1];
    assert_eq!(b.kept.read(&mut out, b.now), (0, false));
    assert_eq!(b.read(8).0, [0, 1]);
}
