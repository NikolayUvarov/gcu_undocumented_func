//! The sound for the gateway as one stream over the files it joins (268-APP-0261): each file's frames changed to the
//! gateway's rate, one file after another with nothing between them, and at another speed than their own laid nearer
//! together or farther apart (268-APP-0403). Its places are in frames at the files' own speed. No system calls:
//! tests/play_host.rs runs it on the host.
use crate::level::Level;
use crate::source::Source;
use alloc::vec::Vec;
use mind::resample::{Error, Resampler};
use mind::stretch::Stretch;

/// Source frames decoded at a time.
const CHUNK: usize = 1024;

pub struct Stream {
    device: u32, quota: usize, rate: u32, resampler: Option<Resampler>, decoded: Vec<i32>, resampled: Vec<i32>,
    // Another rate's: given before its file is due, or the last one used, for the files that come back to it.
    spare: Option<(u32, Resampler)>,
    // What another speed is made of, and the samples of it just made.
    stretch: Stretch, even: Vec<i16>,
    /// 16-bit stereo samples made and not taken yet.
    pub pcm: Vec<i16>,
    // Frames at the files' own speed made since the start; the one the resampler's first frame stands for, and the frames it took since.
    made: u64, from: u64, fed: u64, ended: bool,
    // Frames given into `pcm` since the start.
    given: u64,
}

impl Stream {
    /// `quota`: bytes for the resampler of one rate.
    pub fn new(device: u32, quota: usize) -> Self {
        Self { device, quota, rate: 0, resampler: None, spare: None, decoded: alloc::vec![0; CHUNK * 2], resampled: Vec::new(), stretch: Stretch::new(device, 100), even: Vec::new(), pcm: Vec::new(), made: 0, from: 0, fed: 0, ended: true, given: 0 }
    }

    /// Drops what was made; the stream starts again with the next `begin`.
    pub fn clear(&mut self) { self.pcm.clear(); self.stretch.seek(0); (self.made, self.from, self.fed, self.ended, self.given) = (0, 0, 0, true, 0); }

    pub fn speed(&self) -> u32 { self.stretch.percent() }
    /// Another speed, in per cent, once it is cleared.
    pub fn set_speed(&mut self, percent: u32) { self.stretch.set(percent); }

    /// Where so many of the frames given out are, in frames at the files' own speed. The last ones are laid as they are, whatever the
    /// speed: once all are out, that is the sound's end (268-APP-0411).
    pub fn place(&self, given: u64) -> u64 { if self.ended && given >= self.given { self.made } else { (given * self.speed() as u64 / 100).min(self.made) } }

    /// Whether a file of `rate` needs a new filter, which takes a while to make.
    pub fn needs_filter(&self, rate: u32) -> bool {
        rate != self.device && (self.resampler.is_none() || rate != self.rate) && self.spare.as_ref().is_none_or(|(spare, _)| *spare != rate)
    }

    /// The device's rate and those whose filters it has: a file of one of them needs no new one. 0: none.
    pub fn rates(&self) -> [u32; 3] { [self.device, self.resampler.as_ref().map_or(0, |_| self.rate), self.spare.as_ref().map_or(0, |(rate, _)| *rate)] }

    /// The filter for a file of `rate` that comes next, made while the sound before it plays (268-APP-0388).
    pub fn give(&mut self, rate: u32, filter: Resampler) { self.spare = Some((rate, filter)); }

    /// A file of `rate` goes on from here: the place its first frame sounds at. At the rate of the file before it
    /// the same resampler goes on, as over one file; at another the sound so far is made to its end first.
    pub fn begin(&mut self, rate: u32) -> Result<u64, Error> {
        if !self.ended && rate == self.rate { return Ok(self.from + (self.fed * self.device as u64).div_ceil(rate as u64)); }
        self.flush();
        match &mut self.resampler {
            Some(resampler) if rate == self.rate => resampler.reset(),
            _ => {
                let mut other = match self.spare.take_if(|(spare, _)| *spare == rate) { Some((_, resampler)) => resampler, None => Resampler::new(rate, self.device, 2, self.quota)? };
                other.reset();
                // The filter used until now is kept: a list often goes back to its rate.
                if let Some(last) = self.resampler.replace(other).filter(|_| self.rate != self.device) { self.spare = Some((self.rate, last)); }
                self.rate = rate;
                self.resampled.resize((CHUNK * self.device as usize / rate.min(self.device) as usize + 64) * 2, 0);
            }
        }
        (self.from, self.fed, self.ended) = (self.made, 0, false);
        Ok(self.made)
    }

    /// Makes the next chunk of `source`'s sound, as loud as `levels` says for each of its streams; false when it has none left.
    pub fn feed(&mut self, source: &mut Source, levels: &[Level]) -> bool {
        let read = source.read(&mut self.decoded);
        if read == 0 { return false; }
        if let Some(level) = levels.get(source.link()) { level.apply(&mut self.decoded[..read * 2]); }
        let Some(resampler) = &mut self.resampler else { return false };
        let made = resampler.process(&self.decoded[..read * 2], &mut self.resampled).1;
        self.fed += read as u64;
        self.keep(made);
        true
    }

    /// The end of the last file: what is still owed is made.
    pub fn finish(&mut self) {
        if self.ended { return; }
        self.flush();
        let was = self.pcm.len();
        if self.speed() != 100 { self.stretch.finish(&mut self.pcm); }
        self.given += (self.pcm.len() - was) as u64 / 2;
    }

    // The end of what comes at one rate: what the resampler still owes.
    fn flush(&mut self) {
        if core::mem::replace(&mut self.ended, true) { return; }
        while let Some(made) = self.resampler.as_mut().map(|resampler| resampler.finish(&mut self.resampled)).filter(|&made| made > 0) { self.keep(made); }
    }

    /// The sound was made to its end.
    pub fn ended(&self) -> bool { self.ended }

    /// Frames at the files' own speed made since the start.
    pub fn made(&self) -> u64 { self.made }

    // The frames just made, as 16-bit samples with rounding.
    fn keep(&mut self, made: usize) {
        let (own, was) = (self.speed() == 100, self.pcm.len());
        let to = if own { &mut self.pcm } else { self.even.clear(); &mut self.even };
        to.extend(self.resampled[..made * 2].iter().map(|&sample| ((sample + 128) >> 8).clamp(-32_768, 32_767) as i16));
        if !own { self.stretch.take(&self.even, &mut self.pcm); }
        self.given += (self.pcm.len() - was) as u64 / 2;
        self.made += made as u64;
    }
}
