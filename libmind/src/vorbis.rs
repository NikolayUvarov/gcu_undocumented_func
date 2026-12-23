//! Vorbis I audio (the Xiph.Org specification) decoded from an Ogg stream in memory, in integers, for `play`
//! (268-APP-0257). The stream's packets are walked once when it is opened, for its exact length and a seek point per
//! page; then they are decoded one at a time into 24-bit samples. Residues are Q32 in i64 and the floor Q48, as the
//! specification asks of a fixed-point dot product (48 bits by 24); the spectrum is Q32 saturated at ±256, so the
//! inverse MDCT, an FFT of a quarter of the block, stays within i64. A packet the decoder cannot place (not audio, a
//! mode it does not have) is dropped and counted; a page lost from the stream leaves the next block unlapped. The
//! memory is the caller's quota (MC-11.4). Floors of type 0, which no encoder since Vorbis 1.0 writes, are refused.
use crate::ogg::{self, Packet, Packets};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[path = "vorbis_tables.rs"]
mod tables;
use tables::FLOOR1_INVERSE_DB;

/// What the identification header and the walk over the packets tell of a stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub rate: u32,
    pub channels: u8,
    /// The short and the long block size.
    pub blocks: [u32; 2],
    /// The nominal bit rate the encoder names, else the stream's average.
    pub kbps: u32,
    /// Samples decoded before the stream's start (its first granule position puts the start after them).
    pub skip: u32,
    /// Samples from `skip` to the end the last granule position gives.
    pub total: u64,
    /// The bytes the decoder holds, its seek points included.
    pub memory: usize,
}

/// Why a stream is not decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { NotOgg, Codec, Opus, Floor0, Damaged, TooLarge }

impl Error {
    /// The reason in words, for a refusal.
    pub fn describe(self) -> &'static str {
        match self {
            Error::NotOgg => "not an Ogg stream",
            Error::Codec => "an Ogg stream of neither Vorbis nor Opus",
            Error::Opus => "Ogg Opus, which mind::opus reads",
            Error::Floor0 => "its floors are of type 0, from encoders before Vorbis 1.0, which are not read",
            Error::Damaged => "its Vorbis headers are damaged or not Vorbis I",
            Error::TooLarge => "its stream needs more memory than its quota",
        }
    }
}

/// One packet's samples: where the first is, counted from the stream's first decoded sample, and how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block { pub first: u64, pub samples: usize }

/// The longest packet kept: a long block of eight channels at the highest quality is a few tens of KiB.
const PACKET_LIMIT: usize = 256 * 1024;
/// The spectrum's bound in Q32.
const SPECTRUM: i64 = 1 << 40;
/// A tree child that is an entry.
const LEAF: u32 = 1 << 31;
/// Vorbis' channel order to WAV's, for 3 to 8 channels.
const ORDER: [&[u8]; 9] = [
    &[], &[0], &[0, 1], &[0, 2, 1], &[0, 1, 2, 3], &[0, 2, 1, 3, 4], &[0, 2, 1, 5, 3, 4], &[0, 2, 1, 6, 5, 3, 4],
    &[0, 2, 1, 7, 5, 6, 3, 4],
];

/// The position of a value's highest set bit, as the specification's ilog.
fn ilog(x: u32) -> u32 { 32 - x.leading_zeros() }

/// A packet's bits, least significant first; None past its end.
struct Bits<'a> { data: &'a [u8], at: usize }

impl Bits<'_> {
    fn read(&mut self, n: u32) -> Option<u32> {
        if n == 0 { return Some(0); }
        if self.at + n as usize > self.data.len() * 8 { self.at = self.data.len() * 8; return None; }
        let (mut value, mut got) = (0u64, 0u32);
        while got < n {
            let (byte, bit) = (self.data[self.at >> 3] as u64, (self.at & 7) as u32);
            let take = (8 - bit).min(n - got);
            value |= (byte >> bit & ((1 << take) - 1)) << got;
            got += take;
            self.at += take as usize;
        }
        Some(value as u32)
    }
    fn bit(&mut self) -> Option<bool> { self.read(1).map(|b| b != 0) }
}

/// A codebook: its decision tree and, for vector use, its values.
struct Book {
    dims: usize,
    /// Two children per node; a child with LEAF set is an entry, else a node's index (the root, 0, is no child).
    tree: Vec<[u32; 2]>,
    /// The entry of a book with one used entry, which takes one bit.
    single: Option<u32>,
    /// Entries × dims values; each is `value << shift` in Q32.
    values: Vec<i32>,
    shift: u32,
}

impl Book {
    /// An entry read in scalar context; None at the packet's end or from a book with no entries.
    fn scalar(&self, b: &mut Bits) -> Option<u32> {
        if let Some(e) = self.single { b.read(1)?; return Some(e); }
        if self.tree.is_empty() { b.at = b.data.len() * 8; return None; }
        let mut node = 0usize;
        loop {
            let child = self.tree[node][b.read(1)? as usize];
            if child & LEAF != 0 { return Some(child & !LEAF); }
            if child == 0 { return None; }
            node = child as usize;
        }
    }
    /// An entry's vector.
    fn vector(&self, b: &mut Bits) -> Option<&[i32]> {
        let e = self.scalar(b)? as usize;
        self.values.get(e * self.dims..(e + 1) * self.dims)
    }
}

/// A floor of type 1.
struct Floor {
    partitions: Vec<u8>,
    dims: [u8; 16],
    subs: [u8; 16],
    master: [u8; 16],
    books: [[i16; 8]; 16],
    multiplier: u8,
    x: Vec<u16>,
    /// The points in order of X.
    order: Vec<u8>,
    /// Each point's low and high neighbour (from the third point on).
    neighbors: Vec<(u8, u8)>,
}

/// A residue of type 0, 1 or 2.
struct Residue { kind: u8, begin: u32, end: u32, size: u32, classes: u32, classbook: u8, books: Vec<[i16; 8]> }

