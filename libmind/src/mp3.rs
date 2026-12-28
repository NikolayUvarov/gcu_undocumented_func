//! MPEG audio Layer III (MP3: ISO/IEC 11172-3, with ISO/IEC 13818-3's low rates and MPEG 2.5) decoded from bytes in
//! memory, in integers, for `play` (268-APP-0256). The stream's frames are walked once when it is opened, for its
//! length and seek points; then they are decoded one at a time into 24-bit samples. A frame that fails a check (its
//! CRC, its side information, the bits its granules claim) plays as silence and is counted; the memory is the caller's
//! quota (MC-11.4). Coefficients are Q28, the signal Q26 saturated at ±8, as each stage's sums are bounded in i64.
use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;

#[path = "mp3_tables.rs"]
mod tables;
use tables::{COUNT1_A, LINBITS, LONG_BANDS, PAIRS, SHORT_BANDS, WINDOW};

/// What the stream says about itself: its first frame's format, and the walk over its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// 1 for MPEG-1, 2 for MPEG-2, 25 for MPEG 2.5.
    pub version: u8,
    pub rate: u32,
    pub channels: u8,
    /// Samples per channel in a frame: 1152, or 576 at the low rates.
    pub frame: u32,
    /// Audio frames, a leading Xing, Info or VBRI frame not counted.
    pub frames: u64,
    /// The average bit rate in kbit/s, and whether the frames' rates differ.
    pub kbps: u32,
    pub variable: bool,
    /// Leading samples that are the codec's delay, and the samples to play after them, as LAME's tag gives them; with
    /// no tag, 0 and every sample.
    pub skip: u32,
    pub total: u64,
}

/// Why a stream is refused before its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { NotMp3, Layer, FreeFormat, TooLarge }

impl Error {
    pub fn describe(self) -> &'static str {
        match self {
            Error::NotMp3 => "not an MPEG audio stream",
            Error::Layer => "an MPEG audio layer other than III",
            Error::FreeFormat => "its bit rate is free format, which is not read",
            Error::TooLarge => "its frames need more memory than its quota",
        }
    }
}

/// One decoded frame: its first sample's number from the stream's start (the delay included) and its length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block { pub first: u64, pub samples: usize }

const FRAC: u32 = 26;
const LIMIT: i64 = 8 << FRAC;
const C: u32 = 28;
const ONE: i32 = 1 << C;
/// Seek points every this many frames.
const STRIDE: u64 = 8;
/// Frames decoded before a seek's target, for the bit reservoir, the overlap and the synthesis filter.
const PRIME: u64 = 6;

fn sat(value: i64) -> i32 { value.clamp(-LIMIT, LIMIT) as i32 }
fn rnd(value: i64, shift: u32) -> i64 { (value + (1 << (shift - 1))) >> shift }

#[derive(Clone, Copy, Debug)]
struct Header { version: u8, crc: bool, kbps: u32, rate: u32, row: usize, mode: u8, extension: u8, length: usize }

impl Header {
    fn lsf(&self) -> bool { self.version != 1 }
    fn channels(&self) -> usize { if self.mode == 3 { 1 } else { 2 } }
    fn side(&self) -> usize { match (self.lsf(), self.channels()) { (false, 1) => 17, (false, _) => 32, (true, 1) => 9, (true, _) => 17 } }
    fn granules(&self) -> usize { if self.lsf() { 1 } else { 2 } }
    fn samples(&self) -> usize { 576 * self.granules() }
    fn same(&self, other: &Header) -> bool { self.version == other.version && self.rate == other.rate && self.channels() == other.channels() }
}

enum Parsed { Frame(Header), Layer, Free, Bad }

const KBPS: [[u32; 15]; 2] = [[0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320], [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]];
const RATES: [[u32; 3]; 3] = [[44100, 48000, 32000], [22050, 24000, 16000], [11025, 12000, 8000]];
/// The band tables' row for each rate above.
const ROWS: [[usize; 3]; 3] = [[5, 6, 7], [2, 3, 4], [0, 0, 1]];

fn parse(bytes: &[u8], at: usize) -> Parsed {
    let Some(h) = bytes.get(at..at + 4) else { return Parsed::Bad };
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 { return Parsed::Bad; }
    let version = match (h[1] >> 3) & 3 { 0 => 25, 2 => 2, 3 => 1, _ => return Parsed::Bad };
    let (bitrate, rate_index) = ((h[2] >> 4) as usize, ((h[2] >> 2) & 3) as usize);
    if bitrate == 15 || rate_index == 3 { return Parsed::Bad; }
    match (h[1] >> 1) & 3 { 1 => {}, 0 => return Parsed::Bad, _ => return Parsed::Layer }
    if bitrate == 0 { return Parsed::Free; }
    let family = match version { 1 => 0, 2 => 1, _ => 2 };
    let (kbps, rate) = (KBPS[(family > 0) as usize][bitrate], RATES[family][rate_index]);
    let length = (if version == 1 { 144_000 } else { 72_000 }) * kbps as usize / rate as usize + ((h[2] >> 1) & 1) as usize;
    Parsed::Frame(Header { version, crc: h[1] & 1 == 0, kbps, rate, row: ROWS[family][rate_index], mode: h[3] >> 6, extension: (h[3] >> 4) & 3, length })
}

/// Bits read from the most significant first; past the end they read as zeros.
struct Bits<'b> { data: &'b [u8], pos: usize }

impl Bits<'_> {
    fn read(&mut self, n: u32) -> u32 {
        let mut value = 0;
        for _ in 0..n { value = value << 1 | self.bit(); }
        value
    }
    fn bit(&mut self) -> u32 {
        let byte = self.data.get(self.pos >> 3).copied().unwrap_or(0);
        self.pos += 1;
        (byte >> (7 - ((self.pos - 1) & 7))) as u32 & 1
    }
}

#[derive(Clone, Copy, Default)]
struct Granule {
    part23: usize, big_values: usize, gain: i32, compress: u32, block: u8, mixed: bool, table: [u8; 3], subblock: [i32; 3],
    region0: usize, region1: usize, preflag: bool, scale: u32, count1b: bool, scfsi: u8,
}

impl Granule {
    fn short(&self) -> bool { self.block == 2 }
}

/// A granule's scale factor bands in the order of its lines ("entries"): long bands, then each short band three times, one
/// per window; their widths, and how many are long.
struct Layout { widths: [u16; 40], count: usize, long: usize }

fn layout(row: usize, lsf: bool, g: &Granule) -> Layout {
    let mut l = Layout { widths: [0; 40], count: 0, long: 0 };
    let (long, short) = (&LONG_BANDS[row], &SHORT_BANDS[row]);
    let push = |l: &mut Layout, w: u16| { l.widths[l.count] = w; l.count += 1; };
    if !g.short() {
        for b in 0..22 { push(&mut l, long[b + 1] - long[b]); }
        l.long = 22;
        return l;
    }
    // A mixed block's long part is 8 long bands (6 at the low rates, as FFmpeg and minimp3 have it), its short part
    // the short bands from the fourth: both end at line 36, or 72 at 8 kHz.
    let (long_count, first_short) = if !g.mixed { (0, 0) } else if lsf { (6, 3) } else { (8, 3) };
    for b in 0..long_count { push(&mut l, long[b + 1] - long[b]); }
    l.long = long_count;
    for b in first_short..13 { for _ in 0..3 { push(&mut l, (short[b + 1] - short[b]) as u16); } }
    l
}

