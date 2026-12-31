//! audio_gw's short pieces of sound (205-DRV-0171: tail.rs), as HDA's ring and the H5 codec's use it: a ring of whole
//! buffers, a DMA that fetches ahead of the place it shows, and clients that send pieces of every length with a little
//! or a lot queued. What the DMA took is the client's sound without a gap, and a client that comes late loses nothing.
//! The ring's bookkeeping here is the drivers' (`submit`, `play`, `update`); the DMA is a model, not a codec (MC-12.1).
#![allow(dead_code)]
#[path = "../audio_gw/src/kept.rs"]
mod kept;
#[path = "../audio_gw/src/tail.rs"]
mod tail;

use kept::BUFFER_BYTES;
use tail::{Tail, MARGIN};

const BUFFERS: usize = 32;
const RING: usize = BUFFERS * BUFFER_BYTES;

struct Ring { bytes: Vec<u8>, head: usize, queued: usize, played: usize, started: bool, tail: Tail, at: usize, fetched: usize, ahead: usize, heard: Vec<u8> }
impl Ring {
    // The DMA has read `ahead` bytes past the place it shows.
    fn new(ahead: usize) -> Self { Ring { bytes: vec![0; RING], head: 0, queued: 0, played: 0, started: false, tail: Tail::default(), at: 0, fetched: 0, ahead, heard: Vec::new() } }
    // `at` and `fetched` count from the start; the ring's place is their remainder.
    fn run(&mut self, bytes: usize) {
        if !self.started { return; }
        self.at += bytes;
        while self.fetched < self.at + self.ahead { self.heard.push(self.bytes[self.fetched % RING]); self.fetched += 1; }
    }
    fn update(&mut self) {
        if !self.started { return; }
        let now = self.at % RING / BUFFER_BYTES;
        while self.played != now {
            let from = self.played * BUFFER_BYTES;
            self.bytes[from..from + BUFFER_BYTES].fill(0);
            self.queued = self.queued.saturating_sub(1);
            self.tail.played(self.played);
            self.played = (self.played + 1) % BUFFERS;
        }
        if self.queued == 0 { self.head = (now + 1) % BUFFERS; }
    }
    fn play(&mut self, pcm: &[u8]) -> usize {
        let mut done = 0;
        while done + 4 <= pcm.len() {
            self.update();
            if let Some(place) = self.tail.take(BUFFERS, self.at % RING, (pcm.len() - done) & !3) {
                let take = place.len();
                self.bytes[place].copy_from_slice(&pcm[done..done + take]);
                done += take;
                continue;
            }
            if self.queued >= BUFFERS - 2 { break; }
            let (take, from) = ((pcm.len() - done).min(BUFFER_BYTES) & !3, self.head * BUFFER_BYTES);
            self.bytes[from..from + take].copy_from_slice(&pcm[done..done + take]);
            self.bytes[from + take..from + BUFFER_BYTES].fill(0);
            self.tail.queued(self.head, take);
            (self.head, self.queued, self.started) = ((self.head + 1) % BUFFERS, self.queued + 1, true);
            done += take;
        }
        done
    }
}

// Never a zero byte, so a gap shows.
fn sound(bytes: usize) -> Vec<u8> { (0..bytes).map(|n| (n % 251 + 1) as u8).collect() }

// `pcm` in pieces of `piece` bytes, sent while fewer than `lead` bytes wait; the DMA goes on by `step` between looks.
fn stream(pcm: &[u8], piece: usize, lead: usize, step: usize) -> Ring {
    let mut ring = Ring::new(MARGIN - 64);
    let mut fed = 0;
    while fed < pcm.len() {
        while fed < pcm.len() && fed < ring.at + lead {
            let n = ring.play(&pcm[fed..(fed + piece).min(pcm.len())]);
            if n == 0 { break; }
            fed += n;
        }
        ring.run(step);
    }
    for _ in 0..RING / step + 1 { ring.run(step); ring.update(); }
    ring
}

