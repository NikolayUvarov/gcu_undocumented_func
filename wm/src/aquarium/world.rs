//! The reef the camera swims through (000-APP-0171): segments 8 units long, each made from (seed, its number) alone,
//! kept in a window of 12 around the camera; an anemone with three clownfish every sixth segment, where the camera
//! of `travel` stops for 24 s before it swims on for 60 s (6 s of easing at each end), the reference's defaults; fish that live there, wander or
//! swim in schools, each with an identity that outlives the segment it came from. Positions are counted from the
//! window's first segment and moved back a whole segment at a time, exactly, so long travel adds no jitter.
//! `fish-eye` and `showcase` (000-APP-0172) turn the camera: it looks out of a fish's eyes, or goes round an anemone,
//! a journey along the reef and a fish's first person, blending from one to the next; the window then reaches both
//! ways, as the fish may turn back. 000-APP-0173: food in every segment that hungry fish go for and eat, and a
//! unicornfish and a moray among the fish that pass.
use super::draw::{ahead, outline, shafts, Frame, Grid, Tint, View, FOG_FAR, REEF, ROCK};
use super::fish::{Design, Detail, Fish, Role, HUNGRY, STARE, STEP};
use super::food::{Shrimp, BITE, PER_SEGMENT, SEE};
use super::math::{cos, div, hash, lerp, mul, q, rgb, sin, smooth, sqrt, sqrt64, turn_to, Rng, F, ONE, V3};
use super::reef::{draw_motes, respawn, sand, step_motes, Anemone, Coral, Mote, Rock, Stand};
use super::tilt::{Pilot, Stick};
use alloc::vec::Vec;

/// How the camera moves: it stays at the first anemone, travels from one to the next, looks out of a fish's eyes, or
/// shows all three in turn (000-APP-0172).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motion { Aquarium, Travel, FishEye, Showcase }

impl Motion {
    /// The camera turns: the window reaches both ways, and the world is kept when the motion changes to it.
    pub fn turns(self) -> bool { matches!(self, Motion::FishEye | Motion::Showcase) }
}

/// The fish the first person follows: the nearest, or the one people named by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Follow { Auto, Number(u32) }

/// Showcase's phases in seconds: at an anemone, the journey along the reef, a fish's first person, and each blend
/// from one camera to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Showtimes { pub anemone: u16, pub travel: u16, pub fish: u16, pub blend: u16 }
pub const SHOWTIMES: Showtimes = Showtimes { anemone: 30, travel: 45, fish: 40, blend: 5 };
/// The bounds of a phase and of a blend, in seconds.
pub const PHASE_S: (u16, u16) = (10, 600);
pub const BLEND_S: (u16, u16) = (2, 30);

/// Showcase's phase: at an anemone, travelling on, blending into a fish's eyes, as that fish, blending out behind it,
/// and travelling to the next anemone ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase { Anemone, Travel, ToFish, Fish, FromFish, Return }

/// Where the camera is (counted from the window's start) and where it looks: `yaw` about y and `pitch` up, in turns,
/// as a fish's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Eye { pub at: V3, pub yaw: F, pub pitch: F }

impl Eye {
    /// `u` (0..ONE) of the way to `to`: the place on the straight line, the yaw turned by `turn` of the way.
    pub fn towards(self, to: Eye, u: F, turn: F) -> Eye {
        Eye { at: self.at.add(to.at.sub(self.at).scale(u)), yaw: self.yaw.wrapping_add(mul(turn, u)), pitch: lerp(self.pitch, to.pitch, u) }
    }
}

/// The turn from `from` to `to` (turns) nearest `near`: the shorter way at first, then the way it went, so a blend does
/// not swap ways when its two ends come to face apart.
pub fn turn_near(from: F, to: F, near: F) -> F {
    let raw = turn_to(from, to) as i64;
    let k = (near as i64 - raw + ONE as i64 / 2).div_euclid(ONE as i64);
    (raw + k * ONE as i64) as F
}

// Where the camera's eye comes from: the third person on the reef's path, a fish's eyes, or a place held still (a
// blend's start whose fish is gone).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Source { Rail, Fish(u64), Still(Eye, F) }

pub const SEG: F = q!(8.0);
pub const WINDOW: usize = 12;
const BEHIND: i64 = 2;
/// The window of a turning camera: five segments behind its own, six ahead.
const BEHIND_TURNING: i64 = 5;
pub const STATION_EVERY: i64 = 6;
pub const MAX_FISH: usize = 32;
pub const MAX_ANEMONES: usize = 2;
pub const MOTES: usize = 120;
const RESIDENTS: usize = 3;
pub const FLOOR: F = q!(-1.45);
const CAM_Y: F = q!(-0.25);
/// How far in front of an anemone the camera stops.
const VIEW_DIST: F = q!(3.2);
pub const DWELL_MS: i64 = 24_000;
pub const TRAVEL_MS: i64 = 60_000;
pub const EASE_MS: i64 = 6_000;
/// From one anemone to the next (Q16 units, 48).
pub const LEG: i64 = STATION_EVERY * SEG as i64;
const CORAL_SHAPES: usize = 4;
/// No number in the reef goes beyond this many units from the window's start (an overflow check).
pub const BOUND: F = q!(400.0);
/// The camera's cruise along the reef (Q16 units a second, at speed 5) and the time it takes to reach it.
const CRUISE: F = (LEG * 1000 / (TRAVEL_MS - EASE_MS)) as F;
const SPEED_UP_S: F = q!(6.0);
/// A followed fish is not drawn while the camera is inside its body: nearer its middle than this many lengths.
const INSIDE: F = q!(0.6);
// Showcase turns to a fish within this of the camera, the journey going on a little for one to come.
const NEAR_FISH: F = q!(10.0);

/// A segment of the reef: its number, what stands in it and its food.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Segment { pub id: i64, pub rocks: [Rock; 4], pub nrocks: usize, pub corals: [Stand; 7], pub ncorals: usize, pub food: [Shrimp; PER_SEGMENT], pub nfood: usize }

/// A resident goes for food only this near its anemone; a fish gives up on food it has not caught in this many seconds.
const HOME_FOOD: F = q!(2.5);
const HUNT_S: F = q!(10.0);
/// What eating takes off a fish's hunger.
const MEAL: F = q!(0.6);

/// The camera: its schedule's clock (ms), where it is along the reef (absolute, Q16 units) and how fast it goes. The
/// tilt's (100005-APP-0206): in `travel`, its turn from the reef's way (turns, left positive), how far it is across the
/// reef's path and above its height, and its pitch; all 0 unless the tilt steers it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Camera { pub clock: i64, pub abs: i64, pub speed: F, pub look: V3, pub turn: F, pub side: F, pub lift: F, pub tip: F }

/// The tilt's bounds (100005-APP-0206). The travel camera: its turn either way (60°), how fast the stick turns it
/// (turns a second), raises it (units a second) and pitches it (turns), and its corridor either side of the path; the
/// sand and the water's top for it and for the fish steered.
pub const CAMERA_TURN: F = ONE / 6;
const CAMERA_TURN_RATE: F = q!(0.1);
const CAMERA_LIFT_RATE: F = q!(0.6);
const CAMERA_TIP: F = q!(0.03);
pub const CAMERA_CORRIDOR: F = q!(6.0);
pub const PILOT_LOW: F = FLOOR + q!(0.3);
pub const PILOT_HIGH: F = q!(0.75);
/// The fish steered: the most its wish turns from its heading (turns), its cruise, and its corridor either side of the
/// path. How near the travel camera's eye must come to a shrimp to eat it.
const FISH_SWING: F = q!(0.06);
const FISH_CRUISE: F = q!(0.9);
pub const FISH_CORRIDOR: F = q!(15.0);
pub const CAMERA_REACH: F = q!(0.3);

/// Sideways, the path the reef winds along: 2.5 units either way every 160.
pub fn path_x(abs_z: i64) -> F { mul(q!(2.5), sin((abs_z / 160) as F)) }

