//! `#![forbid(unsafe_code)]` baseline (`SOF0`/`SOF1`) and progressive (`SOF2`) DCT JPEG encoder and decoder
//! supporting 4:4:4 / 4:2:2 / 4:2:0 subsampling, `DQT`, `DHT`, `DRI`/`RSTn`, and grayscale/RGB/YCbCr/RGBA/BGRA
//! color spaces (`ports/libjpeg/`, 650-DEV-0010).
#![forbid(unsafe_code)]

use alloc::vec;
use alloc::vec::Vec;

pub const JCS_UNKNOWN: i32 = 0;
pub const JCS_GRAYSCALE: i32 = 1;
pub const JCS_RGB: i32 = 2;
pub const JCS_YCBCR: i32 = 3;
pub const JCS_EXT_RGB: i32 = 6;
pub const JCS_EXT_RGBX: i32 = 7;
pub const JCS_EXT_BGR: i32 = 8;
pub const JCS_EXT_BGRX: i32 = 9;
pub const JCS_EXT_XBGR: i32 = 10;
pub const JCS_EXT_XRGB: i32 = 11;
pub const JCS_EXT_RGBA: i32 = 12;
pub const JCS_EXT_BGRA: i32 = 13;
pub const JCS_EXT_ABGR: i32 = 14;
pub const JCS_EXT_ARGB: i32 = 15;

const MAX_DIM: u32 = 65_500;
const MAX_PIXELS: u64 = 64_000_000;

/// Zig-zag natural-to-8x8-index mapping (`ZIGZAG[zig_pos] = row * 8 + col`).
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61,
    54, 47, 55, 62, 63,
];

const STD_LUMA_QUANT_ZIGZAG: [u16; 64] = [
    16, 11, 12, 14, 12, 10, 16, 14, 13, 14, 18, 17, 16, 19, 24, 40, 26, 24, 22, 22, 24, 49, 35, 37, 29, 40, 58, 51,
    61, 60, 57, 51, 56, 55, 64, 72, 92, 78, 64, 68, 87, 69, 55, 56, 80, 109, 81, 87, 95, 98, 103, 104, 103, 62, 77,
    113, 121, 112, 100, 120, 92, 101, 103, 99,
];

const STD_CHROMA_QUANT_ZIGZAG: [u16; 64] = [
    17, 18, 18, 24, 21, 24, 47, 26, 26, 47, 99, 66, 56, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
];

const STD_DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const STD_DC_LUMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const STD_DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const STD_DC_CHROMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const STD_AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const STD_AC_LUMA_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14,
    0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09,
    0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a,
    0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65,
    0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88,
    0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9,
    0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
    0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea,
    0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

const STD_AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const STD_AC_CHROMA_VALS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32,
    0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16,
    0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39,
    0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
    0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86,
    0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8,
    0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9,
    0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

