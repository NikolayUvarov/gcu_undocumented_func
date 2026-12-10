//! The fish (000-APP-0171): three designs, a clownfish, a small schooling fish and a flat reef fish, each a body of
//! revolution with fins, bent by a wave that runs from head to tail and drawn as a cloud of points; and a swimmer that
//! steers, beats its tail harder to go faster and is slowed by the water. After ASCII Lab's clownfish (THIRD_PARTY.md):
//! its body profile, stripes, sway, fins, eyes and swimmer, in fixed point and with as many points as the fish covers
//! cells.
use super::draw::{line, ramp, Grid, View, FIN, FISH, FOG_FAR};
use super::math::{atan2, clamp01, cos, div, exp_neg, mix, mul, q, rgb, shade, sin, smooth, spin, turn_to, Rng, F, ONE, V3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Design { Clown, Chromis, Tang }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tail { Round, Fork, Lunate }

// A fin along the back or the belly: where it starts and ends on the body, its height and how far it leans back.
#[derive(Clone, Copy)]
struct Sheet { from: F, to: F, tall: F, lean: F }

// A design's shape, in body lengths: the half-height along the body (s 0 at the snout, 1 at the tail's root), the
// half-width as a share of it at the snout and its fall towards the tail, the fins, the eye.
struct Shape { profile: &'static [(F, F)], width: (F, F), tail: Tail, tail_len: F, spread: F, dorsal: &'static [Sheet], anal: Sheet, eye: (F, F, F) }

const CLOWN: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.03), q!(0.075)), (q!(0.08), q!(0.125)), (q!(0.16), q!(0.175)), (q!(0.30), q!(0.222)), (q!(0.45), q!(0.238)),
               (q!(0.60), q!(0.218)), (q!(0.75), q!(0.165)), (q!(0.88), q!(0.10)), (q!(0.96), q!(0.078)), (q!(1.0), q!(0.075))],
    width: (q!(0.58), q!(0.22)), tail: Tail::Round, tail_len: q!(0.31), spread: q!(0.15),
    dorsal: &[Sheet { from: q!(0.25), to: q!(0.57), tall: q!(0.15), lean: q!(0.45) }, Sheet { from: q!(0.53), to: q!(0.88), tall: q!(0.125), lean: q!(0.85) }],
    anal: Sheet { from: q!(0.62), to: q!(0.87), tall: q!(0.135), lean: q!(0.7) },
    eye: (q!(0.115), q!(0.05), q!(0.041)),
};

const CHROMIS: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.04), q!(0.06)), (q!(0.10), q!(0.10)), (q!(0.25), q!(0.15)), (q!(0.40), q!(0.165)), (q!(0.55), q!(0.155)),
               (q!(0.70), q!(0.115)), (q!(0.85), q!(0.07)), (q!(0.95), q!(0.05)), (q!(1.0), q!(0.045))],
    width: (q!(0.62), q!(0.25)), tail: Tail::Fork, tail_len: q!(0.34), spread: q!(0.12),
    dorsal: &[Sheet { from: q!(0.30), to: q!(0.78), tall: q!(0.10), lean: q!(0.6) }],
    anal: Sheet { from: q!(0.60), to: q!(0.86), tall: q!(0.08), lean: q!(0.7) },
    eye: (q!(0.12), q!(0.04), q!(0.052)),
};

const TANG: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.03), q!(0.05)), (q!(0.08), q!(0.12)), (q!(0.18), q!(0.26)), (q!(0.32), q!(0.36)), (q!(0.45), q!(0.38)),
               (q!(0.60), q!(0.34)), (q!(0.75), q!(0.24)), (q!(0.88), q!(0.12)), (q!(0.96), q!(0.07)), (q!(1.0), q!(0.06))],
    width: (q!(0.26), q!(0.10)), tail: Tail::Lunate, tail_len: q!(0.27), spread: q!(0.13),
    dorsal: &[Sheet { from: q!(0.16), to: q!(0.90), tall: q!(0.13), lean: q!(0.5) }],
    anal: Sheet { from: q!(0.42), to: q!(0.90), tall: q!(0.12), lean: q!(0.55) },
    eye: (q!(0.14), q!(0.10), q!(0.045)),
};

