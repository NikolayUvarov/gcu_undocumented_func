//! `#![forbid(unsafe_code)]` RFC 9649 WebP Lossless (`VP8L`) bitstream decoder and encoder
//! (`ports/libwebp/`, 650-DEV-0010).
#![forbid(unsafe_code)]

use alloc::vec;
use alloc::vec::Vec;

const MAX_DIM: usize = 16_383;
const MAX_PIXELS: usize = 64_000_000;
const COLOR_CACHE_MULT: u32 = 0x1e35_a7bd;

const CODE_LENGTH_CODE_ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// RFC 9649 §4.2.2 120-entry 2D spatial distance LUT `(dx, dy)` where `dist = dx + dy * width`.
const DISTANCE_MAP: [(isize, isize); 120] = [
    (0, 1),  (1, 0),  (1, 1),  (-1, 1), (0, 2),  (2, 0),  (1, 2),  (-1, 2),
    (2, 1),  (-2, 1), (2, 2),  (-2, 2), (0, 3),  (3, 0),  (1, 3),  (-1, 3),
    (3, 1),  (-3, 1), (2, 3),  (-2, 3), (3, 2),  (-3, 2), (0, 4),  (4, 0),
    (1, 4),  (-1, 4), (4, 1),  (-4, 1), (3, 3),  (-3, 3), (2, 4),  (-2, 4),
    (4, 2),  (-4, 2), (0, 5),  (3, 4),  (-3, 4), (4, 3),  (-4, 3), (5, 0),
    (1, 5),  (-1, 5), (5, 1),  (-5, 1), (2, 5),  (-2, 5), (5, 2),  (-5, 2),
    (4, 4),  (-4, 4), (3, 5),  (-3, 5), (5, 3),  (-5, 3), (0, 6),  (6, 0),
    (1, 6),  (-1, 6), (6, 1),  (-6, 1), (2, 6),  (-2, 6), (6, 2),  (-6, 2),
    (4, 5),  (-4, 5), (5, 4),  (-5, 4), (3, 6),  (-3, 6), (6, 3),  (-6, 3),
    (0, 7),  (7, 0),  (1, 7),  (-1, 7), (5, 5),  (-5, 5), (7, 1),  (-7, 1),
    (4, 6),  (-4, 6), (6, 4),  (-6, 4), (2, 7),  (-2, 7), (7, 2),  (-7, 2),
    (3, 7),  (-3, 7), (7, 3),  (-7, 3), (5, 6),  (-5, 6), (6, 5),  (-6, 5),
    (8, 0),  (4, 7),  (-4, 7), (7, 4),  (-7, 4), (8, 1),  (8, 2),  (6, 6),
    (-6, 6), (8, 3),  (5, 7),  (-5, 7), (7, 5),  (-7, 5), (8, 4),  (6, 7),
    (-6, 7), (7, 6),  (-7, 6), (8, 5),  (7, 7),  (-7, 7), (8, 6),  (8, 7),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vp8lError {
    NotEnoughData,
    Bitstream(&'static str),
    Unsupported(&'static str),
}

pub struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u64,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn refill(&mut self) {
        while self.bit_count <= 56 && self.byte_pos < self.data.len() {
            self.bit_buf |= u64::from(self.data[self.byte_pos]) << self.bit_count;
            self.byte_pos += 1;
            self.bit_count += 8;
        }
    }

    pub fn read_bits(&mut self, n: u8) -> Result<u32, Vp8lError> {
        if n == 0 {
            return Ok(0);
        }
        if self.bit_count < n {
            self.refill();
            if self.bit_count < n {
                return Err(Vp8lError::NotEnoughData);
            }
        }
        let mask = if n == 32 { u64::MAX } else { (1u64 << n) - 1 };
        let val = (self.bit_buf & mask) as u32;
        self.bit_buf >>= n;
        self.bit_count -= n;
        Ok(val)
    }
}

#[derive(Clone)]
enum PrefixTree {
    Single(u16),
    Table {
        max_len: u8,
        /// Fast direct lookup indexed by reversed `max_len`-bit word: `(len << 16) | sym`.
        entries: Vec<u32>,
    },
}

impl PrefixTree {
    fn from_lengths(lengths: &[u8]) -> Result<Self, Vp8lError> {
        let mut counts = [0u32; 16];
        let mut max_len = 0u8;
        let mut last_sym = 0u16;
        let mut non_zero = 0u32;
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 15 {
                return Err(Vp8lError::Bitstream("VP8L Huffman code length > 15"));
            }
            if len > 0 {
                counts[len as usize] += 1;
                max_len = max_len.max(len);
                last_sym = sym as u16;
                non_zero += 1;
            }
        }
        if non_zero == 0 {
            return Err(Vp8lError::Bitstream("empty VP8L prefix tree"));
        }
        if non_zero == 1 {
            // Single-symbol normal prefix tree must have length 1; in simple mode length 0 is built directly.
            if max_len != 1 {
                return Err(Vp8lError::Bitstream("invalid single-symbol normal prefix length"));
            }
        } else {
            let mut space = 1i32 << 15;
            for len in 1..=15usize {
                space -= (counts[len] as i32) * (1i32 << (15 - len));
            }
            if space != 0 {
                return Err(Vp8lError::Bitstream("incomplete or oversubscribed VP8L prefix tree"));
            }
        }

        let mut next_code = [0u32; 16];
        let mut code = 0u32;
        for bits in 1..=15usize {
            code = (code + counts[bits - 1]) << 1;
            next_code[bits] = code;
        }

        let tbl_size = 1usize << max_len;
        let mut entries = vec![0u32; tbl_size];
        for (sym, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let c = next_code[len as usize];
            next_code[len as usize] += 1;
            let rev = reverse_bits(c as u16, len) as usize;
            let step = 1usize << len;
            let packed = (u32::from(len) << 16) | (sym as u32);
            let mut idx = rev;
            while idx < tbl_size {
                entries[idx] = packed;
                idx += step;
            }
        }
        let _ = last_sym;
        Ok(Self::Table { max_len, entries })
    }

    #[inline]
    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, Vp8lError> {
        match self {
            Self::Single(sym) => Ok(*sym),
            Self::Table { max_len, entries } => {
                if br.bit_count < *max_len {
                    br.refill();
                }
                let avail = br.bit_count.min(*max_len);
                let mask = (1u64 << avail) - 1;
                let peek = (br.bit_buf & mask) as usize;
                let entry = entries[peek];
                let len = (entry >> 16) as u8;
                if len == 0 || len > br.bit_count {
                    return Err(Vp8lError::NotEnoughData);
                }
                br.bit_buf >>= len;
                br.bit_count -= len;
                Ok((entry & 0xFFFF) as u16)
            }
        }
    }
}

#[inline]
fn reverse_bits(mut v: u16, len: u8) -> u16 {
    let mut out = 0u16;
    for _ in 0..len {
        out = (out << 1) | (v & 1);
        v >>= 1;
    }
    out
}

#[derive(Clone)]
struct PrefixGroup {
    trees: [PrefixTree; 5],
}

fn read_prefix_tree(br: &mut BitReader<'_>, alphabet_size: usize) -> Result<PrefixTree, Vp8lError> {
    let is_simple = br.read_bits(1)? != 0;
    if is_simple {
        let num_syms = 1 + br.read_bits(1)? as usize;
        let is_first_8 = br.read_bits(1)? != 0;
        let sym0 = br.read_bits(if is_first_8 { 8 } else { 1 })? as usize;
        if sym0 >= alphabet_size {
            return Err(Vp8lError::Bitstream("VP8L simple symbol out of range"));
        }
        if num_syms == 1 {
            return Ok(PrefixTree::Single(sym0 as u16));
        }
        let sym1 = br.read_bits(8)? as usize;
        if sym1 >= alphabet_size || sym1 == sym0 {
            return Err(Vp8lError::Bitstream("VP8L invalid second simple symbol"));
        }
        return Ok(PrefixTree::Table {
            max_len: 1,
            entries: vec![(1u32 << 16) | (sym0 as u32), (1u32 << 16) | (sym1 as u32)],
        });
    }

    let num_code_lengths = 4 + br.read_bits(4)? as usize;
    let mut cl_lengths = [0u8; 19];
    for i in 0..num_code_lengths {
        cl_lengths[CODE_LENGTH_CODE_ORDER[i]] = br.read_bits(3)? as u8;
    }
    let cl_tree = build_cl_tree(&cl_lengths)?;

    let max_symbol = if br.read_bits(1)? != 0 {
        let len_nbits = 2 + 2 * (br.read_bits(3)? as u8);
        let ms = 2 + br.read_bits(len_nbits)? as usize;
        ms.min(alphabet_size)
    } else {
        alphabet_size
    };

    let mut lengths = vec![0u8; alphabet_size];
    let mut prev_nz = 8u8;
    let mut i = 0usize;
    let mut remaining = max_symbol;
    while i < alphabet_size && remaining > 0 {
        remaining -= 1;
        let code = cl_tree.decode(br)? as u8;
        if code < 16 {
            lengths[i] = code;
            i += 1;
            if code != 0 {
                prev_nz = code;
            }
        } else {
            let (repeat, val) = match code {
                16 => (3 + br.read_bits(2)? as usize, prev_nz),
                17 => (3 + br.read_bits(3)? as usize, 0u8),
                18 => (11 + br.read_bits(7)? as usize, 0u8),
                _ => return Err(Vp8lError::Bitstream("invalid VP8L code-length symbol")),
            };
            if i + repeat > alphabet_size {
                return Err(Vp8lError::Bitstream("VP8L code-length repeat overflow"));
            }
            for slot in &mut lengths[i..i + repeat] {
                *slot = val;
            }
            i += repeat;
        }
    }

    // In VP8L normal mode, a single symbol with length > 0 consumes 0 bits per RFC 9649 §3.5.
    let mut nz_count = 0usize;
    let mut only_sym = 0u16;
    for (s, &l) in lengths.iter().enumerate() {
        if l > 0 {
            nz_count += 1;
            only_sym = s as u16;
        }
    }
    if nz_count == 1 {
        return Ok(PrefixTree::Single(only_sym));
    }

    PrefixTree::from_lengths(&lengths)
}

fn build_cl_tree(cl_lengths: &[u8; 19]) -> Result<PrefixTree, Vp8lError> {
    let mut nz = 0usize;
    let mut only = 0u16;
    for (s, &l) in cl_lengths.iter().enumerate() {
        if l > 0 {
            nz += 1;
            only = s as u16;
        }
    }
    if nz == 1 {
        return Ok(PrefixTree::Single(only));
    }
    PrefixTree::from_lengths(cl_lengths)
}

enum Transform {
    Predictor {
        bits: u8,
        width: usize,
        data: Vec<u32>,
    },
    Color {
        bits: u8,
        width: usize,
        data: Vec<u32>,
    },
    SubtractGreen,
    ColorIndexing {
        width_bits: u8,
        orig_width: usize,
        palette: Vec<u32>,
    },
}

pub fn probe_vp8l_header(chunk: &[u8]) -> Result<(usize, usize, bool), Vp8lError> {
    if chunk.len() < 5 {
        return Err(Vp8lError::NotEnoughData);
    }
    if chunk[0] != 0x2F {
        return Err(Vp8lError::Bitstream("missing 0x2F VP8L signature"));
    }
    let b = u32::from_le_bytes([chunk[1], chunk[2], chunk[3], chunk[4]]);
    let width = ((b & 0x3FFF) as usize) + 1;
    let height = (((b >> 14) & 0x3FFF) as usize) + 1;
    let has_alpha = ((b >> 28) & 1) != 0;
    let version = (b >> 29) & 7;
    if version != 0 {
        return Err(Vp8lError::Unsupported("unsupported VP8L version"));
    }
    if width > MAX_DIM || height > MAX_DIM || width * height > MAX_PIXELS {
        return Err(Vp8lError::Bitstream("VP8L dimensions exceed limit"));
    }
    Ok((width, height, has_alpha))
}

/// Decodes a `VP8L` chunk payload (starting with `0x2F` signature) into packed `0xAARRGGBB` pixels.
pub fn decode_vp8l_argb(chunk: &[u8]) -> Result<(usize, usize, bool, Vec<u32>), Vp8lError> {
    let (orig_w, orig_h, has_alpha) = probe_vp8l_header(chunk)?;
    let mut br = BitReader::new(&chunk[5..]);

    let mut cur_w = orig_w;
    let mut seen_transforms = 0u8;
    let mut transforms = Vec::new();

    while br.read_bits(1)? != 0 {
        let ttype = br.read_bits(2)? as u8;
        if (seen_transforms & (1 << ttype)) != 0 {
            return Err(Vp8lError::Bitstream("duplicate VP8L transform"));
        }
        seen_transforms |= 1 << ttype;
        match ttype {
            0 => {
                let bits = (br.read_bits(3)? as u8) + 2;
                let tw = subsample_size(cur_w, bits);
                let th = subsample_size(orig_h, bits);
                let data = decode_image_stream(&mut br, tw, th, false)?;
                transforms.push(Transform::Predictor { bits, width: tw, data });
            }
            1 => {
                let bits = (br.read_bits(3)? as u8) + 2;
                let tw = subsample_size(cur_w, bits);
                let th = subsample_size(orig_h, bits);
                let data = decode_image_stream(&mut br, tw, th, false)?;
                transforms.push(Transform::Color { bits, width: tw, data });
            }
            2 => {
                transforms.push(Transform::SubtractGreen);
            }
            3 => {
                let pal_size = (br.read_bits(8)? as usize) + 1;
                let mut palette = decode_image_stream(&mut br, pal_size, 1, false)?;
                for i in 1..pal_size {
                    palette[i] = add_pixels_mod256(palette[i], palette[i - 1]);
                }
                let width_bits = if pal_size <= 2 {
                    3
                } else if pal_size <= 4 {
                    2
                } else if pal_size <= 16 {
                    1
                } else {
                    0
                };
                let prev_w = cur_w;
                cur_w = subsample_size(cur_w, width_bits);
                transforms.push(Transform::ColorIndexing {
                    width_bits,
                    orig_width: prev_w,
                    palette,
                });
            }
            _ => unreachable!(),
        }
    }

    let mut pixels = decode_image_stream(&mut br, cur_w, orig_h, true)?;
    let mut active_w = cur_w;
    for t in transforms.into_iter().rev() {
        apply_inverse_transform(&t, &mut pixels, &mut active_w, orig_h);
    }
    Ok((orig_w, orig_h, has_alpha, pixels))
}

/// Decodes a naked `VP8L` sub-image stream (used by both `VP8L` transforms and `ALPH` lossless alpha chunks).
pub fn decode_vp8l_headless_stream(data: &[u8], width: usize, height: usize) -> Result<Vec<u32>, Vp8lError> {
    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM || width * height > MAX_PIXELS {
        return Err(Vp8lError::Bitstream("invalid VP8L headless dimensions"));
    }
    let mut br = BitReader::new(data);
    decode_image_stream(&mut br, width, height, true)
}

fn subsample_size(size: usize, bits: u8) -> usize {
    (size + (1usize << bits) - 1) >> bits
}

fn decode_image_stream(
    br: &mut BitReader<'_>,
    width: usize,
    height: usize,
    is_top_level: bool,
) -> Result<Vec<u32>, Vp8lError> {
    let color_cache_bits = if br.read_bits(1)? != 0 {
        let bits = br.read_bits(4)? as u8;
        if !(1..=11).contains(&bits) {
            return Err(Vp8lError::Bitstream("invalid VP8L color_cache_bits"));
        }
        bits
    } else {
        0
    };

    let mut huff_bits = 0u8;
    let mut huff_w = 1usize;
    let mut huff_image: Vec<u32> = Vec::new();
    let mut num_groups = 1usize;

    if is_top_level && br.read_bits(1)? != 0 {
        huff_bits = (br.read_bits(3)? as u8) + 2;
        huff_w = subsample_size(width, huff_bits);
        let huff_h = subsample_size(height, huff_bits);
        huff_image = decode_image_stream(br, huff_w, huff_h, false)?;
        let mut max_g = 0usize;
        for p in &mut huff_image {
            let gid = ((*p >> 8) & 0xFFFF) as usize;
            *p = gid as u32;
            max_g = max_g.max(gid);
        }
        num_groups = max_g + 1;
        if num_groups > 4096 {
            return Err(Vp8lError::Bitstream("excessive VP8L meta prefix groups"));
        }
    }

    let green_alphabet = 256 + 24 + if color_cache_bits > 0 { 1usize << color_cache_bits } else { 0 };
    let mut groups = Vec::with_capacity(num_groups);
    for _ in 0..num_groups {
        let g = read_prefix_tree(br, green_alphabet)?;
        let r = read_prefix_tree(br, 256)?;
        let b = read_prefix_tree(br, 256)?;
        let a = read_prefix_tree(br, 256)?;
        let d = read_prefix_tree(br, 40)?;
        groups.push(PrefixGroup { trees: [g, r, b, a, d] });
    }

    let mut color_cache = if color_cache_bits > 0 {
        vec![0u32; 1usize << color_cache_bits]
    } else {
        Vec::new()
    };
    let cache_shift = 32u8.saturating_sub(color_cache_bits);

    let total_pixels = width * height;
    let mut out = vec![0u32; total_pixels];
    let mut pos = 0usize;

    while pos < total_pixels {
        let group_idx = if huff_bits == 0 {
            0
        } else {
            let x = pos % width;
            let y = pos / width;
            huff_image[(y >> huff_bits) * huff_w + (x >> huff_bits)] as usize
        };
        let grp = &groups[group_idx];
        let code = grp.trees[0].decode(br)? as usize;

        if code < 256 {
            let green = code as u32;
            let red = grp.trees[1].decode(br)? as u32;
            let blue = grp.trees[2].decode(br)? as u32;
            let alpha = grp.trees[3].decode(br)? as u32;
            let argb = (alpha << 24) | (red << 16) | (green << 8) | blue;
            out[pos] = argb;
            if color_cache_bits > 0 {
                color_cache[((COLOR_CACHE_MULT.wrapping_mul(argb)) >> cache_shift) as usize] = argb;
            }
            pos += 1;
        } else if code < 280 {
            let len_code = code - 256;
            let length = decode_lz77_prefix(br, len_code)?;
            let dist_sym = grp.trees[4].decode(br)? as usize;
            let dist_code = decode_lz77_prefix(br, dist_sym)?;
            let dist = map_distance_code(dist_code, width);
            if dist == 0 || dist > pos {
                return Err(Vp8lError::Bitstream("VP8L backward reference precedes image start"));
            }
            let copy_len = length.min(total_pixels - pos);
            for _ in 0..copy_len {
                let argb = out[pos - dist];
                out[pos] = argb;
                if color_cache_bits > 0 {
                    color_cache[((COLOR_CACHE_MULT.wrapping_mul(argb)) >> cache_shift) as usize] = argb;
                }
                pos += 1;
            }
        } else {
            let cache_idx = code - 280;
            let argb = color_cache[cache_idx];
            out[pos] = argb;
            pos += 1;
        }
    }

    Ok(out)
}

#[inline]
fn decode_lz77_prefix(br: &mut BitReader<'_>, prefix_code: usize) -> Result<usize, Vp8lError> {
    if prefix_code < 4 {
        return Ok(prefix_code + 1);
    }
    let extra_bits = ((prefix_code - 2) >> 1) as u8;
    let offset = (2 + (prefix_code & 1)) << extra_bits;
    let extra = br.read_bits(extra_bits)? as usize;
    Ok(offset + extra + 1)
}

#[inline]
fn map_distance_code(dist_code: usize, xsize: usize) -> usize {
    if dist_code > 120 {
        return dist_code - 120;
    }
    let (xi, yi) = DISTANCE_MAP[dist_code - 1];
    let d = xi + yi * (xsize as isize);
    if d <= 0 { 1 } else { d as usize }
}

#[inline]
fn add_pixels_mod256(a: u32, b: u32) -> u32 {
    let aa = ((a >> 24) + (b >> 24)) & 0xFF;
    let rr = (((a >> 16) & 0xFF) + ((b >> 16) & 0xFF)) & 0xFF;
    let gg = (((a >> 8) & 0xFF) + ((b >> 8) & 0xFF)) & 0xFF;
    let bb = ((a & 0xFF) + (b & 0xFF)) & 0xFF;
    (aa << 24) | (rr << 16) | (gg << 8) | bb
}

#[inline]
fn avg2(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xFEFE_FEFE) >> 1) + (a & b)
}

