//! Ogg Opus (RFC 7845) read from memory for `play` (268-APP-0258): the identification and comment headers, channel
//! mappings 0 and 1 (up to eight channels), the pre-skip, the output gain and the granule positions that trim the
//! start and end. The stream's packets are walked once when it is opened, for its length and a seek point per page;
//! a seek decodes from 80 ms before its target and drops what comes before it, as RFC 7845 section 4.6 advises. The
//! memory is the caller's quota (MC-11.4).
use super::{packet_samples, MultiStream, MAX_PACKET};
use crate::ogg::{self, Packet, Packets};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// What the identification header and the walk over the packets tell of a stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// The output channels, 1 to 8.
    pub channels: u8,
    /// The rate the encoder was given; the output is at 48 kHz.
    pub input_rate: u32,
    /// The output gain in 1/256 dB.
    pub gain: i16,
    /// The stream's average bit rate.
    pub kbps: u32,
    /// Samples at 48 kHz decoded before the stream's start: the pre-skip, moved by the first granule position.
    pub skip: u32,
    /// Samples from `skip` to the end the last granule position gives.
    pub total: u64,
    /// The bytes the decoder holds, its seek points included.
    pub memory: usize,
}

/// Why a stream is not decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { NotOgg, Codec, Damaged, Mapping, TooLarge }

impl Error {
    /// The reason in words, for a refusal.
    pub fn describe(self) -> &'static str {
        match self {
            Error::NotOgg => "not an Ogg stream",
            Error::Codec => "an Ogg stream with no Opus in it",
            Error::Damaged => "its Opus headers are damaged",
            Error::Mapping => "its Opus channel mapping is not 0 or 1 (ambisonics or unnamed channels), which is not read",
            Error::TooLarge => "its stream needs more memory than its quota",
        }
    }
}

/// One packet's samples: where the first is, counted from the stream's first decoded sample, and how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block { pub first: u64, pub samples: usize }

/// The longest packet kept: 120 ms of 255 streams at their highest rate is less.
const PACKET_LIMIT: usize = 256 * 1024;
/// The samples decoded before a seek's target and dropped (RFC 7845 section 4.6).
const PRE_ROLL: u64 = 3840;
/// Mapping family 1's channel order (Vorbis') to WAV's, for 3 to 8 channels.
const ORDER: [&[u8]; 9] = [
    &[], &[0], &[0, 1], &[0, 2, 1], &[0, 1, 2, 3], &[0, 2, 1, 3, 4], &[0, 2, 1, 5, 3, 4], &[0, 2, 1, 6, 5, 3, 4],
    &[0, 2, 1, 7, 5, 6, 3, 4],
];
/// 10^(2^k / 5120) in Q32: a gain of 2^k/256 dB.
const GAIN_UP: [u64; 15] = [
    4296899279, 4298832131, 4302700443, 4310447514, 4325983526, 4357223741, 4420382605, 4549460108, 4819032567,
    5407043472, 6807064429, 10788470075, 27099411597, 170985727783, 6807064429274,
];
/// 10^(-2^k / 5120) in Q32.
const GAIN_DOWN: [u64; 16] = [
    4293036182, 4291105936, 4287248048, 4279542673, 4264173445, 4233600378, 4173110276, 4054710589, 3827893632,
    3411613790, 2709941160, 1709857278, 680706443, 107884701, 2709941, 1710,
];

/// The output gain in 1/256 dB as a factor in Q32.
fn gain_factor(gain: i16) -> u64 {
    let (table, bits): (&[u64], u32) = if gain >= 0 { (&GAIN_UP, gain as u32) } else { (&GAIN_DOWN, (gain as i32).unsigned_abs()) };
    let mut f: u64 = 1 << 32;
    for (k, &c) in table.iter().enumerate() {
        if bits >> k & 1 != 0 { f = ((f as u128 * c as u128 + (1 << 31)) >> 32) as u64; }
    }
    f
}

struct Budget { used: usize, quota: usize }

impl Budget {
    fn take(&mut self, bytes: usize) -> Result<(), Error> {
        let total = self.used.saturating_add(bytes);
        if total > self.quota { return Err(Error::TooLarge); }
        self.used = total;
        Ok(())
    }
}

/// The samples at 48 kHz a packet holds, from its first two bytes; 0 for an empty or broken one.
fn samples_of(p: &Packet) -> usize {
    if p.length == 0 || (p.head[0] & 3 == 3 && p.length < 2) { return 0; }
    packet_samples(&p.head[..p.length.min(2)]).unwrap_or(0)
}

