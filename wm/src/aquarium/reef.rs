//! What stays on the sea floor (000-APP-0171): rocks, branching corals, the sand's specks and ripples, the anemone
//! whose arms sway in the surge and light up where a fish touches them, and the plankton in the water. After ASCII
//! Lab's clownfish (THIRD_PARTY.md); rocks and mounds are cast cell by cell, the rest projected point by point.
use super::draw::{line, pick, Grid, View, P2, FILL, FOG_FAR, MAX_COLS, MOTE, NEAR, REEF, ROCK, SAND, WATER};
use super::math::{clamp01, div, exp_neg, hash, hash01, mix, mul, q, rgb, shade, sin, spin, sqrt64, Rng, F, ONE, V3};

/// The light comes from above, the left and the camera's side.
const LIGHT: V3 = V3::new(q!(-0.451), q!(0.752), q!(-0.481));

/// A rock: half an ellipsoid sitting on the floor, `r` its radii.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rock { pub c: V3, pub r: V3, pub tone: u32 }

/// Where rays from one point meet the ellipsoid (c, r): the start in the ellipsoid's own units is worked out once for
/// all of them (000-APP-0188).
struct Cast { c: V3, r: V3, ox: i64, oy: i64, oz: i64, cc: i64 }

impl Cast {
    fn from(o: V3, c: V3, r: V3) -> Self {
        // In the ellipsoid's own units it is the unit sphere: |o' + t d'|² = 1.
        let k = |v: F, r: F| ((v as i64) << 16) / r.max(1) as i64;
        let (ox, oy, oz) = (k(o.x - c.x, r.x), k(o.y - c.y, r.y), k(o.z - c.z, r.z));
        Self { c, r, ox, oy, oz, cc: ((ox * ox + oy * oy + oz * oz) >> 16) - ONE as i64 }
    }

    /// Where the ray from `o` along `d` (z one) first meets it, above `floor`: its depth and normal.
    fn hit(&self, o: V3, d: V3, floor: F) -> Option<(F, V3)> {
        let (c, r) = (self.c, self.r);
        let k = |v: F, r: F| ((v as i64) << 16) / r.max(1) as i64;
        let (dx, dy, dz) = (k(d.x, r.x), k(d.y, r.y), k(d.z, r.z));
        let a = (dx * dx + dy * dy + dz * dz) >> 16;
        let b = (self.ox * dx + self.oy * dy + self.oz * dz) >> 16; // half of b
        if a <= 0 { return None; }
        let disc = (b as i128 * b as i128 - a as i128 * self.cc as i128) >> 16;
        if disc < 0 { return None; }
        let root = sqrt64((disc as i64).min(i64::MAX >> 17) << 16) as i64; // Q16
        let t = ((-b - root) << 16) / a;
        if t < NEAR as i64 || t > FOG_FAR as i64 { return None; }
        let t = t as F;
        let p = o.add(d.scale(t));
        if p.y < floor { return None; }
        let n = V3::new(div(p.x - c.x, mul(r.x, r.x).max(1)), div(p.y - c.y, mul(r.y, r.y).max(1)), div(p.z - c.z, mul(r.z, r.z).max(1)));
        Some((t, n.unit()))
    }
}

impl Rock {
    /// Cell by cell over the cells it may cover: quiet dots, lighter on top.
    pub fn draw(&self, grid: &mut Grid, view: &View, glyphs: &[u8], owner: u8) {
        let corners = [V3::new(self.c.x - self.r.x, self.c.y + self.r.y, self.c.z - self.r.z), V3::new(self.c.x + self.r.x, self.c.y + self.r.y, self.c.z - self.r.z),
                       V3::new(self.c.x - self.r.x, self.c.y, self.c.z - self.r.z), V3::new(self.c.x + self.r.x, self.c.y, self.c.z - self.r.z),
                       V3::new(self.c.x - self.r.x, self.c.y + self.r.y, self.c.z + self.r.z), V3::new(self.c.x + self.r.x, self.c.y + self.r.y, self.c.z + self.r.z),
                       V3::new(self.c.x - self.r.x, self.c.y, self.c.z + self.r.z), V3::new(self.c.x + self.r.x, self.c.y, self.c.z + self.r.z)];
        // The box's corners in the camera's coordinates, those behind it brought to its near plane; none ahead, none drawn.
        let local = corners.map(|c| view.local(c));
        if local.iter().all(|l| l.z < NEAR) { return; }
        let (mut c0, mut c1, mut r0, mut r1) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
        for mut l in local {
            l.z = l.z.max(NEAR);
            let Some(p) = view.screen(l) else { continue };
            (c0, c1, r0, r1) = (c0.min(p.col()), c1.max(p.col()), r0.min(p.row()), r1.max(p.row()));
        }
        if view.wide > 0 { (c0, c1, r0, r1) = view.bounds(&local, NEAR); }
        if c0 > c1 { return; }
        let (c0, c1, r0, r1) = (c0.max(0), c1.min(grid.cols as i64 - 1), r0.max(0), r1.min(grid.rows as i64 - 1));
        let from = Cast::from(view.cam, self.c, self.r);
        for row in r0..=r1 {
            for col in c0..=c1 {
                let Some((t, n)) = from.hit(view.cam, view.ray(col, row), view.floor) else { continue };
                let lit = clamp01(n.dot(LIGHT));
                let lum = q!(0.05) + mul(q!(0.75), mul(lit, super::math::sqrt(lit)));
                let tone = shade(self.tone, q!(0.28) + mul(q!(0.62), lit));
                grid.put(col, row, t, pick(glyphs, lum), view.fade(tone, t, row), owner);
            }
        }
    }
}

