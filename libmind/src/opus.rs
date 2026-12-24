//! Opus packets decoded in integers at 48 kHz (RFC 6716 with RFC 8251's changes), after the reference decoder's
//! `opus_decoder.c` and `opus_multistream_decoder.c`: the packet's frames, SILK, CELT and hybrid modes, the
//! transitions between them and the redundant CELT frames.
//! A port of code of RFC 6716's Appendix A: Copyright 1994-2011 IETF Trust, Xiph.Org, Skype Limited, Octasic, Jean-Marc
//! Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo; BSD-3-Clause,
//! LICENSES/BSD-3-Clause-opus.txt.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

#[path = "opus_celt.rs"]
mod celt;
#[path = "opus_enc.rs"]
pub mod enc;
#[path = "opus_fixed.rs"]
mod fixed;
#[path = "opus_ogg.rs"]
pub mod ogg;
#[path = "opus_range.rs"]
mod range;
#[path = "opus_silk.rs"]
mod silk;
#[path = "opus_tables.rs"]
mod tables;

use celt::Celt;
use range::Range;
use silk::{Control, Silk, DECODE_NORMAL, PACKET_LOST};
use tables as t;

/// The longest packet in samples a channel at 48 kHz (120 ms).
pub const MAX_PACKET: usize = 5760;
const F20: usize = 960;
const F5: usize = 240;
const F2_5: usize = 120;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The packet breaks RFC 6716's rules.
    InvalidPacket,
    /// The output holds fewer samples than the packet.
    BufferTooSmall,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode { Silk, Hybrid, Celt }

/// The mode, bandwidth (0 narrow to 4 full), samples a frame at 48 kHz and channels a packet's first byte names.
fn toc_info(toc: u8) -> (Mode, usize, usize, usize) {
    let (mode, bw, size) = if toc & 0x80 != 0 {
        let bw = ((toc >> 5) & 3) as usize;
        (Mode::Celt, if bw == 0 { 0 } else { bw + 1 }, (48000usize << ((toc >> 3) & 3)) / 400)
    } else if toc & 0x60 == 0x60 {
        (Mode::Hybrid, if toc & 0x10 != 0 { 4 } else { 3 }, if toc & 0x08 != 0 { 960 } else { 480 })
    } else {
        let s = (toc >> 3) & 3;
        (Mode::Silk, ((toc >> 5) & 3) as usize, if s == 3 { 2880 } else { (48000usize << s) / 100 })
    };
    (mode, bw, size, if toc & 4 != 0 { 2 } else { 1 })
}

/// The samples a channel a packet holds at 48 kHz.
pub fn packet_samples(packet: &[u8]) -> Result<usize, Error> {
    let (_, _, size, _) = toc_info(*packet.first().ok_or(Error::InvalidPacket)?);
    let count = match packet[0] & 3 {
        0 => 1,
        3 => (*packet.get(1).ok_or(Error::InvalidPacket)? & 0x3F) as usize,
        _ => 2,
    };
    if count == 0 || count * size > MAX_PACKET { return Err(Error::InvalidPacket); }
    Ok(count * size)
}

fn parse_size(data: &[u8]) -> Option<(usize, usize)> {
    match data {
        [] => None,
        [b, ..] if *b < 252 => Some((*b as usize, 1)),
        [_] => None,
        [b0, b1, ..] => Some((4 * *b1 as usize + *b0 as usize, 2)),
    }
}

