//! The fish (000-APP-0171): three designs, a clownfish, a small schooling fish and a flat reef fish, each a body of
//! revolution with fins, bent by a wave that runs from head to tail and drawn as a cloud of points; and a swimmer that
//! steers, beats its tail harder to go faster and is slowed by the water. After ASCII Lab's clownfish (THIRD_PARTY.md):
//! its body profile, stripes, sway, fins, eyes and swimmer, in fixed point and with as many points as the fish covers
//! cells. 000-APP-0173 adds a unicornfish, its horn ahead of its eyes, and a moray, long and finned along its back,
//! that swims with more than a whole wave along its body, its head raised; and the hunger that sends a fish to food.
use super::draw::{line, ramp, Grid, View, FIN, FISH, FOG_FAR};
use super::math::{atan2, clamp01, cos, div, exp_neg, hash, mix, mul, q, rgb, shade, sin, smooth, spin, turn_to, Rng, F, ONE, V3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Design { Clown, Chromis, Tang, Unicorn, Moray }

/// Every design, in order.
pub const DESIGNS: [Design; 5] = [Design::Clown, Design::Chromis, Design::Tang, Design::Unicorn, Design::Moray];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tail { Round, Fork, Lunate, None }

/// How finely the fish are drawn (`aquarium-detail`, 000-APP-0180): their bodies' rings, each ring's points and their
/// fins' rays, halved or half as many again; how they swim is the same at every detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Detail { Low, #[default] Normal, High }

impl Detail {
    pub const ALL: [Detail; 3] = [Detail::Low, Detail::Normal, Detail::High];
    pub fn name(self) -> &'static str { match self { Detail::Low => "low", Detail::Normal => "normal", Detail::High => "high" } }
    pub fn parse(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|d| d.name() == name) }
    // `n` at normal detail, between `lo` and `hi` there, as many at this detail, its bounds with it.
    fn of(self, n: usize, lo: usize, hi: usize) -> usize {
        match self { Detail::Low => (n / 2).clamp(lo / 2, hi / 2), Detail::Normal => n.clamp(lo, hi), Detail::High => (n * 3 / 2).clamp(lo * 3 / 2, hi * 3 / 2) }
    }
}

// A fin along the back or the belly: where it starts and ends on the body, its height and how far it leans back.
#[derive(Clone, Copy)]
struct Sheet { from: F, to: F, tall: F, lean: F }

// A design's shape, in body lengths: the half-height along the body (s 0 at the snout, 1 at the tail's root), the
// half-width as a share of it at the snout and its fall towards the tail, the fins, the eye; the wave along the body
// (its amplitude a0 + a1 s + a2 s² and the turns it lags by along the body), the body lengths a stroke carries it, the
// rows it covers as a share of its columns, whether it has pectoral fins, the horn's length, how far the head is
// raised, how far the wave's plane leans from the level (turns: a moray's shows from the side) and whether its fins
// are one ribbon along the body (000-APP-0173).
struct Shape { profile: &'static [(F, F)], width: (F, F), tail: Tail, tail_len: F, spread: F, dorsal: &'static [Sheet], anal: Sheet, eye: (F, F, F),
               wave: (F, F, F, F), pace: F, girth: F, pectoral: bool, horn: F, lift: F, roll: F, ribbon: bool }

// The fish's swimming: a wave mostly at the tail, half a turn along the body.
const FISH_WAVE: (F, F, F, F) = (q!(0.014), 0, q!(0.105), q!(0.541));

const CLOWN: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.03), q!(0.075)), (q!(0.08), q!(0.125)), (q!(0.16), q!(0.175)), (q!(0.30), q!(0.222)), (q!(0.45), q!(0.238)),
               (q!(0.60), q!(0.218)), (q!(0.75), q!(0.165)), (q!(0.88), q!(0.10)), (q!(0.96), q!(0.078)), (q!(1.0), q!(0.075))],
    width: (q!(0.58), q!(0.22)), tail: Tail::Round, tail_len: q!(0.31), spread: q!(0.15),
    dorsal: &[Sheet { from: q!(0.25), to: q!(0.57), tall: q!(0.15), lean: q!(0.45) }, Sheet { from: q!(0.53), to: q!(0.88), tall: q!(0.125), lean: q!(0.85) }],
    anal: Sheet { from: q!(0.62), to: q!(0.87), tall: q!(0.135), lean: q!(0.7) },
    eye: (q!(0.115), q!(0.05), q!(0.041)),
    wave: FISH_WAVE, pace: q!(1.6), girth: q!(0.24), pectoral: true, horn: 0, lift: 0, roll: 0, ribbon: false,
};

