//! The reef's food (000-APP-0173): shrimp-like morsels drifting near the floor, none to two in a segment, each placed
//! from the seed, its segment, its number there and how many times it was eaten, so a segment made again has the same
//! food. A hungry fish that sees one swims to it and eats it at its mouth; it comes back somewhere else 30 s later. The
//! crumbs after a bite are ASCII Lab's (THIRD_PARTY.md). Stylised animals, not a claim about feeding.
use super::draw::{line, Grid, View, FOG_FAR, FOOD, P2};
use super::math::{atan2, clamp01, cos, div, mul, q, rgb, shade, sin, smooth, spin, sqrt, F, ONE, V3};

/// At most this many in a segment.
pub const PER_SEGMENT: usize = 2;
/// Steps of 50 ms before an eaten one is back: 30 s.
pub const RESPAWN: u16 = 600;
/// Steps its crumbs show for after a bite: 0.7 s.
const CRUMBS: u16 = 14;
/// Its length, units: a third of a small clownfish.
pub const LEN: F = q!(0.16);
/// How far a fish sees food, from its mouth, and how near its mouth must come: this and a tenth of its length.
pub const SEE: F = q!(4.0);
pub const BITE: F = q!(0.12);
/// In the eye view the fish can get closer than the reef's near plane before it bites.
const SHRIMP_NEAR: F = q!(0.015);

const PINK: u32 = rgb(255, 146, 128);
const PALE: u32 = rgb(255, 206, 192);

fn project(view: &View, p: V3) -> Option<P2> { view.screen_from(view.local(p), SHRIMP_NEAR) }

// Clip a feeler in camera space before projecting either end.
fn feeler(view: &View, head: V3, tip: V3) -> Option<(P2, P2)> {
    let (mut a, mut b) = (view.local(head), view.local(tip));
    if a.z < SHRIMP_NEAR && b.z < SHRIMP_NEAR { return None; }
    let cut = |p: V3, q: V3| {
        let d = q.sub(p);
        let mut c = p.add(d.scale(div(SHRIMP_NEAR - p.z, d.z)));
        c.z = SHRIMP_NEAR;
        c
    };
    if a.z < SHRIMP_NEAR { a = cut(a, b); }
    if b.z < SHRIMP_NEAR { b = cut(b, a); }
    Some((view.screen_from(a, SHRIMP_NEAR)?, view.screen_from(b, SHRIMP_NEAR)?))
}

/// One morsel: where it drifts about, its own phase, how many times it was eaten, the steps until it is back (0: here)
/// and where the last bite was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shrimp { pub home: V3, pub phase: F, pub gen: u16, pub gone: u16, pub crumbs: V3 }

impl Shrimp {
    /// Where it is at `t` seconds: a slow loop about its place, bobbing as it kicks.
    pub fn at(&self, t: F) -> V3 {
        let p = self.phase;
        self.home.add(V3::new(mul(q!(0.35), sin(spin(q!(0.05), t).wrapping_add(p))),
                              mul(q!(0.06), sin(spin(q!(0.45), t).wrapping_add(p.wrapping_mul(3)))),
                              mul(q!(0.35), cos(spin(q!(0.04), t).wrapping_add(p.wrapping_mul(5))))))
    }

    /// Here to be seen and eaten.
    pub fn here(&self) -> bool { self.gone == 0 }

    /// Eaten at `at`: gone for RESPAWN steps, its crumbs there; true when it was here.
    pub fn eat(&mut self, at: V3) -> bool {
        if !self.here() { return false; }
        (self.gone, self.crumbs, self.gen) = (RESPAWN, at, self.gen.wrapping_add(1));
        true
    }

    pub fn shift(&mut self, dz: F) {
        self.home.z -= dz;
        self.crumbs.z -= dz;
    }

    /// Whether every number in it is within `bound`.
    pub fn sane(&self, bound: F) -> bool {
        [self.home.x, self.home.y, self.home.z, self.crumbs.x, self.crumbs.y, self.crumbs.z].iter().all(|v| v.abs() < bound) && self.gone <= RESPAWN
    }