/// The frames of a packet: their offsets and sizes, and the bytes the packet takes (opus_packet_parse_impl, with
/// RFC 8251 section 4's padding count).
fn parse_packet(data: &[u8], self_delimited: bool, frames: &mut [(usize, usize); 48]) -> Result<(usize, usize), Error> {
    let bad = Error::InvalidPacket;
    let framesize = toc_info(*data.first().ok_or(bad)?).2;
    let mut pos = 1usize;
    let mut len = data.len() as isize - 1;
    let mut last_size = len;
    let mut cbr = false;
    let count;
    let mut size = [0isize; 48];
    match data[0] & 3 {
        0 => count = 1,
        1 => {
            count = 2;
            cbr = true;
            if !self_delimited {
                if len & 1 != 0 { return Err(bad); }
                last_size = len / 2;
                size[0] = last_size;
            }
        }
        2 => {
            count = 2;
            let (s, bytes) = parse_size(&data[pos..]).ok_or(bad)?;
            len -= bytes as isize;
            if s as isize > len { return Err(bad); }
            size[0] = s as isize;
            pos += bytes;
            last_size = len - size[0];
        }
        _ => {
            if len < 1 { return Err(bad); }
            let ch = data[pos];
            pos += 1;
            count = (ch & 0x3F) as usize;
            if count == 0 || framesize * count > MAX_PACKET { return Err(bad); }
            len -= 1;
            if ch & 0x40 != 0 {
                loop {
                    if len <= 0 { return Err(bad); }
                    let p = data[pos] as isize;
                    pos += 1;
                    len -= 1;
                    len -= if p == 255 { 254 } else { p };
                    if p != 255 { break; }
                }
            }
            if len < 0 { return Err(bad); }
            cbr = ch & 0x80 == 0;
            if !cbr {
                last_size = len;
                for s in size.iter_mut().take(count - 1) {
                    let (v, bytes) = parse_size(&data[pos..]).ok_or(bad)?;
                    len -= bytes as isize;
                    if v as isize > len { return Err(bad); }
                    *s = v as isize;
                    pos += bytes;
                    last_size -= bytes as isize + v as isize;
                }
                if last_size < 0 { return Err(bad); }
            } else if !self_delimited {
                last_size = len / count as isize;
                if last_size * count as isize != len { return Err(bad); }
                for s in size.iter_mut().take(count - 1) { *s = last_size; }
            }
        }
    }
    if self_delimited {
        let (v, bytes) = parse_size(&data[pos..]).ok_or(bad)?;
        len -= bytes as isize;
        if v as isize > len { return Err(bad); }
        size[count - 1] = v as isize;
        pos += bytes;
        if cbr {
            if v as isize * count as isize > len { return Err(bad); }
            for s in size.iter_mut().take(count - 1) { *s = v as isize; }
        } else if v as isize > last_size {
            return Err(bad);
        }
    } else {
        if last_size > 1275 { return Err(bad); }
        size[count - 1] = last_size;
    }
    for i in 0..count {
        frames[i] = (pos, size[i] as usize);
        pos += size[i] as usize;
    }
    if pos > data.len() { return Err(bad); }
    Ok((count, pos))
}

/// Mixes `a` into `b` over 2.5 ms with the CELT window's square as `b`'s weight; the result goes to `b`, or to `a`
/// when `into_a`.
fn smooth_fade(a: &mut [i16], b: &mut [i16], channels: usize, into_a: bool) {
    for i in 0..F2_5 {
        let wi = t::WINDOW[i] as i32;
        let w = (wi * wi) >> 15;
        for c in 0..channels {
            let k = i * channels + c;
            let v = ((w * b[k] as i32 + (32767 - w) * a[k] as i32) >> 15) as i16;
            if into_a { a[k] = v } else { b[k] = v }
        }
    }
}

/// An Opus decoder of one stream to one or two channels at 48 kHz.
pub struct Decoder {
    channels: usize,
    celt: Celt,
    silk: Box<Silk>,
    ctl: Control,
    stream_channels: usize,
    bandwidth: usize,
    mode: Mode,
    prev_mode: Option<Mode>,
    frame_size: usize,
    prev_redundancy: bool,
    /// The range decoder's final state after the last packet (OPUS_GET_FINAL_RANGE).
    pub range_final: u32,
    silk_pcm: Vec<i16>,
}

impl Decoder {
    pub fn new(channels: usize) -> Self {
        let channels = channels.clamp(1, 2);
        Decoder {
            channels, celt: Celt::new(channels), silk: Box::new(Silk::new()),
            ctl: Control { n_channels_api: channels, n_channels_internal: channels, ..Default::default() },
            stream_channels: channels, bandwidth: 0, mode: Mode::Celt, prev_mode: None, frame_size: F2_5, prev_redundancy: false,
            range_final: 0, silk_pcm: vec![0; 2880 * 2],
        }
    }

