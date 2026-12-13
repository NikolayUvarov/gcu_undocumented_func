#![forbid(unsafe_code)]
//! Pure safe Rust (`#![no_std]` + `alloc`) W3C WOFF 2.0 (`wOF2`) WebFont decoder & encoder
//! (`ports/woff2/`, `650-DEV-0016`), supporting transformed `glyf`, `loca`, and `hmtx` tables.

use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woff2Error {
    Truncated,
    InvalidHeader,
    InvalidVarInt,
    InvalidDirectory,
    BrotliFailed,
    InvalidGlyfTransform,
    InvalidLocaTransform,
    InvalidHmtxTransform,
    InvalidSfnt,
}

const WOFF2_SIGNATURE: u32 = 0x774F_4632; // "wOF2"
const TAG_GLYF: u32 = u32::from_be_bytes(*b"glyf");
const TAG_LOCA: u32 = u32::from_be_bytes(*b"loca");
const TAG_HEAD: u32 = u32::from_be_bytes(*b"head");
const TAG_HHEA: u32 = u32::from_be_bytes(*b"hhea");
const TAG_HMTX: u32 = u32::from_be_bytes(*b"hmtx");
const TAG_MAXP: u32 = u32::from_be_bytes(*b"maxp");
const TAG_DSIG: u32 = u32::from_be_bytes(*b"DSIG");
const TAG_TTCF: u32 = u32::from_be_bytes(*b"ttcf");

