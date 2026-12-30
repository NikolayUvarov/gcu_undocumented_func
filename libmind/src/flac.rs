//! FLAC (RFC 9639) decoded from bytes in memory, for `play` (268-APP-0253): the stream's info, its Vorbis comments and
//! cover, then its frames one at a time. A frame that fails a check (its header's CRC-8, a field out of range, a sample
//! out of its width, its CRC-16) is skipped and counted, never passed on; the memory is the caller's quota (MC-11.4).
use alloc::vec::Vec;

/// What the stream says about itself (STREAMINFO).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info { pub min_block: u16, pub max_block: u16, pub max_frame: u32, pub rate: u32, pub channels: u8, pub bits: u8, pub total: u64, pub md5: [u8; 16] }

/// Why a stream is refused before its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { NotFlac, Metadata, TooLarge }

impl Error {
    pub fn describe(self) -> &'static str {
        match self {
            Error::NotFlac => "not a FLAC stream",
            Error::Metadata => "its metadata blocks are malformed",
            Error::TooLarge => "its blocks need more memory than its quota",
        }
    }
}

/// One decoded frame: its first sample's number, its length in samples per channel, its rate and its sample width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block { pub first: u64, pub samples: usize, pub rate: u32, pub bits: u8 }

/// A picture block: the front cover (type 3) when there is one, else the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture<'a> { pub kind: u32, pub mime: &'a [u8], pub width: u32, pub height: u32, pub data: &'a [u8] }

/// The bytes a decoder needs besides the stream: the working samples (i64) and the output (i32) of the longest block.
pub fn memory(info: &Info) -> usize { info.max_block as usize * info.channels as usize * 12 }

pub struct Decoder<'a> {
    bytes: &'a [u8],
    first: usize,
    at: usize,
    comments: Option<(usize, usize)>,
    picture: Option<Picture<'a>>,
    frames: Frames,
    /// Frames that failed a check and were skipped.
    pub skipped: u32,
    /// Bytes between frames that began no frame.
    pub junk: usize,
}

/// The frames of a stream one at a time, from whatever bytes of it are at hand (269-APP-0272).
pub struct Frames { info: Info, work: Vec<i64>, out: Vec<i32>, last: Option<Block> }

fn be(bytes: &[u8]) -> u64 { bytes.iter().fold(0, |value, &byte| value << 8 | byte as u64) }
fn le32(bytes: &[u8], at: usize) -> Option<usize> { Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize) }
fn be32(bytes: &[u8], at: usize) -> Option<usize> { Some(be(bytes.get(at..at + 4)?) as usize) }

// An ID3v2 tag some files carry before "fLaC": its length, footer included.
fn id3_length(bytes: &[u8]) -> usize {
    if bytes.len() < 10 || &bytes[..3] != b"ID3" || bytes[6..10].iter().any(|&b| b & 0x80 != 0) { return 0; }
    let size = bytes[6..10].iter().fold(0usize, |value, &b| value << 7 | b as usize);
    10 + size + if bytes[5] & 0x10 != 0 { 10 } else { 0 }
}

impl<'a> Decoder<'a> {
    /// Reads the metadata blocks up to the first frame; refused when the blocks of STREAMINFO's longest frame would take
    /// more than `quota` bytes.
    pub fn new(bytes: &'a [u8], quota: usize) -> Result<Self, Error> {
        let mut at = id3_length(bytes);
        if bytes.get(at..at + 4) != Some(b"fLaC") { return Err(Error::NotFlac); }
        at += 4;
        let (mut info, mut comments, mut picture) = (None, None, None::<Picture>);
        loop {
            let head = bytes.get(at..at + 4).ok_or(Error::Metadata)?;
            let (last, kind, length) = (head[0] & 0x80 != 0, head[0] & 0x7F, be(&head[1..4]) as usize);
            let body = bytes.get(at + 4..at + 4 + length).ok_or(Error::Metadata)?;
            match kind {
                0 if info.is_none() && at == id3_length(bytes) + 4 => info = Some(stream_info(body)?),
                0 => return Err(Error::Metadata),
                4 if comments.is_none() => { check_comments(body)?; comments = Some((at + 4, length)); }
                6 => {
                    let found = Picture::parse(body).ok_or(Error::Metadata)?;
                    if picture.is_none_or(|p| p.kind != 3 && found.kind == 3) { picture = Some(found); }
                }
                127 => return Err(Error::Metadata),
                _ => {}
            }
            at += 4 + length;
            if last { break; }
        }
        let info = info.ok_or(Error::Metadata)?;
        Ok(Self { bytes, first: at, at, comments, picture, frames: Frames::new(info, quota)?, skipped: 0, junk: 0 })
    }