fn select_pred(l: u32, t: u32, tl: u32) -> u32 {
    let mut pa_minus_pb = 0i32;
    for shift in [0, 8, 16, 24] {
        let cl = ((l >> shift) & 0xFF) as i32;
        let ct = ((t >> shift) & 0xFF) as i32;
        let ctl = ((tl >> shift) & 0xFF) as i32;
        let p = cl + ct - ctl;
        pa_minus_pb += (p - ct).abs() - (p - cl).abs();
    }
    if pa_minus_pb <= 0 { t } else { l }
}

fn clamp_add_sub_full(a: u32, b: u32, c: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0, 8, 16, 24] {
        let va = ((a >> shift) & 0xFF) as i32;
        let vb = ((b >> shift) & 0xFF) as i32;
        let vc = ((c >> shift) & 0xFF) as i32;
        let cl = (va + vb - vc).clamp(0, 255) as u32;
        out |= cl << shift;
    }
    out
}

fn clamp_add_sub_half(a: u32, b: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0, 8, 16, 24] {
        let va = ((a >> shift) & 0xFF) as i32;
        let vb = ((b >> shift) & 0xFF) as i32;
        let cl = (va + (va - vb) / 2).clamp(0, 255) as u32;
        out |= cl << shift;
    }
    out
}

