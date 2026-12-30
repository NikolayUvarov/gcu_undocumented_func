//! A recording in FLAC read from its file a window at a time (269-APP-0272), for `rec`'s list: what the file is by its
//! head, where the last whole block of one whose stop never came ends, and its sound from any place. What it reads from
//! is a trait: tests/rec_host.rs has the file in memory.
use crate::deck::Sound;
use crate::wav::{Format, State};
use alloc::vec::Vec;
use mind::flac::{Block, Frames, Info};
use mind::flacenc::{head, Whole, HEADER, LONGEST};

/// Bytes read at a time: a block that begins in the first half of them is whole in them.
const WINDOW: usize = 40 << 10;
const _: () = assert!(LONGEST <= WINDOW / 2);
/// How far from the end the last whole block is looked for: a cut spoils a second at most, 192 KB.
const SPOILT: u64 = 1 << 20;

/// The bytes of a file: as many of those from `at` on as `out` takes, or fewer at its end.
pub trait Bytes { fn read(&self, at: u64, out: &mut [u8]) -> usize; }

/// What a file is, from its first bytes and its size: `rec`'s own streams have nothing but STREAMINFO before the sound.
pub fn state(first: &[u8], size: u64) -> State {
    if size == 0 { return State::Empty; }
    let Some(first) = first.get(..HEADER) else { return State::Other };
    let Some(info) = Info::read(first).filter(|info| info.bits == 16 && info.channels <= 2) else { return State::Other };
    let format = Format { rate: info.rate, channels: info.channels as u16 };
    let shortest = u32::from_be_bytes([0, first[12], first[13], first[14]]);
    if first != head(info.rate, format.channels, &Whole { frames: info.total, shortest, longest: info.max_frame, md5: info.md5 }) { return State::Other; }
    // Only a stop writes the samples' MD5.
    if size == HEADER as u64 { State::Empty } else if info.total == 0 || info.md5 == [0; 16] { State::Cut(format, info.total) } else { State::Whole(format, info.total) }
}

pub struct Reader<B> {
    bytes: B, size: u64, frames: Frames,
    // The part of the file held, from `base` on; where the next block is looked for.
    window: Vec<u8>, base: u64, next: u64,
    // The block whose sound is there, and the frame it was asked for at: before the block's first where one is damaged.
    block: Option<Block>, from: u64,
}

impl<B: Bytes> Reader<B> {
    /// None: not a stream `rec` wrote.
    pub fn open(bytes: B, size: u64) -> Option<Self> {
        let mut first = [0; HEADER];
        if bytes.read(0, &mut first) < HEADER || state(&first, size) == State::Other { return None; }
        let frames = Frames::new(Info::read(&first)?, 1 << 20).ok()?;
        Some(Self { bytes, size, frames, window: Vec::new(), base: 0, next: HEADER as u64, block: None, from: 0 })
    }

    /// The end of the last whole block, and the frames up to it: what can be kept of a recording cut short. None: there is
    /// no whole block near its end, or it cannot be read.
    pub fn last(&mut self) -> Option<(u64, u64)> {
        let mut from = self.size;
        while from > (self.size.saturating_sub(SPOILT)).max(HEADER as u64) {
            // By half a window at a time, as a block may begin in one half and end in the other.
            from = from.saturating_sub(WINDOW as u64 / 2).max(HEADER as u64);
            if !self.hold(from) { return None; }
            let (mut at, mut last) = (0, None);
            while let Some((_, block, end)) = self.frames.find(&self.window, at, self.window.len()) { (at, last) = (end, Some((from + end as u64, block.first + block.samples as u64))); }
            if last.is_some() { return last; }
        }
        None
    }

    // The window from `at` on; false when it cannot be read.
    fn hold(&mut self, at: u64) -> bool {
        let want = WINDOW.min(self.size.saturating_sub(at) as usize);
        self.window.resize(want, 0);
        let got = self.bytes.read(at, &mut self.window);
        self.window.truncate(got);
        self.base = at;
        got == want
    }

    // The next whole block; what is damaged before it is passed over.
    fn step(&mut self) -> bool {
        self.block = None;
        while self.next < self.size {
            let ends = self.base + self.window.len() as u64;
            // What begins here may go on past the window.
            if (self.next < self.base || self.next + LONGEST as u64 > ends && ends < self.size) && !self.hold(self.next) { break; }
            let (from, held) = ((self.next - self.base) as usize, self.window.len());
            if let Some((_, block, end)) = self.frames.find(&self.window, from, held) {
                (self.next, self.block) = (self.base + end as u64, Some(block));
                return true;
            }
            // One that begins in the window's last part may be whole, and is looked for again.
            self.next = if self.base + held as u64 >= self.size { self.size } else { self.next.max(self.base + (held - LONGEST) as u64) + 1 };
        }
        false
    }

    // The block that has `frame`, or the first whole one after it: halving the bytes by the blocks' own numbers, then
    // from block to block.
    fn find(&mut self, frame: u64) -> bool {
        let (mut low, mut high) = (HEADER as u64, self.size);
        while high.saturating_sub(low) > WINDOW as u64 {
            let middle = low + (high - low) / 2;
            if !self.hold(middle) { return false; }
            match self.frames.find(&self.window, 0, self.window.len()) {
                Some((at, block, _)) if block.first <= frame => low = middle + at as u64,
                _ => high = middle,
            }
        }
        self.next = low;
        while self.step() { if self.block.is_some_and(|block| end(block) > frame) { return true; } }
        false
    }
}

fn end(block: Block) -> u64 { block.first + block.samples as u64 }

impl<B: Bytes> Sound for Reader<B> {
    fn read(&mut self, frame: u64, out: &mut [i16]) -> usize {
        if !self.block.is_some_and(|block| (self.from..end(block)).contains(&frame)) {
            let there = if self.block.is_some_and(|block| end(block) == frame) { self.step() } else { self.find(frame) };
            if !there { self.block = None; return 0; }
            self.from = frame;
        }
        let Some(block) = self.block else { return 0 };
        // Where a block is damaged there is silence, and what follows is heard in its place.
        if frame < block.first {
            let count = (block.first - frame).min(out.len() as u64 / 2) as usize;
            out[..count * 2].fill(0);
            return count;
        }
        let from = (frame - block.first) as usize;
        let count = (block.samples - from).min(out.len() / 2);
        let (left, right) = (self.frames.samples(0), self.frames.samples(self.frames.info().channels as usize - 1));
        for (pair, (&l, &r)) in out.chunks_exact_mut(2).zip(left[from..].iter().zip(&right[from..])) { (pair[0], pair[1]) = (l as i16, r as i16); }
        count
    }
}