const CHROMIS: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.04), q!(0.06)), (q!(0.10), q!(0.10)), (q!(0.25), q!(0.15)), (q!(0.40), q!(0.165)), (q!(0.55), q!(0.155)),
               (q!(0.70), q!(0.115)), (q!(0.85), q!(0.07)), (q!(0.95), q!(0.05)), (q!(1.0), q!(0.045))],
    width: (q!(0.62), q!(0.25)), tail: Tail::Fork, tail_len: q!(0.34), spread: q!(0.12),
    dorsal: &[Sheet { from: q!(0.30), to: q!(0.78), tall: q!(0.10), lean: q!(0.6) }],
    anal: Sheet { from: q!(0.60), to: q!(0.86), tall: q!(0.08), lean: q!(0.7) },
    eye: (q!(0.12), q!(0.04), q!(0.052)),
    wave: FISH_WAVE, pace: q!(1.6), girth: q!(0.24), pectoral: true, horn: 0, lift: 0, roll: 0, ribbon: false,
};

const TANG: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.03), q!(0.05)), (q!(0.08), q!(0.12)), (q!(0.18), q!(0.26)), (q!(0.32), q!(0.36)), (q!(0.45), q!(0.38)),
               (q!(0.60), q!(0.34)), (q!(0.75), q!(0.24)), (q!(0.88), q!(0.12)), (q!(0.96), q!(0.07)), (q!(1.0), q!(0.06))],
    width: (q!(0.26), q!(0.10)), tail: Tail::Lunate, tail_len: q!(0.27), spread: q!(0.13),
    dorsal: &[Sheet { from: q!(0.16), to: q!(0.90), tall: q!(0.13), lean: q!(0.5) }],
    anal: Sheet { from: q!(0.42), to: q!(0.90), tall: q!(0.12), lean: q!(0.55) },
    eye: (q!(0.14), q!(0.10), q!(0.045)),
    wave: FISH_WAVE, pace: q!(1.6), girth: q!(0.24), pectoral: true, horn: 0, lift: 0, roll: 0, ribbon: false,
};

// A unicornfish: an oval, flat body with a steep forehead, a bony horn ahead of its eyes, long low fins and a lunate
// tail.
const UNICORN: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.03), q!(0.06)), (q!(0.08), q!(0.14)), (q!(0.16), q!(0.22)), (q!(0.30), q!(0.28)), (q!(0.45), q!(0.30)),
               (q!(0.60), q!(0.27)), (q!(0.75), q!(0.19)), (q!(0.88), q!(0.10)), (q!(0.96), q!(0.065)), (q!(1.0), q!(0.06))],
    width: (q!(0.30), q!(0.12)), tail: Tail::Lunate, tail_len: q!(0.30), spread: q!(0.16),
    dorsal: &[Sheet { from: q!(0.18), to: q!(0.92), tall: q!(0.10), lean: q!(0.5) }],
    anal: Sheet { from: q!(0.45), to: q!(0.92), tall: q!(0.09), lean: q!(0.55) },
    eye: (q!(0.17), q!(0.08), q!(0.042)),
    wave: FISH_WAVE, pace: q!(1.4), girth: q!(0.30), pectoral: true, horn: q!(0.26), lift: 0, roll: 0, ribbon: false,
};

// A moray: long, thin and flat towards the tail, one low fin along the back and the belly that meets at the tail, no
// pectoral fins, and more than a whole wave along the body; it swims with its head raised.
const MORAY: Shape = Shape {
    profile: &[(q!(0.0), q!(0.0)), (q!(0.015), q!(0.02)), (q!(0.04), q!(0.032)), (q!(0.10), q!(0.04)), (q!(0.30), q!(0.043)), (q!(0.60), q!(0.04)),
               (q!(0.80), q!(0.031)), (q!(0.93), q!(0.019)), (q!(1.0), q!(0.007))],
    width: (q!(0.85), q!(0.55)), tail: Tail::None, tail_len: 0, spread: 0,
    dorsal: &[Sheet { from: q!(0.13), to: q!(1.0), tall: q!(0.026), lean: q!(0.3) }],
    anal: Sheet { from: q!(0.48), to: q!(1.0), tall: q!(0.02), lean: q!(0.3) },
    eye: (q!(0.045), q!(0.02), q!(0.018)),
    wave: (q!(0.018), q!(0.05), q!(0.025), q!(1.45)), pace: q!(0.5), girth: q!(0.06), pectoral: false, horn: 0, lift: q!(0.05), roll: q!(0.1), ribbon: true,
};