/// A mapping of type 0.
struct Mapping { coupling: Vec<(u8, u8)>, mux: Vec<u8>, submaps: Vec<(u8, u8)> }

/// What the setup header gives.
struct Setup { books: Vec<Book>, floors: Vec<Floor>, residues: Vec<Residue>, mappings: Vec<Mapping>, modes: Vec<(bool, u8)>, mode_bits: u32 }

/// One channel's state across packets.
struct Channel {
    /// The residue, then the spectrum, of the packet being decoded.
    residue: Vec<i64>,
    /// The windowed right half of the last block, to lap with the next.
    tail: Vec<i64>,
    /// The last block's samples.
    out: Vec<i32>,
    ys: [u16; 65],
    step2: [bool; 65],
    used: bool,
}

/// The inverse MDCT of one block size: a DCT-IV of n/2 through an n/4-point complex FFT, twiddles in Q30.
struct Mdct { pre: Vec<[i32; 2]>, post: Vec<[i32; 2]>, fft: Vec<[i32; 2]>, rev: Vec<u16> }

const PI_Q60: i128 = 3_622_009_729_038_561_421;

/// Sine and cosine of an angle in [0, π/2], Q60, by their series.
fn sin_cos_q60(x: i128) -> (i128, i128) {
    let x2 = x * x >> 60;
    let (mut s, mut term, mut k) = (x, x, 1i128);
    while term != 0 { term = -(term * x2 >> 60) / ((2 * k) * (2 * k + 1)); s += term; k += 1; }
    let (mut c, mut term, mut k) = (1i128 << 60, 1i128 << 60, 1i128);
    while term != 0 { term = -(term * x2 >> 60) / ((2 * k - 1) * (2 * k)); c += term; k += 1; }
    (s, c)
}

/// Cosine and sine of π·num/den for 0 ≤ num/den ≤ 1, in Q30.
fn cos_sin(num: i128, den: i128) -> [i32; 2] {
    let q30 = |v: i128| ((v + (1 << 29)) >> 30) as i32;
    if 2 * num > den {
        let (s, c) = sin_cos_q60(PI_Q60 * (den - num) / den);
        [q30(-c), q30(s)]
    } else {
        let (s, c) = sin_cos_q60(PI_Q60 * num / den);
        [q30(c), q30(s)]
    }
}

impl Mdct {
    fn new(n: usize) -> Mdct {
        let (m, p) = (n / 2, n / 4);
        let bits = p.trailing_zeros();
        Mdct {
            pre: (0..p).map(|k| cos_sin(4 * k as i128 + 1, 4 * m as i128)).collect(),
            post: (0..p).map(|k| cos_sin(k as i128, m as i128)).collect(),
            fft: (0..p / 2).map(|k| cos_sin(2 * k as i128, p as i128)).collect(),
            rev: (0..p).map(|k| if bits == 0 { 0 } else { (k as u32).reverse_bits() >> (32 - bits) } as u16).collect(),
        }
    }

    /// The DCT-IV of `x` (n/2 values, Q32) into `u`, the IMDCT's half from which the block unfolds.
    fn dct4(&self, x: &[i64], z: &mut [(i64, i64)], u: &mut [i64]) {
        let m = x.len();
        let p = m / 2;
        let mul = |a: i64, w: i32| -> i128 { a as i128 * w as i128 };
        let round = |v: i128| ((v + (1 << 29)) >> 30) as i64;
        for k in 0..p {
            let (a, b) = (x[2 * k], x[m - 1 - 2 * k]);
            let [c, s] = self.pre[k];
            z[self.rev[k] as usize] = (round(mul(a, c) + mul(b, s)), round(mul(b, c) - mul(a, s)));
        }
        let mut len = 2;
        while len <= p {
            let (half, step) = (len / 2, p / len);
            for start in (0..p).step_by(len) {
                for j in 0..half {
                    let [c, s] = self.fft[j * step];
                    let (re, im) = z[start + j + half];
                    let t = (round(mul(re, c) + mul(im, s)), round(mul(im, c) - mul(re, s)));
                    let e = z[start + j];
                    z[start + j + half] = (e.0 - t.0, e.1 - t.1);
                    z[start + j] = (e.0 + t.0, e.1 + t.1);
                }
            }
            len *= 2;
        }
        for k in 0..p {
            let (re, im) = z[k];
            let [c, s] = self.post[k];
            u[2 * k] = round(mul(re, c) + mul(im, s));
            u[m - 1 - 2 * k] = -round(mul(im, c) - mul(re, s));
        }
    }
}

/// The rising half of a window `len` long, Q30: sin(π/2 · sin²((i + ½)/len · π/2)).
fn slope(len: usize) -> Vec<i32> {
    (0..len)
        .map(|i| {
            let (s, _) = sin_cos_q60(PI_Q60 * (2 * i as i128 + 1) / (4 * len as i128));
            let (w, _) = sin_cos_q60((PI_Q60 / 2) * (s * s >> 60) >> 60);
            ((w + (1 << 29)) >> 30) as i32
        })
        .collect()
}

/// The largest r with r^dims ≤ entries.
fn lookup1(entries: u32, dims: u32) -> u32 {
    let fits = |r: u64| {
        let mut v = 1u64;
        for _ in 0..dims { v = v.saturating_mul(r); if v > entries as u64 { return false; } }
        true
    };
    let (mut lo, mut hi) = (0u64, entries as u64);
    while lo < hi { let mid = (lo + hi + 1) / 2; if fits(mid) { lo = mid } else { hi = mid - 1 } }
    lo as u32
}

