#![forbid(unsafe_code)]
//! Pure safe Rust resumable streaming DEFLATE/zlib/gzip compressor (`deflate`, RFC 1950/1951/1952, `650-DEV-0007`).
//! Supports levels `0..=9` (stored, fixed Huffman, and length-limited dynamic Huffman + LZ77 hash chains),
//! `Z_NO_FLUSH` / `Z_PARTIAL_FLUSH` / `Z_SYNC_FLUSH` / `Z_FULL_FLUSH` / `Z_FINISH`, and 1-byte streaming.

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;
use super::checksum::{adler32_update, crc32_update};
use super::inflate_stream::WrapMode;

const MAX_WINDOW: usize = 32 * 1024;
const BLOCK_CAP: usize = 32 * 1024;
const HASH_BITS: usize = 12;
const HASH_SIZE: usize = 1 << HASH_BITS;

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

pub const Z_NO_FLUSH: i32 = 0;
pub const Z_PARTIAL_FLUSH: i32 = 1;
pub const Z_SYNC_FLUSH: i32 = 2;
pub const Z_FULL_FLUSH: i32 = 3;
pub const Z_FINISH: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeflateStatus {
    Ok,
    StreamEnd,
    BufError,
    StreamError,
}

#[derive(Clone, Copy)]
enum LzToken {
    Lit(u8),
    Match { len: u16, dist: u16 },
}

#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    bit_buf: u64,
    bit_cnt: u32,
}

impl BitWriter {
    fn put_bits(&mut self, val: u32, nbits: u8) {
        if nbits == 0 {
            return;
        }
        self.bit_buf |= u64::from(val) << self.bit_cnt;
        self.bit_cnt += u32::from(nbits);
        while self.bit_cnt >= 8 {
            self.bytes.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf >>= 8;
            self.bit_cnt -= 8;
        }
    }

    fn put_huff(&mut self, msb_code: u16, len: u8) {
        let mut rev = 0u32;
        let mut c = msb_code;
        for _ in 0..len {
            rev = (rev << 1) | u32::from(c & 1);
            c >>= 1;
        }
        self.put_bits(rev, len);
    }

    fn align_byte(&mut self) {
        if self.bit_cnt > 0 {
            self.bytes.push((self.bit_buf & ((1u64 << self.bit_cnt) - 1)) as u8);
            self.bit_buf = 0;
            self.bit_cnt = 0;
        }
    }

    fn put_bytes_aligned(&mut self, slice: &[u8]) {
        self.align_byte();
        self.bytes.extend_from_slice(slice);
    }
}

fn len_code(len: u16) -> (usize, u32, u8) {
    for i in (0..29).rev() {
        if len >= LENGTH_BASE[i] {
            let extra = (len - LENGTH_BASE[i]) as u32;
            return (257 + i, extra, LENGTH_EXTRA[i]);
        }
    }
    (257, 0, 0)
}

fn dist_code(dist: u16) -> (usize, u32, u8) {
    for i in (0..30).rev() {
        if dist >= DIST_BASE[i] {
            let extra = (dist - DIST_BASE[i]) as u32;
            return (i, extra, DIST_EXTRA[i]);
        }
    }
    (0, 0, 0)
}

fn canonical_codes_from_lengths(lengths: &[u8]) -> Vec<u16> {
    let mut bl_count = [0u16; 16];
    for &l in lengths {
        if l > 0 {
            bl_count[l as usize] += 1;
        }
    }
    let mut next_code = [0u16; 16];
    let mut code = 0u16;
    for bits in 1..=15 {
        code = (code + bl_count[bits - 1]) << 1;
        next_code[bits] = code;
    }
    let mut codes = vec![0u16; lengths.len()];
    for (sym, &l) in lengths.iter().enumerate() {
        if l > 0 {
            codes[sym] = next_code[l as usize];
            next_code[l as usize] += 1;
        }
    }
    codes
}

