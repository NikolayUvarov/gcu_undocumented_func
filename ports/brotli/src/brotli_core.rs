#![forbid(unsafe_code)]
//! Pure safe Rust (`#![no_std]` + `alloc`) RFC 7932 Brotli decoder and encoder core (`ports/brotli/`).

use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrotliError {
    NeedMoreInput,
    FormatReserved,
    FormatPrefixCode,
    FormatContextMap,
    FormatBlockLength,
    FormatPadding,
    FormatDistance,
    FormatTransform,
    FormatDictionary,
    DictionaryNotSet,
    InvalidArguments,
}

const fn build_lut0() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut b = 0usize;
    while b < 256 {
        t[b] = if b == 9 || b == 10 || b == 13 {
            4
        } else if b < 32 || b == 127 {
            0
        } else if b == 32 {
            8
        } else if b >= b'0' as usize && b <= b'9' as usize {
            44
        } else if b == b'A' as usize
            || b == b'E' as usize
            || b == b'I' as usize
            || b == b'O' as usize
            || b == b'U' as usize
        {
            48
        } else if b >= b'A' as usize && b <= b'Z' as usize {
            52
        } else if b == b'a' as usize
            || b == b'e' as usize
            || b == b'i' as usize
            || b == b'o' as usize
            || b == b'u' as usize
        {
            56
        } else if b >= b'a' as usize && b <= b'z' as usize {
            60
        } else if b == b'"' as usize || b == b'\'' as usize {
            16
        } else if b == b'%' as usize {
            20
        } else if b == b'(' as usize
            || b == b'<' as usize
            || b == b'[' as usize
            || b == b'{' as usize
        {
            24
        } else if b == b')' as usize
            || b == b'>' as usize
            || b == b']' as usize
            || b == b'}' as usize
        {
            28
        } else if b == b',' as usize || b == b':' as usize || b == b';' as usize {
            32
        } else if b == b'.' as usize {
            36
        } else if b == b'=' as usize {
            40
        } else if b < 127 {
            12
        } else if b < 192 {
            (b & 1) as u8
        } else {
            (2 + (b & 1)) as u8
        };
        b += 1;
    }
    t
}

const fn build_lut1() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut b = 0usize;
    while b < 256 {
        t[b] = if b <= 32 || b == 127 {
            0
        } else if (b >= b'0' as usize && b <= b'9' as usize)
            || (b >= b'A' as usize && b <= b'Z' as usize)
        {
            2
        } else if b >= b'a' as usize && b <= b'z' as usize {
            3
        } else if b < 127 {
            1
        } else if b < 224 {
            0
        } else {
            2
        };
        b += 1;
    }
    t
}

const fn build_lut2() -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut b = 0usize;
    while b < 256 {
        t[b] = if b == 0 {
            0
        } else if b <= 15 {
            1
        } else if b <= 63 {
            2
        } else if b <= 127 {
            3
        } else if b <= 191 {
            4
        } else if b <= 239 {
            5
        } else if b <= 254 {
            6
        } else {
            7
        };
        b += 1;
    }
    t
}

const LUT0: [u8; 256] = build_lut0();
const LUT1: [u8; 256] = build_lut1();
const LUT2: [u8; 256] = build_lut2();

#[inline]
pub fn literal_context_id(mode: u8, p1: u8, p2: u8) -> usize {
    match mode & 3 {
        0 => (p1 & 0x3f) as usize,
        1 => (p1 >> 2) as usize,
        2 => (LUT0[p1 as usize] | LUT1[p2 as usize]) as usize,
        _ => ((LUT2[p1 as usize] << 3) | LUT2[p2 as usize]) as usize,
    }
}

const CL_ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];

const INS_LEN_TABLE: [(u32, u8); 24] = [
    (0, 0),
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 1),
    (8, 1),
    (10, 2),
    (14, 2),
    (18, 3),
    (26, 3),
    (34, 4),
    (50, 4),
    (66, 5),
    (98, 5),
    (130, 6),
    (194, 7),
    (322, 8),
    (578, 9),
    (1090, 10),
    (2114, 12),
    (6210, 14),
    (22594, 24),
];

const COPY_LEN_TABLE: [(u32, u8); 24] = [
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 1),
    (12, 1),
    (14, 2),
    (18, 2),
    (22, 3),
    (30, 3),
    (38, 4),
    (54, 4),
    (70, 5),
    (102, 5),
    (134, 6),
    (198, 7),
    (326, 8),
    (582, 9),
    (1094, 10),
    (2118, 24),
];

const BLOCK_LEN_TABLE: [(u32, u8); 26] = [
    (1, 2),
    (5, 2),
    (9, 2),
    (13, 2),
    (17, 3),
    (25, 3),
    (33, 3),
    (41, 3),
    (49, 4),
    (65, 4),
    (81, 4),
    (97, 4),
    (113, 5),
    (145, 5),
    (177, 5),
    (209, 5),
    (241, 6),
    (305, 6),
    (369, 7),
    (497, 8),
    (753, 9),
    (1265, 10),
    (2289, 11),
    (4337, 12),
    (8433, 13),
    (16625, 24),
];

const CMD_RANGES: [(u8, u8, bool); 11] = [
    (0, 0, true),
    (0, 8, true),
    (0, 0, false),
    (0, 8, false),
    (8, 0, false),
    (8, 8, false),
    (0, 16, false),
    (16, 0, false),
    (8, 16, false),
    (16, 8, false),
    (16, 16, false),
];

pub const DICT_NDBITS: [u8; 25] = [
    0, 0, 0, 0, 10, 10, 11, 11, 10, 10, 10, 10, 10, 9, 9, 8, 7, 7, 8, 7, 7, 6, 6, 5, 5,
];

const fn build_dict_offsets() -> [usize; 26] {
    let mut off = [0usize; 26];
    let mut len = 0usize;
    while len <= 24 {
        let nwords = if len < 4 {
            0
        } else {
            1usize << (DICT_NDBITS[len] as usize)
        };
        off[len + 1] = off[len] + len * nwords;
        len += 1;
    }
    off
}

pub const DICT_OFFSETS: [usize; 26] = build_dict_offsets();
pub const DICT_TOTAL_BYTES: usize = DICT_OFFSETS[25];

#[derive(Clone, Copy)]
enum WordOp {
    Id,
    UpperFirst,
    UpperAll,
    TrimLeft(u8),
    TrimRight(u8),
}

fn ferment_step(buf: &mut [u8], pos: usize) -> usize {
    let b = buf[pos];
    if b < 192 {
        if b.is_ascii_lowercase() {
            buf[pos] = b ^ 32;
        }
        1
    } else if b < 224 {
        if pos + 1 < buf.len() {
            buf[pos + 1] ^= 32;
        }
        2
    } else {
        if pos + 2 < buf.len() {
            buf[pos + 2] ^= 5;
        }
        3
    }
}