/// A codebook float in Q32, saturated at ±2^62.
fn float_q32(x: u32) -> i128 {
    let m = (x & 0x1f_ffff) as i128;
    let m = if x & 0x8000_0000 != 0 { -m } else { m };
    let e = ((x >> 21) & 0x3ff) as i32 - 788 + 32;
    let v = if e >= 0 { if e > 70 { m.signum() << 62 } else { m << e } } else if e < -40 { 0 } else { m >> -e };
    v.clamp(-(1 << 62), 1 << 62)
}

/// The codewords of `lengths` (0 for unused), assigned as the specification says, into a tree.
fn tree(lengths: &[u8]) -> Result<(Vec<[u32; 2]>, Option<u32>), Error> {
    let used: Vec<usize> = (0..lengths.len()).filter(|&i| lengths[i] > 0).collect();
    if used.len() == 1 {
        return if lengths[used[0]] == 1 { Ok((Vec::new(), Some(used[0] as u32))) } else { Err(Error::Damaged) };
    }
    let mut nodes: Vec<[u32; 2]> = Vec::new();
    if used.is_empty() { return Ok((nodes, None)); }
    nodes.push([0, 0]);
    let mut available = [0u64; 33];
    let insert = |nodes: &mut Vec<[u32; 2]>, code: u64, len: u32, entry: u32| -> Result<(), Error> {
        let mut node = 0usize;
        for i in 0..len {
            let bit = (code >> (31 - i) & 1) as usize;
            let child = nodes[node][bit];
            if child & LEAF != 0 { return Err(Error::Damaged); }
            if i + 1 == len {
                if child != 0 { return Err(Error::Damaged); }
                nodes[node][bit] = LEAF | entry;
            } else if child == 0 {
                nodes.push([0, 0]);
                let index = (nodes.len() - 1) as u32;
                nodes[node][bit] = index;
                node = index as usize;
            } else {
                node = child as usize;
            }
        }
        Ok(())
    };
    let first = used[0];
    insert(&mut nodes, 0, lengths[first] as u32, first as u32)?;
    for i in 1..=lengths[first] as usize { available[i] = 1 << (32 - i); }
    for &i in &used[1..] {
        let len = lengths[i] as usize;
        let mut z = len;
        while z > 0 && available[z] == 0 { z -= 1; }
        if z == 0 { return Err(Error::Damaged); }
        let code = available[z];
        available[z] = 0;
        insert(&mut nodes, code, len as u32, i as u32)?;
        for y in (z + 1..=len).rev() { available[y] = code + (1 << (32 - y)); }
    }
    if available.iter().any(|&a| a != 0) { return Err(Error::Damaged); }
    Ok((nodes, None))
}

/// Memory counted against the quota as a setup is read.
struct Budget { used: usize, quota: usize }

impl Budget {
    fn take(&mut self, bytes: u64) -> Result<(), Error> {
        let total = (self.used as u64).saturating_add(bytes);
        if total > self.quota as u64 { return Err(Error::TooLarge); }
        self.used = total as usize;
        Ok(())
    }
}

fn read_book(b: &mut Bits, budget: &mut Budget) -> Result<Book, Error> {
    let d = Error::Damaged;
    if b.read(24).ok_or(d)? != 0x56_4342 { return Err(d); }
    let dims = b.read(16).ok_or(d)?;
    let entries = b.read(24).ok_or(d)?;
    if dims == 0 || entries == 0 { return Err(d); }
    budget.take(entries as u64)?;
    let mut lengths = vec![0u8; entries as usize];
    if b.bit().ok_or(d)? {
        let (mut current, mut len) = (0u32, b.read(5).ok_or(d)? + 1);
        while current < entries {
            let number = b.read(ilog(entries - current)).ok_or(d)?;
            if len > 32 || current + number > entries { return Err(d); }
            for l in &mut lengths[current as usize..(current + number) as usize] { *l = len as u8; }
            current += number;
            len += 1;
        }
    } else {
        let sparse = b.bit().ok_or(d)?;
        for l in lengths.iter_mut() {
            if !sparse || b.bit().ok_or(d)? { *l = b.read(5).ok_or(d)? as u8 + 1; }
        }
    }
    let used = lengths.iter().filter(|&&l| l > 0).count();
    budget.take(used as u64 * 8)?;
    let (tree, single) = tree(&lengths)?;
    drop(lengths);
    let kind = b.read(4).ok_or(d)?;
    let mut book = Book { dims: dims as usize, tree, single, values: Vec::new(), shift: 0 };
    match kind {
        0 => {}
        1 | 2 => {
            let minimum = float_q32(b.read(32).ok_or(d)?);
            let delta = float_q32(b.read(32).ok_or(d)?);
            let bits = b.read(4).ok_or(d)? + 1;
            let sequence = b.bit().ok_or(d)?;
            let count = if kind == 1 { lookup1(entries, dims) as u64 } else { entries as u64 * dims as u64 };
            budget.take(entries as u64 * dims as u64 * 4 + count * 4)?;
            let mut multiplicands = Vec::with_capacity(count as usize);
            for _ in 0..count { multiplicands.push(b.read(bits).ok_or(d)?); }
            if kind == 1 && count == 0 { return Err(d); }
            // Each entry's values in Q32; the largest names the shift that keeps them within i32.
            let value = |e: u64, out: &mut dyn FnMut(i64)| {
                let (mut last, mut divisor) = (0i128, 1u64);
                for i in 0..dims as u64 {
                    let offset = if kind == 1 { (e / divisor % count) as usize } else { (e * dims as u64 + i) as usize };
                    let v = (multiplicands[offset] as i128 * delta + minimum + last).clamp(-(1 << 62), 1 << 62);
                    if sequence { last = v; }
                    divisor = divisor.saturating_mul(count);
                    out(v as i64);
                }
            };
            let mut largest = 0u64;
            for e in 0..entries as u64 { value(e, &mut |v| largest = largest.max(v.unsigned_abs())); }
            let shift = (64 - largest.leading_zeros()).saturating_sub(30);
            let round = if shift > 0 { 1i64 << (shift - 1) } else { 0 };
            let mut values = Vec::with_capacity(entries as usize * dims as usize);
            for e in 0..entries as u64 { value(e, &mut |v| values.push((v.saturating_add(round) >> shift) as i32)); }
            book.values = values;
            book.shift = shift;
        }
        _ => return Err(d),
    }
    Ok(book)
}