    /// Into `grid` as `view` sees it: a curled body with its head and feelers when it covers a few cells, a glyph when
    /// it is far; and the crumbs of a bite.
    pub fn draw(&self, grid: &mut Grid, view: &View, t: F) {
        if !self.here() { return self.crumbs(grid, view); }
        let p = self.at(t);
        let centre = view.local(p);
        // Even the tips of the feelers are within two body lengths of the centre.
        if centre.z > FOG_FAR || centre.z < -2 * LEN { return; }
        let cols = if let Some(c) = view.screen_from(centre, SHRIMP_NEAR) {
            let cols = mul(c.s, LEN);
            if cols < q!(1.5) {
                grid.put(c.col(), c.row(), c.z, b'~', view.fade(PINK, c.z, c.row()), FOOD);
                return;
            }
            cols
        } else {
            // The centre passed the eye. Draw the parts still ahead at full detail.
            q!(16.0)
        };
        // It faces the way it drifts.
        let d = self.at(t + q!(0.5)).sub(p);
        let yaw = atan2(d.z, d.x);
        let (fwd, up) = (V3::new(cos(yaw), 0, sin(yaw)), V3::new(0, ONE, 0));
        // The spine from the head (0) to the tail (1): a little arched, the tail fan tucked a little under.
        let point = |u: F| {
            let tuck = smooth((u - q!(0.75)) * 4);
            let along = mul(q!(0.5) - u, LEN) + mul(mul(q!(0.1), tuck), LEN);
            let rise = mul(mul(q!(0.05), sin(u / 2)), LEN) - mul(mul(q!(0.12), tuck), LEN);
            p.add(fwd.scale(along)).add(up.scale(rise))
        };
        // Its head to the right of its tail on the screen or to the left: the glyphs of its segments and tail fan.
        let right = match (project(view, point(0)), project(view, point(ONE))) { (Some(h), Some(e)) => h.x >= e.x, _ => true };
        let (segment, fan) = if right { (b')', b'<') } else { (b'(', b'>') };
        // two points a column, so the body has no gaps; the head last, over its first segment
        let n = ((cols >> 15) as i32).clamp(3, 32);
        for i in (0..=n).rev() {
            let u = (i as F * ONE) / n as F;
            let Some(a) = project(view, point(u)) else { continue };
            let ch = if u < q!(0.12) { b'@' } else if u > q!(0.88) { fan } else { segment };
            let tone = shade(PINK, q!(1.05) - mul(q!(0.35), u));
            grid.put(a.col(), a.row(), a.z - q!(0.005) - (n - i) as F, ch, view.fade(tone, a.z, a.row()), FOOD);
        }
        // legs under the front half, when it is large enough to show them
        if cols >= q!(6.0) {
            for i in 0..=n / 3 {
                let u = q!(0.2) + (i as F * q!(0.35)) / (n / 3).max(1) as F;
                let Some(a) = project(view, point(u).sub(up.scale(mul(q!(0.25), LEN)))) else { continue };
                grid.put(a.col(), a.row(), a.z, b',', view.fade(shade(PINK, q!(0.75)), a.z, a.row()), FOOD);
            }
        }
        // Two feelers from the head, forward and up, swaying.
        let head = point(0);
        for k in [-ONE, ONE] {
            let sway = mul(q!(0.12), sin(spin(q!(0.8), t).wrapping_add(self.phase).wrapping_add(k / 4)));
            let side = V3::new(-fwd.z, 0, fwd.x).scale(mul(mul(k, q!(0.25)) + sway, LEN));
            let tip = head.add(fwd.scale(mul(q!(1.3), LEN))).add(up.scale(mul(q!(0.5), LEN))).add(side);
            let Some((a, b)) = feeler(view, head, tip) else { continue };
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let cells = ((dx.abs().max(dy.abs()) >> 16) + 1).min(24);
            // feelers are fine and wavy: a tilde where they run level
            let ch = match line(dx, dy) { b'-' => b'~', c => c };
            for j in 1..=cells {
                let f = (j << 16) / cells;
                let z = a.z + mul(b.z - a.z, f as F);
                let (x, y) = ((a.x + ((dx * f) >> 16)) >> 16, (a.y + ((dy * f) >> 16)) >> 16);
                grid.put(x, y, z, ch, view.fade(shade(PALE, ONE - mul(q!(0.5), f as F)), z, y), FOOD);
            }
        }
    }

    // A bite's crumbs: six specks flying apart and fading.
    fn crumbs(&self, grid: &mut Grid, view: &View) {
        let age = RESPAWN - self.gone;
        if age >= CRUMBS { return; }
        let since = clamp01((age as F * ONE) / CRUMBS as F);
        let reach = mul(q!(0.16), sqrt(since));
        for k in 0..6 {
            let a = (k as F).wrapping_mul(q!(0.382));
            let way = V3::new(cos(a), sin(a) - q!(0.3), mul(q!(0.4), sin(a.wrapping_mul(2))));
            let Some(p) = project(view, self.crumbs.add(way.scale(reach))) else { continue };
            grid.put(p.col(), p.row(), p.z, b'.', view.fade(shade(PINK, q!(0.9) - mul(q!(0.8), since)), p.z, p.row()), FOOD);
        }
    }
}