fn shape(design: Design) -> &'static Shape {
    match design { Design::Clown => &CLOWN, Design::Chromis => &CHROMIS, Design::Tang => &TANG, Design::Unicorn => &UNICORN, Design::Moray => &MORAY }
}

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
    // How far the body is raised at `s`: the head, over its first 0.3.
    fn rise(&self, s: F) -> F { if self.lift == 0 { 0 } else { mul(self.lift, smooth(div(q!(0.3) - s, q!(0.3)))) } }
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
        Design::Unicorn => {
            // olive grey, paler below, and the blue plates at the tail's root
            let up = clamp01((v + ONE) / 2);
            let base = mix(rgb(178, 194, 184), rgb(92, 112, 116), up);
            if s > q!(0.86) && s < q!(0.93) && v.abs() < q!(0.5) { (rgb(84, 156, 238), 1) } else { (base, 0) }
        }
        Design::Moray => {
            // green over yellow, mottled with dark blotches
            let up = clamp01((v + ONE) / 2);
            let base = mix(rgb(204, 210, 96), rgb(96, 128, 44), up);
            let spot = mul(sin(mul(s, q!(13.0)) + mul(v, q!(0.9))), sin(mul(s, q!(7.0)) - mul(v, q!(1.3)) + q!(0.2)));
            if spot > q!(0.3) { (shade(base, q!(0.5)), 0) } else { (base, 0) }
        }
    }
}

fn fin_colour(design: Design) -> u32 {
    match design {
        Design::Clown => mix(ORANGE, FACE, q!(0.06)), Design::Chromis => rgb(90, 170, 210), Design::Tang => rgb(250, 210, 50),
        Design::Unicorn => rgb(112, 134, 156), Design::Moray => rgb(118, 150, 52),
    }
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
    /// How hungry it is (0..ONE, 000-APP-0173), the food it goes for (its segment and number there), and the seconds
    /// left of the moment it saw it, when it glides and turns its head to it.
    pub hunger: F, pub prey: Option<(i64, u8)>, pub stare: F,
    /// The way the steering model last wanted it to swim, in the world (000-APP-0174); None, its rules steer it.
    pub steer: Option<V3>,
    /// Away from the bodies too near it this step (000-APP-0191): added to the way it wants to swim.
    pub avoid: V3,
    /// A long fish's spine (000-APP-0177): a turn of its head travels down it as it swims; straight for the others.
    pub spine: Spine,
    pub rng: Rng,
}

/// The joints of a long fish's spine, head to tail, each a sixteenth of its length.
pub const JOINTS: usize = 16;
/// The most a joint turns from the one before it and from the head (turns); the joints a turn travels down a second
/// even while the fish is still; and how far a long fish's head turns as it swims its length (turns), beside a slow
/// turn on the spot: no sharper than its spine can follow.
const BEND: F = q!(0.04);
const MOST: F = q!(0.2);
const CREEP: F = q!(2.0);
const TURN_A_LENGTH: F = q!(0.2);
const TURN_STILL: F = q!(0.03);

/// Each joint's heading and pitch against the head's (turns): where the head pointed when the fish was that far back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spine { pub yaw: [F; JOINTS], pub pitch: [F; JOINTS] }

impl Spine {
    /// One step: the head turned by `dyaw` and `dpitch` (turns) and the fish swam `swum` of its length. Each joint keeps
    /// its way while the head turns, then takes the way of the joint before it as far as the fish swam in joints, from
    /// the tail up, so a turn reaches the tail when the fish has swum its length, and slowly while it is still.
    pub fn follow(&mut self, dyaw: F, dpitch: F, swum: F) {
        let f = (swum.max(0) * JOINTS as F + mul(CREEP, STEP)).min(ONE);
        for (offs, d) in [(&mut self.yaw, dyaw), (&mut self.pitch, dpitch)] {
            for k in (0..JOINTS).rev() {
                let before = if k == 0 { 0 } else { offs[k - 1] - d };
                let o = offs[k] - d;
                offs[k] = o + mul(before - o, f);
            }
            // then bounded from the head down: each joint within its bend of the one before it, and of the head
            let mut before = 0;
            for o in offs.iter_mut() { *o = (*o).clamp(before - BEND, before + BEND).clamp(-MOST, MOST); before = *o; }
        }
    }

    /// Where the spine puts the body's point `s` along it (body lengths from the snout, beyond 1 the last joint's way),
    /// against a straight body `length` long: forward, up and sideways in the fish's own frame.
    pub fn at(&self, s: F, length: F) -> V3 {
        let mut o = V3::default();
        for k in 0..JOINTS {
            let part = (s.saturating_mul(JOINTS as F) - k as F * ONE).clamp(0, if k == JOINTS - 1 { F::MAX } else { ONE }) / JOINTS as F;
            if part == 0 { break; }
            let (cy, sy, cp, sp) = (cos(self.yaw[k]), sin(self.yaw[k]), cos(self.pitch[k]), sin(self.pitch[k]));
            o = o.add(V3::new(mul(part, ONE - mul(cp, cy)), -mul(part, sp), -mul(part, mul(cp, sy))));
        }
        o.scale(length)
    }
}

/// The points a body's spine is taken at to keep clear (000-APP-0191): a long fish's five, two for the others.
pub const SPINE_POINTS: usize = 5;