fn read_floor(b: &mut Bits, books: usize) -> Result<Floor, Error> {
    let d = Error::Damaged;
    let count = b.read(5).ok_or(d)? as usize;
    let partitions: Vec<u8> = (0..count).map(|_| b.read(4).map(|v| v as u8)).collect::<Option<_>>().ok_or(d)?;
    let classes = partitions.iter().max().map_or(0, |&m| m as usize + 1);
    let mut f = Floor { partitions, dims: [0; 16], subs: [0; 16], master: [0; 16], books: [[-1; 8]; 16], multiplier: 0, x: vec![], order: vec![], neighbors: vec![] };
    for c in 0..classes {
        f.dims[c] = b.read(3).ok_or(d)? as u8 + 1;
        f.subs[c] = b.read(2).ok_or(d)? as u8;
        if f.subs[c] != 0 {
            f.master[c] = b.read(8).ok_or(d)? as u8;
            if f.master[c] as usize >= books { return Err(d); }
        }
        for j in 0..1 << f.subs[c] {
            let book = b.read(8).ok_or(d)? as i16 - 1;
            if book >= books as i16 { return Err(d); }
            f.books[c][j] = book;
        }
    }
    f.multiplier = b.read(2).ok_or(d)? as u8 + 1;
    let range = b.read(4).ok_or(d)?;
    f.x = vec![0, 1 << range];
    for &c in &f.partitions {
        for _ in 0..f.dims[c as usize] {
            if f.x.len() >= 65 { return Err(d); }
            f.x.push(b.read(range).ok_or(d)? as u16);
        }
    }
    let mut order: Vec<u8> = (0..f.x.len() as u8).collect();
    order.sort_by_key(|&i| f.x[i as usize]);
    if order.windows(2).any(|w| f.x[w[0] as usize] == f.x[w[1] as usize]) { return Err(d); }
    f.order = order;
    f.neighbors = (0..f.x.len())
        .map(|i| {
            let (mut low, mut high) = (0usize, 1usize);
            for j in 0..i.max(2) {
                if f.x[j] < f.x[i] && f.x[j] > f.x[low] { low = j; }
                if f.x[j] > f.x[i] && f.x[j] < f.x[high] { high = j; }
            }
            (low as u8, high as u8)
        })
        .collect();
    Ok(f)
}

fn read_residue(b: &mut Bits, books: &[Book]) -> Result<Residue, Error> {
    let d = Error::Damaged;
    let kind = b.read(16).ok_or(d)?;
    if kind > 2 { return Err(d); }
    let (begin, end, size) = (b.read(24).ok_or(d)?, b.read(24).ok_or(d)?, b.read(24).ok_or(d)? + 1);
    if begin > end { return Err(d); }
    let classes = b.read(6).ok_or(d)? + 1;
    let classbook = b.read(8).ok_or(d)? as u8;
    if classbook as usize >= books.len() { return Err(d); }
    let mut cascade = Vec::with_capacity(classes as usize);
    for _ in 0..classes {
        let low = b.read(3).ok_or(d)?;
        let high = if b.bit().ok_or(d)? { b.read(5).ok_or(d)? } else { 0 };
        cascade.push(high << 3 | low);
    }
    let mut table = Vec::with_capacity(classes as usize);
    for &c in &cascade {
        let mut row = [-1i16; 8];
        for (j, slot) in row.iter_mut().enumerate() {
            if c >> j & 1 != 0 {
                let book = b.read(8).ok_or(d)? as usize;
                if book >= books.len() || books[book].values.is_empty() { return Err(d); }
                *slot = book as i16;
            }
        }
        table.push(row);
    }
    Ok(Residue { kind: kind as u8, begin, end, size, classes, classbook, books: table })
}

fn read_setup(data: &[u8], channels: usize, budget: &mut Budget) -> Result<Setup, Error> {
    let d = Error::Damaged;
    if data.len() < 7 || &data[..7] != b"\x05vorbis" { return Err(d); }
    let mut b = Bits { data, at: 56 };
    let count = b.read(8).ok_or(d)? as usize + 1;
    let mut books = Vec::with_capacity(count);
    for _ in 0..count { books.push(read_book(&mut b, budget)?); }
    for _ in 0..b.read(6).ok_or(d)? + 1 { if b.read(16).ok_or(d)? != 0 { return Err(d); } }
    let mut floors = Vec::new();
    for _ in 0..b.read(6).ok_or(d)? + 1 {
        match b.read(16).ok_or(d)? {
            0 => return Err(Error::Floor0),
            1 => floors.push(read_floor(&mut b, books.len())?),
            _ => return Err(d),
        }
    }
    let mut residues = Vec::new();
    for _ in 0..b.read(6).ok_or(d)? + 1 { residues.push(read_residue(&mut b, &books)?); }
    let mut mappings = Vec::new();
    for _ in 0..b.read(6).ok_or(d)? + 1 {
        if b.read(16).ok_or(d)? != 0 { return Err(d); }
        let submaps = if b.bit().ok_or(d)? { b.read(4).ok_or(d)? + 1 } else { 1 } as usize;
        let mut coupling = Vec::new();
        if b.bit().ok_or(d)? {
            let width = ilog(channels as u32 - 1);
            for _ in 0..b.read(8).ok_or(d)? + 1 {
                let (m, a) = (b.read(width).ok_or(d)? as usize, b.read(width).ok_or(d)? as usize);
                if m == a || m >= channels || a >= channels { return Err(d); }
                coupling.push((m as u8, a as u8));
            }
        }
        if b.read(2).ok_or(d)? != 0 { return Err(d); }
        let mut mux = vec![0u8; channels];
        if submaps > 1 {
            for m in mux.iter_mut() { *m = b.read(4).ok_or(d)? as u8; if *m as usize >= submaps { return Err(d); } }
        }
        let mut subs = Vec::with_capacity(submaps);
        for _ in 0..submaps {
            b.read(8).ok_or(d)?;
            let (floor, residue) = (b.read(8).ok_or(d)? as usize, b.read(8).ok_or(d)? as usize);
            if floor >= floors.len() || residue >= residues.len() { return Err(d); }
            subs.push((floor as u8, residue as u8));
        }
        mappings.push(Mapping { coupling, mux, submaps: subs });
    }
    let mut modes = Vec::new();
    for _ in 0..b.read(6).ok_or(d)? + 1 {
        let long = b.bit().ok_or(d)?;
        if b.read(16).ok_or(d)? != 0 || b.read(16).ok_or(d)? != 0 { return Err(d); }
        let mapping = b.read(8).ok_or(d)?;
        if mapping as usize >= mappings.len() { return Err(d); }
        modes.push((long, mapping as u8));
    }
    if !b.bit().ok_or(d)? { return Err(d); }
    let mode_bits = ilog(modes.len() as u32 - 1);
    Ok(Setup { books, floors, residues, mappings, modes, mode_bits })
}

