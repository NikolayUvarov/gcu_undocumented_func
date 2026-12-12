//! Pure safe Rust (`#![forbid(unsafe_code)]`) PNG chunk, scanline filter (None/Sub/Up/Average/Paeth), Adam7
//! interlace/deinterlace, and pixel transformation engine (`ports/libpng/`, 650-DEV-0009).
#![forbid(unsafe_code)]

use alloc::vec;
use alloc::vec::Vec;

pub const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

pub const COLOR_GRAY: u8 = 0;
pub const COLOR_RGB: u8 = 2;
pub const COLOR_PALETTE: u8 = 3;
pub const COLOR_GRAY_ALPHA: u8 = 4;
pub const COLOR_RGBA: u8 = 6;

pub const INTERLACE_NONE: u8 = 0;
pub const INTERLACE_ADAM7: u8 = 1;

pub const FILTER_MASK_NONE: u32 = 0x08;
pub const FILTER_MASK_SUB: u32 = 0x10;
pub const FILTER_MASK_UP: u32 = 0x20;
pub const FILTER_MASK_AVG: u32 = 0x40;
pub const FILTER_MASK_PAETH: u32 = 0x80;
pub const FILTER_MASK_ALL: u32 = 0xF8;

const MAX_DIMENSION: u32 = 65_536;
const MAX_PIXELS: u64 = 64_000_000;

const ADAM7_X0: [u32; 7] = [0, 4, 0, 2, 0, 1, 0];
const ADAM7_Y0: [u32; 7] = [0, 0, 4, 0, 2, 0, 1];
const ADAM7_DX: [u32; 7] = [8, 8, 4, 4, 2, 2, 1];
const ADAM7_DY: [u32; 7] = [8, 8, 4, 2, 2, 1, 1];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PngColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PngColor16 {
    pub index: u8,
    pub red: u16,
    pub green: u16,
    pub blue: u16,
    pub gray: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ihdr {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color_type: u8,
    pub compression: u8,
    pub filter: u8,
    pub interlace: u8,
}

impl Ihdr {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.width == 0 || self.height == 0 || self.width > MAX_DIMENSION || self.height > MAX_DIMENSION {
            return Err("invalid PNG dimensions");
        }
        if u64::from(self.width) * u64::from(self.height) > MAX_PIXELS {
            return Err("PNG pixel count exceeds bound");
        }
        if self.compression != 0 || self.filter != 0 || self.interlace > INTERLACE_ADAM7 {
            return Err("unsupported PNG compression/filter/interlace method");
        }
        let ok_depth = match self.color_type {
            COLOR_GRAY => matches!(self.bit_depth, 1 | 2 | 4 | 8 | 16),
            COLOR_RGB | COLOR_GRAY_ALPHA | COLOR_RGBA => matches!(self.bit_depth, 8 | 16),
            COLOR_PALETTE => matches!(self.bit_depth, 1 | 2 | 4 | 8),
            _ => false,
        };
        if !ok_depth {
            return Err("invalid PNG color_type / bit_depth pair");
        }
        Ok(())
    }

    pub fn channels(&self) -> u8 {
        channels_for_color(self.color_type)
    }

    pub fn bits_per_pixel(&self) -> usize {
        usize::from(self.channels()) * usize::from(self.bit_depth)
    }

    pub fn filter_bpp(&self) -> usize {
        self.bits_per_pixel().div_ceil(8).max(1)
    }

    pub fn raw_rowbytes(&self) -> usize {
        (usize::try_from(self.width).unwrap_or(0) * self.bits_per_pixel()).div_ceil(8)
    }
}