/// A branching coral grown once from a seed: every branch forks into two shorter ones, in units of the first.
#[derive(Clone)]
pub struct Coral { pub twigs: [(F, F, F, F, u8); 96], pub count: usize, pub buds: [(F, F, bool); 64], pub bud_count: usize }

impl Coral {
    pub fn grow(seed: u64) -> Self {
        let mut coral = Coral { twigs: [(0, 0, 0, 0, 0); 96], count: 0, buds: [(0, 0, false); 64], bud_count: 0 };
        let mut rng = Rng::new(seed);
        // (x, y, angle in turns, length, level) still to grow
        let mut stack = [(0, 0, 0, ONE, 5u8); 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (x, y, a, len, level) = stack[top];
            if level == 0 {
                if coral.bud_count < coral.buds.len() { coral.buds[coral.bud_count] = (x, y, rng.unit() < q!(0.6)); coral.bud_count += 1; }
                continue;
            }
            let (x1, y1) = (x + mul(len, sin(a)), y + mul(len, super::math::cos(a)));
            if coral.count < coral.twigs.len() { coral.twigs[coral.count] = (x, y, x1, y1, level); coral.count += 1; }
            let spread = q!(0.056) + mul(q!(0.048), rng.unit());
            let shorter = |rng: &mut Rng| mul(len, q!(0.62) + mul(q!(0.2), rng.unit()));
            let (l1, l2) = (shorter(&mut rng), shorter(&mut rng));
            let wide = mul(spread, q!(0.7) + mul(q!(0.5), rng.unit()));
            for (angle, length) in [(a - spread, l1), (a + wide, l2)] {
                if top < stack.len() { stack[top] = (x1, y1, angle, length, level - 1); top += 1; }
            }
            if rng.unit() < q!(0.3) && top < stack.len() { stack[top] = (x1, y1, a + mul(q!(0.016), rng.range(-ONE, ONE)), mul(len, q!(0.6)), level - 1); top += 1; }
        }
        coral
    }
}

/// A coral standing in a segment: which grown shape, where, how big, its colour and when it leans in the surge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stand { pub base: V3, pub size: F, pub colour: u32, pub shape: u8, pub phase: F }

impl Stand {
    pub fn draw(&self, coral: &Coral, grid: &mut Grid, view: &View, t: F) {
        let Some(p) = view.project(self.base) else { return };
        if p.z > FOG_FAR { return; }
        let scale = mul(p.s, self.size); // columns per coral unit
        if scale < q!(0.8) { return; }
        let span = scale as i64 * 2;
        if p.x + span < 0 || p.x - span > (grid.cols as i64) << 16 || p.y - 2 * span > (grid.rows as i64) << 16 || p.y < 0 { return; }
        let surge = mul(q!(0.06), sin(spin(q!(0.136), t) + self.phase));
        let lean = |y: F| mul(surge, mul(y, y.max(0)));
        let tone = shade(self.colour, clamp01(q!(0.75) - mul(q!(0.012), p.z)).max(q!(0.3)));
        let at = |x: F, y: F| (p.x + ((scale as i64 * (x + lean(y)) as i64) >> 16), p.y - ((scale as i64 * y as i64) >> 17));
        for &(x0, y0, x1, y1, level) in &coral.twigs[..coral.count] {
            let ((ax, ay), (bx, by)) = (at(x0, y0), at(x1, y1));
            let (dx, dy) = (bx - ax, by - ay);
            let steps = ((dx.abs().max(dy.abs()) >> 16) * 3 / 2 + 2).min(48);
            let ch = line(dx, dy);
            let colour = view.fade(shade(tone, q!(0.55) + mul(q!(0.1), (5 - level as F) * ONE)), p.z, p.row());
            for k in 0..=steps {
                let (x, y) = (ax + dx * k / steps, ay + dy * k / steps);
                grid.put(x >> 16, y >> 16, p.z, ch, colour, REEF);
            }
        }
        for &(bx, by, round) in &coral.buds[..coral.bud_count] {
            let (x, y) = at(bx, by);
            grid.put(x >> 16, y >> 16, p.z - q!(0.01), if round { b'o' } else { b'*' }, view.fade(shade(tone, q!(1.5)), p.z, p.row()), REEF);
        }
    }
}