#[test]
fn pieces_of_any_length_are_heard_without_a_gap() {
    let pcm = sound(3 * RING);
    for frames in [1, 7, 48, 160, 441, 480, 512, 1000, 1023, 1024, 1025, 1500, 2048, 5000] {
        for lead in [2 * BUFFER_BYTES, 3 * BUFFER_BYTES + 100, 8 * BUFFER_BYTES, 2 * RING] {
            for step in [192, 960] {
                let ring = stream(&pcm, frames * 4, lead, step);
                // A first piece shorter than the margin starts the DMA too near to its end: the second is in the next buffer.
                let gap = if frames * 4 < MARGIN { BUFFER_BYTES - frames * 4 } else { 0 };
                let (first, rest) = ring.heard.split_at(frames * 4);
                let said = format!("{frames} frames a piece, {lead} bytes ahead, {step} a look");
                assert!(first == &pcm[..frames * 4] && rest[..gap].iter().all(|&b| b == 0), "the start: {said}");
                let (sound, after) = rest[gap..].split_at(pcm.len() - frames * 4);
                assert!(sound == &pcm[frames * 4..], "{said}");
                assert!(after.iter().all(|&b| b == 0), "silence after the last piece, nothing twice: {said}");
            }
        }
    }
}

// A piece put into the next buffer trusts, as before this change, that the DMA has not read that one yet: none ahead here.
#[test]
fn a_client_that_comes_late_has_gaps_but_loses_nothing() {
    let pcm = sound(RING);
    for (piece, pause) in [(1920, 2400), (1920, 5000), (400, 700), (6000, 9000)] {
        let mut ring = Ring::new(0);
        for part in pcm.chunks(piece) { assert_eq!(ring.play(part), part.len()); ring.run(pause); }
        for _ in 0..RING / 960 { ring.run(960); ring.update(); }
        let heard: Vec<u8> = ring.heard.iter().copied().filter(|&b| b != 0).collect();
        assert!(heard == pcm, "{piece} bytes every {pause}: each piece whole, in order, once");
    }
}

#[test]
fn a_piece_goes_on_only_where_the_dma_has_not_come() {
    let start = |buffer, bytes| { let mut t = Tail::default(); t.queued(buffer, bytes); t };
    assert_eq!(Tail::default().take(BUFFERS, 0, 400), None, "nothing queued");
    assert_eq!(start(3, 1920).take(BUFFERS, 0, 400), Some(3 * BUFFER_BYTES + 1920..3 * BUFFER_BYTES + 2320));
    assert_eq!(start(3, 4000).take(BUFFERS, 0, 400), Some(3 * BUFFER_BYTES + 4000..4 * BUFFER_BYTES), "to the buffer's end");
    assert_eq!(start(3, BUFFER_BYTES).take(BUFFERS, 0, 400), None, "full");
    let place = 3 * BUFFER_BYTES + 1920;
    assert!(start(3, 1920).take(BUFFERS, place - MARGIN, 400).is_some());
    assert_eq!(start(3, 1920).take(BUFFERS, place - MARGIN + 1, 400), None, "too near");
    assert_eq!(start(3, 1920).take(BUFFERS, place, 400), None, "there");
    assert_eq!(start(3, 1920).take(BUFFERS, place + 300, 400), None, "past it, in the same buffer");
    let mut t = start(3, 1920);
    t.played(2);
    assert!(t.take(BUFFERS, 0, 400).is_some());
    t.played(3);
    assert_eq!(t.take(BUFFERS, 0, 400), None, "played");
    assert_eq!(start(0, 1920).take(BUFFERS, RING - 100, 400), Some(1920..2320), "the DMA at the ring's end, the tail at its start");
    assert_eq!(start(0, 1920).take(BUFFERS, RING, 400), Some(1920..2320), "a place shown as the ring's length is its start");
}
