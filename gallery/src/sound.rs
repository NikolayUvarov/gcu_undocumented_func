//! A video's sound (267-APP-0283): its samples read from the file a piece at a time, changed to the gateway's rate, laid
//! nearer together or farther apart at another speed (267-APP-0402), and the device's queue kept filled with them; what was
//! heard of them, by the device's own clock.
use crate::output::{Output, BUFFER, FRAMES_PER_BUFFER, PRIME};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::fs::File;
use mind::movie::Track;
use mind::resample::Resampler;
use mind::stretch::Stretch;

/// The most memory a filter between two rates may take.
const QUOTA: usize = 8 << 20;
/// What is queued for the device: a picture may take so long to decode without the sound breaking off.
const AHEAD_MS: u64 = 400;
/// Bytes read from the file at a time.
const PART: usize = 16 << 10;

pub struct Sound {
    device: u32, rate: u32, resampler: Resampler, stretch: Stretch, output: Output,
    /// The sample read next, and the one the first of those written stands for; every one was read.
    next: u64, first: u64, ended: bool,
    bytes: Vec<u8>, stereo: Vec<i32>, made: Vec<i32>, /** At the device's rate, before another speed. */ even: Vec<i16>, pcm: Vec<i16>,
}

/// Where the sound is: heard up to a place, or over.
pub enum Heard { Upto(u64), Over }

impl Sound {
    pub fn new(track: &Track) -> Result<Self, String> {
        let device = match mind::audio::info() { Ok(info) if info.present => info.rate as u32, Ok(_) => return Err(String::from("no audio device")), Err(error) => return Err(format!("no audio: {:?}", error)) };
        let resampler = Resampler::new(track.rate, device, 2, QUOTA).map_err(|_| format!("{} Hz cannot be played", track.rate))?;
        Ok(Self { device, rate: track.rate, resampler, stretch: Stretch::new(device, 100), output: Output::new(), next: 0, first: 0, ended: true, bytes: Vec::new(), stereo: Vec::new(), made: Vec::new(), even: Vec::new(), pcm: Vec::new() })
    }

    /// What is queued is dropped.
    pub fn stop(&mut self) { let _ = mind::audio::stop(); self.pcm.clear(); self.output.written = 0; }

    /// Another speed, in per cent, from the next start on.
    pub fn speed(&mut self, percent: u32) { self.stretch.set(percent); }

    /// Goes on from a place, in microseconds.
    pub fn start(&mut self, us: u64) {
        self.stop();
        self.resampler.reset();
        self.stretch.seek(0);
        self.first = (us as u128 * self.rate as u128 / 1_000_000) as u64;
        (self.next, self.ended) = (self.first, false);
    }

    fn place(&self, played: u64) -> u64 { (self.first as u128 * 1_000_000 / self.rate as u128 + played as u128 * 10_000 * self.stretch.percent() as u128 / self.device as u128) as u64 }
    /// What of the video one of the device's buffers takes, in microseconds: it tells of whole ones.
    pub fn buffer(&self) -> u64 { FRAMES_PER_BUFFER * 10_000 * self.stretch.percent() as u64 / self.device as u64 }

    pub fn heard(&mut self) -> Heard {
        let queued = self.output.queued();
        if self.ended && self.pcm.is_empty() && queued == 0 { Heard::Over } else { Heard::Upto(self.place(self.output.written - queued)) }
    }

    /// Fills the queue; an error of the file or of the gateway ends the sound.
    pub fn feed(&mut self, track: &Track, file: &File) {
        let most = self.device as u64 * AHEAD_MS / 1000;
        loop {
            let queued = self.output.queued();
            if queued > most { return; }
            // With nothing queued several buffers are made before the device goes on.
            let want = if queued == 0 { PRIME } else { 1 } * BUFFER;
            while !self.ended && self.pcm.len() < want { self.make(track, file); }
            if self.pcm.is_empty() { return; }
            match self.output.write(&self.pcm, self.ended) {
                Ok(0) => return,
                Ok(done) => { self.pcm.drain(..done); }
                Err(error) => { mind::println!("[GALLERY] THE SOUND ENDS: {:?}", error); self.pcm.clear(); self.ended = true; }
            }
        }
    }

    // The next samples of the file, at the device's rate; at the end what the resampler still owes.
    fn make(&mut self, track: &Track, file: &File) {
        self.made.resize(PART, 0);
        let piece = track.from(self.next);
        let bytes = piece.map_or(0, |piece| (piece.len as usize).min(PART / track.block() * track.block()));
        self.bytes.resize(bytes, 0);
        let got = piece.map_or(0, |piece| file.read_at(piece.at as usize, &mut self.bytes).unwrap_or(0)) / track.block();
        if got == 0 {
            self.ended = true;
            loop { let made = self.resampler.finish(&mut self.made); if made == 0 { break; } self.keep(made); }
            if self.stretch.percent() != 100 { self.stretch.finish(&mut self.pcm); }
            return;
        }
        self.next += got as u64;
        self.stereo.clear();
        track.stereo(&self.bytes[..got * track.block()], &mut self.stereo);
        let mut taken = 0;
        while taken < self.stereo.len() {
            let (used, made) = self.resampler.process(&self.stereo[taken..], &mut self.made);
            taken += used * 2;
            self.keep(made);
            if (used, made) == (0, 0) { return; }
        }
    }

    // So many of the samples made, in 16 bits with rounding, at the speed asked for.
    fn keep(&mut self, made: usize) {
        let even = self.stretch.percent() == 100;
        let to = if even { &mut self.pcm } else { self.even.clear(); &mut self.even };
        to.extend(self.made[..made * 2].iter().map(|&sample| ((sample + 128) >> 8).clamp(-32_768, 32_767) as i16));
        if !even { self.stretch.take(&self.even, &mut self.pcm); }
    }

    pub fn underruns(&self) -> u32 { self.output.underruns }
}
