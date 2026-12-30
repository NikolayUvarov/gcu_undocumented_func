#![forbid(unsafe_code)]
//! Pure safe `#![no_std]` OpenType (`sfnt`, `head`, `maxp`, `hhea`, `hmtx`, `cmap`, `kern`,
//! `GDEF`, `GSUB`, `GPOS`) table parser and text shaper for `ports/harfbuzz/` (`650-DEV-0012`).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

pub const fn hb_tag(a: u8, b: u8, c: u8, d: u8) -> u32 {
    ((a as u32) << 24) | ((b as u32) << 16) | ((c as u32) << 8) | (d as u32)
}

pub const TAG_HEAD: u32 = hb_tag(b'h', b'e', b'a', b'd');
pub const TAG_MAXP: u32 = hb_tag(b'm', b'a', b'x', b'p');
pub const TAG_HHEA: u32 = hb_tag(b'h', b'h', b'e', b'a');
pub const TAG_HMTX: u32 = hb_tag(b'h', b'm', b't', b'x');
pub const TAG_CMAP: u32 = hb_tag(b'c', b'm', b'a', b'p');
pub const TAG_KERN: u32 = hb_tag(b'k', b'e', b'r', b'n');
pub const TAG_GDEF: u32 = hb_tag(b'G', b'D', b'E', b'F');
pub const TAG_GSUB: u32 = hb_tag(b'G', b'S', b'U', b'B');
pub const TAG_GPOS: u32 = hb_tag(b'G', b'P', b'O', b'S');

pub const HB_DIRECTION_INVALID: u32 = 0;
pub const HB_DIRECTION_LTR: u32 = 4;
pub const HB_DIRECTION_RTL: u32 = 5;
pub const HB_DIRECTION_TTB: u32 = 6;
pub const HB_DIRECTION_BTT: u32 = 7;

pub const HB_SCRIPT_COMMON: u32 = hb_tag(b'Z', b'y', b'y', b'y');
pub const HB_SCRIPT_INHERITED: u32 = hb_tag(b'Z', b'i', b'n', b'h');
pub const HB_SCRIPT_UNKNOWN: u32 = hb_tag(b'Z', b'z', b'z', b'z');
pub const HB_SCRIPT_LATIN: u32 = hb_tag(b'L', b'a', b't', b'n');
pub const HB_SCRIPT_GREEK: u32 = hb_tag(b'G', b'r', b'e', b'k');
pub const HB_SCRIPT_CYRILLIC: u32 = hb_tag(b'C', b'y', b'r', b'l');
pub const HB_SCRIPT_ARABIC: u32 = hb_tag(b'A', b'r', b'a', b'b');
pub const HB_SCRIPT_HEBREW: u32 = hb_tag(b'H', b'e', b'b', b'r');
pub const HB_SCRIPT_DEVANAGARI: u32 = hb_tag(b'D', b'e', b'v', b'a');
pub const HB_SCRIPT_THAI: u32 = hb_tag(b'T', b'h', b'a', b'i');
pub const HB_SCRIPT_HAN: u32 = hb_tag(b'H', b'a', b'n', b'i');
pub const HB_SCRIPT_HIRAGANA: u32 = hb_tag(b'H', b'i', b'r', b'a');
pub const HB_SCRIPT_KATAKANA: u32 = hb_tag(b'K', b'a', b'n', b'a');
pub const HB_SCRIPT_HANGUL: u32 = hb_tag(b'H', b'a', b'n', b'g');
pub const HB_SCRIPT_INVALID: u32 = 0;