const KNOWN_TAGS: [[u8; 4]; 63] = [
    *b"cmap", *b"head", *b"hhea", *b"hmtx", *b"maxp", *b"name", *b"OS/2", *b"post",
    *b"cvt ", *b"fpgm", *b"glyf", *b"loca", *b"prep", *b"CFF ", *b"VORG", *b"EBDT",
    *b"EBLC", *b"gasp", *b"hdmx", *b"kern", *b"LTSH", *b"PCLT", *b"VDMX", *b"vhea",
    *b"vmtx", *b"BASE", *b"GDEF", *b"GPOS", *b"GSUB", *b"EBSC", *b"JSTF", *b"MATH",
    *b"CBDT", *b"CBLC", *b"COLR", *b"CPAL", *b"SVG ", *b"sbix", *b"acnt", *b"avar",
    *b"bdat", *b"bloc", *b"bsln", *b"cvar", *b"fdsc", *b"feat", *b"fmtx", *b"fvar",
    *b"gvar", *b"hsty", *b"just", *b"lcar", *b"mort", *b"morx", *b"opbd", *b"prop",
    *b"trak", *b"Zapf", *b"Silf", *b"Glat", *b"Gloc", *b"Feat", *b"Sill",
];

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn rem(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Result<u8, Woff2Error> {
        if self.pos >= self.buf.len() {
            return Err(Woff2Error::Truncated);
        }
        let v = self.buf[self.pos];
        self.pos += 1;
        Ok(v)
    }

    fn read_u16(&mut self) -> Result<u16, Woff2Error> {
        let s = self.read_slice(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }

    fn read_i16(&mut self) -> Result<i16, Woff2Error> {
        Ok(self.read_u16()? as i16)
    }

    fn read_u32(&mut self) -> Result<u32, Woff2Error> {
        let s = self.read_slice(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], Woff2Error> {
        if self.pos.checked_add(len).map_or(true, |e| e > self.buf.len()) {
            return Err(Woff2Error::Truncated);
        }
        let s = &self.buf[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    fn read_uint_base128(&mut self) -> Result<u32, Woff2Error> {
        let mut accum = 0u32;
        for i in 0..5 {
            let b = self.read_u8()?;
            if i == 0 && b == 0x80 {
                return Err(Woff2Error::InvalidVarInt);
            }
            if (accum & 0xfe00_0000) != 0 {
                return Err(Woff2Error::InvalidVarInt);
            }
            accum = (accum << 7) | u32::from(b & 0x7f);
            if (b & 0x80) == 0 {
                return Ok(accum);
            }
        }
        Err(Woff2Error::InvalidVarInt)
    }

    fn read_255_ushort(&mut self) -> Result<u16, Woff2Error> {
        let code = self.read_u8()?;
        match code {
            253 => self.read_u16(),
            255 => Ok(253u16 + u16::from(self.read_u8()?)),
            254 => Ok(506u16 + u16::from(self.read_u8()?)),
            c => Ok(u16::from(c)),
        }
    }
}

fn write_uint_base128(out: &mut Vec<u8>, mut val: u32) {
    let mut chunks = [0u8; 5];
    let mut n = 0usize;
    loop {
        chunks[n] = (val & 0x7f) as u8;
        val >>= 7;
        n += 1;
        if val == 0 {
            break;
        }
    }
    for i in (0..n).rev() {
        let mut b = chunks[i];
        if i > 0 {
            b |= 0x80;
        }
        out.push(b);
    }
}

fn write_255_ushort(out: &mut Vec<u8>, val: u16) {
    if val < 253 {
        out.push(val as u8);
    } else if val < 506 {
        out.push(255);
        out.push((val - 253) as u8);
    } else if val < 762 {
        out.push(254);
        out.push((val - 506) as u8);
    } else {
        out.push(253);
        out.extend_from_slice(&val.to_be_bytes());
    }
}

#[derive(Clone)]
struct Woff2TableDirEntry {
    tag: u32,
    xform_version: u8,
    is_transformed: bool,
    orig_length: usize,
    xform_length: usize,
}

fn parse_woff2_header_and_dir(
    data: &[u8],
) -> Result<(u32, u32, Vec<Woff2TableDirEntry>, &[u8]), Woff2Error> {
    if data.len() < 48 {
        return Err(Woff2Error::Truncated);
    }
    let mut rd = Reader::new(data);
    let sig = rd.read_u32()?;
    if sig != WOFF2_SIGNATURE {
        return Err(Woff2Error::InvalidHeader);
    }
    let flavor = rd.read_u32()?;
    let total_length = rd.read_u32()? as usize;
    let num_tables = rd.read_u16()? as usize;
    let reserved = rd.read_u16()?;
    let total_sfnt_size = rd.read_u32()?;
    let total_compressed_size = rd.read_u32()? as usize;
    let _major = rd.read_u16()?;
    let _minor = rd.read_u16()?;
    let _meta_off = rd.read_u32()?;
    let _meta_len = rd.read_u32()?;
    let _meta_orig = rd.read_u32()?;
    let _priv_off = rd.read_u32()?;
    let _priv_len = rd.read_u32()?;

    if reserved != 0 || num_tables == 0 || total_length > data.len() || flavor == TAG_TTCF {
        return Err(Woff2Error::InvalidHeader);
    }

    let mut entries = Vec::with_capacity(num_tables);
    for _ in 0..num_tables {
        let flags = rd.read_u8()?;
        let known_idx = (flags & 0x3f) as usize;
        let xform_version = (flags >> 6) & 3;
        let tag = if known_idx < 63 {
            u32::from_be_bytes(KNOWN_TAGS[known_idx])
        } else {
            rd.read_u32()?
        };
        let orig_length = rd.read_uint_base128()? as usize;
        let is_transformed = if tag == TAG_GLYF || tag == TAG_LOCA {
            if xform_version != 0 && xform_version != 3 {
                return Err(Woff2Error::InvalidDirectory);
            }
            xform_version == 0
        } else if tag == TAG_HMTX {
            if xform_version > 1 {
                return Err(Woff2Error::InvalidDirectory);
            }
            xform_version == 1
        } else {
            if xform_version != 0 {
                return Err(Woff2Error::InvalidDirectory);
            }
            false
        };

        let xform_length = if is_transformed {
            rd.read_uint_base128()? as usize
        } else {
            orig_length
        };
        if tag == TAG_LOCA && is_transformed && xform_length != 0 {
            return Err(Woff2Error::InvalidLocaTransform);
        }
        entries.push(Woff2TableDirEntry {
            tag,
            xform_version,
            is_transformed,
            orig_length,
            xform_length,
        });
    }

    let comp_slice = rd.read_slice(total_compressed_size)?;
    if rd.pos > total_length {
        return Err(Woff2Error::InvalidHeader);
    }
    Ok((flavor, total_sfnt_size, entries, comp_slice))
}

pub fn compute_woff2_final_size(data: &[u8]) -> Result<usize, Woff2Error> {
    let (_flavor, total_sfnt_size, entries, _comp) = parse_woff2_header_and_dir(data)?;
    let mut calc = 12usize + entries.len() * 16;
    for e in &entries {
        calc = calc.saturating_add((e.orig_length + 3) & !3);
    }
    Ok((total_sfnt_size as usize).max(calc))
}

/// W3C WOFF 2.0 §5.2 variable-length `(dx, dy)` triplet decoder (`flag & 0x7f` in `0..=127`).
fn decode_triplet_point(flag: u8, glyph_rd: &mut Reader<'_>) -> Result<(i32, i32, bool), Woff2Error> {
    let on_curve = (flag & 0x80) == 0;
    let idx = flag & 0x7f;
    let apply_sign = |mag: i32, pos_bit: u8| -> i32 {
        if pos_bit != 0 {
            mag
        } else {
            -mag
        }
    };

    let (dx, dy) = if idx < 10 {
        let b0 = i32::from(glyph_rd.read_u8()?);
        let mag = (((idx as i32) & !1) << 7) + b0;
        (0, apply_sign(mag, idx & 1))
    } else if idx < 20 {
        let sub = idx - 10;
        let b0 = i32::from(glyph_rd.read_u8()?);
        let mag = (((sub as i32) & !1) << 7) + b0;
        (apply_sign(mag, sub & 1), 0)
    } else if idx < 84 {
        let sub = idx - 20;
        let b0 = glyph_rd.read_u8()?;
        let bx = i32::from((sub >> 4) & 3) * 16 + 1 + i32::from(b0 >> 4);
        let by = i32::from((sub >> 2) & 3) * 16 + 1 + i32::from(b0 & 0x0f);
        (apply_sign(bx, sub & 1), apply_sign(by, (sub >> 1) & 1))
    } else if idx < 120 {
        let sub = idx - 84;
        let b0 = i32::from(glyph_rd.read_u8()?);
        let b1 = i32::from(glyph_rd.read_u8()?);
        let bx = (i32::from(sub / 12) << 8) + 1 + b0;
        let by = (i32::from((sub / 4) % 3) << 8) + 1 + b1;
        (apply_sign(bx, sub & 1), apply_sign(by, (sub >> 1) & 1))
    } else if idx < 124 {
        let sub = idx - 120;
        let b0 = i32::from(glyph_rd.read_u8()?);
        let b1 = i32::from(glyph_rd.read_u8()?);
        let b2 = i32::from(glyph_rd.read_u8()?);
        let bx = (b0 << 4) | (b1 >> 4);
        let by = ((b1 & 0x0f) << 8) | b2;
        (apply_sign(bx, sub & 1), apply_sign(by, (sub >> 1) & 1))
    } else {
        let sub = idx - 124;
        let b0 = i32::from(glyph_rd.read_u8()?);
        let b1 = i32::from(glyph_rd.read_u8()?);
        let b2 = i32::from(glyph_rd.read_u8()?);
        let b3 = i32::from(glyph_rd.read_u8()?);
        let bx = (b0 << 8) | b1;
        let by = (b2 << 8) | b3;
        (apply_sign(bx, sub & 1), apply_sign(by, (sub >> 1) & 1))
    };
    Ok((dx, dy, on_curve))
}

fn encode_triplet_point(dx: i16, dy: i16, on_curve: bool, flags_out: &mut Vec<u8>, coords_out: &mut Vec<u8>) {
    let off_bit = if on_curve { 0u8 } else { 0x80u8 };
    let sign_bits = (u8::from(dx >= 0)) | (u8::from(dy >= 0) << 1);
    let ax = i32::from(dx).abs();
    let ay = i32::from(dy).abs();

    if dx == 0 && ay < 1280 {
        let band = (ay >> 8) as u8;
        let idx = (band << 1) | u8::from(dy >= 0);
        flags_out.push(off_bit | idx);
        coords_out.push((ay & 0xff) as u8);
    } else if dy == 0 && ax < 1280 {
        let band = (ax >> 8) as u8;
        let idx = 10 + ((band << 1) | u8::from(dx >= 0));
        flags_out.push(off_bit | idx);
        coords_out.push((ax & 0xff) as u8);
    } else if (1..=64).contains(&ax) && (1..=64).contains(&ay) {
        let bx = ((ax - 1) >> 4) as u8;
        let by = ((ay - 1) >> 4) as u8;
        let idx = 20 + (bx << 4) + (by << 2) + sign_bits;
        let packed = ((((ax - 1) & 0x0f) as u8) << 4) | (((ay - 1) & 0x0f) as u8);
        flags_out.push(off_bit | idx);
        coords_out.push(packed);
    } else if (1..=768).contains(&ax) && (1..=768).contains(&ay) {
        let bx = ((ax - 1) >> 8) as u8;
        let by = ((ay - 1) >> 8) as u8;
        let idx = 84 + bx * 12 + by * 4 + sign_bits;
        flags_out.push(off_bit | idx);
        coords_out.push(((ax - 1) & 0xff) as u8);
        coords_out.push(((ay - 1) & 0xff) as u8);
    } else if ax < 4096 && ay < 4096 {
        let idx = 120 + sign_bits;
        flags_out.push(off_bit | idx);
        coords_out.push((ax >> 4) as u8);
        coords_out.push((((ax & 0x0f) << 4) | (ay >> 8)) as u8);
        coords_out.push((ay & 0xff) as u8);
    } else {
        let idx = 124 + sign_bits;
        flags_out.push(off_bit | idx);
        coords_out.extend_from_slice(&(ax as u16).to_be_bytes());
        coords_out.extend_from_slice(&(ay as u16).to_be_bytes());
    }
}

struct ReconstructedGlyf {
    glyf_bytes: Vec<u8>,
    loca_bytes: Vec<u8>,
    index_format: u16,
    x_mins: Vec<i16>,
}

fn reconstruct_glyf_and_loca(
    xform_glyf: &[u8],
    expected_loca_len: usize,
) -> Result<ReconstructedGlyf, Woff2Error> {
    let mut hdr = Reader::new(xform_glyf);
    let reserved = hdr.read_u16()?;
    let option_flags = hdr.read_u16()?;
    if reserved != 0 || (option_flags & !1) != 0 {
        return Err(Woff2Error::InvalidGlyfTransform);
    }
    let num_glyphs = hdr.read_u16()? as usize;
    let index_format = hdr.read_u16()?;
    if index_format > 1 {
        return Err(Woff2Error::InvalidLocaTransform);
    }
    let want_loca_len = (num_glyphs + 1) * if index_format == 0 { 2 } else { 4 };
    if expected_loca_len != want_loca_len {
        return Err(Woff2Error::InvalidLocaTransform);
    }

    let n_contour_sz = hdr.read_u32()? as usize;
    let n_points_sz = hdr.read_u32()? as usize;
    let flag_sz = hdr.read_u32()? as usize;
    let glyph_sz = hdr.read_u32()? as usize;
    let composite_sz = hdr.read_u32()? as usize;
    let bbox_sz = hdr.read_u32()? as usize;
    let instr_sz = hdr.read_u32()? as usize;

    let mut n_contour_rd = Reader::new(hdr.read_slice(n_contour_sz)?);
    let mut n_points_rd = Reader::new(hdr.read_slice(n_points_sz)?);
    let mut flag_rd = Reader::new(hdr.read_slice(flag_sz)?);
    let mut glyph_rd = Reader::new(hdr.read_slice(glyph_sz)?);
    let mut comp_rd = Reader::new(hdr.read_slice(composite_sz)?);
    let bbox_total = hdr.read_slice(bbox_sz)?;
    let mut instr_rd = Reader::new(hdr.read_slice(instr_sz)?);

    let bitmap_bytes = 4 * ((num_glyphs + 31) / 32);
    if bbox_total.len() < bitmap_bytes {
        return Err(Woff2Error::InvalidGlyfTransform);
    }
    let bbox_bitmap = &bbox_total[..bitmap_bytes];
    let mut bbox_rd = Reader::new(&bbox_total[bitmap_bytes..]);

    let overlap_bitmap = if (option_flags & 1) != 0 {
        let ob_len = (num_glyphs + 7) / 8;
        Some(hdr.read_slice(ob_len)?)
    } else {
        None
    };

    let has_bit = |bm: &[u8], g: usize| -> bool {
        ((bm[g >> 3] >> (7 - (g & 7))) & 1) != 0
    };

    let mut glyf_bytes = Vec::new();
    let mut offsets = Vec::with_capacity(num_glyphs + 1);
    let mut x_mins = Vec::with_capacity(num_glyphs);

    for gid in 0..num_glyphs {
        offsets.push(glyf_bytes.len());
        let n_contours = n_contour_rd.read_i16()?;
        let has_bbox = has_bit(bbox_bitmap, gid);

        if n_contours == 0 {
            if has_bbox {
                return Err(Woff2Error::InvalidGlyfTransform);
            }
            x_mins.push(0);
            continue;
        }

        if n_contours < -1 {
            return Err(Woff2Error::InvalidGlyfTransform);
        }

        if n_contours == -1 {
            if !has_bbox {
                return Err(Woff2Error::InvalidGlyfTransform);
            }
            let x_min = bbox_rd.read_i16()?;
            let y_min = bbox_rd.read_i16()?;
            let x_max = bbox_rd.read_i16()?;
            let y_max = bbox_rd.read_i16()?;
            x_mins.push(x_min);

            glyf_bytes.extend_from_slice(&(-1i16).to_be_bytes());
            glyf_bytes.extend_from_slice(&x_min.to_be_bytes());
            glyf_bytes.extend_from_slice(&y_min.to_be_bytes());
            glyf_bytes.extend_from_slice(&x_max.to_be_bytes());
            glyf_bytes.extend_from_slice(&y_max.to_be_bytes());

            let mut have_instr = false;
            loop {
                let comp_flags = comp_rd.read_u16()?;
                if (comp_flags & 0x0100) != 0 {
                    have_instr = true;
                }
                let mut arg_bytes = 2usize; // component glyphIndex (u16)
                arg_bytes += if (comp_flags & 0x0001) != 0 { 4 } else { 2 };
                if (comp_flags & 0x0008) != 0 {
                    arg_bytes += 2;
                } else if (comp_flags & 0x0040) != 0 {
                    arg_bytes += 4;
                } else if (comp_flags & 0x0080) != 0 {
                    arg_bytes += 8;
                }
                let comp_body = comp_rd.read_slice(arg_bytes)?;
                glyf_bytes.extend_from_slice(&comp_flags.to_be_bytes());
                glyf_bytes.extend_from_slice(comp_body);
                if (comp_flags & 0x0020) == 0 {
                    break;
                }
            }
            if have_instr {
                let ilen = glyph_rd.read_255_ushort()? as usize;
                let ibytes = instr_rd.read_slice(ilen)?;
                glyf_bytes.extend_from_slice(&(ilen as u16).to_be_bytes());
                glyf_bytes.extend_from_slice(ibytes);
            }
        } else {
            let nc = n_contours as usize;
            let mut end_pts = Vec::with_capacity(nc);
            let mut total_pts = 0usize;
            for _ in 0..nc {
                let cnt = n_points_rd.read_255_ushort()? as usize;
                if cnt == 0 {
                    return Err(Woff2Error::InvalidGlyfTransform);
                }
                total_pts = total_pts.checked_add(cnt).ok_or(Woff2Error::InvalidGlyfTransform)?;
                if total_pts > u16::MAX as usize + 1 {
                    return Err(Woff2Error::InvalidGlyfTransform);
                }
                end_pts.push((total_pts - 1) as u16);
            }

            let raw_flags = flag_rd.read_slice(total_pts)?;
            let mut dxs = Vec::with_capacity(total_pts);
            let mut dys = Vec::with_capacity(total_pts);
            let mut on_curves = Vec::with_capacity(total_pts);

            let mut cur_x: i32 = 0;
            let mut cur_y: i32 = 0;
            let mut min_x = i32::MAX;
            let mut min_y = i32::MAX;
            let mut max_x = i32::MIN;
            let mut max_y = i32::MIN;

            for &rf in raw_flags {
                let (dx, dy, on_c) = decode_triplet_point(rf, &mut glyph_rd)?;
                cur_x += dx;
                cur_y += dy;
                min_x = min_x.min(cur_x);
                min_y = min_y.min(cur_y);
                max_x = max_x.max(cur_x);
                max_y = max_y.max(cur_y);
                dxs.push(dx.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
                dys.push(dy.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
                on_curves.push(on_c);
            }

            let ilen = glyph_rd.read_255_ushort()? as usize;
            let ibytes = instr_rd.read_slice(ilen)?;

            let (x_min, y_min, x_max, y_max) = if has_bbox {
                (
                    bbox_rd.read_i16()?,
                    bbox_rd.read_i16()?,
                    bbox_rd.read_i16()?,
                    bbox_rd.read_i16()?,
                )
            } else if total_pts == 0 {
                (0, 0, 0, 0)
            } else {
                (
                    min_x.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                    min_y.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                    max_x.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                    max_y.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                )
            };
            x_mins.push(x_min);

            glyf_bytes.extend_from_slice(&n_contours.to_be_bytes());
            glyf_bytes.extend_from_slice(&x_min.to_be_bytes());
            glyf_bytes.extend_from_slice(&y_min.to_be_bytes());
            glyf_bytes.extend_from_slice(&x_max.to_be_bytes());
            glyf_bytes.extend_from_slice(&y_max.to_be_bytes());
            for ep in end_pts {
                glyf_bytes.extend_from_slice(&ep.to_be_bytes());
            }
            glyf_bytes.extend_from_slice(&(ilen as u16).to_be_bytes());
            glyf_bytes.extend_from_slice(ibytes);

            let overlap_first = overlap_bitmap.map_or(false, |ob| has_bit(ob, gid));
            let mut tt_flags = Vec::with_capacity(total_pts);
            let mut x_stream = Vec::new();
            let mut y_stream = Vec::new();

            for i in 0..total_pts {
                let mut f = if on_curves[i] { 0x01u8 } else { 0x00u8 };
                if i == 0 && overlap_first {
                    f |= 0x40;
                }
                let dx = dxs[i];
                if dx == 0 {
                    f |= 0x10;
                } else if (-255..=255).contains(&dx) {
                    f |= 0x02;
                    if dx > 0 {
                        f |= 0x10;
                    }
                    x_stream.push(dx.unsigned_abs() as u8);
                } else {
                    x_stream.extend_from_slice(&dx.to_be_bytes());
                }

                let dy = dys[i];
                if dy == 0 {
                    f |= 0x20;
                } else if (-255..=255).contains(&dy) {
                    f |= 0x04;
                    if dy > 0 {
                        f |= 0x20;
                    }
                    y_stream.push(dy.unsigned_abs() as u8);
                } else {
                    y_stream.extend_from_slice(&dy.to_be_bytes());
                }
                tt_flags.push(f);
            }

            glyf_bytes.extend_from_slice(&tt_flags);
            glyf_bytes.extend_from_slice(&x_stream);
            glyf_bytes.extend_from_slice(&y_stream);
        }

        // Pad each glyph record to an even (or 4-byte) boundary so short `loca` (`offset / 2`) is exact.
        let align = if index_format == 0 { 2 } else { 4 };
        while (glyf_bytes.len() % align) != 0 {
            glyf_bytes.push(0);
        }
    }

    offsets.push(glyf_bytes.len());
    let mut loca_bytes = Vec::with_capacity(want_loca_len);
    if index_format == 0 {
        for off in offsets {
            if (off & 1) != 0 || (off / 2) > u16::MAX as usize {
                return Err(Woff2Error::InvalidLocaTransform);
            }
            loca_bytes.extend_from_slice(&((off / 2) as u16).to_be_bytes());
        }
    } else {
        for off in offsets {
            loca_bytes.extend_from_slice(&(off as u32).to_be_bytes());
        }
    }

    Ok(ReconstructedGlyf {
        glyf_bytes,
        loca_bytes,
        index_format,
        x_mins,
    })
}

fn reconstruct_hmtx(
    xform_hmtx: &[u8],
    num_h_metrics: usize,
    num_glyphs: usize,
    x_mins: &[i16],
) -> Result<Vec<u8>, Woff2Error> {
    if num_h_metrics == 0 || num_h_metrics > num_glyphs || x_mins.len() < num_glyphs {
        return Err(Woff2Error::InvalidHmtxTransform);
    }
    let mut rd = Reader::new(xform_hmtx);
    let flags = rd.read_u8()?;
    if (flags & !3) != 0 || (flags & 3) == 0 {
        return Err(Woff2Error::InvalidHmtxTransform);
    }
    let omit_prop_lsb = (flags & 1) != 0;
    let omit_mono_lsb = (flags & 2) != 0;

    let mut advances = Vec::with_capacity(num_h_metrics);
    for _ in 0..num_h_metrics {
        advances.push(rd.read_u16()?);
    }
    let mut prop_lsbs = Vec::with_capacity(num_h_metrics);
    if omit_prop_lsb {
        for g in 0..num_h_metrics {
            prop_lsbs.push(x_mins[g]);
        }
    } else {
        for _ in 0..num_h_metrics {
            prop_lsbs.push(rd.read_i16()?);
        }
    }

    let mono_count = num_glyphs - num_h_metrics;
    let mut mono_lsbs = Vec::with_capacity(mono_count);
    if omit_mono_lsb {
        for g in num_h_metrics..num_glyphs {
            mono_lsbs.push(x_mins[g]);
        }
    } else {
        for _ in 0..mono_count {
            mono_lsbs.push(rd.read_i16()?);
        }
    }
    if rd.rem() != 0 {
        return Err(Woff2Error::InvalidHmtxTransform);
    }

    let mut out = Vec::with_capacity(num_h_metrics * 4 + mono_count * 2);
    for i in 0..num_h_metrics {
        out.extend_from_slice(&advances[i].to_be_bytes());
        out.extend_from_slice(&prop_lsbs[i].to_be_bytes());
    }
    for lsb in mono_lsbs {
        out.extend_from_slice(&lsb.to_be_bytes());
    }
    Ok(out)
}

fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let mut i = 0usize;
    while i < data.len() {
        let mut word = [0u8; 4];
        let rem = (data.len() - i).min(4);
        word[..rem].copy_from_slice(&data[i..i + rem]);
        sum = sum.wrapping_add(u32::from_be_bytes(word));
        i += 4;
    }
    sum
}

fn assemble_sfnt(flavor: u32, mut tables: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|t| t.0);
    let num_tables = tables.len() as u16;
    let mut max_pow2 = 1u16;
    let mut entry_selector = 0u16;
    while max_pow2.saturating_mul(2) <= num_tables {
        max_pow2 *= 2;
        entry_selector += 1;
    }
    let search_range = max_pow2 * 16;
    let range_shift = num_tables * 16 - search_range;

    for (tag, body) in &mut tables {
        if *tag == TAG_HEAD && body.len() >= 12 {
            body[8..12].copy_from_slice(&0u32.to_be_bytes());
        }
    }

    let dir_end = 12 + (tables.len() * 16);
    let mut out = Vec::new();
    out.extend_from_slice(&flavor.to_be_bytes());
    out.extend_from_slice(&num_tables.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());
    out.resize(dir_end, 0);

    let mut head_offset: Option<usize> = None;
    for (idx, (tag, body)) in tables.iter().enumerate() {
        let offset = out.len();
        if *tag == TAG_HEAD {
            head_offset = Some(offset);
        }
        let csum = sfnt_checksum(body);
        let len = body.len() as u32;
        out.extend_from_slice(body);
        while (out.len() & 3) != 0 {
            out.push(0);
        }
        let rec_off = 12 + idx * 16;
        out[rec_off..rec_off + 4].copy_from_slice(&tag.to_be_bytes());
        out[rec_off + 4..rec_off + 8].copy_from_slice(&csum.to_be_bytes());
        out[rec_off + 8..rec_off + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        out[rec_off + 12..rec_off + 16].copy_from_slice(&len.to_be_bytes());
    }

    if let Some(hoff) = head_offset {
        if hoff + 12 <= out.len() {
            let total_sum = sfnt_checksum(&out);
            let adj = 0xB1B0_AFBAu32.wrapping_sub(total_sum);
            out[hoff + 8..hoff + 12].copy_from_slice(&adj.to_be_bytes());
        }
    }
    out
}

pub fn decode_woff2_to_ttf<F>(data: &[u8], mut brotli_decompress: F) -> Result<Vec<u8>, Woff2Error>
where
    F: FnMut(&[u8], usize) -> Result<Vec<u8>, Woff2Error>,
{
    let (flavor, _total_sfnt, entries, comp_slice) = parse_woff2_header_and_dir(data)?;
    let mut uncomp_expected = 0usize;
    for e in &entries {
        uncomp_expected = uncomp_expected
            .checked_add(e.xform_length)
            .ok_or(Woff2Error::InvalidDirectory)?;
    }
    let raw_stream = brotli_decompress(comp_slice, uncomp_expected)?;
    if raw_stream.len() != uncomp_expected {
        return Err(Woff2Error::BrotliFailed);
    }

    let mut pos = 0usize;
    let mut raw_slices = Vec::with_capacity(entries.len());
    for e in &entries {
        raw_slices.push(&raw_stream[pos..pos + e.xform_length]);
        pos += e.xform_length;
    }

    // Locate glyf/loca/head/hhea/maxp/hmtx indices.
    let mut glyf_idx = None;
    let mut loca_idx = None;
    let mut hmtx_idx = None;
    let mut hhea_bytes: Option<&[u8]> = None;
    let mut maxp_bytes: Option<&[u8]> = None;

    for (i, e) in entries.iter().enumerate() {
        match e.tag {
            TAG_GLYF => glyf_idx = Some(i),
            TAG_LOCA => loca_idx = Some(i),
            TAG_HMTX => hmtx_idx = Some(i),
            TAG_HHEA => hhea_bytes = Some(raw_slices[i]),
            TAG_MAXP => maxp_bytes = Some(raw_slices[i]),
            _ => {}
        }
        let _ = e.xform_version;
    }

    let mut recon_glyf: Option<ReconstructedGlyf> = None;
    if let Some(gi) = glyf_idx {
        if entries[gi].is_transformed {
            let li = loca_idx.ok_or(Woff2Error::InvalidLocaTransform)?;
            if li <= gi || !entries[li].is_transformed {
                return Err(Woff2Error::InvalidLocaTransform);
            }
            recon_glyf = Some(reconstruct_glyf_and_loca(
                raw_slices[gi],
                entries[li].orig_length,
            )?);
        } else if let Some(li) = loca_idx {
            if entries[li].is_transformed {
                return Err(Woff2Error::InvalidLocaTransform);
            }
        }
    }

    let mut tables_out: Vec<(u32, Vec<u8>)> = Vec::with_capacity(entries.len());
    for (i, e) in entries.iter().enumerate() {
        if e.tag == TAG_GLYF && e.is_transformed {
            let rg = recon_glyf.as_ref().ok_or(Woff2Error::InvalidGlyfTransform)?;
            tables_out.push((TAG_GLYF, rg.glyf_bytes.clone()));
        } else if e.tag == TAG_LOCA && e.is_transformed {
            let rg = recon_glyf.as_ref().ok_or(Woff2Error::InvalidLocaTransform)?;
            tables_out.push((TAG_LOCA, rg.loca_bytes.clone()));
        } else if e.tag == TAG_HEAD {
            let mut hb = raw_slices[i].to_vec();
            if let Some(ref rg) = recon_glyf {
                if hb.len() >= 52 {
                    hb[50..52].copy_from_slice(&(rg.index_format as i16).to_be_bytes());
                }
            }
            tables_out.push((TAG_HEAD, hb));
        } else if e.tag == TAG_HMTX && e.is_transformed {
            let hhea = hhea_bytes.ok_or(Woff2Error::InvalidHmtxTransform)?;
            let maxp = maxp_bytes.ok_or(Woff2Error::InvalidHmtxTransform)?;
            if hhea.len() < 36 || maxp.len() < 6 {
                return Err(Woff2Error::InvalidHmtxTransform);
            }
            let num_h_metrics = u16::from_be_bytes([hhea[34], hhea[35]]) as usize;
            let num_glyphs = u16::from_be_bytes([maxp[4], maxp[5]]) as usize;
            let x_mins: Vec<i16> = if let Some(ref rg) = recon_glyf {
                rg.x_mins.clone()
            } else {
                return Err(Woff2Error::InvalidHmtxTransform);
            };
            let _ = hmtx_idx;
            let hm = reconstruct_hmtx(raw_slices[i], num_h_metrics, num_glyphs, &x_mins)?;
            tables_out.push((TAG_HMTX, hm));
        } else {
            tables_out.push((e.tag, raw_slices[i].to_vec()));
        }
    }

    Ok(assemble_sfnt(flavor, tables_out))
}

// ============================================================================
// TTF -> WOFF2 Encoder (generating real transformed `glyf` + `loca` + `hmtx`)
// ============================================================================

fn known_tag_index(tag: u32) -> Option<u8> {
    let bytes = tag.to_be_bytes();
    KNOWN_TAGS
        .iter()
        .position(|k| *k == bytes)
        .map(|i| i as u8)
}

fn transform_ttf_glyf(
    glyf: &[u8],
    loca: &[u8],
    index_format: u16,
    num_glyphs: usize,
) -> Result<(Vec<u8>, Vec<i16>), Woff2Error> {
    let mut offsets = Vec::with_capacity(num_glyphs + 1);
    if index_format == 0 {
        if loca.len() < (num_glyphs + 1) * 2 {
            return Err(Woff2Error::InvalidSfnt);
        }
        for i in 0..=num_glyphs {
            let half = u16::from_be_bytes([loca[i * 2], loca[i * 2 + 1]]) as usize;
            offsets.push(half * 2);
        }
    } else {
        if loca.len() < (num_glyphs + 1) * 4 {
            return Err(Woff2Error::InvalidSfnt);
        }
        for i in 0..=num_glyphs {
            let off = u32::from_be_bytes([
                loca[i * 4],
                loca[i * 4 + 1],
                loca[i * 4 + 2],
                loca[i * 4 + 3],
            ]) as usize;
            offsets.push(off);
        }
    }

    let mut n_contour_stream = Vec::with_capacity(num_glyphs * 2);
    let mut n_points_stream = Vec::new();
    let mut flag_stream = Vec::new();
    let mut glyph_stream = Vec::new();
    let mut comp_stream = Vec::new();
    let bitmap_bytes = 4 * ((num_glyphs + 31) / 32);
    let mut bbox_bitmap = vec![0u8; bitmap_bytes];
    let mut bbox_values = Vec::new();
    let mut instr_stream = Vec::new();
    let mut x_mins = Vec::with_capacity(num_glyphs);

    let mut set_bbox_bit = |g: usize| {
        bbox_bitmap[g >> 3] |= 1u8 << (7 - (g & 7));
    };

    for gid in 0..num_glyphs {
        let start = offsets[gid];
        let end = offsets[gid + 1];
        if start > end || end > glyf.len() {
            return Err(Woff2Error::InvalidSfnt);
        }
        if start == end {
            n_contour_stream.extend_from_slice(&0i16.to_be_bytes());
            x_mins.push(0);
            continue;
        }
        let rec = &glyf[start..end];
        if rec.len() < 10 {
            return Err(Woff2Error::InvalidSfnt);
        }
        let mut rd = Reader::new(rec);
        let n_contours = rd.read_i16()?;
        let x_min = rd.read_i16()?;
        let y_min = rd.read_i16()?;
        let x_max = rd.read_i16()?;
        let y_max = rd.read_i16()?;
        x_mins.push(x_min);

        if n_contours == 0 {
            n_contour_stream.extend_from_slice(&0i16.to_be_bytes());
            continue;
        }

        n_contour_stream.extend_from_slice(&n_contours.to_be_bytes());
        if n_contours < 0 {
            set_bbox_bit(gid);
            bbox_values.extend_from_slice(&x_min.to_be_bytes());
            bbox_values.extend_from_slice(&y_min.to_be_bytes());
            bbox_values.extend_from_slice(&x_max.to_be_bytes());
            bbox_values.extend_from_slice(&y_max.to_be_bytes());

            let mut have_instr = false;
            loop {
                let cflags = rd.read_u16()?;
                if (cflags & 0x0100) != 0 {
                    have_instr = true;
                }
                let mut arg_bytes = 2usize + if (cflags & 0x0001) != 0 { 4 } else { 2 };
                if (cflags & 0x0008) != 0 {
                    arg_bytes += 2;
                } else if (cflags & 0x0040) != 0 {
                    arg_bytes += 4;
                } else if (cflags & 0x0080) != 0 {
                    arg_bytes += 8;
                }
                let body = rd.read_slice(arg_bytes)?;
                comp_stream.extend_from_slice(&cflags.to_be_bytes());
                comp_stream.extend_from_slice(body);
                if (cflags & 0x0020) == 0 {
                    break;
                }
            }
            if have_instr {
                let ilen = rd.read_u16()?;
                let ibytes = rd.read_slice(ilen as usize)?;
                write_255_ushort(&mut glyph_stream, ilen);
                instr_stream.extend_from_slice(ibytes);
            }
        } else {
            let nc = n_contours as usize;
            let mut end_pts = Vec::with_capacity(nc);
            for _ in 0..nc {
                end_pts.push(rd.read_u16()?);
            }
            let mut prev_end: i32 = -1;
            for &ep in &end_pts {
                if i32::from(ep) <= prev_end {
                    return Err(Woff2Error::InvalidSfnt);
                }
                let cnt = (i32::from(ep) - prev_end) as u16;
                write_255_ushort(&mut n_points_stream, cnt);
                prev_end = i32::from(ep);
            }
            let total_pts = (prev_end + 1) as usize;
            let ilen = rd.read_u16()?;
            let ibytes = rd.read_slice(ilen as usize)?;

            let mut tt_flags = Vec::with_capacity(total_pts);
            while tt_flags.len() < total_pts {
                let f = rd.read_u8()?;
                tt_flags.push(f);
                if (f & 0x08) != 0 {
                    let rep = rd.read_u8()? as usize;
                    for _ in 0..rep {
                        if tt_flags.len() < total_pts {
                            tt_flags.push(f);
                        }
                    }
                }
            }

            let mut dxs = Vec::with_capacity(total_pts);
            for &f in &tt_flags {
                let dx = if (f & 0x02) != 0 {
                    let mag = i16::from(rd.read_u8()?);
                    if (f & 0x10) != 0 { mag } else { -mag }
                } else if (f & 0x10) != 0 {
                    0
                } else {
                    rd.read_i16()?
                };
                dxs.push(dx);
            }

            let mut dys = Vec::with_capacity(total_pts);
            for &f in &tt_flags {
                let dy = if (f & 0x04) != 0 {
                    let mag = i16::from(rd.read_u8()?);
                    if (f & 0x20) != 0 { mag } else { -mag }
                } else if (f & 0x20) != 0 {
                    0
                } else {
                    rd.read_i16()?
                };
                dys.push(dy);
            }

            let mut cx: i32 = 0;
            let mut cy: i32 = 0;
            let mut calc_xmin = i32::MAX;
            let mut calc_ymin = i32::MAX;
            let mut calc_xmax = i32::MIN;
            let mut calc_ymax = i32::MIN;

            for i in 0..total_pts {
                let on_c = (tt_flags[i] & 0x01) != 0;
                encode_triplet_point(dxs[i], dys[i], on_c, &mut flag_stream, &mut glyph_stream);
                cx += i32::from(dxs[i]);
                cy += i32::from(dys[i]);
                calc_xmin = calc_xmin.min(cx);
                calc_ymin = calc_ymin.min(cy);
                calc_xmax = calc_xmax.max(cx);
                calc_ymax = calc_ymax.max(cy);
            }

            write_255_ushort(&mut glyph_stream, ilen);
            instr_stream.extend_from_slice(ibytes);

            if calc_xmin != i32::from(x_min)
                || calc_ymin != i32::from(y_min)
                || calc_xmax != i32::from(x_max)
                || calc_ymax != i32::from(y_max)
            {
                set_bbox_bit(gid);
                bbox_values.extend_from_slice(&x_min.to_be_bytes());
                bbox_values.extend_from_slice(&y_min.to_be_bytes());
                bbox_values.extend_from_slice(&x_max.to_be_bytes());
                bbox_values.extend_from_slice(&y_max.to_be_bytes());
            }
        }
    }

    let bbox_total_len = bbox_bitmap.len() + bbox_values.len();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes()); // reserved
    out.extend_from_slice(&0u16.to_be_bytes()); // optionFlags
    out.extend_from_slice(&(num_glyphs as u16).to_be_bytes());
    out.extend_from_slice(&index_format.to_be_bytes());
    out.extend_from_slice(&(n_contour_stream.len() as u32).to_be_bytes());
    out.extend_from_slice(&(n_points_stream.len() as u32).to_be_bytes());
    out.extend_from_slice(&(flag_stream.len() as u32).to_be_bytes());
    out.extend_from_slice(&(glyph_stream.len() as u32).to_be_bytes());
    out.extend_from_slice(&(comp_stream.len() as u32).to_be_bytes());
    out.extend_from_slice(&(bbox_total_len as u32).to_be_bytes());
    out.extend_from_slice(&(instr_stream.len() as u32).to_be_bytes());

    out.extend_from_slice(&n_contour_stream);
    out.extend_from_slice(&n_points_stream);
    out.extend_from_slice(&flag_stream);
    out.extend_from_slice(&glyph_stream);
    out.extend_from_slice(&comp_stream);
    out.extend_from_slice(&bbox_bitmap);
    out.extend_from_slice(&bbox_values);
    out.extend_from_slice(&instr_stream);

    Ok((out, x_mins))
}

pub fn encode_ttf_to_woff2<F>(ttf: &[u8], mut brotli_compress: F) -> Result<Vec<u8>, Woff2Error>
where
    F: FnMut(&[u8]) -> Result<Vec<u8>, Woff2Error>,
{
    if ttf.len() < 12 {
        return Err(Woff2Error::InvalidSfnt);
    }
    let mut rd = Reader::new(ttf);
    let flavor = rd.read_u32()?;
    let num_tables = rd.read_u16()? as usize;
    let _sr = rd.read_u16()?;
    let _es = rd.read_u16()?;
    let _rs = rd.read_u16()?;
    if num_tables == 0 || ttf.len() < 12 + num_tables * 16 {
        return Err(Woff2Error::InvalidSfnt);
    }

    let mut raw_tables: Vec<(u32, &[u8])> = Vec::with_capacity(num_tables);
    for _ in 0..num_tables {
        let tag = rd.read_u32()?;
        let _csum = rd.read_u32()?;
        let off = rd.read_u32()? as usize;
        let len = rd.read_u32()? as usize;
        if off.checked_add(len).map_or(true, |e| e > ttf.len()) {
            return Err(Woff2Error::InvalidSfnt);
        }
        if tag != TAG_DSIG {
            raw_tables.push((tag, &ttf[off..off + len]));
        }
    }

    let find_tbl = |want: u32| -> Option<&[u8]> {
        raw_tables.iter().find(|&&(t, _)| t == want).map(|&(_, b)| b)
    };

    let head = find_tbl(TAG_HEAD);
    let maxp = find_tbl(TAG_MAXP);
    let hhea = find_tbl(TAG_HHEA);
    let glyf = find_tbl(TAG_GLYF);
    let loca = find_tbl(TAG_LOCA);

    let mut glyf_xform: Option<Vec<u8>> = None;
    let mut loca_orig_len = 0usize;
    let mut x_mins: Option<Vec<i16>> = None;

    if let (Some(hd), Some(mp), Some(gl), Some(lc)) = (head, maxp, glyf, loca) {
        if hd.len() >= 52 && mp.len() >= 6 {
            let index_fmt = i16::from_be_bytes([hd[50], hd[51]]);
            let num_glyphs = u16::from_be_bytes([mp[4], mp[5]]) as usize;
            if (index_fmt == 0 || index_fmt == 1)
                && lc.len() >= (num_glyphs + 1) * if index_fmt == 0 { 2 } else { 4 }
            {
                let (gx, xm) = transform_ttf_glyf(gl, lc, index_fmt as u16, num_glyphs)?;
                loca_orig_len = (num_glyphs + 1) * if index_fmt == 0 { 2 } else { 4 };
                glyf_xform = Some(gx);
                x_mins = Some(xm);
            }
        }
    }

    // Order tables so `loca` immediately follows `glyf` as mandated by W3C WOFF 2.0 §4.1.
    let mut ordered: Vec<(u32, &[u8])> = Vec::with_capacity(raw_tables.len());
    for &(tag, bytes) in &raw_tables {
        if tag == TAG_GLYF || tag == TAG_LOCA {
            continue;
        }
        ordered.push((tag, bytes));
    }
    if let (Some(gl), Some(lc)) = (glyf, loca) {
        ordered.push((TAG_GLYF, gl));
        ordered.push((TAG_LOCA, lc));
    } else {
        for &(tag, bytes) in &raw_tables {
            if tag == TAG_GLYF || tag == TAG_LOCA {
                ordered.push((tag, bytes));
            }
        }
    }

    let mut dir_bytes = Vec::new();
    let mut uncomp_stream = Vec::new();

    for &(tag, orig_bytes) in &ordered {
        if tag == TAG_GLYF {
            if let Some(ref gx) = glyf_xform {
                let flags = known_tag_index(TAG_GLYF).unwrap_or(63); // xform_version = 0
                dir_bytes.push(flags);
                write_uint_base128(&mut dir_bytes, orig_bytes.len() as u32);
                write_uint_base128(&mut dir_bytes, gx.len() as u32);
                uncomp_stream.extend_from_slice(gx);
                continue;
            }
        }
        if tag == TAG_LOCA {
            if glyf_xform.is_some() {
                let flags = known_tag_index(TAG_LOCA).unwrap_or(63); // xform_version = 0
                dir_bytes.push(flags);
                write_uint_base128(&mut dir_bytes, loca_orig_len as u32);
                write_uint_base128(&mut dir_bytes, 0);
                continue;
            }
        }
        if tag == TAG_HMTX {
            if let (Some(hh), Some(ref xm)) = (hhea, &x_mins) {
                if hh.len() >= 36 {
                    let nhm = u16::from_be_bytes([hh[34], hh[35]]) as usize;
                    let ng = xm.len();
                    if nhm > 0 && nhm <= ng && orig_bytes.len() == nhm * 4 + (ng - nhm) * 2 {
                        let mut prop_match = true;
                        for g in 0..nhm {
                            let lsb = i16::from_be_bytes([
                                orig_bytes[g * 4 + 2],
                                orig_bytes[g * 4 + 3],
                            ]);
                            if lsb != xm[g] {
                                prop_match = false;
                                break;
                            }
                        }
                        let mut mono_match = true;
                        for g in nhm..ng {
                            let off = nhm * 4 + (g - nhm) * 2;
                            let lsb = i16::from_be_bytes([orig_bytes[off], orig_bytes[off + 1]]);
                            if lsb != xm[g] {
                                mono_match = false;
                                break;
                            }
                        }
                        if prop_match && mono_match {
                            let mut hx = Vec::with_capacity(1 + nhm * 2);
                            hx.push(0x03); // omit both proportional & mono LSB arrays
                            for g in 0..nhm {
                                hx.push(orig_bytes[g * 4]);
                                hx.push(orig_bytes[g * 4 + 1]);
                            }
                            let flags = known_tag_index(TAG_HMTX).unwrap_or(63) | (1 << 6);
                            dir_bytes.push(flags);
                            write_uint_base128(&mut dir_bytes, orig_bytes.len() as u32);
                            write_uint_base128(&mut dir_bytes, hx.len() as u32);
                            uncomp_stream.extend_from_slice(&hx);
                            continue;
                        }
                    }
                }
            }
        }

        // Null transform (`version 3` for `glyf`/`loca`, `version 0` for all other tags).
        let xver = if tag == TAG_GLYF || tag == TAG_LOCA { 3u8 } else { 0u8 };
        if let Some(kidx) = known_tag_index(tag) {
            dir_bytes.push(kidx | (xver << 6));
        } else {
            dir_bytes.push(63 | (xver << 6));
            dir_bytes.extend_from_slice(&tag.to_be_bytes());
        }
        write_uint_base128(&mut dir_bytes, orig_bytes.len() as u32);
        if tag == TAG_HEAD && orig_bytes.len() >= 18 {
            let mut hb = orig_bytes.to_vec();
            let old_flags = u16::from_be_bytes([hb[16], hb[17]]);
            hb[16..18].copy_from_slice(&(old_flags | (1 << 11)).to_be_bytes());
            uncomp_stream.extend_from_slice(&hb);
        } else {
            uncomp_stream.extend_from_slice(orig_bytes);
        }
    }

    let compressed = brotli_compress(&uncomp_stream)?;
    let mut total_sfnt = 12usize + ordered.len() * 16;
    for &(_, b) in &ordered {
        total_sfnt += (b.len() + 3) & !3;
    }

    let raw_len = 48 + dir_bytes.len() + compressed.len();
    let padded_len = (raw_len + 3) & !3;

    let mut woff2 = Vec::with_capacity(padded_len);
    woff2.extend_from_slice(&WOFF2_SIGNATURE.to_be_bytes());
    woff2.extend_from_slice(&flavor.to_be_bytes());
    woff2.extend_from_slice(&(padded_len as u32).to_be_bytes());
    woff2.extend_from_slice(&(ordered.len() as u16).to_be_bytes());
    woff2.extend_from_slice(&0u16.to_be_bytes()); // reserved = 0
    woff2.extend_from_slice(&(total_sfnt as u32).to_be_bytes());
    woff2.extend_from_slice(&(compressed.len() as u32).to_be_bytes());
    woff2.extend_from_slice(&1u16.to_be_bytes()); // majorVersion
    woff2.extend_from_slice(&0u16.to_be_bytes()); // minorVersion
    woff2.extend_from_slice(&[0u8; 20]); // metaOffset..privLength = 0
    woff2.extend_from_slice(&dir_bytes);
    woff2.extend_from_slice(&compressed);
    woff2.resize(padded_len, 0);
    Ok(woff2)
}