    pub fn info(&self) -> &Info { &self.frames.info }
    pub fn picture(&self) -> Option<Picture<'a>> { self.picture }

    /// The value of the first Vorbis comment named `name` (case ignored), when it is UTF-8.
    pub fn comment(&self, name: &str) -> Option<&'a str> {
        let (at, length) = self.comments?;
        let body = &self.bytes[at..at + length];
        let mut i = 4 + le32(body, 0)?;
        let count = le32(body, i)?;
        i += 4;
        for _ in 0..count {
            let size = le32(body, i)?;
            let entry = &body[i + 4..i + 4 + size];
            i += 4 + size;
            let Some(equals) = entry.iter().position(|&b| b == b'=') else { continue };
            if entry[..equals].eq_ignore_ascii_case(name.as_bytes()) { return core::str::from_utf8(&entry[equals + 1..]).ok(); }
        }
        None
    }

    /// The samples of `channel` in the last frame decoded.
    pub fn samples(&self, channel: usize) -> &[i32] { self.frames.samples(channel) }

    /// The next frame that passes its checks, or None at the end of the stream.
    pub fn next_frame(&mut self) -> Option<Block> {
        while self.at + 2 <= self.bytes.len() {
            if !is_sync(self.bytes, self.at) {
                let next = find_sync(self.bytes, self.at + 1).unwrap_or(self.bytes.len());
                self.junk += next - self.at;
                self.at = next;
                continue;
            }
            match self.frames.decode(self.bytes, self.at) {
                Some((block, end)) => { self.at = end; return Some(block); }
                None => { self.skipped += 1; self.at = find_sync(self.bytes, self.at + 1).unwrap_or(self.bytes.len()); }
            }
        }
        self.junk += self.bytes.len() - self.at.min(self.bytes.len());
        self.at = self.bytes.len();
        self.frames.last = None;
        None
    }

    /// Decodes the frame that holds sample `target` (None past the end) and continues from the frame after it: a bisection over the bytes by the frames' own sample numbers, then frame by frame.
    pub fn seek(&mut self, target: u64) -> Option<Block> {
        let (mut low, mut high) = (self.first, self.bytes.len());
        let near = (self.frames.info.max_frame as usize).max(4096) * 2;
        while high - low > near {
            let middle = low + (high - low) / 2;
            match self.frames.find(self.bytes, middle, high) {
                Some((at, block, _)) if block.first <= target => low = at,
                _ => high = middle,
            }
        }
        self.at = low;
        while let Some(block) = self.next_frame() { if block.first + block.samples as u64 > target { return Some(block); } }
        None
    }
}

impl Info {
    /// What a stream whose first bytes are `head`, 42 of them, says of itself.
    pub fn read(head: &[u8]) -> Option<Self> {
        let head = head.get(..42)?;
        if head[..4] != *b"fLaC" || head[4] & 0x7F != 0 || head[5..8] != [0, 0, 34] { return None; }
        stream_info(&head[8..]).ok()
    }
}

impl Frames {
    /// Refused when STREAMINFO's longest block would take more than `quota` bytes.
    pub fn new(info: Info, quota: usize) -> Result<Self, Error> {
        let need = info.max_block as usize * info.channels as usize;
        if memory(&info) > quota { return Err(Error::TooLarge); }
        let (mut work, mut out) = (Vec::new(), Vec::new());
        work.try_reserve_exact(need).map_err(|_| Error::TooLarge)?;
        out.try_reserve_exact(need).map_err(|_| Error::TooLarge)?;
        work.resize(need, 0);
        out.resize(need, 0);
        Ok(Self { info, work, out, last: None })
    }

    pub fn info(&self) -> &Info { &self.info }

    /// The samples of `channel` in the last frame decoded.
    pub fn samples(&self, channel: usize) -> &[i32] {
        let Some(block) = self.last else { return &[] };
        if channel >= self.info.channels as usize { return &[]; }
        let from = channel * self.info.max_block as usize;
        &self.out[from..from + block.samples]
    }

    /// The first frame that passes its checks at or after `from` and starts before `limit`: where it is, and its end.
    pub fn find(&mut self, bytes: &[u8], from: usize, limit: usize) -> Option<(usize, Block, usize)> {
        let mut at = from;
        while let Some(sync) = find_sync(bytes, at).filter(|&sync| sync < limit) {
            if let Some((block, end)) = self.decode(bytes, sync) { return Some((sync, block, end)); }
            at = sync + 1;
        }
        None
    }