fn apply_inverse_transform(t: &Transform, pixels: &mut Vec<u32>, width: &mut usize, height: usize) {
    let w = *width;
    match t {
        Transform::SubtractGreen => {
            for p in pixels.iter_mut() {
                let g = (*p >> 8) & 0xFF;
                let r = ((*p >> 16) + g) & 0xFF;
                let b = (*p + g) & 0xFF;
                *p = (*p & 0xFF00_FF00) | (r << 16) | b;
            }
        }
        Transform::Color { bits, width: tw, data } => {
            for y in 0..height {
                for x in 0..w {
                    let c = data[(y >> bits) * tw + (x >> bits)];
                    let g2r = (c & 0xFF) as i8 as i32;
                    let g2b = ((c >> 8) & 0xFF) as i8 as i32;
                    let r2b = ((c >> 16) & 0xFF) as i8 as i32;

                    let argb = pixels[y * w + x];
                    let green = ((argb >> 8) & 0xFF) as i8 as i32;
                    let mut tmp_red = ((argb >> 16) & 0xFF) as i32;
                    let mut tmp_blue = (argb & 0xFF) as i32;

                    tmp_red = (tmp_red + ((g2r * green) >> 5)) & 0xFF;
                    tmp_blue = (tmp_blue + ((g2b * green) >> 5)) & 0xFF;
                    tmp_blue = (tmp_blue + ((r2b * (tmp_red as u8 as i8 as i32)) >> 5)) & 0xFF;
                    pixels[y * w + x] = (argb & 0xFF00_FF00) | ((tmp_red as u32) << 16) | (tmp_blue as u32);
                }
            }
        }
        Transform::Predictor { bits, width: tw, data } => {
            if pixels.is_empty() {
                return;
            }
            pixels[0] = add_pixels_mod256(pixels[0], 0xFF00_0000);
            for x in 1..w {
                pixels[x] = add_pixels_mod256(pixels[x], pixels[x - 1]);
            }
            for y in 1..height {
                let row = y * w;
                pixels[row] = add_pixels_mod256(pixels[row], pixels[row - w]);
                for x in 1..w {
                    let mode = ((data[(y >> bits) * tw + (x >> bits)] >> 8) & 0x0F) as u8;
                    let l = pixels[row + x - 1];
                    let top = pixels[row - w + x];
                    let tl = pixels[row - w + x - 1];
                    let tr = if x + 1 < w { pixels[row - w + x + 1] } else { pixels[row - w] };
                    let pred = match mode {
                        0 => 0xFF00_0000,
                        1 => l,
                        2 => top,
                        3 => tr,
                        4 => tl,
                        5 => avg2(avg2(l, tr), top),
                        6 => avg2(l, tl),
                        7 => avg2(l, top),
                        8 => avg2(tl, top),
                        9 => avg2(top, tr),
                        10 => avg2(avg2(l, tl), avg2(top, tr)),
                        11 => select_pred(l, top, tl),
                        12 => clamp_add_sub_full(l, top, tl),
                        13 => clamp_add_sub_half(avg2(l, top), tl),
                        _ => 0xFF00_0000,
                    };
                    pixels[row + x] = add_pixels_mod256(pixels[row + x], pred);
                }
            }
        }
        Transform::ColorIndexing { width_bits, orig_width, palette } => {
            let new_w = *orig_width;
            let mut unpacked = vec![0u32; new_w * height];
            if *width_bits == 0 {
                for y in 0..height {
                    for x in 0..new_w {
                        let idx = ((pixels[y * w + x] >> 8) & 0xFF) as usize;
                        unpacked[y * new_w + x] = palette.get(idx).copied().unwrap_or(0);
                    }
                }
            } else {
                let bits_per_pixel = 8u8 >> *width_bits;
                let pix_per_byte = 1usize << *width_bits;
                let mask = (1u32 << bits_per_pixel) - 1;
                for y in 0..height {
                    for x in 0..new_w {
                        let packed_green = (pixels[y * w + (x >> *width_bits)] >> 8) & 0xFF;
                        let sub = x & (pix_per_byte - 1);
                        let idx = ((packed_green >> (sub as u8 * bits_per_pixel)) & mask) as usize;
                        unpacked[y * new_w + x] = palette.get(idx).copied().unwrap_or(0);
                    }
                }
            }
            *pixels = unpacked;
            *width = new_w;
        }
    }
}