/// The point at X on the line from (x0, y0) to (x1, y1), as the specification computes it.
fn render_point(x0: i32, y0: i32, x1: i32, y1: i32, x: i32) -> i32 {
    let dy = y1 - y0;
    let off = (dy.unsigned_abs() as i64 * (x - x0) as i64 / (x1 - x0).max(1) as i64) as i32;
    if dy < 0 { y0 - off } else { y0 + off }
}

/// The line from (x0, y0) to (x1, y1) into `v` below its length.
fn render_line(x0: i32, y0: i32, x1: i32, y1: i32, v: &mut [u8]) {
    let (dy, adx) = (y1 - y0, (x1 - x0).max(1));
    let base = dy / adx;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let ady = dy.abs() - base.abs() * adx;
    let (mut y, mut err) = (y0, 0);
    let n = v.len() as i32;
    if x0 >= 0 && x0 < n { v[x0 as usize] = y.clamp(0, 255) as u8; }
    for x in x0 + 1..x1.min(n) {
        err += ady;
        if err >= adx { err -= adx; y += sy; } else { y += base; }
        if x >= 0 { v[x as usize] = y.clamp(0, 255) as u8; }
    }
}

impl Floor {
    /// The floor's points from a packet into `ys` and `step2`; Some(false) for an unused floor, None at the packet's end.
    fn decode(&self, books: &[Book], b: &mut Bits, ys: &mut [u16; 65], step2: &mut [bool; 65]) -> Option<bool> {
        if !b.bit()? { return Some(false); }
        let range = [256, 128, 86, 64][self.multiplier as usize - 1];
        let width = ilog(range as u32 - 1);
        let mut y = [0i32; 65];
        y[0] = b.read(width)? as i32;
        y[1] = b.read(width)? as i32;
        let mut offset = 2;
        for &class in &self.partitions {
            let c = class as usize;
            let (dims, bits) = (self.dims[c] as usize, self.subs[c] as u32);
            let mut cval = if bits > 0 { books[self.master[c] as usize].scalar(b)? } else { 0 };
            for j in 0..dims {
                let book = self.books[c][(cval & ((1 << bits) - 1)) as usize];
                cval >>= bits;
                y[offset + j] = if book >= 0 { books[book as usize].scalar(b)?.min(1 << 20) as i32 } else { 0 };
            }
            offset += dims;
        }
        let mut finals = [0i32; 65];
        finals[0] = y[0].min(range - 1);
        finals[1] = y[1].min(range - 1);
        step2[0] = true;
        step2[1] = true;
        for i in 2..self.x.len() {
            let (low, high) = (self.neighbors[i].0 as usize, self.neighbors[i].1 as usize);
            let predicted = render_point(self.x[low] as i32, finals[low], self.x[high] as i32, finals[high], self.x[i] as i32);
            let (val, highroom, lowroom) = (y[i], range - predicted, predicted);
            let room = if highroom < lowroom { highroom * 2 } else { lowroom * 2 };
            if val != 0 {
                step2[low] = true;
                step2[high] = true;
                step2[i] = true;
                finals[i] = if val >= room {
                    if highroom > lowroom { val - lowroom + predicted } else { predicted - val + highroom - 1 }
                } else if val & 1 == 1 {
                    predicted - (val + 1) / 2
                } else {
                    predicted + val / 2
                };
            } else {
                step2[i] = false;
                finals[i] = predicted;
            }
            finals[i] = finals[i].clamp(0, range - 1);
        }
        for i in 0..self.x.len() { ys[i] = finals[i] as u16; }
        Some(true)
    }

    /// The floor's curve, as indexes into the inverse dB table, over `curve`'s length.
    fn curve(&self, ys: &[u16; 65], step2: &[bool; 65], curve: &mut [u8]) {
        let m = self.multiplier as i32;
        let (mut lx, mut ly, mut hx, mut hy) = (0i32, ys[self.order[0] as usize] as i32 * m, 0i32, 0i32);
        for &i in &self.order[1..] {
            let i = i as usize;
            if step2[i] {
                hy = ys[i] as i32 * m;
                hx = self.x[i] as i32;
                render_line(lx, ly, hx, hy, curve);
                lx = hx;
                ly = hy;
            }
        }
        if (hx as usize) < curve.len() { render_line(hx, hy, curve.len() as i32, hy, curve); }
    }
}

