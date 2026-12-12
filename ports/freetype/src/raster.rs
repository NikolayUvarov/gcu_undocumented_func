//! `#![forbid(unsafe_code)]` quadratic/cubic outline decomposition and exact analytic signed-area scanline
//! coverage rasterizer (`FT_PIXEL_MODE_GRAY` 256-level AA and `FT_PIXEL_MODE_MONO` 1-bit)
//! (`ports/freetype/`, 650-DEV-0011).
#![forbid(unsafe_code)]

use alloc::vec;
use alloc::vec::Vec;
use super::sfnt::OutlinePoint;

pub const CURVE_TAG_CONIC: u8 = 0x00;
pub const CURVE_TAG_ON: u8 = 0x01;
pub const CURVE_TAG_CUBIC: u8 = 0x02;

#[derive(Clone, Copy, Debug)]
pub enum OutlineStep {
    MoveTo(i64, i64),
    LineTo(i64, i64),
    ConicTo(i64, i64, i64, i64),
    CubicTo(i64, i64, i64, i64, i64, i64),
}

pub struct RasterBitmap {
    pub width: u32,
    pub rows: u32,
    pub pitch: i32,
    pub left: i32,
    pub top: i32,
    pub monochrome: bool,
    pub buffer: Vec<u8>,
}

/// Walks an `FT_Outline`-style `(points, tags, contour_ends)` slice (with `shift` & `delta` applied), emitting exact
/// `MoveTo`, `LineTo`, `ConicTo` (including implicit midpoints between consecutive off-curve conic points!), and
/// `CubicTo` steps matching `FT_Outline_Decompose`.
pub fn decompose_outline_steps(
    points: &[(i64, i64)],
    tags: &[u8],
    contour_ends: &[i16],
    shift: u32,
    delta: i64,
) -> Result<Vec<OutlineStep>, ()> {
    let xform = |v: i64| -> i64 { (v << shift) - delta };
    let mut steps = Vec::new();
    let mut first = 0usize;

    for &end_raw in contour_ends {
        if end_raw < 0 {
            return Err(());
        }
        let last = end_raw as usize;
        if last >= points.len() || last >= tags.len() || first > last {
            return Err(());
        }
        if first == last {
            first = last + 1;
            continue;
        }

        let mut v_start = points[first];
        let v_last = points[last];
        let mut idx = first;
        let mut tag = tags[first] & 0x03;
        if tag == CURVE_TAG_CUBIC {
            return Err(());
        }

        if tag == CURVE_TAG_CONIC {
            if (tags[last] & 0x03) == CURVE_TAG_ON {
                v_start = v_last;
                // Do not re-consume `last` at the end when `v_start` came from `last`.
            } else {
                v_start = ((v_start.0 + v_last.0) / 2, (v_start.1 + v_last.1) / 2);
            }
        } else {
            idx += 1;
        }
        let limit = if (tags[first] & 0x03) == CURVE_TAG_CONIC && (tags[last] & 0x03) == CURVE_TAG_ON {
            last - 1
        } else {
            last
        };

        steps.push(OutlineStep::MoveTo(xform(v_start.0), xform(v_start.1)));

        while idx <= limit {
            tag = tags[idx] & 0x03;
            match tag {
                CURVE_TAG_ON => {
                    let p = points[idx];
                    steps.push(OutlineStep::LineTo(xform(p.0), xform(p.1)));
                    idx += 1;
                }
                CURVE_TAG_CONIC => {
                    let mut v_ctrl = points[idx];
                    loop {
                        if idx < limit {
                            idx += 1;
                            let next_p = points[idx];
                            let next_tag = tags[idx] & 0x03;
                            if next_tag == CURVE_TAG_ON {
                                steps.push(OutlineStep::ConicTo(
                                    xform(v_ctrl.0),
                                    xform(v_ctrl.1),
                                    xform(next_p.0),
                                    xform(next_p.1),
                                ));
                                idx += 1;
                                break;
                            }
                            if next_tag != CURVE_TAG_CONIC {
                                return Err(());
                            }
                            let mid = ((v_ctrl.0 + next_p.0) / 2, (v_ctrl.1 + next_p.1) / 2);
                            steps.push(OutlineStep::ConicTo(
                                xform(v_ctrl.0),
                                xform(v_ctrl.1),
                                xform(mid.0),
                                xform(mid.1),
                            ));
                            v_ctrl = next_p;
                        } else {
                            steps.push(OutlineStep::ConicTo(
                                xform(v_ctrl.0),
                                xform(v_ctrl.1),
                                xform(v_start.0),
                                xform(v_start.1),
                            ));
                            idx += 1;
                            break;
                        }
                    }
                    continue;
                }
                CURVE_TAG_CUBIC => {
                    if idx + 1 > limit || (tags[idx + 1] & 0x03) != CURVE_TAG_CUBIC {
                        return Err(());
                    }
                    let c1 = points[idx];
                    let c2 = points[idx + 1];
                    idx += 2;
                    let to = if idx <= limit {
                        if (tags[idx] & 0x03) != CURVE_TAG_ON {
                            return Err(());
                        }
                        let p = points[idx];
                        idx += 1;
                        p
                    } else {
                        v_start
                    };
                    steps.push(OutlineStep::CubicTo(
                        xform(c1.0),
                        xform(c1.1),
                        xform(c2.0),
                        xform(c2.1),
                        xform(to.0),
                        xform(to.1),
                    ));
                }
                _ => return Err(()),
            }
        }

        // Ensure closed contour back to `v_start`.
        if let Some(&last_step) = steps.last() {
            let (end_x, end_y) = match last_step {
                OutlineStep::MoveTo(x, y) | OutlineStep::LineTo(x, y) => (x, y),
                OutlineStep::ConicTo(_, _, x, y) | OutlineStep::CubicTo(_, _, _, _, x, y) => (x, y),
            };
            let (sx, sy) = (xform(v_start.0), xform(v_start.1));
            if end_x != sx || end_y != sy {
                steps.push(OutlineStep::LineTo(sx, sy));
            }
        }

        first = last + 1;
    }

    Ok(steps)
}