/// Where anemone `n` stands along the reef, and where the camera stops in front of it.
pub fn station_z(n: i64) -> i64 { n * LEG + SEG as i64 / 2 }
pub fn dwell_z(n: i64) -> i64 { station_z(n) - VIEW_DIST as i64 }

// Distance covered in the first `tau` ms of a leg's easing in (`tau` ≤ EASE_MS), at the speed a leg cruises at:
// the integral of 3u² − 2u³.
fn eased(tau: i64) -> i64 {
    let (t, e, cruise) = (tau as i128, EASE_MS as i128, (TRAVEL_MS - EASE_MS) as i128);
    (LEG as i128 * (2 * t * t * t * e - t * t * t * t) / (2 * e * e * e * cruise)) as i64
}

/// Where the camera of `travel` is at `clock` ms (absolute, Q16) and its speed (units a second, Q16): at anemone n
/// for DWELL_MS, then on to n + 1 over TRAVEL_MS, easing in and out. Both are continuous.
pub fn schedule(clock: i64) -> (i64, F) {
    let period = DWELL_MS + TRAVEL_MS;
    let (n, r) = (clock.div_euclid(period), clock.rem_euclid(period));
    let base = dwell_z(n);
    if r < DWELL_MS { return (base, 0); }
    let tau = r - DWELL_MS;
    let cruise = (TRAVEL_MS - EASE_MS) as i128;
    let full = (LEG as i128 * 1000 / cruise) as i64; // Q16 units a second
    let ramp = |t: i64| { let (t, e) = (t as i128, EASE_MS as i128); (full as i128 * (3 * t * t * e - 2 * t * t * t) / (e * e * e)) as F };
    if tau < EASE_MS { (base + eased(tau), ramp(tau)) }
    else if tau <= TRAVEL_MS - EASE_MS { (base + (LEG as i128 * (2 * tau as i128 - EASE_MS as i128) / (2 * cruise)) as i64, full as F) }
    else { (base + LEG - eased(TRAVEL_MS - tau), ramp(TRAVEL_MS - tau)) }
}

/// The reef in its window, its fish, anemones and plankton, and the camera.
#[derive(Clone)]
pub struct World {
    pub seed: u64, pub motion: Motion, pub lens: super::Lens, pub density: u8, pub speed: u8,
    /// The absolute number of the segment where z = 0.
    pub origin: i64,
    pub segs: Vec<Segment>, pub fish: Vec<Fish>, pub anemones: Vec<Anemone>, pub motes: Vec<Mote>, corals: Vec<Coral>,
    pub cam: Camera, pub steps: u64, rng: Rng, visitors: u64,
    /// How many times positions were moved back by a segment, and fish that left.
    pub rebased: u64, pub retired: u64, pub made: u64,
    /// The camera as drawn, and the blend it is in: from where, steps left of how many, and the turn it makes.
    pub eye: Eye, blend: Option<(Source, u32, u32, F)>,
    /// The fish followed (its identity), the one asked for, and how many times the one followed changed (for wm's log).
    pub follow: Option<u64>, pub want: Follow, pub follows: u64,
    /// Showcase: its phase, the steps left in it, the anemone it stops at (or goes to) and its times.
    pub phase: Phase, pub phase_left: u32, pub station: i64, pub times: Showtimes,
    /// Showcase: the steps its journey went on past its time, for a fish to come near.
    waited: u32,
    next_tag: u32,
    /// Morsels eaten (000-APP-0173).
    pub eaten: u64,
    /// The tilt's stick while it steers (100005-APP-0206): the fish followed in `fish-eye`, the camera in `travel`; the
    /// fish it last steered, and the shrimp it ate.
    pub always_swim: bool, cruising: bool,
    pub pilot: Option<Pilot>, piloted: Option<u64>, pub caught: u64,
    /// The most fish the reef keeps (`aquarium-fish-cap`, 000-APP-0180); None, the density's own number.
    pub cap: Option<u8>,
}

impl World {
    /// The reef for `seed`, or None when its memory is refused.
    pub fn new(seed: u64, motion: Motion, density: u8, speed: u8) -> Option<Self> {
        let mut w = World { seed, motion, density: density.clamp(1, 5), speed: speed.min(10), origin: 0, segs: Vec::new(), fish: Vec::new(), anemones: Vec::new(),
                            motes: Vec::new(), corals: Vec::new(), cam: Camera::default(), steps: 0, rng: Rng::new(hash(seed, 0x51A7)), visitors: 0, rebased: 0, retired: 0, made: 0,
                            eye: Eye::default(), blend: None, follow: None, want: Follow::Auto, follows: 0, phase: Phase::Anemone, phase_left: 0, station: 0,
                            times: SHOWTIMES, waited: 0, next_tag: 1, eaten: 0, always_swim: true, cruising: false, pilot: None, piloted: None, caught: 0, cap: None, lens: super::Lens::default() };
        w.segs.try_reserve_exact(WINDOW).ok()?;
        w.fish.try_reserve_exact(MAX_FISH).ok()?;
        w.anemones.try_reserve_exact(MAX_ANEMONES).ok()?;
        w.motes.try_reserve_exact(MOTES).ok()?;
        w.corals.try_reserve_exact(CORAL_SHAPES).ok()?;
        for k in 0..CORAL_SHAPES { w.corals.push(Coral::grow(hash(seed, 0xC0 + k as u64))); }
        // `travel` and `fish-eye` start halfway through the first approach; the others at the first anemone
        w.cam.clock = if matches!(motion, Motion::Travel | Motion::FishEye) { -TRAVEL_MS / 2 } else { 0 };
        w.cam.abs = if matches!(motion, Motion::Travel | Motion::FishEye) { schedule(w.cam.clock).0 } else { dwell_z(0) };
        w.phase_left = w.steps_of(w.times.anemone);
        w.origin = w.cam.abs.div_euclid(SEG as i64) - w.behind();
        w.eye = w.look();
        for id in w.origin..w.origin + WINDOW as i64 { let seg = w.make(id); w.segs.push(seg); }
        let (cam, along) = (w.eye.at, ahead(w.eye.yaw));
        for _ in 0..MOTES { let mut m = Mote::default(); respawn(&mut m, cam, along, false, &mut w.rng); w.motes.push(m); }
        if motion == Motion::FishEye { w.choose(false); }
        w.eye = w.look();
        Some(w)
    }

    /// The camera's place, counted from the window's start.
    pub fn camera(&self) -> V3 { self.eye.at }

    // The third person's place on the reef's path: at the first anemone for `aquarium`, else along the path.
    fn rail(&self) -> Eye {
        let z = (self.cam.abs - self.origin * SEG as i64) as F;
        let x = match self.motion { Motion::Aquarium => path_x(station_z(0)), _ => path_x(self.cam.abs + VIEW_DIST as i64) };
        let c = &self.cam;
        Eye { at: V3::new(x + c.look.x + c.side, CAM_Y + c.look.y + c.lift, z), yaw: (ONE / 4).wrapping_add(c.turn), pitch: c.tip }
    }

    // A fish's eyes: a little ahead of its centre along its heading, looking where it swims.
    fn eyes(f: &Fish) -> Eye { Eye { at: f.pos.add(f.heading().scale(mul(f.length, q!(0.5)))), yaw: f.yaw, pitch: f.pitch } }

    fn eye_of(&self, source: Source) -> Option<Eye> {
        match source {
            Source::Rail => Some(self.rail()),
            Source::Fish(id) => self.fish.iter().find(|f| f.id == id).map(Self::eyes),
            Source::Still(eye, _) => Some(eye),
        }
    }

    // Where the camera's eye comes from now.
    fn source(&self) -> Source {
        let fish = self.follow.map_or(Source::Rail, Source::Fish);
        match self.motion {
            Motion::Aquarium | Motion::Travel => Source::Rail,
            Motion::FishEye => fish,
            Motion::Showcase => if matches!(self.phase, Phase::ToFish | Phase::Fish) { fish } else { Source::Rail },
        }
    }