/// Adds a partition's vectors into the bundle's residues: `at(k)` names the channel and place of the k-th value.
fn partition(book: &Book, b: &mut Bits, size: usize, interleaved: bool, mut add: impl FnMut(usize, i64)) -> Option<()> {
    let dims = book.dims;
    if interleaved {
        let step = size / dims;
        for i in 0..step {
            let v = book.vector(b)?;
            for (j, &value) in v.iter().enumerate() { add(i + j * step, (value as i64) << book.shift); }
        }
    } else {
        let mut i = 0;
        while i < size {
            let v = book.vector(b)?;
            for &value in v { if i < size { add(i, (value as i64) << book.shift); } i += 1; }
        }
    }
    Some(())
}

/// A stream's decoder.
pub struct Decoder<'a> {
    bytes: &'a [u8],
    info: Info,
    setup: Setup,
    packets: Packets,
    data: Vec<u8>,
    channels: Vec<Channel>,
    mdct: [Mdct; 2],
    slopes: [Vec<i32>; 2],
    z: Vec<(i64, i64)>,
    u: Vec<i64>,
    y: Vec<i64>,
    curve: Vec<u8>,
    classes: Vec<u8>,
    /// A seek point per page that starts an audio packet: where the page is, and the first such packet's centre.
    index: Vec<(u32, u64)>,
    prev: Option<usize>,
    position: u64,
    /// Samples decoded in all, to the last packet's centre.
    end: u64,
    last: usize,
    tags: [Option<String>; 3],
    /// Packets dropped: not audio, or a mode the stream does not have.
    pub skipped: u32,
}

/// The memory a decoder of this crate takes before a stream's setup: the packet buffer and its own state.
pub fn memory() -> usize { PACKET_LIMIT + 16 * 1024 }

impl<'a> Decoder<'a> {
    /// Reads the stream's headers, walks its packets and readies the first; within `quota` bytes.
    pub fn new(bytes: &'a [u8], quota: usize) -> Result<Self, Error> {
        let mut at = 0;
        let (mut any, mut opus, mut found) = (false, false, None);
        while let Some(p) = ogg::find(bytes, at) {
            any = true;
            if p.flags & ogg::FIRST == 0 { break; }
            if p.body.starts_with(b"\x01vorbis") { found = Some((p.serial, p.at)); break; }
            if p.body.starts_with(b"OpusHead") { opus = true; }
            at = p.end();
        }
        let Some((serial, first)) = found else {
            return Err(if !any { Error::NotOgg } else if opus { Error::Opus } else { Error::Codec });
        };
        let d = Error::Damaged;
        let mut budget = Budget { used: 0, quota };
        budget.take(memory() as u64)?;
        let mut packets = Packets::new(serial, first, PACKET_LIMIT);
        let mut data = Vec::new();
        packets.next(bytes, Some(&mut data)).ok_or(d)?;
        if data.len() < 30 || &data[..7] != b"\x01vorbis" || data[7..11] != [0; 4] || data[29] & 1 == 0 { return Err(d); }
        let channels = data[11] as usize;
        let rate = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
        let nominal = i32::from_le_bytes([data[20], data[21], data[22], data[23]]);
        let (b0, b1) = ((data[28] & 15) as u32, (data[28] >> 4) as u32);
        if channels == 0 || rate == 0 || !(6..=13).contains(&b0) || !(6..=13).contains(&b1) || b0 > b1 { return Err(d); }
        let blocks = [1usize << b0, 1usize << b1];
        packets.next(bytes, Some(&mut data)).ok_or(d)?;
        let tags = comments(&data).ok_or(d)?;
        packets.next(bytes, Some(&mut data)).ok_or(d)?;
        let setup = read_setup(&data, channels, &mut budget)?;
        let long = blocks[1] as u64;
        // Per channel: residue, tail and samples; the transforms, windows and scratch of the long block.
        budget.take(channels as u64 * long / 2 * 20 + long * 2 * 6 + long * 8 + long / 4 * 16 + long * 8 + long / 2 + long * 3)?;
        let mut most_classes = 0u64;
        for r in &setup.residues {
            let (count, size) = if r.kind == 2 { (1, long / 2 * channels as u64) } else { (channels as u64, long / 2) };
            let span = (r.end as u64).min(size).saturating_sub((r.begin as u64).min(size));
            most_classes = most_classes.max(count * (span / r.size as u64 + setup.books[r.classbook as usize].dims as u64));
        }
        budget.take(most_classes)?;
        let start = packets.clone();
        // The walk: each audio packet's centre, a seek point per page, the first and last granule positions.
        let mut walk = start.clone();
        let (mut prev, mut center, mut last_page) = (None::<usize>, 0u64, usize::MAX);
        let (mut first_granule, mut last_granule) = (None::<(i64, u64)>, None::<i64>);
        let mut index = Vec::new();
        while let Some(p) = walk.next(bytes, None) {
            let Some(n) = blocksize(&setup, &blocks, &p) else { continue };
            if let Some(pn) = prev { center += (pn / 4 + n / 4) as u64; }
            prev = Some(n);
            if p.page != last_page {
                budget.take(16)?;
                index.push((p.page as u32, center));
                last_page = p.page;
            }
            // The first page's position places the start (but on the last page it trims the end), the last one the end.
            if let Some(g) = p.granule {
                if first_granule.is_none() && !p.last { first_granule = Some((g, center)); }
                last_granule = Some(g);
            }
        }
        let end = if prev.is_some() { center } else { 0 };
        let shift = first_granule.map_or(0, |(g, c)| g as i128 - c as i128);
        let skip = (-shift).clamp(0, end as i128) as u64;
        let stop = last_granule.map_or(end as i128, |g| (g as i128 - shift).clamp(0, end as i128)) as u64;
        let total = stop.saturating_sub(skip);
        let audio = (bytes.len() - start.position().min(bytes.len())) as u64;
        let kbps = if nominal > 0 { (nominal as u32 + 500) / 1000 } else if total > 0 { (audio * 8 * rate as u64 / total / 1000) as u32 } else { 0 };
        let info = Info { rate, channels: channels as u8, blocks: [blocks[0] as u32, blocks[1] as u32], kbps, skip: skip as u32, total, memory: budget.used };
        let half = blocks[1] / 2;
        let channel = || Channel { residue: vec![0; half], tail: vec![0; half], out: vec![0; half], ys: [0; 65], step2: [false; 65], used: false };
        Ok(Decoder {
            bytes, info, setup, packets: start, data,
            channels: (0..channels).map(|_| channel()).collect(),
            mdct: [Mdct::new(blocks[0]), Mdct::new(blocks[1])],
            slopes: [slope(blocks[0] / 2), slope(blocks[1] / 2)],
            z: vec![(0, 0); blocks[1] / 4],
            u: vec![0; half],
            y: vec![0; blocks[1]],
            curve: vec![0; half],
            classes: vec![0; most_classes as usize],
            index, prev: None, position: 0, end, last: 0, tags, skipped: 0,
        })
    }