// ---------------------------------------------------------------------------
// RFC 9649 Lossless `VP8L` Encoder
// ---------------------------------------------------------------------------

struct BitWriter {
    out: Vec<u8>,
    bit_buf: u64,
    bit_count: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn write_bits(&mut self, bits: u32, count: u8) {
        if count == 0 {
            return;
        }
        let mask = if count == 32 { u64::MAX } else { (1u64 << count) - 1 };
        self.bit_buf |= (u64::from(bits) & mask) << self.bit_count;
        self.bit_count += count;
        while self.bit_count >= 8 {
            self.out.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf >>= 8;
            self.bit_count -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bit_count > 0 {
            self.out.push((self.bit_buf & 0xFF) as u8);
        }
        self.out
    }
}

enum EncToken {
    Literal(u32),
    Copy { len: usize, dist_code: usize },
    Cache(u16),
}

fn encode_lz77_prefix(value: usize) -> (usize, u8, u32) {
    let v = value - 1;
    if v < 4 {
        return (v, 0, 0);
    }
    let msb = (usize::BITS - 1 - v.leading_zeros()) as usize;
    let extra_bits = (msb - 1) as u8;
    let second_bit = (v >> extra_bits) & 1;
    let prefix = 2 * (msb - 1) + 2 + second_bit;
    let extra = (v & ((1usize << extra_bits) - 1)) as u32;
    (prefix, extra_bits, extra)
}

/// Kraft-exact bounded (`<= max_bits`) canonical Huffman code-length builder.
fn compute_code_lengths(freqs: &[u32], max_bits: u8) -> Vec<u8> {
    let n = freqs.len();
    let mut active: Vec<(u32, usize)> = freqs
        .iter()
        .enumerate()
        .filter(|(_, &f)| f > 0)
        .map(|(i, &f)| (f, i))
        .collect();

    let mut lengths = vec![0u8; n];
    if active.is_empty() {
        lengths[0] = 1;
        return lengths;
    }
    if active.len() == 1 {
        lengths[active[0].1] = 1;
        return lengths;
    }

    // Sort descending by frequency so more frequent symbols never receive longer codes than rarer ones.
    active.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let m = active.len();

    // Package-merge / Kraft-redistribution starting from standard binary Huffman depths clamped to `max_bits`.
    #[derive(Clone)]
    struct Node {
        freq: u64,
        left: usize,
        right: usize,
        sym: Option<usize>,
    }
    let mut nodes: Vec<Node> = active
        .iter()
        .map(|&(f, idx)| Node {
            freq: u64::from(f),
            left: usize::MAX,
            right: usize::MAX,
            sym: Some(idx),
        })
        .collect();
    let mut avail: Vec<usize> = (0..m).collect();
    while avail.len() > 1 {
        avail.sort_by(|&a, &b| nodes[b].freq.cmp(&nodes[a].freq));
        let n1 = avail.pop().unwrap();
        let n2 = avail.pop().unwrap();
        let parent = Node {
            freq: nodes[n1].freq + nodes[n2].freq,
            left: n1,
            right: n2,
            sym: None,
        };
        let pidx = nodes.len();
        nodes.push(parent);
        avail.push(pidx);
    }

    let mut raw_depths = vec![0u8; m];
    let mut stack = vec![(avail[0], 0u8)];
    while let Some((idx, d)) = stack.pop() {
        if let Some(sym) = nodes[idx].sym {
            let pos = active.iter().position(|&(_, s)| s == sym).unwrap();
            raw_depths[pos] = d.clamp(1, max_bits);
        } else {
            stack.push((nodes[idx].left, d.saturating_add(1)));
            stack.push((nodes[idx].right, d.saturating_add(1)));
        }
    }

    // Enforce exact Kraft sum `sum(2^(max_bits - len)) == 2^max_bits`.
    let target = 1i32 << max_bits;
    let mut kraft: i32 = raw_depths.iter().map(|&l| 1i32 << (max_bits - l)).sum();

    while kraft > target {
        // Lengthen a symbol with `len < max_bits` (least frequent first) to reduce Kraft sum.
        for i in (0..m).rev() {
            if raw_depths[i] < max_bits {
                let old_w = 1i32 << (max_bits - raw_depths[i]);
                raw_depths[i] += 1;
                kraft -= old_w >> 1;
                break;
            }
        }
    }
    while kraft < target {
        // Shorten the most frequent symbol whose shortening fits within `target - kraft`.
        let deficit = target - kraft;
        for i in 0..m {
            if raw_depths[i] > 1 {
                let add = 1i32 << (max_bits - raw_depths[i]);
                if add <= deficit {
                    raw_depths[i] -= 1;
                    kraft += add;
                    break;
                }
            }
        }
    }

    for (pos, &(_, sym)) in active.iter().enumerate() {
        lengths[sym] = raw_depths[pos];
    }
    lengths
}

fn build_canonical_codes(lengths: &[u8]) -> Vec<u16> {
    let mut counts = [0u32; 16];
    for &l in lengths {
        if l > 0 {
            counts[l as usize] += 1;
        }
    }
    let mut next_code = [0u32; 16];
    let mut code = 0u32;
    for bits in 1..=15usize {
        code = (code + counts[bits - 1]) << 1;
        next_code[bits] = code;
    }
    let mut rev_codes = vec![0u16; lengths.len()];
    for (sym, &l) in lengths.iter().enumerate() {
        if l > 0 {
            let c = next_code[l as usize];
            next_code[l as usize] += 1;
            rev_codes[sym] = reverse_bits(c as u16, l);
        }
    }
    rev_codes
}

fn write_prefix_tree(bw: &mut BitWriter, freqs: &[u32], alphabet_size: usize) -> (Vec<u8>, Vec<u16>) {
    let mut active_syms: Vec<usize> = (0..alphabet_size).filter(|&i| freqs[i] > 0).collect();
    if active_syms.is_empty() {
        active_syms.push(0);
    }

    // Use VP8L simple prefix code whenever 1 or 2 symbols are <= 255!
    if active_syms.len() == 1 && active_syms[0] < 256 {
        let s0 = active_syms[0] as u32;
        bw.write_bits(1, 1); // is_simple = 1
        bw.write_bits(0, 1); // num_symbols = 1
        if s0 <= 1 {
            bw.write_bits(0, 1);
            bw.write_bits(s0, 1);
        } else {
            bw.write_bits(1, 1);
            bw.write_bits(s0, 8);
        }
        return (vec![0u8; alphabet_size], vec![0u16; alphabet_size]);
    }

    if active_syms.len() == 2 && active_syms[0] < 256 && active_syms[1] < 256 {
        let s0 = active_syms[0] as u32;
        let s1 = active_syms[1] as u32;
        bw.write_bits(1, 1); // is_simple = 1
        bw.write_bits(1, 1); // num_symbols = 2
        if s0 <= 1 {
            bw.write_bits(0, 1);
            bw.write_bits(s0, 1);
        } else {
            bw.write_bits(1, 1);
            bw.write_bits(s0, 8);
        }
        bw.write_bits(s1, 8);
        let mut lens = vec![0u8; alphabet_size];
        let mut codes = vec![0u16; alphabet_size];
        lens[active_syms[0]] = 1;
        codes[active_syms[0]] = 0;
        lens[active_syms[1]] = 1;
        codes[active_syms[1]] = 1;
        return (lens, codes);
    }

    // Normal prefix code (`is_simple = 0`).
    bw.write_bits(0, 1);
    let lengths = if active_syms.len() == 1 {
        let mut l = vec![0u8; alphabet_size];
        l[active_syms[0]] = 1;
        l
    } else {
        compute_code_lengths(freqs, 15)
    };

    // RLE-encode `lengths` using `0..=15` and zero-run codes `17` (3..=10) / `18` (11..=138).
    let mut trimmed_end = alphabet_size;
    while trimmed_end > 2 && lengths[trimmed_end - 1] == 0 {
        trimmed_end -= 1;
    }

    let mut cl_tokens: Vec<(u8, u8, u32)> = Vec::new();
    let mut cl_freqs = [0u32; 19];
    let mut i = 0usize;
    while i < trimmed_end {
        let l = lengths[i];
        if l == 0 {
            let mut run = 1usize;
            while i + run < trimmed_end && lengths[i + run] == 0 && run < 138 {
                run += 1;
            }
            if run >= 11 {
                cl_tokens.push((18, 7, (run - 11) as u32));
                cl_freqs[18] += 1;
                i += run;
            } else if run >= 3 {
                cl_tokens.push((17, 3, (run - 3) as u32));
                cl_freqs[17] += 1;
                i += run;
            } else {
                for _ in 0..run {
                    cl_tokens.push((0, 0, 0));
                    cl_freqs[0] += 1;
                }
                i += run;
            }
        } else {
            cl_tokens.push((l, 0, 0));
            cl_freqs[l as usize] += 1;
            i += 1;
        }
    }

    let nz_cl: Vec<usize> = (0..19).filter(|&s| cl_freqs[s] > 0).collect();
    let cl_lens = if nz_cl.len() == 1 {
        let mut l = vec![0u8; 19];
        l[nz_cl[0]] = 1;
        l
    } else {
        compute_code_lengths(&cl_freqs, 7)
    };
    let cl_codes = build_canonical_codes(&cl_lens);

    let mut num_cl = 19usize;
    while num_cl > 4 && cl_lens[CODE_LENGTH_CODE_ORDER[num_cl - 1]] == 0 {
        num_cl -= 1;
    }
    bw.write_bits((num_cl - 4) as u32, 4);
    for k in 0..num_cl {
        bw.write_bits(u32::from(cl_lens[CODE_LENGTH_CODE_ORDER[k]]), 3);
    }

    bw.write_bits(0, 1); // use_max_symbol = 0 (trailing zeros if any are appended via RLE)
    // Wait: we stopped RLE at `trimmed_end`; emit remaining zeros up to `alphabet_size` so `use_max_symbol = 0` is exact!
    let mut rem_zeros = alphabet_size - trimmed_end;
    let mut full_cl_tokens = cl_tokens;
    if rem_zeros > 0 {
        // Recompute `cl_lens` including trailing zeros so every symbol used is present in `cl_lens`!
        while rem_zeros > 0 {
            if rem_zeros >= 11 && cl_lens[18] > 0 {
                let take = rem_zeros.min(138);
                full_cl_tokens.push((18, 7, (take - 11) as u32));
                rem_zeros -= take;
            } else if rem_zeros >= 3 && cl_lens[17] > 0 {
                let take = rem_zeros.min(10);
                full_cl_tokens.push((17, 3, (take - 3) as u32));
                rem_zeros -= take;
            } else if cl_lens[0] > 0 {
                full_cl_tokens.push((0, 0, 0));
                rem_zeros -= 1;
            } else {
                // `0`/`17`/`18` weren't in `cl_lens` only when `trimmed_end == alphabet_size`, where `rem_zeros == 0`!
                break;
            }
        }
    }

    let single_cl = nz_cl.len() == 1;
    for (sym, extra_nbits, extra_val) in full_cl_tokens {
        if !single_cl {
            bw.write_bits(u32::from(cl_codes[sym as usize]), cl_lens[sym as usize]);
        }
        if extra_nbits > 0 {
            bw.write_bits(extra_val, extra_nbits);
        }
    }

    if active_syms.len() == 1 {
        return (vec![0u8; alphabet_size], vec![0u16; alphabet_size]);
    }
    let codes = build_canonical_codes(&lengths);
    (lengths, codes)
}

/// Encodes packed `0xAARRGGBB` pixels as a complete RIFF `WEBP` `VP8L` lossless file.
pub fn encode_vp8l_riff(width: usize, height: usize, has_alpha: bool, argb: &[u32]) -> Result<Vec<u8>, Vp8lError> {
    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM || argb.len() != width * height {
        return Err(Vp8lError::Bitstream("invalid VP8L encode dimensions"));
    }

    // Apply forward `SUBTRACT_GREEN_TRANSFORM`: `R' = (R - G) & 0xFF`, `B' = (B - G) & 0xFF`.
    let mut transformed = Vec::with_capacity(argb.len());
    for &p in argb {
        let g = (p >> 8) & 0xFF;
        let r = (((p >> 16) & 0xFF).wrapping_sub(g)) & 0xFF;
        let b = ((p & 0xFF).wrapping_sub(g)) & 0xFF;
        transformed.push((p & 0xFF00_FF00) | (r << 16) | b);
    }

    const CACHE_BITS: u8 = 6;
    const CACHE_SIZE: usize = 1 << CACHE_BITS;
    const CACHE_SHIFT: u8 = 32 - CACHE_BITS;
    let green_alpha = 256 + 24 + CACHE_SIZE;

    let mut cache = [0u32; CACHE_SIZE];
    let mut cache_valid = [false; CACHE_SIZE];
    let mut hash_head = vec![usize::MAX; 4096];

    let mut tokens = Vec::with_capacity(transformed.len());
    let mut freq_g = vec![0u32; green_alpha];
    let mut freq_r = vec![0u32; 256];
    let mut freq_b = vec![0u32; 256];
    let mut freq_a = vec![0u32; 256];
    let mut freq_d = vec![0u32; 40];

    let mut pos = 0usize;
    while pos < transformed.len() {
        let px = transformed[pos];
        let h = ((px.wrapping_mul(0x9E37_79B1)) >> 20) as usize;
        let prev_pos = hash_head[h];
        hash_head[h] = pos;

        // Check LZ77 backward match (length `3..=4096`).
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if pos > 0 && transformed[pos - 1] == px {
            let max_l = (transformed.len() - pos).min(4096);
            let mut l = 1usize;
            while l < max_l && transformed[pos + l] == px {
                l += 1;
            }
            if l >= 2 {
                best_len = l;
                best_dist = 1;
            }
        }
        if best_len < 4 && prev_pos != usize::MAX && pos > prev_pos && (pos - prev_pos) <= 32_768 {
            let dist = pos - prev_pos;
            let max_l = (transformed.len() - pos).min(4096);
            let mut l = 0usize;
            while l < max_l && transformed[prev_pos + l] == transformed[pos + l] {
                l += 1;
            }
            if l >= 3 && l > best_len {
                best_len = l;
                best_dist = dist;
            }
        }

        if best_len >= 2 {
            let dist_code = if best_dist == 1 {
                2 // `(1, 0)` in `DISTANCE_MAP` (`index 1` -> `dist_code = 2`)
            } else if best_dist == width {
                1 // `(0, 1)` in `DISTANCE_MAP` (`index 0` -> `dist_code = 1`)
            } else {
                best_dist + 120
            };
            let (l_pref, _, _) = encode_lz77_prefix(best_len);
            let (d_pref, _, _) = encode_lz77_prefix(dist_code);
            freq_g[256 + l_pref] += 1;
            freq_d[d_pref] += 1;
            tokens.push(EncToken::Copy {
                len: best_len,
                dist_code,
            });
            for k in 0..best_len {
                let p_k = transformed[pos + k];
                let cidx = ((COLOR_CACHE_MULT.wrapping_mul(p_k)) >> CACHE_SHIFT) as usize;
                cache[cidx] = p_k;
                cache_valid[cidx] = true;
                if k > 0 {
                    let hk = ((p_k.wrapping_mul(0x9E37_79B1)) >> 20) as usize;
                    hash_head[hk] = pos + k;
                }
            }
            pos += best_len;
            continue;
        }

        let cidx = ((COLOR_CACHE_MULT.wrapping_mul(px)) >> CACHE_SHIFT) as usize;
        if cache_valid[cidx] && cache[cidx] == px {
            freq_g[280 + cidx] += 1;
            tokens.push(EncToken::Cache(cidx as u16));
            pos += 1;
            continue;
        }

        cache[cidx] = px;
        cache_valid[cidx] = true;
        freq_g[((px >> 8) & 0xFF) as usize] += 1;
        freq_r[((px >> 16) & 0xFF) as usize] += 1;
        freq_b[(px & 0xFF) as usize] += 1;
        freq_a[((px >> 24) & 0xFF) as usize] += 1;
        tokens.push(EncToken::Literal(px));
        pos += 1;
    }

    let mut bw = BitWriter::new();
    // Transform present (`1`) -> `SUBTRACT_GREEN_TRANSFORM (2)` -> no more transforms (`0`).
    bw.write_bits(1, 1);
    bw.write_bits(2, 2);
    bw.write_bits(0, 1);

    // Color cache present (`1`) + `CACHE_BITS (6)`.
    bw.write_bits(1, 1);
    bw.write_bits(u32::from(CACHE_BITS), 4);

    // No meta prefix codes (`0`).
    bw.write_bits(0, 1);

    // ensure trailing RLE zeros never miss code `0` if normal prefix code has trailing zeros!
    // Make `trimmed_end == alphabet_size` safe by formatting `write_prefix_tree_exact`:
    let (len_g, code_g) = write_prefix_tree_full(&mut bw, &freq_g, green_alpha);
    let (len_r, code_r) = write_prefix_tree_full(&mut bw, &freq_r, 256);
    let (len_b, code_b) = write_prefix_tree_full(&mut bw, &freq_b, 256);
    let (len_a, code_a) = write_prefix_tree_full(&mut bw, &freq_a, 256);
    let (len_d, code_d) = write_prefix_tree_full(&mut bw, &freq_d, 40);

    for tok in tokens {
        match tok {
            EncToken::Literal(px) => {
                let g = ((px >> 8) & 0xFF) as usize;
                let r = ((px >> 16) & 0xFF) as usize;
                let b = (px & 0xFF) as usize;
                let a = ((px >> 24) & 0xFF) as usize;
                bw.write_bits(u32::from(code_g[g]), len_g[g]);
                bw.write_bits(u32::from(code_r[r]), len_r[r]);
                bw.write_bits(u32::from(code_b[b]), len_b[b]);
                bw.write_bits(u32::from(code_a[a]), len_a[a]);
            }
            EncToken::Copy { len, dist_code } => {
                let (lp, le_nb, le_v) = encode_lz77_prefix(len);
                let g_sym = 256 + lp;
                bw.write_bits(u32::from(code_g[g_sym]), len_g[g_sym]);
                bw.write_bits(le_v, le_nb);

                let (dp, de_nb, de_v) = encode_lz77_prefix(dist_code);
                bw.write_bits(u32::from(code_d[dp]), len_d[dp]);
                bw.write_bits(de_v, de_nb);
            }
            EncToken::Cache(cidx) => {
                let g_sym = 280 + (cidx as usize);
                bw.write_bits(u32::from(code_g[g_sym]), len_g[g_sym]);
            }
        }
    }

    let _ = write_prefix_tree;
    let stream_bytes = bw.finish();
    let vp8l_len = 5 + stream_bytes.len();
    let padded_len = vp8l_len + (vp8l_len & 1);
    let riff_size = (4 + 8 + padded_len) as u32;

    let mut riff = Vec::with_capacity(12 + 8 + padded_len);
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&riff_size.to_le_bytes());
    riff.extend_from_slice(b"WEBP");
    riff.extend_from_slice(b"VP8L");
    riff.extend_from_slice(&(vp8l_len as u32).to_le_bytes());
    riff.push(0x2F);
    let hdr = ((width as u32 - 1) & 0x3FFF)
        | (((height as u32 - 1) & 0x3FFF) << 14)
        | (u32::from(has_alpha) << 28);
    riff.extend_from_slice(&hdr.to_le_bytes());
    riff.extend_from_slice(&stream_bytes);
    if (vp8l_len & 1) != 0 {
        riff.push(0);
    }
    Ok(riff)
}