/// Scales raw font-unit `OutlinePoint`s into 26.6 fixed-point pixel coordinates `(x_26_6, y_26_6)` + `FT_CURVE_TAG_*`.
pub fn scale_glyph_outline(raw_pts: &[OutlinePoint], x_scale_16_16: i64, y_scale_16_16: i64) -> (Vec<(i64, i64)>, Vec<u8>) {
    let mut pts = Vec::with_capacity(raw_pts.len());
    let mut tags = Vec::with_capacity(raw_pts.len());
    for p in raw_pts {
        let sx = (i64::from(p.x) * x_scale_16_16 + 32_768) >> 16;
        let sy = (i64::from(p.y) * y_scale_16_16 + 32_768) >> 16;
        pts.push((sx, sy));
        tags.push(if p.on_curve { CURVE_TAG_ON } else { CURVE_TAG_CONIC });
    }
    (pts, tags)
}

#[derive(Clone, Copy)]
struct Edge {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

fn flatten_quad(
    p0: (f64, f64),
    c: (f64, f64),
    p1: (f64, f64),
    depth: u8,
    edges: &mut Vec<Edge>,
) {
    let mx = 0.5 * (p0.0 + p1.0) - c.0;
    let my = 0.5 * (p0.1 + p1.1) - c.1;
    if depth >= 6 || (mx * mx + my * my) <= 0.04 {
        if (p1.1 - p0.1).abs() > 1e-9 {
            edges.push(Edge {
                x0: p0.0,
                y0: p0.1,
                x1: p1.0,
                y1: p1.1,
            });
        }
        return;
    }
    let q0 = (0.5 * (p0.0 + c.0), 0.5 * (p0.1 + c.1));
    let q1 = (0.5 * (c.0 + p1.0), 0.5 * (c.1 + p1.1));
    let mid = (0.5 * (q0.0 + q1.0), 0.5 * (q0.1 + q1.1));
    flatten_quad(p0, q0, mid, depth + 1, edges);
    flatten_quad(mid, q1, p1, depth + 1, edges);
}

fn flatten_cubic(
    p0: (f64, f64),
    c1: (f64, f64),
    c2: (f64, f64),
    p1: (f64, f64),
    depth: u8,
    edges: &mut Vec<Edge>,
) {
    let dx1 = (p0.0 + p1.0) * 0.5 - (c1.0 + c2.0) * 0.5;
    let dy1 = (p0.1 + p1.1) * 0.5 - (c1.1 + c2.1) * 0.5;
    if depth >= 6 || (dx1 * dx1 + dy1 * dy1) <= 0.04 {
        if (p1.1 - p0.1).abs() > 1e-9 {
            edges.push(Edge {
                x0: p0.0,
                y0: p0.1,
                x1: p1.0,
                y1: p1.1,
            });
        }
        return;
    }
    let p01 = (0.5 * (p0.0 + c1.0), 0.5 * (p0.1 + c1.1));
    let p12 = (0.5 * (c1.0 + c2.0), 0.5 * (c1.1 + c2.1));
    let p23 = (0.5 * (c2.0 + p1.0), 0.5 * (c2.1 + p1.1));
    let p012 = (0.5 * (p01.0 + p12.0), 0.5 * (p01.1 + p12.1));
    let p123 = (0.5 * (p12.0 + p23.0), 0.5 * (p12.1 + p23.1));
    let mid = (0.5 * (p012.0 + p123.0), 0.5 * (p012.1 + p123.1));
    flatten_cubic(p0, p01, p012, mid, depth + 1, edges);
    flatten_cubic(mid, p123, p23, p1, depth + 1, edges);
}

/// Rasterizes a 26.6 fixed-point outline into an 8-bit grayscale (`monochrome == false`) or 1-bit MSB-packed
/// monochrome (`monochrome == true`) `RasterBitmap` using exact analytic signed-area scanline coverage.
pub fn rasterize_outline(
    points_26_6: &[(i64, i64)],
    tags: &[u8],
    contour_ends: &[i16],
    even_odd: bool,
    monochrome: bool,
) -> Result<RasterBitmap, ()> {
    if points_26_6.is_empty() || contour_ends.is_empty() {
        return Ok(RasterBitmap {
            width: 0,
            rows: 0,
            pitch: 0,
            left: 0,
            top: 0,
            monochrome,
            buffer: Vec::new(),
        });
    }

    let steps = decompose_outline_steps(points_26_6, tags, contour_ends, 0, 0)?;

    // Compute pixel bounding box `[ix0..ix1, iy0..iy1]` from 26.6 coordinates (`1 px == 64`).
    let mut min_x = i64::MAX;
    let mut min_y = i64::MAX;
    let mut max_x = i64::MIN;
    let mut max_y = i64::MIN;
    for &(x, y) in points_26_6 {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let ix0 = min_x.div_euclid(64) as i32;
    let iy0 = min_y.div_euclid(64) as i32;
    let ix1 = (max_x + 63).div_euclid(64) as i32;
    let iy1 = (max_y + 63).div_euclid(64) as i32;

    if ix1 <= ix0 || iy1 <= iy0 || (ix1 - ix0) > 4096 || (iy1 - iy0) > 4096 {
        return Ok(RasterBitmap {
            width: 0,
            rows: 0,
            pitch: 0,
            left: ix0,
            top: iy1,
            monochrome,
            buffer: Vec::new(),
        });
    }

    let width = (ix1 - ix0) as usize;
    let rows = (iy1 - iy0) as usize;
    let x_origin = f64::from(ix0);
    let y_top = f64::from(iy1);

    // Map 26.6 `(x, y_up)` -> bitmap-space `(x_px - ix0, iy1 - y_px)`.
    let to_bmp = |x26: i64, y26: i64| -> (f64, f64) {
        ((x26 as f64) / 64.0 - x_origin, y_top - (y26 as f64) / 64.0)
    };

    let mut edges = Vec::new();
    let mut cur = (0.0f64, 0.0f64);
    for step in steps {
        match step {
            OutlineStep::MoveTo(x, y) => {
                cur = to_bmp(x, y);
            }
            OutlineStep::LineTo(x, y) => {
                let nxt = to_bmp(x, y);
                if (nxt.1 - cur.1).abs() > 1e-9 {
                    edges.push(Edge {
                        x0: cur.0,
                        y0: cur.1,
                        x1: nxt.0,
                        y1: nxt.1,
                    });
                }
                cur = nxt;
            }
            OutlineStep::ConicTo(cx, cy, x, y) => {
                let c = to_bmp(cx, cy);
                let nxt = to_bmp(x, y);
                flatten_quad(cur, c, nxt, 0, &mut edges);
                cur = nxt;
            }
            OutlineStep::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                let c1 = to_bmp(c1x, c1y);
                let c2 = to_bmp(c2x, c2y);
                let nxt = to_bmp(x, y);
                flatten_cubic(cur, c1, c2, nxt, 0, &mut edges);
                cur = nxt;
            }
        }
    }

    let pitch = if monochrome { (width + 7) / 8 } else { width };
    let mut buffer = vec![0u8; rows * pitch];
    let mut area = vec![0.0f64; width + 1];
    let mut cover = vec![0.0f64; width + 2];

    for row in 0..rows {
        let y_row0 = row as f64;
        let y_row1 = y_row0 + 1.0;
        area.fill(0.0);
        cover.fill(0.0);

        for e in &edges {
            let (ey_min, ey_max) = if e.y0 <= e.y1 { (e.y0, e.y1) } else { (e.y1, e.y0) };
            if ey_max <= y_row0 || ey_min >= y_row1 {
                continue;
            }

            let sign = if e.y1 > e.y0 { 1.0 } else { -1.0 };
            let (tx0, ty0, tx1, ty1) = if e.y0 <= e.y1 {
                (e.x0, e.y0, e.x1, e.y1)
            } else {
                (e.x1, e.y1, e.x0, e.y0)
            };

            let ya = ty0.max(y_row0);
            let yb = ty1.min(y_row1);
            let dy_abs = yb - ya;
            if dy_abs <= 1e-12 {
                continue;
            }
            let inv_ey = 1.0 / (ty1 - ty0);
            let xa = tx0 + (tx1 - tx0) * ((ya - ty0) * inv_ey);
            let xb = tx0 + (tx1 - tx0) * ((yb - ty0) * inv_ey);

            // Accumulate exact trapezoidal cell coverage for `(xa, ya) -> (xb, yb)` with winding `sign`.
            let (x_left, y_at_left, x_right, y_at_right) = if xa <= xb {
                (xa, ya, xb, yb)
            } else {
                (xb, yb, xa, ya)
            };

            if x_right <= 0.0 {
                cover[0] += sign * dy_abs;
                continue;
            }
            if x_left >= width as f64 {
                continue;
            }

            if (x_right - x_left).abs() <= 1e-9 {
                let col = (f64_floor(x_left) as isize).clamp(0, width as isize - 1) as usize;
                let frac = (x_left - (col as f64)).clamp(0.0, 1.0);
                let d = sign * dy_abs;
                area[col] += d * (1.0 - frac);
                cover[col + 1] += d;
                continue;
            }

            let c_start_raw = f64_floor(x_left) as isize;
            let c_end_raw = f64_floor(x_right) as isize;

            if c_start_raw == c_end_raw {
                if c_start_raw < 0 {
                    cover[0] += sign * dy_abs;
                } else if (c_start_raw as usize) < width {
                    let col = c_start_raw as usize;
                    let x_mid = 0.5 * (x_left + x_right) - (col as f64);
                    let d = sign * dy_abs;
                    area[col] += d * (1.0 - x_mid.clamp(0.0, 1.0));
                    cover[col + 1] += d;
                }
                continue;
            }

            let dy_per_dx = (y_at_right - y_at_left) / (x_right - x_left);
            let mut cur_x = x_left;
            let mut cur_y = y_at_left;

            for c in c_start_raw..=c_end_raw {
                let next_x = if c == c_end_raw { x_right } else { ((c + 1) as f64).min(x_right) };
                let next_y = if c == c_end_raw { y_at_right } else { y_at_left + (next_x - x_left) * dy_per_dx };
                let seg_dy = (next_y - cur_y).abs() * sign;

                if c < 0 {
                    cover[0] += seg_dy;
                } else if (c as usize) < width {
                    let col = c as usize;
                    let x_mid = 0.5 * (cur_x + next_x) - (col as f64);
                    area[col] += seg_dy * (1.0 - x_mid.clamp(0.0, 1.0));
                    cover[col + 1] += seg_dy;
                }
                cur_x = next_x;
                cur_y = next_y;
            }
        }

        let mut running = 0.0f64;
        for col in 0..width {
            running += cover[col];
            let raw_cov = running + area[col];
            let cov = if even_odd {
                let m = raw_cov.abs() % 2.0;
                if m > 1.0 { 2.0 - m } else { m }
            } else {
                raw_cov.abs().min(1.0)
            };

            if monochrome {
                if cov >= 0.5 {
                    buffer[row * pitch + (col >> 3)] |= 0x80 >> (col & 7);
                }
            } else {
                buffer[row * pitch + col] = (cov * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
    }

    Ok(RasterBitmap {
        width: width as u32,
        rows: rows as u32,
        pitch: pitch as i32,
        left: ix0,
        top: iy1,
        monochrome,
        buffer,
    })
}

#[inline]
fn f64_floor(x: f64) -> f64 {
    let i = x as i64;
    let fi = i as f64;
    if x < fi { fi - 1.0 } else { fi }
}