fn shape(design: Design) -> &'static Shape { match design { Design::Clown => &CLOWN, Design::Chromis => &CHROMIS, Design::Tang => &TANG } }

impl Shape {
    // The half-height at `s` (0 snout, 1 tail root), interpolated along the profile.
    fn half_height(&self, s: F) -> F {
        let p = self.profile;
        let s = s.clamp(0, ONE);
        for w in p.windows(2) {
            let ((s0, h0), (s1, h1)) = (w[0], w[1]);
            if s <= s1 { return h0 + mul(h1 - h0, div(s - s0, (s1 - s0).max(1))); }
        }
        p[p.len() - 1].1
    }
    fn half_width(&self, s: F) -> F { mul(self.half_height(s), self.width.0 - mul(self.width.1, s)) }
}

const ORANGE: u32 = rgb(255, 122, 22);
const DEEP: u32 = rgb(238, 66, 18);
const FACE: u32 = rgb(255, 168, 52);
const WHITE: u32 = rgb(250, 248, 240);
const DARK: u32 = rgb(84, 62, 112);
const RIM: u32 = rgb(205, 222, 255);

// The flank's colour at `s` along the body and `v` up it (−1 belly, 1 back), and its kind: 0 plain, 1 a light band,
// 2 the band's dark border.
fn flank(design: Design, s: F, v: F) -> (u32, u8) {
    match design {
        Design::Clown => {
            // three white bands with dark borders, the middle one bulging forward at the flank's middle
            let bulge = exp_neg(div(mul(v, v), q!(0.3025)));
            let v2 = mul(v, v);
            let bands = [(q!(0.215) + mul(q!(0.035), v2), q!(0.335) + mul(q!(0.02), v2)), (q!(0.515) - mul(q!(0.055), bulge), q!(0.655) - mul(q!(0.02), bulge)), (q!(0.905), q!(0.985))];
            let mut kind = 0;
            for (a, b) in bands {
                if s > a - q!(0.016) && s < b + q!(0.016) { kind = 2; }
                if s > a && s < b { kind = 1; }
            }
            let top = smooth(mul(v, q!(0.9)));
            let mut base = mix(ORANGE, DEEP, top / 2);
            if s < q!(0.2) { base = mix(base, FACE, q!(0.55)); }
            (match kind { 1 => WHITE, 2 => DARK, _ => base }, kind)
        }
        Design::Chromis => {
            let up = clamp01((v + ONE) / 2);
            let base = mix(rgb(170, 236, 226), rgb(36, 128, 178), up);
            if s > q!(0.92) { (mix(base, rgb(20, 60, 110), q!(0.5)), 0) } else { (base, 0) }
        }
        Design::Tang => {
            let up = clamp01((v + ONE) / 2);
            let base = mix(rgb(255, 226, 70), rgb(228, 168, 16), up);
            if s > q!(0.955) { (WHITE, 1) } else { (base, 0) }
        }
    }
}

fn fin_colour(design: Design) -> u32 {
    match design { Design::Clown => mix(ORANGE, FACE, q!(0.06)), Design::Chromis => rgb(90, 170, 210), Design::Tang => rgb(250, 210, 50) }
}

/// What a fish does: lives at an anemone, wanders the reef, or swims in a school after another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role { Resident { home: V3, station: i64 }, Wander, Follow { leader: u64, offset: V3 } }