/// The sand: specks and ripples fixed to the floor, so they stream past as the camera moves, on a lattice a sixteenth
/// of a unit apart near the camera and coarser further on, each coarser lattice a part of the finer one, so that a
/// speck keeps its place at every distance. `base` is the absolute fine row at z = 0 (the origin's).
pub fn sand(grid: &mut Grid, view: &View, seed: u64, base: i64, t: F) {
    let height = view.cam.y - view.floor;
    if height <= 0 { return; }
    // The nearest floor the grid shows: on its last row.
    let below = (grid.rows as i64) * ONE as i64 - view.cy as i64;
    if view.wide > 0 || !view.level { return sand_turned(grid, view, seed, base, t, below); }
    let nearest = if below > 0 { ((height as i64 * view.focal as i64) / (2 * below)) as F } else { FOG_FAR };
    let first = ((view.cam.z + nearest.max(NEAR)) >> 12) as i64; // fine rows, 1/16 apart
    let last = ((view.cam.z + FOG_FAR) >> 12) as i64;
    for iz in first..=last {
        let z = (iz as F) << 12;
        let dz = z - view.cam.z;
        // every 2^level-th fine point: about three columns apart at this depth
        let every = 1i64 << detail(dz);
        let abs_z = base + iz;
        if abs_z & (every - 1) != 0 { continue; }
        let half = mul(div(view.cx, view.focal), dz) + ONE; // units either side of the camera at this depth
        let (x0, x1) = ((((view.cam.x - half) >> 12) as i64) & !(every - 1), ((view.cam.x + half) >> 12) as i64);
        let mut ix = x0;
        while ix <= x1 {
            speck(grid, view, seed, ix, iz, abs_z, t);
            ix += every;
        }
    }
}

// The lattice's level of detail at depth `dz`: every 2^level-th fine point is drawn, about three columns apart.
fn detail(dz: F) -> u32 { if dz < q!(5.0) { 0 } else if dz < q!(10.0) { 1 } else if dz < q!(20.0) { 2 } else { 3 } }

// The sand a turned view sees (000-APP-0172): for each level of detail, the floor between its two depths and within
// the view's sides, a four-sided area found by turning those planes back onto the floor, scanned a fine row at a time;
// every point's own depth decides its level, so the lattice is the one the view along +z draws.
fn sand_turned(grid: &mut Grid, view: &View, seed: u64, base: i64, t: F, below: i64) {
    let (r, f) = (view.right, view.fwd);
    if f.x == 0 && f.z == 0 { return; }
    // The bottom edge's ray: no floor on it, none above it either.
    let corner = view.ray(0, grid.rows as i64 - 1);
    let edge = if view.wide > 0 { corner } else { view.up.scale((-(below << 17) / view.focal as i64) as F).add(f) };
    if edge.y >= 0 { return; }
    let nearest = div(view.cam.y - view.floor, -edge.y);
    let lift = mul(view.floor - view.cam.y, f.y); // the depth the floor's height adds
    let spread = div(view.cx, view.focal);
    let flat = mul(r.x, f.z) - mul(r.z, f.x); // the turn's determinant on the floor, cos pitch
    if flat <= q!(0.05) { return; }
    // (across, depth) on the floor back into the reef's (x, z)
    let back = |lx: F, lz: F| -> (i64, i64) {
        let lz = lz - lift;
        (view.cam.x as i64 + div(mul(f.z, lx) - mul(r.z, lz), flat) as i64, view.cam.z as i64 + div(mul(r.x, lz) - mul(f.x, lx), flat) as i64)
    };
    for (level, lo, hi) in [(0u32, 0, q!(5.0)), (1, q!(5.0), q!(10.0)), (2, q!(10.0), q!(20.0)), (3, q!(20.0), FOG_FAR + ONE / 16)] {
        let lo = lo.max(nearest).max(NEAR);
        if lo >= hi { continue; }
        let every = 1i64 << level;
        // The widest visible floor at this depth has the largest vertical offset in the band.
        let height = |depth| div(view.floor - view.cam.y - mul(depth, f.y), view.up.y).abs();
        let ymax = height(lo).max(height(hi)) + ONE / 8;
        let radius = |depth| {
            if view.wide == 0 { return (mul(spread, depth) + ONE).min(FOG_FAR); }
            let (mut a, mut b) = (0, FOG_FAR);
            for _ in 0..10 {
                let x = (a + b) / 2;
                let at = V3::new(x, ymax, depth + ONE/8);
                if mul(view.scale_at(at), x) > view.cx { b = x; } else { a = x; }
            }
            (b + ONE).min(FOG_FAR)
        };
        let (wl, wh) = (radius(lo), radius(hi));
        let quad = [back(-wl, lo), back(wl, lo), back(wh, hi), back(-wh, hi)];
        let (zmin, zmax) = (quad.iter().map(|q| q.1).min().unwrap_or(0), quad.iter().map(|q| q.1).max().unwrap_or(0));
        for iz in (zmin + 4095) >> 12..=zmax >> 12 {
            let abs_z = base + iz;
            if abs_z & (every - 1) != 0 { continue; }
            let z = iz << 12;
            // where the row crosses the area's sides
            let (mut xl, mut xr) = (i64::MAX, i64::MIN);
            for e in 0..4 {
                let (p, q) = (quad[e], quad[(e + 1) % 4]);
                if p.1 == q.1 || z < p.1.min(q.1) || z > p.1.max(q.1) { continue; }
                let x = p.0 + (z - p.1) * (q.0 - p.0) / (q.1 - p.1);
                (xl, xr) = (xl.min(x), xr.max(x));
            }
            if xl > xr { continue; }
            let mut ix = (((xl + 4095) >> 12) + every - 1) & !(every - 1);
            while ix <= xr >> 12 {
                let at = V3::new(((ix << 12) as F).wrapping_sub(view.cam.x), view.floor - view.cam.y, (z as F).wrapping_sub(view.cam.z));
                let lz = at.dot(f);
                if lz >= lo && lz < hi && detail(lz) == level { speck(grid, view, seed, ix, iz, abs_z, t); }
                ix += every;
            }
        }
    }
}