    /// The frame that begins at `at`, and its end; None when it fails a check.
    pub fn decode(&mut self, bytes: &[u8], at: usize) -> Option<(Block, usize)> {
        let decoded = self.frame(bytes, at);
        self.last = decoded.map(|(block, _)| block);
        decoded
    }

    // One frame at `at`: its header, its subframes, its padding and CRC-16, then the channels decorrelated.
    fn frame(&mut self, bytes: &[u8], at: usize) -> Option<(Block, usize)> {
        let (header, length) = parse_header(bytes, at, &self.info)?;
        let max = self.info.max_block as usize;
        if header.size > max || header.channels != self.info.channels as usize { return None; }
        let mut bits = Bits { bytes, position: (at + length) * 8 };
        for channel in 0..header.channels {
            let side = matches!((header.assignment, channel), (8, 1) | (9, 0) | (10, 1));
            let from = channel * max;
            subframe(&mut bits, &mut self.work[from..from + header.size], header.bits + side as u32)?;
        }
        let end = bits.position.div_ceil(8);
        let stored = bytes.get(end..end + 2)?;
        if crc16(&bytes[at..end]) != be(stored) as u16 { return None; }
        let (n, low, high) = (header.size, -(1i64 << (header.bits - 1)), (1i64 << (header.bits - 1)) - 1);
        for i in 0..n {
            for channel in 0..header.channels {
                let value = match header.assignment {
                    8 => if channel == 0 { self.work[i] } else { self.work[i] - self.work[max + i] },
                    9 => if channel == 0 { self.work[i] + self.work[max + i] } else { self.work[max + i] },
                    10 => {
                        let (side, mid) = (self.work[max + i], self.work[i] << 1 | (self.work[max + i] & 1));
                        if channel == 0 { (mid + side) >> 1 } else { (mid - side) >> 1 }
                    }
                    _ => self.work[channel * max + i],
                };
                if value < low || value > high { return None; }
                self.out[channel * max + i] = value as i32;
            }
        }
        let first = if header.variable { header.number } else { header.number * if self.info.min_block == self.info.max_block { max as u64 } else { n as u64 } };
        Some((Block { first, samples: n, rate: header.rate, bits: header.bits as u8 }, end + 2))
    }
}

fn stream_info(body: &[u8]) -> Result<Info, Error> {
    if body.len() != 34 { return Err(Error::Metadata); }
    let (min_block, max_block) = (be(&body[0..2]) as u16, be(&body[2..4]) as u16);
    let packed = be(&body[10..18]);
    let rate = (packed >> 44) as u32;
    let channels = ((packed >> 41) & 7) as u8 + 1;
    let bits = ((packed >> 36) & 31) as u8 + 1;
    let total = packed & ((1 << 36) - 1);
    if min_block < 16 || max_block < min_block || rate == 0 || bits < 4 { return Err(Error::Metadata); }
    Ok(Info { min_block, max_block, max_frame: be(&body[7..10]) as u32, rate, channels, bits, total, md5: body[18..34].try_into().map_err(|_| Error::Metadata)? })
}

fn check_comments(body: &[u8]) -> Result<(), Error> {
    let vendor = le32(body, 0).ok_or(Error::Metadata)?;
    let mut at = 4usize.checked_add(vendor).ok_or(Error::Metadata)?;
    let count = le32(body, at).ok_or(Error::Metadata)?;
    at += 4;
    for _ in 0..count {
        let size = le32(body, at).ok_or(Error::Metadata)?;
        at = at.checked_add(4 + size).filter(|&end| end <= body.len()).ok_or(Error::Metadata)?;
    }
    Ok(())
}

impl<'a> Picture<'a> {
    /// A picture block's body; Ogg's comments hold one too (`mind::ogg::Comments::picture`).
    pub fn parse(body: &'a [u8]) -> Option<Self> {
        let kind = be32(body, 0)? as u32;
        let mime_length = be32(body, 4)?;
        let mime = body.get(8..8usize.checked_add(mime_length)?)?;
        let at = 8 + mime_length;
        let described = be32(body, at)?;
        let at = at.checked_add(4 + described)?;
        let (width, height) = (be32(body, at)? as u32, be32(body, at + 4)? as u32);
        let size = be32(body, at + 16)?;
        let data = body.get(at + 20..(at + 20).checked_add(size)?)?;
        Some(Picture { kind, mime, width, height, data })
    }
}