/// Build length-limited (`<= max_bits`) Kraft-exact canonical Huffman code lengths for `freqs`.
fn build_limited_lengths(freqs: &[u32], max_bits: u8) -> Vec<u8> {
    let n = freqs.len();
    let mut lengths = vec![0u8; n];
    let mut active: Vec<usize> = (0..n).filter(|&i| freqs[i] > 0).collect();

    if active.is_empty() {
        return lengths;
    }
    if active.len() == 1 {
        let only = active[0];
        lengths[only] = 1;
        let dummy = if only == 0 { 1 } else { 0 };
        if dummy < n {
            lengths[dummy] = 1;
        }
        return lengths;
    }

    // Standard Huffman tree construction to obtain unconstrained depths.
    #[derive(Clone, Copy)]
    struct Node {
        weight: u64,
        left: Option<usize>,
        right: Option<usize>,
        sym: Option<usize>,
    }

    let mut nodes: Vec<Node> = active
        .iter()
        .map(|&s| Node {
            weight: u64::from(freqs[s]),
            left: None,
            right: None,
            sym: Some(s),
        })
        .collect();
    let mut pool: Vec<usize> = (0..nodes.len()).collect();

    while pool.len() > 1 {
        pool.sort_by(|&a, &b| nodes[b].weight.cmp(&nodes[a].weight));
        let n1 = pool.pop().unwrap();
        let n2 = pool.pop().unwrap();
        let parent = nodes.len();
        nodes.push(Node {
            weight: nodes[n1].weight + nodes[n2].weight,
            left: Some(n1),
            right: Some(n2),
            sym: None,
        });
        pool.push(parent);
    }

    let mut stack = vec![(pool[0], 0u8)];
    let mut overflowed = false;
    while let Some((idx, depth)) = stack.pop() {
        let node = nodes[idx];
        if let Some(sym) = node.sym {
            let d = depth.max(1);
            if d > max_bits {
                overflowed = true;
                lengths[sym] = max_bits;
            } else {
                lengths[sym] = d;
            }
        } else {
            if let Some(l) = node.left {
                stack.push((l, depth.saturating_add(1)));
            }
            if let Some(r) = node.right {
                stack.push((r, depth.saturating_add(1)));
            }
        }
    }

    if !overflowed {
        return lengths;
    }

    // Two-pass Kraft rebalancing for `max_bits` ceiling.
    active.sort_by_key(|&s| (freqs[s], s));
    let target_kraft = 1u64 << max_bits;
    let mut kraft: u64 = active
        .iter()
        .map(|&s| 1u64 << (max_bits - lengths[s]))
        .sum();

    // Pass A: lengthen low-frequency codes with `len < max_bits` until `kraft <= target_kraft`.
    while kraft > target_kraft {
        // Pick lowest-frequency symbol with largest `len < max_bits` (smallest Kraft step first).
        let mut chosen = None;
        let mut best_len = 0u8;
        for &s in &active {
            let l = lengths[s];
            if l < max_bits && l > best_len {
                best_len = l;
                chosen = Some(s);
            }
        }
        let s = chosen.expect("active tree with kraft > 2^M must have symbol with len < M");
        let old_w = 1u64 << (max_bits - lengths[s]);
        lengths[s] += 1;
        let new_w = 1u64 << (max_bits - lengths[s]);
        kraft -= old_w - new_w;
    }

    // Pass B: shorten highest-frequency codes where delta fits `target_kraft - kraft`.
    for &s in active.iter().rev() {
        while kraft < target_kraft && lengths[s] > 1 {
            let delta = 1u64 << (max_bits - lengths[s]);
            if kraft + delta <= target_kraft {
                lengths[s] -= 1;
                kraft += delta;
            } else {
                break;
            }
        }
    }
    debug_assert_eq!(kraft, target_kraft);
    lengths
}

