#![forbid(unsafe_code)]
//! Safe `#![no_std]` + `alloc` TrueType (`sfnt` / `ttcf`) outline parser for `ports/skia`
//! (`264-LBD-0002`), turning `SkTypeface` font bytes and HarfBuzz-shaped `(glyph_id, x, y)` runs
//! directly into `VectorPath` contours for anti-aliased CPU rasterization.

use alloc::vec::Vec;
use crate::raster::VectorPath;

#[derive(Clone, Debug)]
pub struct TtfFont {
    data: Vec<u8>,
    pub units_per_em: u16,
    pub ascent: i16,
    pub descent: i16,
    pub line_gap: i16,
    pub num_glyphs: u16,
    index_to_loc_format: i16,
    num_h_metrics: u16,
    loca_offset: usize,
    loca_len: usize,
    glyf_offset: usize,
    glyf_len: usize,
    hmtx_offset: usize,
    hmtx_len: usize,
    cmap_offset: usize,
    cmap_len: usize,
}

#[inline]
fn rd_u16(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

#[inline]
fn rd_i16(b: &[u8], off: usize) -> Option<i16> {
    rd_u16(b, off).map(|v| v as i16)
}

#[inline]
fn rd_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

impl TtfFont {
    pub fn parse(bytes: &[u8], collection_index: u32) -> Option<Self> {
        if bytes.len() < 12 {
            return None;
        }
        let dir_offset = if &bytes[0..4] == b"ttcf" {
            let num_fonts = rd_u32(bytes, 8)?;
            if collection_index >= num_fonts {
                return None;
            }
            let off_pos = 12usize.checked_add((collection_index as usize).checked_mul(4)?)?;
            rd_u32(bytes, off_pos)? as usize
        } else {
            0usize
        };

        let sfnt_ver = rd_u32(bytes, dir_offset)?;
        // Accept TrueType (0x00010000), Apple 'true' (0x74727565), or OTTO ('OTTO' = 0x4F54544F).
        if sfnt_ver != 0x0001_0000 && sfnt_ver != 0x7472_7565 && sfnt_ver != 0x4F54_544F {
            return None;
        }
        let num_tables = rd_u16(bytes, dir_offset + 4)? as usize;
        let records_base = dir_offset.checked_add(12)?;

        let mut head = None;
        let mut maxp = None;
        let mut hhea = None;
        let mut hmtx = (0usize, 0usize);
        let mut loca = (0usize, 0usize);
        let mut glyf = (0usize, 0usize);
        let mut cmap = (0usize, 0usize);

        for i in 0..num_tables {
            let rec = records_base.checked_add(i.checked_mul(16)?)?;
            let tag = bytes.get(rec..rec + 4)?;
            let off = rd_u32(bytes, rec + 8)? as usize;
            let len = rd_u32(bytes, rec + 12)? as usize;
            if off.checked_add(len)? > bytes.len() {
                continue;
            }
            match tag {
                b"head" => head = Some((off, len)),
                b"maxp" => maxp = Some((off, len)),
                b"hhea" => hhea = Some((off, len)),
                b"hmtx" => hmtx = (off, len),
                b"loca" => loca = (off, len),
                b"glyf" => glyf = (off, len),
                b"cmap" => cmap = (off, len),
                _ => {}
            }
        }

        let (head_off, head_len) = head?;
        if head_len < 54 {
            return None;
        }
        let units_per_em = rd_u16(bytes, head_off + 18)?.max(16);
        let index_to_loc_format = rd_i16(bytes, head_off + 50)?;

        let num_glyphs = if let Some((maxp_off, maxp_len)) = maxp {
            if maxp_len >= 6 { rd_u16(bytes, maxp_off + 4)? } else { 0 }
        } else {
            0
        };

        let (ascent, descent, line_gap, num_h_metrics) = if let Some((hhea_off, hhea_len)) = hhea {
            if hhea_len >= 36 {
                (
                    rd_i16(bytes, hhea_off + 4)?,
                    rd_i16(bytes, hhea_off + 6)?,
                    rd_i16(bytes, hhea_off + 8)?,
                    rd_u16(bytes, hhea_off + 34)?,
                )
            } else {
                ((units_per_em as i16 * 4) / 5, -(units_per_em as i16) / 5, 0, 0)
            }
        } else {
            ((units_per_em as i16 * 4) / 5, -(units_per_em as i16) / 5, 0, 0)
        };

        Some(Self {
            data: bytes.to_vec(),
            units_per_em,
            ascent,
            descent,
            line_gap,
            num_glyphs,
            index_to_loc_format,
            num_h_metrics,
            loca_offset: loca.0,
            loca_len: loca.1,
            glyf_offset: glyf.0,
            glyf_len: glyf.1,
            hmtx_offset: hmtx.0,
            hmtx_len: hmtx.1,
            cmap_offset: cmap.0,
            cmap_len: cmap.1,
        })
    }

    pub fn has_glyf_outlines(&self) -> bool {
        self.glyf_len > 0 && self.loca_len > 0 && self.num_glyphs > 0
    }

    pub fn advance_width(&self, glyph_id: u16) -> u16 {
        if self.hmtx_len < 4 || self.num_h_metrics == 0 {
            return self.units_per_em / 2;
        }
        let idx = glyph_id.min(self.num_h_metrics.saturating_sub(1)) as usize;
        let pos = self.hmtx_offset + idx * 4;
        if pos + 2 <= self.hmtx_offset + self.hmtx_len {
            rd_u16(&self.data, pos).unwrap_or(self.units_per_em / 2)
        } else {
            self.units_per_em / 2
        }
    }

    pub fn cmap_glyph_id(&self, codepoint: u32) -> u16 {
        if self.cmap_len < 4 {
            return 0;
        }
        let base = self.cmap_offset;
        let end = base + self.cmap_len;
        let Some(num_sub) = rd_u16(&self.data, base + 2) else {
            return 0;
        };
        let mut fmt12_off = None;
        let mut fmt4_off = None;
        for i in 0..(num_sub as usize) {
            let rec = base + 4 + i * 8;
            if rec + 8 > end {
                break;
            }
            let platform = rd_u16(&self.data, rec).unwrap_or(0);
            let encoding = rd_u16(&self.data, rec + 2).unwrap_or(0);
            let sub_rel = rd_u32(&self.data, rec + 4).unwrap_or(0) as usize;
            let sub = base + sub_rel;
            if sub + 4 > end {
                continue;
            }
            let fmt = rd_u16(&self.data, sub).unwrap_or(0);
            if (platform == 0 || (platform == 3 && (encoding == 1 || encoding == 10))) && fmt == 12 {
                fmt12_off = Some(sub);
            } else if (platform == 0 || (platform == 3 && encoding == 1)) && fmt == 4 && fmt4_off.is_none() {
                fmt4_off = Some(sub);
            }
        }
        if let Some(sub) = fmt12_off {
            if let Some(gid) = self.lookup_cmap12(sub, end, codepoint) {
                return gid;
            }
        }
        if let Some(sub) = fmt4_off {
            if codepoint <= 0xFFFF {
                if let Some(gid) = self.lookup_cmap4(sub, end, codepoint as u16) {
                    return gid;
                }
            }
        }
        0
    }

    fn lookup_cmap12(&self, sub: usize, end: usize, cp: u32) -> Option<u16> {
        if sub + 16 > end {
            return None;
        }
        let n_groups = rd_u32(&self.data, sub + 12)? as usize;
        for i in 0..n_groups {
            let g = sub + 16 + i * 12;
            if g + 12 > end {
                break;
            }
            let start_cp = rd_u32(&self.data, g)?;
            let end_cp = rd_u32(&self.data, g + 4)?;
            let start_gid = rd_u32(&self.data, g + 8)?;
            if cp >= start_cp && cp <= end_cp {
                return u16::try_from(start_gid + (cp - start_cp)).ok();
            }
        }
        Some(0)
    }

    fn lookup_cmap4(&self, sub: usize, end: usize, cp: u16) -> Option<u16> {
        if sub + 14 > end {
            return None;
        }
        let seg_count_x2 = rd_u16(&self.data, sub + 6)? as usize;
        let seg_count = seg_count_x2 / 2;
        let end_codes = sub + 14;
        let start_codes = end_codes.checked_add(seg_count_x2 + 2)?;
        let id_deltas = start_codes.checked_add(seg_count_x2)?;
        let id_range_offsets = id_deltas.checked_add(seg_count_x2)?;
        if id_range_offsets.checked_add(seg_count_x2)? > end {
            return None;
        }
        for i in 0..seg_count {
            let end_c = rd_u16(&self.data, end_codes + i * 2)?;
            if cp > end_c {
                continue;
            }
            let start_c = rd_u16(&self.data, start_codes + i * 2)?;
            if cp < start_c {
                return Some(0);
            }
            let delta = rd_i16(&self.data, id_deltas + i * 2)? as i32;
            let ro_pos = id_range_offsets + i * 2;
            let ro = rd_u16(&self.data, ro_pos)? as usize;
            if ro == 0 {
                return Some(((cp as i32 + delta) & 0xFFFF) as u16);
            }
            let glyph_pos = ro_pos
                .checked_add(ro)?
                .checked_add(((cp - start_c) as usize) * 2)?;
            if glyph_pos + 2 > end {
                return Some(0);
            }
            let gid = rd_u16(&self.data, glyph_pos)?;
            if gid == 0 {
                return Some(0);
            }
            return Some(((gid as i32 + delta) & 0xFFFF) as u16);
        }
        Some(0)
    }

    fn glyph_slice(&self, glyph_id: u16) -> Option<&[u8]> {
        if !self.has_glyf_outlines() || glyph_id >= self.num_glyphs {
            return None;
        }
        let idx = glyph_id as usize;
        let (g0, g1) = if self.index_to_loc_format == 0 {
            let p = self.loca_offset.checked_add(idx.checked_mul(2)?)?;
            if p + 4 > self.loca_offset + self.loca_len {
                return None;
            }
            (
                (rd_u16(&self.data, p)? as usize) * 2,
                (rd_u16(&self.data, p + 2)? as usize) * 2,
            )
        } else {
            let p = self.loca_offset.checked_add(idx.checked_mul(4)?)?;
            if p + 8 > self.loca_offset + self.loca_len {
                return None;
            }
            (
                rd_u32(&self.data, p)? as usize,
                rd_u32(&self.data, p + 4)? as usize,
            )
        };
        if g1 <= g0 || g1 > self.glyf_len {
            return None;
        }
        self.data.get(self.glyf_offset + g0..self.glyf_offset + g1)
    }

    /// Append glyph outline contours in pixel space onto `out`, where `(base_x, base_y)` is the
    /// glyph's baseline origin in canvas space and `size_px` is the font pixel size.
    pub fn append_glyph_outline(
        &self,
        glyph_id: u16,
        base_x: f32,
        base_y: f32,
        size_px: f32,
        skew_x: f32,
        out: &mut VectorPath,
    ) -> bool {
        if !self.has_glyf_outlines() || size_px <= 0.0 {
            return false;
        }
        let scale = size_px / (self.units_per_em as f32);
        // Font units (+Y up) -> pixel space (+Y down), with optional oblique skew_x.
        let xform = [scale, skew_x * scale, 0.0, -scale, base_x, base_y];
        self.append_glyph_recursive(glyph_id, &xform, 0, out)
    }

    fn append_glyph_recursive(
        &self,
        glyph_id: u16,
        m: &[f32; 6], // [a, b_yx_in_x, c_xy_in_y, d, tx, ty]: x' = a*x + b*y + tx, y' = c*x + d*y + ty
        depth: u8,
        out: &mut VectorPath,
    ) -> bool {
        if depth > 8 {
            return false;
        }
        let Some(g) = self.glyph_slice(glyph_id) else {
            return true; // Valid empty space glyph (e.g. U+0020)
        };
        if g.len() < 10 {
            return true;
        }
        let Some(num_contours) = rd_i16(g, 0) else {
            return false;
        };
        if num_contours == 0 {
            return true;
        }
        if num_contours > 0 {
            self.append_simple_glyph(g, num_contours as usize, m, out)
        } else {
            self.append_composite_glyph(g, m, depth, out)
        }
    }

    fn append_simple_glyph(
        &self,
        g: &[u8],
        num_contours: usize,
        m: &[f32; 6],
        out: &mut VectorPath,
    ) -> bool {
        let end_pts_base = 10usize;
        let end_pts_after = match end_pts_base.checked_add(num_contours.saturating_mul(2)) {
            Some(v) if v + 2 <= g.len() => v,
            _ => return false,
        };
        let mut contour_ends = Vec::with_capacity(num_contours);
        let mut last_pt = 0usize;
        for i in 0..num_contours {
            let Some(ep) = rd_u16(g, end_pts_base + i * 2) else {
                return false;
            };
            let ep_u = ep as usize;
            if i > 0 && ep_u < last_pt {
                return false;
            }
            last_pt = ep_u;
            contour_ends.push(ep_u);
        }
        let num_points = last_pt + 1;
        if num_points > 16384 {
            return false;
        }
        let Some(insn_len) = rd_u16(g, end_pts_after) else {
            return false;
        };
        let mut cur = match (end_pts_after + 2).checked_add(insn_len as usize) {
            Some(v) if v <= g.len() => v,
            _ => return false,
        };

        let mut flags = Vec::with_capacity(num_points);
        while flags.len() < num_points {
            let Some(&fl) = g.get(cur) else {
                return false;
            };
            cur += 1;
            flags.push(fl);
            if (fl & 0x08) != 0 {
                let Some(&rep) = g.get(cur) else {
                    return false;
                };
                cur += 1;
                for _ in 0..(rep as usize) {
                    if flags.len() >= num_points {
                        break;
                    }
                    flags.push(fl);
                }
            }
        }

        let mut xs = Vec::with_capacity(num_points);
        let mut x_acc: i32 = 0;
        for &fl in &flags {
            if (fl & 0x02) != 0 {
                let Some(&dx) = g.get(cur) else {
                    return false;
                };
                cur += 1;
                if (fl & 0x10) != 0 {
                    x_acc += i32::from(dx);
                } else {
                    x_acc -= i32::from(dx);
                }
            } else if (fl & 0x10) == 0 {
                let Some(dx) = rd_i16(g, cur) else {
                    return false;
                };
                cur += 2;
                x_acc += i32::from(dx);
            }
            xs.push(x_acc as f32);
        }

        let mut ys = Vec::with_capacity(num_points);
        let mut y_acc: i32 = 0;
        for &fl in &flags {
            if (fl & 0x04) != 0 {
                let Some(&dy) = g.get(cur) else {
                    return false;
                };
                cur += 1;
                if (fl & 0x20) != 0 {
                    y_acc += i32::from(dy);
                } else {
                    y_acc -= i32::from(dy);
                }
            } else if (fl & 0x20) == 0 {
                let Some(dy) = rd_i16(g, cur) else {
                    return false;
                };
                cur += 2;
                y_acc += i32::from(dy);
            }
            ys.push(y_acc as f32);
        }

        let map = |fx: f32, fy: f32| -> (f32, f32) {
            (
                m[0] * fx + m[1] * fy + m[4],
                m[2] * fx + m[3] * fy + m[5],
            )
        };

        let mut start_idx = 0usize;
        for &end_idx in &contour_ends {
            if end_idx >= num_points || end_idx < start_idx {
                break;
            }
            let count = end_idx - start_idx + 1;
            if count >= 2 {
                let pt = |k: usize| -> ((f32, f32), bool) {
                    let idx = start_idx + (k % count);
                    (map(xs[idx], ys[idx]), (flags[idx] & 0x01) != 0)
                };
                let (p0, on0) = pt(0);
                let (p_last, on_last) = pt(count - 1);
                let (start_pt, mut idx_k) = if on0 {
                    (p0, 1usize)
                } else if on_last {
                    (p_last, 0usize)
                } else {
                    (
                        (0.5 * (p_last.0 + p0.0), 0.5 * (p_last.1 + p0.1)),
                        0usize,
                    )
                };
                out.move_to(start_pt.0, start_pt.1);

                while idx_k < count {
                    let (pk, on_k) = pt(idx_k);
                    if on_k {
                        out.line_to(pk.0, pk.1);
                        idx_k += 1;
                    } else {
                        let (p_next, on_next) = pt(idx_k + 1);
                        if on_next {
                            out.quad_to(pk.0, pk.1, p_next.0, p_next.1);
                            idx_k += 2;
                        } else {
                            let mid = (0.5 * (pk.0 + p_next.0), 0.5 * (pk.1 + p_next.1));
                            out.quad_to(pk.0, pk.1, mid.0, mid.1);
                            idx_k += 1;
                        }
                    }
                }
                out.close();
            }
            start_idx = end_idx + 1;
        }
        true
    }

    fn append_composite_glyph(
        &self,
        g: &[u8],
        m: &[f32; 6],
        depth: u8,
        out: &mut VectorPath,
    ) -> bool {
        const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
        const ARGS_ARE_XY_VALUES: u16 = 0x0002;
        const WE_HAVE_A_SCALE: u16 = 0x0008;
        const MORE_COMPONENTS: u16 = 0x0020;
        const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
        const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;

        let mut cur = 10usize;
        loop {
            if cur + 4 > g.len() {
                break;
            }
            let Some(flags) = rd_u16(g, cur) else {
                return false;
            };
            let Some(comp_gid) = rd_u16(g, cur + 2) else {
                return false;
            };
            cur += 4;

            let (dx, dy) = if (flags & ARG_1_AND_2_ARE_WORDS) != 0 {
                let (Some(a1), Some(a2)) = (rd_i16(g, cur), rd_i16(g, cur + 2)) else {
                    return false;
                };
                cur += 4;
                if (flags & ARGS_ARE_XY_VALUES) != 0 {
                    (a1 as f32, a2 as f32)
                } else {
                    (0.0, 0.0)
                }
            } else {
                let (Some(&a1), Some(&a2)) = (g.get(cur), g.get(cur + 1)) else {
                    return false;
                };
                cur += 2;
                if (flags & ARGS_ARE_XY_VALUES) != 0 {
                    ((a1 as i8) as f32, (a2 as i8) as f32)
                } else {
                    (0.0, 0.0)
                }
            };

            let (mut xx, mut xy, mut yx, mut yy) = (1.0f32, 0.0f32, 0.0f32, 1.0f32);
            if (flags & WE_HAVE_A_SCALE) != 0 {
                let Some(s) = rd_i16(g, cur) else {
                    return false;
                };
                cur += 2;
                let sf = (s as f32) / 16384.0;
                xx = sf;
                yy = sf;
            } else if (flags & WE_HAVE_AN_X_AND_Y_SCALE) != 0 {
                let (Some(sx), Some(sy)) = (rd_i16(g, cur), rd_i16(g, cur + 2)) else {
                    return false;
                };
                cur += 4;
                xx = (sx as f32) / 16384.0;
                yy = (sy as f32) / 16384.0;
            } else if (flags & WE_HAVE_A_TWO_BY_TWO) != 0 {
                let (Some(s00), Some(s01), Some(s10), Some(s11)) = (
                    rd_i16(g, cur),
                    rd_i16(g, cur + 2),
                    rd_i16(g, cur + 4),
                    rd_i16(g, cur + 6),
                ) else {
                    return false;
                };
                cur += 8;
                xx = (s00 as f32) / 16384.0;
                yx = (s01 as f32) / 16384.0; // TrueType 2x2 maps x' = s00*x + s10*y, y' = s01*x + s11*y
                xy = (s10 as f32) / 16384.0;
                yy = (s11 as f32) / 16384.0;
            }

            // Compose parent transform `m` with child `(xx, xy, yx, yy, dx, dy)`:
            // child: xc = xx*x + xy*y + dx, yc = yx*x + yy*y + dy
            // parent: xp = m0*xc + m1*yc + m4, yp = m2*xc + m3*yc + m5
            let child_m = [
                m[0] * xx + m[1] * yx,
                m[0] * xy + m[1] * yy,
                m[2] * xx + m[3] * yx,
                m[2] * xy + m[3] * yy,
                m[0] * dx + m[1] * dy + m[4],
                m[2] * dx + m[3] * dy + m[5],
            ];
            let _ = self.append_glyph_recursive(comp_gid, &child_m, depth + 1, out);

            if (flags & MORE_COMPONENTS) == 0 {
                break;
            }
        }
        true
    }
}