/// A fish's body as the others keep clear of it (000-APP-0191): points along its spine in the world, head first, the
/// radius about them that holds its body and fins, its middle, and the reach from there that holds them all.
#[derive(Clone, Copy, Debug, Default)]
pub struct Body { pub at: [V3; SPINE_POINTS], pub n: usize, pub r: F, pub mid: V3, pub reach: F }

impl Body {
    /// The body moved by `by`.
    pub fn moved(&mut self, by: V3) {
        for p in self.at[..self.n].iter_mut() { *p = p.add(by); }
        self.mid = self.mid.add(by);
    }
}

/// The step of every simulation: 50 ms.
pub const STEP: F = q!(0.05);
const THRUST: F = q!(2.1);
const DRAG2: F = q!(2.2);
const DRAG1: F = q!(0.6);
/// Hunger rises from none to full in a minute; a fish more hungry than half looks for food.
pub const HUNGER_RISE: F = q!(0.05) / 60;
pub const HUNGRY: F = q!(0.5);
/// How long it stares at food it has just seen (ASCII Lab's pause).
pub const STARE: F = q!(0.55);

impl Fish {
    pub fn new(id: u64, design: Design, length: F, role: Role, pos: V3, yaw: F, rng: Rng) -> Self {
        // hungry from none to half at first, from its identity alone
        let hunger = (hash(id, 0xF00D) & 0x7FFF) as F;
        Self { id, design, length, role, tag: 0, pos, yaw, pitch: 0, speed: q!(0.2), effort: q!(0.5), phase: 0, spin: 0, target: pos, cruise: q!(0.6), timer: 0, rest: 0,
               hunger, prey: None, stare: 0, steer: None, avoid: V3::default(), spine: Spine::default(), rng }
    }

    /// Where its mouth is: at the snout, 0.45 of its length ahead of its middle.
    pub fn mouth(&self) -> V3 { self.pos.add(self.heading().scale(mul(self.length, q!(0.45)))) }

    /// The direction it swims in.
    pub fn heading(&self) -> V3 { let cp = cos(self.pitch); V3::new(mul(cos(self.yaw), cp), sin(self.pitch), mul(sin(self.yaw), cp)) }

    /// How fast it swims, in the world's units a second.
    pub fn velocity(&self) -> V3 { self.heading().scale(mul(self.speed, mul(self.length, shape(self.design).pace))) }

    /// One step of 50 ms: turn towards the target, beat the tail as hard as it wants to go, be slowed by the water.
    pub fn step(&mut self) { self.swim(0); }

    // Only the tilt-controlled fish can ask for sustained thrust through a tight turn.
    pub(super) fn swim(&mut self, min_effort: F) {
        // The steering model's way, while it steers, else the way to its target; bent away from bodies too near.
        let aim = self.steer.unwrap_or_else(|| self.target.sub(self.pos));
        let dist = aim.len().max(q!(0.01));
        let to = if self.avoid == V3::default() { aim } else { aim.unit().add(self.avoid) };
        let way = to.len().max(q!(0.01));
        let swing = turn_to(self.yaw, atan2(to.z, to.x));
        let resting = self.rest > 0;
        if resting { self.rest -= STEP; }
        // Staring at food it glides, but whips its head round to it.
        let staring = self.stare > 0;
        if staring { self.stare -= STEP; }
        self.hunger = (self.hunger + HUNGER_RISE).min(ONE);
        // A fish that is not swimming yet cannot turn fast.
        let eager = if staring { q!(2.2) } else if resting { q!(0.35) } else { q!(0.5) + mul(q!(2.4), self.effort) };
        let mut turn = mul(swing, eager).clamp(-q!(0.3), q!(0.3)); // turns a second
        // a long fish turns no sharper than its spine follows: so far as it swims its length, and slowly on the spot
        let shape = shape(self.design);
        if shape.ribbon { let most = mul(TURN_A_LENGTH, mul(self.speed, shape.pace)) + TURN_STILL; turn = turn.clamp(-most, most); }
        self.spin = turn;
        let was = (self.yaw, self.pitch);
        self.yaw = self.yaw.wrapping_add(mul(turn, STEP));
        let climb = div(to.y, way).clamp(-q!(0.6), q!(0.6));
        self.pitch += mul(mul(climb, q!(0.11)) - self.pitch, mul(q!(1.5), STEP));
        // It eases off to make a tight turn, and glides to a halt while it rests.
        let c = cos(swing).max(0);
        let mut want = if resting || staring { 0 } else { mul(self.cruise, q!(0.4) + mul(q!(0.6), mul(c, c))) };
        // Near its target it slows; the model slows it with a weaker wish (its 0.6 the pull of an even swim).
        if self.steer.is_some() { want = mul(want, div(dist, q!(0.6)).min(ONE)); } else if !resting && dist < q!(0.35) { want = mul(want, q!(0.5) + dist); }
        // A body ahead holds it back, never to a stop.
        if self.avoid != V3::default() { want = mul(want, (ONE + self.avoid.dot(self.heading()).min(0)).max(q!(0.3))); }
        want = want.max(min_effort);
        let rate = if want < self.effort { q!(2.2) } else { q!(1.1) + mul(q!(2.2), (want - q!(1.2)).max(0)) };
        self.effort += mul(mul(want - self.effort, rate), STEP);
        let hz = q!(0.7) + mul(q!(1.05), self.effort);
        self.phase = self.phase.wrapping_add(mul(hz, STEP));
        let beat = sin(self.phase.wrapping_sub(q!(0.143)));
        let push = mul(mul(THRUST, self.effort), q!(0.3) + mul(q!(0.7), mul(beat, beat)));
        let v = self.speed;
        self.speed += mul(push - mul(mul(DRAG2, v), v.abs()) - mul(DRAG1, v), STEP);
        self.speed = self.speed.clamp(0, q!(3.0));
        // In body lengths: a small fish covers less water for the same effort, a moray's long body less for its length.
        let scale = mul(self.length, shape.pace);
        self.pos = self.pos.add(self.heading().scale(mul(mul(self.speed, scale), STEP)));
        if shape.ribbon { self.spine.follow(self.yaw.wrapping_sub(was.0), self.pitch - was.1, mul(mul(self.speed, shape.pace), STEP)); }
        if self.timer > 0 { self.timer -= STEP; }
    }