fn rle_encode_lengths(combined: &[u8]) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < combined.len() {
        let val = combined[i];
        let mut run = 1usize;
        while i + run < combined.len() && combined[i + run] == val {
            run += 1;
        }
        if val == 0 {
            let mut rem = run;
            while rem >= 11 {
                let take = rem.min(138);
                out.push((18, (take - 11) as u8));
                rem -= take;
            }
            if rem >= 3 {
                out.push((17, (rem - 3) as u8));
                rem = 0;
            }
            for _ in 0..rem {
                out.push((0, 0));
            }
        } else {
            out.push((val, 0));
            let mut rem = run - 1;
            while rem >= 3 {
                let take = rem.min(6);
                out.push((16, (take - 3) as u8));
                rem -= take;
            }
            for _ in 0..rem {
                out.push((val, 0));
            }
        }
        i += run;
    }
    out
}

pub struct DeflateCore {
    mode: WrapMode,
    level: u8,
    header_emitted: bool,
    finished: bool,
    buf: Vec<u8>,
    hist_len: usize,
    bit_writer: BitWriter,
    out_queue: VecDeque<u8>,
    pub checksum: u32,
    plain_total: u32,
}

impl DeflateCore {
    pub fn new(mode: WrapMode, level: i32) -> Option<Self> {
        let norm_level = if level == -1 {
            6u8
        } else if (0..=9).contains(&level) {
            level as u8
        } else {
            return None;
        };
        if matches!(mode, WrapMode::Auto) {
            return None;
        }
        Some(Self {
            mode,
            level: norm_level,
            header_emitted: false,
            finished: false,
            buf: Vec::with_capacity(MAX_WINDOW + BLOCK_CAP),
            hist_len: 0,
            bit_writer: BitWriter::default(),
            out_queue: VecDeque::with_capacity(8192),
            checksum: if matches!(mode, WrapMode::Gzip) { 0 } else { 1 },
            plain_total: 0,
        })
    }

    pub fn reset(&mut self) {
        self.header_emitted = false;
        self.finished = false;
        self.buf.clear();
        self.hist_len = 0;
        self.bit_writer = BitWriter::default();
        self.out_queue.clear();
        self.checksum = if matches!(self.mode, WrapMode::Gzip) { 0 } else { 1 };
        self.plain_total = 0;
    }

    fn flush_writer_to_queue(&mut self) {
        for b in self.bit_writer.bytes.drain(..) {
            self.out_queue.push_back(b);
        }
    }

    fn emit_header_if_needed(&mut self) {
        if self.header_emitted {
            return;
        }
        self.header_emitted = true;
        match self.mode {
            WrapMode::Raw | WrapMode::Auto => {}
            WrapMode::Zlib => {
                let cmf = 0x78u8;
                let flevel: u8 = match self.level {
                    0 | 1 => 0,
                    2..=5 => 1,
                    6 => 2,
                    _ => 3,
                };
                let mut flg = flevel << 6;
                let rem = (((u16::from(cmf) << 8) | u16::from(flg)) % 31) as u8;
                if rem != 0 {
                    flg += 31 - rem;
                }
                self.out_queue.push_back(cmf);
                self.out_queue.push_back(flg);
            }
            WrapMode::Gzip => {
                let xfl = if self.level >= 9 { 2u8 } else if self.level <= 1 { 4u8 } else { 0u8 };
                let hdr = [0x1F, 0x8B, 0x08, 0x00, 0, 0, 0, 0, xfl, 0x03];
                for b in hdr {
                    self.out_queue.push_back(b);
                }
            }
        }
    }