// The speck or ripple of fine point (ix, iz), the row `abs_z` absolutely: drawn when its hash says there is one.
fn speck(grid: &mut Grid, view: &View, seed: u64, ix: i64, iz: i64, abs_z: i64, t: F) {
    let key = (ix as u64).wrapping_mul(0x9E37_79B9) ^ seed;
    let h = hash01(key, abs_z as u64);
    if h <= q!(0.45) { return; }
    let x = ((ix as F) << 12) + mul(q!(0.03), hash01(abs_z as u64, key));
    // ripples: a wave across the floor, bent along it
    let wave = sin(mul(x, q!(0.668)).wrapping_add(mul(q!(0.255), sin((abs_z as F).wrapping_mul(q!(0.0052))))));
    let ripple = wave > q!(0.78) && h > q!(0.45);
    if h <= q!(0.62) && !ripple { return; }
    let p = V3::new(x, view.floor, ((iz as F) << 12) + mul(q!(0.03), h));
    if let Some(pr) = view.project(p) {
        if !(0..grid.cols as i64).contains(&pr.col()) || !(0..grid.rows as i64).contains(&pr.row()) { return; }
        let zz = (abs_z as F).wrapping_mul(q!(0.0625));
        let net = mul(sin(mul(p.x, q!(0.8)).wrapping_add(mul(q!(0.2), sin(mul(zz, q!(0.48))))).wrapping_add(spin(q!(0.364), t))),
                      sin(mul(zz, q!(0.64)).wrapping_sub(spin(q!(0.182), t)).wrapping_add(mul(p.x, q!(0.16)))));
        let shine = ONE + mul(q!(1.3), mul(clamp01(net), clamp01(net)));
        let tone = shade(rgb(196, 168, 120), mul(if ripple { q!(0.62) } else { q!(0.42) }, shine));
        grid.put(pr.col(), pr.row(), pr.z, if ripple { b'~' } else if h > q!(0.93) { b':' } else { b'.' }, view.fade(tone, pr.z, pr.row()), SAND);
    }
}

/// The anemone's arms and their points.
pub const ARMS: usize = 50;
pub const NODES: usize = 9;
const TIP: u32 = rgb(186, 228, 236);
const STEM: u32 = rgb(112, 94, 160);
const GLOW: u32 = rgb(204, 255, 247);

/// An anemone on its mound: arms of `NODES` points, each held to its rest shape, swayed by the surge and by its own
/// slow wave, pushed aside by a fish that swims into it and lit where it was touched, the light running to the tip.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Anemone {
    pub centre: V3, pub segment: i64,
    rest: [[V3; NODES]; ARMS], bend: [[V3; NODES]; ARMS], glow: [[F; NODES]; ARMS],
    side: [V3; ARMS], fore: [V3; ARMS], beat: [(F, F, F, F); ARMS], back: [F; ARMS],
}

/// The mound's radii and the arms' thickness.
pub const MOUND: V3 = V3::new(q!(0.88), q!(0.29), q!(0.64));
const ARM_R: F = q!(0.03);

impl Anemone {
    pub fn new(centre: V3, segment: i64, seed: u64) -> Self {
        let mut rng = Rng::new(hash(seed, segment as u64 ^ 0xA5E3));
        let mut a = Anemone { centre, segment, rest: [[V3::default(); NODES]; ARMS], bend: [[V3::default(); NODES]; ARMS], glow: [[0; NODES]; ARMS],
                              side: [V3::default(); ARMS], fore: [V3::default(); ARMS], beat: [(0, 0, 0, 0); ARMS], back: [0; ARMS] };
        for arm in 0..ARMS {
            let lon = rng.unit();
            let lat = q!(0.0095) + mul(q!(0.178), rng.unit()); // turns from the top of the mound
            let length = q!(0.55) + mul(q!(0.40), rng.unit());
            let (curl0, curl1) = (rng.range(-q!(0.5), q!(0.5)), rng.range(-q!(0.5), q!(0.5)));
            let normal = V3::new(mul(sin(lat), super::math::cos(lon)), super::math::cos(lat), mul(sin(lat), sin(lon)));
            let root = centre.add(V3::new(mul(normal.x, MOUND.x), mul(normal.y, MOUND.y), mul(normal.z, MOUND.z)));
            let mut aim = V3::new(mul(normal.x, q!(1.05)), mul(normal.y, q!(0.7)) + q!(0.42), normal.z);
            aim.y = aim.y.max(q!(0.30));
            let aim = aim.unit();
            let side = V3::new(aim.y, -aim.x, 0).unit(); // aim × z
            let fore = V3::new(mul(aim.y, side.z) - mul(aim.z, side.y), mul(aim.z, side.x) - mul(aim.x, side.z), mul(aim.x, side.y) - mul(aim.y, side.x));
            for n in 0..NODES {
                let u = (n as F * ONE) / (NODES as F - 1);
                let s = mul(q!(2.2), mul(u, u) - mul(q!(0.55), mul(mul(u, u), u)));
                let bend = side.scale(mul(curl0, s)).add(fore.scale(mul(curl1, s)));
                let mut p = root.add(aim.scale(mul(length, u))).add(bend.scale(length));
                p.y += mul(mul(q!(0.2), length), mul(u, u));
                a.rest[arm][n] = p;
            }
            a.side[arm] = side;
            a.fore[arm] = fore;
            a.beat[arm] = (q!(0.18) + mul(q!(0.2), rng.unit()), q!(0.18) + mul(q!(0.2), rng.unit()), rng.unit(), rng.unit());
            a.back[arm] = clamp01(div(root.z - centre.z + MOUND.z, 2 * MOUND.z));
        }
        a
    }