pub fn channels_for_color(color_type: u8) -> u8 {
    match color_type {
        COLOR_GRAY | COLOR_PALETTE => 1,
        COLOR_GRAY_ALPHA => 2,
        COLOR_RGB => 3,
        COLOR_RGBA => 4,
        _ => 0,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Transforms {
    pub expand_subbyte: bool,
    pub packing_bytes: bool,
    pub palette_to_rgb: bool,
    pub trns_to_alpha: bool,
    pub gray_to_rgb: bool,
    pub strip_16: bool,
    pub strip_alpha: bool,
    pub bgr: bool,
    /// `(filler_value, filler_after, marks_alpha_color_type)`
    pub filler: Option<(u16, bool, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputLayout {
    pub bit_depth: u8,
    pub color_type: u8,
    pub channels: u8,
    pub rowbytes: usize,
}

impl Transforms {
    pub fn output_layout(&self, ihdr: &Ihdr, has_trns: bool) -> OutputLayout {
        let mut depth = ihdr.bit_depth;
        let mut color = ihdr.color_type;

        if color == COLOR_PALETTE && self.palette_to_rgb {
            color = COLOR_RGB;
            depth = 8;
        }
        if color == COLOR_GRAY && depth < 8 && self.expand_subbyte {
            depth = 8;
        }
        if depth < 8 && self.packing_bytes {
            depth = 8;
        }
        if self.trns_to_alpha && has_trns {
            match color {
                COLOR_PALETTE => {
                    color = COLOR_RGBA;
                    depth = 8;
                }
                COLOR_GRAY => {
                    color = COLOR_GRAY_ALPHA;
                    if depth < 8 {
                        depth = 8;
                    }
                }
                COLOR_RGB => {
                    color = COLOR_RGBA;
                }
                _ => {}
            }
        }
        if self.gray_to_rgb {
            if color == COLOR_GRAY {
                color = COLOR_RGB;
                if depth < 8 {
                    depth = 8;
                }
            } else if color == COLOR_GRAY_ALPHA {
                color = COLOR_RGBA;
            }
        }
        if depth == 16 && self.strip_16 {
            depth = 8;
        }
        if self.strip_alpha {
            if color == COLOR_RGBA {
                color = COLOR_RGB;
            } else if color == COLOR_GRAY_ALPHA {
                color = COLOR_GRAY;
            }
        }
        let mut channels = channels_for_color(color);
        if let Some((_, _, as_alpha)) = self.filler {
            if (color == COLOR_RGB && channels == 3) || (color == COLOR_GRAY && depth >= 8 && channels == 1) {
                channels += 1;
                if as_alpha {
                    color = if color == COLOR_RGB { COLOR_RGBA } else { COLOR_GRAY_ALPHA };
                }
            }
        }
        let bits_per_pixel = usize::from(channels) * usize::from(depth);
        let rowbytes = (usize::try_from(ihdr.width).unwrap_or(0) * bits_per_pixel).div_ceil(8);
        OutputLayout { bit_depth: depth, color_type: color, channels, rowbytes }
    }

    pub fn is_identity(&self, has_trns: bool) -> bool {
        !self.expand_subbyte
            && !self.packing_bytes
            && !self.palette_to_rgb
            && !(self.trns_to_alpha && has_trns)
            && !self.gray_to_rgb
            && !self.strip_16
            && !self.strip_alpha
            && !self.bgr
            && self.filler.is_none()
    }
}

#[inline]
fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let p = i32::from(a) + i32::from(b) - i32::from(c);
    let pa = (p - i32::from(a)).abs();
    let pb = (p - i32::from(b)).abs();
    let pc = (p - i32::from(c)).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

pub fn unfilter_scanline(filter: u8, filtered: &[u8], prev: &[u8], bpp: usize, out: &mut [u8]) -> Result<(), &'static str> {
    if filtered.len() != out.len() || prev.len() != out.len() {
        return Err("PNG scanline length mismatch");
    }
    match filter {
        0 => out.copy_from_slice(filtered),
        1 => {
            for i in 0..out.len() {
                let a = if i >= bpp { out[i - bpp] } else { 0 };
                out[i] = filtered[i].wrapping_add(a);
            }
        }
        2 => {
            for i in 0..out.len() {
                out[i] = filtered[i].wrapping_add(prev[i]);
            }
        }
        3 => {
            for i in 0..out.len() {
                let a = if i >= bpp { u16::from(out[i - bpp]) } else { 0 };
                let b = u16::from(prev[i]);
                out[i] = filtered[i].wrapping_add(((a + b) >> 1) as u8);
            }
        }
        4 => {
            for i in 0..out.len() {
                let a = if i >= bpp { out[i - bpp] } else { 0 };
                let b = prev[i];
                let c = if i >= bpp { prev[i - bpp] } else { 0 };
                out[i] = filtered[i].wrapping_add(paeth_predictor(a, b, c));
            }
        }
        _ => return Err("invalid PNG scanline filter byte"),
    }
    Ok(())
}

pub fn filter_scanline(raw: &[u8], prev: &[u8], bpp: usize, mask: u32, dst: &mut Vec<u8>) {
    let active = if (mask & FILTER_MASK_ALL) == 0 { FILTER_MASK_NONE } else { mask & FILTER_MASK_ALL };
    let candidates: [(u8, u32); 5] = [
        (0, FILTER_MASK_NONE),
        (1, FILTER_MASK_SUB),
        (2, FILTER_MASK_UP),
        (3, FILTER_MASK_AVG),
        (4, FILTER_MASK_PAETH),
    ];

    let mut best_filter = 0u8;
    let mut best_score = u64::MAX;
    let mut scratch = vec![0u8; raw.len()];
    let mut best_buf = vec![0u8; raw.len()];

    for &(ftype, fbit) in &candidates {
        if (active & fbit) == 0 {
            continue;
        }
        let mut score = 0u64;
        for i in 0..raw.len() {
            let a = if i >= bpp { raw[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            let pred = match ftype {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((u16::from(a) + u16::from(b)) >> 1) as u8,
                _ => paeth_predictor(a, b, c),
            };
            let diff = raw[i].wrapping_sub(pred);
            scratch[i] = diff;
            score += u64::from((diff as i8).unsigned_abs());
        }
        if score < best_score {
            best_score = score;
            best_filter = ftype;
            best_buf.copy_from_slice(&scratch);
        }
    }

    dst.push(best_filter);
    dst.extend_from_slice(&best_buf);
}

fn get_subbyte_sample(row: &[u8], x: usize, bit_depth: u8) -> u8 {
    match bit_depth {
        1 => (row[x >> 3] >> (7 - (x & 7))) & 0x01,
        2 => (row[x >> 2] >> (6 - ((x & 3) << 1))) & 0x03,
        4 => (row[x >> 1] >> (4 - ((x & 1) << 2))) & 0x0F,
        _ => row[x],
    }
}

fn set_subbyte_sample(row: &mut [u8], x: usize, bit_depth: u8, val: u8) {
    match bit_depth {
        1 => {
            let shift = 7 - (x & 7);
            row[x >> 3] = (row[x >> 3] & !(1 << shift)) | ((val & 1) << shift);
        }
        2 => {
            let shift = 6 - ((x & 3) << 1);
            row[x >> 2] = (row[x >> 2] & !(3 << shift)) | ((val & 3) << shift);
        }
        4 => {
            let shift = 4 - ((x & 1) << 2);
            row[x >> 1] = (row[x >> 1] & !(0x0F << shift)) | ((val & 0x0F) << shift);
        }
        _ => row[x] = val,
    }
}

/// Unfilters decompressed `IDAT` bytes (non-interlaced or Adam7) into `height` raw rows of `ihdr.raw_rowbytes()` bytes.
pub fn decode_raw_rows(ihdr: &Ihdr, inflated: &[u8]) -> Result<Vec<Vec<u8>>, &'static str> {
    let w = ihdr.width as usize;
    let h = ihdr.height as usize;
    let raw_rb = ihdr.raw_rowbytes();
    let bpp = ihdr.filter_bpp();

    if ihdr.interlace == INTERLACE_NONE {
        let needed = h.checked_mul(1 + raw_rb).ok_or("PNG image size overflow")?;
        if inflated.len() < needed {
            return Err("truncated decompressed IDAT data");
        }
        let mut rows = Vec::with_capacity(h);
        let mut prev = vec![0u8; raw_rb];
        let mut pos = 0usize;
        for _ in 0..h {
            let filter = inflated[pos];
            let slice = &inflated[pos + 1..pos + 1 + raw_rb];
            let mut cur = vec![0u8; raw_rb];
            unfilter_scanline(filter, slice, &prev, bpp, &mut cur)?;
            prev.copy_from_slice(&cur);
            rows.push(cur);
            pos += 1 + raw_rb;
        }
        return Ok(rows);
    }

    // Adam7 7-pass de-interlacing.
    let mut rows = vec![vec![0u8; raw_rb]; h];
    let bits_pp = ihdr.bits_per_pixel();
    let mut pos = 0usize;

    for pass in 0..7 {
        let x0 = ADAM7_X0[pass] as usize;
        let y0 = ADAM7_Y0[pass] as usize;
        let dx = ADAM7_DX[pass] as usize;
        let dy = ADAM7_DY[pass] as usize;
        if w <= x0 || h <= y0 {
            continue;
        }
        let pw = (w - x0 + dx - 1) / dx;
        let ph = (h - y0 + dy - 1) / dy;
        let pass_rb = (pw * bits_pp).div_ceil(8);
        let mut prev = vec![0u8; pass_rb];
        let mut cur = vec![0u8; pass_rb];

        for py in 0..ph {
            if pos + 1 + pass_rb > inflated.len() {
                return Err("truncated Adam7 decompressed IDAT stream");
            }
            let filter = inflated[pos];
            let slice = &inflated[pos + 1..pos + 1 + pass_rb];
            unfilter_scanline(filter, slice, &prev, bpp, &mut cur)?;
            prev.copy_from_slice(&cur);
            pos += 1 + pass_rb;

            let dst_y = y0 + py * dy;
            let dst_row = &mut rows[dst_y];
            if ihdr.bit_depth < 8 {
                for px in 0..pw {
                    let s = get_subbyte_sample(&cur, px, ihdr.bit_depth);
                    set_subbyte_sample(dst_row, x0 + px * dx, ihdr.bit_depth, s);
                }
            } else {
                let pixel_bytes = bits_pp / 8;
                for px in 0..pw {
                    let dst_x = x0 + px * dx;
                    dst_row[dst_x * pixel_bytes..(dst_x + 1) * pixel_bytes]
                        .copy_from_slice(&cur[px * pixel_bytes..(px + 1) * pixel_bytes]);
                }
            }
        }
    }

    Ok(rows)
}

/// Filters `height` raw rows into an uncompressed `IDAT` byte stream (non-interlaced or Adam7).
pub fn encode_raw_rows(ihdr: &Ihdr, rows: &[&[u8]], filter_mask: u32) -> Result<Vec<u8>, &'static str> {
    let w = ihdr.width as usize;
    let h = ihdr.height as usize;
    let raw_rb = ihdr.raw_rowbytes();
    let bpp = ihdr.filter_bpp();
    if rows.len() != h || rows.iter().any(|r| r.len() < raw_rb) {
        return Err("invalid input row buffer for PNG write");
    }

    let mut out = Vec::new();
    if ihdr.interlace == INTERLACE_NONE {
        out.reserve(h * (1 + raw_rb));
        let mut prev = vec![0u8; raw_rb];
        for row in rows {
            let slice = &row[..raw_rb];
            filter_scanline(slice, &prev, bpp, filter_mask, &mut out);
            prev.copy_from_slice(slice);
        }
        return Ok(out);
    }

    let bits_pp = ihdr.bits_per_pixel();
    for pass in 0..7 {
        let x0 = ADAM7_X0[pass] as usize;
        let y0 = ADAM7_Y0[pass] as usize;
        let dx = ADAM7_DX[pass] as usize;
        let dy = ADAM7_DY[pass] as usize;
        if w <= x0 || h <= y0 {
            continue;
        }
        let pw = (w - x0 + dx - 1) / dx;
        let ph = (h - y0 + dy - 1) / dy;
        let pass_rb = (pw * bits_pp).div_ceil(8);
        let mut prev = vec![0u8; pass_rb];
        let mut cur = vec![0u8; pass_rb];

        for py in 0..ph {
            cur.fill(0);
            let src_row = &rows[y0 + py * dy][..raw_rb];
            if ihdr.bit_depth < 8 {
                for px in 0..pw {
                    let s = get_subbyte_sample(src_row, x0 + px * dx, ihdr.bit_depth);
                    set_subbyte_sample(&mut cur, px, ihdr.bit_depth, s);
                }
            } else {
                let pixel_bytes = bits_pp / 8;
                for px in 0..pw {
                    let src_x = x0 + px * dx;
                    cur[px * pixel_bytes..(px + 1) * pixel_bytes]
                        .copy_from_slice(&src_row[src_x * pixel_bytes..(src_x + 1) * pixel_bytes]);
                }
            }
            filter_scanline(&cur, &prev, bpp, filter_mask, &mut out);
            prev.copy_from_slice(&cur);
        }
    }
    Ok(out)
}

fn scale_subbyte_gray(sample: u8, bit_depth: u8) -> u8 {
    match bit_depth {
        1 => if sample != 0 { 255 } else { 0 },
        2 => sample * 85,
        4 => sample * 17,
        _ => sample,
    }
}

/// Applies configured libpng read transforms to one raw row, producing `layout.rowbytes` bytes.
pub fn transform_row(
    ihdr: &Ihdr,
    raw_row: &[u8],
    tr: &Transforms,
    palette: &[PngColor],
    trns_alpha: &[u8],
    trns_color: Option<PngColor16>,
    has_trns: bool,
) -> Vec<u8> {
    let layout = tr.output_layout(ihdr, has_trns);
    if tr.is_identity(has_trns) {
        return raw_row[..layout.rowbytes].to_vec();
    }

    let w = ihdr.width as usize;
    let mut depth = ihdr.bit_depth;
    let mut color = ihdr.color_type;

    // Decode each pixel into up to 4 u16 channels `[c0, c1, c2, c3]` at current `depth` (8 or 16, or subbyte).
    let mut pixels: Vec<[u16; 4]> = Vec::with_capacity(w);
    match (ihdr.color_type, ihdr.bit_depth) {
        (COLOR_GRAY, d @ (1 | 2 | 4)) => {
            for x in 0..w {
                pixels.push([u16::from(get_subbyte_sample(raw_row, x, d)), 0, 0, 0]);
            }
        }
        (COLOR_PALETTE, d @ (1 | 2 | 4 | 8)) => {
            for x in 0..w {
                let idx = if d == 8 { raw_row[x] } else { get_subbyte_sample(raw_row, x, d) };
                pixels.push([u16::from(idx), 0, 0, 0]);
            }
        }
        (_, 8) => {
            let ch = usize::from(ihdr.channels());
            for x in 0..w {
                let mut p = [0u16; 4];
                for c in 0..ch {
                    p[c] = u16::from(raw_row[x * ch + c]);
                }
                pixels.push(p);
            }
        }
        (_, 16) => {
            let ch = usize::from(ihdr.channels());
            for x in 0..w {
                let mut p = [0u16; 4];
                for c in 0..ch {
                    let off = (x * ch + c) * 2;
                    p[c] = u16::from_be_bytes([raw_row[off], raw_row[off + 1]]);
                }
                pixels.push(p);
            }
        }
        _ => {}
    }

    // 1. Palette -> RGB (and optional tRNS -> RGBA).
    if color == COLOR_PALETTE && (tr.palette_to_rgb || (tr.trns_to_alpha && has_trns)) {
        let with_alpha = tr.trns_to_alpha && has_trns;
        for p in &mut pixels {
            let idx = p[0] as usize;
            let c = palette.get(idx).copied().unwrap_or_default();
            let a = if with_alpha { trns_alpha.get(idx).copied().unwrap_or(255) } else { 255 };
            *p = [u16::from(c.red), u16::from(c.green), u16::from(c.blue), u16::from(a)];
        }
        color = if with_alpha { COLOR_RGBA } else { COLOR_RGB };
        depth = 8;
    }

    // 2. Sub-byte gray expansion / byte packing.
    if color == COLOR_GRAY && depth < 8 {
        if tr.expand_subbyte || (tr.trns_to_alpha && has_trns) || tr.gray_to_rgb {
            let orig_d = depth;
            let trns_raw = trns_color.map(|tc| tc.gray);
            let want_alpha = tr.trns_to_alpha && has_trns && trns_raw.is_some();
            for p in &mut pixels {
                let raw_s = p[0];
                let scaled = u16::from(scale_subbyte_gray(raw_s as u8, orig_d));
                let alpha = if want_alpha && Some(raw_s) == trns_raw { 0 } else { 255 };
                *p = if want_alpha { [scaled, alpha, 0, 0] } else { [scaled, 0, 0, 0] };
            }
            depth = 8;
            if want_alpha {
                color = COLOR_GRAY_ALPHA;
            }
        } else if tr.packing_bytes {
            depth = 8;
        }
    } else if color == COLOR_PALETTE && depth < 8 && tr.packing_bytes {
        depth = 8;
    }

    // 3. tRNS to alpha for 8/16-bit GRAY and RGB.
    if tr.trns_to_alpha && has_trns {
        let max_v = if depth == 16 { 0xFFFFu16 } else { 0xFFu16 };
        if color == COLOR_GRAY {
            if let Some(tc) = trns_color {
                for p in &mut pixels {
                    let a = if p[0] == tc.gray { 0 } else { max_v };
                    p[1] = a;
                }
                color = COLOR_GRAY_ALPHA;
            }
        } else if color == COLOR_RGB {
            if let Some(tc) = trns_color {
                for p in &mut pixels {
                    let a = if p[0] == tc.red && p[1] == tc.green && p[2] == tc.blue { 0 } else { max_v };
                    p[3] = a;
                }
                color = COLOR_RGBA;
            }
        }
    }

    // 4. Gray -> RGB / GrayAlpha -> RGBA.
    if tr.gray_to_rgb {
        if color == COLOR_GRAY {
            for p in &mut pixels {
                let g = p[0];
                *p = [g, g, g, 0];
            }
            color = COLOR_RGB;
        } else if color == COLOR_GRAY_ALPHA {
            for p in &mut pixels {
                let (g, a) = (p[0], p[1]);
                *p = [g, g, g, a];
            }
            color = COLOR_RGBA;
        }
    }

    // 5. Strip 16-bit -> 8-bit (`(v >> 8)` / rounded `(v * 255 + 32895) >> 16`).
    if depth == 16 && tr.strip_16 {
        for p in &mut pixels {
            for c in p.iter_mut() {
                *c = ((u32::from(*c) * 255 + 32895) >> 16) as u16;
            }
        }
        depth = 8;
    }

    // 6. Strip alpha.
    if tr.strip_alpha {
        if color == COLOR_RGBA {
            color = COLOR_RGB;
        } else if color == COLOR_GRAY_ALPHA {
            color = COLOR_GRAY;
        }
    }

    // 7. BGR channel swap for RGB / RGBA.
    if tr.bgr && matches!(color, COLOR_RGB | COLOR_RGBA) {
        for p in &mut pixels {
            p.swap(0, 2);
        }
    }

    // 8. Filler / add_alpha on RGB (3 -> 4 channels) or 8/16-bit GRAY (1 -> 2 channels).
    let mut out_channels = usize::from(channels_for_color(color));
    if let Some((filler_val, after, _)) = tr.filler {
        let f = if depth == 16 { filler_val } else { filler_val & 0xFF };
        if color == COLOR_RGB && out_channels == 3 {
            for p in &mut pixels {
                if after {
                    p[3] = f;
                } else {
                    *p = [f, p[0], p[1], p[2]];
                }
            }
            out_channels = 4;
        } else if color == COLOR_GRAY && depth >= 8 && out_channels == 1 {
            for p in &mut pixels {
                if after {
                    p[1] = f;
                } else {
                    *p = [f, p[0], 0, 0];
                }
            }
            out_channels = 2;
        }
    }

    // Serialize into output row buffer.
    let mut out = vec![0u8; layout.rowbytes];
    if depth < 8 {
        for (x, p) in pixels.iter().enumerate() {
            set_subbyte_sample(&mut out, x, depth, p[0] as u8);
        }
    } else if depth == 8 {
        for (x, p) in pixels.iter().enumerate() {
            for c in 0..out_channels {
                out[x * out_channels + c] = p[c] as u8;
            }
        }
    } else {
        for (x, p) in pixels.iter().enumerate() {
            for c in 0..out_channels {
                let bytes = p[c].to_be_bytes();
                let off = (x * out_channels + c) * 2;
                out[off] = bytes[0];
                out[off + 1] = bytes[1];
            }
        }
    }
    out
}