    /// The stream's rate, channels, block sizes, bit rate and length.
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

    /// The last block's samples of one channel, in WAV's channel order, 24-bit.
    pub fn samples(&self, channel: usize) -> &[i32] {
        let c = ORDER.get(self.channels.len()).and_then(|o| o.get(channel)).map_or(channel, |&c| c as usize);
        &self.channels[c].out[..self.last]
    }

    /// The next packet's samples; None at the end of the stream.
    pub fn next_block(&mut self) -> Option<Block> {
        loop {
            let p = self.packets.next(self.bytes, Some(&mut self.data))?;
            let data = core::mem::take(&mut self.data);
            let made = self.decode(&data, p.gap);
            self.data = data;
            match made {
                None => self.skipped += 1,
                Some(0) => {}
                Some(count) => {
                    let block = Block { first: self.position, samples: count };
                    self.position += count as u64;
                    self.last = count;
                    return Some(block);
                }
            }
        }
    }

    /// Decodes the block that holds sample `target` (counted from the first decoded sample, `skip` included) and goes
    /// on from the block after it; the packet before it is decoded first, for its lapping. None past the end.
    pub fn seek(&mut self, target: u64) -> Option<Block> {
        if target >= self.end || self.index.is_empty() { self.packets.seek(self.bytes.len()); self.last = 0; return None; }
        let i = self.index.partition_point(|&(_, c)| c <= target).saturating_sub(1);
        let (page, center) = self.index[i];
        self.packets.seek(page as usize);
        for c in self.channels.iter_mut() { c.tail.fill(0); }
        self.prev = None;
        self.position = center;
        loop {
            let block = self.next_block()?;
            if block.first + block.samples as u64 > target { return Some(block); }
        }
    }

    /// One packet into the channels' samples: how many it gives (none for the first), or None for a packet dropped.
    fn decode(&mut self, data: &[u8], gap: bool) -> Option<usize> {
        let mut b = Bits { data, at: 0 };
        if b.read(1)? != 0 { return None; }
        let mode = b.read(self.setup.mode_bits)? as usize;
        let &(long, mapping) = self.setup.modes.get(mode)?;
        let n = self.info.blocks[long as usize] as usize;
        let (left_long, right_long) = if long { (b.bit()?, b.bit()?) } else { (false, false) };
        if gap { for c in self.channels.iter_mut() { c.tail.fill(0); } }
        self.spectrum(&mut b, mapping as usize, n / 2);
        let short = self.info.blocks[0] as usize;
        // The window's halves: where each slope starts within the block, and which slope it is.
        let (left_start, left) = if long && !left_long { (n / 4 - short / 4, 0) } else { (0, long as usize) };
        let (right_start, right) = if long && !right_long { (n * 3 / 4 - short / 4, 0) } else { (n / 2, long as usize) };
        let (left_n, right_n) = (self.slopes[left].len(), self.slopes[right].len());
        let made = match self.prev { Some(pn) => pn / 4 + n / 4, None => 0 };
        for ch in 0..self.channels.len() {
            let Decoder { channels, mdct, slopes, z, u, y, prev, .. } = self;
            let c = &mut channels[ch];
            if c.used {
                mdct[long as usize].dct4(&c.residue[..n / 2], &mut z[..n / 4], &mut u[..n / 2]);
                let m = n / 2;
                for j in 0..m / 2 { y[j] = u[m / 2 + j]; y[3 * m / 2 + j] = -u[j]; }
                for j in 0..m { y[m / 2 + j] = -u[m - 1 - j]; }
                let w = |v: i64, s: i32| ((v as i128 * s as i128 + (1 << 29)) >> 30) as i64;
                for (i, v) in y[..n].iter_mut().enumerate() {
                    *v = if i < left_start { 0 } else if i < left_start + left_n { w(*v, slopes[left][i - left_start]) }
                        else if i < right_start { *v } else if i < right_start + right_n { w(*v, slopes[right][right_n - 1 - (i - right_start)]) }
                        else { 0 };
                }
            } else {
                y[..n].fill(0);
            }
            if let Some(pn) = *prev {
                let offset = n as isize / 4 - pn as isize / 4;
                for t in 0..made {
                    let from_tail = if t < pn / 2 { c.tail[t] } else { 0 };
                    let k = t as isize + offset;
                    let from_block = if k >= 0 { y[k as usize] } else { 0 };
                    let v = from_tail.saturating_add(from_block);
                    c.out[t] = (v.saturating_add(1 << 8) >> 9).clamp(-(1 << 23), (1 << 23) - 1) as i32;
                }
            }
            c.tail[..n / 2].copy_from_slice(&y[n / 2..n]);
        }
        self.prev = Some(n);
        Some(made)
    }