struct Header { variable: bool, size: usize, rate: u32, assignment: u8, channels: usize, bits: u32, number: u64 }

fn is_sync(bytes: &[u8], at: usize) -> bool { bytes.get(at) == Some(&0xFF) && bytes.get(at + 1).is_some_and(|&b| b & 0xFE == 0xF8) }

fn find_sync(bytes: &[u8], from: usize) -> Option<usize> { (from..bytes.len().saturating_sub(1)).find(|&at| is_sync(bytes, at)) }

// The frame header at `at` and its length, its CRC-8 included; None when it is not one.
fn parse_header(bytes: &[u8], at: usize, info: &Info) -> Option<(Header, usize)> {
    let b = bytes.get(at..)?;
    if b.len() < 6 || !is_sync(b, 0) || b[3] & 1 != 0 { return None; }
    let (size_code, rate_code, assignment, bits_code) = (b[2] >> 4, b[2] & 15, b[3] >> 4, (b[3] >> 1) & 7);
    let leading = b[4].leading_ones();
    let (mut number, extra) = match leading { 0 => (b[4] as u64, 0), 2..=7 => ((b[4] & (0xFF >> (leading + 1))) as u64, leading as usize - 1), _ => return None };
    let mut i = 5;
    for _ in 0..extra {
        let c = *b.get(i)?;
        if c & 0xC0 != 0x80 { return None; }
        number = number << 6 | (c & 0x3F) as u64;
        i += 1;
    }
    let variable = b[1] & 1 == 1;
    if !variable && (extra > 5 || number >= 1 << 31) { return None; }
    let size = match size_code {
        0 => return None,
        1 => 192,
        2..=5 => 576 << (size_code - 2),
        6 => { i += 1; *b.get(i - 1)? as usize + 1 }
        7 => { i += 2; be(b.get(i - 2..i)?) as usize + 1 }
        _ => 256 << (size_code - 8),
    };
    let rate = match rate_code {
        0 => info.rate,
        1 => 88_200, 2 => 176_400, 3 => 192_000, 4 => 8_000, 5 => 16_000, 6 => 22_050, 7 => 24_000, 8 => 32_000, 9 => 44_100, 10 => 48_000, 11 => 96_000,
        12 => { i += 1; *b.get(i - 1)? as u32 * 1000 }
        13 => { i += 2; be(b.get(i - 2..i)?) as u32 }
        14 => { i += 2; be(b.get(i - 2..i)?) as u32 * 10 }
        _ => return None,
    };
    let bits = match bits_code { 0 => info.bits as u32, 1 => 8, 2 => 12, 4 => 16, 5 => 20, 6 => 24, 7 => 32, _ => return None };
    let channels = match assignment { 0..=7 => assignment as usize + 1, 8..=10 => 2, _ => return None };
    if size > 65_535 || rate == 0 || !(4..=32).contains(&bits) || crc8(&b[..i]) != *b.get(i)? { return None; }
    Some((Header { variable, size, rate, assignment, channels, bits, number }, i + 1))
}

// Bits read most significant first from a byte position onward.
struct Bits<'a> { bytes: &'a [u8], position: usize }

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Option<u64> {
        if count == 0 { return Some(0); }
        let end = self.position + count as usize;
        if end > self.bytes.len() * 8 { return None; }
        let byte = self.position >> 3;
        let mut window = [0u8; 8];
        let take = (self.bytes.len() - byte).min(8);
        window[..take].copy_from_slice(&self.bytes[byte..byte + take]);
        let value = u64::from_be_bytes(window) << (self.position & 7);
        self.position = end;
        Some(value >> (64 - count))
    }

    fn signed(&mut self, count: u32) -> Option<i64> {
        if count == 0 { return Some(0); }
        let value = self.read(count)?;
        Some(((value << (64 - count)) as i64) >> (64 - count))
    }

    // Zeros before the next one bit, at most `limit`.
    fn unary(&mut self, limit: u64) -> Option<u64> {
        let mut count = 0u64;
        loop {
            let (byte, bit) = (*self.bytes.get(self.position >> 3)?, self.position & 7);
            let rest = byte << bit;
            if rest != 0 {
                let zeros = rest.leading_zeros() as u64;
                self.position += zeros as usize + 1;
                count += zeros;
                return (count <= limit).then_some(count);
            }
            count += (8 - bit) as u64;
            self.position += 8 - bit;
            if count > limit { return None; }
        }
    }
}