fn write_prefix_tree_full(bw: &mut BitWriter, freqs: &[u32], alphabet_size: usize) -> (Vec<u8>, Vec<u16>) {
    let mut active_syms: Vec<usize> = (0..alphabet_size).filter(|&i| freqs[i] > 0).collect();
    if active_syms.is_empty() {
        active_syms.push(0);
    }
    if active_syms.len() == 1 && active_syms[0] < 256 {
        let s0 = active_syms[0] as u32;
        bw.write_bits(1, 1);
        bw.write_bits(0, 1);
        if s0 <= 1 {
            bw.write_bits(0, 1);
            bw.write_bits(s0, 1);
        } else {
            bw.write_bits(1, 1);
            bw.write_bits(s0, 8);
        }
        return (vec![0u8; alphabet_size], vec![0u16; alphabet_size]);
    }
    if active_syms.len() == 2 && active_syms[0] < 256 && active_syms[1] < 256 {
        let s0 = active_syms[0] as u32;
        let s1 = active_syms[1] as u32;
        bw.write_bits(1, 1);
        bw.write_bits(1, 1);
        if s0 <= 1 {
            bw.write_bits(0, 1);
            bw.write_bits(s0, 1);
        } else {
            bw.write_bits(1, 1);
            bw.write_bits(s0, 8);
        }
        bw.write_bits(s1, 8);
        let mut lens = vec![0u8; alphabet_size];
        let mut codes = vec![0u16; alphabet_size];
        lens[active_syms[0]] = 1;
        codes[active_syms[0]] = 0;
        lens[active_syms[1]] = 1;
        codes[active_syms[1]] = 1;
        return (lens, codes);
    }

    // Normal prefix code covering all `0..alphabet_size` symbols so `cl_freqs` counts every RLE token exactly!
    bw.write_bits(0, 1);
    let lengths = if active_syms.len() == 1 {
        let mut l = vec![0u8; alphabet_size];
        l[active_syms[0]] = 1;
        l
    } else {
        compute_code_lengths(freqs, 15)
    };

    let mut cl_tokens: Vec<(u8, u8, u32)> = Vec::new();
    let mut cl_freqs = [0u32; 19];
    let mut i = 0usize;
    while i < alphabet_size {
        let l = lengths[i];
        if l == 0 {
            let mut run = 1usize;
            while i + run < alphabet_size && lengths[i + run] == 0 && run < 138 {
                run += 1;
            }
            if run >= 11 {
                cl_tokens.push((18, 7, (run - 11) as u32));
                cl_freqs[18] += 1;
                i += run;
            } else if run >= 3 {
                cl_tokens.push((17, 3, (run - 3) as u32));
                cl_freqs[17] += 1;
                i += run;
            } else {
                for _ in 0..run {
                    cl_tokens.push((0, 0, 0));
                    cl_freqs[0] += 1;
                }
                i += run;
            }
        } else {
            cl_tokens.push((l, 0, 0));
            cl_freqs[l as usize] += 1;
            i += 1;
        }
    }

    let nz_cl: Vec<usize> = (0..19).filter(|&s| cl_freqs[s] > 0).collect();
    let cl_lens = if nz_cl.len() == 1 {
        let mut l = vec![0u8; 19];
        l[nz_cl[0]] = 1;
        l
    } else {
        compute_code_lengths(&cl_freqs, 7)
    };
    let cl_codes = build_canonical_codes(&cl_lens);

    let mut num_cl = 19usize;
    while num_cl > 4 && cl_lens[CODE_LENGTH_CODE_ORDER[num_cl - 1]] == 0 {
        num_cl -= 1;
    }
    bw.write_bits((num_cl - 4) as u32, 4);
    for k in 0..num_cl {
        bw.write_bits(u32::from(cl_lens[CODE_LENGTH_CODE_ORDER[k]]), 3);
    }
    bw.write_bits(0, 1); // use_max_symbol = 0

    let single_cl = nz_cl.len() == 1;
    for (sym, extra_nbits, extra_val) in cl_tokens {
        if !single_cl {
            bw.write_bits(u32::from(cl_codes[sym as usize]), cl_lens[sym as usize]);
        }
        if extra_nbits > 0 {
            bw.write_bits(extra_val, extra_nbits);
        }
    }

    if active_syms.len() == 1 {
        return (vec![0u8; alphabet_size], vec![0u16; alphabet_size]);
    }
    let codes = build_canonical_codes(&lengths);
    (lengths, codes)
}