    /// Its body as the others keep clear of it (000-APP-0191): the radius its tallest half-height and a little for its
    /// fins; a long fish's spine at five points as it bends, the others' a straight line from snout (or horn) to the
    /// tail's tip, each end drawn in by the radius.
    pub fn body(&self) -> Body {
        let (shape, l) = (shape(self.design), self.length);
        let top = shape.profile.iter().map(|p| p.1).max().unwrap_or(0);
        let r = mul(top + if shape.ribbon { q!(0.03) } else { q!(0.05) }, l);
        let mut b = Body { at: [self.pos; SPINE_POINTS], n: 2, r, mid: self.pos, reach: r };
        if shape.ribbon {
            let pose = Pose::new(self);
            b.n = SPINE_POINTS;
            for (k, p) in b.at.iter_mut().enumerate() {
                let s = q!(0.06) + (k as F * q!(0.88)) / (SPINE_POINTS - 1) as F;
                let (bx, bw, sw) = self.bent(s, l);
                *p = pose.place(V3::new(mul(q!(0.45) - s, l) + bx, mul(shape.rise(s), l) + bw, sw));
            }
        } else {
            let (front, back) = (mul(q!(0.45) + shape.horn, l) - r, r - mul(q!(0.55) + shape.tail_len, l));
            let (front, back) = if front > back { (front, back) } else { ((front + back) / 2, (front + back) / 2) };
            let h = self.heading();
            (b.at[0], b.at[1]) = (self.pos.add(h.scale(front)), self.pos.add(h.scale(back)));
        }
        b.reach = b.at[..b.n].iter().map(|p| p.sub(self.pos).len()).max().unwrap_or(0) + r;
        b
    }

    /// The body's sideways bend at `s` along it (body lengths): a wave from head to tail, the head swinging a little the
    /// other way, and a turn bending the spine into a C; a long fish's spine bends it instead (`Spine`).
    pub fn sway(&self, s: F) -> F {
        let effort = (q!(0.5) + mul(q!(1.25), self.effort)).min(2 * ONE);
        let (a0, a1, a2, k) = shape(self.design).wave;
        let wave = mul(a0 + mul(a1, s) + mul(a2, mul(s, s)), sin(self.phase.wrapping_sub(mul(k, s))));
        if shape(self.design).ribbon { return mul(effort, wave); }
        let bend = mul(q!(0.69), self.spin).clamp(-q!(0.2), q!(0.2));
        let d = s - q!(0.25);
        mul(effort, wave) + mul(bend, mul(d, d)) * d.signum()
    }

    /// The bend at `s` as an offset forward, up and sideways, `length` long: the wave sideways, or in the plane the
    /// design leans it to, on a long fish's spine.
    pub fn bent(&self, s: F, length: F) -> (F, F, F) {
        let (b, shape) = (mul(self.sway(s), length), shape(self.design));
        let (up, side) = if shape.roll == 0 { (0, b) } else { (mul(b, sin(shape.roll)), mul(b, cos(shape.roll))) };
        if !shape.ribbon { return (0, up, side); }
        let o = self.spine.at(s, length);
        (o.x, up + o.y, side + o.z)
    }

