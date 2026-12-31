//! Apple Lossless (ALAC) in MP4, decoded from bytes in memory, for `play` (268-APP-0267): 16, 20, 24 and 32 bits, one to
//! eight channels. A packet that does not decode plays as silence and is counted; the memory is the caller's quota
//! (MC-11.4, MC-11.11).
//!
//! The packet decoder (`Bits` to `Unpacker`) is a port to Rust of Apple's (https://github.com/macosforge/alac: ag_dec.c,
//! dp_dec.c, matrix_dec.c, ALACDecoder.cpp). Copyright (c) 2011 Apple Inc. All rights reserved. Licensed under the Apache
//! License, Version 2.0 (LICENSES/Apache-2.0-alac.txt). Changed: every read, length and shift is bounded, the predictor is
//! one loop for all orders, the low bits are joined as the samples are written, and the channels are put in WAV's order.
use crate::mp4;
use alloc::vec::Vec;

/// Why a file is not decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Mp4(mp4::Error), Aac, Codec, Setup, TooLarge }

impl Error {
    pub fn describe(self) -> &'static str {
        match self {
            Error::Mp4(error) => error.describe(),
            Error::Aac => "an MP4 file with AAC sound, which is not read (only Apple Lossless is)",
            Error::Codec => "an MP4 file with sound that is not Apple Lossless",
            Error::Setup => "its Apple Lossless set-up is damaged",
            Error::TooLarge => "its packets need more memory than its quota",
        }
    }
}

/// The set-up of a stream, Apple's ALACSpecificConfig: the frames in a packet, the width of a sample, the entropy coder's
/// three parameters, the channels and the rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup { pub frames: u32, pub bits: u8, pub pb: u8, pub mb: u8, pub kb: u8, pub channels: u8, pub rate: u32 }

impl Setup {
    /// Of the 24 bytes, which older files wrap in a `frma` and an `alac` atom.
    pub fn parse(mut b: &[u8]) -> Option<Self> {
        for kind in [b"frma", b"alac"] { if b.get(4..8) == Some(kind) { b = b.get(12..)?; } }
        let b = b.get(..24)?;
        let word = |at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let setup = Self { frames: word(0), bits: b[5], pb: b[6], mb: b[7], kb: b[8], channels: b[9], rate: word(20) };
        let known = b[4] == 0 && setup.frames > 0 && matches!(setup.bits, 16 | 20 | 24 | 32) && (1..=16).contains(&setup.kb) && (1..=8).contains(&setup.channels) && (1..=768_000).contains(&setup.rate);
        known.then_some(setup)
    }
}

/// Bits from the highest of a byte down; past the end they are zeros, and `at` tells it.
#[derive(Clone, Copy)]
struct Bits<'a> { bytes: &'a [u8], at: usize }

impl Bits<'_> {
    // The next 32 bits.
    #[inline(always)]
    fn peek(&self) -> u32 {
        let from = self.at >> 3;
        let word = match self.bytes.get(from..from + 8) {
            Some(b) => u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
            None => (0..8).fold(0, |word, i| word << 8 | self.bytes.get(from + i).copied().unwrap_or(0) as u64),
        };
        (word << (self.at & 7) >> 32) as u32
    }
    // `n` bits, 1 to 32.
    #[inline(always)]
    fn read(&mut self, n: u32) -> u32 { let value = self.peek() >> (32 - n); self.at += n as usize; value }
    fn end(&self) -> usize { self.bytes.len() * 8 }
}

/// `value`'s low `bits` with their sign.
#[inline(always)]
fn signed(value: i32, bits: u32) -> i32 { value << (32 - bits) >> (32 - bits) }

