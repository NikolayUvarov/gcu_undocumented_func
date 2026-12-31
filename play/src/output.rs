//! The gateway's queue as its free buffers tell it (`audio.wit`'s wait): `play`'s, and `rec`'s through `#[path]`
//! (269-APP-0271). What has played is what was written less what is queued, by the device's own clock.

/// Frames in one of the gateway's buffers, 4096 bytes of 16-bit stereo, and its samples.
pub const FRAMES_PER_BUFFER: u64 = 1024;
pub const BUFFER: usize = 2 * FRAMES_PER_BUFFER as usize;
/// Buffers made and written at once when nothing is queued: 171 ms at 48 kHz, what a late turn of the program may take.
pub const PRIME: usize = 8;

/// `max_free`: the free buffers when it is empty; more seen later (another program was playing) are taken instead.
pub struct Output { max_free: usize, pub written: u64, pub underruns: u32 }

impl Output {
    pub fn new() -> Self { Self { max_free: mind::audio::wait_space(1).unwrap_or(1).max(1), written: 0, underruns: 0 } }
    fn free(&mut self) -> usize { let free = mind::audio::wait_space(1).unwrap_or(self.max_free); self.max_free = self.max_free.max(free); free }
    /// Frames the gateway's queue holds when it is full.
    pub fn room(&self) -> u64 { self.max_free as u64 * FRAMES_PER_BUFFER }
    /// Frames still to be played.
    pub fn queued(&mut self) -> u64 { let free = self.free(); ((self.max_free - free) as u64 * FRAMES_PER_BUFFER).min(self.written) }

    /// Whole buffers of `pcm`, or all of it when nothing follows it; how many samples the device took.
    pub fn write(&mut self, pcm: &[i16], last: bool) -> mind::Result<usize> {
        let whole = if last { pcm.len() } else { pcm.len() / BUFFER * BUFFER };
        // One that finds the queue empty after the first came too late: the device ran dry.
        if self.written > 0 && self.free() >= self.max_free { self.underruns += 1; }
        let mut done = 0;
        while done < whole {
            let accepted = mind::audio::play(&pcm[done..whole])?; // 8192 samples at a time
            if accepted == 0 { break; }
            done += accepted;
        }
        if done == 0 { let _ = mind::audio::wait_space(1); }
        self.written += done as u64 / 2;
        Ok(done)
    }
}