fn transform_spec(id: usize) -> Result<(&'static [u8], WordOp, &'static [u8]), BrotliError> {
    use WordOp::{Id, TrimLeft, TrimRight, UpperAll, UpperFirst};
    let spec: (&'static [u8], WordOp, &'static [u8]) = match id {
        0 => (b"", Id, b""),
        1 => (b"", Id, b" "),
        2 => (b" ", Id, b" "),
        3 => (b"", TrimLeft(1), b""),
        4 => (b"", UpperFirst, b" "),
        5 => (b"", Id, b" the "),
        6 => (b" ", Id, b""),
        7 => (b"s ", Id, b" "),
        8 => (b"", Id, b" of "),
        9 => (b"", UpperFirst, b""),
        10 => (b"", Id, b" and "),
        11 => (b"", TrimLeft(2), b""),
        12 => (b"", TrimRight(1), b""),
        13 => (b", ", Id, b" "),
        14 => (b"", Id, b", "),
        15 => (b" ", UpperFirst, b" "),
        16 => (b"", Id, b" in "),
        17 => (b"", Id, b" to "),
        18 => (b"e ", Id, b" "),
        19 => (b"", Id, b"\""),
        20 => (b"", Id, b"."),
        21 => (b"", Id, b"\">"),
        22 => (b"", Id, b"\n"),
        23 => (b"", TrimRight(3), b""),
        24 => (b"", Id, b"]"),
        25 => (b"", Id, b" for "),
        26 => (b"", TrimLeft(3), b""),
        27 => (b"", TrimRight(2), b""),
        28 => (b"", Id, b" a "),
        29 => (b"", Id, b" that "),
        30 => (b" ", UpperFirst, b""),
        31 => (b"", Id, b". "),
        32 => (b".", Id, b""),
        33 => (b" ", Id, b", "),
        34 => (b"", TrimLeft(4), b""),
        35 => (b"", Id, b" with "),
        36 => (b"", Id, b"'"),
        37 => (b"", Id, b" from "),
        38 => (b"", Id, b" by "),
        39 => (b"", TrimLeft(5), b""),
        40 => (b"", TrimLeft(6), b""),
        41 => (b" the ", Id, b""),
        42 => (b"", TrimRight(4), b""),
        43 => (b"", Id, b". The "),
        44 => (b"", UpperAll, b""),
        45 => (b"", Id, b" on "),
        46 => (b"", Id, b" as "),
        47 => (b"", Id, b" is "),
        48 => (b"", TrimRight(7), b""),
        49 => (b"", TrimRight(1), b"ing "),
        50 => (b"", Id, b"\n\t"),
        51 => (b"", Id, b":"),
        52 => (b" ", Id, b". "),
        53 => (b"", Id, b"ed "),
        54 => (b"", TrimLeft(9), b""),
        55 => (b"", TrimLeft(7), b""),
        56 => (b"", TrimRight(6), b""),
        57 => (b"", Id, b"("),
        58 => (b"", UpperFirst, b", "),
        59 => (b"", TrimRight(8), b""),
        60 => (b"", Id, b" at "),
        61 => (b"", Id, b"ly "),
        62 => (b" the ", Id, b" of "),
        63 => (b"", TrimRight(5), b""),
        64 => (b"", TrimRight(9), b""),
        65 => (b" ", UpperFirst, b", "),
        66 => (b"", UpperFirst, b"\""),
        67 => (b".", Id, b"("),
        68 => (b"", UpperAll, b" "),
        69 => (b"", UpperFirst, b"\">"),
        70 => (b"", Id, b"=\""),
        71 => (b" ", Id, b"."),
        72 => (b".com/", Id, b""),
        73 => (b" the ", Id, b" of the "),
        74 => (b"", UpperFirst, b"'"),
        75 => (b"", Id, b". This "),
        76 => (b"", Id, b","),
        77 => (b".", Id, b" "),
        78 => (b"", UpperFirst, b"("),
        79 => (b"", UpperFirst, b"."),
        80 => (b"", Id, b" not "),
        81 => (b" ", Id, b"=\""),
        82 => (b"", Id, b"er "),
        83 => (b" ", UpperAll, b" "),
        84 => (b"", Id, b"al "),
        85 => (b" ", UpperAll, b""),
        86 => (b"", Id, b"='"),
        87 => (b"", UpperAll, b"\""),
        88 => (b"", UpperFirst, b". "),
        89 => (b" ", Id, b"("),
        90 => (b"", Id, b"ful "),
        91 => (b" ", UpperFirst, b". "),
        92 => (b"", Id, b"ive "),
        93 => (b"", Id, b"less "),
        94 => (b"", UpperAll, b"'"),
        95 => (b"", Id, b"est "),
        96 => (b" ", UpperFirst, b"."),
        97 => (b"", UpperAll, b"\">"),
        98 => (b" ", Id, b"='"),
        99 => (b"", UpperFirst, b","),
        100 => (b"", Id, b"ize "),
        101 => (b"", UpperAll, b"."),
        102 => (b"\xc2\xa0", Id, b""),
        103 => (b" ", Id, b","),
        104 => (b"", UpperFirst, b"=\""),
        105 => (b"", UpperAll, b"=\""),
        106 => (b"", Id, b"ous "),
        107 => (b"", UpperAll, b", "),
        108 => (b"", UpperFirst, b"='"),
        109 => (b" ", UpperFirst, b","),
        110 => (b" ", UpperAll, b"=\""),
        111 => (b" ", UpperAll, b", "),
        112 => (b"", UpperAll, b","),
        113 => (b"", UpperAll, b"("),
        114 => (b"", UpperAll, b". "),
        115 => (b" ", UpperAll, b"."),
        116 => (b"", UpperAll, b"='"),
        117 => (b" ", UpperAll, b". "),
        118 => (b" ", UpperFirst, b"=\""),
        119 => (b" ", UpperAll, b"='"),
        120 => (b" ", UpperFirst, b"='"),
        _ => return Err(BrotliError::FormatTransform),
    };
    Ok(spec)
}

pub fn apply_dictionary_word(
    dict: &[u8],
    copy_len: usize,
    word_id: usize,
    out: &mut Vec<u8>,
) -> Result<usize, BrotliError> {
    if !(4..=24).contains(&copy_len) {
        return Err(BrotliError::FormatDictionary);
    }
    if dict.len() < DICT_TOTAL_BYTES {
        return Err(BrotliError::DictionaryNotSet);
    }
    let ndbits = DICT_NDBITS[copy_len] as usize;
    let nwords = 1usize << ndbits;
    let idx = word_id & (nwords - 1);
    let transform_id = word_id >> ndbits;
    let (prefix, op, suffix) = transform_spec(transform_id)?;
    let start = DICT_OFFSETS[copy_len] + idx * copy_len;
    let base = &dict[start..start + copy_len];

    let before = out.len();
    out.extend_from_slice(prefix);
    match op {
        WordOp::Id => out.extend_from_slice(base),
        WordOp::TrimLeft(k) => {
            let k = (k as usize).min(base.len());
            out.extend_from_slice(&base[k..]);
        }
        WordOp::TrimRight(k) => {
            let keep = base.len().saturating_sub(k as usize);
            out.extend_from_slice(&base[..keep]);
        }
        WordOp::UpperFirst => {
            let mut tmp = [0u8; 24];
            tmp[..copy_len].copy_from_slice(base);
            if copy_len > 0 {
                ferment_step(&mut tmp[..copy_len], 0);
            }
            out.extend_from_slice(&tmp[..copy_len]);
        }
        WordOp::UpperAll => {
            let mut tmp = [0u8; 24];
            tmp[..copy_len].copy_from_slice(base);
            let mut pos = 0usize;
            while pos < copy_len {
                pos += ferment_step(&mut tmp[..copy_len], pos);
            }
            out.extend_from_slice(&tmp[..copy_len]);
        }
    }
    out.extend_from_slice(suffix);
    Ok(out.len() - before)
}

// ============================================================================
// LSB-first Bit Reader & Canonical Prefix Tree
// ============================================================================

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    #[inline]
    fn total_bits(&self) -> usize {
        self.data.len() * 8
    }

    #[inline]
    fn read_bit(&mut self) -> Result<u32, BrotliError> {
        if self.bit_pos >= self.total_bits() {
            return Err(BrotliError::NeedMoreInput);
        }
        let byte = self.data[self.bit_pos >> 3];
        let bit = ((byte >> (self.bit_pos & 7)) & 1) as u32;
        self.bit_pos += 1;
        Ok(bit)
    }

    fn read_bits(&mut self, count: u8) -> Result<u32, BrotliError> {
        if count == 0 {
            return Ok(0);
        }
        if self.bit_pos + (count as usize) > self.total_bits() {
            return Err(BrotliError::NeedMoreInput);
        }
        let mut val = 0u32;
        for i in 0..count {
            let byte = self.data[self.bit_pos >> 3];
            let bit = ((byte >> (self.bit_pos & 7)) & 1) as u32;
            val |= bit << i;
            self.bit_pos += 1;
        }
        Ok(val)
    }

    fn align_zero_padded(&mut self) -> Result<(), BrotliError> {
        while (self.bit_pos & 7) != 0 {
            if self.read_bit()? != 0 {
                return Err(BrotliError::FormatPadding);
            }
        }
        Ok(())
    }

    fn read_raw_bytes(&mut self, n: usize) -> Result<&'a [u8], BrotliError> {
        self.align_zero_padded()?;
        let byte_pos = self.bit_pos >> 3;
        if byte_pos + n > self.data.len() {
            return Err(BrotliError::NeedMoreInput);
        }
        self.bit_pos += n * 8;
        Ok(&self.data[byte_pos..byte_pos + n])
    }
}