    fn lz77_tokenize(&self, start: usize, end: usize) -> Vec<LzToken> {
        let mut tokens = Vec::with_capacity((end - start).max(16));
        if start >= end {
            return tokens;
        }
        let max_chain: usize = match self.level {
            1 => 4,
            2 | 3 => 8,
            4 | 5 => 16,
            6 => 40,
            7 | 8 => 80,
            _ => 128,
        };
        let lazy = self.level >= 4;

        let mut head = vec![usize::MAX; HASH_SIZE];
        let mut prev = vec![usize::MAX; self.buf.len()];
        let hash3 = |b: &[u8], p: usize| -> usize {
            (((usize::from(b[p]) << 8) ^ (usize::from(b[p + 1]) << 4) ^ usize::from(b[p + 2]))
                .wrapping_mul(2654435761))
                >> (32 - HASH_BITS)
                & (HASH_SIZE - 1)
        };

        // Seed dictionary from preceding 32 KiB sliding window.
        let seed_from = start.saturating_sub(MAX_WINDOW);
        for p in seed_from..start.saturating_sub(2) {
            if p + 2 < end {
                let h = hash3(&self.buf, p);
                prev[p] = head[h];
                head[h] = p;
            }
        }

        let find_match = |pos: usize, head: &[usize], prev: &[usize]| -> (usize, usize) {
            if pos + 3 > end {
                return (0, 0);
            }
            let h = hash3(&self.buf, pos);
            let mut cand = head[h];
            let min_pos = pos.saturating_sub(MAX_WINDOW);
            let max_len = (end - pos).min(258);
            let mut best_len = 2usize;
            let mut best_dist = 0usize;
            let mut steps = 0usize;

            while cand != usize::MAX && cand >= min_pos && steps < max_chain {
                if cand < pos && self.buf[cand + best_len.min(max_len - 1)] == self.buf[pos + best_len.min(max_len - 1)]
                    && self.buf[cand] == self.buf[pos]
                    && self.buf[cand + 1] == self.buf[pos + 1]
                {
                    let mut l = 2usize;
                    while l < max_len && self.buf[cand + l] == self.buf[pos + l] {
                        l += 1;
                    }
                    if l > best_len {
                        best_len = l;
                        best_dist = pos - cand;
                        if best_len == max_len {
                            break;
                        }
                    }
                }
                cand = prev[cand];
                steps += 1;
            }
            if best_len >= 3 {
                (best_len, best_dist)
            } else {
                (0, 0)
            }
        };

        let mut pos = start;
        while pos < end {
            let (mut mlen, mut mdist) = find_match(pos, &head, &prev);
            if pos + 3 <= end {
                let h = hash3(&self.buf, pos);
                prev[pos] = head[h];
                head[h] = pos;
            }

            if mlen >= 3 && lazy && pos + 1 < end {
                let (next_len, next_dist) = find_match(pos + 1, &head, &prev);
                if next_len > mlen + 1 {
                    tokens.push(LzToken::Lit(self.buf[pos]));
                    pos += 1;
                    if pos + 3 <= end {
                        let h = hash3(&self.buf, pos);
                        prev[pos] = head[h];
                        head[h] = pos;
                    }
                    mlen = next_len;
                    mdist = next_dist;
                }
            }

            if mlen >= 3 {
                tokens.push(LzToken::Match {
                    len: mlen as u16,
                    dist: mdist as u16,
                });
                for step in 1..mlen {
                    let p = pos + step;
                    if p + 3 <= end {
                        let h = hash3(&self.buf, p);
                        prev[p] = head[h];
                        head[h] = p;
                    }
                }
                pos += mlen;
            } else {
                tokens.push(LzToken::Lit(self.buf[pos]));
                pos += 1;
            }
        }
        tokens
    }

