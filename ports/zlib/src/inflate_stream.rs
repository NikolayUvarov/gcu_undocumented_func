#![forbid(unsafe_code)]
//! Pure safe Rust resumable streaming DEFLATE/zlib/gzip decompressor (`inflate`, RFC 1950/1951/1952, `650-DEV-0007`).
//! Supports arbitrary chunking down to `avail_in = 1, avail_out = 1` without over-reading past end-of-stream.

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;
use super::checksum::{adler32_update, crc32_update};

const WINDOW_SIZE: usize = 32 * 1024;
const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];
const CODE_LEN_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrapMode {
    Raw,
    Zlib,
    Gzip,
    Auto,
}

impl WrapMode {
    pub fn from_window_bits(wb: i32) -> Option<Self> {
        match wb {
            0 | 8..=15 => Some(Self::Zlib),
            -15..=-8 => Some(Self::Raw),
            24..=31 => Some(Self::Gzip),
            40..=47 => Some(Self::Auto),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InflateStatus {
    Ok,
    StreamEnd,
    NeedDict,
    BufError,
    DataError(&'static str),
}

#[derive(Clone)]
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

enum TrialResult<T> {
    Ready(T, u64, u32),
    NeedMoreBits,
    BadData(&'static str),
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self, &'static str> {
        let mut counts = [0u16; 16];
        let mut total_nonzero = 0usize;
        for &l in lengths {
            if l > 15 {
                return Err("Huffman code length > 15");
            }
            if l > 0 {
                counts[l as usize] += 1;
                total_nonzero += 1;
            }
        }
        if total_nonzero > 0 {
            let mut left = 1i32;
            for &cnt in counts.iter().skip(1) {
                left <<= 1;
                left -= i32::from(cnt);
                if left < 0 {
                    return Err("over-subscribed Huffman tree");
                }
            }
        }
        let mut offsets = [0u16; 16];
        for bits in 1..15 {
            offsets[bits + 1] = offsets[bits] + counts[bits];
        }
        let mut symbols = vec![0u16; total_nonzero.max(1)];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                let pos = offsets[l as usize] as usize;
                symbols[pos] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn fixed_lit() -> Self {
        let mut lens = [0u8; 288];
        for (i, l) in lens.iter_mut().enumerate() {
            *l = match i {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            };
        }
        Self::from_lengths(&lens).unwrap()
    }

    fn fixed_dist() -> Self {
        Self::from_lengths(&[5u8; 30]).unwrap()
    }

    fn try_decode(&self, mut bit_buf: u64, mut bit_cnt: u32) -> TrialResult<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16 {
            if bit_cnt == 0 {
                return TrialResult::NeedMoreBits;
            }
            code |= (bit_buf & 1) as i32;
            bit_buf >>= 1;
            bit_cnt -= 1;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                let idx = (index + code - first) as usize;
                return match self.symbols.get(idx) {
                    Some(&sym) => TrialResult::Ready(sym, bit_buf, bit_cnt),
                    None => TrialResult::BadData("invalid Huffman symbol"),
                };
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        TrialResult::BadData("invalid Huffman code")
    }
}

enum GzipSubHeader {
    Fixed10,
    ExtraLen,
    ExtraBytes(usize),
    ZeroTerminated { after_comment: bool },
    HeaderCrc(usize),
}

enum Phase {
    AutoProbe,
    ZlibHeader,
    ZlibDictId(usize),
    GzipHeader { flags: u8, sub: GzipSubHeader },
    BlockHeader,
    StoredLen,
    StoredCopy { rem: usize },
    DynHeader,
    DynCodeLens { hlit: usize, hdist: usize, hclen: usize },
    DynSymbolLens {
        hlit: usize,
        hdist: usize,
        code_huff: Huffman,
        lengths: Vec<u8>,
    },
    CompressedBody {
        lit_huff: Huffman,
        dist_huff: Huffman,
    },
    CopyMatch {
        dist: usize,
        rem: usize,
        lit_huff: Huffman,
        dist_huff: Huffman,
    },
    Trailer { needed: usize },
    Done,
    Failed(&'static str),
}

pub struct InflateCore {
    init_mode: WrapMode,
    active_mode: WrapMode,
    phase: Phase,
    bfinal: bool,
    bit_buf: u64,
    bit_cnt: u32,
    hdr_buf: Vec<u8>,
    window: Vec<u8>,
    win_pos: usize,
    win_filled: usize,
    out_queue: VecDeque<u8>,
    pub checksum: u32,
    plain_total: u32,
}

impl InflateCore {
    pub fn new(mode: WrapMode) -> Self {
        let mut s = Self {
            init_mode: mode,
            active_mode: mode,
            phase: Phase::BlockHeader,
            bfinal: false,
            bit_buf: 0,
            bit_cnt: 0,
            hdr_buf: Vec::with_capacity(16),
            window: vec![0u8; WINDOW_SIZE],
            win_pos: 0,
            win_filled: 0,
            out_queue: VecDeque::with_capacity(4096),
            checksum: if matches!(mode, WrapMode::Gzip) { 0 } else { 1 },
            plain_total: 0,
        };
        s.reset(mode);
        s
    }

    pub fn reset(&mut self, mode: WrapMode) {
        self.init_mode = mode;
        self.active_mode = mode;
        self.phase = match mode {
            WrapMode::Raw => Phase::BlockHeader,
            WrapMode::Zlib => Phase::ZlibHeader,
            WrapMode::Gzip => Phase::GzipHeader { flags: 0, sub: GzipSubHeader::Fixed10 },
            WrapMode::Auto => Phase::AutoProbe,
        };
        self.bfinal = false;
        self.bit_buf = 0;
        self.bit_cnt = 0;
        self.hdr_buf.clear();
        self.win_pos = 0;
        self.win_filled = 0;
        self.out_queue.clear();
        self.checksum = if matches!(mode, WrapMode::Gzip) { 0 } else { 1 };
        self.plain_total = 0;
    }

    fn emit_byte(&mut self, b: u8) {
        self.window[self.win_pos] = b;
        self.win_pos = (self.win_pos + 1) % WINDOW_SIZE;
        if self.win_filled < WINDOW_SIZE {
            self.win_filled += 1;
        }
        self.out_queue.push_back(b);
        match self.active_mode {
            WrapMode::Zlib => self.checksum = adler32_update(self.checksum, &[b]),
            WrapMode::Gzip => {
                self.checksum = crc32_update(self.checksum, &[b]);
                self.plain_total = self.plain_total.wrapping_add(1);
            }
            WrapMode::Raw | WrapMode::Auto => {}
        }
    }

    fn drain_output(&mut self, dst: &mut [u8]) -> usize {
        let take = dst.len().min(self.out_queue.len());
        for slot in dst.iter_mut().take(take) {
            *slot = self.out_queue.pop_front().unwrap();
        }
        take
    }

    fn pull_bits(&mut self, input: &[u8], in_pos: &mut usize, want: u32) -> bool {
        while self.bit_cnt < want {
            if *in_pos >= input.len() {
                return false;
            }
            let b = u64::from(input[*in_pos]);
            *in_pos += 1;
            self.bit_buf |= b << self.bit_cnt;
            self.bit_cnt += 8;
        }
        true
    }

    fn take_bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let val = (self.bit_buf & ((1u64 << n) - 1)) as u32;
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        val
    }

    fn align_bits(&mut self) {
        let drop = self.bit_cnt % 8;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
    }

    fn next_aligned_byte(&mut self, input: &[u8], in_pos: &mut usize) -> Option<u8> {
        if self.bit_cnt >= 8 {
            Some(self.take_bits(8) as u8)
        } else if *in_pos < input.len() {
            let b = input[*in_pos];
            *in_pos += 1;
            Some(b)
        } else {
            None
        }
    }

    fn finish_block_transition(&mut self) -> Phase {
        if self.bfinal {
            self.align_bits();
            self.hdr_buf.clear();
            let needed = match self.active_mode {
                WrapMode::Raw | WrapMode::Auto => 0,
                WrapMode::Zlib => 4,
                WrapMode::Gzip => 8,
            };
            if needed == 0 {
                Phase::Done
            } else {
                Phase::Trailer { needed }
            }
        } else {
            Phase::BlockHeader
        }
    }

    pub fn step(&mut self, input: &[u8], output: &mut [u8]) -> (usize, usize, InflateStatus) {
        let mut in_pos = 0usize;
        let mut out_pos = 0usize;

        out_pos += self.drain_output(&mut output[out_pos..]);

        loop {
            if out_pos == output.len() && !self.out_queue.is_empty() {
                break;
            }

            let cur_phase = core::mem::replace(&mut self.phase, Phase::Done);
            match cur_phase {
                Phase::Done => {
                    self.phase = Phase::Done;
                    out_pos += self.drain_output(&mut output[out_pos..]);
                    let status = if self.out_queue.is_empty() {
                        InflateStatus::StreamEnd
                    } else {
                        InflateStatus::Ok
                    };
                    return (in_pos, out_pos, status);
                }
                Phase::Failed(msg) => {
                    self.phase = Phase::Failed(msg);
                    return (in_pos, out_pos, InflateStatus::DataError(msg));
                }
                Phase::AutoProbe => {
                    if in_pos >= input.len() {
                        self.phase = Phase::AutoProbe;
                        break;
                    }
                    let b0 = input[in_pos];
                    in_pos += 1;
                    self.hdr_buf.clear();
                    self.hdr_buf.push(b0);
                    if b0 == 0x1F {
                        self.active_mode = WrapMode::Gzip;
                        self.checksum = 0;
                        self.phase = Phase::GzipHeader { flags: 0, sub: GzipSubHeader::Fixed10 };
                    } else {
                        self.active_mode = WrapMode::Zlib;
                        self.checksum = 1;
                        self.phase = Phase::ZlibHeader;
                    }
                }
                Phase::ZlibHeader => {
                    while self.hdr_buf.len() < 2 && in_pos < input.len() {
                        self.hdr_buf.push(input[in_pos]);
                        in_pos += 1;
                    }
                    if self.hdr_buf.len() < 2 {
                        self.phase = Phase::ZlibHeader;
                        break;
                    }
                    let cmf = self.hdr_buf[0];
                    let flg = self.hdr_buf[1];
                    let word = (u16::from(cmf) << 8) | u16::from(flg);
                    if (cmf & 0x0F) != 8 || (cmf >> 4) > 7 || (word % 31) != 0 {
                        let msg = "invalid zlib header";
                        self.phase = Phase::Failed(msg);
                        return (in_pos, out_pos, InflateStatus::DataError(msg));
                    }
                    self.hdr_buf.clear();
                    if (flg & 0x20) != 0 {
                        self.phase = Phase::ZlibDictId(4);
                    } else {
                        self.checksum = 1;
                        self.phase = Phase::BlockHeader;
                    }
                }
                Phase::ZlibDictId(mut rem) => {
                    while rem > 0 && in_pos < input.len() {
                        self.hdr_buf.push(input[in_pos]);
                        in_pos += 1;
                        rem -= 1;
                    }
                    if rem > 0 {
                        self.phase = Phase::ZlibDictId(rem);
                        break;
                    }
                    self.checksum = u32::from_be_bytes([
                        self.hdr_buf[0],
                        self.hdr_buf[1],
                        self.hdr_buf[2],
                        self.hdr_buf[3],
                    ]);
                    self.hdr_buf.clear();
                    self.phase = Phase::Failed("preset dictionary required");
                    return (in_pos, out_pos, InflateStatus::NeedDict);
                }
                Phase::GzipHeader { mut flags, sub } => match sub {
                    GzipSubHeader::Fixed10 => {
                        while self.hdr_buf.len() < 10 && in_pos < input.len() {
                            self.hdr_buf.push(input[in_pos]);
                            in_pos += 1;
                        }
                        if self.hdr_buf.len() < 10 {
                            self.phase = Phase::GzipHeader { flags, sub: GzipSubHeader::Fixed10 };
                            break;
                        }
                        if self.hdr_buf[0] != 0x1F || self.hdr_buf[1] != 0x8B || self.hdr_buf[2] != 8 || (self.hdr_buf[3] & 0xE0) != 0 {
                            let msg = "invalid gzip header";
                            self.phase = Phase::Failed(msg);
                            return (in_pos, out_pos, InflateStatus::DataError(msg));
                        }
                        flags = self.hdr_buf[3];
                        self.hdr_buf.clear();
                        self.checksum = 0;
                        self.plain_total = 0;
                        self.phase = Self::next_gzip_sub(flags, 0);
                    }
                    GzipSubHeader::ExtraLen => {
                        while self.hdr_buf.len() < 2 && in_pos < input.len() {
                            self.hdr_buf.push(input[in_pos]);
                            in_pos += 1;
                        }
                        if self.hdr_buf.len() < 2 {
                            self.phase = Phase::GzipHeader { flags, sub: GzipSubHeader::ExtraLen };
                            break;
                        }
                        let xlen = u16::from_le_bytes([self.hdr_buf[0], self.hdr_buf[1]]) as usize;
                        self.hdr_buf.clear();
                        self.phase = Phase::GzipHeader { flags, sub: GzipSubHeader::ExtraBytes(xlen) };
                    }
                    GzipSubHeader::ExtraBytes(mut rem) => {
                        let skip = rem.min(input.len() - in_pos);
                        in_pos += skip;
                        rem -= skip;
                        if rem > 0 {
                            self.phase = Phase::GzipHeader { flags, sub: GzipSubHeader::ExtraBytes(rem) };
                            break;
                        }
                        self.phase = Self::next_gzip_sub(flags, 1);
                    }
                    GzipSubHeader::ZeroTerminated { after_comment } => {
                        let mut found_nul = false;
                        while in_pos < input.len() {
                            let b = input[in_pos];
                            in_pos += 1;
                            if b == 0 {
                                found_nul = true;
                                break;
                            }
                        }
                        if !found_nul {
                            self.phase = Phase::GzipHeader { flags, sub: GzipSubHeader::ZeroTerminated { after_comment } };
                            break;
                        }
                        self.phase = Self::next_gzip_sub(flags, if after_comment { 3 } else { 2 });
                    }
                    GzipSubHeader::HeaderCrc(mut rem) => {
                        let skip = rem.min(input.len() - in_pos);
                        in_pos += skip;
                        rem -= skip;
                        if rem > 0 {
                            self.phase = Phase::GzipHeader { flags, sub: GzipSubHeader::HeaderCrc(rem) };
                            break;
                        }
                        self.phase = Phase::BlockHeader;
                    }
                },
                Phase::BlockHeader => {
                    if !self.pull_bits(input, &mut in_pos, 3) {
                        self.phase = Phase::BlockHeader;
                        break;
                    }
                    self.bfinal = self.take_bits(1) == 1;
                    let btype = self.take_bits(2);
                    match btype {
                        0 => {
                            self.align_bits();
                            self.phase = Phase::StoredLen;
                        }
                        1 => {
                            self.phase = Phase::CompressedBody {
                                lit_huff: Huffman::fixed_lit(),
                                dist_huff: Huffman::fixed_dist(),
                            };
                        }
                        2 => {
                            self.phase = Phase::DynHeader;
                        }
                        _ => {
                            let msg = "invalid DEFLATE block type 3";
                            self.phase = Phase::Failed(msg);
                            return (in_pos, out_pos, InflateStatus::DataError(msg));
                        }
                    }
                }
                Phase::StoredLen => {
                    if !self.pull_bits(input, &mut in_pos, 32) {
                        self.phase = Phase::StoredLen;
                        break;
                    }
                    let len = self.take_bits(16) as usize;
                    let nlen = self.take_bits(16) as usize;
                    if len != (!nlen & 0xFFFF) {
                        let msg = "stored block length complement mismatch";
                        self.phase = Phase::Failed(msg);
                        return (in_pos, out_pos, InflateStatus::DataError(msg));
                    }
                    if len == 0 {
                        self.phase = self.finish_block_transition();
                    } else {
                        self.phase = Phase::StoredCopy { rem: len };
                    }
                }
                Phase::StoredCopy { mut rem } => {
                    while rem > 0 {
                        let room = output.len() - out_pos;
                        if room == 0 && self.out_queue.len() >= 4096 {
                            break;
                        }
                        let Some(b) = self.next_aligned_byte(input, &mut in_pos) else {
                            break;
                        };
                        self.emit_byte(b);
                        rem -= 1;
                        out_pos += self.drain_output(&mut output[out_pos..]);
                    }
                    if rem == 0 {
                        self.phase = self.finish_block_transition();
                    } else {
                        self.phase = Phase::StoredCopy { rem };
                        break;
                    }
                }
                Phase::DynHeader => {
                    if !self.pull_bits(input, &mut in_pos, 14) {
                        self.phase = Phase::DynHeader;
                        break;
                    }
                    let hlit = self.take_bits(5) as usize + 257;
                    let hdist = self.take_bits(5) as usize + 1;
                    let hclen = self.take_bits(4) as usize + 4;
                    if hlit > 286 || hdist > 30 {
                        let msg = "invalid dynamic Huffman HLIT/HDIST";
                        self.phase = Phase::Failed(msg);
                        return (in_pos, out_pos, InflateStatus::DataError(msg));
                    }
                    self.phase = Phase::DynCodeLens { hlit, hdist, hclen };
                }
                Phase::DynCodeLens { hlit, hdist, hclen } => {
                    let want = (hclen * 3) as u32;
                    if !self.pull_bits(input, &mut in_pos, want) {
                        self.phase = Phase::DynCodeLens { hlit, hdist, hclen };
                        break;
                    }
                    let mut clens = [0u8; 19];
                    for &ord in CODE_LEN_ORDER.iter().take(hclen) {
                        clens[ord] = self.take_bits(3) as u8;
                    }
                    match Huffman::from_lengths(&clens) {
                        Ok(code_huff) => {
                            self.phase = Phase::DynSymbolLens {
                                hlit,
                                hdist,
                                code_huff,
                                lengths: Vec::with_capacity(hlit + hdist),
                            };
                        }
                        Err(msg) => {
                            self.phase = Phase::Failed(msg);
                            return (in_pos, out_pos, InflateStatus::DataError(msg));
                        }
                    }
                }
                Phase::DynSymbolLens {
                    hlit,
                    hdist,
                    code_huff,
                    mut lengths,
                } => {
                    let total = hlit + hdist;
                    let mut stalled = false;
                    while lengths.len() < total {
                        let sym = loop {
                            match code_huff.try_decode(self.bit_buf, self.bit_cnt) {
                                TrialResult::Ready(s, nb, nc) => {
                                    // Verify any extra bits for 16/17/18 are ALSO available before committing!
                                    let extra = match s {
                                        16 => 2,
                                        17 => 3,
                                        18 => 7,
                                        _ => 0,
                                    };
                                    if nc >= extra {
                                        self.bit_buf = nb;
                                        self.bit_cnt = nc;
                                        break Some(s);
                                    }
                                    if in_pos >= input.len() {
                                        break None;
                                    }
                                    self.bit_buf |= u64::from(input[in_pos]) << self.bit_cnt;
                                    self.bit_cnt += 8;
                                    in_pos += 1;
                                }
                                TrialResult::NeedMoreBits => {
                                    if in_pos >= input.len() {
                                        break None;
                                    }
                                    self.bit_buf |= u64::from(input[in_pos]) << self.bit_cnt;
                                    self.bit_cnt += 8;
                                    in_pos += 1;
                                }
                                TrialResult::BadData(msg) => {
                                    self.phase = Phase::Failed(msg);
                                    return (in_pos, out_pos, InflateStatus::DataError(msg));
                                }
                            }
                        };
                        let Some(sym) = sym else {
                            stalled = true;
                            break;
                        };
                        let (val, rep) = match sym {
                            0..=15 => (sym as u8, 1usize),
                            16 => {
                                let Some(&prev) = lengths.last() else {
                                    let msg = "code length repeat 16 with no previous length";
                                    self.phase = Phase::Failed(msg);
                                    return (in_pos, out_pos, InflateStatus::DataError(msg));
                                };
                                (prev, 3 + self.take_bits(2) as usize)
                            }
                            17 => (0u8, 3 + self.take_bits(3) as usize),
                            18 => (0u8, 11 + self.take_bits(7) as usize),
                            _ => {
                                let msg = "invalid code-length symbol";
                                self.phase = Phase::Failed(msg);
                                return (in_pos, out_pos, InflateStatus::DataError(msg));
                            }
                        };
                        if lengths.len() + rep > total {
                            let msg = "dynamic code lengths overflow HLIT+HDIST";
                            self.phase = Phase::Failed(msg);
                            return (in_pos, out_pos, InflateStatus::DataError(msg));
                        }
                        for _ in 0..rep {
                            lengths.push(val);
                        }
                    }

                    if stalled {
                        self.phase = Phase::DynSymbolLens {
                            hlit,
                            hdist,
                            code_huff,
                            lengths,
                        };
                        break;
                    }

                    if lengths[256] == 0 {
                        let msg = "dynamic Huffman table missing end-of-block symbol 256";
                        self.phase = Phase::Failed(msg);
                        return (in_pos, out_pos, InflateStatus::DataError(msg));
                    }
                    match (Huffman::from_lengths(&lengths[..hlit]), Huffman::from_lengths(&lengths[hlit..])) {
                        (Ok(lit_huff), Ok(dist_huff)) => {
                            self.phase = Phase::CompressedBody { lit_huff, dist_huff };
                        }
                        (Err(msg), _) | (_, Err(msg)) => {
                            self.phase = Phase::Failed(msg);
                            return (in_pos, out_pos, InflateStatus::DataError(msg));
                        }
                    }
                }
                Phase::CopyMatch {
                    dist,
                    mut rem,
                    lit_huff,
                    dist_huff,
                } => {
                    while rem > 0 && (out_pos < output.len() || self.out_queue.len() < 4096) {
                        let b = self.window[(self.win_pos + WINDOW_SIZE - dist) % WINDOW_SIZE];
                        self.emit_byte(b);
                        rem -= 1;
                        out_pos += self.drain_output(&mut output[out_pos..]);
                    }
                    if rem > 0 {
                        self.phase = Phase::CopyMatch { dist, rem, lit_huff, dist_huff };
                        break;
                    } else {
                        self.phase = Phase::CompressedBody { lit_huff, dist_huff };
                    }
                }
                Phase::CompressedBody { lit_huff, dist_huff } => {
                    let mut next_phase: Option<Phase> = None;
                    let mut stalled = false;

                    while out_pos < output.len() || self.out_queue.is_empty() {
                        // Decode one literal, EOB, or full (length + distance) token without pulling past EOB.
                        enum Token {
                            Lit(u8),
                            Eob,
                            Match(usize, usize),
                        }

                        let tok = loop {
                            match lit_huff.try_decode(self.bit_buf, self.bit_cnt) {
                                TrialResult::Ready(sym, mut tb, mut tc) => {
                                    if sym < 256 {
                                        self.bit_buf = tb;
                                        self.bit_cnt = tc;
                                        break Some(Token::Lit(sym as u8));
                                    } else if sym == 256 {
                                        self.bit_buf = tb;
                                        self.bit_cnt = tc;
                                        break Some(Token::Eob);
                                    } else {
                                        let lidx = (sym as usize) - 257;
                                        if lidx >= 29 {
                                            let msg = "invalid length symbol";
                                            self.phase = Phase::Failed(msg);
                                            return (in_pos, out_pos, InflateStatus::DataError(msg));
                                        }
                                        let lextra = u32::from(LENGTH_EXTRA[lidx]);
                                        if tc < lextra {
                                            if in_pos >= input.len() {
                                                break None;
                                            }
                                            self.bit_buf |= u64::from(input[in_pos]) << self.bit_cnt;
                                            self.bit_cnt += 8;
                                            in_pos += 1;
                                            continue;
                                        }
                                        let lval = usize::from(LENGTH_BASE[lidx])
                                            + ((tb & ((1u64 << lextra) - 1)) as usize);
                                        tb >>= lextra;
                                        tc -= lextra;

                                        match dist_huff.try_decode(tb, tc) {
                                            TrialResult::Ready(dsym, mut tb2, mut tc2) => {
                                                let didx = dsym as usize;
                                                if didx >= 30 {
                                                    let msg = "invalid distance symbol";
                                                    self.phase = Phase::Failed(msg);
                                                    return (in_pos, out_pos, InflateStatus::DataError(msg));
                                                }
                                                let dextra = u32::from(DIST_EXTRA[didx]);
                                                if tc2 < dextra {
                                                    if in_pos >= input.len() {
                                                        break None;
                                                    }
                                                    self.bit_buf |= u64::from(input[in_pos]) << self.bit_cnt;
                                                    self.bit_cnt += 8;
                                                    in_pos += 1;
                                                    continue;
                                                }
                                                let dval = usize::from(DIST_BASE[didx])
                                                    + ((tb2 & ((1u64 << dextra) - 1)) as usize);
                                                tb2 >>= dextra;
                                                tc2 -= dextra;
                                                self.bit_buf = tb2;
                                                self.bit_cnt = tc2;
                                                break Some(Token::Match(dval, lval));
                                            }
                                            TrialResult::NeedMoreBits => {
                                                if in_pos >= input.len() {
                                                    break None;
                                                }
                                                self.bit_buf |= u64::from(input[in_pos]) << self.bit_cnt;
                                                self.bit_cnt += 8;
                                                in_pos += 1;
                                            }
                                            TrialResult::BadData(msg) => {
                                                self.phase = Phase::Failed(msg);
                                                return (in_pos, out_pos, InflateStatus::DataError(msg));
                                            }
                                        }
                                    }
                                }
                                TrialResult::NeedMoreBits => {
                                    if in_pos >= input.len() {
                                        break None;
                                    }
                                    self.bit_buf |= u64::from(input[in_pos]) << self.bit_cnt;
                                    self.bit_cnt += 8;
                                    in_pos += 1;
                                }
                                TrialResult::BadData(msg) => {
                                    self.phase = Phase::Failed(msg);
                                    return (in_pos, out_pos, InflateStatus::DataError(msg));
                                }
                            }
                        };

                        match tok {
                            None => {
                                stalled = true;
                                break;
                            }
                            Some(Token::Lit(b)) => {
                                self.emit_byte(b);
                                out_pos += self.drain_output(&mut output[out_pos..]);
                            }
                            Some(Token::Eob) => {
                                next_phase = Some(self.finish_block_transition());
                                break;
                            }
                            Some(Token::Match(dist, len)) => {
                                if dist == 0 || dist > self.win_filled {
                                    let msg = "back-reference distance precedes start of stream";
                                    self.phase = Phase::Failed(msg);
                                    return (in_pos, out_pos, InflateStatus::DataError(msg));
                                }
                                let mut rem = len;
                                while rem > 0 && (out_pos < output.len() || self.out_queue.len() < 4096) {
                                    let b = self.window[(self.win_pos + WINDOW_SIZE - dist) % WINDOW_SIZE];
                                    self.emit_byte(b);
                                    rem -= 1;
                                    out_pos += self.drain_output(&mut output[out_pos..]);
                                }
                                if rem > 0 {
                                    next_phase = Some(Phase::CopyMatch {
                                        dist,
                                        rem,
                                        lit_huff: lit_huff.clone(),
                                        dist_huff: dist_huff.clone(),
                                    });
                                    break;
                                }
                            }
                        }
                    }

                    if let Some(np) = next_phase {
                        self.phase = np;
                    } else {
                        self.phase = Phase::CompressedBody { lit_huff, dist_huff };
                        if stalled || out_pos == output.len() {
                            break;
                        }
                    }
                }
                Phase::Trailer { needed } => {
                    while self.hdr_buf.len() < needed {
                        let Some(b) = self.next_aligned_byte(input, &mut in_pos) else {
                            break;
                        };
                        self.hdr_buf.push(b);
                    }
                    if self.hdr_buf.len() < needed {
                        self.phase = Phase::Trailer { needed };
                        break;
                    }
                    match self.active_mode {
                        WrapMode::Zlib => {
                            let expected = u32::from_be_bytes([
                                self.hdr_buf[0],
                                self.hdr_buf[1],
                                self.hdr_buf[2],
                                self.hdr_buf[3],
                            ]);
                            if expected != self.checksum {
                                let msg = "zlib Adler-32 trailer mismatch";
                                self.phase = Phase::Failed(msg);
                                return (in_pos, out_pos, InflateStatus::DataError(msg));
                            }
                        }
                        WrapMode::Gzip => {
                            let expected_crc = u32::from_le_bytes([
                                self.hdr_buf[0],
                                self.hdr_buf[1],
                                self.hdr_buf[2],
                                self.hdr_buf[3],
                            ]);
                            let expected_len = u32::from_le_bytes([
                                self.hdr_buf[4],
                                self.hdr_buf[5],
                                self.hdr_buf[6],
                                self.hdr_buf[7],
                            ]);
                            if expected_crc != self.checksum || expected_len != self.plain_total {
                                let msg = "gzip CRC-32 or ISIZE trailer mismatch";
                                self.phase = Phase::Failed(msg);
                                return (in_pos, out_pos, InflateStatus::DataError(msg));
                            }
                        }
                        WrapMode::Raw | WrapMode::Auto => {}
                    }
                    self.hdr_buf.clear();
                    self.phase = Phase::Done;
                }
            }
        }

        out_pos += self.drain_output(&mut output[out_pos..]);
        let status = if matches!(self.phase, Phase::Done) && self.out_queue.is_empty() {
            InflateStatus::StreamEnd
        } else if in_pos == 0 && out_pos == 0 {
            InflateStatus::BufError
        } else {
            InflateStatus::Ok
        };
        (in_pos, out_pos, status)
    }

    fn next_gzip_sub(flags: u8, stage: u8) -> Phase {
        if stage == 0 && (flags & 0x04) != 0 {
            return Phase::GzipHeader { flags, sub: GzipSubHeader::ExtraLen };
        }
        if stage <= 1 && (flags & 0x08) != 0 {
            return Phase::GzipHeader {
                flags,
                sub: GzipSubHeader::ZeroTerminated { after_comment: false },
            };
        }
        if stage <= 2 && (flags & 0x10) != 0 {
            return Phase::GzipHeader {
                flags,
                sub: GzipSubHeader::ZeroTerminated { after_comment: true },
            };
        }
        if stage <= 3 && (flags & 0x02) != 0 {
            return Phase::GzipHeader { flags, sub: GzipSubHeader::HeaderCrc(2) };
        }
        Phase::BlockHeader
    }
}