#[derive(Clone)]
struct PrefixTree {
    single_sym: Option<u16>,
    /// Fast lookup table indexed by `bits` (up to 15 bits, reversed):
    /// Instead of a 32768-entry table per tree, use a compact binary trie of `(left, right)`.
    nodes: Vec<[i32; 2]>,
}

impl PrefixTree {
    fn single(sym: u16) -> Self {
        Self {
            single_sym: Some(sym),
            nodes: Vec::new(),
        }
    }

    fn from_lengths(lengths: &[u8]) -> Result<Self, BrotliError> {
        let mut counts = [0u32; 16];
        let mut last_sym = 0u16;
        let mut nz = 0u32;
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 15 {
                return Err(BrotliError::FormatPrefixCode);
            }
            if len > 0 {
                counts[len as usize] += 1;
                last_sym = sym as u16;
                nz += 1;
            }
        }
        if nz == 0 {
            return Err(BrotliError::FormatPrefixCode);
        }
        if nz == 1 {
            if counts[1] != 1 {
                return Err(BrotliError::FormatPrefixCode);
            }
            // Wait: a 1-symbol tree with length 1 is NOT valid Kraft sum unless single_sym (length 0);
            // callers with 1 symbol use PrefixTree::single(last_sym).
        }
        let mut kraft = 0u32;
        for bits in 1..=15 {
            kraft += counts[bits] << (15 - bits);
        }
        if kraft != 32768 {
            return Err(BrotliError::FormatPrefixCode);
        }

        let mut next_code = [0u32; 16];
        let mut code = 0u32;
        for bits in 1..=15 {
            code = (code + counts[bits - 1]) << 1;
            next_code[bits] = code;
        }

        let mut nodes = vec![[-1i32, -1i32]];
        for (sym, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let c = next_code[len as usize];
            next_code[len as usize] += 1;
            let mut cur = 0usize;
            for shift in (0..len).rev() {
                let bit = ((c >> shift) & 1) as usize;
                if shift == 0 {
                    if nodes[cur][bit] != -1 {
                        return Err(BrotliError::FormatPrefixCode);
                    }
                    nodes[cur][bit] = -2 - (sym as i32);
                } else {
                    if nodes[cur][bit] < -1 {
                        return Err(BrotliError::FormatPrefixCode);
                    }
                    if nodes[cur][bit] == -1 {
                        let next_idx = nodes.len() as i32;
                        nodes.push([-1, -1]);
                        nodes[cur][bit] = next_idx;
                    }
                    cur = nodes[cur][bit] as usize;
                }
            }
        }
        let _ = last_sym;
        Ok(Self {
            single_sym: None,
            nodes,
        })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, BrotliError> {
        if let Some(sym) = self.single_sym {
            return Ok(sym);
        }
        let mut cur = 0usize;
        loop {
            let bit = br.read_bit()? as usize;
            let next = self.nodes[cur][bit];
            if next <= -2 {
                return Ok((-2 - next) as u16);
            }
            if next < 0 {
                return Err(BrotliError::FormatPrefixCode);
            }
            cur = next as usize;
        }
    }
}

fn alphabet_bit_width(alphabet_size: usize) -> u8 {
    if alphabet_size <= 1 {
        0
    } else {
        (usize::BITS - (alphabet_size - 1).leading_zeros()) as u8
    }
}

fn read_cl_cl_vlc(br: &mut BitReader<'_>) -> Result<u8, BrotliError> {
    let b0 = br.read_bit()?;
    let b1 = br.read_bit()?;
    match (b1 << 1) | b0 {
        0b00 => Ok(0),
        0b01 => Ok(4),
        0b10 => Ok(3),
        _ => {
            let b2 = br.read_bit()?;
            if b2 == 0 {
                Ok(2)
            } else {
                let b3 = br.read_bit()?;
                if b3 == 0 {
                    Ok(1)
                } else {
                    Ok(5)
                }
            }
        }
    }
}

fn read_prefix_tree(br: &mut BitReader<'_>, alphabet_size: usize) -> Result<PrefixTree, BrotliError> {
    if alphabet_size == 0 {
        return Err(BrotliError::FormatPrefixCode);
    }
    let h_skip = br.read_bits(2)?;
    if h_skip == 1 {
        let nsym = (br.read_bits(2)? as usize) + 1;
        let abits = alphabet_bit_width(alphabet_size);
        let mut syms = [0u16; 4];
        for i in 0..nsym {
            let s = br.read_bits(abits)?;
            if (s as usize) >= alphabet_size {
                return Err(BrotliError::FormatPrefixCode);
            }
            for prev in &syms[..i] {
                if *prev == s as u16 {
                    return Err(BrotliError::FormatPrefixCode);
                }
            }
            syms[i] = s as u16;
        }
        if nsym == 1 {
            return Ok(PrefixTree::single(syms[0]));
        }
        let mut lengths = vec![0u8; alphabet_size];
        match nsym {
            2 => {
                lengths[syms[0] as usize] = 1;
                lengths[syms[1] as usize] = 1;
            }
            3 => {
                lengths[syms[0] as usize] = 1;
                lengths[syms[1] as usize] = 2;
                lengths[syms[2] as usize] = 2;
            }
            _ => {
                let tree_sel = br.read_bit()?;
                if tree_sel == 0 {
                    for &s in &syms[..4] {
                        lengths[s as usize] = 2;
                    }
                } else {
                    lengths[syms[0] as usize] = 1;
                    lengths[syms[1] as usize] = 2;
                    lengths[syms[2] as usize] = 3;
                    lengths[syms[3] as usize] = 3;
                }
            }
        }
        return PrefixTree::from_lengths(&lengths);
    }

    let mut cl_lengths = [0u8; 18];
    let mut space: i32 = 32;
    let mut num_codes = 0usize;
    let mut unique_sym = 0u16;
    for &cl_sym in &CL_ORDER[h_skip as usize..] {
        let v = read_cl_cl_vlc(br)?;
        cl_lengths[cl_sym] = v;
        if v != 0 {
            unique_sym = cl_sym as u16;
            num_codes += 1;
            space -= 32 >> v;
            if space <= 0 {
                break;
            }
        }
    }
    if num_codes == 0 || (num_codes > 1 && space != 0) {
        return Err(BrotliError::FormatPrefixCode);
    }
    let cl_tree = if num_codes == 1 {
        PrefixTree::single(unique_sym)
    } else {
        PrefixTree::from_lengths(&cl_lengths)?
    };

    let mut lengths = vec![0u8; alphabet_size];
    let mut symbol = 0usize;
    let mut prev_code_len = 8u8;
    let mut repeat = 0usize;
    let mut repeat_code_len = 0u8;
    let mut sym_space: i32 = 32768;

    while symbol < alphabet_size && sym_space > 0 {
        let code_len = cl_tree.decode(br)? as u8;
        if code_len < 16 {
            repeat = 0;
            lengths[symbol] = code_len;
            symbol += 1;
            if code_len != 0 {
                prev_code_len = code_len;
                sym_space -= 32768 >> code_len;
            }
        } else {
            let extra_bits = code_len - 14;
            let new_len = if code_len == 16 { prev_code_len } else { 0 };
            if repeat_code_len != new_len {
                repeat = 0;
                repeat_code_len = new_len;
            }
            let old_repeat = repeat;
            if repeat > 0 {
                repeat = (repeat - 2) << extra_bits;
            }
            repeat += (br.read_bits(extra_bits)? as usize) + 3;
            let delta = repeat - old_repeat;
            if symbol + delta > alphabet_size {
                return Err(BrotliError::FormatPrefixCode);
            }
            for slot in &mut lengths[symbol..symbol + delta] {
                *slot = repeat_code_len;
            }
            if repeat_code_len != 0 {
                sym_space -= (delta as i32) * (32768 >> repeat_code_len);
            }
            symbol += delta;
        }
    }
    if sym_space != 0 {
        return Err(BrotliError::FormatPrefixCode);
    }
    PrefixTree::from_lengths(&lengths)
}