    /// One step: each point eases towards where the surge, its own wave and any fish put it; touched points light up.
    pub fn step(&mut self, t: F, fish: &[(V3, F)]) {
        const DT: F = super::fish::STEP;
        let push = |x: F| mul(q!(0.62), sin(spin(q!(0.136), t) - mul(q!(0.207), x))) + mul(q!(0.16), sin(spin(q!(0.364), t) + mul(q!(0.318), x)));
        for arm in 0..ARMS {
            let (f1, f2, p1, p2) = self.beat[arm];
            for n in 1..NODES {
                let u = (n as F * ONE) / (NODES as F - 1);
                let rest = self.rest[arm][n];
                let reach = mul(u, super::math::sqrt(u)); // the tip moves most
                let own = self.side[arm].scale(sin(spin(f1, t) - mul(q!(0.8), u) + p1)).add(self.fore[arm].scale(mul(q!(0.7), sin(spin(f2, t) - mul(q!(0.8), u) + p2))));
                let mut want = V3::new(mul(q!(0.3), mul(reach, push(rest.x - self.centre.x))), mul(q!(0.04), reach), mul(q!(0.08), mul(reach, push(rest.z))))
                    .add(own.scale(mul(q!(0.11), reach)));
                let here = rest.add(self.bend[arm][n]);
                for &(at, size) in fish {
                    let gap = here.sub(at);
                    let room = mul(size, q!(0.45)) + ARM_R;
                    if gap.x.abs() > room || gap.y.abs() > room || gap.z.abs() > room { continue; }
                    let d = gap.len();
                    if d < room && d > 0 {
                        want = want.add(gap.unit().scale(mul(room - d, q!(1.6))));
                        self.glow[arm][n] = ONE;
                    }
                }
                let rate = mul(q!(3.0) - mul(q!(1.8), u), DT);
                let b = &mut self.bend[arm][n];
                *b = b.add(want.sub(*b).scale(rate));
            }
            // the light fades, and runs out towards the tip
            for n in (1..NODES).rev() {
                let g = mul(self.glow[arm][n], ONE - mul(DT, q!(1.4)));
                self.glow[arm][n] = (g + mul(mul(q!(13.0), DT), self.glow[arm][n - 1] - g)).max(0);
            }
            self.glow[arm][0] = mul(self.glow[arm][0], ONE - mul(DT, q!(1.4)));
        }
    }

    pub fn shift(&mut self, dz: F) {
        self.centre.z -= dz;
        for arm in self.rest.iter_mut() { for p in arm.iter_mut() { p.z -= dz; } }
    }

    /// The mound, then every arm as a soft tube: a broken bright rim, a quiet fill lighter on the lit side, a pale tip.
    pub fn draw(&self, grid: &mut Grid, view: &View) {
        // the fleshy foot the arms grow from: quiet, like stone
        let foot = Rock { c: self.centre.sub(V3::new(0, q!(0.06), 0)), r: MOUND, tone: shade(STEM, q!(0.75)) };
        foot.draw(grid, view, ROCK, REEF);
        let Some(c) = view.project(self.centre) else { return };
        if c.z > FOG_FAR { return; }
        for arm in 0..ARMS { self.draw_arm(grid, view, arm); }
    }

    /// Arm `arm`'s points as they are now, root first.
    pub fn arm(&self, arm: usize) -> [V3; NODES] { core::array::from_fn(|n| self.rest[arm][n].add(self.bend[arm][n])) }

    /// Arm `arm`'s spine now, root first: a smooth curve through its points, the reference's cubic Hermite with each
    /// point's tangent from the points either side of it, `FINE` samples between each two points, so up close the arm
    /// bends without corners at its points (000-APP-0207).
    pub fn spine(&self, arm: usize) -> [V3; SAMPLES] {
        let p = self.arm(arm);
        core::array::from_fn(|k| {
            let (n, f) = (k / FINE, ((k % FINE) as F * ONE) / FINE as F);
            if n + 1 >= NODES { return p[NODES - 1]; }
            let m0 = p[n + 1].sub(p[n.saturating_sub(1)]).scale(ONE / 2);
            let m1 = p[(n + 2).min(NODES - 1)].sub(p[n]).scale(ONE / 2);
            let (f2, f3) = (mul(f, f), mul(mul(f, f), f));
            p[n].scale(2 * f3 - 3 * f2 + ONE).add(m0.scale(f3 - 2 * f2 + f)).add(p[n + 1].scale(3 * f2 - 2 * f3)).add(m1.scale(f3 - f2))
        })
    }