/// Huffman codes as a binary tree: a child is a node's index, or 0x8000 with the value (x << 4 | y) for a leaf.
struct Tree { nodes: Vec<[u16; 2]> }

impl Tree {
    fn new(codes: &[(u8, u8, u8, u32)]) -> Option<Self> {
        let mut nodes = Vec::new();
        nodes.try_reserve_exact(codes.len()).ok()?;
        nodes.push([0u16; 2]);
        for &(x, y, length, code) in codes {
            let mut node = 0usize;
            for b in (0..length).rev() {
                let bit = ((code >> b) & 1) as usize;
                if b == 0 { nodes[node][bit] = 0x8000 | (x as u16) << 4 | y as u16; break; }
                if nodes[node][bit] == 0 { nodes.push([0; 2]); let last = (nodes.len() - 1) as u16; nodes[node][bit] = last; }
                node = nodes[node][bit] as usize;
                if node & 0x8000 != 0 { return None; }
            }
        }
        Some(Self { nodes })
    }
    /// The value of the next code, or None where no code is (a damaged stream).
    fn decode(&self, bits: &mut Bits) -> Option<u16> {
        let mut node = 0usize;
        for _ in 0..24 {
            let child = self.nodes[node][bits.bit() as usize];
            if child & 0x8000 != 0 { return Some(child & 0xFF); }
            if child == 0 { return None; }
            node = child as usize;
        }
        None
    }
}

/// The tables made once: Huffman trees, |n|^(4/3), the transforms' cosines and windows.
struct Tables {
    trees: Vec<Tree>,
    count1: Tree,
    /// n^(4/3) = m · 2^e with m in [2^29, 2^30): m, and e.
    pow43: Vec<u32>,
    pow43_exponent: Vec<i8>,
    imdct_long: Vec<i32>,
    imdct_short: [i32; 72],
    windows: [[i32; 36]; 4],
    synthesis: Vec<i32>,
    alias: [(i32, i32); 8],
    is_ratio: [(i32, i32); 7],
}

/// 2^(k/4) in Q30.
const QUARTER: [u64; 4] = [1 << 30, 1_276_901_417, 1_518_500_250, 1_805_811_301];
/// 1/√2 in Q28.
const SQRT_HALF: i64 = 189_812_531;
/// π in Q60.
const PI_Q60: i128 = 3_622_009_729_038_561_421;
const PRETAB: [i32; 22] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 3, 2, 0];
/// MPEG-1's scalefac_compress as (slen1, slen2).
const SLEN: [(u32, u32); 16] = [(0, 0), (0, 1), (0, 2), (0, 3), (3, 0), (1, 1), (1, 2), (1, 3), (2, 1), (2, 2), (2, 3), (3, 1), (3, 2), (3, 3), (4, 2), (4, 3)];
/// The low rates' scale factor counts by slen row (three plain, three for intensity) and block kind (long, short, mixed).
const LSF_COUNTS: [[[usize; 4]; 3]; 6] = [
    [[6, 5, 5, 5], [9, 9, 9, 9], [6, 9, 9, 9]],
    [[6, 5, 7, 3], [9, 9, 12, 6], [6, 9, 12, 6]],
    [[11, 10, 0, 0], [18, 18, 0, 0], [15, 18, 0, 0]],
    [[7, 7, 7, 0], [12, 12, 12, 0], [6, 15, 12, 0]],
    [[6, 6, 6, 3], [12, 9, 9, 6], [6, 12, 9, 6]],
    [[8, 8, 5, 0], [15, 12, 9, 0], [6, 18, 9, 0]],
];
const LSF_MODULI: [[u32; 4]; 6] = [[5, 5, 4, 4], [5, 5, 4, 1], [4, 3, 1, 1], [5, 6, 6, 1], [4, 4, 4, 1], [4, 3, 1, 1]];

/// cos x and sin x in Q60 for 0 <= x <= π/4 given in Q60, by their Taylor series.
fn cos_sin_q60(x: i128) -> (i128, i128) {
    let one: i128 = 1 << 60;
    let x2 = x * x >> 60;
    let (mut c, mut s, mut term_c, mut term_s) = (one, x, one, x);
    for k in 1..14i128 {
        term_c = -(term_c * x2 >> 60) / ((2 * k - 1) * (2 * k));
        term_s = -(term_s * x2 >> 60) / ((2 * k) * (2 * k + 1));
        c += term_c;
        s += term_s;
    }
    (c, s)
}

/// cos(π·n/d) in Q60, the angle brought to [0, π/4] first.
fn cos_pi_q60(n: i64, d: i64) -> i128 {
    let (n, d) = (n.rem_euclid(2 * d) as i128 * 4, d as i128 * 4);
    let n = if n > d { 2 * d - n } else { n };
    let (n, sign) = if 2 * n > d { (d - n, -1) } else { (n, 1) };
    // Now 0 <= π·n/d <= π/2: past π/4, the sine of the rest.
    let value = if 4 * n > d { cos_sin_q60(PI_Q60 * (d - 2 * n) / (2 * d)).1 } else { cos_sin_q60(PI_Q60 * n / d).0 };
    sign * value
}

fn cos_pi(n: i64, d: i64) -> i32 { ((cos_pi_q60(n, d) + (1 << 31)) >> 32) as i32 }

fn isqrt(value: u128) -> u128 {
    if value == 0 { return 0; }
    let mut x = 1u128 << ((128 - value.leading_zeros()).div_ceil(2));
    loop {
        let next = (x + value / x) / 2;
        if next >= x { return x; }
        x = next;
    }
}

fn icbrt(value: u128) -> u128 {
    let mut root = 0u128;
    for b in (0..43).rev() {
        let next = root | 1 << b;
        if next.checked_mul(next).and_then(|s| s.checked_mul(next)).is_some_and(|c| c <= value) { root = next; }
    }
    root
}