fn read_var_count_1_to_256(br: &mut BitReader<'_>) -> Result<usize, BrotliError> {
    if br.read_bit()? == 0 {
        return Ok(1);
    }
    let nbits = br.read_bits(3)? as u8;
    if nbits == 0 {
        return Ok(2);
    }
    let extra = br.read_bits(nbits)? as usize;
    Ok(1 + (1usize << nbits) + extra)
}

fn read_block_length(br: &mut BitReader<'_>, tree: &PrefixTree) -> Result<u32, BrotliError> {
    let code = tree.decode(br)? as usize;
    if code >= BLOCK_LEN_TABLE.len() {
        return Err(BrotliError::FormatBlockLength);
    }
    let (base, extra) = BLOCK_LEN_TABLE[code];
    Ok(base + br.read_bits(extra)?)
}

fn inverse_mtf(v: &mut [u8]) {
    let mut mtf = [0u8; 256];
    for (i, slot) in mtf.iter_mut().enumerate() {
        *slot = i as u8;
    }
    for item in v.iter_mut() {
        let idx = *item as usize;
        let val = mtf[idx];
        *item = val;
        let mut j = idx;
        while j > 0 {
            mtf[j] = mtf[j - 1];
            j -= 1;
        }
        mtf[0] = val;
    }
}

fn read_context_map(
    br: &mut BitReader<'_>,
    map_size: usize,
) -> Result<(usize, Vec<u8>), BrotliError> {
    let ntrees = read_var_count_1_to_256(br)?;
    let mut cmap = vec![0u8; map_size];
    if ntrees == 1 {
        return Ok((1, cmap));
    }
    let use_rle = br.read_bit()? != 0;
    let rlemax = if use_rle {
        (br.read_bits(4)? as usize) + 1
    } else {
        0
    };
    let tree = read_prefix_tree(br, ntrees + rlemax)?;
    let mut i = 0usize;
    while i < map_size {
        let code = tree.decode(br)? as usize;
        if code == 0 {
            cmap[i] = 0;
            i += 1;
        } else if code <= rlemax {
            let reps = (1usize << code) + (br.read_bits(code as u8)? as usize);
            if i + reps > map_size {
                return Err(BrotliError::FormatContextMap);
            }
            for slot in &mut cmap[i..i + reps] {
                *slot = 0;
            }
            i += reps;
        } else {
            cmap[i] = (code - rlemax) as u8;
            i += 1;
        }
    }
    if br.read_bit()? != 0 {
        inverse_mtf(&mut cmap);
    }
    Ok((ntrees, cmap))
}

struct BlockSwitch {
    nbltypes: usize,
    type_tree: Option<PrefixTree>,
    len_tree: Option<PrefixTree>,
    cur_type: usize,
    prev_type: usize,
    rem_len: u32,
}

impl BlockSwitch {
    fn read(br: &mut BitReader<'_>) -> Result<Self, BrotliError> {
        let nbltypes = read_var_count_1_to_256(br)?;
        if nbltypes == 1 {
            return Ok(Self {
                nbltypes: 1,
                type_tree: None,
                len_tree: None,
                cur_type: 0,
                prev_type: 1,
                rem_len: u32::MAX,
            });
        }
        let type_tree = read_prefix_tree(br, nbltypes + 2)?;
        let len_tree = read_prefix_tree(br, 26)?;
        let rem_len = read_block_length(br, &len_tree)?;
        Ok(Self {
            nbltypes,
            type_tree: Some(type_tree),
            len_tree: Some(len_tree),
            cur_type: 0,
            prev_type: 1,
            rem_len,
        })
    }

    #[inline]
    fn step(&mut self, br: &mut BitReader<'_>) -> Result<usize, BrotliError> {
        if self.nbltypes > 1 {
            if self.rem_len == 0 {
                let tt = self.type_tree.as_ref().ok_or(BrotliError::FormatBlockLength)?;
                let lt = self.len_tree.as_ref().ok_or(BrotliError::FormatBlockLength)?;
                let code = tt.decode(br)? as usize;
                let next_type = match code {
                    0 => self.prev_type,
                    1 => (self.cur_type + 1) % self.nbltypes,
                    c => (c - 2) % self.nbltypes,
                };
                self.prev_type = self.cur_type;
                self.cur_type = next_type;
                self.rem_len = read_block_length(br, lt)?;
            }
            self.rem_len -= 1;
        }
        Ok(self.cur_type)
    }
}

fn read_wbits(br: &mut BitReader<'_>, large_window: bool) -> Result<u32, BrotliError> {
    if br.read_bit()? == 0 {
        return Ok(16);
    }
    let n = br.read_bits(3)?;
    if n != 0 {
        return Ok(17 + n);
    }
    let m = br.read_bits(3)?;
    if m == 1 {
        if large_window {
            return Ok(30);
        }
        return Err(BrotliError::FormatReserved);
    }
    if m != 0 {
        Ok(8 + m)
    } else {
        Ok(17)
    }
}