    /// Arm `arm` alone into `grid`, along its spine: where a stretch between two samples is `TUBE` columns thick or more,
    /// the arm is one tube on the screen, each cell the stretch's nearest to it against the radius, over the whole arm,
    /// as MOB's prototype does, so up close the arm stays whole and its rim lies only on its outline (000-APP-0207);
    /// thinner, a disc at each sample.
    pub fn draw_arm(&self, grid: &mut Grid, view: &View, arm: usize) {
        let depth = clamp01(q!(1.1) - mul(q!(0.7), self.back[arm])).max(q!(0.3));
        let spine = self.spine(arm);
        let ends: [Option<P2>; SAMPLES] = core::array::from_fn(|k| view.project(spine[k]));
        let last = SAMPLES - 1;
        let along = |k: usize| (k as F * ONE) / last as F;
        let glows: [F; SAMPLES] = core::array::from_fn(|k| {
            let (n, f) = (k / FINE, ((k % FINE) as F * ONE) / FINE as F);
            if n + 1 >= NODES { self.glow[arm][NODES - 1] } else { self.glow[arm][n] + mul(self.glow[arm][n + 1] - self.glow[arm][n], f) }
        });
        let tube: [bool; SAMPLES] = core::array::from_fn(|k| k < last && match (ends[k], ends[k + 1]) {
            (Some(a), Some(b)) => mul(a.s, thick(along(k))).max(mul(b.s, thick(along(k + 1)))) >= TUBE,
            _ => false,
        });
        for k in 0..SAMPLES {
            // a disc at each sample that begins a thin stretch, and at the tip after one
            if let (false, Some(pr)) = (tube[k.min(last - 1)], ends[k]) { self.bead(grid, view, arm, depth, pr, glows[k], k); }
        }
        if tube.iter().any(|&t| t) { self.tube(grid, view, arm, depth, &ends, &glows, &tube); }
    }

    // Sample `k` of an arm's spine, projected to `pr`, drawn as a disc.
    fn bead(&self, grid: &mut Grid, view: &View, arm: usize, depth: F, pr: P2, glow: F, k: usize) {
        let u = (k as F * ONE) / (SAMPLES - 1) as F;
        let r = mul(pr.s, thick(u)).max(q!(0.5)); // columns
        let (rc, rr) = ((r >> 16) as i64 + 1, (r >> 17) as i64 + 1);
        // only the grid's cells, and of them only those inside the disc and nearer than what is there: a cell the grid
        // would refuse costs no colour (000-APP-0188)
        let (c0, c1) = ((pr.col() - rc).max(0), (pr.col() + rc).min(grid.cols as i64 - 1));
        let (r0, r1) = ((pr.row() - rr).max(0), (pr.row() + rr).min(grid.rows as i64 - 1));
        let r2 = r as i64 * r as i64;
        for row in r0..=r1 {
            for col in c0..=c1 {
                if pr.z >= grid.depth[row as usize * grid.cols + col as usize] { continue; }
                let (ox, oy) = (((col << 16) + (ONE as i64 / 2)) - pr.x, (((row << 16) + (ONE as i64 / 2)) - pr.y) * 2);
                let s = ox * ox + oy * oy;
                if s >= r2 { continue; }
                let broken = (hash(arm as u64, k as u64) & 7) == 0;
                paint(grid, view, (col, row, pr.z), (ox, oy, s, r), (u, glow, depth), broken, line(-oy, ox / 2));
            }
        }
    }