/// One fish: who it is, where it is and how it swims. Its pose survives anything around it changing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Fish {
    pub id: u64, pub design: Design, pub length: F, pub role: Role,
    /// Its number for people (000-APP-0172): the order the reef made it in, from 1; `aquarium-follow` names it.
    pub tag: u32,
    pub pos: V3, pub yaw: F, pub pitch: F, pub speed: F, pub effort: F, pub phase: F, pub spin: F,
    /// Where it heads, how hard it wants to swim there, and for how long more it keeps that aim (seconds).
    pub target: V3, pub cruise: F, pub timer: F, pub rest: F,
    pub rng: Rng,
}

/// The step of every simulation: 50 ms.
pub const STEP: F = q!(0.05);
const THRUST: F = q!(2.1);
const DRAG2: F = q!(2.2);
const DRAG1: F = q!(0.6);

impl Fish {
    pub fn new(id: u64, design: Design, length: F, role: Role, pos: V3, yaw: F, rng: Rng) -> Self {
        Self { id, design, length, role, tag: 0, pos, yaw, pitch: 0, speed: q!(0.2), effort: q!(0.5), phase: 0, spin: 0, target: pos, cruise: q!(0.6), timer: 0, rest: 0, rng }
    }

    /// The direction it swims in.
    pub fn heading(&self) -> V3 { let cp = cos(self.pitch); V3::new(mul(cos(self.yaw), cp), sin(self.pitch), mul(sin(self.yaw), cp)) }

    /// One step of 50 ms: turn towards the target, beat the tail as hard as it wants to go, be slowed by the water.
    pub fn step(&mut self) {
        let to = self.target.sub(self.pos);
        let dist = to.len().max(q!(0.01));
        let swing = turn_to(self.yaw, atan2(to.z, to.x));
        let resting = self.rest > 0;
        if resting { self.rest -= STEP; }
        // A fish that is not swimming yet cannot turn fast.
        let eager = if resting { q!(0.35) } else { q!(0.5) + mul(q!(2.4), self.effort) };
        let turn = mul(swing, eager).clamp(-q!(0.3), q!(0.3)); // turns a second
        self.spin = turn;
        self.yaw = self.yaw.wrapping_add(mul(turn, STEP));
        let climb = div(to.y, dist).clamp(-q!(0.6), q!(0.6));
        self.pitch += mul(mul(climb, q!(0.11)) - self.pitch, mul(q!(1.5), STEP));
        // It eases off to make a tight turn, and glides to a halt while it rests.
        let c = cos(swing).max(0);
        let mut want = if resting { 0 } else { mul(self.cruise, q!(0.4) + mul(q!(0.6), mul(c, c))) };
        if !resting && dist < q!(0.35) { want = mul(want, q!(0.5) + dist); }
        let rate = if want < self.effort { q!(2.2) } else { q!(1.1) + mul(q!(2.2), (want - q!(1.2)).max(0)) };
        self.effort += mul(mul(want - self.effort, rate), STEP);
        let hz = q!(0.7) + mul(q!(1.05), self.effort);
        self.phase = self.phase.wrapping_add(mul(hz, STEP));
        let beat = sin(self.phase.wrapping_sub(q!(0.143)));
        let push = mul(mul(THRUST, self.effort), q!(0.3) + mul(q!(0.7), mul(beat, beat)));
        let v = self.speed;
        self.speed += mul(push - mul(mul(DRAG2, v), v.abs()) - mul(DRAG1, v), STEP);
        self.speed = self.speed.clamp(0, q!(3.0));
        // In body lengths: a small fish covers less water for the same effort.
        let scale = mul(self.length, q!(1.6));
        self.pos = self.pos.add(self.heading().scale(mul(mul(self.speed, scale), STEP)));
        if self.timer > 0 { self.timer -= STEP; }
    }