pub fn decode_brotli_full(
    src: &[u8],
    custom_dict: Option<&[u8]>,
    large_window: bool,
) -> Result<(Vec<u8>, usize), BrotliError> {
    let mut br = BitReader::new(src);
    let wbits = read_wbits(&mut br, large_window)?;
    let max_window = (1usize << wbits).saturating_sub(16);
    let mut out = Vec::new();
    let mut dist_rb: [isize; 4] = [4, 11, 15, 16];

    loop {
        let is_last = br.read_bit()? != 0;
        if is_last && br.read_bit()? != 0 {
            br.align_zero_padded()?;
            return Ok((out, br.bit_pos >> 3));
        }

        let mnibbles_code = br.read_bits(2)?;
        if mnibbles_code == 3 {
            if br.read_bit()? != 0 {
                return Err(BrotliError::FormatReserved);
            }
            let mskip_bytes = br.read_bits(2)? as usize;
            let mut mskip_len = 0usize;
            if mskip_bytes > 0 {
                let mut raw = 0usize;
                for i in 0..mskip_bytes {
                    let b = br.read_bits(8)? as usize;
                    if i + 1 == mskip_bytes && b == 0 {
                        return Err(BrotliError::FormatReserved);
                    }
                    raw |= b << (i * 8);
                }
                mskip_len = raw + 1;
            }
            let _ = br.read_raw_bytes(mskip_len)?;
            if is_last {
                br.align_zero_padded()?;
                return Ok((out, br.bit_pos >> 3));
            }
            continue;
        }

        let mnibbles = (mnibbles_code + 4) as u8;
        let mut mlen_minus_1 = 0usize;
        for nib in 0..mnibbles {
            let v = br.read_bits(4)? as usize;
            if mnibbles > 4 && nib + 1 == mnibbles && v == 0 {
                return Err(BrotliError::FormatReserved);
            }
            mlen_minus_1 |= v << (nib * 4);
        }
        let mlen = mlen_minus_1 + 1;

        if !is_last && br.read_bit()? != 0 {
            let raw = br.read_raw_bytes(mlen)?;
            out.extend_from_slice(raw);
            continue;
        }

        let mut bsw_l = BlockSwitch::read(&mut br)?;
        let mut bsw_i = BlockSwitch::read(&mut br)?;
        let mut bsw_d = BlockSwitch::read(&mut br)?;

        let npostfix = br.read_bits(2)? as u32;
        let ndirect = (br.read_bits(4)? as usize) << npostfix;
        let postfix_mask = (1usize << npostfix) - 1;

        let mut cmodes = Vec::with_capacity(bsw_l.nbltypes);
        for _ in 0..bsw_l.nbltypes {
            cmodes.push(br.read_bits(2)? as u8);
        }

        let (ntrees_l, cmap_l) = read_context_map(&mut br, bsw_l.nbltypes * 64)?;
        let (ntrees_d, cmap_d) = read_context_map(&mut br, bsw_d.nbltypes * 4)?;

        let mut trees_l = Vec::with_capacity(ntrees_l);
        for _ in 0..ntrees_l {
            trees_l.push(read_prefix_tree(&mut br, 256)?);
        }
        let mut trees_i = Vec::with_capacity(bsw_i.nbltypes);
        for _ in 0..bsw_i.nbltypes {
            trees_i.push(read_prefix_tree(&mut br, 704)?);
        }
        let dist_alphabet = 16 + ndirect + (48usize << npostfix);
        let mut trees_d = Vec::with_capacity(ntrees_d);
        for _ in 0..ntrees_d {
            trees_d.push(read_prefix_tree(&mut br, dist_alphabet)?);
        }

        let mut meta_written = 0usize;
        while meta_written < mlen {
            let itype = bsw_i.step(&mut br)?;
            let cmd_code = trees_i[itype].decode(&mut br)? as usize;
            if cmd_code >= 704 {
                return Err(BrotliError::FormatPrefixCode);
            }
            let range_idx = cmd_code >> 6;
            let (ins_hi, copy_hi, implicit_zero_dist) = CMD_RANGES[range_idx];
            let ins_code = (ins_hi as usize) + ((cmd_code >> 3) & 7);
            let copy_code = (copy_hi as usize) + (cmd_code & 7);

            let (ins_base, ins_extra) = INS_LEN_TABLE[ins_code];
            let ins_add = br.read_bits(ins_extra)?;
            let (copy_base, copy_extra) = COPY_LEN_TABLE[copy_code];
            let copy_add = br.read_bits(copy_extra)?;

            let ins_len = (ins_base + ins_add) as usize;
            let copy_len = (copy_base + copy_add) as usize;

            if meta_written + ins_len > mlen {
                return Err(BrotliError::FormatBlockLength);
            }

            for _ in 0..ins_len {
                let ltype = bsw_l.step(&mut br)?;
                let p1 = out.last().copied().unwrap_or(0);
                let p2 = if out.len() >= 2 { out[out.len() - 2] } else { 0 };
                let cid = literal_context_id(cmodes[ltype], p1, p2);
                let tree_idx = cmap_l[ltype * 64 + cid] as usize;
                let lit = trees_l[tree_idx].decode(&mut br)? as u8;
                out.push(lit);
            }
            meta_written += ins_len;
            if meta_written == mlen {
                break;
            }

            let mut dist_is_zero_code = implicit_zero_dist;
            let distance: usize = if implicit_zero_dist {
                if dist_rb[0] <= 0 {
                    return Err(BrotliError::FormatDistance);
                }
                dist_rb[0] as usize
            } else {
                let dtype = bsw_d.step(&mut br)?;
                let dctx = if copy_len > 4 { 3 } else { copy_len - 2 };
                let dtree_idx = cmap_d[dtype * 4 + dctx] as usize;
                let dsym = trees_d[dtree_idx].decode(&mut br)? as usize;
                if dsym == 0 {
                    dist_is_zero_code = true;
                }
                let resolved: isize = match dsym {
                    0 => dist_rb[0],
                    1 => dist_rb[1],
                    2 => dist_rb[2],
                    3 => dist_rb[3],
                    4 => dist_rb[0] - 1,
                    5 => dist_rb[0] + 1,
                    6 => dist_rb[0] - 2,
                    7 => dist_rb[0] + 2,
                    8 => dist_rb[0] - 3,
                    9 => dist_rb[0] + 3,
                    10 => dist_rb[1] - 1,
                    11 => dist_rb[1] + 1,
                    12 => dist_rb[1] - 2,
                    13 => dist_rb[1] + 2,
                    14 => dist_rb[1] - 3,
                    15 => dist_rb[1] + 3,
                    s if s < 16 + ndirect => (s - 15) as isize,
                    s => {
                        let d = s - 16 - ndirect;
                        let postfix = d & postfix_mask;
                        let hcode = d >> npostfix;
                        let ndistbits = 1 + (hcode >> 1);
                        if ndistbits > 24 {
                            return Err(BrotliError::FormatDistance);
                        }
                        let offset = ((2 + (hcode & 1)) << ndistbits) - 4;
                        let extra = br.read_bits(ndistbits as u8)? as usize;
                        (((offset + extra) << npostfix) + postfix + ndirect + 1) as isize
                    }
                };
                if resolved <= 0 {
                    return Err(BrotliError::FormatDistance);
                }
                resolved as usize
            };

            let max_allowed = out.len().min(max_window);
            if distance <= max_allowed {
                if !dist_is_zero_code {
                    dist_rb[3] = dist_rb[2];
                    dist_rb[2] = dist_rb[1];
                    dist_rb[1] = dist_rb[0];
                    dist_rb[0] = distance as isize;
                }
                if meta_written + copy_len > mlen {
                    return Err(BrotliError::FormatBlockLength);
                }
                let start = out.len() - distance;
                for i in 0..copy_len {
                    let b = out[start + i];
                    out.push(b);
                }
                meta_written += copy_len;
            } else {
                let dict = custom_dict.ok_or(BrotliError::DictionaryNotSet)?;
                let word_id = distance - max_allowed - 1;
                let produced = apply_dictionary_word(dict, copy_len, word_id, &mut out)?;
                if meta_written + produced > mlen {
                    return Err(BrotliError::FormatBlockLength);
                }
                meta_written += produced;
            }
        }

        if is_last {
            br.align_zero_padded()?;
            return Ok((out, br.bit_pos >> 3));
        }
    }
}

// ============================================================================
// LSB-first Bit Writer & RFC 7932 Encoder
// ============================================================================

struct BitWriter {
    bytes: Vec<u8>,
    bit_pos: usize,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            bit_pos: 0,
        }
    }

    #[inline]
    fn write_bit(&mut self, bit: u32) {
        let byte_idx = self.bit_pos >> 3;
        if byte_idx >= self.bytes.len() {
            self.bytes.push(0);
        }
        if (bit & 1) != 0 {
            self.bytes[byte_idx] |= 1u8 << (self.bit_pos & 7);
        }
        self.bit_pos += 1;
    }

    fn write_bits(&mut self, val: u32, count: u8) {
        for i in 0..count {
            self.write_bit((val >> i) & 1);
        }
    }

    fn write_code_msb(&mut self, code: u32, len: u8) {
        for shift in (0..len).rev() {
            self.write_bit((code >> shift) & 1);
        }
    }

    fn align_zero(&mut self) {
        while (self.bit_pos & 7) != 0 {
            self.write_bit(0);
        }
    }

    fn write_raw_bytes(&mut self, slice: &[u8]) {
        self.align_zero();
        self.bytes.extend_from_slice(slice);
        self.bit_pos = self.bytes.len() * 8;
    }
}

fn write_wbits(bw: &mut BitWriter, lgwin: u32) {
    let w = lgwin.clamp(10, 24);
    if w == 16 {
        bw.write_bit(0);
    } else if w >= 18 {
        bw.write_bit(1);
        bw.write_bits(w - 17, 3);
    } else if w == 17 {
        bw.write_bits(0b000_000_1, 7);
    } else {
        bw.write_bit(1);
        bw.write_bits(0, 3);
        bw.write_bits(w - 8, 3);
    }
}

