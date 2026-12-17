//! The sound beside a recording's frames (205-APP-0196 step 2): the microphone's samples gathered into whole blocks (a
//! sample of every channel), lined up with the first frame's time, and how far the sound's own clock went from the
//! monotonic one. No system calls: tests/camera_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Samples taken as they are read and given back as the bytes of whole blocks; a part block waits for the next read.
/// The blocks before the first frame's time are dropped, silence fills those it came before, and none go past `most`.
pub struct Blocks { channels: usize, held: Vec<i16>, skip: u64, most: u64, pub read: u64, pub written: u64, pub lost: u64 }

impl Blocks {
    pub fn new(channels: usize) -> Self { Self { channels: channels.max(1), held: Vec::new(), skip: 0, most: u64::MAX, read: 0, written: 0, lost: 0 } }

    /// The first frame's time `offset` blocks after the capture began: as many blocks dropped; before it: as many
    /// blocks of silence appended to `out` first.
    pub fn align(&mut self, offset: i64, out: &mut Vec<u8>) {
        if offset >= 0 { self.skip = offset as u64; return; }
        let silent = offset.unsigned_abs().min(self.most - self.written);
        out.resize(out.len() + silent as usize * self.channels * 2, 0);
        self.written += silent;
    }

    /// No more than `most` blocks written in all: the sound as long as the frames.
    pub fn limit(&mut self, most: u64) { self.most = most; }

    /// `lost` blocks the device dropped (an overflow) given back as silence at byte `at` of `out`, so that the sound
    /// after them keeps its time; those that were to be dropped before the first frame are not.
    pub fn fill(&mut self, lost: u64, out: &mut Vec<u8>, at: usize) {
        let dropped = self.skip.min(lost);
        let silent = (lost - dropped).min(self.most.saturating_sub(self.written));
        let bytes = silent as usize * self.channels * 2;
        out.splice(at..at, core::iter::repeat_n(0u8, bytes));
        (self.skip, self.lost, self.written) = (self.skip - dropped, self.lost + lost, self.written + silent);
    }

    /// The blocks still to be written up to the limit.
    pub fn short(&self) -> u64 { if self.most == u64::MAX { 0 } else { self.most - self.written.min(self.most) } }

    /// `read` (interleaved, of every channel) added; the whole blocks among those held appended to `out` as 16-bit
    /// little-endian samples, past those to drop and up to the limit.
    pub fn take(&mut self, read: &[i16], out: &mut Vec<u8>) {
        self.held.extend_from_slice(read);
        let blocks = (self.held.len() / self.channels) as u64;
        let dropped = self.skip.min(blocks);
        let kept = (blocks - dropped).min(self.most.saturating_sub(self.written));
        let from = dropped as usize * self.channels;
        for sample in &self.held[from..from + kept as usize * self.channels] { out.extend_from_slice(&sample.to_le_bytes()); }
        self.held.drain(..blocks as usize * self.channels);
        (self.skip, self.read, self.written) = (self.skip - dropped, self.read + blocks, self.written + kept);
    }
}

/// Where the first frame's time (`frame_us`) falls in a capture begun at `capture_ns`, both on the monotonic clock, in
/// blocks at `rate`: positive after the capture began, negative before it.
pub fn offset(frame_us: u64, capture_ns: u64, rate: u32) -> i64 {
    let ns = (frame_us * 1000) as i128 - capture_ns as i128;
    (ns * rate as i128 / 1_000_000_000) as i64
}

/// The blocks the device lost, from the time since the capture began (`elapsed_ns`) and the blocks accounted for (read
/// or lost before): what is still missing past `in_flight` blocks the device may hold unread.
pub fn behind(elapsed_ns: u64, rate: u32, accounted: u64, in_flight: u64) -> u64 {
    ((elapsed_ns as u128 * rate as u128 / 1_000_000_000) as u64).saturating_sub(accounted + in_flight)
}

/// How far the sound's clock (`blocks` at `rate`, those read and those lost) is ahead of the monotonic clock's
/// `elapsed_ns` over the same time, in microseconds: negative when the sound is behind (samples still in the gateway's
/// buffers, or a slow device).
pub fn drift_us(blocks: u64, rate: u32, elapsed_ns: u64) -> i64 { (blocks * 1_000_000 / rate.max(1) as u64) as i64 - (elapsed_ns / 1000) as i64 }

/// Milliseconds with their sign, from microseconds: `-12.3`.
pub fn ms(us: i64) -> String { format!("{}{}.{}", if us < 0 { "-" } else { "" }, us.unsigned_abs() / 1000, us.unsigned_abs() % 1000 / 100) }

/// The recording's sound in its summary: what was written, and its time against the frames' and the monotonic clock's,
/// the drift measured over `over_us` of the monotonic clock (a device's clock running fast or slow grows with it).
pub struct Summary { pub written: u64, pub short: u64, pub lost: u64, pub rate: u32, pub chunks: usize, pub overflows: u32, pub capture_after_frame_us: i64, pub drift_us: i64, pub over_us: u64 }

impl Summary {
    pub fn line(&self) -> String {
        let short = if self.short > 0 { format!(", SHORT BY {} SAMPLES", self.short) } else { String::new() };
        let lost = if self.lost > 0 { format!(" ({} MS LOST, SILENCE IN THEIR PLACE)", ms((self.lost * 1_000_000 / self.rate.max(1) as u64) as i64)) } else { String::new() };
        format!("SOUND {} SAMPLES AT {} HZ ({} MS){} IN {} CHUNKS, {} OVERFLOWS{}, THE MICROPHONE FROM {} MS (THE FIRST FRAME AT 0), DRIFT {} MS OVER {} MS",
                self.written, self.rate, ms((self.written * 1_000_000 / self.rate.max(1) as u64) as i64), short, self.chunks, self.overflows, lost,
                ms(self.capture_after_frame_us), ms(self.drift_us), ms(self.over_us as i64))
    }
}