/// TITLE, ARTIST and ALBUM from an OpusTags header (RFC 7845 section 5.2).
fn comments(data: &[u8]) -> Option<[Option<String>; 3]> {
    if !data.starts_with(b"OpusTags") { return None; }
    let mut at = 8;
    let word = |at: &mut usize| -> Option<u32> {
        let v = u32::from_le_bytes(data.get(*at..*at + 4)?.try_into().ok()?);
        *at += 4;
        Some(v)
    };
    let vendor = word(&mut at)? as usize;
    at = at.checked_add(vendor)?;
    let count = word(&mut at)?;
    let mut tags: [Option<String>; 3] = [None, None, None];
    for _ in 0..count {
        let len = word(&mut at)? as usize;
        let text = data.get(at..at.checked_add(len)?)?;
        at += len;
        let Some(eq) = text.iter().position(|&c| c == b'=') else { continue };
        let Some(i) = ["TITLE", "ARTIST", "ALBUM"].iter().position(|t| t.as_bytes().eq_ignore_ascii_case(&text[..eq])) else { continue };
        if tags[i].is_none() { tags[i] = Some(String::from_utf8_lossy(&text[eq + 1..text.len().min(eq + 1 + 1024)]).into_owned()); }
    }
    Some(tags)
}

/// An Ogg Opus stream's decoder.
pub struct Decoder<'a> {
    bytes: &'a [u8],
    info: Info,
    packets: Packets,
    data: Vec<u8>,
    decoder: MultiStream,
    pcm: Vec<i16>,
    /// Mapping family 1's order to WAV's, else none.
    order: &'static [u8],
    gain: u64,
    /// A seek point per page that starts a packet: where the page is, and that packet's first sample.
    index: Vec<(u32, u64)>,
    position: u64,
    end: u64,
    last: usize,
    tags: [Option<String>; 3],
    /// Packets that did not decode, concealed for their length, and empty ones.
    pub skipped: u32,
}

impl<'a> Decoder<'a> {
    /// Reads the stream's headers, walks its packets and readies the first; within `quota` bytes.
    pub fn new(bytes: &'a [u8], quota: usize) -> Result<Self, Error> {
        let mut at = 0;
        let (mut any, mut found) = (false, None);
        while let Some(p) = ogg::find(bytes, at) {
            any = true;
            if p.flags & ogg::FIRST == 0 { break; }
            if p.body.starts_with(b"OpusHead") { found = Some((p.serial, p.at)); break; }
            at = p.end();
        }
        let Some((serial, first)) = found else { return Err(if any { Error::Codec } else { Error::NotOgg }) };
        let d = Error::Damaged;
        let mut budget = Budget { used: 0, quota };
        budget.take(PACKET_LIMIT + core::mem::size_of::<Self>())?;
        let mut packets = Packets::new(serial, first, PACKET_LIMIT);
        let mut data = Vec::new();
        packets.next(bytes, Some(&mut data)).ok_or(d)?;
        if data.len() < 19 || !data.starts_with(b"OpusHead") || data[8] & 0xF0 != 0 { return Err(d); }
        let channels = data[9] as usize;
        let pre_skip = u16::from_le_bytes([data[10], data[11]]) as u32;
        let input_rate = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
        let gain = i16::from_le_bytes([data[16], data[17]]);
        let (streams, coupled, mapping, order): (usize, usize, Vec<u8>, &'static [u8]) = match data[18] {
            0 => {
                if !(1..=2).contains(&channels) { return Err(d); }
                (1, channels - 1, (0..channels as u8).collect(), &[])
            }
            1 => {
                if !(1..=8).contains(&channels) || data.len() < 21 + channels { return Err(d); }
                (data[19] as usize, data[20] as usize, data[21..21 + channels].to_vec(), ORDER[channels])
            }
            _ => return Err(Error::Mapping),
        };
        let decoder = MultiStream::new(channels, streams, coupled, &mapping).ok_or(d)?;
        // Each stream's CELT history, SILK state and buffer; the multistream buffer and the output.
        let stream = core::mem::size_of::<super::Decoder>() + core::mem::size_of::<super::silk::Silk>() + 2 * 2168 * 4 + 2880 * 4;
        budget.take(streams * stream + MAX_PACKET * 4 + MAX_PACKET * channels * 2)?;
        packets.next(bytes, Some(&mut data)).ok_or(d)?;
        let tags = comments(&data).ok_or(d)?;
        let start = packets.clone();
        let mut walk = start.clone();
        let (mut end, mut last_page) = (0u64, usize::MAX);
        let (mut first_granule, mut last_granule) = (None::<(i64, u64)>, None::<i64>);
        let mut index = Vec::new();
        while let Some(p) = walk.next(bytes, None) {
            if p.page != last_page {
                budget.take(16)?;
                index.push((p.page as u32, end));
                last_page = p.page;
            }
            end += samples_of(&p) as u64;
            // The first page's position places the start (but on the last page it trims the end), the last one the end.
            if let Some(g) = p.granule {
                if first_granule.is_none() && !p.last { first_granule = Some((g, end)); }
                last_granule = Some(g);
            }
        }
        let shift = first_granule.map_or(0, |(g, e)| g as i128 - e as i128);
        let skip = (pre_skip as i128 - shift).clamp(0, end as i128) as u64;
        let stop = last_granule.map_or(end as i128, |g| (g as i128 - shift).clamp(0, end as i128)) as u64;
        let total = stop.saturating_sub(skip);
        let audio = (bytes.len() - start.position().min(bytes.len())) as u64;
        let kbps = if total > 0 { (audio * 8 * 48 / total) as u32 } else { 0 };
        let info = Info { channels: channels as u8, input_rate, gain, kbps, skip: skip as u32, total, memory: budget.used };
        Ok(Decoder {
            bytes, info, packets: start, data, decoder, pcm: vec![0; MAX_PACKET * channels], order, gain: gain_factor(gain),
            index, position: 0, end, last: 0, tags, skipped: 0,
        })
    }