#[derive(Clone, Debug)]
pub enum JpegError {
    NotJpeg,
    Truncated,
    Corrupt(&'static str),
    Unsupported(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct ComponentSpec {
    pub id: u8,
    pub h_samp: u8,
    pub v_samp: u8,
    pub q_tbl: u8,
}

#[derive(Clone, Debug)]
pub struct SavedMarker {
    pub marker: u8,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct JpegHeaderInfo {
    pub width: u32,
    pub height: u32,
    pub num_components: usize,
    pub progressive: bool,
    pub jpeg_color_space: i32,
    pub saw_jfif: bool,
    pub jfif_major: u8,
    pub jfif_minor: u8,
    pub density_unit: u8,
    pub x_density: u16,
    pub y_density: u16,
    pub saw_adobe: bool,
    pub adobe_transform: u8,
    pub max_h: u8,
    pub max_v: u8,
    pub comps: Vec<ComponentSpec>,
    pub markers: Vec<SavedMarker>,
}

pub fn channels_for_colorspace(cs: i32) -> Option<usize> {
    match cs {
        JCS_GRAYSCALE => Some(1),
        JCS_RGB | JCS_YCBCR | JCS_EXT_RGB | JCS_EXT_BGR => Some(3),
        JCS_EXT_RGBA | JCS_EXT_RGBX | JCS_EXT_BGRA | JCS_EXT_BGRX | JCS_EXT_ARGB | JCS_EXT_XRGB | JCS_EXT_ABGR
        | JCS_EXT_XBGR => Some(4),
        _ => None,
    }
}

#[derive(Clone)]
struct HuffDecodeTable {
    max_code: [i32; 17],
    val_offset: [i32; 17],
    vals: Vec<u8>,
}

impl HuffDecodeTable {
    fn build(bits: &[u8; 16], vals: &[u8]) -> Result<Self, JpegError> {
        let mut total = 0usize;
        for &b in bits {
            total += b as usize;
        }
        if total != vals.len() || total > 256 {
            return Err(JpegError::Corrupt("invalid DHT symbol count"));
        }
        let mut max_code = [-1i32; 17];
        let mut val_offset = [0i32; 17];
        let mut code = 0i32;
        let mut k = 0i32;
        for len in 1..=16usize {
            let count = bits[len - 1] as i32;
            if count > 0 {
                val_offset[len] = k - code;
                code += count;
                max_code[len] = code - 1;
                k += count;
            }
            if code > (1 << len) {
                return Err(JpegError::Corrupt("oversubscribed Huffman tree in DHT"));
            }
            code <<= 1;
        }
        Ok(Self {
            max_code,
            val_offset,
            vals: vals.to_vec(),
        })
    }
}

struct HuffEncodeTable {
    codes: [u16; 256],
    sizes: [u8; 256],
}

impl HuffEncodeTable {
    fn build(bits: &[u8; 16], vals: &[u8]) -> Self {
        let mut codes = [0u16; 256];
        let mut sizes = [0u8; 256];
        let mut code = 0u32;
        let mut idx = 0usize;
        for len in 1..=16u8 {
            for _ in 0..bits[(len - 1) as usize] {
                let sym = vals[idx] as usize;
                codes[sym] = code as u16;
                sizes[sym] = len;
                code += 1;
                idx += 1;
            }
            code <<= 1;
        }
        Self { codes, sizes }
    }
}

struct EntropyReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u64,
    bit_count: u8,
    hit_marker: Option<u8>,
}

impl<'a> EntropyReader<'a> {
    fn new(data: &'a [u8], start: usize) -> Self {
        Self {
            data,
            pos: start,
            bit_buf: 0,
            bit_count: 0,
            hit_marker: None,
        }
    }

    fn reset_for_restart(&mut self) -> Result<(), JpegError> {
        self.bit_buf = 0;
        self.bit_count = 0;
        if let Some(m) = self.hit_marker.take() {
            if (0xD0..=0xD7).contains(&m) {
                return Ok(());
            }
            return Err(JpegError::Corrupt("unexpected marker at restart interval boundary"));
        }
        // Scan past any byte-alignment padding to consume `FF D0..D7`.
        while self.pos < self.data.len() {
            if self.data[self.pos] == 0xFF {
                while self.pos < self.data.len() && self.data[self.pos] == 0xFF {
                    self.pos += 1;
                }
                if self.pos >= self.data.len() {
                    return Err(JpegError::Truncated);
                }
                let m = self.data[self.pos];
                self.pos += 1;
                if m == 0x00 {
                    continue;
                }
                if (0xD0..=0xD7).contains(&m) {
                    return Ok(());
                }
                return Err(JpegError::Corrupt("unexpected marker at restart interval boundary"));
            }
            self.pos += 1;
        }
        Ok(())
    }

    fn fill_bits(&mut self, need: u8) -> Result<(), JpegError> {
        while self.bit_count < need {
            if self.hit_marker.is_some() {
                // Pad trailing bits with 1s at marker boundary per ITU-T T.81 Annex F.2.2.5.
                self.bit_buf = (self.bit_buf << 8) | 0xFF;
                self.bit_count += 8;
                continue;
            }
            if self.pos >= self.data.len() {
                return Err(JpegError::Truncated);
            }
            let b = self.data[self.pos];
            self.pos += 1;
            if b == 0xFF {
                if self.pos >= self.data.len() {
                    return Err(JpegError::Truncated);
                }
                let mut next = self.data[self.pos];
                self.pos += 1;
                while next == 0xFF {
                    if self.pos >= self.data.len() {
                        return Err(JpegError::Truncated);
                    }
                    next = self.data[self.pos];
                    self.pos += 1;
                }
                if next == 0x00 {
                    self.bit_buf = (self.bit_buf << 8) | 0xFF;
                    self.bit_count += 8;
                } else {
                    self.hit_marker = Some(next);
                    self.bit_buf = (self.bit_buf << 8) | 0xFF;
                    self.bit_count += 8;
                }
            } else {
                self.bit_buf = (self.bit_buf << 8) | u64::from(b);
                self.bit_count += 8;
            }
        }
        Ok(())
    }

    fn get_bits(&mut self, n: u8) -> Result<i32, JpegError> {
        if n == 0 {
            return Ok(0);
        }
        self.fill_bits(n)?;
        self.bit_count -= n;
        let mask = (1u64 << n) - 1;
        Ok(((self.bit_buf >> self.bit_count) & mask) as i32)
    }

    fn decode_huff(&mut self, tbl: &HuffDecodeTable) -> Result<u8, JpegError> {
        let mut code = 0i32;
        for len in 1..=16usize {
            let bit = self.get_bits(1)?;
            code = (code << 1) | bit;
            if code <= tbl.max_code[len] {
                let idx = (code + tbl.val_offset[len]) as usize;
                return tbl.vals.get(idx).copied().ok_or(JpegError::Corrupt("Huffman symbol out of bounds"));
            }
        }
        Err(JpegError::Corrupt("invalid Huffman code in entropy stream"))
    }

    fn finish_position(&self) -> Result<usize, JpegError> {
        if self.hit_marker.is_some() {
            // Rewind 2 bytes so the outer marker loop sees `FF <m>`.
            return Ok(self.pos.saturating_sub(2));
        }
        let mut p = self.pos;
        while p < self.data.len() {
            if self.data[p] == 0xFF {
                if p + 1 < self.data.len() && self.data[p + 1] == 0x00 {
                    p += 2;
                    continue;
                }
                return Ok(p);
            }
            p += 1;
        }
        Err(JpegError::Truncated)
    }
}

#[inline]
fn huff_extend(bits: i32, size: u8) -> i32 {
    if size == 0 {
        return 0;
    }
    let half = 1i32 << (size - 1);
    if bits < half {
        bits + ((-1i32) << size) + 1
    } else {
        bits
    }
}

/// Parses JPEG header markers up to the first `SOS` (without decoding entropy scans yet), returning dimensions,
/// component sampling factors, color space, and optional saved markers (`APPn` / `COM`).
pub fn parse_jpeg_header(data: &[u8], save_mask: &[bool; 256], save_limit: usize) -> Result<JpegHeaderInfo, JpegError> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err(JpegError::NotJpeg);
    }
    let mut pos = 2usize;
    let mut saw_jfif = false;
    let mut jfif_major = 1u8;
    let mut jfif_minor = 1u8;
    let mut density_unit = 0u8;
    let mut x_density = 1u16;
    let mut y_density = 1u16;
    let mut saw_adobe = false;
    let mut adobe_transform = 0u8;
    let mut markers = Vec::new();

    while pos < data.len() {
        while pos < data.len() && data[pos] != 0xFF {
            pos += 1;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            return Err(JpegError::Truncated);
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0x00 || (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if marker == 0xD9 {
            return Err(JpegError::Corrupt("EOI reached before SOF"));
        }
        if pos + 2 > data.len() {
            return Err(JpegError::Truncated);
        }
        let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > data.len() {
            return Err(JpegError::Truncated);
        }
        let payload = &data[pos + 2..pos + seg_len];
        pos += seg_len;

        if save_mask[marker as usize] {
            let keep = payload.len().min(save_limit);
            markers.push(SavedMarker {
                marker,
                data: payload[..keep].to_vec(),
            });
        }

        match marker {
            0xE0 if payload.len() >= 14 && payload.starts_with(b"JFIF\0") => {
                saw_jfif = true;
                jfif_major = payload[5];
                jfif_minor = payload[6];
                density_unit = payload[7];
                x_density = u16::from_be_bytes([payload[8], payload[9]]);
                y_density = u16::from_be_bytes([payload[10], payload[11]]);
            }
            0xEE if payload.len() >= 12 && payload.starts_with(b"Adobe") => {
                saw_adobe = true;
                adobe_transform = payload[11];
            }
            0xC0 | 0xC1 | 0xC2 => {
                if payload.len() < 6 {
                    return Err(JpegError::Corrupt("short SOF segment"));
                }
                let precision = payload[0];
                if precision != 8 {
                    return Err(JpegError::Unsupported("only 8-bit JPEG precision is supported"));
                }
                let height = u32::from(u16::from_be_bytes([payload[1], payload[2]]));
                let width = u32::from(u16::from_be_bytes([payload[3], payload[4]]));
                let ncomp = payload[5] as usize;
                if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
                    return Err(JpegError::Corrupt("invalid JPEG dimensions"));
                }
                if u64::from(width) * u64::from(height) > MAX_PIXELS {
                    return Err(JpegError::Unsupported("JPEG pixel count exceeds safety limit"));
                }
                if !matches!(ncomp, 1 | 3) || payload.len() != 6 + ncomp * 3 {
                    return Err(JpegError::Unsupported("unsupported JPEG component count"));
                }
                let mut comps = Vec::with_capacity(ncomp);
                let mut max_h = 1u8;
                let mut max_v = 1u8;
                for i in 0..ncomp {
                    let id = payload[6 + i * 3];
                    let samp = payload[6 + i * 3 + 1];
                    let h = samp >> 4;
                    let v = samp & 0x0F;
                    let q = payload[6 + i * 3 + 2];
                    if h == 0 || h > 4 || v == 0 || v > 4 || q >= 4 {
                        return Err(JpegError::Corrupt("invalid component sampling factor or quant table index"));
                    }
                    max_h = max_h.max(h);
                    max_v = max_v.max(v);
                    comps.push(ComponentSpec { id, h_samp: h, v_samp: v, q_tbl: q });
                }
                let jpeg_color_space = if ncomp == 1 {
                    JCS_GRAYSCALE
                } else if saw_adobe && adobe_transform == 0 {
                    JCS_RGB
                } else if !saw_jfif && !saw_adobe && comps[0].id == b'R' && comps[1].id == b'G' && comps[2].id == b'B' {
                    JCS_RGB
                } else {
                    JCS_YCBCR
                };
                return Ok(JpegHeaderInfo {
                    width,
                    height,
                    num_components: ncomp,
                    progressive: marker == 0xC2,
                    jpeg_color_space,
                    saw_jfif,
                    jfif_major,
                    jfif_minor,
                    density_unit,
                    x_density,
                    y_density,
                    saw_adobe,
                    adobe_transform,
                    max_h,
                    max_v,
                    comps,
                    markers,
                });
            }
            0xC3 | 0xC5..=0xCF if marker != 0xC8 && marker != 0xCC => {
                return Err(JpegError::Unsupported("unsupported lossless/arithmetic JPEG SOF marker"));
            }
            _ => {}
        }
    }
    Err(JpegError::Truncated)
}

struct ComponentPlanes {
    spec: ComponentSpec,
    blocks_x: usize,
    blocks_y: usize,
    stride: usize,
    /// Coefficient grid `[blocks_y * blocks_x][64]` in natural 8x8 row-major order.
    coeffs: Vec<[i32; 64]>,
    /// Reconstructed spatial plane `[blocks_y * 8 * stride]`.
    pixels: Vec<u8>,
}

/// Decodes a complete baseline (`SOF0`/`SOF1`) or progressive (`SOF2`) JPEG image into `out_color_space` rows.
pub fn decode_jpeg_pixels(data: &[u8], out_color_space: i32) -> Result<(JpegHeaderInfo, Vec<u8>), JpegError> {
    let out_ch = channels_for_colorspace(out_color_space)
        .ok_or(JpegError::Unsupported("unsupported output J_COLOR_SPACE"))?;
    let info = parse_jpeg_header(data, &[false; 256], 0)?;

    let mut qtables: [Option<[i32; 64]>; 4] = [None, None, None, None];
    let mut dc_huff: [Option<HuffDecodeTable>; 4] = [
        Some(HuffDecodeTable::build(&STD_DC_LUMA_BITS, &STD_DC_LUMA_VALS)?),
        Some(HuffDecodeTable::build(&STD_DC_CHROMA_BITS, &STD_DC_CHROMA_VALS)?),
        None,
        None,
    ];
    let mut ac_huff: [Option<HuffDecodeTable>; 4] = [
        Some(HuffDecodeTable::build(&STD_AC_LUMA_BITS, &STD_AC_LUMA_VALS)?),
        Some(HuffDecodeTable::build(&STD_AC_CHROMA_BITS, &STD_AC_CHROMA_VALS)?),
        None,
        None,
    ];
    let mut restart_interval = 0usize;

    let mcu_w = (info.max_h as usize) * 8;
    let mcu_h = (info.max_v as usize) * 8;
    let mcus_x = ((info.width as usize) + mcu_w - 1) / mcu_w;
    let mcus_y = ((info.height as usize) + mcu_h - 1) / mcu_h;

    let mut planes: Vec<ComponentPlanes> = info
        .comps
        .iter()
        .map(|&spec| {
            let bx = mcus_x * (spec.h_samp as usize);
            let by = mcus_y * (spec.v_samp as usize);
            ComponentPlanes {
                spec,
                blocks_x: bx,
                blocks_y: by,
                stride: bx * 8,
                coeffs: vec![[0i32; 64]; bx * by],
                pixels: Vec::new(),
            }
        })
        .collect();

    let mut pos = 2usize;
    let mut saw_sof = false;
    let mut saw_sos = false;

    while pos < data.len() {
        while pos < data.len() && data[pos] != 0xFF {
            pos += 1;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0xD9 {
            break;
        }
        if marker == 0x00 || (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if pos + 2 > data.len() {
            return Err(JpegError::Truncated);
        }
        let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > data.len() {
            return Err(JpegError::Truncated);
        }
        let payload = &data[pos + 2..pos + seg_len];
        pos += seg_len;

        match marker {
            0xDB => {
                // DQT
                let mut p = 0usize;
                while p < payload.len() {
                    let pq_tq = payload[p];
                    p += 1;
                    let prec = pq_tq >> 4;
                    let tq = (pq_tq & 0x0F) as usize;
                    if tq >= 4 || prec > 1 {
                        return Err(JpegError::Corrupt("invalid DQT table header"));
                    }
                    let mut tbl = [0i32; 64];
                    if prec == 0 {
                        if p + 64 > payload.len() {
                            return Err(JpegError::Truncated);
                        }
                        for z in 0..64 {
                            tbl[ZIGZAG[z]] = i32::from(payload[p + z]);
                        }
                        p += 64;
                    } else {
                        if p + 128 > payload.len() {
                            return Err(JpegError::Truncated);
                        }
                        for z in 0..64 {
                            tbl[ZIGZAG[z]] = i32::from(u16::from_be_bytes([payload[p + z * 2], payload[p + z * 2 + 1]]));
                        }
                        p += 128;
                    }
                    qtables[tq] = Some(tbl);
                }
            }
            0xC4 => {
                // DHT
                let mut p = 0usize;
                while p < payload.len() {
                    if p + 17 > payload.len() {
                        return Err(JpegError::Truncated);
                    }
                    let tc_th = payload[p];
                    p += 1;
                    let tc = tc_th >> 4;
                    let th = (tc_th & 0x0F) as usize;
                    if tc > 1 || th >= 4 {
                        return Err(JpegError::Corrupt("invalid DHT table class or destination"));
                    }
                    let mut bits = [0u8; 16];
                    bits.copy_from_slice(&payload[p..p + 16]);
                    p += 16;
                    let count: usize = bits.iter().map(|&b| b as usize).sum();
                    if p + count > payload.len() {
                        return Err(JpegError::Truncated);
                    }
                    let htbl = HuffDecodeTable::build(&bits, &payload[p..p + count])?;
                    p += count;
                    if tc == 0 {
                        dc_huff[th] = Some(htbl);
                    } else {
                        ac_huff[th] = Some(htbl);
                    }
                }
            }
            0xDD => {
                if payload.len() != 2 {
                    return Err(JpegError::Corrupt("invalid DRI segment length"));
                }
                restart_interval = u16::from_be_bytes([payload[0], payload[1]]) as usize;
            }
            0xC0 | 0xC1 | 0xC2 => {
                saw_sof = true;
            }
            0xDA => {
                if !saw_sof {
                    return Err(JpegError::Corrupt("SOS encountered before SOF"));
                }
                if payload.is_empty() {
                    return Err(JpegError::Corrupt("empty SOS segment"));
                }
                let ns = payload[0] as usize;
                if ns == 0 || ns > info.num_components || payload.len() != 1 + ns * 2 + 3 {
                    return Err(JpegError::Corrupt("invalid SOS header"));
                }
                let mut scan_comps: Vec<(usize, usize, usize)> = Vec::with_capacity(ns);
                for i in 0..ns {
                    let cid = payload[1 + i * 2];
                    let td_ta = payload[1 + i * 2 + 1];
                    let td = (td_ta >> 4) as usize;
                    let ta = (td_ta & 0x0F) as usize;
                    if td >= 4 || ta >= 4 {
                        return Err(JpegError::Corrupt("invalid SOS Huffman table index"));
                    }
                    let cidx = planes
                        .iter()
                        .position(|c| c.spec.id == cid)
                        .ok_or(JpegError::Corrupt("SOS references unknown component ID"))?;
                    scan_comps.push((cidx, td, ta));
                }
                let ss = payload[1 + ns * 2] as usize;
                let se = payload[1 + ns * 2 + 1] as usize;
                let ah_al = payload[1 + ns * 2 + 2];
                let ah = ah_al >> 4;
                let al = ah_al & 0x0F;
                if ss > se || se >= 64 || ah > 13 || al > 13 {
                    return Err(JpegError::Corrupt("invalid SOS spectral selection or approximation"));
                }

                let mut reader = EntropyReader::new(data, pos);
                if !info.progressive {
                    decode_baseline_scan(&mut reader, &mut planes, &scan_comps, &dc_huff, &ac_huff, mcus_x, mcus_y, restart_interval)?;
                } else {
                    decode_progressive_scan(
                        &mut reader,
                        &mut planes,
                        &scan_comps,
                        &dc_huff,
                        &ac_huff,
                        mcus_x,
                        mcus_y,
                        info.width as usize,
                        info.height as usize,
                        info.max_h as usize,
                        info.max_v as usize,
                        restart_interval,
                        ss,
                        se,
                        ah,
                        al,
                    )?;
                }
                pos = reader.finish_position()?;
                saw_sos = true;
                if !info.progressive && scan_comps.len() == info.num_components {
                    // Single-scan baseline image complete once all components were decoded.
                }
            }
            _ => {}
        }
    }

    if !saw_sos {
        return Err(JpegError::Corrupt("JPEG contains no SOS scan data"));
    }

    // Dequantize + 2D IDCT every 8x8 block of every component.
    for plane in &mut planes {
        let qtbl = qtables[plane.spec.q_tbl as usize]
            .as_ref()
            .ok_or(JpegError::Corrupt("missing DQT quantization table for component"))?;
        plane.pixels = vec![0u8; plane.blocks_y * 8 * plane.stride];
        for by in 0..plane.blocks_y {
            for bx in 0..plane.blocks_x {
                let raw = &plane.coeffs[by * plane.blocks_x + bx];
                let mut deq = [0i32; 64];
                for i in 0..64 {
                    deq[i] = raw[i] * qtbl[i];
                }
                let mut spatial = [0u8; 64];
                idct_8x8(&deq, &mut spatial);
                for r in 0..8 {
                    let dst_off = (by * 8 + r) * plane.stride + bx * 8;
                    plane.pixels[dst_off..dst_off + 8].copy_from_slice(&spatial[r * 8..r * 8 + 8]);
                }
            }
        }
    }

    // Upsample & convert to requested `out_color_space`.
    let w = info.width as usize;
    let h = info.height as usize;
    let mut out = vec![0u8; w * h * out_ch];
    let max_h = info.max_h as usize;
    let max_v = info.max_v as usize;

    for y in 0..h {
        for x in 0..w {
            let sample_comp = |ci: usize| -> u8 {
                let p = &planes[ci];
                let hs = p.spec.h_samp as usize;
                let vs = p.spec.v_samp as usize;
                if hs == max_h && vs == max_v {
                    return p.pixels[y * p.stride + x];
                }
                // Bilinear chroma upsampling in component sample coordinates.
                let comp_w = ((w * hs + max_h - 1) / max_h).max(1);
                let comp_h = ((h * vs + max_v - 1) / max_v).max(1);
                let fx = ((x * 2 + 1) * hs) as i32;
                let fy = ((y * 2 + 1) * vs) as i32;
                let denom_x = (2 * max_h) as i32;
                let denom_y = (2 * max_v) as i32;

                let cx0 = ((fx - max_h as i32).div_euclid(denom_x)).clamp(0, comp_w as i32 - 1) as usize;
                let cx1 = (cx0 + 1).min(comp_w - 1);
                let wx1 = (fx - max_h as i32).rem_euclid(denom_x);
                let wx0 = denom_x - wx1;

                let cy0 = ((fy - max_v as i32).div_euclid(denom_y)).clamp(0, comp_h as i32 - 1) as usize;
                let cy1 = (cy0 + 1).min(comp_h - 1);
                let wy1 = (fy - max_v as i32).rem_euclid(denom_y);
                let wy0 = denom_y - wy1;

                let p00 = i32::from(p.pixels[cy0 * p.stride + cx0]);
                let p10 = i32::from(p.pixels[cy0 * p.stride + cx1]);
                let p01 = i32::from(p.pixels[cy1 * p.stride + cx0]);
                let p11 = i32::from(p.pixels[cy1 * p.stride + cx1]);

                let row0 = p00 * wx0 + p10 * wx1;
                let row1 = p01 * wx0 + p11 * wx1;
                let area = denom_x * denom_y;
                ((row0 * wy0 + row1 * wy1 + area / 2) / area).clamp(0, 255) as u8
            };

            let (y_val, cb_val, cr_val, r, g, b) = if info.num_components == 1 {
                let l = sample_comp(0);
                (l, 128u8, 128u8, l, l, l)
            } else if info.jpeg_color_space == JCS_RGB {
                let r0 = sample_comp(0);
                let g0 = sample_comp(1);
                let b0 = sample_comp(2);
                let (yv, cbv, crv) = rgb_to_ycbcr(r0, g0, b0);
                (yv, cbv, crv, r0, g0, b0)
            } else {
                let y0 = sample_comp(0);
                let cb0 = sample_comp(1);
                let cr0 = sample_comp(2);
                let (r0, g0, b0) = ycbcr_to_rgb(y0, cb0, cr0);
                (y0, cb0, cr0, r0, g0, b0)
            };

            let dst = &mut out[(y * w + x) * out_ch..(y * w + x + 1) * out_ch];
            match out_color_space {
                JCS_GRAYSCALE => {
                    dst[0] = y_val;
                }
                JCS_YCBCR => {
                    dst[0] = y_val;
                    dst[1] = cb_val;
                    dst[2] = cr_val;
                }
                JCS_RGB | JCS_EXT_RGB => {
                    dst[0] = r;
                    dst[1] = g;
                    dst[2] = b;
                }
                JCS_EXT_BGR => {
                    dst[0] = b;
                    dst[1] = g;
                    dst[2] = r;
                }
                JCS_EXT_RGBA | JCS_EXT_RGBX => {
                    dst[0] = r;
                    dst[1] = g;
                    dst[2] = b;
                    dst[3] = 0xFF;
                }
                JCS_EXT_BGRA | JCS_EXT_BGRX => {
                    dst[0] = b;
                    dst[1] = g;
                    dst[2] = r;
                    dst[3] = 0xFF;
                }
                JCS_EXT_ARGB | JCS_EXT_XRGB => {
                    dst[0] = 0xFF;
                    dst[1] = r;
                    dst[2] = g;
                    dst[3] = b;
                }
                JCS_EXT_ABGR | JCS_EXT_XBGR => {
                    dst[0] = 0xFF;
                    dst[1] = b;
                    dst[2] = g;
                    dst[3] = r;
                }
                _ => unreachable!(),
            }
        }
    }

    Ok((info, out))
}

#[allow(clippy::too_many_arguments)]
fn decode_baseline_scan(
    reader: &mut EntropyReader<'_>,
    planes: &mut [ComponentPlanes],
    scan_comps: &[(usize, usize, usize)],
    dc_huff: &[Option<HuffDecodeTable>; 4],
    ac_huff: &[Option<HuffDecodeTable>; 4],
    mcus_x: usize,
    mcus_y: usize,
    restart_interval: usize,
) -> Result<(), JpegError> {
    let mut last_dc = [0i32; 4];
    let mut mcu_counter = 0usize;

    if scan_comps.len() == 1 && planes.len() > 1 {
        // Non-interleaved single-component baseline scan.
        let (cidx, td, ta) = scan_comps[0];
        let dc_t = dc_huff[td].as_ref().ok_or(JpegError::Corrupt("missing DC Huffman table"))?;
        let ac_t = ac_huff[ta].as_ref().ok_or(JpegError::Corrupt("missing AC Huffman table"))?;
        let bx_total = planes[cidx].blocks_x;
        let by_total = planes[cidx].blocks_y;
        for by in 0..by_total {
            for bx in 0..bx_total {
                if restart_interval > 0 && mcu_counter > 0 && mcu_counter % restart_interval == 0 {
                    reader.reset_for_restart()?;
                    last_dc = [0; 4];
                }
                decode_baseline_block(reader, dc_t, ac_t, &mut last_dc[0], &mut planes[cidx].coeffs[by * bx_total + bx])?;
                mcu_counter += 1;
            }
        }
        return Ok(());
    }

    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            if restart_interval > 0 && mcu_counter > 0 && mcu_counter % restart_interval == 0 {
                reader.reset_for_restart()?;
                last_dc = [0; 4];
            }
            for (si, &(cidx, td, ta)) in scan_comps.iter().enumerate() {
                let dc_t = dc_huff[td].as_ref().ok_or(JpegError::Corrupt("missing DC Huffman table"))?;
                let ac_t = ac_huff[ta].as_ref().ok_or(JpegError::Corrupt("missing AC Huffman table"))?;
                let hs = planes[cidx].spec.h_samp as usize;
                let vs = planes[cidx].spec.v_samp as usize;
                let bx_total = planes[cidx].blocks_x;
                for vy in 0..vs {
                    for hx in 0..hs {
                        let bx = mx * hs + hx;
                        let by = my * vs + vy;
                        decode_baseline_block(
                            reader,
                            dc_t,
                            ac_t,
                            &mut last_dc[si],
                            &mut planes[cidx].coeffs[by * bx_total + bx],
                        )?;
                    }
                }
            }
            mcu_counter += 1;
        }
    }
    Ok(())
}

fn decode_baseline_block(
    reader: &mut EntropyReader<'_>,
    dc_t: &HuffDecodeTable,
    ac_t: &HuffDecodeTable,
    last_dc: &mut i32,
    block: &mut [i32; 64],
) -> Result<(), JpegError> {
    let s = reader.decode_huff(dc_t)?;
    if s > 11 {
        return Err(JpegError::Corrupt("DC difference category > 11"));
    }
    let diff = if s > 0 { huff_extend(reader.get_bits(s)?, s) } else { 0 };
    *last_dc += diff;
    block[0] = *last_dc;

    let mut k = 1usize;
    while k < 64 {
        let rs = reader.decode_huff(ac_t)?;
        let r = (rs >> 4) as usize;
        let s = rs & 0x0F;
        if s == 0 {
            if r == 15 {
                k += 16;
                continue;
            }
            break;
        }
        k += r;
        if k >= 64 {
            return Err(JpegError::Corrupt("AC run-length overflow past 63"));
        }
        let coef = huff_extend(reader.get_bits(s)?, s);
        block[ZIGZAG[k]] = coef;
        k += 1;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn decode_progressive_scan(
    reader: &mut EntropyReader<'_>,
    planes: &mut [ComponentPlanes],
    scan_comps: &[(usize, usize, usize)],
    dc_huff: &[Option<HuffDecodeTable>; 4],
    ac_huff: &[Option<HuffDecodeTable>; 4],
    mcus_x: usize,
    mcus_y: usize,
    img_w: usize,
    img_h: usize,
    max_h: usize,
    max_v: usize,
    restart_interval: usize,
    ss: usize,
    se: usize,
    ah: u8,
    al: u8,
) -> Result<(), JpegError> {
    if ss == 0 {
        if se != 0 {
            return Err(JpegError::Corrupt("progressive scan cannot mix DC and AC coefficients"));
        }
        // Progressive DC scan (may be interleaved across multiple components or single-component).
        let mut last_dc = [0i32; 4];
        let mut mcu_counter = 0usize;
        if scan_comps.len() == 1 && planes.len() > 1 {
            let (cidx, td, _) = scan_comps[0];
            let hs = planes[cidx].spec.h_samp as usize;
            let vs = planes[cidx].spec.v_samp as usize;
            let true_bx = (((img_w * hs + max_h - 1) / max_h) + 7) / 8;
            let true_by = (((img_h * vs + max_v - 1) / max_v) + 7) / 8;
            let stride_bx = planes[cidx].blocks_x;
            for by in 0..true_by {
                for bx in 0..true_bx {
                    if restart_interval > 0 && mcu_counter > 0 && mcu_counter % restart_interval == 0 {
                        reader.reset_for_restart()?;
                        last_dc = [0; 4];
                    }
                    let blk = &mut planes[cidx].coeffs[by * stride_bx + bx];
                    if ah == 0 {
                        let dc_t = dc_huff[td].as_ref().ok_or(JpegError::Corrupt("missing progressive DC table"))?;
                        let s = reader.decode_huff(dc_t)?;
                        if s > 11 {
                            return Err(JpegError::Corrupt("DC category > 11"));
                        }
                        let diff = if s > 0 { huff_extend(reader.get_bits(s)?, s) } else { 0 };
                        last_dc[0] += diff;
                        blk[0] = last_dc[0] << al;
                    } else if reader.get_bits(1)? != 0 {
                        blk[0] |= 1 << al;
                    }
                    mcu_counter += 1;
                }
            }
        } else {
            for my in 0..mcus_y {
                for mx in 0..mcus_x {
                    if restart_interval > 0 && mcu_counter > 0 && mcu_counter % restart_interval == 0 {
                        reader.reset_for_restart()?;
                        last_dc = [0; 4];
                    }
                    for (si, &(cidx, td, _)) in scan_comps.iter().enumerate() {
                        let hs = planes[cidx].spec.h_samp as usize;
                        let vs = planes[cidx].spec.v_samp as usize;
                        let stride_bx = planes[cidx].blocks_x;
                        for vy in 0..vs {
                            for hx in 0..hs {
                                let blk = &mut planes[cidx].coeffs[(my * vs + vy) * stride_bx + (mx * hs + hx)];
                                if ah == 0 {
                                    let dc_t = dc_huff[td]
                                        .as_ref()
                                        .ok_or(JpegError::Corrupt("missing progressive DC table"))?;
                                    let s = reader.decode_huff(dc_t)?;
                                    if s > 11 {
                                        return Err(JpegError::Corrupt("DC category > 11"));
                                    }
                                    let diff = if s > 0 { huff_extend(reader.get_bits(s)?, s) } else { 0 };
                                    last_dc[si] += diff;
                                    blk[0] = last_dc[si] << al;
                                } else if reader.get_bits(1)? != 0 {
                                    blk[0] |= 1 << al;
                                }
                            }
                        }
                    }
                    mcu_counter += 1;
                }
            }
        }
        return Ok(());
    }

    // Progressive AC scan: ITU-T T.81 requires `Ns == 1`.
    if scan_comps.len() != 1 {
        return Err(JpegError::Corrupt("progressive AC scan must have exactly 1 component"));
    }
    let (cidx, _, ta) = scan_comps[0];
    let ac_t = ac_huff[ta].as_ref().ok_or(JpegError::Corrupt("missing progressive AC table"))?;
    let hs = planes[cidx].spec.h_samp as usize;
    let vs = planes[cidx].spec.v_samp as usize;
    let true_bx = (((img_w * hs + max_h - 1) / max_h) + 7) / 8;
    let true_by = (((img_h * vs + max_v - 1) / max_v) + 7) / 8;
    let stride_bx = planes[cidx].blocks_x;

    let mut eobrun = 0usize;
    let mut mcu_counter = 0usize;
    let p1 = 1i32 << al;
    let m1 = (-1i32) << al;

    for by in 0..true_by {
        for bx in 0..true_bx {
            if restart_interval > 0 && mcu_counter > 0 && mcu_counter % restart_interval == 0 {
                reader.reset_for_restart()?;
                eobrun = 0;
            }
            let blk = &mut planes[cidx].coeffs[by * stride_bx + bx];
            if ah == 0 {
                if eobrun > 0 {
                    eobrun -= 1;
                } else {
                    let mut k = ss;
                    while k <= se {
                        let rs = reader.decode_huff(ac_t)?;
                        let r = (rs >> 4) as usize;
                        let s = rs & 0x0F;
                        if s == 0 {
                            if r == 15 {
                                k += 16;
                                continue;
                            }
                            eobrun = 1usize << r;
                            if r > 0 {
                                eobrun += reader.get_bits(r as u8)? as usize;
                            }
                            eobrun -= 1;
                            break;
                        }
                        k += r;
                        if k > se {
                            return Err(JpegError::Corrupt("progressive AC first-scan run past Se"));
                        }
                        blk[ZIGZAG[k]] = huff_extend(reader.get_bits(s)?, s) << al;
                        k += 1;
                    }
                }
            } else {
                // Successive approximation AC refinement (`Ah > 0`).
                let mut k = ss;
                if eobrun == 0 {
                    while k <= se {
                        let rs = reader.decode_huff(ac_t)?;
                        let mut r = (rs >> 4) as i32;
                        let s = rs & 0x0F;
                        let mut new_coef = 0i32;
                        if s == 0 {
                            if r < 15 {
                                eobrun = 1usize << (r as usize);
                                if r > 0 {
                                    eobrun += reader.get_bits(r as u8)? as usize;
                                }
                                break;
                            }
                        } else if s == 1 {
                            new_coef = if reader.get_bits(1)? != 0 { p1 } else { m1 };
                        } else {
                            return Err(JpegError::Corrupt("invalid symbol size in AC refinement scan"));
                        }

                        while k <= se {
                            let zidx = ZIGZAG[k];
                            if blk[zidx] != 0 {
                                if reader.get_bits(1)? != 0 && (blk[zidx] & p1) == 0 {
                                    blk[zidx] += if blk[zidx] >= 0 { p1 } else { m1 };
                                }
                            } else {
                                if r == 0 {
                                    break;
                                }
                                r -= 1;
                            }
                            k += 1;
                        }
                        if new_coef != 0 && k <= se {
                            blk[ZIGZAG[k]] = new_coef;
                        }
                        k += 1;
                    }
                }
                if eobrun > 0 {
                    while k <= se {
                        let zidx = ZIGZAG[k];
                        if blk[zidx] != 0 && reader.get_bits(1)? != 0 && (blk[zidx] & p1) == 0 {
                            blk[zidx] += if blk[zidx] >= 0 { p1 } else { m1 };
                        }
                        k += 1;
                    }
                    eobrun -= 1;
                }
            }
            mcu_counter += 1;
        }
    }
    Ok(())
}

/// 2D separable Loeffler/IJG integer 8x8 IDCT producing clamped `0..=255` spatial pixels.
fn idct_8x8(coef: &[i32; 64], out: &mut [u8; 64]) {
    const C1: i64 = 1138; // sqrt(2)*cos(pi/16)   * 1024 / ... (exact scaled integer DCT constants)
    const C2: i64 = 1338;
    let _ = (C1, C2);

    // Exact 16-bit fixed-point cosine table: `COS_TBL[u][x] = round(alpha(u) * cos((2x+1)*u*pi/16) * 4096)`.
    const COS: [[i32; 8]; 8] = [
        [1448, 1448, 1448, 1448, 1448, 1448, 1448, 1448],
        [2009, 1703, 1138, 400, -400, -1138, -1703, -2009],
        [1892, 784, -784, -1892, -1892, -784, 784, 1892],
        [1703, -400, -2009, -1138, 1138, 2009, 400, -1703],
        [1448, -1448, -1448, 1448, 1448, -1448, -1448, 1448],
        [1138, -2009, 400, 1703, -1703, -400, 2009, -1138],
        [784, -1892, 1892, -784, -784, 1892, -1892, 784],
        [400, -1138, 1703, -2009, 2009, -1703, 1138, -400],
    ];

    // Row pass (scale 1/2 * 4096 = 2048 -> shift right 11 to preserve precision for column pass).
    let mut tmp = [0i32; 64];
    for r in 0..8 {
        let base = r * 8;
        if coef[base + 1] == 0
            && coef[base + 2] == 0
            && coef[base + 3] == 0
            && coef[base + 4] == 0
            && coef[base + 5] == 0
            && coef[base + 6] == 0
            && coef[base + 7] == 0
        {
            let v = (coef[base] * 1448 + 256) >> 9;
            for x in 0..8 {
                tmp[base + x] = v;
            }
            continue;
        }
        for x in 0..8 {
            let mut sum = 0i64;
            for u in 0..8 {
                sum += i64::from(coef[base + u]) * i64::from(COS[u][x]);
            }
            tmp[base + x] = ((sum + 256) >> 9) as i32;
        }
    }

    // Column pass (`COS` is scaled by `2^12` per axis -> `2^24` total; row shifted `>> 9`, so column shifts `>> 15`).
    for x in 0..8 {
        for y in 0..8 {
            let mut sum = 0i64;
            for v in 0..8 {
                sum += i64::from(tmp[v * 8 + x]) * i64::from(COS[v][y]);
            }
            let sample = (((sum + 16_384) >> 15) as i32 + 128).clamp(0, 255);
            out[y * 8 + x] = sample as u8;
        }
    }
}

/// 2D separable integer 8x8 FDCT mapping `[0..=255]` spatial samples (level-shifted by `-128`) to DCT coefficients.
fn fdct_8x8(pixels: &[u8; 64], coef: &mut [i32; 64]) {
    const COS: [[i32; 8]; 8] = [
        [1448, 1448, 1448, 1448, 1448, 1448, 1448, 1448],
        [2009, 1703, 1138, 400, -400, -1138, -1703, -2009],
        [1892, 784, -784, -1892, -1892, -784, 784, 1892],
        [1703, -400, -2009, -1138, 1138, 2009, 400, -1703],
        [1448, -1448, -1448, 1448, 1448, -1448, -1448, 1448],
        [1138, -2009, 400, 1703, -1703, -400, 2009, -1138],
        [784, -1892, 1892, -784, -784, 1892, -1892, 784],
        [400, -1138, 1703, -2009, 2009, -1703, 1138, -400],
    ];

    let mut tmp = [0i32; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut sum = 0i64;
            for x in 0..8 {
                let s = i64::from(pixels[y * 8 + x]) - 128;
                sum += s * i64::from(COS[u][x]);
            }
            tmp[y * 8 + u] = ((sum + 128) >> 8) as i32;
        }
    }

    for u in 0..8 {
        for v in 0..8 {
            let mut sum = 0i64;
            for y in 0..8 {
                sum += i64::from(tmp[y * 8 + u]) * i64::from(COS[v][y]);
            }
            coef[v * 8 + u] = ((sum + 32_768) >> 16) as i32;
        }
    }
}

#[inline]
fn ycbcr_to_rgb(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
    let yv = i32::from(y) << 14;
    let cbv = i32::from(cb) - 128;
    let crv = i32::from(cr) - 128;
    let r = (yv + 22_970 * crv + 8192) >> 14;
    let g = (yv - 5_638 * cbv - 11_700 * crv + 8192) >> 14;
    let b = (yv + 29_032 * cbv + 8192) >> 14;
    (r.clamp(0, 255) as u8, g.clamp(0, 255) as u8, b.clamp(0, 255) as u8)
}

#[inline]
fn rgb_to_ycbcr(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let rv = i32::from(r);
    let gv = i32::from(g);
    let bv = i32::from(b);
    let y = (19_595 * rv + 38_470 * gv + 7_471 * bv + 32_768) >> 16;
    let cb = ((-11_056 * rv - 21_712 * gv + 32_768 * bv + 32_768) >> 16) + 128;
    let cr = ((32_768 * rv - 27_440 * gv - 5_328 * bv + 32_768) >> 16) + 128;
    (y.clamp(0, 255) as u8, cb.clamp(0, 255) as u8, cr.clamp(0, 255) as u8)
}

fn scale_quant_table_zigzag(base_zz: &[u16; 64], quality: i32) -> [u8; 64] {
    let q = quality.clamp(1, 100);
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    let mut out = [0u8; 64];
    for i in 0..64 {
        let v = ((i32::from(base_zz[i]) * scale + 50) / 100).clamp(1, 255);
        out[i] = v as u8;
    }
    out
}

struct EntropyWriter {
    out: Vec<u8>,
    bit_buf: u32,
    bit_count: u8,
}

impl EntropyWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn put_bits(&mut self, bits: u16, count: u8) {
        if count == 0 {
            return;
        }
        let mask = (1u32 << count) - 1;
        self.bit_buf = (self.bit_buf << count) | (u32::from(bits) & mask);
        self.bit_count += count;
        while self.bit_count >= 8 {
            self.bit_count -= 8;
            let b = ((self.bit_buf >> self.bit_count) & 0xFF) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn flush_pad_ones(&mut self) {
        if self.bit_count > 0 {
            let pad = 8 - self.bit_count;
            self.put_bits((1u16 << pad) - 1, pad);
        }
    }
}

#[inline]
fn magnitude_cat_and_bits(val: i32) -> (u8, u16) {
    if val == 0 {
        return (0, 0);
    }
    let abs_v = val.unsigned_abs();
    let cat = (32 - abs_v.leading_zeros()) as u8;
    let bits = if val > 0 {
        abs_v as u16
    } else {
        (abs_v ^ ((1u32 << cat) - 1)) as u16
    };
    (cat, bits)
}

fn encode_huff_block(
    writer: &mut EntropyWriter,
    zz_coef: &[i32; 64],
    last_dc: &mut i32,
    dc_t: &HuffEncodeTable,
    ac_t: &HuffEncodeTable,
) {
    let diff = zz_coef[0] - *last_dc;
    *last_dc = zz_coef[0];
    let (dc_cat, dc_bits) = magnitude_cat_and_bits(diff);
    writer.put_bits(dc_t.codes[dc_cat as usize], dc_t.sizes[dc_cat as usize]);
    writer.put_bits(dc_bits, dc_cat);

    let mut zero_run = 0u8;
    for &ac in &zz_coef[1..] {
        if ac == 0 {
            zero_run += 1;
        } else {
            while zero_run >= 16 {
                writer.put_bits(ac_t.codes[0xF0], ac_t.sizes[0xF0]);
                zero_run -= 16;
            }
            let (cat, bits) = magnitude_cat_and_bits(ac);
            let sym = ((zero_run << 4) | cat) as usize;
            writer.put_bits(ac_t.codes[sym], ac_t.sizes[sym]);
            writer.put_bits(bits, cat);
            zero_run = 0;
        }
    }
    if zero_run > 0 {
        writer.put_bits(ac_t.codes[0x00], ac_t.sizes[0x00]);
    }
}

pub struct EncodeParams {
    pub width: u32,
    pub height: u32,
    pub in_color_space: i32,
    pub jpeg_color_space: i32,
    pub quality: i32,
    pub progressive: bool,
    pub restart_interval: u16,
    pub write_jfif: bool,
    pub density_unit: u8,
    pub x_density: u16,
    pub y_density: u16,
    /// `(h_samp, v_samp)` for component 0 (`Y`): `(2, 2)` -> 4:2:0, `(2, 1)` -> 4:2:2, `(1, 1)` -> 4:4:4.
    pub luma_samp: (u8, u8),
}

pub fn encode_jpeg_pixels(params: &EncodeParams, pixels: &[u8]) -> Result<Vec<u8>, JpegError> {
    let w = params.width as usize;
    let h = params.height as usize;
    if w == 0 || h == 0 || params.width > MAX_DIM || params.height > MAX_DIM {
        return Err(JpegError::Corrupt("invalid encode dimensions"));
    }
    let in_ch = channels_for_colorspace(params.in_color_space)
        .ok_or(JpegError::Unsupported("unsupported input color space"))?;
    if pixels.len() < w * h * in_ch {
        return Err(JpegError::Truncated);
    }

    let is_gray = params.jpeg_color_space == JCS_GRAYSCALE;
    let mut y_full = vec![0u8; w * h];
    let mut cb_full = if is_gray { Vec::new() } else { vec![128u8; w * h] };
    let mut cr_full = if is_gray { Vec::new() } else { vec![128u8; w * h] };

    for py in 0..h {
        for px in 0..w {
            let p = &pixels[(py * w + px) * in_ch..(py * w + px + 1) * in_ch];
            let (yv, cbv, crv) = match params.in_color_space {
                JCS_GRAYSCALE => (p[0], 128, 128),
                JCS_YCBCR => (p[0], p[1], p[2]),
                JCS_RGB | JCS_EXT_RGB | JCS_EXT_RGBA | JCS_EXT_RGBX => rgb_to_ycbcr(p[0], p[1], p[2]),
                JCS_EXT_BGR | JCS_EXT_BGRA | JCS_EXT_BGRX => rgb_to_ycbcr(p[2], p[1], p[0]),
                JCS_EXT_ARGB | JCS_EXT_XRGB => rgb_to_ycbcr(p[1], p[2], p[3]),
                JCS_EXT_ABGR | JCS_EXT_XBGR => rgb_to_ycbcr(p[3], p[2], p[1]),
                _ => return Err(JpegError::Unsupported("unsupported input color space")),
            };
            y_full[py * w + px] = yv;
            if !is_gray {
                cb_full[py * w + px] = cbv;
                cr_full[py * w + px] = crv;
            }
        }
    }

    let q_luma_zz = scale_quant_table_zigzag(&STD_LUMA_QUANT_ZIGZAG, params.quality);
    let q_chroma_zz = scale_quant_table_zigzag(&STD_CHROMA_QUANT_ZIGZAG, params.quality);
    let mut q_luma_nat = [0i32; 64];
    let mut q_chroma_nat = [0i32; 64];
    for z in 0..64 {
        q_luma_nat[ZIGZAG[z]] = i32::from(q_luma_zz[z]);
        q_chroma_nat[ZIGZAG[z]] = i32::from(q_chroma_zz[z]);
    }

    let (yh, yv_samp) = if is_gray {
        (1usize, 1usize)
    } else {
        (params.luma_samp.0.clamp(1, 2) as usize, params.luma_samp.1.clamp(1, 2) as usize)
    };
    let mcu_w = yh * 8;
    let mcu_h = yv_samp * 8;
    let mcus_x = (w + mcu_w - 1) / mcu_w;
    let mcus_y = (h + mcu_h - 1) / mcu_h;

    let quantize_block = |spatial: &[u8; 64], q_nat: &[i32; 64]| -> [i32; 64] {
        let mut raw = [0i32; 64];
        fdct_8x8(spatial, &mut raw);
        let mut zz = [0i32; 64];
        for z in 0..64 {
            let c = raw[ZIGZAG[z]];
            let q = q_nat[ZIGZAG[z]];
            zz[z] = if c >= 0 { (c + q / 2) / q } else { -((-c + q / 2) / q) };
        }
        zz
    };

    let sample_luma_block = |bx: usize, by: usize| -> [u8; 64] {
        let mut blk = [0u8; 64];
        for r in 0..8 {
            let sy = (by * 8 + r).min(h - 1);
            for c in 0..8 {
                let sx = (bx * 8 + c).min(w - 1);
                blk[r * 8 + c] = y_full[sy * w + sx];
            }
        }
        blk
    };

    let sample_chroma_block = |plane: &[u8], mx: usize, my: usize| -> [u8; 64] {
        let mut blk = [0u8; 64];
        for r in 0..8 {
            for c in 0..8 {
                let mut sum = 0u32;
                for dy in 0..yv_samp {
                    let sy = (my * mcu_h + r * yv_samp + dy).min(h - 1);
                    for dx in 0..yh {
                        let sx = (mx * mcu_w + c * yh + dx).min(w - 1);
                        sum += u32::from(plane[sy * w + sx]);
                    }
                }
                let area = (yh * yv_samp) as u32;
                blk[r * 8 + c] = ((sum + area / 2) / area) as u8;
            }
        }
        blk
    };

    let mut y_blocks = vec![[0i32; 64]; mcus_y * yv_samp * mcus_x * yh];
    let mut cb_blocks = if is_gray { Vec::new() } else { vec![[0i32; 64]; mcus_y * mcus_x] };
    let mut cr_blocks = if is_gray { Vec::new() } else { vec![[0i32; 64]; mcus_y * mcus_x] };

    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            for vy in 0..yv_samp {
                for hx in 0..yh {
                    let bx = mx * yh + hx;
                    let by = my * yv_samp + vy;
                    let sp = sample_luma_block(bx, by);
                    y_blocks[by * (mcus_x * yh) + bx] = quantize_block(&sp, &q_luma_nat);
                }
            }
            if !is_gray {
                cb_blocks[my * mcus_x + mx] = quantize_block(&sample_chroma_block(&cb_full, mx, my), &q_chroma_nat);
                cr_blocks[my * mcus_x + mx] = quantize_block(&sample_chroma_block(&cr_full, mx, my), &q_chroma_nat);
            }
        }
    }

    let dc_luma_enc = HuffEncodeTable::build(&STD_DC_LUMA_BITS, &STD_DC_LUMA_VALS);
    let dc_chroma_enc = HuffEncodeTable::build(&STD_DC_CHROMA_BITS, &STD_DC_CHROMA_VALS);
    let ac_luma_enc = HuffEncodeTable::build(&STD_AC_LUMA_BITS, &STD_AC_LUMA_VALS);
    let ac_chroma_enc = HuffEncodeTable::build(&STD_AC_CHROMA_BITS, &STD_AC_CHROMA_VALS);

    let mut out = Vec::with_capacity(w * h / 2 + 1024);
    // SOI
    out.extend_from_slice(&[0xFF, 0xD8]);

    // JFIF APP0
    if params.write_jfif {
        out.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
        out.extend_from_slice(b"JFIF\0");
        out.extend_from_slice(&[0x01, 0x01, params.density_unit]);
        out.extend_from_slice(&params.x_density.to_be_bytes());
        out.extend_from_slice(&params.y_density.to_be_bytes());
        out.extend_from_slice(&[0x00, 0x00]);
    }

    // DQT
    out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, 0x00]);
    out.extend_from_slice(&q_luma_zz);
    if !is_gray {
        out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, 0x01]);
        out.extend_from_slice(&q_chroma_zz);
    }

    // DRI (if enabled)
    if params.restart_interval > 0 {
        out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
        out.extend_from_slice(&params.restart_interval.to_be_bytes());
    }

    // SOF0 (baseline) or SOF2 (progressive)
    let sof_marker = if params.progressive { 0xC2 } else { 0xC0 };
    let ncomp = if is_gray { 1u8 } else { 3u8 };
    let sof_len = 8 + u16::from(ncomp) * 3;
    out.extend_from_slice(&[0xFF, sof_marker]);
    out.extend_from_slice(&sof_len.to_be_bytes());
    out.push(8);
    out.extend_from_slice(&(params.height as u16).to_be_bytes());
    out.extend_from_slice(&(params.width as u16).to_be_bytes());
    out.push(ncomp);
    out.extend_from_slice(&[1, ((yh as u8) << 4) | (yv_samp as u8), 0]);
    if !is_gray {
        out.extend_from_slice(&[2, 0x11, 1]);
        out.extend_from_slice(&[3, 0x11, 1]);
    }

    // DHT
    let emit_dht = |dst: &mut Vec<u8>, tc_th: u8, bits: &[u8; 16], vals: &[u8]| {
        let len = (2 + 1 + 16 + vals.len()) as u16;
        dst.extend_from_slice(&[0xFF, 0xC4]);
        dst.extend_from_slice(&len.to_be_bytes());
        dst.push(tc_th);
        dst.extend_from_slice(bits);
        dst.extend_from_slice(vals);
    };
    emit_dht(&mut out, 0x00, &STD_DC_LUMA_BITS, &STD_DC_LUMA_VALS);
    emit_dht(&mut out, 0x10, &STD_AC_LUMA_BITS, &STD_AC_LUMA_VALS);
    if !is_gray {
        emit_dht(&mut out, 0x01, &STD_DC_CHROMA_BITS, &STD_DC_CHROMA_VALS);
        emit_dht(&mut out, 0x11, &STD_AC_CHROMA_BITS, &STD_AC_CHROMA_VALS);
    }

    if !params.progressive {
        // Single interleaved baseline SOS scan.
        let sos_len = 6 + u16::from(ncomp) * 2;
        out.extend_from_slice(&[0xFF, 0xDA]);
        out.extend_from_slice(&sos_len.to_be_bytes());
        out.push(ncomp);
        out.extend_from_slice(&[1, 0x00]);
        if !is_gray {
            out.extend_from_slice(&[2, 0x11, 3, 0x11]);
        }
        out.extend_from_slice(&[0, 63, 0]);

        let mut ew = EntropyWriter::new();
        let mut last_dc = [0i32; 3];
        let mut mcu_idx = 0usize;
        let mut rst_num = 0u8;
        let ri = params.restart_interval as usize;

        for my in 0..mcus_y {
            for mx in 0..mcus_x {
                if ri > 0 && mcu_idx > 0 && mcu_idx % ri == 0 {
                    ew.flush_pad_ones();
                    ew.out.extend_from_slice(&[0xFF, 0xD0 + (rst_num & 7)]);
                    rst_num = rst_num.wrapping_add(1);
                    last_dc = [0; 3];
                }
                for vy in 0..yv_samp {
                    for hx in 0..yh {
                        let bx = mx * yh + hx;
                        let by = my * yv_samp + vy;
                        encode_huff_block(
                            &mut ew,
                            &y_blocks[by * (mcus_x * yh) + bx],
                            &mut last_dc[0],
                            &dc_luma_enc,
                            &ac_luma_enc,
                        );
                    }
                }
                if !is_gray {
                    encode_huff_block(
                        &mut ew,
                        &cb_blocks[my * mcus_x + mx],
                        &mut last_dc[1],
                        &dc_chroma_enc,
                        &ac_chroma_enc,
                    );
                    encode_huff_block(
                        &mut ew,
                        &cr_blocks[my * mcus_x + mx],
                        &mut last_dc[2],
                        &dc_chroma_enc,
                        &ac_chroma_enc,
                    );
                }
                mcu_idx += 1;
            }
        }
        ew.flush_pad_ones();
        out.extend_from_slice(&ew.out);
    } else {
        // Multi-scan progressive (`SOF2`): Scan 1 = interleaved DC (Ss=0, Se=0), followed by per-component AC scans
        // (`Ss=1..10`, `Ss=11..63`).
        let sos_len = 6 + u16::from(ncomp) * 2;
        out.extend_from_slice(&[0xFF, 0xDA]);
        out.extend_from_slice(&sos_len.to_be_bytes());
        out.push(ncomp);
        out.extend_from_slice(&[1, 0x00]);
        if !is_gray {
            out.extend_from_slice(&[2, 0x11, 3, 0x11]);
        }
        out.extend_from_slice(&[0, 0, 0]);

        let mut ew = EntropyWriter::new();
        let mut last_dc = [0i32; 3];
        let mut dc_mcu_idx = 0usize;
        let mut dc_rst = 0u8;
        let ri = params.restart_interval as usize;
        let encode_dc_only = |w: &mut EntropyWriter, dc: i32, prev: &mut i32, tbl: &HuffEncodeTable| {
            let diff = dc - *prev;
            *prev = dc;
            let (cat, bits) = magnitude_cat_and_bits(diff);
            w.put_bits(tbl.codes[cat as usize], tbl.sizes[cat as usize]);
            w.put_bits(bits, cat);
        };
        for my in 0..mcus_y {
            for mx in 0..mcus_x {
                if ri > 0 && dc_mcu_idx > 0 && dc_mcu_idx % ri == 0 {
                    ew.flush_pad_ones();
                    ew.out.extend_from_slice(&[0xFF, 0xD0 + (dc_rst & 7)]);
                    dc_rst = dc_rst.wrapping_add(1);
                    last_dc = [0; 3];
                }
                for vy in 0..yv_samp {
                    for hx in 0..yh {
                        let bx = mx * yh + hx;
                        let by = my * yv_samp + vy;
                        encode_dc_only(&mut ew, y_blocks[by * (mcus_x * yh) + bx][0], &mut last_dc[0], &dc_luma_enc);
                    }
                }
                if !is_gray {
                    encode_dc_only(&mut ew, cb_blocks[my * mcus_x + mx][0], &mut last_dc[1], &dc_chroma_enc);
                    encode_dc_only(&mut ew, cr_blocks[my * mcus_x + mx][0], &mut last_dc[2], &dc_chroma_enc);
                }
                dc_mcu_idx += 1;
            }
        }
        ew.flush_pad_ones();
        out.extend_from_slice(&ew.out);

        // Emit AC band scans `[1..=10]` and `[11..=63]` for each component.
        let emit_ac_band = |dst: &mut Vec<u8>,
                            cid: u8,
                            ta: u8,
                            blocks: &[[i32; 64]],
                            stride_bx: usize,
                            true_bx: usize,
                            true_by: usize,
                            ss: usize,
                            se: usize,
                            ac_t: &HuffEncodeTable| {
            dst.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, cid, ta, ss as u8, se as u8, 0x00]);
            let mut w = EntropyWriter::new();
            let mut ac_mcu_idx = 0usize;
            let mut ac_rst = 0u8;
            for by in 0..true_by {
                for bx in 0..true_bx {
                    if ri > 0 && ac_mcu_idx > 0 && ac_mcu_idx % ri == 0 {
                        w.flush_pad_ones();
                        w.out.extend_from_slice(&[0xFF, 0xD0 + (ac_rst & 7)]);
                        ac_rst = ac_rst.wrapping_add(1);
                    }
                    let zz = &blocks[by * stride_bx + bx];
                    let mut zero_run = 0u8;
                    for &ac in &zz[ss..=se] {
                        if ac == 0 {
                            zero_run += 1;
                        } else {
                            while zero_run >= 16 {
                                w.put_bits(ac_t.codes[0xF0], ac_t.sizes[0xF0]);
                                zero_run -= 16;
                            }
                            let (cat, bits) = magnitude_cat_and_bits(ac);
                            let sym = ((zero_run << 4) | cat) as usize;
                            w.put_bits(ac_t.codes[sym], ac_t.sizes[sym]);
                            w.put_bits(bits, cat);
                            zero_run = 0;
                        }
                    }
                    if zero_run > 0 {
                        w.put_bits(ac_t.codes[0x00], ac_t.sizes[0x00]);
                    }
                    ac_mcu_idx += 1;
                }
            }
            w.flush_pad_ones();
            dst.extend_from_slice(&w.out);
        };

        let y_true_bx = (w + 7) / 8;
        let y_true_by = (h + 7) / 8;
        emit_ac_band(&mut out, 1, 0x00, &y_blocks, mcus_x * yh, y_true_bx, y_true_by, 1, 10, &ac_luma_enc);
        emit_ac_band(&mut out, 1, 0x00, &y_blocks, mcus_x * yh, y_true_bx, y_true_by, 11, 63, &ac_luma_enc);
        if !is_gray {
            let c_true_bx = (((w + yh - 1) / yh) + 7) / 8;
            let c_true_by = (((h + yv_samp - 1) / yv_samp) + 7) / 8;
            emit_ac_band(&mut out, 2, 0x01, &cb_blocks, mcus_x, c_true_bx, c_true_by, 1, 10, &ac_chroma_enc);
            emit_ac_band(&mut out, 2, 0x01, &cb_blocks, mcus_x, c_true_bx, c_true_by, 11, 63, &ac_chroma_enc);
            emit_ac_band(&mut out, 3, 0x01, &cr_blocks, mcus_x, c_true_bx, c_true_by, 1, 10, &ac_chroma_enc);
            emit_ac_band(&mut out, 3, 0x01, &cr_blocks, mcus_x, c_true_bx, c_true_by, 11, 63, &ac_chroma_enc);
        }
    }

    // EOI
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}