    /// OPUS_RESET_STATE: as after `new`, for a seek.
    pub fn reset(&mut self) {
        self.celt.reset();
        self.silk.reset();
        self.stream_channels = self.channels;
        self.bandwidth = 0;
        self.mode = Mode::Celt;
        self.prev_mode = None;
        self.frame_size = F2_5;
        self.prev_redundancy = false;
        self.range_final = 0;
    }

    /// Decodes a packet, or conceals a lost one (`None`) of `frame_size` samples, into `pcm` (interleaved); returns
    /// the samples a channel.
    pub fn decode(&mut self, packet: Option<&[u8]>, pcm: &mut [i16], frame_size: usize) -> Result<usize, Error> {
        let frame_size = frame_size.min(pcm.len() / self.channels);
        self.decode_native(packet, pcm, frame_size, false).map(|r| r.0)
    }

    /// The speech layer's last frame of the middle or the difference, at its own rate: what an encoder has too.
    #[cfg(test)]
    pub fn speech(&self, part: usize) -> &[i16] { self.silk.heard(part) }

    /// opus_decode_native: the samples a channel and the bytes the packet took.
    fn decode_native(&mut self, packet: Option<&[u8]>, pcm: &mut [i16], frame_size: usize, self_delimited: bool) -> Result<(usize, usize), Error> {
        let data = match packet {
            Some(d) if !d.is_empty() => d,
            _ => return self.decode_frame(None, pcm, frame_size).map(|n| (n, 0)),
        };
        let (mode, bw, size, ch) = toc_info(data[0]);
        self.mode = mode;
        self.bandwidth = bw;
        self.frame_size = size;
        self.stream_channels = ch;
        let mut frames = [(0usize, 0usize); 48];
        let (count, used) = parse_packet(data, self_delimited, &mut frames)?;
        if count * self.frame_size > frame_size { return Err(Error::BufferTooSmall); }
        let mut nb = 0;
        for &(off, len) in frames.iter().take(count) {
            nb += self.decode_frame(Some(&data[off..off + len]), &mut pcm[nb * self.channels..], frame_size - nb)?;
        }
        Ok((nb, used))
    }

