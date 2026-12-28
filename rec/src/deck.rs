//! A recording played back (269-APP-0271): its sound read a piece at a time, at half to twice its speed with its pitch
//! kept, from any place and from mark to mark. What it reads from is a trait: tests/rec_host.rs plays from memory.
use alloc::vec::Vec;
use mind::stretch::{Stretch, FASTEST, SLOWEST};

/// Where the sound comes from: left and right samples of the frames from `frame` on; how many frames there were.
pub trait Sound { fn read(&mut self, frame: u64, out: &mut [i16]) -> usize; }

/// The speeds a key steps through, in per cent.
pub const STEP: u32 = 25;
/// The frames read at a time.
const CHUNK: usize = 2048;
/// Going back to a mark from so soon after it goes to the one before.
const NEAR_MS: u64 = 1500;

pub struct Deck {
    rate: u32, frames: u64,
    // The next frame to read, and the samples made and not taken by the device yet.
    at: u64, stretch: Stretch, chunk: Vec<i16>, pcm: Vec<i16>, ended: bool,
}

impl Deck {
    pub fn new(rate: u32, frames: u64) -> Self {
        Self { rate, frames, at: 0, stretch: Stretch::new(rate, 100), chunk: alloc::vec![0; CHUNK * 2], pcm: Vec::new(), ended: false }
    }

    /// Makes the sound for the device: `want` samples or more are ready then, unless the recording ends before.
    pub fn make(&mut self, sound: &mut impl Sound, want: usize) {
        while self.pcm.len() < want && !self.ended {
            let most = CHUNK.min((self.frames - self.at) as usize);
            let got = if most == 0 { 0 } else { sound.read(self.at, &mut self.chunk[..most * 2]) };
            self.at += got as u64;
            if got == 0 { self.stretch.finish(&mut self.pcm); self.ended = true; } else { self.stretch.take(&self.chunk[..got * 2], &mut self.pcm); }
        }
    }

    /// The samples ready, and whether none follow them.
    pub fn ready(&self) -> (&[i16], bool) { (&self.pcm, self.ended) }

    /// The device took the first `samples` of them.
    pub fn taken(&mut self, samples: usize) { self.pcm.drain(..samples); }

    /// Everything was given to the device.
    pub fn done(&self) -> bool { self.ended && self.pcm.is_empty() }

    /// The place heard now, in milliseconds, when the device has `queued` frames still to play.
    pub fn ms(&self, queued: u64) -> u64 {
        let owed = (queued + self.pcm.len() as u64 / 2) * self.stretch.percent() as u64 / 100;
        self.stretch.position().min(self.frames).saturating_sub(owed) * 1000 / self.rate as u64
    }

    pub fn length(&self) -> u64 { self.frames * 1000 / self.rate as u64 }
    pub fn percent(&self) -> u32 { self.stretch.percent() }

    /// Goes on from `ms`: what was made and not played is dropped.
    pub fn seek(&mut self, ms: u64) {
        self.at = (ms * self.rate as u64 / 1000).min(self.frames);
        self.stretch.seek(self.at);
        self.pcm.clear();
        self.ended = false;
    }

    /// A step faster or slower, from the place `ms` heard now on.
    pub fn speed(&mut self, faster: bool, ms: u64) -> u32 {
        let percent = if faster { self.percent() + STEP } else { self.percent() - STEP };
        self.stretch.set(percent.clamp(SLOWEST, FASTEST));
        self.seek(ms);
        self.percent()
    }
}

/// The mark after `ms`, or the one before it: the start is before every one.
pub fn mark(marks: &[u64], ms: u64, next: bool) -> Option<u64> {
    if next { marks.iter().copied().filter(|&at| at > ms).min() } else { Some(marks.iter().copied().filter(|&at| at + NEAR_MS <= ms).max().unwrap_or(0)) }
}