    /// Its points into `grid` as `view` sees them, as many as the cells it covers at `detail`; `t` (seconds) moves its
    /// fins. The points of its body and the rays of its fins it drew: the work it took.
    pub fn draw(&self, grid: &mut Grid, view: &View, t: F, detail: Detail) -> usize {
        let local = view.local(self.pos);
        let length = self.length;
        let reach = length * 2;
        if local.z > FOG_FAR || local.z < super::draw::NEAR - reach { return 0; }
        let shape = shape(self.design);
        // A centre behind the eye can still leave the head or tail in view.
        let cols = if let Some(c) = view.screen(local) {
            let span = (c.s as i64 * length as i64) >> 16;
            if span < q!(0.5) as i64 { return 0; }
            let margin = span * 2;
            if local.z > reach && (c.x + margin < 0 || c.x - margin > (grid.cols as i64) << 16 ||
                c.y + margin < 0 || c.y - margin > (grid.rows as i64) << 16) { return 0; }
            // Beyond this size all sampling counts saturate, including the thin moray's rings.
            span.min(q!(4096.0) as i64) as F
        } else { q!(4096.0) };
        let pose = Pose::new(self);
        let light = V3::new(q!(-0.451), q!(0.752), q!(-0.481));
        // halfway between the light and the way to the camera: the glint
        let half = if view.level { V3::new(q!(-0.263), q!(0.438), q!(-0.860)) } else { light.sub(view.fwd).unit() };
        // The body: rings along it, as many as it covers columns twice, each of as many points as it covers rows (at
        // normal detail).
        let ns = detail.of((cols >> 15) as usize, 8, 160);
        let rows = mul(cols, 2 * shape.girth) / 2;
        let nt = detail.of((rows >> 14) as usize + 8, 10, 64);
        let mut ring = [(0, 0); 96];
        for (j, r) in ring.iter_mut().enumerate().take(nt) { let th = (j as F * ONE) / nt as F; *r = (sin(th), cos(th)); }
        for i in 0..=ns {
            let s = (i as F * ONE) / ns as F;
            let (h, w) = (shape.half_height(s), shape.half_width(s));
            let (bx, bw, sw) = self.bent(s, length);
            let x = mul(q!(0.45) - s, length) + bx;
            let up = mul(shape.rise(s), length) + bw;
            for &(v, c) in ring.iter().take(nt) {
                let local = V3::new(x, mul(mul(h, v), length) + up, mul(mul(w, c), length) + sw);
                let n = pose.turn(V3::new(0, mul(v, w), mul(c, h)).unit());
                if n.dot(view.fwd) > q!(0.45) { continue; } // turned away from the camera
                // where it lands first: a point the grid would refuse costs no colour (000-APP-0188)
                let Some(p) = view.project(pose.place(local)) else { continue };
                if !grid.takes(p.col(), p.row(), p.z) { continue; }
                let (base, kind) = flank(self.design, s, v);
                let lit = clamp01(n.dot(light));
                let glint = { let g = clamp01(n.dot(half)); let g2 = mul(g, g); let g4 = mul(g2, g2); let g8 = mul(g4, g4); mul(mul(g8, g4), g2) };
                let (tone, lum) = match kind {
                    2 => (base, q!(0.42)),
                    1 => (shade(base, q!(0.82) + mul(q!(0.18), lit)), q!(0.86) + mul(q!(0.14), lit)),
                    _ => (shade(base, q!(0.42) + mul(q!(0.58), lit)), q!(0.66) + mul(q!(0.3), lit)),
                };
                let (tone, lum) = if kind == 2 { (tone, lum) } else { (super::math::add(tone, shade(rgb(255, 255, 255), mul(q!(0.75), glint))), clamp01(lum + mul(q!(0.3), glint))) };
                grid.put(p.col(), p.row(), p.z, ramp(lum), view.fade(tone, p.z, p.row()), FISH);
            }
        }
        let fin = fin_colour(self.design);
        // Fins: rays from a root on the body, each drawn as a line of the slash that fits it on the screen.
        let rays = |count: F| detail.of((mul(cols, count) >> 16) as usize, 4, 64);
        let mut drawn = (ns + 1) * nt;
        let mut ray = |grid: &mut Grid, root: V3, tip: V3, dark: bool, glyph: Option<u8>| { drawn += 1; self.ray(grid, view, &pose, root, tip, fin, dark, glyph) };
        for (k, sheet) in shape.dorsal.iter().chain(core::iter::once(&shape.anal)).enumerate() {
            let below = k == shape.dorsal.len();
            let n = rays(mul(sheet.to - sheet.from, q!(2.5)));
            let ends = |a: usize| {
                let u = (a as F * ONE) / n.max(1) as F;
                let s = sheet.from + mul(sheet.to - sheet.from, u);
                let reach = mul(sheet.tall, sin(u / 2).max(0)); // high in the middle
                let h = mul(mul(shape.half_height(s), q!(0.93)), length);
                let (bx, bw, sw) = self.bent(s, length);
                let root = V3::new(mul(q!(0.45) - s, length) + bx, if below { -h } else { h } + mul(shape.rise(s), length) + bw, sw);
                let flutter = mul(mul(q!(0.05), reach), sin(spin(q!(1.1), t) - mul(q!(1.27), u) - if below { q!(0.16) } else { 0 }));
                let (tx, tw, tz) = self.bent(s + mul(sheet.lean, reach), length);
                let tip = V3::new(root.x - mul(mul(sheet.lean, reach), length) - bx + tx, root.y - bw + tw + mul(if below { -reach } else { reach }, length), tz + mul(flutter, length));
                (root, tip)
            };
            for a in 0..=n {
                let (root, tip) = ends(a);
                // a ribbon's rays take the slant of its edge, so the fin reads as one strip
                let glyph = if shape.ribbon {
                    let next = ends(if a < n { a + 1 } else { a.saturating_sub(1) }).1;
                    match (view.project(pose.place(tip)), view.project(pose.place(next))) { (Some(p), Some(q)) => Some(line(q.x - p.x, q.y - p.y)), _ => None }
                } else { None };
                ray(grid, root, tip, false, glyph);
            }
        }
        // The tail: a fan of rays carrying the body's wave further (a moray's fins meet there instead).
        let n = if shape.tail == Tail::None { 0 } else { rays(q!(1.8)) };
        let root_x = mul(-q!(0.55), length);
        for a in 0..n + (shape.tail != Tail::None) as usize {
            let u = ((a as F * 2 * ONE) / n.max(1) as F) - ONE; // −1 .. 1
            let reach = match shape.tail {
                Tail::Round => mul(shape.tail_len, ONE - mul(q!(0.13), mul(u, u))),
                Tail::Fork => mul(shape.tail_len, q!(0.45) + mul(q!(0.55), mul(u, u))),
                Tail::Lunate => mul(shape.tail_len, q!(0.55) + mul(q!(0.45), mul(mul(u, u), mul(u, u)))),
                Tail::None => 0,
            };
            let phi = mul(shape.spread, u);
            let (bx, bw, sw) = self.bent(ONE, length);
            let root = V3::new(root_x + bx, mul(mul(q!(0.07), u), length) + bw, sw);
            let tip_s = ONE + reach;
            let (tx, tw, tz) = self.bent(tip_s, length);
            let tip = V3::new(root_x - mul(mul(cos(phi), reach), length) + tx, root.y - bw + tw + mul(mul(sin(phi), reach), length),
                              tz + mul(mul(q!(0.03), sin(spin(q!(0.95), t) - mul(q!(0.4), u.abs()))), length));
            ray(grid, root, tip, u.abs() > q!(0.9), None);
        }
        // A pectoral fin on the side the camera sees, beating like an oar.
        let side = if pose.turn(V3::new(0, 0, ONE)).dot(view.fwd) < 0 { ONE } else { -ONE };
        let n = if shape.pectoral { rays(q!(0.8)) } else { 0 };
        let beat = sin(spin(q!(1.3), t) + (self.id as F & 0xFFFF));
        for a in 0..n + shape.pectoral as usize {
            let u = ((a as F * 2 * ONE) / n.max(1) as F) - ONE;
            let root = V3::new(mul(q!(0.075), length), -mul(q!(0.07), length), mul(side, mul(shape.half_width(q!(0.375)), length)));
            let open = q!(0.11) + mul(q!(0.06), beat);
            let r = mul(q!(0.2), length);
            let tip = V3::new(root.x - mul(r, cos(open + mul(q!(0.12), u))), root.y + mul(mul(r, q!(0.7)), sin(mul(q!(0.12), u)) - q!(0.02)), root.z + mul(side, mul(r, sin(open))));
            ray(grid, root, tip, false, None);
        }
        // The unicornfish's horn: from its forehead forward and up, past its snout.
        if shape.horn > 0 { self.horn(grid, view, &pose, shape); }
        // The moray's gape, under its eye.
        if self.design == Design::Moray { self.gape(grid, view, &pose, side); }
        // The eye, on the side the camera sees.
        let (es, ey, er) = shape.eye;
        let (bx, bw, sw) = self.bent(es, length);
        let eye = V3::new(mul(q!(0.45) - es, length) + bx, mul(ey + shape.rise(es), length) + bw, mul(side, mul(shape.half_width(es) + q!(0.02), length)) + sw);
        if let Some(p) = view.project(pose.place(eye)) {
            let r = mul(p.s, mul(er, length)); // columns
            let z = p.z - q!(0.01);
            if r < q!(0.9) {
                grid.put(p.col(), p.row(), z, b'o', view.fade(rgb(58, 34, 30), p.z, p.row()), FISH);
            } else {
                let (rc, rr) = (r >> 16, r >> 17);
                let (rc, rr) = (rc as i64 + 1, rr as i64 + 1);
                for dr in (-rr).max(-p.row())..=rr.min(grid.rows as i64 - 1 - p.row()) {
                    for dc in (-rc).max(-p.col())..=rc.min(grid.cols as i64 - 1 - p.col()) {
                        let (dx, dy) = (dc << 16, dr << 17);
                        let d = (((dx * dx + dy * dy) as u64).isqrt() as i64) << 16;
                        let d = (d / r.max(1) as i64) as F;
                        if d > ONE { continue; }
                        let (ch, colour) = if d < q!(0.6) { (b'@', rgb(58, 34, 30)) } else { (b'o', rgb(255, 190, 96)) };
                        let colour = if dr < 0 && dc < 0 && d > q!(0.3) && d < q!(0.6) { rgb(235, 225, 215) } else { colour };
                        grid.put(p.col() + dc, p.row() + dr, z, ch, view.fade(colour, p.z, p.row()), FISH);
                    }
                }
            }
        }
        drawn
    }