    // The body's sideways bend at `s` along it (body lengths): a wave from head to tail, the head swinging a little the
    // other way, and a turn bending the spine into a C.
    fn sway(&self, s: F) -> F {
        let effort = (q!(0.5) + mul(q!(1.25), self.effort)).min(2 * ONE);
        let wave = mul(q!(0.014) + mul(q!(0.105), mul(s, s)), sin(self.phase.wrapping_sub(mul(q!(0.541), s))));
        let bend = mul(q!(0.69), self.spin).clamp(-q!(0.2), q!(0.2));
        let d = s - q!(0.25);
        mul(effort, wave) + mul(bend, mul(d, d)) * d.signum()
    }

    /// Its points into `grid` as `view` sees them, as many as the cells it covers; `t` (seconds) moves its fins.
    pub fn draw(&self, grid: &mut Grid, view: &View, t: F) {
        let Some(centre) = view.project(self.pos) else { return };
        if centre.z > FOG_FAR { return; }
        let shape = shape(self.design);
        let length = self.length;
        let cols = mul(centre.s, length); // columns the fish spans (Q16)
        if cols < q!(0.5) { return; }
        let margin = cols as i64 * 2;
        if centre.x + margin < 0 || centre.x - margin > (grid.cols as i64) << 16 || centre.y + margin < 0 || centre.y - margin > (grid.rows as i64) << 16 { return; }
        let pose = Pose::new(self);
        let light = V3::new(q!(-0.451), q!(0.752), q!(-0.481));
        // halfway between the light and the way to the camera: the glint
        let half = if view.level { V3::new(q!(-0.263), q!(0.438), q!(-0.860)) } else { light.sub(view.fwd).unit() };
        // The body: rings along it, as many as it covers columns twice, each of as many points as it covers rows.
        let ns = ((cols >> 15) as usize).clamp(8, 160);
        let rows = mul(cols, 2 * q!(0.24)) / 2;
        let nt = ((rows >> 14) as usize + 8).clamp(10, 64);
        let mut ring = [(0, 0); 64];
        for (j, r) in ring.iter_mut().enumerate().take(nt) { let th = (j as F * ONE) / nt as F; *r = (sin(th), cos(th)); }
        for i in 0..=ns {
            let s = (i as F * ONE) / ns as F;
            let (h, w) = (shape.half_height(s), shape.half_width(s));
            let x = mul(q!(0.45) - s, length);
            let sw = mul(self.sway(s), length);
            for &(v, c) in ring.iter().take(nt) {
                let local = V3::new(x, mul(mul(h, v), length), mul(mul(w, c), length) + sw);
                let n = pose.turn(V3::new(0, mul(v, w), mul(c, h)).unit());
                if n.dot(view.fwd) > q!(0.45) { continue; } // turned away from the camera
                let (base, kind) = flank(self.design, s, v);
                let lit = clamp01(n.dot(light));
                let glint = { let g = clamp01(n.dot(half)); let g2 = mul(g, g); let g4 = mul(g2, g2); let g8 = mul(g4, g4); mul(mul(g8, g4), g2) };
                let (tone, lum) = match kind {
                    2 => (base, q!(0.42)),
                    1 => (shade(base, q!(0.82) + mul(q!(0.18), lit)), q!(0.86) + mul(q!(0.14), lit)),
                    _ => (shade(base, q!(0.42) + mul(q!(0.58), lit)), q!(0.66) + mul(q!(0.3), lit)),
                };
                let (tone, lum) = if kind == 2 { (tone, lum) } else { (super::math::add(tone, shade(rgb(255, 255, 255), mul(q!(0.75), glint))), clamp01(lum + mul(q!(0.3), glint))) };
                let Some(p) = view.project(pose.place(local)) else { continue };
                grid.put(p.col(), p.row(), p.z, ramp(lum), view.fade(tone, p.z, p.row()), FISH);
            }
        }
        let fin = fin_colour(self.design);
        // Fins: rays from a root on the body, each drawn as a line of the slash that fits it on the screen.
        let rays = |count: F| ((mul(cols, count) >> 16) as usize).clamp(4, 64);
        let ray = |grid: &mut Grid, root: V3, tip: V3, dark: bool| self.ray(grid, view, &pose, root, tip, fin, dark);
        for (k, sheet) in shape.dorsal.iter().chain(core::iter::once(&shape.anal)).enumerate() {
            let below = k == shape.dorsal.len();
            let n = rays(mul(sheet.to - sheet.from, q!(2.5)));
            for a in 0..=n {
                let u = (a as F * ONE) / n.max(1) as F;
                let s = sheet.from + mul(sheet.to - sheet.from, u);
                let reach = mul(sheet.tall, sin(u / 2).max(0)); // high in the middle
                let h = mul(mul(shape.half_height(s), q!(0.93)), length);
                let root = V3::new(mul(q!(0.45) - s, length), if below { -h } else { h }, mul(self.sway(s), length));
                let flutter = mul(mul(q!(0.05), reach), sin(spin(q!(1.1), t) - mul(q!(1.27), u) - if below { q!(0.16) } else { 0 }));
                let tip = V3::new(root.x - mul(mul(sheet.lean, reach), length), root.y + mul(if below { -reach } else { reach }, length),
                                  mul(self.sway(s + mul(sheet.lean, reach)), length) + mul(flutter, length));
                ray(grid, root, tip, false);
            }
        }
        // The tail: a fan of rays carrying the body's wave further.
        let n = rays(q!(1.8));
        let root_x = mul(-q!(0.55), length);
        for a in 0..=n {
            let u = ((a as F * 2 * ONE) / n.max(1) as F) - ONE; // −1 .. 1
            let reach = match shape.tail {
                Tail::Round => mul(shape.tail_len, ONE - mul(q!(0.13), mul(u, u))),
                Tail::Fork => mul(shape.tail_len, q!(0.45) + mul(q!(0.55), mul(u, u))),
                Tail::Lunate => mul(shape.tail_len, q!(0.55) + mul(q!(0.45), mul(mul(u, u), mul(u, u)))),
            };
            let phi = mul(shape.spread, u);
            let root = V3::new(root_x, mul(mul(q!(0.07), u), length), mul(self.sway(ONE), length));
            let tip_s = ONE + reach;
            let tip = V3::new(root_x - mul(mul(cos(phi), reach), length), root.y + mul(mul(sin(phi), reach), length),
                              mul(self.sway(tip_s), length) + mul(mul(q!(0.03), sin(spin(q!(0.95), t) - mul(q!(0.4), u.abs()))), length));
            ray(grid, root, tip, u.abs() > q!(0.9));
        }
        // A pectoral fin on the side the camera sees, beating like an oar.
        let side = if pose.turn(V3::new(0, 0, ONE)).dot(view.fwd) < 0 { ONE } else { -ONE };
        let n = rays(q!(0.8));
        let beat = sin(spin(q!(1.3), t) + (self.id as F & 0xFFFF));
        for a in 0..=n {
            let u = ((a as F * 2 * ONE) / n.max(1) as F) - ONE;
            let root = V3::new(mul(q!(0.075), length), -mul(q!(0.07), length), mul(side, mul(shape.half_width(q!(0.375)), length)));
            let open = q!(0.11) + mul(q!(0.06), beat);
            let r = mul(q!(0.2), length);
            let tip = V3::new(root.x - mul(r, cos(open + mul(q!(0.12), u))), root.y + mul(mul(r, q!(0.7)), sin(mul(q!(0.12), u)) - q!(0.02)), root.z + mul(side, mul(r, sin(open))));
            ray(grid, root, tip, false);
        }
        // The eye, on the side the camera sees.
        let (es, ey, er) = shape.eye;
        let eye = V3::new(mul(q!(0.45) - es, length), mul(ey, length), mul(side, mul(shape.half_width(es) + q!(0.02), length)) + mul(self.sway(es), length));
        if let Some(p) = view.project(pose.place(eye)) {
            let r = mul(p.s, mul(er, length)); // columns
            let z = p.z - q!(0.01);
            if r < q!(0.9) {
                grid.put(p.col(), p.row(), z, b'o', view.fade(rgb(58, 34, 30), p.z, p.row()), FISH);
            } else {
                let (rc, rr) = (r >> 16, r >> 17);
                for dr in -rr - 1..=rr + 1 {
                    for dc in -rc - 1..=rc + 1 {
                        let (dx, dy) = ((dc as i64) << 16, (dr as i64) << 17);
                        let d = (((dx * dx + dy * dy) as u64).isqrt() as i64) << 16;
                        let d = (d / r.max(1) as i64) as F;
                        if d > ONE { continue; }
                        let (ch, colour) = if d < q!(0.6) { (b'@', rgb(58, 34, 30)) } else { (b'o', rgb(255, 190, 96)) };
                        let colour = if dr < 0 && dc < 0 && d > q!(0.3) && d < q!(0.6) { rgb(235, 225, 215) } else { colour };
                        grid.put(p.col() + dc as i64, p.row() + dr as i64, z, ch, view.fade(colour, p.z, p.row()), FISH);
                    }
                }
            }
        }
    }