/// Build depth-limited (`1..=max_bits`) canonical Huffman code lengths satisfying
/// `\sum 2^{max_bits - L_i} == 2^{max_bits}` for `>= 2` active symbols.
fn build_canonical_lengths(freqs: &[u32], max_bits: u8) -> Vec<u8> {
    let mut active: Vec<(u32, usize)> = freqs
        .iter()
        .enumerate()
        .filter_map(|(i, &f)| if f > 0 { Some((f, i)) } else { None })
        .collect();
    let mut lengths = vec![0u8; freqs.len()];
    if active.is_empty() {
        return lengths;
    }
    if active.len() == 1 {
        return lengths;
    }

    // Sort ascending by frequency, tie-breaking by symbol index.
    active.sort_unstable();

    // Standard two-queue Huffman tree construction to obtain unconstrained depths.
    let n = active.len();
    let mut parent = vec![usize::MAX; 2 * n - 1];
    let mut weights = Vec::with_capacity(2 * n - 1);
    for &(f, _) in &active {
        weights.push(u64::from(f));
    }
    let mut leaf_pos = 0usize;
    let mut int_pos = n;
    for _ in 0..(n - 1) {
        let a = if int_pos < weights.len()
            && (leaf_pos >= n || weights[int_pos] < weights[leaf_pos])
        {
            let idx = int_pos;
            int_pos += 1;
            idx
        } else {
            let idx = leaf_pos;
            leaf_pos += 1;
            idx
        };
        let b = if int_pos < weights.len()
            && (leaf_pos >= n || weights[int_pos] < weights[leaf_pos])
        {
            let idx = int_pos;
            int_pos += 1;
            idx
        } else {
            let idx = leaf_pos;
            leaf_pos += 1;
            idx
        };
        let new_node = weights.len();
        weights.push(weights[a] + weights[b]);
        parent.push(usize::MAX);
        parent[a] = new_node;
        parent[b] = new_node;
    }

    let mut depths = vec![0u8; n];
    for i in 0..n {
        let mut d = 0u8;
        let mut cur = i;
        while parent[cur] != usize::MAX {
            d = d.saturating_add(1);
            cur = parent[cur];
        }
        depths[i] = d.clamp(1, max_bits);
    }

    // Enforce exact Kraft sum `target = 1 << max_bits`.
    let target = 1i32 << max_bits;
    let mut kraft: i32 = depths.iter().map(|&d| 1i32 << (max_bits - d)).sum();

    // If clamping deep leaves caused `kraft > target`, lengthen higher-depth codes first.
    while kraft > target {
        // Pick the least-frequent symbol with `depth < max_bits` (prefer largest depth < max_bits).
        let mut best: Option<usize> = None;
        for i in 0..n {
            if depths[i] < max_bits {
                if let Some(b) = best {
                    if depths[i] > depths[b] {
                        best = Some(i);
                    }
                } else {
                    best = Some(i);
                }
            }
        }
        let Some(idx) = best else {
            break;
        };
        let old_w = 1i32 << (max_bits - depths[idx]);
        depths[idx] += 1;
        let new_w = 1i32 << (max_bits - depths[idx]);
        kraft -= old_w - new_w;
    }

    // If `kraft < target`, shorten most-frequent symbols whose shortening doesn't overshoot.
    while kraft < target {
        let rem = target - kraft;
        let mut picked = None;
        for i in (0..n).rev() {
            if depths[i] > 1 {
                let gain = 1i32 << (max_bits - depths[i]);
                if gain <= rem {
                    picked = Some(i);
                    break;
                }
            }
        }
        let Some(idx) = picked else {
            break;
        };
        let gain = 1i32 << (max_bits - depths[idx]);
        depths[idx] -= 1;
        kraft += gain;
    }

    for (i, &(_, sym)) in active.iter().enumerate() {
        lengths[sym] = depths[i];
    }
    lengths
}

fn build_canonical_codes(lengths: &[u8]) -> Vec<u32> {
    let mut counts = [0u32; 16];
    for &l in lengths {
        if l > 0 {
            counts[l as usize] += 1;
        }
    }
    let mut next_code = [0u32; 16];
    let mut code = 0u32;
    for bits in 1..=15 {
        code = (code + counts[bits - 1]) << 1;
        next_code[bits] = code;
    }
    let mut codes = vec![0u32; lengths.len()];
    for (sym, &l) in lengths.iter().enumerate() {
        if l > 0 {
            codes[sym] = next_code[l as usize];
            next_code[l as usize] += 1;
        }
    }
    codes
}

fn write_cl_cl_vlc(bw: &mut BitWriter, v: u8) {
    match v {
        0 => bw.write_bits(0b00, 2),
        1 => bw.write_bits(0b0111, 4),
        2 => bw.write_bits(0b011, 3),
        3 => bw.write_bits(0b10, 2),
        4 => bw.write_bits(0b01, 2),
        _ => bw.write_bits(0b1111, 4),
    }
}

/// Emit a simple (`<= 4` symbols) or complex (`>= 5` symbols) RFC 7932 prefix tree and return
/// `(lengths, codes)` matching the exact tree written to `bw`.
fn write_prefix_tree(bw: &mut BitWriter, freqs: &[u32], alphabet_size: usize) -> (Vec<u8>, Vec<u32>) {
    let mut active: Vec<(u32, usize)> = freqs[..alphabet_size]
        .iter()
        .enumerate()
        .filter_map(|(i, &f)| if f > 0 { Some((f, i)) } else { None })
        .collect();

    let abits = alphabet_bit_width(alphabet_size);
    if active.len() <= 4 {
        bw.write_bits(1, 2); // H_SKIP = 1 (simple prefix code)
        let mut lengths = vec![0u8; alphabet_size];
        if active.is_empty() {
            bw.write_bits(0, 2);
            bw.write_bits(0, abits);
            return (lengths, vec![0u32; alphabet_size]);
        }
        if active.len() == 1 {
            bw.write_bits(0, 2);
            bw.write_bits(active[0].1 as u32, abits);
            return (lengths, vec![0u32; alphabet_size]);
        }
        if active.len() == 2 {
            let mut s0 = active[0].1;
            let mut s1 = active[1].1;
            if s0 > s1 {
                core::mem::swap(&mut s0, &mut s1);
            }
            bw.write_bits(1, 2);
            bw.write_bits(s0 as u32, abits);
            bw.write_bits(s1 as u32, abits);
            lengths[s0] = 1;
            lengths[s1] = 1;
            let codes = build_canonical_codes(&lengths);
            return (lengths, codes);
        }
        if active.len() == 3 {
            // Most frequent symbol gets length 1; other two sorted ascending get length 2.
            active.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let s0 = active[0].1;
            let mut s1 = active[1].1;
            let mut s2 = active[2].1;
            if s1 > s2 {
                core::mem::swap(&mut s1, &mut s2);
            }
            bw.write_bits(2, 2);
            bw.write_bits(s0 as u32, abits);
            bw.write_bits(s1 as u32, abits);
            bw.write_bits(s2 as u32, abits);
            lengths[s0] = 1;
            lengths[s1] = 2;
            lengths[s2] = 2;
            let codes = build_canonical_codes(&lengths);
            return (lengths, codes);
        }
        // 4 symbols: TREE_SELECT = 0 (all 4 length 2, sorted ascending) or TREE_SELECT = 1.
        active.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let sum_all: u32 = active.iter().map(|x| x.0).sum();
        let cost_flat = 2 * sum_all;
        let cost_skew = active[0].0 + 2 * active[1].0 + 3 * (active[2].0 + active[3].0);
        bw.write_bits(3, 2);
        if cost_skew < cost_flat {
            let s0 = active[0].1;
            let s1 = active[1].1;
            let mut s2 = active[2].1;
            let mut s3 = active[3].1;
            if s2 > s3 {
                core::mem::swap(&mut s2, &mut s3);
            }
            bw.write_bits(s0 as u32, abits);
            bw.write_bits(s1 as u32, abits);
            bw.write_bits(s2 as u32, abits);
            bw.write_bits(s3 as u32, abits);
            bw.write_bit(1);
            lengths[s0] = 1;
            lengths[s1] = 2;
            lengths[s2] = 3;
            lengths[s3] = 3;
        } else {
            let mut syms = [active[0].1, active[1].1, active[2].1, active[3].1];
            syms.sort_unstable();
            for s in syms {
                bw.write_bits(s as u32, abits);
                lengths[s] = 2;
            }
            bw.write_bit(0);
        }
        let codes = build_canonical_codes(&lengths);
        return (lengths, codes);
    }

    // Complex prefix code (`>= 5` active symbols).
    let lengths = build_canonical_lengths(&freqs[..alphabet_size], 15);
    let codes = build_canonical_codes(&lengths);

    let last_nz = lengths
        .iter()
        .rposition(|&l| l > 0)
        .unwrap_or(0);

    // Tokenize `lengths[0..=last_nz]` using direct `0..=15` and single `17` zero-runs of `3..=10`.
    let mut cl_tokens: Vec<(u8, Option<(u32, u8)>)> = Vec::new();
    let mut idx = 0usize;
    while idx <= last_nz {
        if lengths[idx] == 0 {
            let start = idx;
            while idx <= last_nz && lengths[idx] == 0 {
                idx += 1;
            }
            let run = idx - start;
            if (3..=10).contains(&run) {
                cl_tokens.push((17, Some(((run - 3) as u32, 3))));
            } else {
                for _ in 0..run {
                    cl_tokens.push((0, None));
                }
            }
        } else {
            cl_tokens.push((lengths[idx], None));
            idx += 1;
        }
    }

    let mut cl_freqs = [0u32; 18];
    for &(sym, _) in &cl_tokens {
        cl_freqs[sym as usize] += 1;
    }
    let active_cl: Vec<usize> = cl_freqs
        .iter()
        .enumerate()
        .filter_map(|(i, &f)| if f > 0 { Some(i) } else { None })
        .collect();

    bw.write_bits(0, 2); // H_SKIP = 0
    if active_cl.len() == 1 {
        let only = active_cl[0];
        for &cl_sym in &CL_ORDER {
            let v = if cl_sym == only { 1 } else { 0 };
            write_cl_cl_vlc(bw, v);
        }
        for &(_, extra) in &cl_tokens {
            if let Some((val, bits)) = extra {
                bw.write_bits(val, bits);
            }
        }
    } else {
        let cl_lengths = build_canonical_lengths(&cl_freqs, 5);
        let cl_codes = build_canonical_codes(&cl_lengths);
        let mut space: i32 = 32;
        for &cl_sym in &CL_ORDER {
            let v = cl_lengths[cl_sym];
            write_cl_cl_vlc(bw, v);
            if v != 0 {
                space -= 32 >> v;
                if space <= 0 {
                    break;
                }
            }
        }
        for &(sym, extra) in &cl_tokens {
            bw.write_code_msb(cl_codes[sym as usize], cl_lengths[sym as usize]);
            if let Some((val, bits)) = extra {
                bw.write_bits(val, bits);
            }
        }
    }

    (lengths, codes)
}