    fn emit_block(&mut self, bfinal: bool) {
        let raw_start = self.hist_len;
        let raw_end = self.buf.len();
        let raw_len = raw_end - raw_start;

        if self.level == 0 {
            self.emit_stored_chunks(raw_start, raw_end, bfinal);
            self.slide_window();
            self.flush_writer_to_queue();
            return;
        }

        let tokens = self.lz77_tokenize(raw_start, raw_end);

        // Compute fixed Huffman bit cost and frequencies for dynamic Huffman.
        let mut lit_freqs = [0u32; 286];
        let mut dist_freqs = [0u32; 30];
        let mut fixed_bits = 3usize;

        let mut fixed_lit_lens = [0u8; 288];
        for (i, l) in fixed_lit_lens.iter_mut().enumerate() {
            *l = match i {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            };
        }

        for &tok in &tokens {
            match tok {
                LzToken::Lit(b) => {
                    lit_freqs[b as usize] += 1;
                    fixed_bits += usize::from(fixed_lit_lens[b as usize]);
                }
                LzToken::Match { len, dist } => {
                    let (lsym, _, lex) = len_code(len);
                    let (dsym, _, dex) = dist_code(dist);
                    lit_freqs[lsym] += 1;
                    dist_freqs[dsym] += 1;
                    fixed_bits += usize::from(fixed_lit_lens[lsym]) + usize::from(lex) + 5 + usize::from(dex);
                }
            }
        }
        lit_freqs[256] = 1;
        fixed_bits += 7; // EOB

        let stored_pad = (8 - ((self.bit_writer.bit_cnt + 3) % 8)) % 8;
        let stored_chunks = (raw_len / 65535) + 1;
        let stored_bits = if raw_len <= 65535 {
            3 + (stored_pad as usize) + 32 + raw_len * 8
        } else {
            stored_chunks * 40 + raw_len * 8
        };

        // Build dynamic Huffman candidate when block is non-trivial.
        let mut dyn_plan: Option<(usize, usize, usize, Vec<u8>, Vec<(u8, u8)>, Vec<u8>, Vec<u8>)> = None;
        if tokens.len() >= 32 {
            let mut any_dist = false;
            for &f in &dist_freqs {
                if f > 0 {
                    any_dist = true;
                    break;
                }
            }
            if !any_dist {
                dist_freqs[0] = 1;
            }
            let lit_lens = build_limited_lengths(&lit_freqs, 15);
            let dist_lens = build_limited_lengths(&dist_freqs, 15);

            let mut hlit = 286usize;
            while hlit > 257 && lit_lens[hlit - 1] == 0 {
                hlit -= 1;
            }
            let mut hdist = 30usize;
            while hdist > 1 && dist_lens[hdist - 1] == 0 {
                hdist -= 1;
            }

            let mut combined = Vec::with_capacity(hlit + hdist);
            combined.extend_from_slice(&lit_lens[..hlit]);
            combined.extend_from_slice(&dist_lens[..hdist]);
            let rle = rle_encode_lengths(&combined);

            let mut cl_freqs = [0u32; 19];
            for &(sym, _) in &rle {
                cl_freqs[sym as usize] += 1;
            }
            let cl_lens = build_limited_lengths(&cl_freqs, 7);
            let mut hclen = 19usize;
            while hclen > 4 && cl_lens[CODE_LEN_ORDER[hclen - 1]] == 0 {
                hclen -= 1;
            }

            let mut dyn_bits = 3 + 14 + hclen * 3;
            for &(sym, _) in &rle {
                let extra = match sym {
                    16 => 2,
                    17 => 3,
                    18 => 7,
                    _ => 0,
                };
                dyn_bits += usize::from(cl_lens[sym as usize]) + extra;
            }
            for (s, &f) in lit_freqs.iter().enumerate() {
                if f > 0 {
                    let ex = if s >= 257 { usize::from(LENGTH_EXTRA[s - 257]) } else { 0 };
                    dyn_bits += (f as usize) * (usize::from(lit_lens[s]) + ex);
                }
            }
            for (s, &f) in dist_freqs.iter().enumerate() {
                if f > 0 {
                    dyn_bits += (f as usize) * (usize::from(dist_lens[s]) + usize::from(DIST_EXTRA[s]));
                }
            }
            dyn_plan = Some((dyn_bits, hlit, hdist, cl_lens, rle, lit_lens, dist_lens));
        }

        let dyn_bits = dyn_plan.as_ref().map_or(usize::MAX, |p| p.0);

        if stored_bits <= fixed_bits && stored_bits <= dyn_bits {
            self.emit_stored_chunks(raw_start, raw_end, bfinal);
        } else if dyn_bits < fixed_bits {
            let (_, hlit, hdist, cl_lens, rle, lit_lens, dist_lens) = dyn_plan.unwrap();
            let mut hclen = 19usize;
            while hclen > 4 && cl_lens[CODE_LEN_ORDER[hclen - 1]] == 0 {
                hclen -= 1;
            }
            let cl_codes = canonical_codes_from_lengths(&cl_lens);
            let lit_codes = canonical_codes_from_lengths(&lit_lens);
            let dist_codes = canonical_codes_from_lengths(&dist_lens);

            self.bit_writer.put_bits(u32::from(bfinal), 1);
            self.bit_writer.put_bits(2, 2);
            self.bit_writer.put_bits((hlit - 257) as u32, 5);
            self.bit_writer.put_bits((hdist - 1) as u32, 5);
            self.bit_writer.put_bits((hclen - 4) as u32, 4);
            for &ord in CODE_LEN_ORDER.iter().take(hclen) {
                self.bit_writer.put_bits(u32::from(cl_lens[ord]), 3);
            }
            for (sym, extra_val) in rle {
                self.bit_writer.put_huff(cl_codes[sym as usize], cl_lens[sym as usize]);
                match sym {
                    16 => self.bit_writer.put_bits(u32::from(extra_val), 2),
                    17 => self.bit_writer.put_bits(u32::from(extra_val), 3),
                    18 => self.bit_writer.put_bits(u32::from(extra_val), 7),
                    _ => {}
                }
            }
            Self::write_tokens(&mut self.bit_writer, &tokens, &lit_codes, &lit_lens, &dist_codes, &dist_lens);
        } else {
            let fixed_lit_codes = canonical_codes_from_lengths(&fixed_lit_lens);
            let fixed_dist_lens = [5u8; 30];
            let fixed_dist_codes = canonical_codes_from_lengths(&fixed_dist_lens);

            self.bit_writer.put_bits(u32::from(bfinal), 1);
            self.bit_writer.put_bits(1, 2);
            Self::write_tokens(
                &mut self.bit_writer,
                &tokens,
                &fixed_lit_codes,
                &fixed_lit_lens,
                &fixed_dist_codes,
                &fixed_dist_lens,
            );
        }

        self.slide_window();
        self.flush_writer_to_queue();
    }