    // The camera as drawn: its source's eye, or on the way to it from where a blend began.
    fn look(&self) -> Eye {
        let to = self.eye_of(self.source()).unwrap_or_else(|| self.rail());
        match self.blend {
            Some((from, left, total, turn)) => {
                let from = self.eye_of(from).unwrap_or(to);
                from.towards(to, smooth(ONE - (left as i64 * ONE as i64 / total.max(1) as i64) as F), turn_near(from.yaw, to.yaw, turn))
            }
            None => to,
        }
    }

    // The blend's turn kept the way it goes, from its ends as they now are.
    fn keep_turn(&mut self) {
        if let Some((from, left, total, turn)) = self.blend {
            let to = self.eye_of(self.source()).unwrap_or_else(|| self.rail());
            let from_yaw = self.eye_of(from).map_or(to.yaw, |e| e.yaw);
            self.blend = Some((from, left, total, turn_near(from_yaw, to.yaw, turn)));
        }
    }

    // A blend from the camera's present source, over Showcase's blend time; a place held still stands for the source
    // when the blend asked for none.
    fn blend_from(&mut self, from: Source) {
        let n = self.steps_of(self.times.blend);
        self.blend = Some((from, n, n, 0));
    }

    // A blend between a fish and the path's camera `far` units apart: the blend time, longer when they are far, so the
    // camera goes at most half as fast again as it cruises, but never longer than the longest blend time. Its steps.
    fn blend_over(&mut self, from: Source, far: F) -> u32 {
        let (least, most) = (self.steps_of(self.times.blend), self.steps_of(BLEND_S.1).max(self.steps_of(self.times.blend)));
        let cruise = CRUISE * self.speed as F / 5;
        let n = if cruise <= 0 { most } else { ((far as i64 * 20 / cruise as i64) as u32).clamp(least, most) };
        self.blend = Some((from, n, n, 0));
        n
    }

    fn steps_of(&self, seconds: u16) -> u32 { seconds as u32 * (1000 / 50) }

    fn behind(&self) -> i64 { if self.motion.turns() { BEHIND_TURNING } else { BEHIND } }

    fn rel(&self, abs: i64) -> F { (abs - self.origin * SEG as i64) as F }

    fn alive(&self, id: u64) -> bool { self.fish.iter().any(|f| f.id == id) }

    fn wanderers(&self) -> usize { self.fish.iter().filter(|f| !matches!(f.role, Role::Resident { .. })).count() }
    fn quota(&self) -> usize { (4 + 4 * self.density as usize).min(MAX_FISH - RESIDENTS * MAX_ANEMONES) }
    // The most fish the reef holds: the cap set, else all the density brings.
    fn limit(&self) -> usize { self.cap.map_or(MAX_FISH, |n| (n as usize).min(MAX_FISH)) }

    // A fish joins the reef with the next number, unless its identity lives already (a segment made again).
    fn join(&mut self, mut f: Fish) {
        if self.alive(f.id) || self.fish.len() >= self.limit() { return; }
        // never into another fish's body (000-APP-0191): aside to a clear place, a follower's place in its school with it
        let Some(to) = super::apart::clear_place(&f, &self.fish) else { return };
        if let Role::Follow { leader, offset } = f.role { f.role = Role::Follow { leader, offset: offset.add(to.sub(f.pos)) }; }
        f.pos = to;
        f.tag = self.next_tag;
        self.next_tag = self.next_tag.wrapping_add(1).max(1);
        self.fish.push(f);
        self.made += 1;
    }

    /// The fish followed's number, and every live fish's, in order (000-APP-0172): what the Settings page offers.
    pub fn tags(&self) -> (Option<u32>, Vec<u32>) {
        let mut tags: Vec<u32> = self.fish.iter().map(|f| f.tag).collect();
        tags.sort_unstable();
        (self.followed().map(|f| f.0), tags)
    }

    /// The morsels in the window that fish can eat now (000-APP-0173).
    pub fn morsels_here(&self) -> usize { self.segs.iter().map(|s| s.food[..s.nfood].iter().filter(|m| m.here()).count()).sum() }

    /// The fish followed: its number, design and length.
    pub fn followed(&self) -> Option<(u32, Design, F)> { self.follow.and_then(|id| self.fish.iter().find(|f| f.id == id)).map(|f| (f.tag, f.design, f.length)) }

    /// Another fish to follow (`aquarium-follow`): Err with the number when no live fish has it, the one followed kept.
    pub fn set_follow(&mut self, want: Follow) -> Result<(), u32> {
        if let Follow::Number(n) = want {
            if !self.fish.iter().any(|f| f.tag == n) { return Err(n); }
        }
        self.want = want;
        if self.motion == Motion::FishEye { self.choose(true); }
        Ok(())
    }

    /// Another motion within this world: to `fish-eye` or `showcase` from any, the camera blending from where it is.
    pub fn set_motion(&mut self, motion: Motion) {
        if motion == self.motion { return; }
        let held = self.eye;
        let weight = self.eye_weight();
        self.motion = motion;
        self.blend = None;
        match motion {
            Motion::Showcase => {
                // as the fish when one was followed, at an anemone when the camera rests at one, else on its way along
                // the reef
                let resting = self.cam.speed == 0 && (self.cam.abs + VIEW_DIST as i64 - SEG as i64 / 2).rem_euclid(LEG) == 0;
                self.station = (self.cam.abs + VIEW_DIST as i64 - SEG as i64 / 2).div_euclid(LEG);
                (self.phase, self.phase_left) = if self.follow.is_some_and(|id| self.alive(id)) { (Phase::Fish, self.steps_of(self.times.fish)) }
                    else if resting { (Phase::Anemone, self.steps_of(self.times.anemone)) } else { (Phase::Travel, self.steps_of(self.times.travel)) };
                if self.phase != Phase::Fish { self.follow = None; }
            }
            Motion::FishEye => { self.choose(false); }
            Motion::Aquarium | Motion::Travel => { self.follow = None; }
        }
        if self.look() != held { self.blend_from(Source::Still(held, weight)); }
        self.eye = self.look();
    }

    // The fish to follow in `fish-eye`: the one named while it lives, else the nearest; logged as `follows`. A change
    // blends from the camera's place when `smooth`, or when a fish was followed before.
    fn choose(&mut self, smooth: bool) {
        let named = match self.want { Follow::Number(n) => self.fish.iter().find(|f| f.tag == n).map(|f| f.id), Follow::Auto => None };
        let next = named.or_else(|| self.follow.filter(|&id| self.alive(id))).or_else(|| self.nearest(F::MAX));
        if next == self.follow { return; }
        let held = self.eye;
        let weight = self.eye_weight();
        self.follow = next;
        self.follows += 1;
        if (smooth || self.steps > 0) && self.look() != held { self.blend_from(Source::Still(held, weight)); }
    }

    // Of the live fish within `within` of the camera, the nearest in front of it, else the nearest; on equal distance
    // the lowest number.
    fn nearest(&self, within: F) -> Option<u64> {
        let cp = cos(self.eye.pitch);
        let fwd = V3::new(mul(cos(self.eye.yaw), cp), sin(self.eye.pitch), mul(sin(self.eye.yaw), cp));
        self.fish.iter().map(|f| (f, f.pos.sub(self.eye.at))).filter(|(_, d)| d.len() <= within)
            .min_by_key(|(f, d)| (d.dot(fwd) < q!(0.5), d.len(), f.tag)).map(|(f, _)| f.id)
    }

