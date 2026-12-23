//! What `play` plays (268-APP-0255): a WAV or FLAC file in memory, read as stereo frames of 24-bit samples at the
//! file's own rate. More channels are mixed down to two; each format is an adapter that sees only the file's bytes.
use mind::flac;

/// Why a file is not played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { Format, Wav(&'static str), Flac(flac::Error) }

impl Refusal {
    pub fn describe(self) -> &'static str {
        match self {
            Refusal::Format => "not a format play reads (WAV, FLAC)",
            Refusal::Wav(why) => why,
            Refusal::Flac(error) => error.describe(),
        }
    }
}

/// A WAV file's samples: PCM of 8, 16, 24 or 32 bits, or 32-bit floating point.
pub struct Wav<'a> { data: &'a [u8], rate: u32, channels: usize, width: usize, float: bool, position: usize }

fn u16_at(bytes: &[u8], at: usize) -> usize { u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize }
fn u32_at(bytes: &[u8], at: usize) -> usize { u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize }

impl<'a> Wav<'a> {
    /// The `fmt ` chunk (PCM 1, floating point 3, or either in WAVE_FORMAT_EXTENSIBLE) before `data`; other chunks
    /// are passed. A `data` size past the file's end (a streamed WAV) is cut to the file.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, &'static str> {
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" { return Err("not a WAV file"); }
        let (mut at, mut format) = (12usize, None);
        while at + 8 <= bytes.len() {
            let (id, size, body) = (&bytes[at..at + 4], u32_at(bytes, at + 4), at + 8);
            match id {
                b"fmt " => {
                    if size < 16 || body + 16 > bytes.len() { return Err("its fmt chunk is cut short"); }
                    let mut tag = u16_at(bytes, body);
                    if tag == 0xFFFE {
                        if size < 40 || body + 26 > bytes.len() { return Err("its extensible format is cut short"); }
                        tag = u16_at(bytes, body + 24);
                    }
                    let (channels, rate, align, bits) = (u16_at(bytes, body + 2), u32_at(bytes, body + 4) as u32, u16_at(bytes, body + 12), u16_at(bytes, body + 14));
                    let float = match (tag, bits) { (1, 8 | 16 | 24 | 32) => false, (3, 32) => true, (1 | 3, _) => return Err("its sample width is not one play reads"), _ => return Err("its samples are compressed") };
                    if !(1..=8).contains(&channels) || !(1_000..=768_000).contains(&rate) || align != channels * bits / 8 { return Err("its format chunk is inconsistent"); }
                    format = Some((rate, channels, bits / 8, float));
                }
                b"data" => {
                    let (rate, channels, width, float) = format.ok_or("its data comes before its format")?;
                    let length = size.min(bytes.len() - body) / (channels * width) * (channels * width);
                    return Ok(Self { data: &bytes[body..body + length], rate, channels, width, float, position: 0 });
                }
                _ => {}
            }
            at = body.saturating_add(size).saturating_add(size & 1);
        }
        Err(if format.is_some() { "it has no data" } else { "it has no format chunk" })
    }

    pub fn frames(&self) -> usize { self.data.len() / (self.channels * self.width) }

    fn sample(&self, frame: usize, channel: usize) -> i32 {
        let at = (frame * self.channels + channel) * self.width;
        let b = &self.data[at..at + self.width];
        match (self.width, self.float) {
            (1, _) => (b[0] as i32 - 128) << 16,
            (2, _) => (i16::from_le_bytes([b[0], b[1]]) as i32) << 8,
            (3, _) => i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8,
            (_, false) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) >> 8,
            (_, true) => float24(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        }
    }
}

/// An IEEE 754 single times 2^23, rounded and held to 24 bits, in integers (programs have no floating point unit).
pub fn float24(bits: u32) -> i32 {
    let (negative, exponent, fraction) = (bits >> 31 == 1, ((bits >> 23) & 0xFF) as i32, (bits & 0x7F_FFFF) as i64);
    let magnitude = match exponent {
        0 => 0,
        255 if fraction != 0 => 0,
        // The value is mantissa × 2^(exponent - 150), so times 2^23 it is mantissa × 2^(exponent - 127).
        _ if exponent >= 128 => 1 << 24,
        _ if exponent < 87 => 0,
        _ => { let shift = 127 - exponent; ((fraction | 0x80_0000) + (1 << shift >> 1)) >> shift }
    };
    if negative { (-magnitude).max(-LIMIT as i64 - 1) as i32 } else { magnitude.min(LIMIT as i64) as i32 }
}

/// Full scale of a 24-bit sample.
pub const LIMIT: i32 = (1 << 23) - 1;