/// The residuals of `out.len()` samples of `width` bits: Apple's adaptive Golomb code, whose parameter follows the mean of
/// the values so far, with runs of zeros coded apart.
fn residuals(bits: &mut Bits, out: &mut [i32], setup: &Setup, pb: u32, width: u32) -> Option<()> {
    let (mut mean, mut after_run, mut at) = (setup.mb as u32, 0, 0);
    let kb = setup.kb as u32;
    while at < out.len() {
        if bits.at >= bits.end() { return None; }
        let k = (31 - ((mean >> 9) + 3).leading_zeros()).min(kb);
        let next = bits.peek();
        let ones = next.leading_ones();
        let n = if ones >= 9 { bits.at += 9; bits.read(width) } else {
            bits.at += ones as usize + 1;
            let mut n = ones * ((1 << k) - 1);
            if k != 1 {
                let low = next << (ones + 1) >> (32 - k);
                bits.at += k as usize - 1;
                if low >= 2 { n += low - 1; bits.at += 1; }
            }
            n
        };
        let coded = n.wrapping_add(after_run);
        out[at] = (coded.wrapping_add(1) >> 1) as i32 * if coded & 1 != 0 { -1 } else { 1 };
        at += 1;
        mean = pb.wrapping_mul(coded).wrapping_add(mean).wrapping_sub(pb.wrapping_mul(mean) >> 9);
        if n > 0xFFFF { mean = 0xFFFF; }
        after_run = 0;
        if mean < 128 && at < out.len() {
            let k = mean.leading_zeros() - 24 + ((mean + 16) >> 6);
            let next = bits.peek();
            let ones = next.leading_ones();
            let run = if ones >= 9 { bits.at += 9; bits.read(16) } else {
                let low = next << (ones + 1) >> (32 - k);
                bits.at += (ones + 1 + k) as usize - (low < 2) as usize;
                ones * (((1 << k) - 1) & ((1 << kb) - 1)) + low.saturating_sub(1)
            };
            let zeros = out.get_mut(at..at + run as usize)?;
            zeros.fill(0);
            at += run as usize;
            after_run = (run < 65_535) as u32;
            mean = 0;
        }
    }
    (bits.at <= bits.end()).then_some(())
}

/// Adds to the residuals in `out` what an adaptive predictor of `weights` foretells, in place. The weights are those of
/// the oldest sample first, and move by one after each sample towards a smaller residual.
fn predict(out: &mut [i32], weights: &mut [i32], width: u32, shift: u32) {
    let order = weights.len();
    let half = 1i32 << shift >> 1;
    for j in 1..out.len().min(order + 1) { out[j] = signed(out[j].wrapping_add(out[j - 1]), width); }
    for j in order + 1..out.len() {
        let (before, here) = out.split_at_mut(j);
        let past = &before[j - order - 1..];
        let (base, past) = (past[0], &past[1..]);
        let sum = weights.iter().zip(past).fold(half, |sum, (&w, &p)| sum.wrapping_add(w.wrapping_mul(p.wrapping_sub(base))));
        let residual = here[0];
        here[0] = signed(residual.wrapping_add(base).wrapping_add(sum >> shift), width);
        if residual == 0 { continue; }
        let up = residual > 0;
        let mut left = residual;
        for (i, (w, &p)) in (1i32..).zip(weights.iter_mut().zip(past)) {
            let d = base.wrapping_sub(p);
            let sign = if up { d.signum() } else { -d.signum() };
            *w = (*w - sign) as i16 as i32;
            left = left.wrapping_sub(i.wrapping_mul(sign.wrapping_mul(d) >> shift));
            if up != (left > 0) || left == 0 { break; }
        }
    }
}

/// WAV's order (front left and right, centre, LFE, then the rest) of the channels as ALAC stores them, which is the centre
/// first and the LFE last: the place of each stored channel. Four are left, right, centre and back.
const ORDER: [&[usize]; 9] = [
    &[], &[0], &[0, 1], &[2, 0, 1], &[2, 0, 1, 3], &[2, 0, 1, 3, 4], &[2, 0, 1, 4, 5, 3], &[2, 0, 1, 5, 6, 4, 3], &[2, 6, 7, 0, 1, 4, 5, 3],
];

/// How one channel of a packet is coded.
#[derive(Clone, Copy, Default)]
struct Channel { twice: bool, shift: u32, pb: u32, order: usize, weights: [i32; 31] }

impl Channel {
    fn read(bits: &mut Bits, setup: &Setup) -> Self {
        let mut channel = Self { twice: bits.read(4) != 0, shift: bits.read(4), pb: setup.pb as u32 * bits.read(3) / 4, order: bits.read(5) as usize, weights: [0; 31] };
        for w in channel.weights[..channel.order].iter_mut().rev() { *w = bits.read(16) as i16 as i32; }
        channel
    }

    fn decode(&mut self, bits: &mut Bits, out: &mut [i32], setup: &Setup, width: u32) -> Option<()> {
        residuals(bits, out, setup, self.pb, width)?;
        // An order of 31 is the plain difference of samples, with no weights.
        let difference = |out: &mut [i32]| for j in 1..out.len() { out[j] = signed(out[j].wrapping_add(out[j - 1]), width); };
        if self.twice { difference(out); }
        match self.order { 0 => {} 31 => difference(out), order => predict(out, &mut self.weights[..order], width, self.shift) }
        Some(())
    }
}