    // Segment `id` from (seed, id) alone: its rocks and corals, its anemone and residents if it is a station, and the
    // fish born there.
    fn make(&mut self, id: i64) -> Segment {
        let mut rng = Rng::new(hash(self.seed, id as u64));
        let abs0 = id * SEG as i64;
        let mut seg = Segment { id, ..Segment::default() };
        let station = id.rem_euclid(STATION_EVERY) == 0 && self.anemones.len() < MAX_ANEMONES;
        if station {
            let abs = abs0 + SEG as i64 / 2;
            let centre = V3::new(path_x(abs), FLOOR + q!(0.12), self.rel(abs));
            seg.rocks[0] = Rock { c: V3::new(centre.x, FLOOR, centre.z + q!(0.25)), r: V3::new(q!(1.25), q!(0.36), q!(0.95)), tone: rgb(88, 98, 132) };
            seg.nrocks = 1;
            self.anemones.push(Anemone::new(centre, id, self.seed));
            for (k, length) in [q!(0.72), q!(0.6), q!(0.5)].into_iter().enumerate() {
                let mut r = Rng::new(hash(self.seed, (id as u64) << 8 | k as u64));
                let a = r.unit();
                let pos = centre.add(V3::new(mul(q!(1.0), cos(a)), q!(0.5) + r.range(0, q!(0.4)), mul(q!(0.7), sin(a))));
                let mut f = Fish::new((id as u64) << 8 | k as u64, Design::Clown, length, Role::Resident { home: centre, station: id }, pos, r.unit(), r);
                self.aim(&mut f);
                self.join(f);
            }
        }
        for _ in 0..1 + rng.below(3) {
            if seg.nrocks >= seg.rocks.len() { break; }
            let z = rng.range(0, SEG);
            let side = if rng.unit() < ONE / 2 { -ONE } else { ONE };
            let x = path_x(abs0 + z as i64) + mul(side, rng.range(q!(1.8), q!(6.5)));
            let r = V3::new(rng.range(q!(0.5), q!(1.5)), rng.range(q!(0.3), q!(0.9)), rng.range(q!(0.4), q!(1.2)));
            seg.rocks[seg.nrocks] = Rock { c: V3::new(x, FLOOR, self.rel(abs0) + z), r, tone: rgb(104, 116, 150) };
            seg.nrocks += 1;
        }
        const TONES: [u32; 4] = [rgb(236, 96, 132), rgb(240, 150, 90), rgb(80, 200, 200), rgb(180, 110, 220)];
        // the reef's corals: a stand every two or three units on either side of the path, the nearest the largest
        for _ in 0..3 + rng.below(5) {
            let z = rng.range(0, SEG);
            let side = if rng.unit() < ONE / 2 { -ONE } else { ONE };
            let off = rng.range(q!(1.2), q!(6.0));
            let x = path_x(abs0 + z as i64) + mul(side, off);
            seg.corals[seg.ncorals] = Stand { base: V3::new(x, FLOOR, self.rel(abs0) + z), size: rng.range(q!(0.3), q!(0.55)) + mul(q!(0.04), off),
                                             colour: TONES[rng.below(4) as usize], shape: rng.below(CORAL_SHAPES as u32) as u8, phase: rng.unit() };
            seg.ncorals += 1;
        }
        // Its food, from its own numbers, so the reef's other draws stay as they were.
        seg.nfood = [0, 1, 1, 2][(hash(self.seed ^ 0xF00D, id as u64) & 3) as usize];
        for k in 0..seg.nfood { seg.food[k] = self.morsel_place(id, k, 0); }
        // The fish born in this segment, within the population's quota.
        for g in 0..2u64 {
            if rng.unit() >= mul(q!(0.13), self.density as F * ONE) { continue; }
            let z = self.rel(abs0) + rng.range(0, SEG);
            let at = path_x(abs0) + rng.range(-q!(6.0), q!(6.0));
            self.spawn_group((id as u64) << 8 | (0x10 + (g << 4)), V3::new(at, rng.range(FLOOR + q!(0.5), q!(0.6)), z), &mut rng);
        }
        seg
    }

    // Morsel `k` of segment `id` after `gen` meals: within the segment, near the path, a little above the floor.
    fn morsel_place(&self, id: i64, k: usize, gen: u16) -> Shrimp {
        let mut r = Rng::new(hash(self.seed ^ 0xF00D, (id as u64) << 20 ^ (k as u64) << 16 ^ gen as u64));
        let abs0 = id * SEG as i64;
        let z = r.range(q!(0.5), SEG - q!(0.5));
        let x = path_x(abs0 + z as i64) + r.range(-q!(3.5), q!(3.5));
        Shrimp { home: V3::new(x, FLOOR + r.range(q!(0.3), q!(0.9)), self.rel(abs0) + z), phase: r.unit(), gen, gone: 0, crumbs: V3::default() }
    }

    // Where morsel `key` is now, while it is here and its segment in the window.
    fn morsel(&self, key: (i64, u8), t: F) -> Option<V3> {
        let s = self.segs.get(usize::try_from(key.0 - self.origin).ok()?)?;
        (s.id == key.0 && (key.1 as usize) < s.nfood).then(|| &s.food[key.1 as usize]).filter(|m| m.here()).map(|m| m.at(t))
    }

    // The nearest morsel fish `f` sees: within SEE of its mouth, not behind it, and near its anemone for a resident.
    fn sight(&self, f: &Fish, t: F) -> Option<((i64, u8), V3)> {
        let (mouth, fwd) = (f.mouth(), f.heading());
        let home = match f.role { Role::Resident { home, .. } => Some(home), _ => None };
        let mut best: Option<((i64, u8), V3, F)> = None;
        for s in &self.segs {
            for (k, m) in s.food[..s.nfood].iter().enumerate().filter(|(_, m)| m.here()) {
                let p = m.at(t);
                let d = p.sub(mouth);
                let dist = d.len();
                if dist > SEE || d.dot(fwd) < -mul(dist, q!(0.3)) || home.is_some_and(|h| p.sub(h).len() > HOME_FOOD) { continue; }
                if best.is_none_or(|b| dist < b.2) { best = Some(((s.id, k as u8), p, dist)); }
            }
        }
        best.map(|b| (b.0, b.1))
    }

    // Fish `f` takes morsel `key` when its mouth reaches it; true when it did. Only one mouth can: the morsel is gone.
    fn bite(&mut self, f: &Fish, key: (i64, u8), t: F) -> bool {
        let Some(p) = self.morsel(key, t) else { return false };
        if f.mouth().sub(p).len() > BITE + mul(f.length, q!(0.1)) { return false; }
        let i = (key.0 - self.origin) as usize;
        self.segs[i].food[key.1 as usize].eat(p)
    }

    // A wanderer or a school at `at`, with identities from `base`, if the quota allows.
    fn spawn_group(&mut self, base: u64, at: V3, rng: &mut Rng) {
        let room = self.quota().saturating_sub(self.wanderers()).min(self.limit().saturating_sub(self.fish.len()));
        if room == 0 { return; }
        let pick = rng.unit();
        let yaw = rng.unit();
        if pick < q!(0.40) && room >= 3 {
            let n = (3 + rng.below(4) as usize).min(room);
            let leader = base;
            for k in 0..n {
                let length = rng.range(q!(0.22), q!(0.32));
                let offset = if k == 0 { V3::default() } else { V3::new(rng.range(-q!(0.9), q!(0.2)), rng.range(-q!(0.3), q!(0.3)), rng.range(-q!(0.6), q!(0.6))) };
                let role = if k == 0 { Role::Wander } else { Role::Follow { leader, offset } };
                let mut f = Fish::new(base + k as u64, Design::Chromis, length, role, at.add(offset), yaw, Rng::new(hash(self.seed, base + k as u64)));
                f.cruise = rng.range(q!(0.7), q!(1.1));
                if k == 0 { self.aim(&mut f); }
                self.join(f);
            }
        } else {
            // flat reef fish, clownfish, unicornfish and now and then a moray
            let length = rng.unit();
            let (design, length) = if pick < q!(0.62) { (Design::Tang, lerp(q!(0.45), q!(0.65), length)) }
                else if pick < q!(0.78) { (Design::Clown, lerp(q!(0.35), q!(0.5), length)) }
                else if pick < q!(0.90) { (Design::Unicorn, lerp(q!(0.55), q!(0.8), length)) }
                else { (Design::Moray, lerp(q!(1.2), q!(1.7), length)) };
            let mut f = Fish::new(base, design, length, Role::Wander, at, yaw, Rng::new(hash(self.seed, base)));
            self.aim(&mut f);
            self.join(f);
        }
    }