    // The horn: a bony spike from the forehead (0.14 along the body), 0.07 of a turn above the way it swims, thick at
    // its root and pale at its tip; drawn as fins are, so the outline leaves it whole.
    fn horn(&self, grid: &mut Grid, view: &View, pose: &Pose, shape: &Shape) {
        let length = self.length;
        let s = q!(0.14);
        let (bx, bw, sw) = self.bent(s, length);
        let root = V3::new(mul(q!(0.45) - s, length) + bx, mul(mul(shape.half_height(s), q!(0.75)), length) + bw, sw);
        let tip = root.add(V3::new(mul(mul(cos(q!(0.07)), shape.horn), length), mul(mul(sin(q!(0.07)), shape.horn), length), 0));
        let Some((a, b)) = view.segment(pose.place(root), pose.place(tip)) else { return };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let cells = ((dx.abs().max(dy.abs()) >> 16) + 1).min(64);
        let ch = line(dx, dy);
        for k in 0..=cells {
            let f = (k << 16) / cells.max(1);
            let (x, y) = (a.x + ((dx * f) >> 16), a.y + ((dy * f) >> 16));
            let z = a.z + mul(b.z - a.z, f as F) - q!(0.01);
            let tone = shade(rgb(214, 222, 206), ONE - mul(q!(0.3), f as F));
            let glyph = if f < q!(0.45) as i64 { b'=' } else if f > q!(0.85) as i64 { b'-' } else { ch };
            grid.put(x >> 16, y >> 16, z, glyph, view.fade(tone, z, y >> 16), FIN);
            // thick at the root: a second line under it
            if f < q!(0.5) as i64 && cells >= 4 { grid.put(x >> 16, (y >> 16) + 1, z, b'=', view.fade(shade(tone, q!(0.8)), z, y >> 16), FIN); }
        }
    }

