//! First-person projection and moving water (000-APP-0190, 205-MOB-0023).
use super::draw::{Beam, Grid, View, SURFACE};
use super::math::{atan2, clamp01, cos, div, mix, mul, q, rgb, shade, sin, smooth, sqrt64, F, ONE, V3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lens { #[default] Fisheye, Normal }

impl Lens {
    pub fn name(self) -> &'static str { match self { Self::Fisheye => "fisheye", Self::Normal => "normal" } }
    pub fn other(self) -> Self { match self { Self::Fisheye => Self::Normal, Self::Normal => Self::Fisheye } }
}

const TAU: F = q!(6.28318530718);

impl View {
    // A curved edge can extend beyond both corners, nearest the other coordinate's zero.
    pub(super) fn bounds(&self, points: &[V3], near: F) -> (i64, i64, i64, i64) {
        let span = |f: fn(&V3) -> F| points.iter().fold((F::MAX, F::MIN), |(a, b), p| (a.min(f(p)), b.max(f(p))));
        let ((x0, x1), (y0, y1), (z0, z1)) = (span(|p| p.x), span(|p| p.y), span(|p| p.z));
        let mut b = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
        for z in [z0.max(near), z1.max(near)] {
            for x in [x0, x1, 0.clamp(x0, x1)] {
                for y in [y0, y1, 0.clamp(y0, y1)] {
                    if let Some(p) = self.screen(V3::new(x, y, z)) {
                        b = (b.0.min(p.col()-1), b.1.max(p.col()+1), b.2.min(p.row()-1), b.3.max(p.row()+1));
                    }
                }
            }
        }
        b
    }

    // The projected radius in focal lengths is tan(k θ) / k, approaching θ as k goes to zero.
    pub(super) fn angular_radius(&self, angle: F) -> F {
        let k = ONE - self.wide;
        if k == 0 { return mul(angle, TAU); }
        // Evaluate tan(u)/u near zero so rounding a small angle never grows by 1/k.
        if k <= ONE / 4 {
            let theta = mul(angle, TAU);
            let u = mul(k, theta);
            let a = mul(u, u);
            mul(theta, ONE + mul(a, q!(1.0/3.0) + mul(a, q!(2.0/15.0) + mul(a, q!(17.0/315.0) + mul(a, q!(62.0/2835.0))))))
        } else {
            let a = mul(k, angle);
            div(div(sin(a), cos(a).max(1)), k)
        }
    }

    pub(super) fn scale_at(&self, p: V3) -> F {
        let r = sqrt64(p.x as i64 * p.x as i64 + p.y as i64 * p.y as i64);
        if r < p.z / 100 + 1 { return div(self.focal, p.z); }
        let radius = self.angular_radius(atan2(r, p.z));
        (self.focal as i64 * radius as i64 / r as i64).min(F::MAX as i64) as F
    }

    // Keep forward depth one so all depth tests and floor intersections still use the same units.
    pub(super) fn inverse(&self, p: V3) -> V3 {
        let radius2 = p.x as i64 * p.x as i64 + p.y as i64 * p.y as i64;
        let k = ONE - self.wide;
        if k == 0 {
            // Six terms of Lambert's continued fraction for tan(r)/r on the grid, r <= 89 degrees.
            let a = ((radius2 >> 16) as F).min(q!(2.41288));
            let num = q!(10395.0) - mul(a, q!(1260.0) - 21*a);
            let den = q!(10395.0) - mul(a, q!(4725.0) - mul(a, q!(210.0) - a));
            let s = div(num, den);
            return V3::new(mul(p.x, s), mul(p.y, s), ONE);
        }
        let r = sqrt64(radius2);
        if r < q!(0.01) { return p; }
        let u = mul(k, r);
        let angle = if k <= ONE / 4 && u < q!(0.42) {
            // atan(u)/u uses the same small-angle limit as the forward map.
            let a = mul(u, u);
            let ratio = ONE - mul(a, ONE/3 - mul(a, ONE/5 - mul(a, ONE/7 - mul(a, ONE/9 - a/11))));
            div(mul(r, ratio), TAU)
        } else { div(atan2(u, ONE), k) }.min(q!(89.0 / 360.0));
        let s = div(div(sin(angle), cos(angle)), r);
        V3::new(mul(p.x, s), mul(p.y, s), ONE)
    }
}

// Angles in turns, with absolute reef coordinates even when the segment window moves.
fn phase(x: F, z: i64, t: F, dx: F, dz: F, speed: F) -> F {
    (mul(x, dx).wrapping_add((z.wrapping_mul(dz as i64) >> 16) as F).wrapping_sub(mul(t, speed))) & 0xffff
}

fn cube(a: F) -> F { mul(mul(a, a), a) }

struct Wave { height: F, slope: F, shine: F, crest: F }

// Across a ripple the front bends, along (0.8, 0.6) its phase grows linearly.
fn ripple(x: F, z: i64, t: F) -> (F, F) {
    let a = phase(x, z, t, q!(-0.78/6.283185), q!(1.04/6.283185), q!(0.83/6.283185));
    let b = phase(x, z, t, q!(-1.578/6.283185), q!(2.104/6.283185), q!(-1.17/6.283185));
    let c = phase(x, z, t, q!(1.76/6.283185), q!(1.32/6.283185), q!(2.35/6.283185))
        + mul(q!(0.94/6.283185), sin(a)) + mul(q!(0.39/6.283185), sin(b));
    let dc = q!(1.76) - mul(q!(0.94*0.78), cos(a)) - mul(q!(0.39*1.578), cos(b));
    (c, dc)
}

fn wave(x: F, z: i64, t: F) -> Wave {
    let p = |dx, dz, speed| phase(x, z, t, dx, dz, speed);
    let u = p(q!(0.43/6.283185), q!(-0.29/6.283185), q!(0.63/6.283185));
    let v = p(q!(0.21/6.283185), q!(0.57/6.283185), q!(0.83/6.283185)) + q!(2.3/6.283185);
    let (su, sv, du, dv) = (sin(u), sin(v), mul(q!(0.43), cos(u)), mul(q!(0.21), cos(v)));
    let a = p(q!(0.91/6.283185), q!(0.62/6.283185), q!(1.74/6.283185)) + mul(q!(0.94/6.283185), su) + mul(q!(0.32/6.283185), sv);
    let b = p(q!(-0.54/6.283185), q!(1.39/6.283185), q!(2.16/6.283185)) + q!(1.1/6.283185) + mul(q!(0.85/6.283185), sv) - mul(q!(0.47/6.283185), su);
    let (sa, sb, ca, cb) = (sin(a), sin(b), cos(a), cos(b));
    let (c, dc) = ripple(x, z, t);
    let height = mul(q!(0.135), sa) + mul(q!(0.078), sb) + mul(q!(0.035), sin(c));
    let da = q!(0.91) + mul(q!(0.94), du) + mul(q!(0.32), dv);
    let db = q!(-0.54) + mul(q!(0.85), dv) - mul(q!(0.47), du);
    let slope = mul(q!(0.135), mul(da, ca)) + mul(q!(0.078), mul(db, cb)) + mul(q!(0.035), mul(dc, cos(c)));
    // Short cross waves break up the highlights without shaking the refracted shafts.
    let chop = sin(p(q!(3.27/6.283185), q!(-1.83/6.283185), q!(3.14/6.283185)) + mul(q!(1.55/6.283185), sa) + div(sv, TAU));
    let cross = sin(p(q!(-2.31/6.283185), q!(-3.43/6.283185), q!(3.57/6.283185)) + mul(q!(1.21/6.283185), sb) - div(su, TAU));
    let crest = mul(q!(0.57), sin(c)) + mul(q!(0.25), chop) + mul(q!(0.18), cross);
    let shine = cube(ONE / 2 + mul(q!(0.24), sa) + mul(q!(0.17), sb) + mul(q!(0.09), crest));
    Wave { height, slope, shine, crest }
}

// Crossfade the original beam during camera changes and share its light between passing crests.
pub(super) fn refract(beam: Beam, base: i64, t: F, eye: F) -> [Option<Beam>; 3] {
    if eye == 0 { return [Some(beam), None, None]; }
    let z = base + beam.top.z as i64;
    let frac = (ripple(beam.top.x, z, t).0 - ONE/4) & 0xffff;
    let weight = smooth(div(frac - q!(0.22), q!(0.56)));
    let crest = |turns: F, share: F| {
        let power = mul(beam.power, mul(eye, share));
        if power <= 0 { return None; }
        let dx = mul(q!(0.8*6.283185/2.2), turns);
        let dz = mul(q!(0.6*6.283185/2.2), turns);
        let w = wave(beam.top.x + dx, z + dz as i64, t);
        let top = beam.top.add(V3::new(dx, w.height, dz));
        let foot = beam.foot.add(V3::new(dx - mul(q!(1.55), w.slope), 0, dz));
        let spread = q!(1.06) - mul(q!(0.34), w.shine) + mul(q!(0.11), w.crest);
        let pulse = q!(0.82) + mul(q!(0.58), w.shine) + mul(q!(0.09), w.crest);
        Some(Beam { top, foot, wide: mul(beam.wide, spread), power: mul(power, pulse) })
    };
    [(eye < ONE).then(|| Beam { power: mul(beam.power, ONE - eye), ..beam }),
     crest(-frac, ONE - weight), crest(ONE - frac, weight)]
}

pub(super) fn surface(grid: &mut Grid, view: &View, base: i64, t: F) {
    let gap = SURFACE - view.cam.y;
    if gap <= 0 { return; }
    for row in 0..grid.rows {
        if row as F * ONE > view.cy && view.fwd.y <= 0 { break; }
        for col in 0..grid.cols {
            let ray = view.ray(col as i64, row as i64);
            if ray.y <= gap / 40 { continue; }
            let step = ray.scale(div(gap, ray.y));
            let d = step.len();
            if d >= q!(40.0) { continue; }
            let cell = &mut grid.cells[row * grid.cols + col];
            let fade = mul(view.eye, smooth((q!(40.0) - d) / 28));
            if d >= q!(34.0) {
                cell.bg = mix(cell.bg, rgb(28, 97, 119), mul(fade, q!(0.18)));
                continue;
            }
            let flat = view.cam.add(step);
            let fine = clamp01((q!(23.0) - d) / 12);
            let broad = clamp01((q!(34.0) - d) / 18);
            let z = base + flat.z as i64;
            let w = wave(flat.x, z, t);
            let lace = if fine == 0 { 0 } else {
                sin(phase(flat.x, z, t, q!(6.37/6.283185), q!(4.83/6.283185), q!(2.84/6.283185)) + mul(q!(1.65/6.283185), w.crest) + div(2 * w.slope, TAU))
            };
            let ripple = mul(fine, (ONE + lace) / 2);
            let glint = mul(fine, cube((ONE + w.crest) / 2));
            let bright = mul(q!(0.48), glint) + mul(broad, mul(q!(0.34), w.shine) + mul(q!(0.42), w.height)) + mul(q!(0.18), ripple);
            cell.bg = mix(cell.bg, rgb(28, 97, 119), mul(fade, q!(0.18) + bright / 3));
            if bright <= q!(0.085) { continue; }
            cell.ch = if bright > q!(0.61) && lace > 0 { b'~' } else if bright > q!(0.38) && lace < q!(0.52) { b'-' }
                      else if bright <= q!(0.25) { b'.' } else if lace + 2 * w.slope > 0 { b'\'' } else { b',' };
            cell.fg = mix(cell.bg, shade(rgb(64, 161, 187), q!(0.32) + bright), fade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_and_light_use_one_moving_wave_across_the_window() {
        let at = V3::new(ONE, 0, q!(16.0));
        let render = |cam, base, t| {
            let v = View::turned(cam, ONE / 4, q!(0.045), 160, 48, q!(-2.1)).through(Lens::Fisheye, ONE);
            let mut grid = Grid::new(160, 48).unwrap();
            grid.clear(&v);
            surface(&mut grid, &v, base, t);
            assert!(grid.cells.iter().any(|p| p.ch != b' '));
            assert!(grid.cells[40*160..].iter().all(|p| p.ch == b' '));
            assert!(grid.depth.iter().all(|d| *d == F::MAX));
            grid.cells
        };
        let offset = V3::new(0, 0, q!(8.0));
        let still = render(at, 0, 0);
        assert_ne!(still, render(at, 0, ONE));
        assert_eq!(still, render(at.sub(offset), offset.z as i64, 0));
        let b = Beam { top: at.with_y(SURFACE), foot: at.with_y(q!(-2.1)), wide: ONE, power: ONE };
        assert_eq!(refract(b, 0, 0, 0), [Some(b), None, None]);
        let first = |t| refract(b, 0, t, ONE).into_iter().flatten().next().unwrap();
        assert_ne!(first(ONE).foot, first(0).foot);
        let moved = Beam { top: b.top.sub(offset), foot: b.foot.sub(offset), ..b };
        let mut overlap = false;
        for t in [0, ONE, 2 * ONE, F::MAX, F::MIN].into_iter().chain((0..240).map(|k| k * ONE / 30)) {
            let rays = refract(b, 0, t, ONE);
            assert!(rays[0].is_none() && (rays[1].is_some() || rays[2].is_some()));
            overlap |= rays[1].is_some() && rays[2].is_some();
            let shifted = refract(moved, offset.z as i64, t, ONE);
            assert_eq!(rays, shifted.map(|r| r.map(|s| Beam { top: s.top.add(offset), foot: s.foot.add(offset), ..s })));
            for lit in rays.into_iter().flatten() {
                let w = wave(lit.top.x, lit.top.z as i64, t);
                let error = (ripple(lit.top.x, lit.top.z as i64, t).0 - ONE/4) as i16;
                assert!(error.abs() < 16, "crest missed by {error} / 65536 turns");
                assert_eq!(lit.top.y, SURFACE + w.height);
                assert_eq!(lit.foot.x - lit.top.x, -mul(q!(1.55), w.slope));
                assert_eq!(lit.top.z, lit.foot.z);
            }
        }
        assert!(overlap);
    }
}
