//! Speech written in Opus (269-APP-0273): packets of 60 ms by its speech layer alone, SILK in wide band, of one channel or
//! two, and the Ogg pages of RFC 7845 that hold them. The quality is held and the size follows the sound: speech takes
//! about 24 kbit/s, and a packet that would be larger than its bound is written coarser. What each packet decodes to is
//! known here to the bit, as the encoder follows the decoder.
use super::range::Writer;
use super::silk::enc::{self, Coded, Lean, Voice, AHEAD, FRAME};
use crate::ogg::{self, crc32, FIRST, LAST};
use crate::resample::Resampler;
use alloc::vec;
use alloc::vec::Vec;

/// The frames a packet holds, at 48 kHz: 60 ms.
pub const BLOCK: usize = 2880;
/// The frames decoded before the sound's first: the encoder's own delay and the decoder's.
pub const SKIP: usize = LEAD * 3 + DECODER;
/// The longest packet written, its first byte included.
pub const LONGEST: usize = 400;

/// The frames of a packet, in the speech layer.
const FRAMES: usize = 3;
/// The sound at 16 kHz held before the first sample: what the filters and the analysis look ahead by.
const LEAD: usize = 120;
/// The decoder's delay at 48 kHz: a sample at 16 kHz and its filter to 48 kHz.
const DECODER: usize = 37;

/// How far below the sound the noise is, in dB: speech takes about 24 kbit/s with it; and how few dB are worth writing.
const SNR: f64 = 24.0;
const LEAST: f64 = 4.0;

#[derive(Clone)]
pub struct Encoder {
    down: Resampler,
    // Each channel's sound at 16 kHz not written yet; what is left of it when all that is slow is taken away.
    sound: Vec<Vec<i16>>, slow: Vec<i32>,
    voices: Vec<Voice>,
    // How the difference was told from the middle last; whether it was left out.
    lean: [i32; 2], alone: bool,
    /// The range coder's state at the last packet's end, which its decoder ends with too.
    pub range: u32,
}

/// What a frame of a packet is written by: the sound of the middle and of the difference, and what is known of them.
struct Frame { parts: Vec<Vec<i16>>, activity: [f64; 2], share: [f64; 2], lean: Lean, alone: bool }

impl Encoder {
    /// `channels`: 1 or 2.
    pub fn new(channels: usize) -> Self {
        let down = Resampler::new(48_000, 16_000, channels, 1 << 20).expect("memory for the filter to 16 kHz");
        Self { down, sound: vec![vec![0; LEAD + 1]; channels], slow: vec![0; channels], voices: vec![Voice::new(); channels], lean: [0; 2], alone: false, range: 0 }
    }

    pub fn channels(&self) -> usize { self.voices.len() }

    /// `BLOCK` frames of sound at 48 kHz, or fewer at its end, into one packet.
    pub fn packet(&mut self, sound: &[i16]) -> Vec<u8> {
        let channels = self.channels();
        let mut wide: Vec<i32> = sound.iter().map(|&s| (s as i32) << 8).collect();
        wide.resize(BLOCK * channels, 0);
        let mut low = vec![0; (BLOCK / 3 + 8) * channels];
        let (_, made) = self.down.process(&wide, &mut low);
        for frame in low[..made * channels].chunks_exact(channels) {
            for (c, &s) in frame.iter().enumerate() {
                // Below 40 Hz there is no voice.
                let s = s - (self.slow[c] >> 6);
                self.slow[c] += s;
                self.sound[c].push(((s + 128) >> 8).clamp(-32768, 32767) as i16);
            }
        }
        let frames: Vec<Frame> = (0..FRAMES).map(|f| self.frame(f)).collect();
        let packet = self.write(&frames);
        for sound in &mut self.sound { sound.drain(..FRAMES * FRAME); }
        packet
    }