    // A new aim for a fish that reached its last one: a resident circles its anemone or dives into its arms; a
    // wanderer swims past the camera, across the reef or lingers; the fish followed swims on along the reef.
    fn aim(&self, f: &mut Fish) {
        if self.follow == Some(f.id) && f.role == Role::Wander { return self.onwards(f); }
        let (cam, along) = (self.camera(), ahead(self.eye.yaw));
        let across = V3::new(along.z, 0, -along.x);
        let rng = &mut f.rng;
        match f.role {
            Role::Resident { home, .. } => {
                if rng.unit() < q!(0.25) {
                    f.target = home.add(V3::new(rng.range(-q!(0.25), q!(0.25)), q!(0.45), rng.range(-q!(0.2), q!(0.2))));
                    f.cruise = q!(0.55);
                } else {
                    let a = rng.unit();
                    let r = rng.range(q!(0.6), q!(1.5));
                    // above the arms more than among them, and on the camera's side more than behind
                    f.target = home.add(V3::new(mul(r, cos(a)), rng.range(q!(0.45), q!(1.3)), mul(mul(r, q!(0.7)), sin(a)) - q!(0.35)));
                    f.cruise = if rng.unit() < q!(0.1) { q!(1.6) } else { rng.range(q!(0.5), q!(0.9)) };
                }
                f.timer = rng.range(q!(3.0), q!(7.0));
            }
            Role::Wander | Role::Follow { .. } => {
                let r = rng.unit();
                let y = rng.range(FLOOR + q!(0.4), q!(0.5));
                let right = f.pos.sub(cam).dot(across) >= 0;
                f.target = if r < q!(0.45) {
                    let side = if right { ONE } else { -ONE };
                    cam.add(across.scale(mul(side, rng.range(q!(1.5), q!(6.0))))).sub(along.scale(q!(6.0))).with_y(y)
                } else if r < q!(0.8) {
                    let away = if right { -ONE } else { ONE };
                    let (x, z) = (mul(away, rng.range(q!(6.0), q!(12.0))), rng.range(-q!(3.0), q!(3.0)));
                    f.pos.add(across.scale(x)).add(along.scale(z)).with_y(y)
                } else {
                    f.pos.add(V3::new(rng.range(-q!(2.5), q!(2.5)), rng.range(-q!(0.5), q!(0.5)), rng.range(-q!(2.5), q!(2.5))))
                };
                f.target.y = f.target.y.clamp(FLOOR + q!(0.35), q!(0.8));
                f.cruise = if f.design == Design::Chromis { rng.range(q!(0.7), q!(1.1)) } else { rng.range(q!(0.5), q!(1.0)) };
                // a moray keeps low over the floor, unhurried
                if f.design == Design::Moray { (f.target.y, f.cruise) = (FLOOR + q!(0.2) + mul(f.target.y - FLOOR - q!(0.35), q!(0.3)), mul(f.cruise, q!(0.7))); }
                f.timer = rng.range(q!(5.0), q!(12.0));
            }
        }
    }

    // The fish followed swims on along the reef, near its path, the way it heads; now and then it turns back (the
    // reference's varied routes), so the camera sees the reef behind it too.
    fn onwards(&self, f: &mut Fish) {
        let mut way = if f.heading().z >= 0 { ONE } else { -ONE };
        let rng = &mut f.rng;
        if rng.unit() < q!(0.15) { way = -way; }
        let z = f.pos.z + mul(way, rng.range(q!(6.0), q!(14.0)));
        let x = path_x(self.origin * SEG as i64 + z as i64) + rng.range(-q!(3.0), q!(3.0));
        f.target = V3::new(x, rng.range(FLOOR + q!(0.4), q!(0.5)).clamp(FLOOR + q!(0.35), q!(0.8)), z);
        f.cruise = rng.range(q!(0.6), q!(1.0));
        f.timer = rng.range(q!(6.0), q!(12.0));
    }

    // Showcase's camera on the reef's path: on to the cruise, or to `to` (absolute) where it stops; true there.
    fn glide(&mut self, to: Option<i64>) -> bool {
        let cruise = CRUISE * self.speed as F / 5;
        let accel = div(cruise, SPEED_UP_S);
        let want = match to {
            None => cruise,
            Some(to) => { let left = (to - self.cam.abs).max(0) as F; cruise.min(sqrt(2 * mul(accel, left))) }
        };
        let dv = mul(accel, STEP);
        self.cam.speed += (want - self.cam.speed).clamp(-dv, dv);
        self.cam.abs += mul(self.cam.speed, STEP) as i64;
        let Some(to) = to else { return false };
        if self.cam.abs >= to || (to - self.cam.abs < ONE as i64 / 256 && self.cam.speed < ONE / 64) || cruise == 0 {
            if cruise > 0 { self.cam.abs = to; }
            self.cam.speed = 0;
            return true;
        }
        false
    }

    // The anemone camera keeps the first clownfish of anemone `station` near the middle, a moment late; elsewhere it
    // looks ahead again.
    fn watch(&mut self, station: Option<i64>) {
        let home = station.and_then(|n| self.fish.iter().find(|f| matches!(f.role, Role::Resident { station, .. } if station == n)).map(|f| (f.pos, f.role)));
        let want = match home {
            Some((pos, Role::Resident { home, .. })) => V3::new(mul(pos.x - home.x, q!(0.35)), mul(pos.y - home.y - q!(0.4), q!(0.25)), 0),
            _ => V3::default(),
        };
        if station.is_some() && home.is_none() { return; }
        self.cam.look = self.cam.look.add(want.sub(self.cam.look).scale(mul(STEP, q!(0.8))));
    }

    // One step of Showcase's cycle.
    fn show(&mut self) {
        self.phase_left = self.phase_left.saturating_sub(1);
        let over = self.phase_left == 0;
        match self.phase {
            Phase::Anemone => {
                self.cam.speed = 0;
                self.watch(Some(self.station * STATION_EVERY));
                if over { (self.phase, self.phase_left) = (Phase::Travel, self.steps_of(self.times.travel)); }
            }
            Phase::Travel => {
                self.glide(None);
                self.watch(None);
                if over {
                    // a fish near, else the journey goes on a second at a time, at most its time again; then any fish
                    let patient = self.waited < self.steps_of(self.times.travel);
                    match self.nearest(if patient { NEAR_FISH } else { F::MAX }) {
                        Some(id) => {
                            (self.follow, self.follows, self.waited) = (Some(id), self.follows + 1, 0);
                            let far = self.eye_of(Source::Fish(id)).map_or(0, |e| e.at.sub(self.eye.at).len());
                            let n = self.blend_over(Source::Rail, far);
                            (self.phase, self.phase_left) = (Phase::ToFish, n);
                        }
                        None if patient => (self.phase_left, self.waited) = (20, self.waited + 20),
                        None => { self.waited = 0; self.home(); }
                    }
                }
            }
            Phase::ToFish => {
                self.glide(None);
                if over { (self.phase, self.phase_left) = (Phase::Fish, self.steps_of(self.times.fish)); }
            }
            Phase::Fish => {
                if over {
                    // The path's camera behind the fish, looking at it, from where it blends back out.
                    if let Some(f) = self.follow.and_then(|id| self.fish.iter().find(|f| f.id == id)) {
                        let abs = self.origin * SEG as i64 + f.pos.z as i64 - 3 * ONE as i64;
                        let x = path_x(abs + VIEW_DIST as i64);
                        self.cam.abs = abs;
                        self.cam.look = V3::new((f.pos.x - x).clamp(-q!(6.0), q!(6.0)), (f.pos.y - CAM_Y).clamp(-q!(0.8), q!(0.8)), 0);
                        self.cam.speed = 0;
                    }
                    let far = self.rail().at.sub(self.eye.at).len();
                    let n = self.blend_over(self.follow.map_or(Source::Still(self.eye, ONE), Source::Fish), far);
                    (self.phase, self.phase_left) = (Phase::FromFish, n);
                }
            }
            Phase::FromFish => {
                self.glide(None);
                self.watch(None);
                if over { self.follow = None; self.home(); }
            }
            Phase::Return => {
                self.watch(None);
                if self.glide(Some(dwell_z(self.station))) { (self.phase, self.phase_left) = (Phase::Anemone, self.steps_of(self.times.anemone)); }
            }
        }
    }