    /// opus_decode_frame: one frame of a packet, or concealment when `data` is shorter than 2 bytes.
    fn decode_frame(&mut self, data: Option<&[u8]>, pcm: &mut [i16], mut frame_size: usize) -> Result<usize, Error> {
        let ch = self.channels;
        if frame_size < F2_5 { return Err(Error::BufferTooSmall); }
        let data = match data {
            Some(d) if d.len() > 1 => Some(d),
            _ => {
                frame_size = frame_size.min(self.frame_size);
                None
            }
        };
        let audiosize;
        let mode;
        if data.is_some() {
            audiosize = self.frame_size;
            mode = self.mode;
        } else {
            audiosize = frame_size;
            match self.prev_mode {
                None => {
                    pcm[..audiosize * ch].iter_mut().for_each(|v| *v = 0);
                    return Ok(audiosize);
                }
                Some(m) => mode = m,
            }
        }
        if data.is_none() && frame_size > F20 && mode != Mode::Silk {
            let mut nb = 0;
            while nb < frame_size {
                if self.decode_frame(None, &mut pcm[nb * ch..], F20)? != F20 { return Err(Error::InvalidPacket); }
                nb += F20;
            }
            return Ok(frame_size);
        }
        let mut pcm_transition = [0i16; F5 * 2];
        let mut transition = false;
        if data.is_some()
            && self.prev_mode.is_some()
            && ((mode == Mode::Celt && self.prev_mode != Some(Mode::Celt) && !self.prev_redundancy)
                || (mode != Mode::Celt && self.prev_mode == Some(Mode::Celt)))
        {
            transition = true;
            if mode == Mode::Celt {
                let _ = self.decode_frame(None, &mut pcm_transition, F5.min(audiosize));
            }
        }
        if audiosize > frame_size { return Err(Error::BufferTooSmall); }
        frame_size = audiosize;
        let bytes = data.unwrap_or(&[]);
        let mut dec = Range::new(bytes);
        let mut silk_pcm = core::mem::take(&mut self.silk_pcm);
        if mode != Mode::Celt {
            if self.prev_mode == Some(Mode::Celt) { self.silk.reset(); }
            self.ctl.payload_size_ms = (1000 * audiosize as i32 / 48000).max(10);
            if data.is_some() {
                self.ctl.n_channels_internal = self.stream_channels;
                self.ctl.internal_sample_rate = if mode == Mode::Silk { [8000, 12000, 16000, 16000, 16000][self.bandwidth] } else { 16000 };
            }
            let lost = if data.is_none() { PACKET_LOST } else { DECODE_NORMAL };
            let mut decoded = 0;
            while decoded < frame_size {
                let out = &mut silk_pcm[decoded * ch..];
                let n = match self.silk.decode(&mut self.ctl, lost, decoded == 0, &mut dec, out) {
                    Ok(n) => n,
                    Err(()) if lost == PACKET_LOST => {
                        out[..frame_size * ch].iter_mut().for_each(|v| *v = 0);
                        frame_size
                    }
                    Err(()) => {
                        self.silk_pcm = silk_pcm;
                        return Err(Error::InvalidPacket);
                    }
                };
                decoded += n;
            }
        }
        let mut len = bytes.len() as isize;
        let mut redundancy = false;
        let mut celt_to_silk = false;
        let mut redundancy_bytes = 0usize;
        if mode != Mode::Celt && data.is_some() && dec.tell() as isize + 17 + 20 * (mode == Mode::Hybrid) as isize <= 8 * len {
            redundancy = if mode == Mode::Hybrid { dec.bit_logp(12) } else { true };
            if redundancy {
                celt_to_silk = dec.bit_logp(1);
                let rb = if mode == Mode::Hybrid { dec.uint(256) as isize + 2 } else { len - ((dec.tell() as isize + 7) >> 3) };
                len -= rb;
                if len * 8 < dec.tell() as isize {
                    len = 0;
                    redundancy = false;
                } else {
                    redundancy_bytes = rb as usize;
                    dec.shrink(redundancy_bytes as u32);
                }
            }
        }
        let len = len.max(0) as usize;
        let start_band = if mode != Mode::Celt { 17 } else { 0 };
        self.celt.end = [13, 17, 17, 19, 21][self.bandwidth];
        self.celt.stream_channels = self.stream_channels;
        if redundancy { transition = false; }
        if transition && mode != Mode::Celt {
            let _ = self.decode_frame(None, &mut pcm_transition, F5.min(audiosize));
        }
        let mut redundant_audio = [0i16; F5 * 2];
        let mut redundant_rng = 0u32;
        let redundant_data = &bytes[len.min(bytes.len())..(len + redundancy_bytes).min(bytes.len())];
        if redundancy && celt_to_silk {
            self.celt.start = 0;
            let _ = self.celt.decode(Some(redundant_data), &mut redundant_audio, F5, None);
            redundant_rng = self.celt.rng;
        }
        self.celt.start = start_band;
        let mut celt_failed = false;
        if mode != Mode::Silk {
            let celt_frame_size = F20.min(frame_size);
            if Some(mode) != self.prev_mode && self.prev_mode.is_some() && !self.prev_redundancy { self.celt.reset(); }
            celt_failed = self.celt.decode(data.map(|d| &d[..len]), pcm, celt_frame_size, Some(&mut dec)).is_err();
        } else {
            pcm[..frame_size * ch].iter_mut().for_each(|v| *v = 0);
            if self.prev_mode == Some(Mode::Hybrid) && !(redundancy && celt_to_silk && self.prev_redundancy) {
                self.celt.start = 0;
                let _ = self.celt.decode(Some(&[0xFF, 0xFF]), pcm, F2_5, None);
            }
        }
        if mode != Mode::Celt {
            for (p, s) in pcm[..frame_size * ch].iter_mut().zip(silk_pcm.iter()) {
                *p = (*p as i32 + *s as i32).clamp(-32768, 32767) as i16;
            }
        }
        self.silk_pcm = silk_pcm;
        if redundancy && !celt_to_silk {
            self.celt.reset();
            self.celt.start = 0;
            let _ = self.celt.decode(Some(redundant_data), &mut redundant_audio, F5, None);
            redundant_rng = self.celt.rng;
            smooth_fade(&mut pcm[ch * (frame_size - F2_5)..], &mut redundant_audio[ch * F2_5..], ch, true);
        }
        if redundancy && celt_to_silk {
            pcm[..ch * F2_5].copy_from_slice(&redundant_audio[..ch * F2_5]);
            smooth_fade(&mut redundant_audio[ch * F2_5..], &mut pcm[ch * F2_5..], ch, false);
        }
        if transition {
            if audiosize >= F5 {
                pcm[..ch * F2_5].copy_from_slice(&pcm_transition[..ch * F2_5]);
                smooth_fade(&mut pcm_transition[ch * F2_5..], &mut pcm[ch * F2_5..], ch, false);
            } else {
                smooth_fade(&mut pcm_transition, pcm, ch, false);
            }
        }
        self.range_final = if len <= 1 { 0 } else { dec.rng ^ redundant_rng };
        self.prev_mode = Some(mode);
        self.prev_redundancy = redundancy && !celt_to_silk;
        if celt_failed { Err(Error::InvalidPacket) } else { Ok(audiosize) }
    }
}