    // Frame `f` of the packet: its sound, one channel's as it is, two as their middle and their difference.
    fn frame(&mut self, f: usize) -> Frame {
        let at = f * FRAME;
        let activity = |voice: &mut Voice, part: &[i16]| voice.activity(&part[..FRAME]);
        if self.channels() == 1 {
            let part = self.sound[0][at + 1..][..FRAME + AHEAD].to_vec();
            return Frame { activity: [activity(&mut self.voices[0], &part), 0.0], parts: vec![part], share: [0.0; 2], lean: Lean::default(), alone: false };
        }
        let both = self.sound[0][at..].iter().zip(&self.sound[1][at..]).take(FRAME + AHEAD + 2);
        let (middle, side): (Vec<i32>, Vec<i32>) = both.map(|(&l, &r)| ((l as i32 + r as i32 + 1) >> 1, (l as i32 - r as i32) >> 1)).unzip();
        // The low part and the high one of the difference, each as so much of the middle's.
        let low = |x: &[i32]| (x[0] + 2 * x[1] + x[2] + 2) >> 2;
        let (mut cross, mut own) = ([0i64; 2], [0i64; 2]);
        for (m, s) in middle.windows(3).zip(side.windows(3)) {
            let (m, s) = ([low(m), m[1] - low(m)], [low(s), s[1] - low(s)]);
            for n in 0..2 { cross[n] += m[n] as i64 * s[n] as i64; own[n] += m[n] as i64 * m[n] as i64; }
        }
        let part = |n: usize| if own[n] > 0 { cross[n] as f64 / own[n] as f64 } else { 0.0 };
        let lean = Lean::near(part(0), part(1));
        // The decoder goes from the last frame's to this one's over 8 ms.
        const EASE: i32 = 128;
        let step: [i32; 2] = core::array::from_fn(|n| ((lean.q13[n] - self.lean[n]) * 512 + 32768) >> 16);
        let left: Vec<i16> = middle.windows(3).zip(&side[1..]).enumerate().map(|(i, (m, &s))| {
            let now = |n: usize| if (i as i32) < EASE - 1 { self.lean[n] + (i as i32 + 2) * step[n] } else { lean.q13[n] };
            let told = low(m) as i64 * now(0) as i64 + m[1] as i64 * now(1) as i64;
            (s as i64 - ((told + 4096) >> 13)).clamp(-32768, 32767) as i16
        }).collect();
        self.lean = lean.q13;
        let middle: Vec<i16> = middle[1..=FRAME + AHEAD].iter().map(|&m| m as i16).collect();
        // The noise of both is to be the same, so the quieter needs fewer dB.
        let level = |x: &[i16]| x.iter().map(|&v| v as i64 * v as i64).sum::<i64>() as f64 + FRAME as f64;
        let apart = 3.0103 * enc::log2(level(&left) / level(&middle));
        let share = [(-apart).min(0.0), apart.min(0.0)];
        let activity = [activity(&mut self.voices[0], &middle), activity(&mut self.voices[1], &left)];
        // A difference this small is not written; one that was is until it is smaller still.
        let alone = SNR + share[1] < if self.alone { LEAST + 4.0 } else { LEAST };
        self.alone = alone;
        Frame { parts: vec![middle, left], activity, share, lean, alone }
    }

    // The packet of these frames, coarser until it is within its bound.
    fn write(&mut self, frames: &[Frame]) -> Vec<u8> {
        let channels = self.channels();
        let first = 0x58 | (channels as u8 - 1) << 2;
        let before = self.voices.clone();
        let mut coarser = 0.0;
        loop {
            let mut out = Writer::new();
            let active = |frame: &Frame, c: usize| frame.activity[c] > 0.0 && !(c == 1 && frame.alone);
            for c in 0..channels {
                for frame in frames { out.bit_logp(active(frame, c), 1); }
                // Nothing is written twice.
                out.bit_logp(false, 1);
            }
            for (f, frame) in frames.iter().enumerate() {
                if channels == 2 {
                    frame.lean.write(&mut out);
                    if !active(frame, 1) { enc::write_middle_only(&mut out, frame.alone); }
                }
                for (c, part) in frame.parts.iter().enumerate() {
                    let voice = &mut self.voices[c];
                    voice.hear(part);
                    if c == 1 && frame.alone { voice.rest(); continue; }
                    let cond = if f == 0 { enc::INDEPENDENTLY } else if voice.rested() { enc::AFTER_NONE } else { enc::CONDITIONALLY };
                    let coded: Coded = voice.choose((SNR + frame.share[c]).max(LEAST) - coarser, active(frame, c), frame.activity[c], cond);
                    coded.write(&mut out);
                }
            }
            self.range = out.rng;
            let packet = out.done();
            // With steps so large there are no pulses left, so it ends.
            if packet.len() < LONGEST || coarser >= 80.0 {
                let mut whole = Vec::with_capacity(packet.len() + 1);
                whole.push(first);
                whole.extend(packet);
                return whole;
            }
            self.voices.clone_from(&before);
            coarser += 4.0;
        }
    }

    /// What the decoder's speech layer has of the last frame of a part, at 16 kHz; None: that part was left out.
    #[cfg(test)]
    pub fn decoded(&self, part: usize) -> Option<&[i16]> { (part == 0 || !self.alone).then(|| self.voices[part].decoded()) }
}