    // On to the next anemone ahead, far enough to slow down for it.
    fn home(&mut self) {
        let mut n = (self.cam.abs + VIEW_DIST as i64 - SEG as i64 / 2).div_euclid(LEG);
        while dwell_z(n) < self.cam.abs + 6 * ONE as i64 { n += 1; }
        (self.station, self.phase, self.phase_left) = (n, Phase::Return, 0);
    }

    // Rejoin the scheduled leg at the current position only when leaving continuous travel.
    fn travel(&mut self) {
        if self.always_swim && self.pilot.is_some() {
            self.cruising = true;
            self.cam.speed = CRUISE * self.speed as F / 5;
            self.cam.abs += mul(self.cam.speed, STEP) as i64;
            return;
        }
        if self.cruising {
            self.cruising = false;
            let leg = (self.cam.abs - dwell_z(0)).div_euclid(LEG);
            let mut lo = leg * (DWELL_MS + TRAVEL_MS) + DWELL_MS;
            let mut hi = lo + TRAVEL_MS;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if schedule(mid).0 < self.cam.abs { lo = mid + 1; } else { hi = mid; }
            }
            self.cam.clock = lo;
        }
        self.cam.clock += 50 * self.speed as i64 / 5;
        let (abs, v) = schedule(self.cam.clock);
        (self.cam.abs, self.cam.speed) = (abs, v * self.speed as F / 5);
    }

    /// One step of 50 ms: the camera, the window, every fish, the anemones and the plankton.
    pub fn step(&mut self) {
        self.steps += 1;
        let t = self.time();
        match self.motion {
            Motion::Travel => self.travel(),
            Motion::Aquarium => {
                self.watch(Some(0));
                self.cam.speed = 0;
            }
            Motion::FishEye => {
                // the fish followed, or a new one when it left; without any the camera travels until one comes
                if self.follow.is_none_or(|id| !self.alive(id)) || matches!(self.want, Follow::Number(n) if self.followed().is_none_or(|f| f.0 != n)) { self.choose(true); }
                if self.follow.is_none() { self.travel(); }
            }
            Motion::Showcase => {
                if self.follow.is_some_and(|id| !self.alive(id)) {
                    // a fish followed that left: the next one, blended to (none: on to the next anemone)
                    let held = self.eye;
                    let weight = self.eye_weight();
                    self.follow = self.nearest(F::MAX);
                    self.follows += 1;
                    if self.follow.is_none() && matches!(self.phase, Phase::ToFish | Phase::Fish) { self.home(); }
                    self.blend_from(Source::Still(held, weight));
                }
                self.show();
            }
        }
        self.fly();
        if let Some((from, left, total, turn)) = self.blend {
            // A blend from a fish that left goes on from where the camera was.
            let from = if let Source::Fish(id) = from { if self.alive(id) { from } else { Source::Still(self.eye, ONE) } } else { from };
            self.blend = if left > 1 { Some((from, left - 1, total, turn)) } else { None };
        }
        self.eye = self.look();
        // The window follows the camera: a segment behind it goes, one ahead is made, positions move back by one; a
        // turning camera's window moves back the same way.
        let cam_seg = (self.origin * SEG as i64 + self.eye.at.z as i64).div_euclid(SEG as i64);
        let behind = self.behind();
        while cam_seg - behind > self.segs[0].id {
            let gone = self.segs.remove(0);
            self.leave(gone.id);
            self.rebase(gone.id + 1);
            let next = self.segs[self.segs.len() - 1].id + 1;
            let seg = self.make(next);
            self.segs.push(seg);
        }
        while cam_seg - behind < self.segs[0].id {
            let Some(gone) = self.segs.pop() else { break };
            self.leave(gone.id);
            let first = self.segs[0].id - 1;
            self.rebase(first);
            let seg = self.make(first);
            self.segs.insert(0, seg);
        }
        self.eye = self.look();
        let cam = self.camera();
        // Followers aim at their place beside the leader; a school whose leader left wanders on its own.
        let leaders: Vec<(u64, V3, F, F)> = self.fish.iter().filter(|f| f.role == Role::Wander).map(|f| (f.id, f.pos, f.yaw, f.effort)).collect();
        // The fish the tilt steers (100005-APP-0206); one it let go swims on by its rules from now.
        let pilot = if self.motion == Motion::FishEye { self.pilot.and(self.follow) } else { None };
        if self.piloted != pilot {
            if let Some(f) = self.piloted.and_then(|id| self.fish.iter_mut().find(|f| f.id == id)) { (f.steer, f.timer) = (None, 0); }
            self.piloted = pilot;
        }
        // the morsels back after their time, somewhere else in their segment
        for i in 0..self.segs.len() {
            for k in 0..self.segs[i].nfood {
                let m = self.segs[i].food[k];
                if m.gone == 1 { let (id, gen) = (self.segs[i].id, m.gen); self.segs[i].food[k] = self.morsel_place(id, k, gen); }
                else if m.gone > 1 { self.segs[i].food[k].gone -= 1; }
            }
        }
        // Each fish turns away from the bodies near it (000-APP-0191), from where they all are before any swims.
        super::apart::steer_apart(&mut self.fish);
        for i in 0..self.fish.len() {
            let mut f = self.fish[i].clone();
            if Some(f.id) == pilot {
                self.steered(&mut f, t);
                self.fish[i] = f;
                continue;
            }
            // A fish after food goes on to it while it is there and the fish has time left; then on with its own aims.
            let hunting = match f.prey {
                Some(key) => match self.morsel(key, t) {
                    Some(p) if f.timer > 0 => { f.target = p; true }
                    _ => { (f.prey, f.timer) = (None, 0); false }
                },
                None => false,
            };
            if !hunting { match f.role {
                Role::Follow { leader, offset } => match leaders.iter().find(|l| l.0 == leader) {
                    Some(&(_, at, yaw, effort)) => {
                        let (c, s) = (cos(yaw), sin(yaw));
                        let place = at.add(V3::new(mul(offset.x, c) - mul(offset.z, s), offset.y, mul(offset.x, s) + mul(offset.z, c)));
                        f.target = place;
                        f.cruise = (effort + (place.sub(f.pos).len() - q!(0.3)).clamp(0, q!(0.8))).min(q!(1.6));
                    }
                    None => { f.role = Role::Wander; self.aim(&mut f); }
                },
                Role::Resident { home, .. } => {
                    // Among the arms it rests once, then swims out again: a rest leaves half a second on the timer.
                    let near = f.target.sub(f.pos).len() < q!(0.25);
                    if near && f.rest <= 0 && f.timer > q!(0.5) && (f.target.y - home.y) < q!(0.55) && (f.target.x - home.x).abs() < q!(0.4) { f.rest = q!(1.0) + mul(q!(1.5), f.rng.unit()); f.timer = f.rest + q!(0.5); }
                    else if (near && f.rest <= 0) || f.timer <= 0 { self.aim(&mut f); }
                }
                Role::Wander => if f.target.sub(f.pos).len() < q!(0.5) || f.timer <= 0 { self.aim(&mut f); },
            } }
            // A hungry fish that sees food stares at it a moment, then goes for it; a school's followers keep to it.
            if !hunting && f.hunger > HUNGRY && f.rest <= 0 && !matches!(f.role, Role::Follow { .. }) {
                if let Some((key, p)) = self.sight(&f, t) { (f.prey, f.target, f.stare, f.timer, f.cruise) = (Some(key), p, STARE, HUNT_S, q!(1.1)); }
            }
            f.step();
            if let Some(key) = f.prey {
                if self.bite(&f, key, t) {
                    (f.prey, f.timer, f.hunger) = (None, 0, (f.hunger - MEAL).max(0));
                    self.eaten += 1;
                }
            }
            self.fish[i] = f;
        }
        // What the turns left touching, pushed apart a little (000-APP-0191).
        super::apart::push_apart(&mut self.fish);
        // Fish that left: behind the camera, far to a side or beyond the window. Never one that can be seen, nor the
        // one followed.
        let end = WINDOW as F * SEG;
        let before = self.fish.len();
        let along = ahead(self.eye.yaw);
        let (follow, turns) = (self.follow, self.motion.turns());
        self.fish.retain(|f| {
            if matches!(f.role, Role::Resident { .. }) || Some(f.id) == follow { return true; }
            if !turns { return f.pos.z - cam.z > -q!(3.0) && f.pos.z < end - SEG && (f.pos.x - cam.x).abs() < q!(30.0); }
            let d = f.pos.sub(cam);
            let flat = sqrt64(d.x as i64 * d.x as i64 + d.z as i64 * d.z as i64);
            f.pos.z > 0 && f.pos.z < end && flat < FOG_FAR + q!(4.0) && d.dot(along) > -q!(9.0)
        });
        self.retired += (before - self.fish.len()) as u64;
        self.trim();
        // The travel camera the tilt steers eats a shrimp its eye reaches.
        if self.motion == Motion::Travel && self.pilot.is_some() && self.catch(self.eye.at, CAMERA_REACH, t) { (self.caught, self.eaten) = (self.caught + 1, self.eaten + 1); }
        // New visitors beyond the fog, every 3 s while the reef has room: ahead of the camera, within the window.
        if self.steps % 60 == 0 && self.wanderers() < self.quota() && self.fish.len() < self.limit() {
            self.visitors += 1;
            let mut rng = Rng::new(hash(self.seed ^ 0x7155, self.visitors));
            let at = if !turns {
                let ahead = (cam.z + FOG_FAR + rng.range(q!(2.0), q!(10.0))).min(end - 2 * SEG);
                Some(V3::new(cam.x + rng.range(-q!(10.0), q!(10.0)), rng.range(FLOOR + q!(0.5), q!(0.6)), ahead))
            } else {
                let (far, side) = (FOG_FAR + rng.range(q!(2.0), q!(10.0)), rng.range(-q!(10.0), q!(10.0)));
                let p = cam.add(along.scale(far)).add(V3::new(along.z, 0, -along.x).scale(side)).with_y(rng.range(FLOOR + q!(0.5), q!(0.6)));
                (p.z > SEG && p.z < end - SEG).then_some(p)
            };
            if let Some(at) = at { self.spawn_group(1 << 62 | self.visitors << 8, at, &mut rng); }
        }
        let near: Vec<(V3, F)> = self.fish.iter().filter(|f| self.anemones.iter().any(|a| f.pos.sub(a.centre).len() < q!(3.0))).map(|f| (f.pos, f.length)).collect();
        for a in self.anemones.iter_mut() { a.step(t, &near); }
        let moving = if turns { self.follow.is_some() || self.cam.speed > 0 } else { self.cam.speed > 0 };
        step_motes(&mut self.motes, cam, along, moving, t, &mut self.rng);
        self.eye = self.look();
        self.keep_turn();
    }

    /// The stick the tilt asks for (100005-APP-0206), eased to from where it is; None, nothing steered.
    pub fn steer(&mut self, want: Option<Stick>) {
        self.pilot = want.map(|want| Pilot { want, now: self.pilot.map_or(Stick::default(), |p| p.now) });
    }

    // The travel camera as the tilt steers it: turned within 60° either way, across the reef as it goes on and up or
    // down, within its corridor; without the tilt, eased back to the reef's path, 5 % a step.
    fn fly(&mut self) {
        if let Some(p) = self.pilot.as_mut() { p.ease(50); }
        let c = &mut self.cam;
        match self.pilot.filter(|_| self.motion == Motion::Travel) {
            Some(p) => {
                let s = p.now;
                c.turn = (c.turn - mul(mul(s.turn, CAMERA_TURN_RATE), STEP)).clamp(-CAMERA_TURN, CAMERA_TURN);
                c.side = (c.side - mul(mul(c.speed, sin(c.turn)), STEP)).clamp(-CAMERA_CORRIDOR, CAMERA_CORRIDOR);
                c.lift = (c.lift - mul(mul(s.dive, CAMERA_LIFT_RATE), STEP)).clamp(PILOT_LOW - CAM_Y, PILOT_HIGH - CAM_Y);
                c.tip = -mul(s.dive, CAMERA_TIP);
            }
            None => {
                let back = |v: F| { let v = v - mul(v, q!(0.05)); if v.abs() < 64 { 0 } else { v } };
                (c.turn, c.side, c.lift, c.tip) = (back(c.turn), back(c.side), back(c.lift), back(c.tip));
            }
        }
    }

    // The fish followed as the tilt steers it: its wish turned from its heading and up or down, within the sand, the
    // water's top and its corridor along the reef, at its cruise; it eats a shrimp its mouth reaches.
    fn steered(&mut self, f: &mut Fish, t: F) {
        let s = self.pilot.map_or(Stick::default(), |p| p.now);
        let yaw = f.yaw.wrapping_sub(mul(s.turn, FISH_SWING));
        let mut climb = -mul(s.dive, q!(0.75));
        if climb < 0 { climb = mul(climb, (div(f.pos.y - PILOT_LOW, q!(0.3))).clamp(0, ONE)); }
        if climb > 0 { climb = mul(climb, (div(PILOT_HIGH - f.pos.y, q!(0.3))).clamp(0, ONE)); }
        if f.pos.y < PILOT_LOW { climb = climb.max(q!(0.3)); }
        if f.pos.y > PILOT_HIGH { climb = climb.min(-q!(0.3)); }
        let mut to = V3::new(cos(yaw), climb, sin(yaw));
        let off = f.pos.x - path_x(self.origin * SEG as i64 + f.pos.z as i64);
        let over = (div(off.abs() - (FISH_CORRIDOR - q!(2.0)), q!(2.0))).clamp(0, ONE);
        if over > 0 { to.x -= if off > 0 { 2 * over } else { -2 * over }; }
        (f.steer, f.prey, f.stare, f.rest, f.timer) = (Some(to), None, 0, 0, q!(1.0));
        f.cruise = if f.design == Design::Moray { mul(FISH_CRUISE, q!(0.7)) } else { FISH_CRUISE };
        f.swim(if self.always_swim { f.cruise / 2 } else { 0 });
        if self.catch(f.mouth(), BITE + mul(f.length, q!(0.1)), t) {
            (self.caught, self.eaten, f.hunger) = (self.caught + 1, self.eaten + 1, (f.hunger - MEAL).max(0));
        }
    }

    // The shrimp nearest `at` within `reach` eaten at once; true when one was.
    fn catch(&mut self, at: V3, reach: F, t: F) -> bool {
        let mut best: Option<(usize, usize, V3, F)> = None;
        for (i, s) in self.segs.iter().enumerate() {
            for (k, m) in s.food[..s.nfood].iter().enumerate().filter(|(_, m)| m.here()) {
                let p = m.at(t);
                let d = p.sub(at).len();
                if d <= reach && best.is_none_or(|b| d < b.3) { best = Some((i, k, p, d)); }
            }
        }
        best.is_some_and(|(i, k, p, _)| self.segs[i].food[k].eat(p))
    }

    /// Another cap on the fish (000-APP-0180): those beyond it leave at once, paused or not.
    pub fn set_cap(&mut self, cap: Option<u8>) { self.cap = cap; self.trim(); }

    // Fish beyond the cap, when it was lowered, leave (000-APP-0180): the farthest from the camera first, wanderers
    // before residents, the one followed last. The camera finds another or travels, as when a fish leaves.
    fn trim(&mut self) {
        let (at, follow) = (self.eye.at, self.follow);
        while self.fish.len() > self.limit() {
            let Some(i) = (0..self.fish.len()).max_by_key(|&i| {
                let f = &self.fish[i];
                (Some(f.id) != follow, !matches!(f.role, Role::Resident { .. }), f.pos.sub(at).len(), core::cmp::Reverse(f.tag))
            }) else { break };
            self.fish.swap_remove(i);
            self.retired += 1;
        }
    }

    // A segment left the window: its anemone, and its residents but one followed, which wanders on from there.
    fn leave(&mut self, id: i64) {
        self.anemones.retain(|a| a.segment != id);
        let (before, follow) = (self.fish.len(), self.follow);
        self.fish.retain(|f| Some(f.id) == follow || !matches!(f.role, Role::Resident { station, .. } if station == id));
        self.retired += (before - self.fish.len()) as u64;
        if let Some(f) = self.fish.iter_mut().find(|f| Some(f.id) == follow && matches!(f.role, Role::Resident { station, .. } if station == id)) {
            (f.role, f.timer) = (Role::Wander, 0);
        }
    }

    // Every position moved back so that segment `origin` starts at z = 0.
    fn rebase(&mut self, origin: i64) {
        let dz = ((origin - self.origin) * SEG as i64) as F;
        if dz == 0 { return; }
        self.origin = origin;
        for f in self.fish.iter_mut() { f.shift(dz); }
        for a in self.anemones.iter_mut() { a.shift(dz); }
        for m in self.motes.iter_mut() { m.p.z -= dz; }
        for s in self.segs.iter_mut() {
            for r in s.rocks.iter_mut() { r.c.z -= dz; }
            for c in s.corals.iter_mut() { c.base.z -= dz; }
            for m in s.food.iter_mut() { m.shift(dz); }
        }
        self.eye.at.z -= dz;
        if let Some((Source::Still(e, _), _, _, _)) = self.blend.as_mut() { e.at.z -= dz; }
        self.rebased += 1;
    }

    /// The scene's clock in seconds (Q16), wrapping: it only turns sines, whose turns it keeps whole.
    pub fn time(&self) -> F { (self.steps as i64 * STEP as i64) as F }

    // Ease the lens and the surface together, including an interrupted camera change.
    fn eye_weight(&self) -> F {
        let weight = |s| match s { Source::Fish(_) => ONE, Source::Rail => 0, Source::Still(_, w) => w };
        let to = weight(self.source());
        match self.blend {
            Some((from, left, total, _)) => lerp(weight(from), to, smooth(ONE - (left as i64 * ONE as i64 / total.max(1) as i64) as F)),
            None => to,
        }
    }

    /// The view the camera has of a grid of `cols` × `rows`.
    pub fn view(&self, cols: usize, rows: usize) -> View { self.view_in(Frame::of(cols, rows)) }

    /// The view the camera has through `frame`'s lens (100005-APP-0214), the fish's eye's lens over it (000-APP-0190).
    pub fn view_in(&self, frame: Frame) -> View { View::framed(self.eye.at, self.eye.yaw, self.eye.pitch, frame, FLOOR).through(self.lens, self.eye_weight()) }

    /// Everything into `grid`, over the background's colours `tint` chooses, `beams` of each hundred of the light's
    /// beams standing and the fish at `detail` (000-APP-0180); the points and rays the fish took.
    pub fn draw(&self, grid: &mut Grid, tint: Tint, beams: u8, detail: Detail) -> usize { self.draw_in(grid, Frame::of(grid.cols, grid.rows), tint, beams, detail) }

    /// The same through `frame`'s lens, the grid its size (100005-APP-0214).
    pub fn draw_in(&self, grid: &mut Grid, frame: Frame, tint: Tint, beams: u8, detail: Detail) -> usize {
        let t = self.time();
        let view = self.view_in(frame).tinted(tint);
        grid.clear(&view);
        if tint.water && view.eye > 0 { super::optics::surface(grid, &view, self.origin * SEG as i64, t); }
        sand(grid, &view, self.seed, self.origin * (SEG as i64 >> 12), t);
        for s in &self.segs {
            for r in &s.rocks[..s.nrocks] { r.draw(grid, &view, ROCK, REEF); }
            for c in &s.corals[..s.ncorals] { c.draw(&self.corals[c.shape as usize % CORAL_SHAPES], grid, &view, t); }
        }
        for a in &self.anemones { a.draw(grid, &view); }
        for s in &self.segs { for m in &s.food[..s.nfood] { m.draw(grid, &view, t); } }
        let mut drawn = 0;
        for f in &self.fish {
            // the fish whose eyes the camera is at, or nearly, is not drawn
            if Some(f.id) == self.follow && f.pos.sub(self.eye.at).len() < mul(INSIDE, f.length) { continue; }
            drawn += f.draw(grid, &view, t, detail);
        }
        outline(grid, self.steps, frame.at);
        draw_motes(&self.motes, grid, &view, t);
        shafts(grid, &view, t, self.seed, self.origin * SEG as i64, beams);
        drawn
    }

    /// The reef's memory in bytes.
    pub fn bytes(&self) -> usize {
        self.segs.capacity() * core::mem::size_of::<Segment>() + self.fish.capacity() * core::mem::size_of::<Fish>()
            + self.anemones.capacity() * core::mem::size_of::<Anemone>() + self.motes.capacity() * core::mem::size_of::<Mote>()
            + self.corals.capacity() * core::mem::size_of::<Coral>()
    }

    /// What must hold at every step: pools within their caps, the window whole, every number within its bounds.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.fish.len() > MAX_FISH { return Err("more fish than 32"); }
        if self.fish.len() > self.limit() { return Err("more fish than the cap"); }
        if self.segs.len() != WINDOW { return Err("the window is not 12 segments"); }
        if self.anemones.len() > MAX_ANEMONES { return Err("more anemones than 2"); }
        if self.motes.len() != MOTES { return Err("motes lost or added"); }
        if self.segs[0].id != self.origin { return Err("the origin is not the window's first segment"); }
        if self.segs.windows(2).any(|w| w[1].id != w[0].id + 1) { return Err("the window has a gap"); }
        if self.fish.capacity() > MAX_FISH || self.segs.capacity() > WINDOW + 1 || self.anemones.capacity() > MAX_ANEMONES { return Err("a pool grew"); }
        if !self.fish.iter().all(|f| f.sane(BOUND)) { return Err("a fish beyond its bounds"); }
        if !self.anemones.iter().all(|a| a.sane(BOUND)) { return Err("an anemone beyond its bounds"); }
        if self.segs.iter().any(|s| s.nfood > PER_SEGMENT || !s.food.iter().all(|m| m.sane(BOUND))) { return Err("food beyond its pool or bounds"); }
        let cam = self.camera();
        if cam.z.abs() >= BOUND || cam.x.abs() >= BOUND || self.motes.iter().any(|m| m.p.z.abs() >= BOUND || m.p.x.abs() >= BOUND) { return Err("the camera or a mote beyond its bounds"); }
        let mut ids: Vec<u64> = self.fish.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1]) { return Err("two fish with one identity"); }
        if self.follow.is_some_and(|id| !self.alive(id)) { return Err("the fish followed is gone"); }
        Ok(())
    }

    /// A number made from the whole state, to compare runs.
    pub fn digest(&self) -> u64 {
        use core::hash::{Hash, Hasher};
        let mut h = Fnv(0xCBF2_9CE4_8422_2325);
        (self.origin, &self.segs, &self.fish, &self.anemones, &self.motes, &self.cam, self.steps, &self.rng).hash(&mut h);
        (self.eye, self.blend, self.follow, self.phase, self.phase_left, self.station, self.waited, self.next_tag, self.eaten).hash(&mut h);
        (self.pilot, self.piloted, self.caught, self.cruising).hash(&mut h);
        h.finish()
    }
}

// FNV-1a, for `digest`.
struct Fnv(u64);
impl core::hash::Hasher for Fnv {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.0 = (self.0 ^ b as u64).wrapping_mul(0x100_0000_01B3); } }
}
