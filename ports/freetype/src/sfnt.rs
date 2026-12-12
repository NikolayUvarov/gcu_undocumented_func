//! `#![forbid(unsafe_code)]` TrueType (`.ttf`), TrueType Collection (`.ttc`), and WOFF1 (`wOFF`) `sfnt` font parser
//! (`ports/freetype/`, 650-DEV-0011).
#![forbid(unsafe_code)]

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub const FT_ERR_OK: i32 = 0x00;
pub const FT_ERR_CANNOT_OPEN_RESOURCE: i32 = 0x01;
pub const FT_ERR_UNKNOWN_FILE_FORMAT: i32 = 0x02;
pub const FT_ERR_INVALID_FILE_FORMAT: i32 = 0x03;
pub const FT_ERR_INVALID_ARGUMENT: i32 = 0x06;
pub const FT_ERR_INVALID_GLYPH_INDEX: i32 = 0x10;
pub const FT_ERR_INVALID_OUTLINE: i32 = 0x14;
pub const FT_ERR_INVALID_COMPOSITE: i32 = 0x15;
pub const FT_ERR_INVALID_PIXEL_SIZE: i32 = 0x17;
pub const FT_ERR_INVALID_HANDLE: i32 = 0x20;
pub const FT_ERR_INVALID_LIBRARY_HANDLE: i32 = 0x21;
pub const FT_ERR_INVALID_FACE_HANDLE: i32 = 0x23;
pub const FT_ERR_INVALID_SLOT_HANDLE: i32 = 0x25;
pub const FT_ERR_OUT_OF_MEMORY: i32 = 0x40;
pub const FT_ERR_TABLE_MISSING: i32 = 0x8E;

const TAG_TTCF: u32 = 0x7474_6366; // 'ttcf'
const TAG_WOFF: u32 = 0x774F_4646; // 'wOFF'
const TAG_TRUE: u32 = 0x7472_7565; // 'true'
const TAG_OTTO: u32 = 0x4F54_544F; // 'OTTO'

const TAG_HEAD: u32 = 0x6865_6164; // 'head'
const TAG_HHEA: u32 = 0x6868_6561; // 'hhea'
const TAG_HMTX: u32 = 0x686D_7478; // 'hmtx'
const TAG_MAXP: u32 = 0x6D61_7870; // 'maxp'
const TAG_LOCA: u32 = 0x6C6F_6361; // 'loca'
const TAG_GLYF: u32 = 0x676C_7966; // 'glyf'
const TAG_CMAP: u32 = 0x636D_6170; // 'cmap'
const TAG_KERN: u32 = 0x6B65_726E; // 'kern'
const TAG_NAME: u32 = 0x6E61_6D65; // 'name'
const TAG_OS2: u32 = 0x4F53_2F32;  // 'OS/2'
const TAG_POST: u32 = 0x706F_7374; // 'post'

const MAX_WOFF_TABLE_BYTES: usize = 32 << 20;
const MAX_COMPOUND_DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutlinePoint {
    pub x: i32,
    pub y: i32,
    pub on_curve: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RawGlyph {
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
    pub points: Vec<OutlinePoint>,
    /// Inclusive end-point index of each contour (matching `FT_Outline::contours`).
    pub contour_ends: Vec<u16>,
    pub advance_width: u16,
    pub lsb: i16,
}

#[derive(Clone, Copy, Debug)]
pub struct CharmapInfo {
    pub platform_id: u16,
    pub encoding_id: u16,
    pub is_unicode: bool,
}

pub struct ParsedFont {
    pub num_faces: usize,
    pub face_index: usize,
    pub units_per_em: u16,
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub max_advance_width: u16,
    pub underline_position: i16,
    pub underline_thickness: i16,
    pub is_fixed_pitch: bool,
    pub is_italic: bool,
    pub is_bold: bool,
    pub num_glyphs: u16,
    pub family_name: String,
    pub style_name: String,
    pub charmaps: Vec<CharmapInfo>,
    pub unicode_map: BTreeMap<u32, u16>,
    pub kern_pairs: BTreeMap<(u16, u16), i16>,

    tables: BTreeMap<u32, Vec<u8>>,
    index_to_loc_long: bool,
    num_hmetrics: u16,
}

#[inline]
fn rd_u16(b: &[u8], off: usize) -> Result<u16, i32> {
    if off + 2 > b.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    Ok(u16::from_be_bytes([b[off], b[off + 1]]))
}

#[inline]
fn rd_i16(b: &[u8], off: usize) -> Result<i16, i32> {
    rd_u16(b, off).map(|v| v as i16)
}

#[inline]
fn rd_u32(b: &[u8], off: usize) -> Result<u32, i32> {
    if off + 4 > b.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    Ok(u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]))
}