    fn write_tokens(
        bw: &mut BitWriter,
        tokens: &[LzToken],
        lit_codes: &[u16],
        lit_lens: &[u8],
        dist_codes: &[u16],
        dist_lens: &[u8],
    ) {
        for &tok in tokens {
            match tok {
                LzToken::Lit(b) => {
                    bw.put_huff(lit_codes[b as usize], lit_lens[b as usize]);
                }
                LzToken::Match { len, dist } => {
                    let (lsym, lex_val, lex_bits) = len_code(len);
                    bw.put_huff(lit_codes[lsym], lit_lens[lsym]);
                    bw.put_bits(lex_val, lex_bits);
                    let (dsym, dex_val, dex_bits) = dist_code(dist);
                    bw.put_huff(dist_codes[dsym], dist_lens[dsym]);
                    bw.put_bits(dex_val, dex_bits);
                }
            }
        }
        bw.put_huff(lit_codes[256], lit_lens[256]);
    }

    fn emit_stored_chunks(&mut self, start: usize, end: usize, bfinal: bool) {
        if start == end {
            self.bit_writer.put_bits(u32::from(bfinal), 1);
            self.bit_writer.put_bits(0, 2);
            self.bit_writer.put_bytes_aligned(&[0x00, 0x00, 0xFF, 0xFF]);
            return;
        }
        let mut pos = start;
        while pos < end {
            let chunk = (end - pos).min(65535);
            let is_last = bfinal && (pos + chunk == end);
            self.bit_writer.put_bits(u32::from(is_last), 1);
            self.bit_writer.put_bits(0, 2);
            self.bit_writer.align_byte();
            let len16 = chunk as u16;
            let nlen16 = !len16;
            self.bit_writer.bytes.extend_from_slice(&len16.to_le_bytes());
            self.bit_writer.bytes.extend_from_slice(&nlen16.to_le_bytes());
            self.bit_writer.bytes.extend_from_slice(&self.buf[pos..pos + chunk]);
            pos += chunk;
        }
    }

    fn slide_window(&mut self) {
        if self.buf.len() > MAX_WINDOW {
            let drop_count = self.buf.len() - MAX_WINDOW;
            self.buf.drain(..drop_count);
        }
        self.hist_len = self.buf.len();
    }