fn encode_ins_len(len: u32) -> (usize, u32, u8) {
    for i in (0..INS_LEN_TABLE.len()).rev() {
        let (base, extra) = INS_LEN_TABLE[i];
        if len >= base {
            return (i, len - base, extra);
        }
    }
    (0, 0, 0)
}

fn encode_copy_len(len: u32) -> (usize, u32, u8) {
    for i in (0..COPY_LEN_TABLE.len()).rev() {
        let (base, extra) = COPY_LEN_TABLE[i];
        if len >= base {
            return (i, len - base, extra);
        }
    }
    (0, 0, 0)
}

fn encode_cmd_code(ins_code: usize, copy_code: usize, use_implicit_zero_dist: bool) -> usize {
    let ins_hi = (ins_code & !7) as u8;
    let copy_hi = (copy_code & !7) as u8;
    let low = ((ins_code & 7) << 3) | (copy_code & 7);
    if use_implicit_zero_dist && ins_hi == 0 && (copy_hi == 0 || copy_hi == 8) {
        let r = if copy_hi == 0 { 0 } else { 1 };
        return (r << 6) | low;
    }
    for (r, &(ih, ch, imp)) in CMD_RANGES.iter().enumerate() {
        if !imp && ih == ins_hi && ch == copy_hi {
            return (r << 6) | low;
        }
    }
    128 | low
}

fn encode_distance_npostfix0(dist: usize, dist_rb: &[isize; 4]) -> (usize, u32, u8) {
    let d_isize = dist as isize;
    if d_isize == dist_rb[0] {
        return (0, 0, 0);
    }
    if d_isize == dist_rb[1] {
        return (1, 0, 0);
    }
    if d_isize == dist_rb[2] {
        return (2, 0, 0);
    }
    if d_isize == dist_rb[3] {
        return (3, 0, 0);
    }
    // Complex distance code with NPOSTFIX = 0, NDIRECT = 0:
    // distance = offset + extra + 1  =>  target = dist - 1 = offset + extra
    // where offset = ((2 + (hcode & 1)) << ndistbits) - 4  and  0 <= extra < (1 << ndistbits).
    let target = dist - 1;
    for hcode in 0..48usize {
        let ndistbits = 1 + (hcode >> 1);
        let offset = ((2 + (hcode & 1)) << ndistbits) - 4;
        let span = 1usize << ndistbits;
        if target >= offset && target < offset + span {
            let extra = (target - offset) as u32;
            return (16 + hcode, extra, ndistbits as u8);
        }
    }
    (16, 0, 1)
}

#[derive(Clone, Copy)]
struct LzCmd {
    lit_start: usize,
    lit_len: usize,
    copy_len: usize,
    distance: usize,
}

fn find_lz77_commands(chunk: &[u8], max_window: usize, quality: u32) -> Vec<LzCmd> {
    let mut cmds = Vec::new();
    if chunk.len() < 4 || quality == 0 {
        cmds.push(LzCmd {
            lit_start: 0,
            lit_len: chunk.len(),
            copy_len: 0,
            distance: 0,
        });
        return cmds;
    }

    let hash_bits = 15usize;
    let mut head = vec![usize::MAX; 1 << hash_bits];
    let chain_mask = 0x7fffusize;
    let mut prev = vec![usize::MAX; chain_mask + 1];
    let max_chain = match quality {
        1 => 2,
        2..=3 => 6,
        4..=6 => 16,
        7..=9 => 32,
        _ => 64,
    };

    let hash4 = |p: usize| -> usize {
        let v = u32::from_le_bytes([chunk[p], chunk[p + 1], chunk[p + 2], chunk[p + 3]]);
        ((v.wrapping_mul(0x1e35_a7bd)) >> (32 - hash_bits)) as usize
    };

    let mut anchor = 0usize;
    let mut pos = 0usize;
    let mut last_dist = 4usize;

    while pos + 4 <= chunk.len() {
        let h = hash4(pos);
        let prev_pos = head[h];
        prev[pos & chain_mask] = prev_pos;
        head[h] = pos;

        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        let max_back = pos.min(max_window);

        // Quick check for repeat of `last_dist`.
        if last_dist <= max_back {
            let cand = pos - last_dist;
            if chunk[cand..cand + 4] == chunk[pos..pos + 4] {
                let max_l = (chunk.len() - pos).min(16384);
                let mut l = 4usize;
                while l < max_l && chunk[cand + l] == chunk[pos + l] {
                    l += 1;
                }
                best_len = l;
                best_dist = last_dist;
            }
        }

        let mut cur = prev_pos;
        let mut steps = 0usize;
        while cur != usize::MAX && steps < max_chain {
            let dist = pos - cur;
            if dist == 0 || dist > max_back {
                break;
            }
            if chunk[cur + best_len.saturating_sub(1)] == chunk[pos + best_len.saturating_sub(1)]
                && chunk[cur..cur + 4] == chunk[pos..pos + 4]
            {
                let max_l = (chunk.len() - pos).min(16384);
                let mut l = 4usize;
                while l < max_l && chunk[cur + l] == chunk[pos + l] {
                    l += 1;
                }
                if l > best_len {
                    best_len = l;
                    best_dist = dist;
                    if l >= 258 {
                        break;
                    }
                }
            }
            if dist > chain_mask {
                break;
            }
            let next_c = prev[cur & chain_mask];
            if next_c >= cur {
                break;
            }
            cur = next_c;
            steps += 1;
        }

        if best_len >= 4 {
            cmds.push(LzCmd {
                lit_start: anchor,
                lit_len: pos - anchor,
                copy_len: best_len,
                distance: best_dist,
            });
            last_dist = best_dist;
            let end_pos = pos + best_len;
            let insert_limit = end_pos.min(chunk.len().saturating_sub(4));
            let mut k = pos + 1;
            let stride = if best_len > 64 { 4 } else { 1 };
            while k <= insert_limit {
                let hk = hash4(k);
                prev[k & chain_mask] = head[hk];
                head[hk] = k;
                k += stride;
            }
            pos = end_pos;
            anchor = pos;
        } else {
            pos += 1;
        }
    }

    if anchor < chunk.len() || cmds.is_empty() {
        cmds.push(LzCmd {
            lit_start: anchor,
            lit_len: chunk.len() - anchor,
            copy_len: 0,
            distance: 0,
        });
    }
    cmds
}