    // The moray's mouth: a dark line from its snout back under its eye, on the side the camera sees.
    fn gape(&self, grid: &mut Grid, view: &View, pose: &Pose, side: F) {
        let length = self.length;
        let shape = shape(self.design);
        let at = |s: F, down: F| { let (bx, bw, sw) = self.bent(s, length); V3::new(mul(q!(0.45) - s, length) + bx, mul(shape.rise(s) - down, length) + bw, mul(side, mul(shape.half_width(s), length)) + sw) };
        let Some((a, b)) = view.segment(pose.place(at(0, q!(0.004))), pose.place(at(q!(0.07), q!(0.012)))) else { return };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let cells = ((dx.abs().max(dy.abs()) >> 16) + 1).min(16);
        if cells < 2 { return; }
        let ch = line(dx, dy);
        for k in 0..=cells {
            let f = (k << 16) / cells;
            let z = a.z + mul(b.z - a.z, f as F) - q!(0.01);
            grid.put((a.x + ((dx * f) >> 16)) >> 16, (a.y + ((dy * f) >> 16)) >> 16, z, ch, view.fade(rgb(40, 44, 20), z, (a.y + ((dy * f) >> 16)) >> 16), FIN);
        }
    }

    // A fin's ray from `root` to `tip` (in the fish's own frame): projected at both ends and drawn between them, its
    // dark margin and pale rim at the far end.
    #[allow(clippy::too_many_arguments)]
    fn ray(&self, grid: &mut Grid, view: &View, pose: &Pose, root: V3, tip: V3, colour: u32, dark: bool, glyph: Option<u8>) {
        let Some((a, b)) = view.segment(pose.place(root), pose.place(tip)) else { return };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let cells = ((dx.abs().max(dy.abs()) >> 16) + 1).min(64);
        let ch = glyph.unwrap_or_else(|| line(dx, dy));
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
            && (0..=q!(3.0)).contains(&self.speed) && self.effort.abs() < 4 * ONE && self.length > 0 && (0..=ONE).contains(&self.hunger)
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