    /// The stream's channels, input rate, gain, bit rate and length.
    pub fn info(&self) -> &Info { &self.info }

    /// A comment by its name (TITLE, ARTIST or ALBUM, in any case).
    pub fn tag(&self, name: &str) -> Option<String> {
        let i = ["TITLE", "ARTIST", "ALBUM"].iter().position(|t| t.eq_ignore_ascii_case(name))?;
        self.tags[i].clone()
    }

    /// Pages of the stream lost, and packets dropped as too long.
    pub fn lost(&self) -> u32 { self.packets.lost }

    /// Bytes that were not part of a good page.
    pub fn junk(&self) -> usize { self.packets.junk }

    /// Sample `index` of the last block on `channel`, in WAV's channel order, as 24 bits with the output gain.
    pub fn sample(&self, index: usize, channel: usize) -> i32 {
        let c = self.order.get(channel).map_or(channel, |&c| c as usize);
        let v = self.pcm[index * self.info.channels as usize + c] as i64;
        ((v * self.gain as i64) >> 24).clamp(-(1 << 23), (1 << 23) - 1) as i32
    }

    /// The next packet's samples; None at the end of the stream.
    pub fn next_block(&mut self) -> Option<Block> {
        loop {
            let p = self.packets.next(self.bytes, Some(&mut self.data))?;
            let n = samples_of(&p);
            if n == 0 {
                self.skipped += 1;
                continue;
            }
            let ch = self.info.channels as usize;
            if self.decoder.decode(Some(&self.data), &mut self.pcm, MAX_PACKET) != Ok(n) {
                // Concealed for the packet's length, so that positions stay those of the walk.
                self.skipped += 1;
                let mut got = 0;
                while got < n {
                    match self.decoder.decode(None, &mut self.pcm[got * ch..], n - got) {
                        Ok(k) if k > 0 => got += k,
                        _ => {
                            self.pcm[got * ch..n * ch].fill(0);
                            break;
                        }
                    }
                }
            }
            let block = Block { first: self.position, samples: n };
            self.position += n as u64;
            self.last = n;
            return Some(block);
        }
    }

    /// Decodes the block that holds sample `target` (counted from the first decoded sample, `skip` included), from
    /// 80 ms before it, and goes on from the block after it. None past the end.
    pub fn seek(&mut self, target: u64) -> Option<Block> {
        if target >= self.end || self.index.is_empty() {
            self.packets.seek(self.bytes.len());
            self.last = 0;
            return None;
        }
        let from = target.saturating_sub(PRE_ROLL);
        let i = self.index.partition_point(|&(_, s)| s <= from).saturating_sub(1);
        let (page, first) = self.index[i];
        self.packets.seek(page as usize);
        self.decoder.reset();
        self.position = first;
        loop {
            let block = self.next_block()?;
            if block.first + block.samples as u64 > target { return Some(block); }
        }
    }
}