impl Tables {
    fn new() -> Option<Self> {
        let mut trees = Vec::new();
        trees.try_reserve_exact(PAIRS.len()).ok()?;
        for codes in PAIRS.iter() { trees.push(Tree::new(codes)?); }
        let quads: Vec<(u8, u8, u8, u32)> = COUNT1_A.iter().map(|&(v, n, c)| (v >> 4, v & 15, n, c as u32)).collect();
        let count1 = Tree::new(&quads)?;
        let (mut pow43, mut pow43_exponent) = (Vec::new(), Vec::new());
        pow43.try_reserve_exact(8207).ok()?;
        pow43_exponent.try_reserve_exact(8207).ok()?;
        pow43.push(0);
        pow43_exponent.push(0);
        for n in 1..8207u128 {
            // n^(4/3) · 2^(shift/3) from the largest multiple of 3 that keeps n^4 · 2^shift in 127 bits, then 30 bits kept.
            let fourth = n * n * n * n;
            let shift = (127 - (128 - fourth.leading_zeros())) / 3 * 3;
            let root = icbrt(fourth << shift);
            let drop = (128 - root.leading_zeros()) - 30;
            pow43.push((root >> drop) as u32);
            pow43_exponent.push((drop as i32 - (shift / 3) as i32) as i8);
        }
        // cos(π·n/d) for one period of n, each value computed once.
        let mut periods = Vec::new();
        periods.try_reserve_exact(144 + 128 + 48).ok()?;
        periods.extend((0..144).map(|n| cos_pi(n, 72)));
        periods.extend((0..128).map(|n| cos_pi(n, 64)));
        periods.extend((0..48).map(|n| cos_pi(n, 24)));
        let (c72, rest) = periods.split_at(144);
        let (c64, c24) = rest.split_at(128);
        let mut imdct_long = Vec::new();
        imdct_long.try_reserve_exact(36 * 18).ok()?;
        for i in 0..36 { for k in 0..18 { imdct_long.push(c72[(2 * i + 19) * (2 * k + 1) % 144]); } }
        let mut imdct_short = [0; 72];
        for i in 0..12 { for k in 0..6 { imdct_short[i * 6 + k] = c24[(2 * i + 7) * (2 * k + 1) % 48]; } }
        // sin(π(2i+1)/72) and sin(π(2i+1)/24), as cosines of the rest of π/2.
        let long_sin = |i: i64| c72[(35 - 2 * i).rem_euclid(144) as usize];
        let short_sin = |i: i64| c24[(11 - 2 * i).rem_euclid(48) as usize];
        let mut windows = [[0; 36]; 4];
        for i in 0..36 {
            let i64v = i as i64;
            windows[0][i] = long_sin(i64v);
            windows[1][i] = match i { 0..18 => long_sin(i64v), 18..24 => ONE, 24..30 => short_sin(i64v - 18), _ => 0 };
            windows[3][i] = match i { 0..6 => 0, 6..12 => short_sin(i64v - 6), 12..18 => ONE, _ => long_sin(i64v) };
            if i < 12 { windows[2][i] = short_sin(i64v); }
        }
        let mut synthesis = Vec::new();
        synthesis.try_reserve_exact(64 * 32).ok()?;
        for i in 0..64 { for k in 0..32 { synthesis.push(c64[(16 + i) * (2 * k + 1) % 128]); } }
        // cs = 1/√(1+c²) and ca = c/√(1+c²) for the standard's c, given in ten-thousandths.
        let mut alias = [(0, 0); 8];
        for (slot, &c) in alias.iter_mut().zip(&[-6000i128, -5350, -3300, -1850, -950, -410, -142, -37]) {
            let cs = isqrt((1u128 << 56) * 100_000_000 / (100_000_000 + (c * c) as u128)) as i128;
            *slot = (cs as i32, ((c * cs + if c < 0 { -5000 } else { 5000 }) / 10_000) as i32);
        }
        // MPEG-1's intensity positions: sin/(sin+cos) and cos/(sin+cos) of p·π/12.
        let mut is_ratio = [(0, 0); 7];
        for (p, slot) in is_ratio.iter_mut().enumerate() {
            let (c, s) = (cos_pi_q60(p as i64, 12).max(0), cos_pi_q60(6 - p as i64, 12).max(0));
            let sum = c + s;
            *slot = ((((s << 28) + sum / 2) / sum) as i32, (((c << 28) + sum / 2) / sum) as i32);
        }
        Some(Self { trees, count1, pow43, pow43_exponent, imdct_long, imdct_short, windows, synthesis, alias, is_ratio })
    }

    /// sign · |n|^(4/3) · 2^(q/4) in Q26, saturated.
    fn requantize(&self, n: i32, q: i32) -> i32 {
        if n == 0 { return 0; }
        let index = (n.unsigned_abs() as usize).min(8206);
        let (m, e) = (self.pow43[index], self.pow43_exponent[index]);
        let product = m as u64 * QUARTER[(q & 3) as usize];
        let shift = e as i32 + (q >> 2) - 4;
        let magnitude = if shift >= 0 { LIMIT } else if shift <= -63 { 0 } else { (((product >> (-shift - 1)) + 1) >> 1).min(LIMIT as u64) as i64 };
        (if n < 0 { -magnitude } else { magnitude }) as i32
    }
}

/// 2^(-q/4) in Q28 for the low rates' intensity positions.
fn quarter_down(q: u32) -> i32 { if q >= 116 { 0 } else { (((1u64 << 58) / QUARTER[(q & 3) as usize]) >> (q >> 2)) as i32 } }

struct Channel { overlap: [[i32; 18]; 32], v: [i64; 1024], at: usize, scalefactors: [u8; 40] }

impl Channel {
    fn clear(&mut self) { self.overlap = [[0; 18]; 32]; self.v = [0; 1024]; self.at = 0; self.scalefactors = [0; 40]; }
}

/// One granule of one channel in decoding: its lines, the scale factors of its entries, its intensity positions.
struct Work { lines: [i32; 576], nonzero: usize, scalefactors: [u8; 40], positions: [u8; 40] }

pub struct Decoder<'a> {
    bytes: &'a [u8],
    end: usize,
    at: usize,
    frame: u64,
    format: Header,
    info: Info,
    index: Vec<u32>,
    tables: Tables,
    reservoir: Vec<u8>,
    channels: Vec<Channel>,
    work: Vec<Work>,
    out: Vec<i32>,
    last: Option<Block>,
    tags: Tags,
    /// Frames that failed a check and played as silence.
    pub skipped: u32,
    /// Granules whose bits did not decode and played as silence.
    pub damaged: u32,
    /// Bytes between frames that began no frame.
    pub junk: usize,
}

/// ID3v2 at the start and ID3v1 at the end: where their text is.
#[derive(Default)]
struct Tags { id3v2: Option<(usize, usize, u8)>, id3v1: Option<usize> }

/// The ID3v2 tags before the first frame: where they end.
fn id3v2_end(bytes: &[u8], mut at: usize, tags: &mut Tags) -> usize {
    while bytes.len() >= at + 10 && &bytes[at..at + 3] == b"ID3" && bytes[at + 6..at + 10].iter().all(|&b| b & 0x80 == 0) {
        let size = bytes[at + 6..at + 10].iter().fold(0usize, |value, &b| value << 7 | b as usize);
        let end = at + 10 + size + if bytes[at + 5] & 0x10 != 0 { 10 } else { 0 };
        if tags.id3v2.is_none() && (2..=4).contains(&bytes[at + 3]) { tags.id3v2 = Some((at, (at + 10 + size).min(bytes.len()), bytes[at + 3])); }
        at = end.min(bytes.len());
    }
    at
}