    fn drain_output(&mut self, dst: &mut [u8]) -> usize {
        let take = dst.len().min(self.out_queue.len());
        for slot in dst.iter_mut().take(take) {
            *slot = self.out_queue.pop_front().unwrap();
        }
        take
    }

    pub fn step(&mut self, input: &[u8], output: &mut [u8], flush: i32) -> (usize, usize, DeflateStatus) {
        if !matches!(flush, Z_NO_FLUSH | Z_PARTIAL_FLUSH | Z_SYNC_FLUSH | Z_FULL_FLUSH | Z_FINISH) {
            return (0, 0, DeflateStatus::StreamError);
        }
        self.emit_header_if_needed();

        let mut in_pos = 0usize;
        let mut out_pos = self.drain_output(output);

        while in_pos < input.len() && !self.finished {
            let cur_block = self.buf.len() - self.hist_len;
            let take = (BLOCK_CAP - cur_block).min(input.len() - in_pos);
            let slice = &input[in_pos..in_pos + take];
            self.buf.extend_from_slice(slice);
            match self.mode {
                WrapMode::Zlib => self.checksum = adler32_update(self.checksum, slice),
                WrapMode::Gzip => {
                    self.checksum = crc32_update(self.checksum, slice);
                    self.plain_total = self.plain_total.wrapping_add(slice.len() as u32);
                }
                WrapMode::Raw | WrapMode::Auto => {}
            }
            in_pos += take;

            if self.buf.len() - self.hist_len >= BLOCK_CAP {
                let is_final = flush == Z_FINISH && in_pos == input.len();
                self.emit_block(is_final);
                if is_final {
                    self.append_trailer();
                    self.finished = true;
                }
                out_pos += self.drain_output(&mut output[out_pos..]);
                if out_pos == output.len() && self.out_queue.len() >= 16384 {
                    break;
                }
            }
        }

        if in_pos == input.len() && !self.finished {
            match flush {
                Z_NO_FLUSH => {}
                Z_PARTIAL_FLUSH | Z_SYNC_FLUSH | Z_FULL_FLUSH => {
                    if self.buf.len() > self.hist_len {
                        self.emit_block(false);
                    }
                    // Sync-flush empty stored block aligning stream to a byte boundary (`00 00 FF FF`).
                    self.bit_writer.put_bits(0, 1);
                    self.bit_writer.put_bits(0, 2);
                    self.bit_writer.put_bytes_aligned(&[0x00, 0x00, 0xFF, 0xFF]);
                    self.flush_writer_to_queue();
                    if flush == Z_FULL_FLUSH {
                        self.buf.clear();
                        self.hist_len = 0;
                    }
                }
                Z_FINISH => {
                    self.emit_block(true);
                    self.append_trailer();
                    self.finished = true;
                }
                _ => {}
            }
            out_pos += self.drain_output(&mut output[out_pos..]);
        }

        let status = if self.finished && self.out_queue.is_empty() {
            DeflateStatus::StreamEnd
        } else if in_pos == 0 && out_pos == 0 && flush == Z_NO_FLUSH {
            DeflateStatus::BufError
        } else {
            DeflateStatus::Ok
        };
        (in_pos, out_pos, status)
    }

    fn append_trailer(&mut self) {
        self.bit_writer.align_byte();
        match self.mode {
            WrapMode::Zlib => {
                self.bit_writer.bytes.extend_from_slice(&self.checksum.to_be_bytes());
            }
            WrapMode::Gzip => {
                self.bit_writer.bytes.extend_from_slice(&self.checksum.to_le_bytes());
                self.bit_writer.bytes.extend_from_slice(&self.plain_total.to_le_bytes());
            }
            WrapMode::Raw | WrapMode::Auto => {}
        }
        self.flush_writer_to_queue();
    }
}

pub fn deflate_bound_calc(source_len: usize) -> usize {
    source_len
        .saturating_add(source_len >> 12)
        .saturating_add(source_len >> 14)
        .saturating_add(source_len >> 25)
        .saturating_add(32)
}