impl ParsedFont {
    pub fn parse(data: &[u8], requested_face: isize) -> Result<Self, i32> {
        if data.len() < 12 {
            return Err(FT_ERR_UNKNOWN_FILE_FORMAT);
        }
        let sig = rd_u32(data, 0)?;

        let (num_faces, face_idx, tables) = if sig == TAG_WOFF {
            if requested_face > 0 {
                return Err(FT_ERR_INVALID_ARGUMENT);
            }
            let tbls = parse_woff1_tables(data)?;
            (1usize, 0usize, tbls)
        } else if sig == TAG_TTCF {
            let _ver = rd_u32(data, 4)?;
            let count = rd_u32(data, 8)? as usize;
            if count == 0 || 12 + count * 4 > data.len() {
                return Err(FT_ERR_INVALID_FILE_FORMAT);
            }
            if requested_face < 0 {
                // `face_index < 0` queries `num_faces` in FreeType; still parse face 0 so metadata is valid.
                let dir_off = rd_u32(data, 12)? as usize;
                let tbls = parse_sfnt_dir(data, dir_off)?;
                (count, 0, tbls)
            } else {
                let idx = requested_face as usize;
                if idx >= count {
                    return Err(FT_ERR_INVALID_ARGUMENT);
                }
                let dir_off = rd_u32(data, 12 + idx * 4)? as usize;
                let tbls = parse_sfnt_dir(data, dir_off)?;
                (count, idx, tbls)
            }
        } else if sig == 0x0001_0000 || sig == TAG_TRUE || sig == TAG_OTTO {
            if requested_face > 0 {
                return Err(FT_ERR_INVALID_ARGUMENT);
            }
            let tbls = parse_sfnt_dir(data, 0)?;
            (1usize, 0usize, tbls)
        } else {
            return Err(FT_ERR_UNKNOWN_FILE_FORMAT);
        };

        // `head` (54 bytes)
        let head = tables.get(&TAG_HEAD).ok_or(FT_ERR_TABLE_MISSING)?;
        if head.len() < 54 {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        if rd_u32(head, 12)? != 0x5F0F_3CF5 {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        let units_per_em = rd_u16(head, 18)?;
        if !(16..=16_384).contains(&units_per_em) {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        let x_min = rd_i16(head, 36)?;
        let y_min = rd_i16(head, 38)?;
        let x_max = rd_i16(head, 40)?;
        let y_max = rd_i16(head, 42)?;
        let mac_style = rd_u16(head, 44)?;
        let index_to_loc_fmt = rd_i16(head, 50)?;
        if index_to_loc_fmt != 0 && index_to_loc_fmt != 1 {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }

        // `maxp` (>= 6 bytes)
        let maxp = tables.get(&TAG_MAXP).ok_or(FT_ERR_TABLE_MISSING)?;
        if maxp.len() < 6 {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        let num_glyphs = rd_u16(maxp, 4)?;
        if num_glyphs == 0 {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }

        // `hhea` (36 bytes)
        let hhea = tables.get(&TAG_HHEA).ok_or(FT_ERR_TABLE_MISSING)?;
        if hhea.len() < 36 {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        let mut ascender = rd_i16(hhea, 4)?;
        let mut descender = rd_i16(hhea, 6)?;
        let mut line_gap = rd_i16(hhea, 8)?;
        let max_advance_width = rd_u16(hhea, 10)?;
        let num_hmetrics = rd_u16(hhea, 34)?;
        if num_hmetrics == 0 || num_hmetrics > num_glyphs {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }

        // Verify `hmtx` length
        let hmtx = tables.get(&TAG_HMTX).ok_or(FT_ERR_TABLE_MISSING)?;
        let min_hmtx = (num_hmetrics as usize) * 4 + ((num_glyphs - num_hmetrics) as usize) * 2;
        if hmtx.len() < min_hmtx {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }

        // Optional `OS/2` typographic metrics & bold/italic flags
        let mut is_bold = (mac_style & 1) != 0;
        let mut is_italic = (mac_style & 2) != 0;
        if let Some(os2) = tables.get(&TAG_OS2) {
            if os2.len() >= 78 {
                let fs_sel = rd_u16(os2, 62)?;
                if (fs_sel & 0x01) != 0 {
                    is_italic = true;
                }
                if (fs_sel & 0x20) != 0 {
                    is_bold = true;
                }
                let typo_asc = rd_i16(os2, 68)?;
                let typo_desc = rd_i16(os2, 70)?;
                let typo_gap = rd_i16(os2, 72)?;
                if ascender == 0 && typo_asc != 0 {
                    ascender = typo_asc;
                    descender = typo_desc;
                    line_gap = typo_gap;
                }
            }
        }

        // Optional `post` underline & fixed-pitch metadata
        let mut underline_position = -(units_per_em as i16 / 10);
        let mut underline_thickness = (units_per_em as i16 / 20).max(1);
        let mut is_fixed_pitch = false;
        if let Some(post) = tables.get(&TAG_POST) {
            if post.len() >= 16 {
                underline_position = rd_i16(post, 8)?;
                underline_thickness = rd_i16(post, 10)?;
                is_fixed_pitch = rd_u32(post, 12)? != 0;
            }
        }

        // Optional `name` family/style strings
        let (family_name, style_name) = match tables.get(&TAG_NAME) {
            Some(name_tbl) => parse_name_table(name_tbl),
            None => (String::from("Untitled"), String::from(if is_bold { "Bold" } else { "Regular" })),
        };

        // `cmap`
        let (charmaps, unicode_map) = match tables.get(&TAG_CMAP) {
            Some(cmap_tbl) => parse_cmap_table(cmap_tbl, num_glyphs)?,
            None => (Vec::new(), BTreeMap::new()),
        };

        // Optional `kern`
        let kern_pairs = match tables.get(&TAG_KERN) {
            Some(kern_tbl) => parse_kern_table(kern_tbl),
            None => BTreeMap::new(),
        };

        Ok(Self {
            num_faces,
            face_index: face_idx,
            units_per_em,
            x_min,
            y_min,
            x_max,
            y_max,
            ascender,
            descender,
            line_gap,
            max_advance_width,
            underline_position,
            underline_thickness,
            is_fixed_pitch,
            is_italic,
            is_bold,
            num_glyphs,
            family_name,
            style_name,
            charmaps,
            unicode_map,
            kern_pairs,
            tables,
            index_to_loc_long: index_to_loc_fmt == 1,
            num_hmetrics,
        })
    }

    pub fn raw_table(&self, tag: u32) -> Option<&[u8]> {
        self.tables.get(&tag).map(Vec::as_slice)
    }

    pub fn hmetrics(&self, gid: u16) -> Result<(u16, i16), i32> {
        if gid >= self.num_glyphs {
            return Err(FT_ERR_INVALID_GLYPH_INDEX);
        }
        let hmtx = self.tables.get(&TAG_HMTX).ok_or(FT_ERR_TABLE_MISSING)?;
        if gid < self.num_hmetrics {
            let off = (gid as usize) * 4;
            Ok((rd_u16(hmtx, off)?, rd_i16(hmtx, off + 2)?))
        } else {
            let adv = rd_u16(hmtx, ((self.num_hmetrics - 1) as usize) * 4)?;
            let lsb_off = (self.num_hmetrics as usize) * 4 + ((gid - self.num_hmetrics) as usize) * 2;
            Ok((adv, rd_i16(hmtx, lsb_off)?))
        }
    }

    pub fn load_raw_glyph(&self, gid: u16) -> Result<RawGlyph, i32> {
        let (advance_width, lsb) = self.hmetrics(gid)?;
        let Some(loca) = self.tables.get(&TAG_LOCA) else {
            return Ok(RawGlyph {
                advance_width,
                lsb,
                ..Default::default()
            });
        };
        let Some(glyf) = self.tables.get(&TAG_GLYF) else {
            return Ok(RawGlyph {
                advance_width,
                lsb,
                ..Default::default()
            });
        };

        let mut g = self.decode_glyf_entry(loca, glyf, gid, 0)?;
        g.advance_width = advance_width;
        g.lsb = lsb;
        Ok(g)
    }

    fn glyph_range(&self, loca: &[u8], glyf_len: usize, gid: u16) -> Result<(usize, usize), i32> {
        let idx = gid as usize;
        let (start, end) = if self.index_to_loc_long {
            if (idx + 2) * 4 > loca.len() {
                return Err(FT_ERR_INVALID_FILE_FORMAT);
            }
            (rd_u32(loca, idx * 4)? as usize, rd_u32(loca, (idx + 1) * 4)? as usize)
        } else {
            if (idx + 2) * 2 > loca.len() {
                return Err(FT_ERR_INVALID_FILE_FORMAT);
            }
            ((rd_u16(loca, idx * 2)? as usize) * 2, (rd_u16(loca, (idx + 1) * 2)? as usize) * 2)
        };
        if start > end || end > glyf_len {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        Ok((start, end))
    }

    fn decode_glyf_entry(&self, loca: &[u8], glyf: &[u8], gid: u16, depth: usize) -> Result<RawGlyph, i32> {
        if gid >= self.num_glyphs {
            return Err(FT_ERR_INVALID_GLYPH_INDEX);
        }
        if depth > MAX_COMPOUND_DEPTH {
            return Err(FT_ERR_INVALID_COMPOSITE);
        }
        let (start, end) = self.glyph_range(loca, glyf.len(), gid)?;
        if start == end {
            return Ok(RawGlyph::default());
        }
        let slice = &glyf[start..end];
        if slice.len() < 10 {
            return Err(FT_ERR_INVALID_OUTLINE);
        }
        let num_contours = rd_i16(slice, 0)?;
        let x_min = rd_i16(slice, 2)?;
        let y_min = rd_i16(slice, 4)?;
        let x_max = rd_i16(slice, 6)?;
        let y_max = rd_i16(slice, 8)?;

        if num_contours == 0 {
            return Ok(RawGlyph {
                x_min,
                y_min,
                x_max,
                y_max,
                ..Default::default()
            });
        }

        if num_contours > 0 {
            let nc = num_contours as usize;
            if 10 + nc * 2 + 2 > slice.len() {
                return Err(FT_ERR_INVALID_OUTLINE);
            }
            let mut contour_ends = Vec::with_capacity(nc);
            let mut prev_end: Option<u16> = None;
            for i in 0..nc {
                let ep = rd_u16(slice, 10 + i * 2)?;
                if let Some(pe) = prev_end {
                    if ep <= pe {
                        return Err(FT_ERR_INVALID_OUTLINE);
                    }
                }
                prev_end = Some(ep);
                contour_ends.push(ep);
            }
            let num_pts = (contour_ends[nc - 1] as usize) + 1;
            let insn_len = rd_u16(slice, 10 + nc * 2)? as usize;
            let mut p = 10 + nc * 2 + 2 + insn_len;
            if p > slice.len() {
                return Err(FT_ERR_INVALID_OUTLINE);
            }

            let mut flags = Vec::with_capacity(num_pts);
            while flags.len() < num_pts {
                if p >= slice.len() {
                    return Err(FT_ERR_INVALID_OUTLINE);
                }
                let f = slice[p];
                p += 1;
                flags.push(f);
                if (f & 0x08) != 0 {
                    if p >= slice.len() {
                        return Err(FT_ERR_INVALID_OUTLINE);
                    }
                    let rep = slice[p] as usize;
                    p += 1;
                    for _ in 0..rep {
                        if flags.len() >= num_pts {
                            return Err(FT_ERR_INVALID_OUTLINE);
                        }
                        flags.push(f);
                    }
                }
            }

            let mut xs = vec![0i32; num_pts];
            let mut cur_x = 0i32;
            for (i, &f) in flags.iter().enumerate() {
                if (f & 0x02) != 0 {
                    if p >= slice.len() {
                        return Err(FT_ERR_INVALID_OUTLINE);
                    }
                    let dx = i32::from(slice[p]);
                    p += 1;
                    cur_x += if (f & 0x10) != 0 { dx } else { -dx };
                } else if (f & 0x10) == 0 {
                    cur_x += i32::from(rd_i16(slice, p)?);
                    p += 2;
                }
                xs[i] = cur_x;
            }

            let mut ys = vec![0i32; num_pts];
            let mut cur_y = 0i32;
            for (i, &f) in flags.iter().enumerate() {
                if (f & 0x04) != 0 {
                    if p >= slice.len() {
                        return Err(FT_ERR_INVALID_OUTLINE);
                    }
                    let dy = i32::from(slice[p]);
                    p += 1;
                    cur_y += if (f & 0x20) != 0 { dy } else { -dy };
                } else if (f & 0x20) == 0 {
                    cur_y += i32::from(rd_i16(slice, p)?);
                    p += 2;
                }
                ys[i] = cur_y;
            }

            let points = (0..num_pts)
                .map(|i| OutlinePoint {
                    x: xs[i],
                    y: ys[i],
                    on_curve: (flags[i] & 0x01) != 0,
                })
                .collect();

            return Ok(RawGlyph {
                x_min,
                y_min,
                x_max,
                y_max,
                points,
                contour_ends,
                advance_width: 0,
                lsb: 0,
            });
        }

        // Compound glyph (`num_contours < 0`).
        const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
        const ARGS_ARE_XY_VALUES: u16 = 0x0002;
        const WE_HAVE_A_SCALE: u16 = 0x0008;
        const MORE_COMPONENTS: u16 = 0x0020;
        const WE_HAVE_AN_XY_SCALE: u16 = 0x0040;
        const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;

        let mut p = 10usize;
        let mut points: Vec<OutlinePoint> = Vec::new();
        let mut contour_ends: Vec<u16> = Vec::new();

        loop {
            if p + 4 > slice.len() {
                return Err(FT_ERR_INVALID_COMPOSITE);
            }
            let cflags = rd_u16(slice, p)?;
            let sub_gid = rd_u16(slice, p + 2)?;
            p += 4;

            let (arg1, arg2): (i32, i32) = if (cflags & ARG_1_AND_2_ARE_WORDS) != 0 {
                let a1 = i32::from(rd_i16(slice, p)?);
                let a2 = i32::from(rd_i16(slice, p + 2)?);
                p += 4;
                (a1, a2)
            } else {
                if p + 2 > slice.len() {
                    return Err(FT_ERR_INVALID_COMPOSITE);
                }
                let a1 = slice[p];
                let a2 = slice[p + 1];
                p += 2;
                if (cflags & ARGS_ARE_XY_VALUES) != 0 {
                    (i32::from(a1 as i8), i32::from(a2 as i8))
                } else {
                    (i32::from(a1), i32::from(a2))
                }
            };

            // 2x2 matrix in 2.14 fixed-point (`1.0 == 16384`).
            let (mut m00, mut m01, mut m10, mut m11) = (16_384i64, 0i64, 0i64, 16_384i64);
            if (cflags & WE_HAVE_A_SCALE) != 0 {
                let s = i64::from(rd_i16(slice, p)?);
                p += 2;
                m00 = s;
                m11 = s;
            } else if (cflags & WE_HAVE_AN_XY_SCALE) != 0 {
                m00 = i64::from(rd_i16(slice, p)?);
                m11 = i64::from(rd_i16(slice, p + 2)?);
                p += 4;
            } else if (cflags & WE_HAVE_A_TWO_BY_TWO) != 0 {
                m00 = i64::from(rd_i16(slice, p)?);
                m01 = i64::from(rd_i16(slice, p + 2)?);
                m10 = i64::from(rd_i16(slice, p + 4)?);
                m11 = i64::from(rd_i16(slice, p + 6)?);
                p += 8;
            }

            let sub = self.decode_glyf_entry(loca, glyf, sub_gid, depth + 1)?;
            let (dx, dy) = if (cflags & ARGS_ARE_XY_VALUES) != 0 {
                (arg1, arg2)
            } else if let (Some(parent_pt), Some(child_pt)) = (points.get(arg1 as usize), sub.points.get(arg2 as usize)) {
                let tx = ((m00 * i64::from(child_pt.x) + m10 * i64::from(child_pt.y) + 8192) >> 14) as i32;
                let ty = ((m01 * i64::from(child_pt.x) + m11 * i64::from(child_pt.y) + 8192) >> 14) as i32;
                (parent_pt.x - tx, parent_pt.y - ty)
            } else {
                (0, 0)
            };

            let base_pt = points.len() as u16;
            for pt in sub.points {
                let nx = (((m00 * i64::from(pt.x) + m10 * i64::from(pt.y) + 8192) >> 14) as i32) + dx;
                let ny = (((m01 * i64::from(pt.x) + m11 * i64::from(pt.y) + 8192) >> 14) as i32) + dy;
                points.push(OutlinePoint {
                    x: nx,
                    y: ny,
                    on_curve: pt.on_curve,
                });
            }
            for end_idx in sub.contour_ends {
                contour_ends.push(base_pt.saturating_add(end_idx));
            }

            if (cflags & MORE_COMPONENTS) == 0 {
                break;
            }
        }

        Ok(RawGlyph {
            x_min,
            y_min,
            x_max,
            y_max,
            points,
            contour_ends,
            advance_width: 0,
            lsb: 0,
        })
    }
}

fn parse_sfnt_dir(data: &[u8], dir_off: usize) -> Result<BTreeMap<u32, Vec<u8>>, i32> {
    if dir_off + 12 > data.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let num_tables = rd_u16(data, dir_off + 4)? as usize;
    if num_tables == 0 || dir_off + 12 + num_tables * 16 > data.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let mut tables = BTreeMap::new();
    for i in 0..num_tables {
        let rec = dir_off + 12 + i * 16;
        let tag = rd_u32(data, rec)?;
        let off = rd_u32(data, rec + 8)? as usize;
        let len = rd_u32(data, rec + 12)? as usize;
        if off.checked_add(len).is_none_or(|end| end > data.len()) {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        tables.insert(tag, data[off..off + len].to_vec());
    }
    Ok(tables)
}

fn parse_woff1_tables(data: &[u8]) -> Result<BTreeMap<u32, Vec<u8>>, i32> {
    if data.len() < 44 {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let declared_len = rd_u32(data, 8)? as usize;
    if declared_len > data.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let num_tables = rd_u16(data, 12)? as usize;
    let reserved = rd_u16(data, 14)?;
    if reserved != 0 || num_tables == 0 || 44 + num_tables * 20 > data.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }

    let mut tables = BTreeMap::new();
    for i in 0..num_tables {
        let rec = 44 + i * 20;
        let tag = rd_u32(data, rec)?;
        let off = rd_u32(data, rec + 4)? as usize;
        let comp_len = rd_u32(data, rec + 8)? as usize;
        let orig_len = rd_u32(data, rec + 12)? as usize;
        if orig_len > MAX_WOFF_TABLE_BYTES || comp_len > orig_len {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        if off.checked_add(comp_len).is_none_or(|end| end > data.len()) {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        let slice = &data[off..off + comp_len];
        let raw = if comp_len == orig_len {
            slice.to_vec()
        } else {
            let inflated = zlib_decompress_bounded(slice, orig_len)?;
            if inflated.len() != orig_len {
                return Err(FT_ERR_INVALID_FILE_FORMAT);
            }
            inflated
        };
        tables.insert(tag, raw);
    }
    Ok(tables)
}

fn parse_name_table(tbl: &[u8]) -> (String, String) {
    let mut family = Option::<String>::None;
    let mut style = Option::<String>::None;
    if tbl.len() < 6 {
        return (String::from("Untitled"), String::from("Regular"));
    }
    let count = u16::from_be_bytes([tbl[2], tbl[3]]) as usize;
    let str_off = u16::from_be_bytes([tbl[4], tbl[5]]) as usize;
    if 6 + count * 12 > tbl.len() || str_off > tbl.len() {
        return (String::from("Untitled"), String::from("Regular"));
    }

    for i in 0..count {
        let r = 6 + i * 12;
        let pid = u16::from_be_bytes([tbl[r], tbl[r + 1]]);
        let name_id = u16::from_be_bytes([tbl[r + 6], tbl[r + 7]]);
        let len = u16::from_be_bytes([tbl[r + 8], tbl[r + 9]]) as usize;
        let off = str_off + (u16::from_be_bytes([tbl[r + 10], tbl[r + 11]]) as usize);
        if off + len > tbl.len() || (name_id != 1 && name_id != 2) {
            continue;
        }
        let raw = &tbl[off..off + len];
        let decoded = if pid == 0 || pid == 3 {
            // UTF-16BE
            if len % 2 != 0 {
                continue;
            }
            let mut u16s = Vec::with_capacity(len / 2);
            for c in raw.chunks_exact(2) {
                u16s.push(u16::from_be_bytes([c[0], c[1]]));
            }
            String::from_utf16_lossy(&u16s)
        } else {
            String::from_utf8_lossy(raw).into_owned()
        };
        if decoded.is_empty() {
            continue;
        }
        if name_id == 1 && (family.is_none() || pid == 3) {
            family = Some(decoded);
        } else if name_id == 2 && (style.is_none() || pid == 3) {
            style = Some(decoded);
        }
    }

    (
        family.unwrap_or_else(|| String::from("Untitled")),
        style.unwrap_or_else(|| String::from("Regular")),
    )
}

fn parse_cmap_table(tbl: &[u8], num_glyphs: u16) -> Result<(Vec<CharmapInfo>, BTreeMap<u32, u16>), i32> {
    if tbl.len() < 4 {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let num_sub = rd_u16(tbl, 2)? as usize;
    if 4 + num_sub * 8 > tbl.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }

    let mut charmaps = Vec::with_capacity(num_sub);
    let mut best_fmt12: Option<usize> = None;
    let mut best_fmt4: Option<usize> = None;
    let mut best_fmt0: Option<usize> = None;

    for i in 0..num_sub {
        let rec = 4 + i * 8;
        let pid = rd_u16(tbl, rec)?;
        let eid = rd_u16(tbl, rec + 2)?;
        let off = rd_u32(tbl, rec + 4)? as usize;
        if off + 2 > tbl.len() {
            continue;
        }
        let fmt = rd_u16(tbl, off)?;
        let is_unicode = pid == 0 || (pid == 3 && matches!(eid, 1 | 10));
        charmaps.push(CharmapInfo {
            platform_id: pid,
            encoding_id: eid,
            is_unicode,
        });
        match fmt {
            12 if is_unicode => best_fmt12 = Some(off),
            4 if is_unicode || best_fmt4.is_none() => best_fmt4 = Some(off),
            0 if best_fmt0.is_none() => best_fmt0 = Some(off),
            _ => {}
        }
    }

    let mut map = BTreeMap::new();
    if let Some(off) = best_fmt12 {
        parse_cmap_fmt12(tbl, off, num_glyphs, &mut map)?;
    } else if let Some(off) = best_fmt4 {
        parse_cmap_fmt4(tbl, off, num_glyphs, &mut map)?;
    } else if let Some(off) = best_fmt0 {
        parse_cmap_fmt0(tbl, off, num_glyphs, &mut map)?;
    }
    Ok((charmaps, map))
}

fn parse_cmap_fmt0(tbl: &[u8], off: usize, num_glyphs: u16, out: &mut BTreeMap<u32, u16>) -> Result<(), i32> {
    if off + 6 + 256 > tbl.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    for cp in 0..256usize {
        let gid = u16::from(tbl[off + 6 + cp]);
        if gid > 0 && gid < num_glyphs {
            out.insert(cp as u32, gid);
        }
    }
    Ok(())
}

fn parse_cmap_fmt4(tbl: &[u8], off: usize, num_glyphs: u16, out: &mut BTreeMap<u32, u16>) -> Result<(), i32> {
    if off + 14 > tbl.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let length = rd_u16(tbl, off + 2)? as usize;
    if off + length > tbl.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let seg_count_x2 = rd_u16(tbl, off + 6)? as usize;
    if seg_count_x2 == 0 || seg_count_x2 % 2 != 0 {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let seg_count = seg_count_x2 / 2;
    let end_off = off + 14;
    let start_off = end_off + seg_count_x2 + 2;
    let delta_off = start_off + seg_count_x2;
    let range_off = delta_off + seg_count_x2;
    if range_off + seg_count_x2 > off + length {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }

    for s in 0..seg_count {
        let end_c = rd_u16(tbl, end_off + s * 2)?;
        let start_c = rd_u16(tbl, start_off + s * 2)?;
        if start_c > end_c || start_c == 0xFFFF {
            continue;
        }
        let id_delta = rd_i16(tbl, delta_off + s * 2)?;
        let ro_pos = range_off + s * 2;
        let id_range_off = rd_u16(tbl, ro_pos)? as usize;

        for cp in start_c..=end_c {
            let gid = if id_range_off == 0 {
                (cp as i32 + i32::from(id_delta)) as u16
            } else {
                let gidx_pos = ro_pos + id_range_off + ((cp - start_c) as usize) * 2;
                if gidx_pos + 2 > off + length {
                    continue;
                }
                let raw_gid = rd_u16(tbl, gidx_pos)?;
                if raw_gid == 0 {
                    0
                } else {
                    (raw_gid as i32 + i32::from(id_delta)) as u16
                }
            };
            if gid > 0 && gid < num_glyphs {
                out.insert(u32::from(cp), gid);
            }
        }
    }
    Ok(())
}

fn parse_cmap_fmt12(tbl: &[u8], off: usize, num_glyphs: u16, out: &mut BTreeMap<u32, u16>) -> Result<(), i32> {
    if off + 16 > tbl.len() {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let length = rd_u32(tbl, off + 4)? as usize;
    let num_groups = rd_u32(tbl, off + 12)? as usize;
    if off.checked_add(length).is_none_or(|e| e > tbl.len()) || 16 + num_groups * 12 > length {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    for g in 0..num_groups {
        let rec = off + 16 + g * 12;
        let start_cp = rd_u32(tbl, rec)?;
        let end_cp = rd_u32(tbl, rec + 4)?;
        let start_gid = rd_u32(tbl, rec + 8)?;
        if start_cp > end_cp || end_cp > 0x10_FFFF || (end_cp - start_cp) > 65_536 {
            continue;
        }
        for cp in start_cp..=end_cp {
            let gid32 = start_gid + (cp - start_cp);
            if gid32 > 0 && gid32 < u32::from(num_glyphs) {
                out.insert(cp, gid32 as u16);
            }
        }
    }
    Ok(())
}

fn parse_kern_table(tbl: &[u8]) -> BTreeMap<(u16, u16), i16> {
    let mut pairs = BTreeMap::new();
    if tbl.len() < 4 {
        return pairs;
    }
    let version = u16::from_be_bytes([tbl[0], tbl[1]]);
    if version != 0 {
        return pairs;
    }
    let n_tables = u16::from_be_bytes([tbl[2], tbl[3]]) as usize;
    let mut pos = 4usize;
    for _ in 0..n_tables {
        if pos + 6 > tbl.len() {
            break;
        }
        let sub_len = u16::from_be_bytes([tbl[pos + 2], tbl[pos + 3]]) as usize;
        let coverage = u16::from_be_bytes([tbl[pos + 4], tbl[pos + 5]]);
        let fmt = coverage >> 8;
        let is_horizontal = (coverage & 0x01) != 0 && (coverage & 0x04) == 0;
        if sub_len < 6 || pos + sub_len > tbl.len() {
            break;
        }
        if fmt == 0 && is_horizontal && pos + 14 <= tbl.len() {
            let n_pairs = u16::from_be_bytes([tbl[pos + 6], tbl[pos + 7]]) as usize;
            let mut p = pos + 14;
            for _ in 0..n_pairs {
                if p + 6 > pos + sub_len {
                    break;
                }
                let left = u16::from_be_bytes([tbl[p], tbl[p + 1]]);
                let right = u16::from_be_bytes([tbl[p + 2], tbl[p + 3]]);
                let val = i16::from_be_bytes([tbl[p + 4], tbl[p + 5]]);
                pairs.insert((left, right), val);
                p += 6;
            }
        }
        pos += sub_len;
    }
    pairs
}

// ---------------------------------------------------------------------------
// Self-contained `#![forbid(unsafe_code)]` RFC 1950/1951 zlib decompressor for WOFF1 tables
// ---------------------------------------------------------------------------

fn zlib_decompress_bounded(src: &[u8], expected_len: usize) -> Result<Vec<u8>, i32> {
    if src.len() < 6 {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let cmf = src[0];
    let flg = src[1];
    if (cmf & 0x0F) != 8 || (cmf >> 4) > 7 || ((u16::from(cmf) << 8 | u16::from(flg)) % 31) != 0 || (flg & 0x20) != 0 {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let deflate_slice = &src[2..src.len() - 4];
    let expected_adler = u32::from_be_bytes([
        src[src.len() - 4],
        src[src.len() - 3],
        src[src.len() - 2],
        src[src.len() - 1],
    ]);

    let out = inflate_raw_bounded(deflate_slice, expected_len)?;

    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for chunk in out.chunks(5552) {
        for &b in chunk {
            s1 += u32::from(b);
            s2 += s1;
        }
        s1 %= 65_521;
        s2 %= 65_521;
    }
    if ((s2 << 16) | s1) != expected_adler {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    Ok(out)
}

struct DeflateBits<'a> {
    buf: &'a [u8],
    pos: usize,
    bits: u64,
    cnt: u8,
}

impl<'a> DeflateBits<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0, bits: 0, cnt: 0 }
    }
    fn refill(&mut self) {
        while self.cnt <= 56 && self.pos < self.buf.len() {
            self.bits |= u64::from(self.buf[self.pos]) << self.cnt;
            self.pos += 1;
            self.cnt += 8;
        }
    }
    fn get(&mut self, n: u8) -> Result<u32, i32> {
        if n == 0 {
            return Ok(0);
        }
        self.refill();
        if self.cnt < n {
            return Err(FT_ERR_INVALID_FILE_FORMAT);
        }
        let v = (self.bits & ((1u64 << n) - 1)) as u32;
        self.bits >>= n;
        self.cnt -= n;
        Ok(v)
    }
    fn align_byte(&mut self) {
        let drop = self.cnt & 7;
        self.bits >>= drop;
        self.cnt -= drop;
    }
}

struct SmallHuff {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl SmallHuff {
    fn build(lengths: &[u8]) -> Result<Self, i32> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l > 15 {
                return Err(FT_ERR_INVALID_FILE_FORMAT);
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offs = [0usize; 16];
        let mut total = 0usize;
        for b in 1..=15usize {
            offs[b] = total;
            total += counts[b] as usize;
        }
        let mut symbols = vec![0u16; total];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let slot = offs[l as usize];
                offs[l as usize] += 1;
                symbols[slot] = sym as u16;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut DeflateBits<'_>) -> Result<u16, i32> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for len in 1..=15usize {
            code |= br.get(1)? as i32;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                return self
                    .symbols
                    .get(index + (code - first) as usize)
                    .copied()
                    .ok_or(FT_ERR_INVALID_FILE_FORMAT);
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(FT_ERR_INVALID_FILE_FORMAT)
    }
}

fn inflate_raw_bounded(src: &[u8], max_out: usize) -> Result<Vec<u8>, i32> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227,
        258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097,
        6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
    ];
    const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

    let mut br = DeflateBits::new(src);
    let mut out = Vec::with_capacity(max_out.min(65_536));

    loop {
        let bfinal = br.get(1)? != 0;
        let btype = br.get(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.get(16)? as usize;
                let nlen = br.get(16)? as usize;
                if (len ^ 0xFFFF) != nlen || out.len() + len > max_out {
                    return Err(FT_ERR_INVALID_FILE_FORMAT);
                }
                for _ in 0..len {
                    out.push(br.get(8)? as u8);
                }
            }
            1 | 2 => {
                let (lit_h, dist_h) = if btype == 1 {
                    let mut ll = [0u8; 288];
                    ll[..144].fill(8);
                    ll[144..256].fill(9);
                    ll[256..280].fill(7);
                    ll[280..288].fill(8);
                    let dl = [5u8; 32];
                    (SmallHuff::build(&ll)?, SmallHuff::build(&dl)?)
                } else {
                    let hlit = 257 + br.get(5)? as usize;
                    let hdist = 1 + br.get(5)? as usize;
                    let hclen = 4 + br.get(4)? as usize;
                    let mut cl_lens = [0u8; 19];
                    for i in 0..hclen {
                        cl_lens[CL_ORDER[i]] = br.get(3)? as u8;
                    }
                    let cl_h = SmallHuff::build(&cl_lens)?;
                    let mut all_lens = vec![0u8; hlit + hdist];
                    let mut idx = 0usize;
                    while idx < all_lens.len() {
                        let s = cl_h.decode(&mut br)?;
                        if s < 16 {
                            all_lens[idx] = s as u8;
                            idx += 1;
                        } else {
                            let (rep, val) = match s {
                                16 => {
                                    if idx == 0 {
                                        return Err(FT_ERR_INVALID_FILE_FORMAT);
                                    }
                                    (3 + br.get(2)? as usize, all_lens[idx - 1])
                                }
                                17 => (3 + br.get(3)? as usize, 0),
                                18 => (11 + br.get(7)? as usize, 0),
                                _ => return Err(FT_ERR_INVALID_FILE_FORMAT),
                            };
                            if idx + rep > all_lens.len() {
                                return Err(FT_ERR_INVALID_FILE_FORMAT);
                            }
                            all_lens[idx..idx + rep].fill(val);
                            idx += rep;
                        }
                    }
                    (
                        SmallHuff::build(&all_lens[..hlit])?,
                        SmallHuff::build(&all_lens[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_h.decode(&mut br)? as usize;
                    if sym < 256 {
                        if out.len() >= max_out {
                            return Err(FT_ERR_INVALID_FILE_FORMAT);
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let lidx = sym - 257;
                        if lidx >= 29 {
                            return Err(FT_ERR_INVALID_FILE_FORMAT);
                        }
                        let copy_len = LEN_BASE[lidx] + br.get(LEN_EXTRA[lidx])? as usize;
                        let dsym = dist_h.decode(&mut br)? as usize;
                        if dsym >= 30 {
                            return Err(FT_ERR_INVALID_FILE_FORMAT);
                        }
                        let dist = DIST_BASE[dsym] + br.get(DIST_EXTRA[dsym])? as usize;
                        if dist > out.len() || out.len() + copy_len > max_out {
                            return Err(FT_ERR_INVALID_FILE_FORMAT);
                        }
                        for _ in 0..copy_len {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err(FT_ERR_INVALID_FILE_FORMAT),
        }
        if bfinal {
            break;
        }
    }
    Ok(out)
}