/// Where the audio ends: before an ID3v1 tag and an APE tag after the frames.
fn audio_end(bytes: &[u8], tags: &mut Tags) -> usize {
    let mut end = bytes.len();
    if end >= 128 && &bytes[end - 128..end - 125] == b"TAG" { end -= 128; tags.id3v1 = Some(end); }
    if end >= 32 && &bytes[end - 32..end - 24] == b"APETAGEX" {
        let le = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        let (size, flags) = (le(end - 20), le(end - 12));
        let whole = size.saturating_add(if flags & 0x8000_0000 != 0 { 32 } else { 0 });
        if whole <= end { end -= whole; }
    }
    end
}

fn latin1(bytes: &[u8]) -> String { bytes.iter().map(|&b| b as char).collect() }

/// The text up to its terminator in an ID3v2 encoding, and the bytes after that.
fn id3_string(encoding: u8, text: &[u8]) -> Option<(String, &[u8])> {
    let wide = matches!(encoding, 1 | 2);
    let end = if wide { text.chunks_exact(2).position(|p| p == [0, 0]).map_or(text.len(), |i| 2 * i) } else { text.iter().position(|&b| b == 0).unwrap_or(text.len()) };
    let (value, rest) = (&text[..end], text.get(end + if wide { 2 } else { 1 }..).unwrap_or(&[]));
    let value = match encoding {
        0 => latin1(value),
        3 => String::from_utf8_lossy(value).into_owned(),
        1 | 2 => {
            let mut units = value.chunks_exact(2).map(|p| [p[0], p[1]]).peekable();
            let little = match units.peek() { Some([0xFF, 0xFE]) if encoding == 1 => { units.next(); true } Some([0xFE, 0xFF]) => { units.next(); false } _ => false };
            char::decode_utf16(units.map(|p| if little { u16::from_le_bytes(p) } else { u16::from_be_bytes(p) })).map(|c| c.unwrap_or('\u{FFFD}')).collect()
        }
        _ => return None,
    };
    Some((value, rest))
}

/// An ID3v2 text frame's first value as UTF-8; of a user text frame (TXXX) the value, when its description is `described`.
fn id3_text(body: &[u8], described: Option<&str>) -> Option<String> {
    let (&encoding, mut text) = body.split_first()?;
    if let Some(name) = described {
        let (description, rest) = id3_string(encoding, text)?;
        if !description.eq_ignore_ascii_case(name) { return None; }
        text = rest;
    }
    let (value, _) = id3_string(encoding, text)?;
    let value = String::from(value.trim_end_matches(['\0', ' ']));
    (!value.is_empty()).then_some(value)
}

/// Removes the 0x00 an unsynchronised tag puts after each 0xFF.
fn resync(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() { if !(b == 0 && i > 0 && bytes[i - 1] == 0xFF) { out.push(b); } }
    out
}

/// An attached picture frame's kind (3 is the front cover) and where its picture begins: the text encoding, the MIME type
/// (three letters in 2.2), the kind, the description.
fn id3_picture(body: &[u8], major: u8) -> Option<(u8, usize)> {
    let (&encoding, rest) = body.split_first()?;
    let rest = if major == 2 { rest.get(3..)? } else { &rest[rest.iter().position(|&b| b == 0)? + 1..] };
    let (&kind, rest) = rest.split_first()?;
    let (_, picture) = id3_string(encoding, rest)?;
    (!picture.is_empty()).then(|| (kind, body.len() - picture.len()))
}

impl Tags {
    /// The first value `take` finds in the ID3v2 tag's frames named `ids` (in 2.3 and 2.4, and in 2.2); it is given each
    /// frame's body, undone where the tag is unsynchronised, and the tag's version.
    fn find<'a, T>(&self, bytes: &'a [u8], ids: (&[u8], &[u8]), mut take: impl FnMut(Cow<'a, [u8]>, u8) -> Option<T>) -> Option<T> {
        let (start, end, major) = self.id3v2?;
        let flags = bytes[start + 5];
        let whole = if major < 4 && flags & 0x80 != 0 { Cow::Owned(resync(&bytes[start + 10..end])) } else { Cow::Borrowed(&bytes[start + 10..end]) };
        let mut at = 0;
        if major >= 3 && flags & 0x40 != 0 && whole.len() >= 4 {
            let raw = u32::from_be_bytes([whole[0], whole[1], whole[2], whole[3]]) as usize;
            at = if major == 4 { whole[..4].iter().fold(0usize, |v, &b| v << 7 | (b & 0x7F) as usize) } else { raw + 4 };
        }
        let (id_length, head) = if major == 2 { (3, 6) } else { (4, 10) };
        while at + head <= whole.len() && whole[at] != 0 {
            let id = &whole[at..at + id_length];
            let size = match major {
                2 => whole[at + 3..at + 6].iter().fold(0usize, |v, &b| v << 8 | b as usize),
                3 => whole[at + 4..at + 8].iter().fold(0usize, |v, &b| v << 8 | b as usize),
                _ => whole[at + 4..at + 8].iter().fold(0usize, |v, &b| v << 7 | (b & 0x7F) as usize),
            };
            let (from, to) = (at + head, at + head + size);
            if to > whole.len() { break; }
            let frame_flags = if major == 2 { 0 } else { whole[at + 9] };
            // Compressed or encrypted frames are passed; a 2.4 frame may be unsynchronised alone, and begin with its length.
            let packed = frame_flags & if major == 4 { 0x0C } else { 0xC0 } != 0;
            if id == if major == 2 { ids.1 } else { ids.0 } && !packed {
                let from = if major == 4 && frame_flags & 0x01 != 0 { (from + 4).min(to) } else { from };
                let body = match &whole { Cow::Borrowed(whole) => Cow::Borrowed(&whole[from..to]), Cow::Owned(whole) => Cow::Owned(whole[from..to].to_vec()) };
                let body = if major == 4 && frame_flags & 0x02 != 0 { Cow::Owned(resync(&body)) } else { body };
                if let Some(value) = take(body, major) { return Some(value); }
            }
            at = to;
        }
        None
    }

    /// TITLE, ARTIST or ALBUM from ID3v2 (2.2 to 2.4), else from ID3v1; any other name from an ID3v2 user text frame
    /// with that description, in any case (268-APP-0262).
    fn get(&self, bytes: &[u8], name: &str) -> Option<String> {
        let ids: (&[u8], &[u8]) = match name.to_ascii_uppercase().as_str() { "TITLE" => (b"TIT2", b"TT2"), "ARTIST" => (b"TPE1", b"TP1"), "ALBUM" => (b"TALB", b"TAL"), _ => (b"TXXX", b"TXX") };
        let described = (ids.0 == b"TXXX").then_some(name);
        if let Some(value) = self.find(bytes, ids, |body, _| id3_text(&body, described)) { return Some(value); }
        if described.is_some() { return None; }
        let at = self.id3v1? + match ids.1 { b"TT2" => 3, b"TP1" => 33, _ => 63 };
        // ID3v1 is Latin-1, but writers (FFmpeg among them) put UTF-8 there: valid UTF-8 is read as UTF-8.
        let field = bytes[at..at + 30].split(|&b| b == 0).next().unwrap_or(&[]);
        let value = core::str::from_utf8(field).map(String::from).unwrap_or_else(|_| latin1(field));
        let value = String::from(value.trim_end());
        (!value.is_empty()).then_some(value)
    }