/// The packet decoder: the samples of the last packet, a run of `frames` for each channel.
struct Unpacker { setup: Setup, out: Vec<i32> }

impl Unpacker {
    // The frames of a packet; None when it is damaged.
    fn unpack(&mut self, packet: &[u8]) -> Option<usize> {
        let mut bits = Bits { bytes: packet, at: 0 };
        let (channels, frames) = (self.setup.channels as usize, self.setup.frames as usize);
        let (mut made, mut count) = (0, None);
        while made < channels {
            if bits.at >= bits.end() { return None; }
            match bits.read(3) {
                // One channel, two, or the LFE.
                kind @ (0 | 1 | 3) => {
                    let two = kind == 1;
                    if two && made + 2 > channels { return None; }
                    let n = self.element(&mut bits, made, two, frames)?;
                    if *count.get_or_insert(n) != n { return None; }
                    made += 1 + two as usize;
                }
                // Data, and filling.
                4 => {
                    bits.at += 4;
                    let aligned = bits.read(1) != 0;
                    let mut n = bits.read(8);
                    if n == 255 { n += bits.read(8); }
                    if aligned { bits.at = bits.at.next_multiple_of(8); }
                    bits.at += n as usize * 8;
                }
                6 => {
                    let mut n = bits.read(4);
                    if n == 15 { n = n + bits.read(8) - 1; }
                    bits.at += n as usize * 8;
                }
                _ => return None,
            }
        }
        count
    }

    // One channel or a pair from the stored channel `first` on; its frames.
    fn element(&mut self, bits: &mut Bits, first: usize, two: bool, frames: usize) -> Option<usize> {
        let setup = self.setup;
        let full = setup.bits as u32;
        // An instance number, then twelve bits that are zero.
        if bits.read(16) & 0xFFF != 0 { return None; }
        let (partial, low, plain) = (bits.read(1) != 0, bits.read(2) * 8, bits.read(1) != 0);
        let count = if partial { bits.read(32) as usize } else { frames };
        if count == 0 || count > frames || low == 24 { return None; }
        let order = ORDER[setup.channels as usize];
        // The two channels' samples, or one's and none.
        let (a, b) = (order[first] * frames, if two { order[first + 1] * frames } else { 0 });
        let [u, v] = if !two { [&mut self.out[a..a + count], &mut []] } else { self.out.get_disjoint_mut([a..a + count, b..b + count]).ok()? };
        if plain {
            if bits.at + count * (1 + two as usize) * full as usize > bits.end() { return None; }
            for i in 0..count {
                u[i] = signed(bits.read(full) as i32, full);
                if two { v[i] = signed(bits.read(full) as i32, full); }
            }
            return Some(count);
        }
        let width = full.checked_sub(low)? + two as u32;
        if !(1..=32).contains(&width) { return None; }
        let (mix_shift, mix) = (bits.read(8), bits.read(8) as i8 as i32);
        if mix_shift > 31 { return None; }
        let mut coded = [Channel::read(bits, &setup), if two { Channel::read(bits, &setup) } else { Channel::default() }];
        // The low bits of all samples come before the rest of them.
        let mut lows = *bits;
        bits.at += count * (1 + two as usize) * low as usize;
        coded[0].decode(bits, u, &setup, width)?;
        if two {
            coded[1].decode(bits, v, &setup, width)?;
            if mix != 0 {
                for (u, v) in u.iter_mut().zip(v.iter_mut()) {
                    let left = u.wrapping_add(*v).wrapping_sub(mix.wrapping_mul(*v) >> mix_shift);
                    (*u, *v) = (left, left.wrapping_sub(*v));
                }
            }
        }
        for i in 0..count {
            let mut whole = |s: &mut i32| *s = signed(if low > 0 { *s << low | lows.read(low) as i32 } else { *s }, full);
            whole(&mut u[i]);
            if two { whole(&mut v[i]); }
        }
        Some(count)
    }
}

/// What the file says of its sound; `packets` of the packets it lists are in it, and `memory` is what the decoder holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info { pub rate: u32, pub channels: u8, pub bits: u8, pub total: u64, pub kbps: u32, pub packets: u32, pub memory: usize }

/// One packet's samples: where the first is in the file, and how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block { pub first: u64, pub samples: usize }