/// A file being played: its adapter and where it is.
pub enum Source<'a> {
    Wav(Wav<'a>),
    Flac { decoder: flac::Decoder<'a>, block: Option<flac::Block>, at: usize, done: bool },
}

impl<'a> Source<'a> {
    /// The adapter the file's first bytes name; a FLAC decoder within `quota` bytes.
    pub fn open(bytes: &'a [u8], quota: usize) -> Result<Self, Refusal> {
        if bytes.starts_with(b"RIFF") { return Wav::parse(bytes).map(Source::Wav).map_err(Refusal::Wav); }
        if bytes.starts_with(b"fLaC") || bytes.starts_with(b"ID3") {
            return flac::Decoder::new(bytes, quota).map(|decoder| Source::Flac { decoder, block: None, at: 0, done: false }).map_err(Refusal::Flac);
        }
        Err(Refusal::Format)
    }

    pub fn kind(&self) -> &'static str { match self { Source::Wav(_) => "WAV", Source::Flac { .. } => "FLAC" } }
    pub fn rate(&self) -> u32 { match self { Source::Wav(w) => w.rate, Source::Flac { decoder, .. } => decoder.info().rate } }
    pub fn channels(&self) -> usize { match self { Source::Wav(w) => w.channels, Source::Flac { decoder, .. } => decoder.info().channels as usize } }
    pub fn bits(&self) -> u32 { match self { Source::Wav(w) => if w.float { 32 } else { w.width as u32 * 8 }, Source::Flac { decoder, .. } => decoder.info().bits as u32 } }
    pub fn float(&self) -> bool { matches!(self, Source::Wav(w) if w.float) }
    /// Frames in the file; 0 when the file does not say.
    pub fn frames(&self) -> u64 { match self { Source::Wav(w) => w.frames() as u64, Source::Flac { decoder, .. } => decoder.info().total } }
    /// FLAC frames that failed their checks and were skipped.
    pub fn skipped(&self) -> u32 { match self { Source::Wav(_) => 0, Source::Flac { decoder, .. } => decoder.skipped } }
    pub fn tag(&self, name: &str) -> Option<&'a str> { match self { Source::Wav(_) => None, Source::Flac { decoder, .. } => decoder.comment(name).filter(|v| !v.is_empty()) } }

    /// Stereo frames (left, right) into `out`; 0 at the end.
    pub fn read(&mut self, out: &mut [i32]) -> usize {
        let wanted = out.len() / 2;
        let mut made = 0;
        let mut frame = [0i32; 8];
        while made < wanted {
            match self {
                Source::Wav(w) => {
                    let n = (w.frames() - w.position).min(wanted - made);
                    if n == 0 { break; }
                    for i in 0..n {
                        for (c, s) in frame[..w.channels].iter_mut().enumerate() { *s = w.sample(w.position + i, c); }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = stereo(&frame[..w.channels]);
                    }
                    w.position += n;
                    made += n;
                }
                Source::Flac { decoder, block, at, done } => {
                    if *done { break; }
                    let Some(current) = block.filter(|b| *at < b.samples) else {
                        *block = decoder.next_frame();
                        *at = 0;
                        if block.is_none() { *done = true; }
                        continue;
                    };
                    let n = (current.samples - *at).min(wanted - made);
                    let channels = decoder.info().channels as usize;
                    let shift = current.bits as i32 - 24;
                    for i in 0..n {
                        for (c, s) in frame[..channels].iter_mut().enumerate() {
                            let v = decoder.samples(c)[*at + i];
                            *s = if shift >= 0 { v >> shift } else { v << -shift };
                        }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = stereo(&frame[..channels]);
                    }
                    *at += n;
                    made += n;
                }
            }
        }
        made
    }

    /// Goes to `frame` (the end when past it); the frame it is at.
    pub fn seek(&mut self, frame: u64) -> u64 {
        match self {
            Source::Wav(w) => { w.position = (frame as usize).min(w.frames()); w.position as u64 }
            Source::Flac { decoder, block, at, done } => match decoder.seek(frame) {
                Some(found) => { *block = Some(found); *at = (frame - found.first) as usize; *done = false; frame }
                None => { *block = None; *done = true; decoder.info().total }
            },
        }
    }
}

// Weights in Q14 of each channel to the left and right, in FLAC's and WAV's order for 3 to 8 channels: the front left
// and right, the centre at -3 dB to both, the LFE left out, the surrounds at -3 dB to their side, the back centre at -6 dB.
const H: i32 = 11_585; // 0.7071
const F: i32 = 16_384; // 1.0
const Q: i32 = 8_192; // 0.5
const MIX: [&[(i32, i32)]; 9] = [
    &[], &[], &[],
    &[(F, 0), (0, F), (H, H)],
    &[(F, 0), (0, F), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (0, 0), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (0, 0), (Q, Q), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (0, 0), (H, 0), (0, H), (H, 0), (0, H)],
];

/// One frame of up to eight channels as left and right; the weights of each side sum to one, so nothing clips.
pub fn stereo(frame: &[i32]) -> (i32, i32) {
    match frame.len() {
        1 => (frame[0], frame[0]),
        2 => (frame[0], frame[1]),
        n => {
            let weights = MIX[n.min(8)];
            let (mut left, mut right, mut wl, mut wr) = (0i64, 0i64, 0i64, 0i64);
            for (&s, &(l, r)) in frame.iter().zip(weights) { left += s as i64 * l as i64; right += s as i64 * r as i64; wl += l as i64; wr += r as i64; }
            ((left / wl) as i32, (right / wr) as i32)
        }
    }
}

/// A sample count at `rate` as minutes and seconds.
pub fn clock(frames: u64, rate: u32) -> (u64, u64) { let seconds = frames / rate.max(1) as u64; (seconds / 60, seconds % 60) }