    /// The front cover among the attached pictures, else the first of them (268-APP-0264).
    fn picture<'a>(&self, bytes: &'a [u8]) -> Option<Cow<'a, [u8]>> {
        let mut first = None;
        let front = self.find(bytes, (b"APIC", b"PIC"), |body, major| {
            let (kind, at) = id3_picture(&body, major)?;
            if kind != 3 && first.is_some() { return None; }
            let picture = match body { Cow::Borrowed(body) => Cow::Borrowed(&body[at..]), Cow::Owned(mut body) => { body.drain(..at); Cow::Owned(body) } };
            if kind == 3 { return Some(picture); }
            first = Some(picture);
            None
        });
        front.or(first)
    }
}

/// CRC-16 with the polynomial 0x8005 from 0xFFFF, as the frame's check over its header's last two bytes and its side information.
fn crc16(mut crc: u16, bytes: &[u8]) -> u16 {
    for &b in bytes {
        crc ^= (b as u16) << 8;
        for _ in 0..8 { crc = if crc & 0x8000 != 0 { crc << 1 ^ 0x8005 } else { crc << 1 }; }
    }
    crc
}

/// The bytes a decoder needs besides the stream and its seek points.
pub fn memory() -> usize { 160 * 1024 }

impl<'a> Decoder<'a> {
    /// Finds the first frame (two in a row, past ID3v2 tags and a Xing, Info or VBRI frame), then walks every frame for
    /// the length and the seek points; refused when the tables, the state and the points would take more than `quota`.
    pub fn new(bytes: &'a [u8], quota: usize) -> Result<Self, Error> {
        let mut tags = Tags::default();
        let start = id3v2_end(bytes, 0, &mut tags);
        let end = audio_end(bytes, &mut tags).max(start);
        let mut at = start;
        // The first header of another layer or of free format names the refusal; a sync inside data may follow it.
        let mut refusal = None;
        let format = loop {
            if at + 4 > end || at > start + (1 << 20) { return Err(refusal.unwrap_or(Error::NotMp3)); }
            match parse(bytes, at) {
                Parsed::Frame(h) if at + h.length <= end => {
                    let next = at + h.length;
                    let follows = next == end || matches!(parse(bytes, next), Parsed::Frame(n) if n.same(&h));
                    if follows { break h; }
                }
                Parsed::Layer => { refusal.get_or_insert(Error::Layer); }
                Parsed::Free => { refusal.get_or_insert(Error::FreeFormat); }
                _ => {}
            }
            at += 1;
        };
        let mut info = Info { version: format.version, rate: format.rate, channels: format.channels() as u8, frame: format.samples() as u32, frames: 0, kbps: 0, variable: false, skip: 0, total: 0 };
        // A Xing or Info frame (and LAME's tag in it) or a VBRI frame holds no audio.
        let tag_at = at + 4 + format.side();
        let mut lame = None;
        if matches!(bytes.get(tag_at..tag_at + 4), Some(b"Xing" | b"Info")) {
            let flags = u32::from_be_bytes(bytes[tag_at + 4..tag_at + 8].try_into().unwrap_or([0; 4]));
            let ext = tag_at + 8 + [(1, 4), (2, 4), (4, 100), (8, 4)].iter().filter(|(bit, _)| flags & bit != 0).map(|(_, n)| n).sum::<usize>();
            if matches!(bytes.get(ext..ext + 4), Some(b"LAME" | b"Lavf" | b"Lavc")) && ext + 24 <= at + format.length {
                let v = (bytes[ext + 21] as u32) << 16 | (bytes[ext + 22] as u32) << 8 | bytes[ext + 23] as u32;
                lame = Some((v >> 12, v & 0xFFF));
            }
            at += format.length;
        } else if bytes.get(at + 36..at + 40) == Some(b"VBRI") {
            at += format.length;
        }
        let (mut frames, mut bits, mut first_kbps, mut points) = (0u64, 0u64, None, Vec::new());
        let mut walk = Decoder::walker(bytes, end, &format);
        let mut cursor = at;
        let mut junk = 0;
        while let Some((found, h)) = walk(cursor, &mut junk) {
            if frames % STRIDE == 0 {
                if points.len() * 4 + memory() > quota { return Err(Error::TooLarge); }
                points.try_reserve(1).map_err(|_| Error::TooLarge)?;
                points.push(found as u32);
            }
            frames += 1;
            bits += h.kbps as u64;
            if *first_kbps.get_or_insert(h.kbps) != h.kbps { info.variable = true; }
            cursor = found + h.length;
        }
        if frames == 0 { return Err(Error::NotMp3); }
        info.frames = frames;
        info.kbps = (bits / frames) as u32;
        let all = frames * info.frame as u64;
        match lame {
            // As FFmpeg: what the padding leaves, but no more than the frames hold after the skip.
            Some((delay, padding)) => { info.skip = delay + 529; info.total = all.saturating_sub(delay as u64 + padding as u64).min(all.saturating_sub(info.skip as u64)); }
            None => info.total = all,
        }
        if memory() > quota { return Err(Error::TooLarge); }
        let tables = Tables::new().ok_or(Error::TooLarge)?;
        let channels_count = format.channels();
        let mut channels = Vec::new();
        let mut work = Vec::new();
        let mut reservoir = Vec::new();
        let mut out = Vec::new();
        channels.try_reserve_exact(channels_count).map_err(|_| Error::TooLarge)?;
        work.try_reserve_exact(channels_count).map_err(|_| Error::TooLarge)?;
        reservoir.try_reserve_exact(4096).map_err(|_| Error::TooLarge)?;
        out.try_reserve_exact(1152 * channels_count).map_err(|_| Error::TooLarge)?;
        for _ in 0..channels_count {
            channels.push(Channel { overlap: [[0; 18]; 32], v: [0; 1024], at: 0, scalefactors: [0; 40] });
            work.push(Work { lines: [0; 576], nonzero: 0, scalefactors: [0; 40], positions: [0; 40] });
        }
        out.resize(1152 * channels_count, 0);
        Ok(Self { bytes, end, at, frame: 0, format, info, index: points, tables, reservoir, channels, work, out, last: None, tags, skipped: 0, damaged: 0, junk: 0 })
    }