    // A fin's ray from `root` to `tip` (in the fish's own frame): projected at both ends and drawn between them, its
    // dark margin and pale rim at the far end.
    #[allow(clippy::too_many_arguments)]
    fn ray(&self, grid: &mut Grid, view: &View, pose: &Pose, root: V3, tip: V3, colour: u32, dark: bool) {
        let (Some(a), Some(b)) = (view.project(pose.place(root)), view.project(pose.place(tip))) else { return };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let cells = ((dx.abs().max(dy.abs()) >> 16) + 1).min(64);
        let ch = line(dx, dy);
        for k in 0..=cells {
            let f = (k << 16) / cells.max(1); // Q16
            let (x, y) = (a.x + ((dx * f) >> 16), a.y + ((dy * f) >> 16));
            let z = a.z + mul(b.z - a.z, f as F);
            let tone = if f > q!(0.93) as i64 { RIM } else if f > q!(0.76) as i64 || dark { DARK } else { shade(colour, q!(0.72) + mul(q!(0.2), f as F)) };
            grid.put(x >> 16, y >> 16, z, ch, view.fade(tone, z, y >> 16), FIN);
        }
    }

    /// Whether any number in it is beyond the bounds the reef keeps (a sign of an overflow).
    pub fn sane(&self, bound: F) -> bool {
        [self.pos.x, self.pos.y, self.pos.z, self.target.x, self.target.y, self.target.z].iter().all(|v| v.abs() < bound)
            && (0..=q!(3.0)).contains(&self.speed) && self.effort.abs() < 4 * ONE && self.length > 0
    }

    pub fn shift(&mut self, dz: F) {
        self.pos.z -= dz;
        self.target.z -= dz;
        match &mut self.role {
            Role::Resident { home, .. } => home.z -= dz,
            Role::Wander | Role::Follow { .. } => {}
        }
    }
}

// The fish's turn: pitched about its own z, then turned about y; and its place.
struct Pose { cy: F, sy: F, cp: F, sp: F, at: V3 }

impl Pose {
    fn new(f: &Fish) -> Self { Self { cy: cos(f.yaw), sy: sin(f.yaw), cp: cos(f.pitch), sp: sin(f.pitch), at: f.pos } }
    fn turn(&self, v: V3) -> V3 {
        let (x1, y1) = (mul(v.x, self.cp) - mul(v.y, self.sp), mul(v.x, self.sp) + mul(v.y, self.cp));
        V3::new(mul(x1, self.cy) - mul(v.z, self.sy), y1, mul(x1, self.sy) + mul(v.z, self.cy))
    }
    fn place(&self, v: V3) -> V3 { self.turn(v).add(self.at) }
}