#[inline]
fn rd_u16(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

#[inline]
fn rd_i16(b: &[u8], off: usize) -> Option<i16> {
    let s = b.get(off..off + 2)?;
    Some(i16::from_be_bytes([s[0], s[1]]))
}

#[inline]
fn rd_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// Extract raw SFNT table slices from a `.ttf` / `.otf` / `.ttc` buffer.
pub fn parse_sfnt_directory(data: &[u8], face_index: u32) -> BTreeMap<u32, Vec<u8>> {
    let mut map = BTreeMap::new();
    let Some(magic) = rd_u32(data, 0) else {
        return map;
    };
    let dir_off = if magic == hb_tag(b't', b't', b'c', b'f') {
        let Some(num_fonts) = rd_u32(data, 8) else {
            return map;
        };
        if face_index >= num_fonts {
            return map;
        }
        let Some(off) = rd_u32(data, 12 + (face_index as usize) * 4) else {
            return map;
        };
        off as usize
    } else {
        if face_index != 0 {
            return map;
        }
        0usize
    };

    let Some(sfnt_ver) = rd_u32(data, dir_off) else {
        return map;
    };
    if !matches!(
        sfnt_ver,
        0x0001_0000
            | 0x4F54_544F // 'OTTO'
            | 0x7472_7565 // 'true'
            | 0x7479_7031 // 'typ1'
    ) {
        return map;
    }
    let Some(num_tables) = rd_u16(data, dir_off + 4) else {
        return map;
    };
    for i in 0..(num_tables as usize) {
        let rec = dir_off + 12 + i * 16;
        let Some(tag) = rd_u32(data, rec) else {
            break;
        };
        let Some(toff) = rd_u32(data, rec + 8) else {
            break;
        };
        let Some(tlen) = rd_u32(data, rec + 12) else {
            break;
        };
        let start = toff as usize;
        let end = start.saturating_add(tlen as usize);
        if let Some(slice) = data.get(start..end) {
            map.insert(tag, slice.to_vec());
        }
    }
    map
}

pub fn script_for_codepoint(c: u32) -> u32 {
    match c {
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20F0 | 0xFE00..=0xFE2F => {
            HB_SCRIPT_INHERITED
        }
        0x0041..=0x005A
        | 0x0061..=0x007A
        | 0x00C0..=0x02B8
        | 0x1E00..=0x1EFF
        | 0xFB00..=0xFB06 => HB_SCRIPT_LATIN,
        0x0370..=0x03FF | 0x1F00..=0x1FFF => HB_SCRIPT_GREEK,
        0x0400..=0x052F => HB_SCRIPT_CYRILLIC,
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => HB_SCRIPT_HEBREW,
        0x0600..=0x06FF | 0x0750..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE => HB_SCRIPT_ARABIC,
        0x0900..=0x097F => HB_SCRIPT_DEVANAGARI,
        0x0E00..=0x0E7F => HB_SCRIPT_THAI,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7FF => HB_SCRIPT_HANGUL,
        0x3040..=0x309F => HB_SCRIPT_HIRAGANA,
        0x30A0..=0x30FF => HB_SCRIPT_KATAKANA,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2CEAF => HB_SCRIPT_HAN,
        _ => HB_SCRIPT_COMMON,
    }
}

pub fn script_horizontal_direction(script: u32) -> u32 {
    match script {
        HB_SCRIPT_ARABIC | HB_SCRIPT_HEBREW => HB_DIRECTION_RTL,
        HB_SCRIPT_INVALID => HB_DIRECTION_INVALID,
        _ => HB_DIRECTION_LTR,
    }
}

fn mirror_codepoint(c: u32) -> u32 {
    match c {
        0x0028 => 0x0029,
        0x0029 => 0x0028,
        0x003C => 0x003E,
        0x003E => 0x003C,
        0x005B => 0x005D,
        0x005D => 0x005B,
        0x007B => 0x007D,
        0x007D => 0x007B,
        0x00AB => 0x00BB,
        0x00BB => 0x00AB,
        0x2039 => 0x203A,
        0x203A => 0x2039,
        _ => c,
    }
}

// ============================================================================
// OpenType Layout Helpers (`Coverage`, `ClassDef`, `GSUB`, `GPOS`)
// ============================================================================

fn coverage_index(tbl: &[u8], cov_off: usize, glyph_id: u16) -> Option<usize> {
    let fmt = rd_u16(tbl, cov_off)?;
    match fmt {
        1 => {
            let count = rd_u16(tbl, cov_off + 2)? as usize;
            let mut lo = 0usize;
            let mut hi = count;
            while lo < hi {
                let mid = (lo + hi) / 2;
                let g = rd_u16(tbl, cov_off + 4 + mid * 2)?;
                if g == glyph_id {
                    return Some(mid);
                } else if g < glyph_id {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            None
        }
        2 => {
            let range_count = rd_u16(tbl, cov_off + 2)? as usize;
            for i in 0..range_count {
                let rec = cov_off + 4 + i * 6;
                let start_g = rd_u16(tbl, rec)?;
                let end_g = rd_u16(tbl, rec + 2)?;
                let start_cov = rd_u16(tbl, rec + 4)? as usize;
                if glyph_id >= start_g && glyph_id <= end_g {
                    return Some(start_cov + (glyph_id - start_g) as usize);
                }
            }
            None
        }
        _ => None,
    }
}

fn class_def_value(tbl: &[u8], cls_off: usize, glyph_id: u16) -> u16 {
    let Some(fmt) = rd_u16(tbl, cls_off) else {
        return 0;
    };
    match fmt {
        1 => {
            let Some(start_g) = rd_u16(tbl, cls_off + 2) else {
                return 0;
            };
            let Some(count) = rd_u16(tbl, cls_off + 4) else {
                return 0;
            };
            if glyph_id >= start_g && (glyph_id - start_g) < count {
                let idx = (glyph_id - start_g) as usize;
                rd_u16(tbl, cls_off + 6 + idx * 2).unwrap_or(0)
            } else {
                0
            }
        }
        2 => {
            let Some(range_count) = rd_u16(tbl, cls_off + 2) else {
                return 0;
            };
            for i in 0..(range_count as usize) {
                let rec = cls_off + 4 + i * 6;
                let Some(start_g) = rd_u16(tbl, rec) else {
                    break;
                };
                let Some(end_g) = rd_u16(tbl, rec + 2) else {
                    break;
                };
                if glyph_id >= start_g && glyph_id <= end_g {
                    return rd_u16(tbl, rec + 4).unwrap_or(0);
                }
            }
            0
        }
        _ => 0,
    }
}

#[derive(Clone, Debug)]
struct FeatureEntry {
    tag: u32,
    lookups: Vec<u16>,
}

fn parse_feature_list(tbl: &[u8]) -> (Option<usize>, Vec<FeatureEntry>) {
    let mut entries = Vec::new();
    if rd_u16(tbl, 0) != Some(1) {
        return (None, entries);
    }
    let Some(feat_list_off_u16) = rd_u16(tbl, 6) else {
        return (None, entries);
    };
    let Some(lookup_list_off_u16) = rd_u16(tbl, 8) else {
        return (None, entries);
    };
    if lookup_list_off_u16 == 0 {
        return (None, entries);
    }
    let feat_list_off = feat_list_off_u16 as usize;
    if feat_list_off > 0 {
        if let Some(feat_count) = rd_u16(tbl, feat_list_off) {
            for i in 0..(feat_count as usize) {
                let rec = feat_list_off + 2 + i * 6;
                let Some(tag) = rd_u32(tbl, rec) else {
                    break;
                };
                let Some(foff_rel) = rd_u16(tbl, rec + 4) else {
                    break;
                };
                let foff = feat_list_off + (foff_rel as usize);
                let Some(lcount) = rd_u16(tbl, foff + 2) else {
                    continue;
                };
                let mut lookups = Vec::with_capacity(lcount as usize);
                for k in 0..(lcount as usize) {
                    if let Some(lidx) = rd_u16(tbl, foff + 4 + k * 2) {
                        lookups.push(lidx);
                    }
                }
                entries.push(FeatureEntry { tag, lookups });
            }
        }
    }
    (Some(lookup_list_off_u16 as usize), entries)
}

#[derive(Clone, Copy, Default, Debug)]
struct ValueAdj {
    x_placement: i32,
    y_placement: i32,
    x_advance: i32,
    y_advance: i32,
}

fn value_record_byte_len(format: u16) -> usize {
    (format.count_ones() as usize) * 2
}

fn read_value_record(tbl: &[u8], mut off: usize, format: u16) -> Option<ValueAdj> {
    let mut adj = ValueAdj::default();
    if (format & 0x0001) != 0 {
        adj.x_placement = rd_i16(tbl, off)? as i32;
        off += 2;
    }
    if (format & 0x0002) != 0 {
        adj.y_placement = rd_i16(tbl, off)? as i32;
        off += 2;
    }
    if (format & 0x0004) != 0 {
        adj.x_advance = rd_i16(tbl, off)? as i32;
        off += 2;
    }
    if (format & 0x0008) != 0 {
        adj.y_advance = rd_i16(tbl, off)? as i32;
    }
    Some(adj)
}

fn read_anchor_xy(tbl: &[u8], anchor_off: usize) -> Option<(i32, i32)> {
    let fmt = rd_u16(tbl, anchor_off)?;
    if !(1..=3).contains(&fmt) {
        return None;
    }
    let x = rd_i16(tbl, anchor_off + 2)? as i32;
    let y = rd_i16(tbl, anchor_off + 4)? as i32;
    Some((x, y))
}

#[derive(Clone, Debug)]
pub struct OtFaceMetrics {
    pub upem: u32,
    pub num_glyphs: u32,
    pub ascender: i32,
    pub descender: i32,
    pub line_gap: i32,
    pub h_advances: Vec<u16>,
    pub cmap: BTreeMap<u32, u32>,
    pub kern_pairs: BTreeMap<(u16, u16), i16>,
    pub gdef: Option<Vec<u8>>,
    pub gsub: Option<Vec<u8>>,
    pub gpos: Option<Vec<u8>>,
}

impl OtFaceMetrics {
    pub fn from_table_loader<F>(mut load_table: F) -> Self
    where
        F: FnMut(u32) -> Option<Vec<u8>>,
    {
        let mut upem = 1000u32;
        if let Some(head) = load_table(TAG_HEAD) {
            if let Some(u) = rd_u16(&head, 18) {
                if u >= 16 {
                    upem = u as u32;
                }
            }
        }
        let mut num_glyphs = 0u32;
        if let Some(maxp) = load_table(TAG_MAXP) {
            if let Some(ng) = rd_u16(&maxp, 4) {
                num_glyphs = ng as u32;
            }
        }
        let mut ascender = (upem as i32) * 4 / 5;
        let mut descender = -((upem as i32) / 5);
        let mut line_gap = 0i32;
        let mut num_h_metrics = 0usize;
        if let Some(hhea) = load_table(TAG_HHEA) {
            if let Some(a) = rd_i16(&hhea, 4) {
                ascender = a as i32;
            }
            if let Some(d) = rd_i16(&hhea, 6) {
                descender = d as i32;
            }
            if let Some(g) = rd_i16(&hhea, 8) {
                line_gap = g as i32;
            }
            if let Some(nh) = rd_u16(&hhea, 34) {
                num_h_metrics = nh as usize;
            }
        }
        let mut h_advances = Vec::new();
        if let Some(hmtx) = load_table(TAG_HMTX) {
            let count = num_h_metrics.min(hmtx.len() / 4);
            let mut last_adv = (upem / 2) as u16;
            for i in 0..count {
                if let Some(adv) = rd_u16(&hmtx, i * 4) {
                    last_adv = adv;
                    h_advances.push(adv);
                }
            }
            while h_advances.len() < (num_glyphs as usize) {
                h_advances.push(last_adv);
            }
        }
        let cmap = load_table(TAG_CMAP)
            .map(|t| parse_cmap_table(&t))
            .unwrap_or_default();
        let kern_pairs = load_table(TAG_KERN)
            .map(|t| parse_kern_table(&t))
            .unwrap_or_default();
        let gdef = load_table(TAG_GDEF);
        let gsub = load_table(TAG_GSUB);
        let gpos = load_table(TAG_GPOS);

        Self {
            upem,
            num_glyphs,
            ascender,
            descender,
            line_gap,
            h_advances,
            cmap,
            kern_pairs,
            gdef,
            gsub,
            gpos,
        }
    }

    pub fn nominal_glyph(&self, cp: u32) -> Option<u32> {
        self.cmap.get(&cp).copied().filter(|&gid| gid != 0)
    }

    pub fn unscaled_h_advance(&self, glyph: u32) -> i32 {
        self.h_advances
            .get(glyph as usize)
            .copied()
            .map_or((self.upem / 2) as i32, |a| a as i32)
    }

    pub fn glyph_class(&self, glyph: u16) -> u16 {
        let Some(gdef) = self.gdef.as_deref() else {
            return 0;
        };
        if rd_u16(gdef, 0) != Some(1) {
            return 0;
        }
        let Some(cls_off) = rd_u16(gdef, 4) else {
            return 0;
        };
        if cls_off == 0 {
            return 0;
        }
        class_def_value(gdef, cls_off as usize, glyph)
    }

    pub fn has_glyph_classes(&self) -> bool {
        let Some(gdef) = self.gdef.as_deref() else {
            return false;
        };
        rd_u16(gdef, 0) == Some(1) && rd_u16(gdef, 4).unwrap_or(0) != 0
    }

    pub fn has_substitution(&self) -> bool {
        self.gsub
            .as_deref()
            .is_some_and(|t| rd_u16(t, 0) == Some(1) && rd_u16(t, 8).unwrap_or(0) != 0)
    }

    pub fn has_positioning(&self) -> bool {
        self.gpos
            .as_deref()
            .is_some_and(|t| rd_u16(t, 0) == Some(1) && rd_u16(t, 8).unwrap_or(0) != 0)
    }
}

fn parse_cmap_table(cmap: &[u8]) -> BTreeMap<u32, u32> {
    let mut out = BTreeMap::new();
    let Some(num_sub) = rd_u16(cmap, 2) else {
        return out;
    };
    let mut best_fmt12: Option<usize> = None;
    let mut best_fmt4: Option<usize> = None;
    let mut best_fmt0: Option<usize> = None;

    for i in 0..(num_sub as usize) {
        let rec = 4 + i * 8;
        let Some(pid) = rd_u16(cmap, rec) else {
            break;
        };
        let Some(eid) = rd_u16(cmap, rec + 2) else {
            break;
        };
        let Some(off_u32) = rd_u32(cmap, rec + 4) else {
            break;
        };
        let off = off_u32 as usize;
        let Some(fmt) = rd_u16(cmap, off) else {
            continue;
        };
        let is_uni = pid == 0 || (pid == 3 && matches!(eid, 1 | 10));
        match fmt {
            12 if is_uni => best_fmt12 = Some(off),
            4 if is_uni || best_fmt4.is_none() => best_fmt4 = Some(off),
            0 if best_fmt0.is_none() => best_fmt0 = Some(off),
            _ => {}
        }
    }

    if let Some(off) = best_fmt12 {
        if let Some(n_groups) = rd_u32(cmap, off + 12) {
            for i in 0..(n_groups.min(65_536) as usize) {
                let g = off + 16 + i * 12;
                let (Some(s_cp), Some(e_cp), Some(s_gid)) =
                    (rd_u32(cmap, g), rd_u32(cmap, g + 4), rd_u32(cmap, g + 8))
                else {
                    break;
                };
                if e_cp >= s_cp && (e_cp - s_cp) <= 65_536 {
                    for cp in s_cp..=e_cp {
                        let gid = s_gid.wrapping_add(cp - s_cp);
                        if gid != 0 {
                            out.insert(cp, gid);
                        }
                    }
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    if let Some(off) = best_fmt4 {
        if let Some(seg_x2) = rd_u16(cmap, off + 6) {
            let seg_count = (seg_x2 / 2) as usize;
            let end_base = off + 14;
            let start_base = end_base + seg_count * 2 + 2;
            let delta_base = start_base + seg_count * 2;
            let range_base = delta_base + seg_count * 2;
            for s in 0..seg_count {
                let (Some(end_c), Some(start_c), Some(delta), Some(ro)) = (
                    rd_u16(cmap, end_base + s * 2),
                    rd_u16(cmap, start_base + s * 2),
                    rd_i16(cmap, delta_base + s * 2),
                    rd_u16(cmap, range_base + s * 2),
                ) else {
                    break;
                };
                if start_c == 0xFFFF && end_c == 0xFFFF {
                    break;
                }
                if end_c < start_c {
                    continue;
                }
                for cp in start_c..=end_c {
                    let gid = if ro == 0 {
                        (cp as i32 + delta as i32).rem_euclid(65536) as u32
                    } else {
                        let g_addr = (range_base + s * 2)
                            .saturating_add(ro as usize)
                            .saturating_add(((cp - start_c) as usize) * 2);
                        let raw_g = rd_u16(cmap, g_addr).unwrap_or(0);
                        if raw_g == 0 {
                            0
                        } else {
                            (raw_g as i32 + delta as i32).rem_euclid(65536) as u32
                        }
                    };
                    if gid != 0 {
                        out.insert(cp as u32, gid);
                    }
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    if let Some(off) = best_fmt0 {
        if let Some(arr) = cmap.get(off + 6..off + 6 + 256) {
            for (cp, &gid) in arr.iter().enumerate() {
                if gid != 0 {
                    out.insert(cp as u32, gid as u32);
                }
            }
        }
    }
    out
}

fn parse_kern_table(kern: &[u8]) -> BTreeMap<(u16, u16), i16> {
    let mut map = BTreeMap::new();
    if rd_u16(kern, 0) == Some(0) {
        let n_tables = rd_u16(kern, 2).unwrap_or(0) as usize;
        let mut off = 4usize;
        for _ in 0..n_tables {
            let (Some(len), Some(cov)) = (rd_u16(kern, off + 2), rd_u16(kern, off + 4)) else {
                break;
            };
            // Format 0 horizontal non-cross-stream
            if (cov >> 8) == 0 && (cov & 0x0001) != 0 && (cov & 0x0004) == 0 {
                if let Some(npairs) = rd_u16(kern, off + 6) {
                    for p in 0..(npairs as usize) {
                        let rec = off + 14 + p * 6;
                        if let (Some(l), Some(r), Some(v)) =
                            (rd_u16(kern, rec), rd_u16(kern, rec + 2), rd_i16(kern, rec + 4))
                        {
                            *map.entry((l, r)).or_insert(0) += v;
                        }
                    }
                }
            }
            if len < 6 {
                break;
            }
            off = off.saturating_add(len as usize);
        }
    }
    map
}

// ============================================================================
// Shaping Buffer & Feature Overrides
// ============================================================================

#[derive(Clone, Copy, Default, Debug)]
pub struct GlyphItem {
    pub codepoint: u32,
    pub mask: u32,
    pub cluster: u32,
    pub x_advance: i32,
    pub y_advance: i32,
    pub x_offset: i32,
    pub y_offset: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct FeatureSpec {
    pub tag: u32,
    pub value: u32,
    pub start: u32,
    pub end: u32,
}

const DEFAULT_ON_FEATURES: &[u32] = &[
    hb_tag(b'c', b'c', b'm', b'p'),
    hb_tag(b'l', b'o', b'c', b'l'),
    hb_tag(b'r', b'l', b'i', b'g'),
    hb_tag(b'c', b'a', b'l', b't'),
    hb_tag(b'l', b'i', b'g', b'a'),
    hb_tag(b'c', b'l', b'i', b'g'),
    hb_tag(b'k', b'e', b'r', b'n'),
    hb_tag(b'm', b'a', b'r', b'k'),
    hb_tag(b'm', b'k', b'm', b'k'),
];

fn feature_enabled_for_cluster(tag: u32, cluster: u32, overrides: &[FeatureSpec]) -> bool {
    let mut enabled = DEFAULT_ON_FEATURES.contains(&tag);
    for ov in overrides {
        if ov.tag == tag && cluster >= ov.start && cluster < ov.end {
            enabled = ov.value != 0;
        }
    }
    enabled
}

fn collect_active_lookups(
    entries: &[FeatureEntry],
    overrides: &[FeatureSpec],
) -> Vec<(u16, Vec<u32>)> {
    // Map lookup_index -> list of feature tags referencing it that are potentially enabled
    let mut map: BTreeMap<u16, Vec<u32>> = BTreeMap::new();
    for ent in entries {
        let maybe_on = DEFAULT_ON_FEATURES.contains(&ent.tag)
            || overrides.iter().any(|o| o.tag == ent.tag && o.value != 0);
        if maybe_on {
            for &lidx in &ent.lookups {
                let tags = map.entry(lidx).or_default();
                if !tags.contains(&ent.tag) {
                    tags.push(ent.tag);
                }
            }
        }
    }
    map.into_iter().collect()
}

fn lookup_allowed_at(tags: &[u32], cluster: u32, overrides: &[FeatureSpec]) -> bool {
    tags.iter()
        .any(|&t| feature_enabled_for_cluster(t, cluster, overrides))
}

#[inline]
pub fn scale_design(val: i32, scale: i32, upem: u32) -> i32 {
    if upem == 0 {
        return val;
    }
    let num = (val as i64) * (scale as i64);
    let den = upem as i64;
    let rounded = if num >= 0 {
        (num + den / 2) / den
    } else {
        (num - den / 2) / den
    };
    rounded as i32
}

fn apply_gsub_table(
    metrics: &OtFaceMetrics,
    gsub: &[u8],
    items: &mut Vec<GlyphItem>,
    overrides: &[FeatureSpec],
) {
    let (Some(lookup_list_off), entries) = parse_feature_list(gsub) else {
        return;
    };
    let Some(total_lookups) = rd_u16(gsub, lookup_list_off) else {
        return;
    };
    let active = collect_active_lookups(&entries, overrides);

    for (lidx, feat_tags) in active {
        if lidx >= total_lookups {
            continue;
        }
        let Some(loff_rel) = rd_u16(gsub, lookup_list_off + 2 + (lidx as usize) * 2) else {
            continue;
        };
        let loff = lookup_list_off + (loff_rel as usize);
        let (Some(ltype), Some(lflag), Some(sub_count)) =
            (rd_u16(gsub, loff), rd_u16(gsub, loff + 2), rd_u16(gsub, loff + 4))
        else {
            continue;
        };
        let ignore_marks = (lflag & 0x0008) != 0;

        let mut i = 0usize;
        while i < items.len() {
            if items[i].codepoint > u16::MAX as u32
                || !lookup_allowed_at(&feat_tags, items[i].cluster, overrides)
            {
                i += 1;
                continue;
            }
            if ignore_marks && metrics.glyph_class(items[i].codepoint as u16) == 3 {
                i += 1;
                continue;
            }

            let mut matched = false;
            for s in 0..(sub_count as usize) {
                let Some(soff_rel) = rd_u16(gsub, loff + 6 + s * 2) else {
                    break;
                };
                let mut actual_type = ltype;
                let mut soff = loff + (soff_rel as usize);
                if actual_type == 7 && rd_u16(gsub, soff) == Some(1) {
                    if let (Some(ext_t), Some(ext_off)) =
                        (rd_u16(gsub, soff + 2), rd_u32(gsub, soff + 4))
                    {
                        actual_type = ext_t;
                        soff = soff.saturating_add(ext_off as usize);
                    }
                }

                match actual_type {
                    1 => {
                        // Single Substitution Format 1 or 2
                        let (Some(fmt), Some(cov_rel)) =
                            (rd_u16(gsub, soff), rd_u16(gsub, soff + 2))
                        else {
                            continue;
                        };
                        let gid = items[i].codepoint as u16;
                        let Some(cov_idx) = coverage_index(gsub, soff + (cov_rel as usize), gid)
                        else {
                            continue;
                        };
                        if fmt == 1 {
                            if let Some(delta) = rd_i16(gsub, soff + 4) {
                                let new_g =
                                    ((gid as i32) + (delta as i32)).rem_euclid(65536) as u32;
                                items[i].codepoint = new_g;
                                matched = true;
                                break;
                            }
                        } else if fmt == 2 {
                            let count = rd_u16(gsub, soff + 4).unwrap_or(0) as usize;
                            if cov_idx < count {
                                if let Some(new_g) = rd_u16(gsub, soff + 6 + cov_idx * 2) {
                                    items[i].codepoint = new_g as u32;
                                    matched = true;
                                    break;
                                }
                            }
                        }
                    }
                    2 => {
                        // Multiple Substitution Format 1 (`1 -> N`)
                        if rd_u16(gsub, soff) != Some(1) {
                            continue;
                        }
                        let Some(cov_rel) = rd_u16(gsub, soff + 2) else {
                            continue;
                        };
                        let gid = items[i].codepoint as u16;
                        let Some(cov_idx) = coverage_index(gsub, soff + (cov_rel as usize), gid)
                        else {
                            continue;
                        };
                        let seq_count = rd_u16(gsub, soff + 4).unwrap_or(0) as usize;
                        if cov_idx < seq_count {
                            if let Some(seq_rel) = rd_u16(gsub, soff + 6 + cov_idx * 2) {
                                let seq_off = soff + (seq_rel as usize);
                                let g_count = rd_u16(gsub, seq_off).unwrap_or(0) as usize;
                                if g_count > 0 && g_count <= 16 {
                                    let base_item = items[i];
                                    let mut repl = Vec::with_capacity(g_count);
                                    for k in 0..g_count {
                                        if let Some(rg) = rd_u16(gsub, seq_off + 2 + k * 2) {
                                            let mut it = base_item;
                                            it.codepoint = rg as u32;
                                            repl.push(it);
                                        }
                                    }
                                    if repl.len() == g_count {
                                        items.splice(i..=i, repl);
                                        i += g_count;
                                        matched = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    4 => {
                        // Ligature Substitution Format 1 (`N -> 1`)
                        if rd_u16(gsub, soff) != Some(1) {
                            continue;
                        }
                        let Some(cov_rel) = rd_u16(gsub, soff + 2) else {
                            continue;
                        };
                        let gid = items[i].codepoint as u16;
                        let Some(cov_idx) = coverage_index(gsub, soff + (cov_rel as usize), gid)
                        else {
                            continue;
                        };
                        let set_count = rd_u16(gsub, soff + 4).unwrap_or(0) as usize;
                        if cov_idx >= set_count {
                            continue;
                        }
                        let Some(lset_rel) = rd_u16(gsub, soff + 6 + cov_idx * 2) else {
                            continue;
                        };
                        let lset_off = soff + (lset_rel as usize);
                        let lig_count = rd_u16(gsub, lset_off).unwrap_or(0) as usize;

                        for l in 0..lig_count {
                            let Some(lig_rel) = rd_u16(gsub, lset_off + 2 + l * 2) else {
                                break;
                            };
                            let lig_off = lset_off + (lig_rel as usize);
                            let (Some(lig_glyph), Some(comp_count_u16)) =
                                (rd_u16(gsub, lig_off), rd_u16(gsub, lig_off + 2))
                            else {
                                continue;
                            };
                            let comp_count = comp_count_u16 as usize;
                            if !(2..=16).contains(&comp_count) {
                                continue;
                            }
                            let mut comp_indices = Vec::with_capacity(comp_count);
                            comp_indices.push(i);
                            let mut probe = i + 1;
                            let mut ok = true;
                            for c in 1..comp_count {
                                while probe < items.len()
                                    && ignore_marks
                                    && items[probe].codepoint <= u16::MAX as u32
                                    && metrics.glyph_class(items[probe].codepoint as u16) == 3
                                {
                                    probe += 1;
                                }
                                let Some(want_g) = rd_u16(gsub, lig_off + 4 + (c - 1) * 2) else {
                                    ok = false;
                                    break;
                                };
                                if probe >= items.len()
                                    || items[probe].codepoint != (want_g as u32)
                                    || !lookup_allowed_at(
                                        &feat_tags,
                                        items[probe].cluster,
                                        overrides,
                                    )
                                {
                                    ok = false;
                                    break;
                                }
                                comp_indices.push(probe);
                                probe += 1;
                            }
                            if ok {
                                let merged_cluster = comp_indices
                                    .iter()
                                    .map(|&idx| items[idx].cluster)
                                    .min()
                                    .unwrap_or(items[i].cluster);
                                items[i].codepoint = lig_glyph as u32;
                                items[i].cluster = merged_cluster;
                                for &rem_idx in comp_indices[1..].iter().rev() {
                                    items.remove(rem_idx);
                                }
                                matched = true;
                                break;
                            }
                        }
                        if matched {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if !matched || ltype != 2 {
                i += 1;
            }
        }
    }
}

fn apply_gpos_table(
    metrics: &OtFaceMetrics,
    gpos: &[u8],
    items: &mut [GlyphItem],
    x_scale: i32,
    y_scale: i32,
    overrides: &[FeatureSpec],
) -> bool {
    let (Some(lookup_list_off), entries) = parse_feature_list(gpos) else {
        return false;
    };
    let Some(total_lookups) = rd_u16(gpos, lookup_list_off) else {
        return false;
    };
    let active = collect_active_lookups(&entries, overrides);
    let mut applied_kern = false;

    let add_adj = |it: &mut GlyphItem, adj: ValueAdj| {
        it.x_offset += scale_design(adj.x_placement, x_scale, metrics.upem);
        it.y_offset += scale_design(adj.y_placement, y_scale, metrics.upem);
        it.x_advance += scale_design(adj.x_advance, x_scale, metrics.upem);
        it.y_advance += scale_design(adj.y_advance, y_scale, metrics.upem);
    };

    for (lidx, feat_tags) in active {
        if lidx >= total_lookups {
            continue;
        }
        if feat_tags.contains(&hb_tag(b'k', b'e', b'r', b'n')) {
            applied_kern = true;
        }
        let Some(loff_rel) = rd_u16(gpos, lookup_list_off + 2 + (lidx as usize) * 2) else {
            continue;
        };
        let loff = lookup_list_off + (loff_rel as usize);
        let (Some(ltype), Some(lflag), Some(sub_count)) =
            (rd_u16(gpos, loff), rd_u16(gpos, loff + 2), rd_u16(gpos, loff + 4))
        else {
            continue;
        };
        let ignore_marks = (lflag & 0x0008) != 0;

        let mut i = 0usize;
        while i < items.len() {
            if items[i].codepoint > u16::MAX as u32
                || !lookup_allowed_at(&feat_tags, items[i].cluster, overrides)
            {
                i += 1;
                continue;
            }

            let mut step = 1usize;
            for s in 0..(sub_count as usize) {
                let Some(soff_rel) = rd_u16(gpos, loff + 6 + s * 2) else {
                    break;
                };
                let mut actual_type = ltype;
                let mut soff = loff + (soff_rel as usize);
                if actual_type == 9 && rd_u16(gpos, soff) == Some(1) {
                    if let (Some(ext_t), Some(ext_off)) =
                        (rd_u16(gpos, soff + 2), rd_u32(gpos, soff + 4))
                    {
                        actual_type = ext_t;
                        soff = soff.saturating_add(ext_off as usize);
                    }
                }

                match actual_type {
                    1 => {
                        // Single Adjustment Positioning Format 1 or 2
                        let (Some(fmt), Some(cov_rel), Some(vfmt)) = (
                            rd_u16(gpos, soff),
                            rd_u16(gpos, soff + 2),
                            rd_u16(gpos, soff + 4),
                        ) else {
                            continue;
                        };
                        let gid = items[i].codepoint as u16;
                        let Some(cov_idx) = coverage_index(gpos, soff + (cov_rel as usize), gid)
                        else {
                            continue;
                        };
                        if fmt == 1 {
                            if let Some(adj) = read_value_record(gpos, soff + 6, vfmt) {
                                add_adj(&mut items[i], adj);
                                break;
                            }
                        } else if fmt == 2 {
                            let vcount = rd_u16(gpos, soff + 6).unwrap_or(0) as usize;
                            let vlen = value_record_byte_len(vfmt);
                            if cov_idx < vcount {
                                if let Some(adj) =
                                    read_value_record(gpos, soff + 8 + cov_idx * vlen, vfmt)
                                {
                                    add_adj(&mut items[i], adj);
                                    break;
                                }
                            }
                        }
                    }
                    2 => {
                        // Pair Adjustment Positioning Format 1 or 2
                        if ignore_marks && metrics.glyph_class(items[i].codepoint as u16) == 3 {
                            break;
                        }
                        let mut next_idx = i + 1;
                        while next_idx < items.len()
                            && ignore_marks
                            && items[next_idx].codepoint <= u16::MAX as u32
                            && metrics.glyph_class(items[next_idx].codepoint as u16) == 3
                        {
                            next_idx += 1;
                        }
                        if next_idx >= items.len() || items[next_idx].codepoint > u16::MAX as u32 {
                            break;
                        }
                        let (Some(fmt), Some(cov_rel), Some(vf1), Some(vf2)) = (
                            rd_u16(gpos, soff),
                            rd_u16(gpos, soff + 2),
                            rd_u16(gpos, soff + 4),
                            rd_u16(gpos, soff + 6),
                        ) else {
                            continue;
                        };
                        let g1 = items[i].codepoint as u16;
                        let g2 = items[next_idx].codepoint as u16;
                        if coverage_index(gpos, soff + (cov_rel as usize), g1).is_none() {
                            continue;
                        }
                        let len1 = value_record_byte_len(vf1);
                        let len2 = value_record_byte_len(vf2);

                        if fmt == 1 {
                            let Some(cov_idx) =
                                coverage_index(gpos, soff + (cov_rel as usize), g1)
                            else {
                                continue;
                            };
                            let pset_count = rd_u16(gpos, soff + 8).unwrap_or(0) as usize;
                            if cov_idx >= pset_count {
                                continue;
                            }
                            let Some(pset_rel) = rd_u16(gpos, soff + 10 + cov_idx * 2) else {
                                continue;
                            };
                            let pset_off = soff + (pset_rel as usize);
                            let pv_count = rd_u16(gpos, pset_off).unwrap_or(0) as usize;
                            let stride = 2 + len1 + len2;
                            let mut hit = false;
                            for p in 0..pv_count {
                                let rec = pset_off + 2 + p * stride;
                                if rd_u16(gpos, rec) == Some(g2) {
                                    if let Some(a1) = read_value_record(gpos, rec + 2, vf1) {
                                        add_adj(&mut items[i], a1);
                                    }
                                    if let Some(a2) = read_value_record(gpos, rec + 2 + len1, vf2) {
                                        add_adj(&mut items[next_idx], a2);
                                    }
                                    if vf2 != 0 {
                                        step = next_idx - i + 1;
                                    }
                                    hit = true;
                                    break;
                                }
                            }
                            if hit {
                                break;
                            }
                        } else if fmt == 2 {
                            let (
                                Some(cd1_rel),
                                Some(cd2_rel),
                                Some(c1_count),
                                Some(c2_count),
                            ) = (
                                rd_u16(gpos, soff + 8),
                                rd_u16(gpos, soff + 10),
                                rd_u16(gpos, soff + 12),
                                rd_u16(gpos, soff + 14),
                            ) else {
                                continue;
                            };
                            let c1 = class_def_value(gpos, soff + (cd1_rel as usize), g1);
                            let c2 = class_def_value(gpos, soff + (cd2_rel as usize), g2);
                            if c1 < c1_count && c2 < c2_count {
                                let pair_len = len1 + len2;
                                let rec = soff
                                    + 16
                                    + ((c1 as usize) * (c2_count as usize) + (c2 as usize))
                                        * pair_len;
                                if let Some(a1) = read_value_record(gpos, rec, vf1) {
                                    add_adj(&mut items[i], a1);
                                }
                                if let Some(a2) = read_value_record(gpos, rec + len1, vf2) {
                                    add_adj(&mut items[next_idx], a2);
                                }
                                if vf2 != 0 {
                                    step = next_idx - i + 1;
                                }
                                break;
                            }
                        }
                    }
                    4 => {
                        // Mark-to-Base Attachment Format 1
                        if rd_u16(gpos, soff) != Some(1) || i == 0 {
                            continue;
                        }
                        let (
                            Some(mcov_rel),
                            Some(bcov_rel),
                            Some(mclass_count),
                            Some(marr_rel),
                            Some(barr_rel),
                        ) = (
                            rd_u16(gpos, soff + 2),
                            rd_u16(gpos, soff + 4),
                            rd_u16(gpos, soff + 6),
                            rd_u16(gpos, soff + 8),
                            rd_u16(gpos, soff + 10),
                        ) else {
                            continue;
                        };
                        let mgid = items[i].codepoint as u16;
                        let Some(mark_idx) =
                            coverage_index(gpos, soff + (mcov_rel as usize), mgid)
                        else {
                            continue;
                        };
                        // Find preceding base glyph
                        let mut base_pos: Option<(usize, usize)> = None;
                        for b in (0..i).rev() {
                            if items[b].codepoint <= u16::MAX as u32 {
                                if let Some(bidx) = coverage_index(
                                    gpos,
                                    soff + (bcov_rel as usize),
                                    items[b].codepoint as u16,
                                ) {
                                    base_pos = Some((b, bidx));
                                    break;
                                }
                            }
                        }
                        let Some((base_i, base_cov_idx)) = base_pos else {
                            continue;
                        };
                        let marr_off = soff + (marr_rel as usize);
                        let barr_off = soff + (barr_rel as usize);
                        if mark_idx >= (rd_u16(gpos, marr_off).unwrap_or(0) as usize)
                            || base_cov_idx >= (rd_u16(gpos, barr_off).unwrap_or(0) as usize)
                        {
                            continue;
                        }
                        let mrec = marr_off + 2 + mark_idx * 4;
                        let (Some(mcls), Some(manchor_rel)) =
                            (rd_u16(gpos, mrec), rd_u16(gpos, mrec + 2))
                        else {
                            continue;
                        };
                        if mcls >= mclass_count || manchor_rel == 0 {
                            continue;
                        }
                        let brec_anchor_slot = barr_off
                            + 2
                            + (base_cov_idx * (mclass_count as usize) + (mcls as usize)) * 2;
                        let Some(banchor_rel) = rd_u16(gpos, brec_anchor_slot) else {
                            continue;
                        };
                        if banchor_rel == 0 {
                            continue;
                        }
                        let (Some((mx, my)), Some((bx, by))) = (
                            read_anchor_xy(gpos, marr_off + (manchor_rel as usize)),
                            read_anchor_xy(gpos, barr_off + (banchor_rel as usize)),
                        ) else {
                            continue;
                        };
                        let mut span_adv = 0i32;
                        for item in &items[base_i..i] {
                            span_adv += item.x_advance;
                        }
                        items[i].x_advance = 0;
                        items[i].x_offset = items[base_i].x_offset - span_adv
                            + scale_design(bx - mx, x_scale, metrics.upem);
                        items[i].y_offset = items[base_i].y_offset
                            + scale_design(by - my, y_scale, metrics.upem);
                        break;
                    }
                    _ => {}
                }
            }
            i += step;
        }
    }
    applied_kern
}

pub fn shape_items(
    metrics: &OtFaceMetrics,
    items: &mut Vec<GlyphItem>,
    direction: u32,
    x_scale: i32,
    y_scale: i32,
    features: &[FeatureSpec],
    content_is_unicode: bool,
) {
    let is_rtl = direction == HB_DIRECTION_RTL;

    if content_is_unicode {
        for it in items.iter_mut() {
            let cp = if is_rtl {
                mirror_codepoint(it.codepoint)
            } else {
                it.codepoint
            };
            it.codepoint = metrics.cmap.get(&cp).copied().unwrap_or(0);
        }
    }

    if let Some(gsub) = metrics.gsub.as_deref() {
        apply_gsub_table(metrics, gsub, items, features);
    }

    for it in items.iter_mut() {
        let g = it.codepoint;
        let is_mark = g <= u16::MAX as u32 && metrics.glyph_class(g as u16) == 3;
        let raw_adv = if is_mark {
            0
        } else {
            metrics.unscaled_h_advance(g)
        };
        it.x_advance = scale_design(raw_adv, x_scale, metrics.upem);
        it.y_advance = 0;
        it.x_offset = 0;
        it.y_offset = 0;
    }

    let mut gpos_handled_kern = false;
    if let Some(gpos) = metrics.gpos.as_deref() {
        gpos_handled_kern = apply_gpos_table(metrics, gpos, items, x_scale, y_scale, features);
    }

    // Legacy `kern` table fallback when `GPOS` did not handle `kern`
    if !gpos_handled_kern && !metrics.kern_pairs.is_empty() && items.len() >= 2 {
        for idx in 0..(items.len() - 1) {
            if !feature_enabled_for_cluster(
                hb_tag(b'k', b'e', b'r', b'n'),
                items[idx].cluster,
                features,
            ) {
                continue;
            }
            let l = items[idx].codepoint;
            let r = items[idx + 1].codepoint;
            if l <= u16::MAX as u32 && r <= u16::MAX as u32 {
                if let Some(&kv) = metrics.kern_pairs.get(&(l as u16, r as u16)) {
                    items[idx].x_advance += scale_design(kv as i32, x_scale, metrics.upem);
                }
            }
        }
    }

    // Visual buffer order: reverse glyphs for right-to-left segments (`HB_DIRECTION_RTL`)
    if is_rtl {
        items.reverse();
    }
}