// One subframe of `width`-bit samples into `out` (the block's length).
fn subframe(bits: &mut Bits, out: &mut [i64], width: u32) -> Option<()> {
    if bits.read(1)? != 0 { return None; }
    let kind = bits.read(6)? as usize;
    let wasted = if bits.read(1)? == 1 { bits.unary(width as u64)? as u32 + 1 } else { 0 };
    if wasted >= width { return None; }
    let width = width - wasted;
    match kind {
        0 => { let value = bits.signed(width)?; out.fill(value); }
        1 => for sample in out.iter_mut() { *sample = bits.signed(width)?; },
        8..=12 => {
            let order = kind - 8;
            if order > out.len() { return None; }
            for sample in &mut out[..order] { *sample = bits.signed(width)?; }
            residual(bits, out, order)?;
            for i in order..out.len() {
                let predicted = match order { 0 => 0, 1 => out[i - 1], 2 => 2 * out[i - 1] - out[i - 2], 3 => 3 * out[i - 1] - 3 * out[i - 2] + out[i - 3], _ => 4 * out[i - 1] - 6 * out[i - 2] + 4 * out[i - 3] - out[i - 4] };
                out[i] = fits(out[i] + predicted, width)?;
            }
        }
        32..=63 => {
            let order = kind - 31;
            if order > out.len() { return None; }
            for sample in &mut out[..order] { *sample = bits.signed(width)?; }
            let precision = bits.read(4)? as u32 + 1;
            let shift = bits.signed(5)?;
            if precision == 16 || shift < 0 { return None; }
            let mut coefficients = [0i64; 32];
            for c in &mut coefficients[..order] { *c = bits.signed(precision)?; }
            residual(bits, out, order)?;
            for i in order..out.len() {
                let sum: i64 = coefficients[..order].iter().zip(out[i - order..i].iter().rev()).map(|(c, s)| c * s).sum();
                out[i] = fits(out[i] + (sum >> shift), width)?;
            }
        }
        _ => return None,
    }
    if wasted > 0 { for sample in out.iter_mut() { *sample <<= wasted; } }
    Some(())
}

// A predicted sample kept only when it fits its subframe's width, so no later prediction can overflow.
fn fits(value: i64, width: u32) -> Option<i64> { (value >= -(1i64 << (width - 1)) && value < 1i64 << (width - 1)).then_some(value) }

// The residual after `order` warm-up samples: Rice-coded partitions, each with its parameter or raw bits.
fn residual(bits: &mut Bits, out: &mut [i64], order: usize) -> Option<()> {
    let (parameter_bits, escape) = match bits.read(2)? { 0 => (4, 15), 1 => (5, 31), _ => return None };
    let partition_order = bits.read(4)? as u32;
    let n = out.len();
    let per = n >> partition_order;
    if per << partition_order != n || per < order { return None; }
    let mut i = order;
    for partition in 0..1usize << partition_order {
        let count = if partition == 0 { per - order } else { per };
        let parameter = bits.read(parameter_bits)? as u32;
        if parameter == escape {
            let width = bits.read(5)? as u32;
            for sample in &mut out[i..i + count] { *sample = bits.signed(width)?; }
        } else {
            let limit = (u32::MAX >> parameter) as u64;
            for sample in &mut out[i..i + count] {
                let value = bits.unary(limit)? << parameter | bits.read(parameter)?;
                *sample = (value >> 1) as i64 ^ -((value & 1) as i64);
            }
        }
        i += count;
    }
    Some(())
}

const fn crc8_table() -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u8;
        let mut bit = 0;
        while bit < 8 { crc = if crc & 0x80 != 0 { crc << 1 ^ 0x07 } else { crc << 1 }; bit += 1; }
        table[i] = crc;
        i += 1;
    }
    table
}

const fn crc16_table() -> [u16; 256] {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = (i as u16) << 8;
        let mut bit = 0;
        while bit < 8 { crc = if crc & 0x8000 != 0 { crc << 1 ^ 0x8005 } else { crc << 1 }; bit += 1; }
        table[i] = crc;
        i += 1;
    }
    table
}

static CRC8: [u8; 256] = crc8_table();
static CRC16: [u16; 256] = crc16_table();

pub(crate) fn crc8(bytes: &[u8]) -> u8 { bytes.iter().fold(0, |crc, &b| CRC8[(crc ^ b) as usize]) }
pub(crate) fn crc16(bytes: &[u8]) -> u16 { bytes.iter().fold(0, |crc, &b| crc << 8 ^ CRC16[((crc >> 8) as u8 ^ b) as usize]) }