/// An Opus multistream decoder (RFC 7845 section 5.1.1): `streams` streams, the first `coupled` of them stereo, to
/// `channels` channels by `mapping` (255 is silence).
pub struct MultiStream {
    decoders: Vec<Decoder>,
    coupled: usize,
    channels: usize,
    mapping: Vec<u8>,
    buf: Vec<i16>,
}

impl MultiStream {
    pub fn new(channels: usize, streams: usize, coupled: usize, mapping: &[u8]) -> Option<Self> {
        if channels == 0 || channels > 255 || streams == 0 || coupled > streams || streams + coupled > 255 || mapping.len() != channels {
            return None;
        }
        if mapping.iter().any(|&m| m != 255 && m as usize >= streams + coupled) { return None; }
        let decoders = (0..streams).map(|s| Decoder::new(if s < coupled { 2 } else { 1 })).collect();
        Some(MultiStream { decoders, coupled, channels, mapping: mapping.to_vec(), buf: vec![0; MAX_PACKET * 2] })
    }

    pub fn reset(&mut self) {
        for d in self.decoders.iter_mut() { d.reset(); }
    }

    /// Decodes a multistream packet, or conceals a lost one, into `pcm` (interleaved); returns the samples a channel.
    pub fn decode(&mut self, packet: Option<&[u8]>, pcm: &mut [i16], frame_size: usize) -> Result<usize, Error> {
        let frame_size = frame_size.min(pcm.len() / self.channels).min(MAX_PACKET);
        let n = self.decoders.len();
        let mut pos = 0usize;
        let mut samples = 0usize;
        for s in 0..n {
            let stereo = s < self.coupled;
            let data = match packet {
                Some(p) => {
                    if pos >= p.len() { return Err(Error::InvalidPacket); }
                    Some(&p[pos..])
                }
                None => None,
            };
            let mut buf = core::mem::take(&mut self.buf);
            let r = self.decoders[s].decode_native(data, &mut buf, frame_size, s + 1 != n);
            let (got, used) = match r {
                Ok(v) => v,
                Err(e) => {
                    self.buf = buf;
                    return Err(e);
                }
            };
            if s > 0 && got != samples {
                self.buf = buf;
                return Err(Error::InvalidPacket);
            }
            samples = got;
            pos += used;
            for (c, &m) in self.mapping.iter().enumerate() {
                let m = m as usize;
                let src = if stereo && m == 2 * s {
                    Some(0)
                } else if stereo && m == 2 * s + 1 {
                    Some(1)
                } else if !stereo && m == self.coupled + s {
                    Some(0)
                } else {
                    None
                };
                if let Some(k) = src {
                    let sc = if stereo { 2 } else { 1 };
                    for i in 0..got { pcm[i * self.channels + c] = buf[i * sc + k]; }
                }
            }
            self.buf = buf;
        }
        for (c, &m) in self.mapping.iter().enumerate() {
            if m == 255 {
                for i in 0..samples { pcm[i * self.channels + c] = 0; }
            }
        }
        Ok(samples)
    }
}