    // The arm's stretches marked in `tube`, each from its sample k to k + 1, both projected, as one tube on the screen,
    // a row at a time: each cell goes to the stretch nearest it against the radius there, over the whole arm, the
    // earlier stretch on a tie, and is drawn when that is within the radius; so the rim lies on the arm's outline and
    // nowhere inside it.
    #[allow(clippy::too_many_arguments)]
    fn tube(&self, grid: &mut Grid, view: &View, arm: usize, depth: F, ends: &[Option<P2>; SAMPLES], glows: &[F; SAMPLES], tube: &[bool; SAMPLES]) {
        let last = SAMPLES - 1;
        // each stretch made ready once: its start, its way (rows counted twice, as wide as a column), the way's square's
        // inverse, its radii at both ends and its cells (rows, columns and how far from it a cell may be); None when it
        // is not drawn as a tube
        let stretches: [Option<Stretch>; SAMPLES] = core::array::from_fn(|k| {
            let (a, b) = (ends[k]?, ends.get(k + 1).copied().flatten()?);
            if !tube[k] { return None; }
            let (ex, ey) = (b.x - a.x, (b.y - a.y) * 2);
            // the way's square cut to Q16, and its inverse in Q48; a stretch shorter than a 256th of a column is a point
            let ee = (ex * ex + ey * ey) >> 16;
            let radius = |p: &P2, k: usize| mul(p.s, thick((k as F * ONE) / last as F)).max(q!(0.5));
            let (ra, rb) = (radius(&a, k), radius(&b, k + 1));
            let most = (ra.max(rb) as i64 >> 16) + 1;
            let (c0, c1) = (((a.x.min(b.x) >> 16) - most).max(0), ((a.x.max(b.x) >> 16) + most).min(grid.cols as i64 - 1));
            let (r0, r1) = (((a.y.min(b.y) >> 16) - most / 2 - 1).max(0), ((a.y.max(b.y) >> 16) + most / 2 + 1).min(grid.rows as i64 - 1));
            (c0 <= c1 && r0 <= r1).then_some(Stretch { a, b, ex, ey, inv: if ee == 0 { 0 } else { (1i64 << 48) / ee }, ra, rb,
                                                       cells: (c0, c1, r0, r1, (most + 1) << 16) })
        });
        let (top, bottom) = stretches.iter().flatten().fold((i64::MAX, i64::MIN), |(t, b), s| (t.min(s.cells.2), b.max(s.cells.3)));
        // a row's best stretch for each column: the offset's square over the radius's (Q16) above, the stretch below
        let mut best = [u64::MAX; MAX_COLS];
        for row in top..=bottom.min(grid.rows as i64 - 1) {
            let (mut left, mut right) = (i64::MAX, i64::MIN);
            let mid = (row << 16) + (ONE as i64 / 2);
            for k in 0..last {
                let Some(stretch) = &stretches[k] else { continue };
                let ((c0, c1, r0, r1, reach), a, b) = (stretch.cells, stretch.a, stretch.b);
                if row < r0 || row > r1 { continue; }
                // the columns this row can meet the stretch in: those of the stretch within the reach's rows of it,
                // widened by the reach
                let ey = b.y - a.y;
                let (lo, hi) = if ey == 0 { (0, ONE as i64) } else {
                    let (t0, t1) = (((mid - reach / 2 - a.y) << 16) / ey, ((mid + reach / 2 - a.y) << 16) / ey);
                    (t0.min(t1).max(0), t0.max(t1).min(ONE as i64))
                };
                if lo > hi { continue; }
                let (x0, x1) = (a.x + (((b.x - a.x) * lo) >> 16), a.x + (((b.x - a.x) * hi) >> 16));
                let (c0, c1) = (((x0.min(x1) - reach) >> 16).max(c0), ((x0.max(x1) + reach) >> 16).min(c1));
                if c0 > c1 { continue; }
                if left > right { best[c0 as usize..=c1 as usize].fill(u64::MAX); (left, right) = (c0, c1); }
                else {
                    if c0 < left { best[c0 as usize..left as usize].fill(u64::MAX); left = c0; }
                    if c1 > right { best[right as usize + 1..=c1 as usize].fill(u64::MAX); right = c1; }
                }
                for col in c0..=c1 {
                    let (_, _, _, d2, r) = stretch.near((col << 16) + (ONE as i64 / 2), mid);
                    let r2 = r as i64 * r as i64;
                    if d2 >= r2 { continue; }
                    // the share of the radius's square, Q16: the square over the radius's square cut to Q16 (a radius is
                    // half a column or more, so that is at least 2^14)
                    let key = (((d2 as u64) / ((r2 as u64) >> 16)) << 8) | k as u64;
                    let b = &mut best[col as usize];
                    if key < *b { *b = key; }
                }
            }
            for col in left..=right {
                let key = best[col as usize];
                if key == u64::MAX { continue; }
                let k = (key & 0xFF) as usize;
                let Some(stretch) = &stretches[k] else { continue };
                let (t, ox, oy, d2, r) = stretch.near((col << 16) + (ONE as i64 / 2), mid);
                let (a, b, u) = (stretch.a, stretch.b, (k as F * ONE + t) / last as F);
                let z = a.z + mul(b.z - a.z, t);
                if z >= grid.depth[row as usize * grid.cols + col as usize] { continue; }
                let glow = glows[k] + mul(glows[k + 1] - glows[k], t);
                paint(grid, view, (col, row, z), (ox, oy, d2, r), (u, glow, depth), (hash(arm as u64, k as u64) & 7) == 0, line(b.x - a.x, b.y - a.y));
            }
        }
    }

    pub fn sane(&self, bound: F) -> bool {
        self.rest.iter().zip(self.bend.iter()).all(|(r, b)| r.iter().zip(b.iter()).all(|(p, d)| p.z.abs() < bound && p.x.abs() < bound && d.len() < q!(2.0)))
    }
}

// A stretch of an arm's spine drawn as a tube, from one sample to the next, both projected; `ex`, `ey` its way
// (columns, rows counted twice), `inv` the way's square's inverse (Q48 over its Q16), `ra`, `rb` its radius at each end
// (columns) and `cells` the rows and columns it can reach, and how far.
struct Stretch { a: P2, b: P2, ex: i64, ey: i64, inv: i64, ra: F, rb: F, cells: (i64, i64, i64, i64, i64) }

impl Stretch {
    // The stretch's nearest point to (cx, cy): its share of the way, the offset from it (rows counted twice), the
    // offset's square and the radius there, taken straight between the ends' radii.
    fn near(&self, cx: i64, cy: i64) -> (F, i64, i64, i64, F) {
        let (dx, dy) = (cx - self.a.x, (cy - self.a.y) * 2);
        let t = (((dx * self.ex + dy * self.ey) as i128 * self.inv as i128) >> 48).clamp(0, ONE as i128) as F;
        let (ox, oy) = (dx - ((self.ex * t as i64) >> 16), dy - ((self.ey * t as i64) >> 16));
        (t, ox, oy, ox * ox + oy * oy, self.ra + mul(self.rb - self.ra, t))
    }
}

// An arm's thickness at `u` along it (units): thinning towards its rounded tip over its last tenth.
fn thick(u: F) -> F {
    if u > q!(0.9) { let w = div(u - q!(0.9), q!(0.1)); mul(ARM_R + q!(0.006), super::math::sqrt(clamp01(ONE - mul(w, w)))) + q!(0.004) }
    else { ARM_R + q!(0.008) - mul(q!(0.014), u) }
}