    /// The floors, residues, coupling and their product: each used channel's spectrum in its residue vector.
    fn spectrum(&mut self, b: &mut Bits, mapping: usize, half: usize) {
        let Decoder { setup, channels, curve, classes, .. } = self;
        let map = &setup.mappings[mapping];
        let count = channels.len();
        let mut ended = false;
        for (ch, c) in channels.iter_mut().enumerate() {
            let floor = &setup.floors[map.submaps[map.mux[ch] as usize].0 as usize];
            c.used = if ended { false } else {
                match floor.decode(&setup.books, b, &mut c.ys, &mut c.step2) { Some(u) => u, None => { ended = true; false } }
            };
            c.residue[..half].fill(0);
        }
        let mut decode_residue = [false; 256];
        for ch in 0..count { decode_residue[ch] = channels[ch].used; }
        for &(m, a) in &map.coupling {
            if decode_residue[m as usize] || decode_residue[a as usize] { decode_residue[m as usize] = true; decode_residue[a as usize] = true; }
        }
        if !ended {
            for (s, &(_, r)) in map.submaps.iter().enumerate() {
                let (mut bundle, mut size) = ([0u8; 256], 0);
                for ch in (0..count).filter(|&ch| map.mux[ch] as usize == s) { bundle[size] = ch as u8; size += 1; }
                if residue(&setup.residues[r as usize], &setup.books, b, channels, &bundle[..size], &decode_residue, half, classes).is_none() { break; }
            }
        }
        for &(m, a) in map.coupling.iter().rev() {
            let (m, a) = (m as usize, a as usize);
            for i in 0..half {
                let (mv, av) = (channels[m].residue[i], channels[a].residue[i]);
                let (nm, na) = if mv > 0 {
                    if av > 0 { (mv, mv.saturating_sub(av)) } else { (mv.saturating_add(av), mv) }
                } else if av > 0 { (mv, mv.saturating_add(av)) } else { (mv.saturating_sub(av), mv) };
                channels[m].residue[i] = nm;
                channels[a].residue[i] = na;
            }
        }
        for (ch, c) in channels.iter_mut().enumerate() {
            if !c.used { continue; }
            let floor = &setup.floors[map.submaps[map.mux[ch] as usize].0 as usize];
            floor.curve(&c.ys, &c.step2, &mut curve[..half]);
            for (r, &y) in c.residue[..half].iter_mut().zip(curve[..half].iter()) {
                let v = (*r as i128 * FLOOR1_INVERSE_DB[y as usize] as i128) >> 48;
                *r = v.clamp(-(SPECTRUM as i128), SPECTRUM as i128) as i64;
            }
        }
    }
}

/// A residue's vectors for the channels of `bundle`; None at the packet's end.
#[allow(clippy::too_many_arguments)]
fn residue(r: &Residue, books: &[Book], b: &mut Bits, channels: &mut [Channel], bundle: &[u8], decode: &[bool; 256], half: usize, classes: &mut [u8]) -> Option<()> {
    let mut wanted = [false; 256];
    for (w, &ch) in wanted.iter_mut().zip(bundle) { *w = decode[ch as usize]; }
    if !wanted.iter().any(|&w| w) { return Some(()); }
    let (vectors, size) = if r.kind == 2 { (1, half * bundle.len()) } else { (bundle.len(), half) };
    let begin = (r.begin as usize).min(size);
    let end = (r.end as usize).min(size);
    let psize = r.size as usize;
    let partitions = end.saturating_sub(begin) / psize;
    if partitions == 0 { return Some(()); }
    let classbook = &books[r.classbook as usize];
    let per_word = classbook.dims;
    let stride = partitions + per_word;
    if classes.len() < vectors * stride { return None; }
    let chans = bundle.len();
    for pass in 0..8 {
        let mut p = 0;
        while p < partitions {
            if pass == 0 {
                for j in 0..vectors {
                    if r.kind != 2 && !wanted[j] { continue; }
                    let mut temp = classbook.scalar(b)?;
                    for i in (0..per_word).rev() {
                        classes[j * stride + p + i] = (temp % r.classes) as u8;
                        temp /= r.classes;
                    }
                }
            }
            for _ in 0..per_word {
                if p >= partitions { break; }
                for j in 0..vectors {
                    if r.kind != 2 && !wanted[j] { continue; }
                    let class = classes[j * stride + p] as usize;
                    let book = r.books.get(class).map_or(-1, |row| row[pass]);
                    if book < 0 { continue; }
                    let offset = begin + p * psize;
                    let book = &books[book as usize];
                    if r.kind == 2 {
                        partition(book, b, psize, false, |i, v| {
                            let k = offset + i;
                            let ch = bundle[k % chans] as usize;
                            let at = k / chans;
                            if at < half { channels[ch].residue[at] = channels[ch].residue[at].saturating_add(v); }
                        })?;
                    } else {
                        let target = &mut channels[bundle[j] as usize].residue;
                        partition(book, b, psize, r.kind == 0, |i, v| {
                            let at = offset + i;
                            if at < half { target[at] = target[at].saturating_add(v); }
                        })?;
                    }
                }
                p += 1;
            }
        }
    }
    Some(())
}

/// The block size of an audio packet the decoder will take, from its first bits; None for one it drops.
fn blocksize(setup: &Setup, blocks: &[usize; 2], p: &Packet) -> Option<usize> {
    let head = p.head;
    let mut b = Bits { data: &head[..p.length.min(2)], at: 0 };
    if b.read(1)? != 0 { return None; }
    let mode = b.read(setup.mode_bits)? as usize;
    let &(long, _) = setup.modes.get(mode)?;
    if long {
        // The window flags must be in the packet; the first two bytes hold them when it has them.
        let needed = 1 + setup.mode_bits as usize + 2;
        if p.length * 8 < needed { return None; }
    }
    Some(blocks[long as usize])
}

/// TITLE, ARTIST and ALBUM from a comment header; None when it is not one.
fn comments(data: &[u8]) -> Option<[Option<String>; 3]> {
    if data.len() < 7 || &data[..7] != b"\x03vorbis" { return None; }
    let mut at = 7;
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