// ---- The file: Ogg pages (RFC 3533, RFC 7845) ----

/// Packets in a page: 0.96 s, so that a page is written about every second.
pub const PACKETS: usize = 16;
/// The bytes before the first page of sound, and the longest page.
pub const HEADER: usize = 27 + 1 + 19 + 27 + 1 + 16 + MAKER.len();
pub const PAGE: usize = 27 + PACKETS * 2 + PACKETS * LONGEST;
const MAKER: &[u8] = b"MIND Core";

fn page(serial: u32, number: u32, granule: u64, flags: u8, packets: &[Vec<u8>]) -> Vec<u8> {
    let mut page = Vec::with_capacity(PAGE);
    page.extend_from_slice(b"OggS\0");
    page.push(flags);
    page.extend_from_slice(&granule.to_le_bytes());
    page.extend_from_slice(&serial.to_le_bytes());
    page.extend_from_slice(&number.to_le_bytes());
    page.extend_from_slice(&[0; 5]);
    for packet in packets {
        page.resize(page.len() + packet.len() / 255, 255);
        page.push((packet.len() % 255) as u8);
    }
    page[26] = (page.len() - 27) as u8;
    for packet in packets { page.extend_from_slice(packet); }
    seal(&mut page);
    page
}

fn seal(page: &mut [u8]) {
    page[22..26].fill(0);
    let crc = crc32(0, page);
    page[22..26].copy_from_slice(&crc.to_le_bytes());
}

/// The first bytes of a stream of `channels`, `serial` its number.
pub fn head(channels: u8, serial: u32) -> Vec<u8> {
    let mut first = b"OpusHead\x01".to_vec();
    first.push(channels);
    first.extend_from_slice(&(SKIP as u16).to_le_bytes());
    first.extend_from_slice(&48_000u32.to_le_bytes());
    first.extend_from_slice(&[0; 3]);
    let mut tags = b"OpusTags".to_vec();
    tags.extend_from_slice(&(MAKER.len() as u32).to_le_bytes());
    tags.extend_from_slice(MAKER);
    tags.extend_from_slice(&[0; 4]);
    let mut head = page(serial, 0, 0, FIRST, &[first]);
    head.extend(page(serial, 1, 0, 0, &[tags]));
    head
}

/// A file as it is written: `head`, then pages as the sound comes. A copy goes on from where it was taken.
#[derive(Clone)]
pub struct Stream {
    coder: Encoder, serial: u32,
    // The packets not in a page yet; the frames given, and those that all packets decode to.
    held: Vec<Vec<u8>>, frames: u64, made: u64,
    // The last page, and where it begins in the file.
    page: Vec<u8>, at: u64, number: u32,
}

impl Stream {
    pub fn new(channels: usize, serial: u32) -> Self {
        Self { coder: Encoder::new(channels), serial, held: Vec::new(), frames: 0, made: 0, page: Vec::new(), at: HEADER as u64, number: 1 }
    }

    /// `BLOCK` frames of sound, or fewer at its end; a page goes to `out` once there is one.
    pub fn block(&mut self, sound: &[i16], out: &mut Vec<u8>) {
        self.frames += (sound.len() / self.coder.channels()) as u64;
        self.push(sound, out);
    }

    fn push(&mut self, sound: &[i16], out: &mut Vec<u8>) {
        self.held.push(self.coder.packet(sound));
        self.made += BLOCK as u64;
        if self.held.len() == PACKETS { self.page(out); }
    }

    /// The packets there are, as a page of their own: at a pause.
    pub fn page(&mut self, out: &mut Vec<u8>) {
        if self.held.is_empty() { return; }
        self.number += 1;
        self.at += self.page.len() as u64;
        self.page = page(self.serial, self.number, self.made.min(SKIP as u64 + self.frames), 0, &self.held);
        self.held.clear();
        out.extend_from_slice(&self.page);
    }

    /// The sound's end: the packets that hold its last samples.
    pub fn finish(&mut self, out: &mut Vec<u8>) {
        while self.made < SKIP as u64 + self.frames { self.push(&[], out); }
        self.page(out);
    }

    /// Where the last page begins, and that page as the stream's last. None: there is no page yet.
    pub fn last(&self) -> Option<(u64, Vec<u8>)> {
        if self.page.is_empty() { return None; }
        let mut page = self.page.clone();
        page[5] |= LAST;
        seal(&mut page);
        Some((self.at, page))
    }

    /// The frames of the sound that are in pages.
    pub fn paged(&self) -> u64 { ogg::page(&self.page, 0).map_or(0, |page| (page.granule as u64).saturating_sub(SKIP as u64)) }
}