// A stretch of an arm this many columns thick or more is drawn as a tube (000-APP-0207), and a thinner one a disc at
// each of its samples; `FINE` samples between each two of an arm's points.
const TUBE: F = q!(1.5);
const FINE: usize = 3;
pub const SAMPLES: usize = (NODES - 1) * FINE + 1;

// One cell of an arm at (col, row) and depth z: `ox`, `oy` its offset from the arm's middle there (columns, rows
// counted twice), `s` the offset's square and `r` the arm's radius; `u` how far along the arm, its glow and the arm's
// depth in the mound. A soft fill lighter on the lit side, and a rim along `along` where the cell is near the outline,
// some of it darker (`broken`).
#[allow(clippy::too_many_arguments)]
fn paint(grid: &mut Grid, view: &View, (col, row, z): (i64, i64, F), (ox, oy, s, r): (i64, i64, i64, F), (u, glow, depth): (F, F, F), broken: bool, along: u8) {
    let tipness = super::math::smooth(div(u - q!(0.30), q!(0.62)));
    let tone = shade(mix(STEM, TIP, tipness), depth);
    let shine = mul(mul(glow, q!(0.55) + mul(q!(0.45), depth)), q!(0.25) + mul(q!(0.75), tipness));
    let d = (((s as u64).isqrt() as i64) << 16) / r as i64;
    // the lamp is up and to the left
    let lit = clamp01(q!(0.5) - ((((ox * 8 + oy * 6) / 10) << 15) / r as i64).clamp(-(ONE as i64), ONE as i64) as F);
    let rim = d > q!(0.70) as i64;
    let value = q!(0.14) + mul(q!(0.24), lit) + mul(q!(0.42), mul(tipness, tipness)) + mul(q!(0.25), shine);
    let (ch, colour) = if rim {
        (along, shade(tone, mul(q!(0.70) + mul(q!(0.45), lit) + mul(q!(0.3), tipness), if broken { q!(0.5) } else { ONE })))
    } else {
        (pick(FILL, mul(value, q!(1.25))), shade(tone, q!(0.30) + mul(q!(0.34), lit) + mul(q!(0.6), mul(tipness, tipness))))
    };
    let colour = super::math::add(colour, shade(GLOW, mul(shine, if rim { q!(0.62) } else { q!(0.34) })));
    grid.put(col, row, z, ch, view.fade(colour, z, row), REEF);
}

/// A speck of plankton hanging in the water.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mote { pub p: V3, pub phase: F }

/// The motes' box around the camera, ahead of it.
const MOTE_NEAR: F = q!(0.5);
const MOTE_FAR: F = q!(16.0);
const MOTE_SIDE: F = q!(7.0);

/// Where a mote that left the box comes back: ahead at the far end when the camera moves, anywhere when it rests.
/// `ahead` is the camera's heading across the floor (length one), the box's depth along it.
pub fn respawn(m: &mut Mote, cam: V3, ahead: V3, moving: bool, rng: &mut Rng) {
    let along = if moving { MOTE_FAR - mul(q!(1.5), rng.unit()) } else { rng.range(MOTE_NEAR, MOTE_FAR) };
    let across = rng.range(-MOTE_SIDE, MOTE_SIDE);
    let up = rng.range(-q!(1.6), q!(1.4));
    m.p = cam.add(ahead.scale(along)).add(side(ahead).scale(across)).add(V3::new(0, up, 0));
    m.phase = rng.unit();
}

// The right of a heading across the floor.
fn side(ahead: V3) -> V3 { V3::new(ahead.z, 0, -ahead.x) }

pub fn step_motes(motes: &mut [Mote], cam: V3, ahead: V3, moving: bool, t: F, rng: &mut Rng) {
    let right = side(ahead);
    for (i, m) in motes.iter_mut().enumerate() {
        m.p.y += mul(mul(q!(0.04), sin(spin(q!(0.11), t) + (i as F) * 2731)), super::fish::STEP);
        let rel = m.p.sub(cam);
        let (along, across) = (rel.dot(ahead), rel.dot(right));
        if along < MOTE_NEAR || along > MOTE_FAR + ONE || across.abs() > MOTE_SIDE + ONE { respawn(m, cam, ahead, moving, rng); }
    }
}

/// The motes in open water only: a dim speck, brighter as it twinkles.
pub fn draw_motes(motes: &[Mote], grid: &mut Grid, view: &View, t: F) {
    for m in motes {
        let Some(p) = view.project(m.p) else { continue };
        let (col, row) = (p.col(), p.row());
        if col < 0 || row < 0 || col >= grid.cols as i64 || row >= grid.rows as i64 { continue; }
        let i = row as usize * grid.cols + col as usize;
        if grid.owner[i] != WATER && grid.owner[i] != SAND { continue; }
        if p.z >= grid.depth[i] && grid.owner[i] != WATER { continue; }
        let tw = sin(spin(q!(0.3), t) + m.phase);
        let lit = clamp01(mul(tw + q!(0.4), q!(0.7)));
        let ch = if tw > q!(0.8) { b'*' } else if tw > q!(0.2) { b'+' } else { b'.' };
        let ink = shade(rgb(128, 235, 255), q!(0.16) + mul(q!(0.84), mul(lit, exp_neg(div(p.z, q!(14.0))))));
        grid.put(col, row, p.z, ch, view.fade(ink, p.z, row), MOTE);
    }
}