fn write_mlen_nibbles(bw: &mut BitWriter, mlen: usize) {
    let m1 = mlen - 1;
    let mnibbles = if m1 < (1 << 16) {
        4u8
    } else if m1 < (1 << 20) {
        5u8
    } else {
        6u8
    };
    bw.write_bits((mnibbles - 4) as u32, 2);
    bw.write_bits(m1 as u32, mnibbles * 4);
}

pub fn encode_brotli(src: &[u8], quality: u32, lgwin: u32, mode: u8) -> Vec<u8> {
    let mut bw = BitWriter::new();
    let w = lgwin.clamp(10, 24);
    write_wbits(&mut bw, w);

    if src.is_empty() {
        bw.write_bit(1); // ISLAST = 1
        bw.write_bit(1); // ISLASTEMPTY = 1
        bw.align_zero();
        return bw.bytes;
    }

    if quality == 0 || src.len() < 16 {
        let mut offset = 0usize;
        while offset < src.len() {
            let take = (src.len() - offset).min(1 << 20);
            bw.write_bit(0); // ISLAST = 0 (uncompressed flag only exists on non-last meta-blocks)
            write_mlen_nibbles(&mut bw, take);
            bw.write_bit(1); // ISUNCOMPRESSED = 1
            bw.write_raw_bytes(&src[offset..offset + take]);
            offset += take;
        }
        bw.write_bit(1); // ISLAST = 1
        bw.write_bit(1); // ISLASTEMPTY = 1
        bw.align_zero();
        return bw.bytes;
    }

    let max_window = (1usize << w).saturating_sub(16);
    let cmode: u8 = match mode {
        1 => 2, // BROTLI_MODE_TEXT -> UTF8
        2 => 3, // BROTLI_MODE_FONT -> SIGNED
        _ => 0, // BROTLI_MODE_GENERIC -> LSB6
    };

    // Compress in meta-blocks of up to 512 KiB.
    let chunk_max = 1usize << 19;
    let mut dist_rb: [isize; 4] = [4, 11, 15, 16];
    let cmds = find_lz77_commands(src, max_window, quality);

    // Group commands into meta-blocks bounded by `chunk_max`.
    let mut cmd_idx = 0usize;
    while cmd_idx < cmds.len() {
        let start_cmd = cmd_idx;
        let mut mlen = 0usize;
        while cmd_idx < cmds.len() {
            let step_len = cmds[cmd_idx].lit_len + cmds[cmd_idx].copy_len;
            if mlen > 0 && mlen + step_len > chunk_max {
                break;
            }
            mlen += step_len;
            cmd_idx += 1;
        }
        let is_last = cmd_idx == cmds.len();
        let slice_cmds = &cmds[start_cmd..cmd_idx];

        let mut lit_freqs = [0u32; 256];
        let mut cmd_freqs = [0u32; 704];
        let mut dist_freqs = [0u32; 64];

        // Pre-encode command & distance symbols so frequencies and RB transitions match 100%.
        struct PreparedCmd {
            cmd_sym: usize,
            ins_extra_val: u32,
            ins_extra_bits: u8,
            copy_extra_val: u32,
            copy_extra_bits: u8,
            lit_start: usize,
            lit_len: usize,
            has_copy: bool,
            dist_sym: Option<(usize, u32, u8)>,
        }

        let mut prepared = Vec::with_capacity(slice_cmds.len());
        for (idx_in_mb, c) in slice_cmds.iter().enumerate() {
            for &b in &src[c.lit_start..c.lit_start + c.lit_len] {
                lit_freqs[b as usize] += 1;
            }
            let (ins_code, ins_ev, ins_eb) = encode_ins_len(c.lit_len as u32);
            let is_terminal_lit_only = c.copy_len == 0 && (idx_in_mb + 1 == slice_cmds.len());
            if is_terminal_lit_only {
                let cmd_sym = encode_cmd_code(ins_code, 2, false);
                cmd_freqs[cmd_sym] += 1;
                prepared.push(PreparedCmd {
                    cmd_sym,
                    ins_extra_val: ins_ev,
                    ins_extra_bits: ins_eb,
                    copy_extra_val: 0,
                    copy_extra_bits: 0,
                    lit_start: c.lit_start,
                    lit_len: c.lit_len,
                    has_copy: false,
                    dist_sym: None,
                });
                continue;
            }

            let (copy_code, copy_ev, copy_eb) = encode_copy_len(c.copy_len as u32);
            let can_implicit = (c.distance as isize) == dist_rb[0]
                && (ins_code < 8)
                && (copy_code < 16);
            let cmd_sym = encode_cmd_code(ins_code, copy_code, can_implicit);
            cmd_freqs[cmd_sym] += 1;

            let dist_sym = if can_implicit {
                None
            } else {
                let (ds, dev, deb) = encode_distance_npostfix0(c.distance, &dist_rb);
                dist_freqs[ds] += 1;
                if ds != 0 {
                    dist_rb[3] = dist_rb[2];
                    dist_rb[2] = dist_rb[1];
                    dist_rb[1] = dist_rb[0];
                    dist_rb[0] = c.distance as isize;
                }
                Some((ds, dev, deb))
            };

            prepared.push(PreparedCmd {
                cmd_sym,
                ins_extra_val: ins_ev,
                ins_extra_bits: ins_eb,
                copy_extra_val: copy_ev,
                copy_extra_bits: copy_eb,
                lit_start: c.lit_start,
                lit_len: c.lit_len,
                has_copy: true,
                dist_sym,
            });
        }

        bw.write_bit(u32::from(is_last));
        if is_last {
            bw.write_bit(0); // ISLASTEMPTY = 0
        }
        write_mlen_nibbles(&mut bw, mlen);
        if !is_last {
            bw.write_bit(0); // ISUNCOMPRESSED = 0
        }

        // NBLTYPES_L = 1, NBLTYPES_I = 1, NBLTYPES_D = 1
        bw.write_bit(0);
        bw.write_bit(0);
        bw.write_bit(0);

        // NPOSTFIX = 0 (2 bits), NDIRECT = 0 (4 bits)
        bw.write_bits(0, 2);
        bw.write_bits(0, 4);

        // Literal context mode (2 bits)
        bw.write_bits(u32::from(cmode), 2);

        // NTREES_L = 1 (1 bit `0`), NTREES_D = 1 (1 bit `0`)
        bw.write_bit(0);
        bw.write_bit(0);

        let (lit_lens, lit_codes) = write_prefix_tree(&mut bw, &lit_freqs, 256);
        let (cmd_lens, cmd_codes) = write_prefix_tree(&mut bw, &cmd_freqs, 704);
        let (dist_lens, dist_codes) = write_prefix_tree(&mut bw, &dist_freqs, 64);

        for p in &prepared {
            bw.write_code_msb(cmd_codes[p.cmd_sym], cmd_lens[p.cmd_sym]);
            bw.write_bits(p.ins_extra_val, p.ins_extra_bits);
            bw.write_bits(p.copy_extra_val, p.copy_extra_bits);
            for &b in &src[p.lit_start..p.lit_start + p.lit_len] {
                bw.write_code_msb(lit_codes[b as usize], lit_lens[b as usize]);
            }
            if p.has_copy {
                if let Some((ds, dev, deb)) = p.dist_sym {
                    bw.write_code_msb(dist_codes[ds], dist_lens[ds]);
                    bw.write_bits(dev, deb);
                }
            }
        }
    }

    bw.align_zero();
    bw.bytes
}