    /// The frame at or after `at` with the first frame's format: a header there, else the next sync whose frame is
    /// followed by another or by the end; the bytes passed are added to `junk`.
    fn walker(bytes: &'a [u8], end: usize, format: &Header) -> impl FnMut(usize, &mut usize) -> Option<(usize, Header)> + 'a {
        let format = *format;
        move |at: usize, junk: &mut usize| {
            let fits = |p: usize| match parse(bytes, p) { Parsed::Frame(h) if h.same(&format) && p + h.length <= end => Some(h), _ => None };
            if let Some(h) = fits(at) { return Some((at, h)); }
            let mut p = at + 1;
            while p + 4 <= end {
                if let Some(h) = fits(p) {
                    let next = p + h.length;
                    if next == end || fits(next).is_some() { *junk += p - at; return Some((p, h)); }
                }
                p += 1;
            }
            *junk += end.saturating_sub(at);
            None
        }
    }

    pub fn info(&self) -> &Info { &self.info }

    /// TITLE, ARTIST or ALBUM from the stream's ID3v2 tag, else its ID3v1 tag.
    pub fn tag(&self, name: &str) -> Option<String> { self.tags.get(self.bytes, name) }

    /// The cover in an ID3v2 tag, as it is stored (JPEG or PNG, as a rule): the front cover, else the first picture.
    pub fn picture(&self) -> Option<Cow<'a, [u8]>> { self.tags.picture(self.bytes) }

    /// The samples of `channel` in the last frame decoded, 24-bit.
    pub fn samples(&self, channel: usize) -> &[i32] {
        let Some(block) = self.last else { return &[] };
        if channel >= self.channels.len() { return &[]; }
        &self.out[channel * 1152..channel * 1152 + block.samples]
    }

    /// The next frame, decoded; None at the end of the stream.
    pub fn next_frame(&mut self) -> Option<Block> {
        let mut junk = self.junk;
        let found = Decoder::walker(self.bytes, self.end, &self.format)(self.at, &mut junk);
        self.junk = junk;
        let Some((at, h)) = found else { self.at = self.end; self.last = None; return None };
        self.at = at + h.length;
        self.frame_at(at, &h);
        let block = Block { first: self.frame * self.info.frame as u64, samples: h.samples() };
        self.frame += 1;
        self.last = Some(block);
        Some(block)
    }

    /// Decodes the frame that holds sample `target` (counted from the stream's start, the delay included) and goes on
    /// from the frame after it; the frames just before it are decoded first and dropped. None past the end.
    pub fn seek(&mut self, target: u64) -> Option<Block> {
        let wanted = target / self.info.frame as u64;
        if wanted >= self.info.frames { self.at = self.end; self.last = None; return None; }
        let from = wanted.saturating_sub(PRIME) / STRIDE;
        self.at = self.index[from as usize] as usize;
        self.frame = from * STRIDE;
        self.reservoir.clear();
        for channel in self.channels.iter_mut() { channel.clear(); }
        loop {
            let block = self.next_frame()?;
            if block.first / self.info.frame as u64 >= wanted { return Some(block); }
        }
    }

    /// One frame's granules into `out`; silence for a frame that fails a check (counted in `skipped`) or whose granules
    /// begin before the bytes kept (at the stream's start, after a seek).
    fn frame_at(&mut self, at: usize, h: &Header) {
        let mut granules = [[Granule::default(); 2]; 2];
        match self.prepare(at, h, &mut granules) {
            Some(Some(start)) => self.decode_granules(h, &granules, start),
            Some(None) => self.silent_frame(),
            None => { self.skipped += 1; self.silent_frame(); }
        }
        let drop = self.reservoir.len().saturating_sub(511);
        self.reservoir.drain(..drop);
    }

    /// Checks the frame and adds its main data to the reservoir: where its granules start there, or Some(None) when that
    /// is before the bytes kept; None for a frame that fails a check.
    fn prepare(&mut self, at: usize, h: &Header, granules: &mut [[Granule; 2]; 2]) -> Option<Option<usize>> {
        let side_at = at + 4 + if h.crc { 2 } else { 0 };
        let main_at = side_at + h.side();
        let have = self.reservoir.len();
        if main_at > at + h.length || self.reservoir.try_reserve(h.length).is_err() { self.reservoir.clear(); return None; }
        self.reservoir.extend_from_slice(&self.bytes[main_at..at + h.length]);
        let side = &self.bytes[side_at..main_at];
        if h.crc && crc16(crc16(0xFFFF, &self.bytes[at + 2..at + 4]), side) != u16::from_be_bytes([self.bytes[at + 4], self.bytes[at + 5]]) { return None; }
        // The bit reservoir: this frame's granules begin `begin` bytes before its own main data.
        let begin = side_info(side, h, granules)?;
        if have < begin { return Some(None); }
        let start = have - begin;
        let needed: usize = granules[..h.granules()].iter().flat_map(|g| g[..h.channels()].iter()).map(|g| g.part23).sum();
        if start * 8 + needed > self.reservoir.len() * 8 { return None; }
        Some(Some(start))
    }

    fn decode_granules(&mut self, h: &Header, granules: &[[Granule; 2]; 2], start: usize) {
        let data = core::mem::take(&mut self.reservoir);
        let mut bits = Bits { data: &data, pos: start * 8 };
        for (g, pair) in granules.iter().enumerate().take(h.granules()) {
            let mut damaged = false;
            for (ch, granule) in pair.iter().enumerate().take(h.channels()) {
                let limit = bits.pos + granule.part23;
                damaged |= !self.granule(&mut bits, limit, h, granule, g, ch);
                bits.pos = limit;
            }
            if damaged {
                self.damaged += 1;
                for work in self.work.iter_mut() { work.lines = [0; 576]; work.nonzero = 0; }
            }
            if h.channels() == 2 && h.mode == 1 { self.stereo(h, pair); }
            for (ch, granule) in pair.iter().enumerate().take(h.channels()) { self.hybrid(h, granule, g, ch); }
        }
        self.reservoir = data;
    }

    fn silent_frame(&mut self) {
        for ch in 0..self.channels.len() { for g in 0..self.format.granules() { self.silence(ch, g); } }
    }

    /// A granule with no spectrum: the transforms still run, so that what came before fades as it would.
    fn silence(&mut self, ch: usize, g: usize) {
        self.work[ch].lines = [0; 576];
        self.work[ch].nonzero = 0;
        let plain = Granule::default();
        let h = self.format;
        self.hybrid(&h, &plain, g, ch);
    }

    /// Scale factors, then the Huffman-coded lines, requantized into `work[ch]`; false for a damaged granule.
    fn granule(&mut self, bits: &mut Bits, limit: usize, h: &Header, g: &Granule, gr: usize, ch: usize) -> bool {
        let lay = layout(h.row, h.lsf(), g);
        let intensity_right = ch == 1 && h.mode == 1 && h.extension & 1 != 0;
        let (mut sf, mut positions) = ([0u8; 40], [0u8; 40]);
        let mut slen = [0u32; 4];
        let counts;
        let kind = if !g.short() { 0 } else if g.mixed { 2 } else { 1 };
        let mut preflag = g.preflag;
        if !h.lsf() {
            let (s1, s2) = SLEN[g.compress as usize & 15];
            slen = [s1, s1, s2, s2];
            counts = [[6, 5, 5, 5], [9, 9, 6, 12], [8, 9, 6, 12]][kind];
        } else {
            let (mut value, mut row) = (if intensity_right { g.compress >> 1 } else { g.compress }, if intensity_right { 3 } else { 0 });
            loop {
                let moduli = LSF_MODULI[row];
                let product: u32 = moduli.iter().product();
                if value < product || row % 3 == 2 {
                    let mut divisor = 1;
                    for i in (0..4).rev() { slen[i] = value / divisor % moduli[i]; divisor *= moduli[i]; }
                    break;
                }
                value -= product;
                row += 1;
            }
            counts = LSF_COUNTS[row][kind];
            preflag = !intensity_right && row == 2;
        }
        let mut e = 0;
        for part in 0..4 {
            let copy = !h.lsf() && gr == 1 && !g.short() && g.scfsi & (8 >> part) != 0;
            for _ in 0..counts[part] {
                if e >= lay.count { break; }
                let value = if copy { self.channels[ch].scalefactors[e] } else { bits.read(slen[part]) as u8 };
                sf[e] = value;
                // The highest value of its width marks a low-rate band with no intensity position.
                positions[e] = if h.lsf() && slen[part] > 0 && value as u32 == (1 << slen[part]) - 1 { 0xFF } else { value };
                e += 1;
            }
        }
        self.channels[ch].scalefactors = sf;
        if bits.pos > limit { return false; }
        // Requantization's exponent for each entry, in quarters.
        let mut q = [0i32; 40];
        for (i, slot) in q.iter_mut().enumerate().take(lay.count) {
            let pre = if preflag && i < lay.long && !g.short() { PRETAB[i] } else { 0 };
            let window = if i >= lay.long { g.subblock[(i - lay.long) % 3] * 8 } else { 0 };
            *slot = g.gain - 210 - window - ((sf[i] as i32 + pre) << (1 + g.scale));
        }
        // Region boundaries in lines; with window switching, as FFmpeg sets them (minimp3 differs for mixed blocks at
        // the low rates).
        let long = &LONG_BANDS[h.row];
        let (r1, r2) = match g.block {
            0 => (long[(g.region0 + 1).min(22)] as usize, long[(g.region0 + g.region1 + 2).min(22)] as usize),
            2 => (3 * SHORT_BANDS[h.row][3] as usize, 576),
            _ => (long[8] as usize, 576),
        };
        let work = &mut self.work[ch];
        work.lines = [0; 576];
        let (mut entry, mut entry_end) = (0usize, lay.widths[0] as usize);
        let tables = &self.tables;
        let mut put = |work: &mut Work, i: usize, value: i32| {
            while i >= entry_end && entry + 1 < lay.count { entry += 1; entry_end += lay.widths[entry] as usize; }
            if value != 0 { work.lines[i] = tables.requantize(value, q[entry]); work.nonzero = i + 1; }
        };
        work.nonzero = 0;
        let big = (g.big_values * 2).min(576);
        let mut i = 0;
        while i < big {
            let t = g.table[if i < r1 { 0 } else if i < r2 { 1 } else { 2 }] as usize;
            if t == 4 || t == 14 { return false; }
            if t == 0 { put(work, i, 0); put(work, i + 1, 0); i += 2; continue; }
            let tree = &tables.trees[if t < 16 { t } else if t < 24 { 16 } else { 24 }];
            let Some(value) = tree.decode(bits) else { return false };
            let linbits = LINBITS[t] as u32;
            for k in 0..2 {
                let mut v = if k == 0 { (value >> 4) as i32 } else { (value & 15) as i32 };
                if v == 15 && linbits > 0 { v += bits.read(linbits) as i32; }
                if v != 0 && bits.bit() == 1 { v = -v; }
                put(work, i + k, v);
            }
            i += 2;
            if bits.pos > limit { return false; }
        }
        while i + 4 <= 576 && bits.pos < limit {
            // Table B is four bits, inverted; table A's leaves hold v, w, x and y as bits 3 to 0.
            let quad = if g.count1b { (bits.read(4) ^ 15) as u16 } else {
                match tables.count1.decode(bits) { Some(v) => v, None => return false }
            };
            let mut values = [0i32; 4];
            for (k, slot) in values.iter_mut().enumerate() {
                if quad >> (3 - k) & 1 != 0 { *slot = if bits.bit() == 1 { -1 } else { 1 }; }
            }
            // A quadruple that runs past the granule's bits is not part of it.
            if bits.pos > limit { break; }
            for (k, &v) in values.iter().enumerate() { put(work, i + k, v); }
            i += 4;
        }
        work.scalefactors = sf;
        work.positions = positions;
        true
    }

    /// Joint stereo on one granule: mid/side, and intensity above the right channel's last band with lines.
    fn stereo(&mut self, h: &Header, granules: &[Granule; 2]) {
        let (ms, intensity) = (h.extension & 2 != 0, h.extension & 1 != 0);
        let lay = layout(h.row, h.lsf(), &granules[1]);
        let (left_work, right_work) = self.work.split_at_mut(1);
        let (left, right) = (&mut left_work[0], &mut right_work[0]);
        let mut starts = [0usize; 41];
        for e in 0..lay.count { starts[e + 1] = starts[e] + lay.widths[e] as usize; }
        let mut legal = [false; 40];
        let mut ratios = [(0i32, 0i32); 40];
        if intensity {
            // The highest entry with lines in the right channel, per window (one for long and mixed blocks).
            let mut top = [-1i32; 3];
            for e in 0..lay.count {
                if right.lines[starts[e]..starts[e + 1]].iter().any(|&v| v != 0) { top[if e >= lay.long { (e - lay.long) % 3 } else { 0 }] = e as i32; }
            }
            if lay.long > 0 { let t = top[0].max(top[1]).max(top[2]); top = [t; 3]; }
            // The last band has no scale factor: it takes the band's before it.
            let windows = if lay.long < lay.count { 3 } else { 1 };
            for w in 0..windows {
                let last = lay.count - windows + w;
                let prev = last - windows;
                right.positions[last] = if top[w] >= prev as i32 { if h.lsf() { 0 } else { 3 } } else { right.positions[prev] };
            }
            let scale = granules[1].compress & 1;
            for e in 0..lay.count {
                let w = if e >= lay.long { (e - lay.long) % 3 } else { 0 };
                let p = right.positions[e];
                if e as i32 <= top[w] { continue; }
                if !h.lsf() && p < 7 { legal[e] = true; ratios[e] = self.tables.is_ratio[p as usize]; }
                if h.lsf() && p != 0xFF {
                    legal[e] = true;
                    let k = quarter_down(((p as u32 + 1) >> 1) << scale);
                    ratios[e] = if p & 1 != 0 { (k, ONE) } else { (ONE, k) };
                }
            }
        }
        let mut nonzero = 0;
        for e in 0..lay.count {
            for i in starts[e]..starts[e + 1] {
                let (l, r) = (left.lines[i] as i64, right.lines[i] as i64);
                let (a, b) = if legal[e] {
                    (sat(rnd(l * ratios[e].0 as i64, C)), sat(rnd(l * ratios[e].1 as i64, C)))
                } else if ms {
                    (sat(rnd((l + r) * SQRT_HALF, C)), sat(rnd((l - r) * SQRT_HALF, C)))
                } else { continue };
                left.lines[i] = a;
                right.lines[i] = b;
                if a != 0 || b != 0 { nonzero = i + 1; }
            }
        }
        let both = left.nonzero.max(right.nonzero).max(nonzero);
        left.nonzero = both;
        right.nonzero = both;
    }

    /// Reorder, alias reduction, the IMDCT with its windows and overlap, and the polyphase synthesis into `out`.
    fn hybrid(&mut self, h: &Header, g: &Granule, gr: usize, ch: usize) {
        let work = &mut self.work[ch];
        let lines = &mut work.lines;
        // Subbands below this one are long blocks: a mixed block's long part, all of a long block.
        let mut long_subbands = if g.short() { 0 } else { 32 };
        if g.short() {
            let lay = layout(h.row, h.lsf(), g);
            let mut base: usize = lay.widths[..lay.long].iter().map(|&w| w as usize).sum();
            let mut scratch = [0i32; 576];
            let mut e = lay.long;
            while e + 2 < lay.count {
                let width = lay.widths[e] as usize;
                for f in 0..width { for w in 0..3 { scratch[base + 3 * f + w] = lines[base + w * width + f]; } }
                base += 3 * width;
                e += 3;
            }
            let from: usize = lay.widths[..lay.long].iter().map(|&w| w as usize).sum();
            lines[from..base].copy_from_slice(&scratch[from..base]);
            work.nonzero = 576;
            long_subbands = from / 18;
        }
        // Alias reduction between long subbands only.
        let bounds = long_subbands.saturating_sub(1);
        let used = work.nonzero.div_ceil(18).min(32);
        for sb in 1..=bounds.min(used) {
            for (i, &(cs, ca)) in self.tables.alias.iter().enumerate() {
                let (a, b) = (lines[18 * sb - 1 - i] as i64, lines[18 * sb + i] as i64);
                lines[18 * sb - 1 - i] = sat(rnd(a * cs as i64 - b * ca as i64, C));
                lines[18 * sb + i] = sat(rnd(b * cs as i64 + a * ca as i64, C));
            }
        }
        let used = (used + 1).min(32);
        let channel = &mut self.channels[ch];
        let mut slots = [[0i32; 32]; 18];
        for sb in 0..32 {
            let input = &lines[18 * sb..18 * sb + 18];
            let block = if sb < long_subbands { if g.short() { 0 } else { g.block as usize } } else { 2 };
            let mut y = [0i32; 36];
            if sb < used && input.iter().any(|&v| v != 0) {
                if block == 2 {
                    for w in 0..3 {
                        for i in 0..12 {
                            let mut sum = 0i64;
                            for k in 0..6 { sum += input[3 * k + w] as i64 * self.tables.imdct_short[i * 6 + k] as i64; }
                            let value = sat(rnd(sum, C)) as i64 * self.tables.windows[2][i] as i64;
                            y[6 + 6 * w + i] = sat(y[6 + 6 * w + i] as i64 + rnd(value, C));
                        }
                    }
                } else {
                    for (i, slot) in y.iter_mut().enumerate() {
                        let row = &self.tables.imdct_long[i * 18..i * 18 + 18];
                        let sum: i64 = input.iter().zip(row).map(|(&x, &c)| x as i64 * c as i64).sum();
                        *slot = sat(rnd(sat(rnd(sum, C)) as i64 * self.tables.windows[block][i] as i64, C));
                    }
                }
            }
            let overlap = &mut channel.overlap[sb];
            for i in 0..18 {
                let mut value = sat(y[i] as i64 + overlap[i] as i64);
                if sb & 1 == 1 && i & 1 == 1 { value = -value; }
                slots[i][sb] = value;
                overlap[i] = y[18 + i];
            }
        }
        let out = &mut self.out[ch * 1152 + gr * 576..ch * 1152 + gr * 576 + 576];
        for (slot, samples) in slots.iter().zip(out.chunks_exact_mut(32)) {
            channel.at = (channel.at + 1024 - 64) & 1023;
            let v = &mut channel.v;
            for i in 0..64 {
                let row = &self.tables.synthesis[i * 32..i * 32 + 32];
                let sum: i64 = slot.iter().zip(row).map(|(&s, &n)| s as i64 * n as i64).sum();
                v[(channel.at + i) & 1023] = rnd(sum, C);
            }
            for (j, sample) in samples.iter_mut().enumerate() {
                let mut sum = 0i64;
                for i in 0..8 {
                    sum += v[(channel.at + 128 * i + j) & 1023] * WINDOW[64 * i + j] as i64;
                    sum += v[(channel.at + 128 * i + 96 + j) & 1023] * WINDOW[64 * i + 32 + j] as i64;
                }
                *sample = rnd(sum, FRAC + 16 - 23).clamp(-(1 << 23), (1 << 23) - 1) as i32;
            }
        }
    }
}

/// The side information into `granules`; its main_data_begin, or None when a field is out of range.
fn side_info(side: &[u8], h: &Header, granules: &mut [[Granule; 2]; 2]) -> Option<usize> {
    let mut bits = Bits { data: side, pos: 0 };
    let channels = h.channels();
    let begin = bits.read(if h.lsf() { 8 } else { 9 }) as usize;
    bits.read(match (h.lsf(), channels) { (false, 1) => 5, (false, _) => 3, (true, 1) => 1, (true, _) => 2 });
    let mut scfsi = [0u8; 2];
    if !h.lsf() { for s in scfsi.iter_mut().take(channels) { *s = bits.read(4) as u8; } }
    for gr in granules.iter_mut().take(h.granules()) {
        for (ch, g) in gr.iter_mut().enumerate().take(channels) {
            g.scfsi = scfsi[ch];
            g.part23 = bits.read(12) as usize;
            g.big_values = bits.read(9) as usize;
            if g.big_values > 288 { return None; }
            g.gain = bits.read(8) as i32;
            g.compress = bits.read(if h.lsf() { 9 } else { 4 });
            if bits.bit() == 1 {
                g.block = bits.read(2) as u8;
                if g.block == 0 { return None; }
                g.mixed = bits.bit() == 1;
                g.table = [bits.read(5) as u8, bits.read(5) as u8, 0];
                for s in g.subblock.iter_mut() { *s = bits.read(3) as i32; }
            } else {
                g.block = 0;
                g.mixed = false;
                g.table = [bits.read(5) as u8, bits.read(5) as u8, bits.read(5) as u8];
                g.region0 = bits.read(4) as usize;
                g.region1 = bits.read(3) as usize;
            }
            g.preflag = if h.lsf() { g.compress >= 500 } else { bits.bit() == 1 };
            g.scale = bits.bit();
            g.count1b = bits.bit() == 1;
        }
    }
    Some(begin)
}