pub struct Decoder<'a> {
    file: mp4::File<'a>,
    info: Info,
    unpacker: Unpacker,
    packets: mp4::Packets<'a>,
    given: u32,
    first: u64,
    /// Packets that did not decode, played as silence, and those the file lists past its end.
    pub damaged: u32,
}

impl<'a> Decoder<'a> {
    /// Reads the tables, and refuses packets of more frames than `quota` bytes hold.
    pub fn new(bytes: &'a [u8], quota: usize) -> Result<Self, Error> {
        let file = mp4::File::new(bytes, b"alac").map_err(Error::Mp4)?;
        let sound = file.sound;
        match &sound.codec { b"alac" => {} b"mp4a" => return Err(Error::Aac), _ => return Err(Error::Codec) }
        let setup = sound.setup.get(4..).and_then(Setup::parse).ok_or(Error::Setup)?;
        let samples = setup.frames as usize * setup.channels as usize;
        let memory = samples.checked_mul(4).filter(|&memory| memory <= quota).ok_or(Error::TooLarge)?;
        let mut out = Vec::new();
        out.try_reserve_exact(samples).map_err(|_| Error::TooLarge)?;
        out.resize(samples, 0);
        let mut decoder = Self { file, info: Info { rate: setup.rate, channels: setup.channels, bits: setup.bits, total: 0, kbps: 0, packets: 0, memory }, unpacker: Unpacker { setup, out }, packets: sound.packets(), given: 0, first: 0, damaged: 0 };
        // Every packet once, for the length: a packet says how many frames it has when it is not full.
        let mut size = 0u64;
        for packet in sound.packets() {
            decoder.info.total += decoder.length(&packet) as u64;
            decoder.info.packets += 1;
            size += packet.data.len() as u64;
        }
        if let Some(kbps) = (size * 8 * setup.rate as u64 / 1000).checked_div(decoder.info.total) { decoder.info.kbps = kbps.min(u32::MAX as u64) as u32; }
        decoder.damaged = sound.count - decoder.info.packets;
        Ok(decoder)
    }

    pub fn info(&self) -> &Info { &self.info }
    /// The text of a tag by its name in Vorbis comments.
    pub fn tag(&self, name: &str) -> Option<&'a str> { self.file.tag(name) }
    pub fn picture(&self) -> Option<&'a [u8]> { self.file.picture() }

    // A packet's frames: what the table of times says, when it counts frames, and no more than the packet's header does.
    fn length(&self, packet: &mp4::Packet) -> usize {
        let full = self.unpacker.setup.frames;
        let timed = if self.file.sound.scale == self.info.rate { packet.ticks.min(full) } else { full };
        let mut bits = Bits { bytes: packet.data, at: 0 };
        let (kind, partial) = (bits.read(3), bits.read(20) & 8 != 0);
        let coded = if matches!(kind, 0 | 1 | 3) && partial { bits.read(32) } else { full };
        (if coded == 0 { timed } else { timed.min(coded) }) as usize
    }

    /// The samples of `channel` in the last packet, `Block::samples` of them, in WAV's order of channels (ORDER).
    pub fn samples(&self, channel: usize) -> &[i32] {
        let frames = self.unpacker.setup.frames as usize;
        self.unpacker.out.get(channel * frames..(channel + 1) * frames).unwrap_or(&[])
    }

    /// The next packet, or None at the end.
    pub fn next_block(&mut self) -> Option<Block> {
        loop {
            let (packet, length) = self.next_packet()?;
            if length > 0 { return Some(self.decode(&packet, length)); }
        }
    }

    // The next packet of the file, and its frames.
    fn next_packet(&mut self) -> Option<(mp4::Packet<'a>, usize)> {
        if self.given == self.info.packets { return None; }
        let packet = self.packets.next()?;
        let length = self.length(&packet);
        self.given += 1;
        self.first += length as u64;
        Some((packet, length))
    }

    fn decode(&mut self, packet: &mp4::Packet, length: usize) -> Block {
        if self.unpacker.unpack(packet.data).is_none_or(|made| made < length) {
            self.damaged += 1;
            self.unpacker.out.fill(0);
        }
        Block { first: self.first - length as u64, samples: length }
    }

    /// Goes to the packet that holds sample `at` and decodes it; None at or past the end.
    pub fn seek(&mut self, at: u64) -> Option<Block> {
        (self.packets, self.given, self.first) = (self.file.sound.packets(), 0, 0);
        loop {
            let (packet, length) = self.next_packet()?;
            if self.first > at { return Some(self.decode(&packet, length)); }
        }
    }
}
