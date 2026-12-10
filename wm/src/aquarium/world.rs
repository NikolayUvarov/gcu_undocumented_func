//! The reef the camera swims through (000-APP-0171): segments 8 units long, each made from (seed, its number) alone,
//! kept in a window of 12 around the camera; an anemone with three clownfish every sixth segment, where the camera
//! of `travel` stops for 24 s before it swims on for 60 s (6 s of easing at each end), the reference's defaults; fish that live there, wander or
//! swim in schools, each with an identity that outlives the segment it came from. Positions are counted from the
//! window's first segment and moved back a whole segment at a time, exactly, so long travel adds no jitter.
use super::draw::{outline, shafts, Grid, View, FOG_FAR, REEF, ROCK};
use super::fish::{Design, Fish, Role, STEP};
use super::math::{cos, hash, mul, q, rgb, sin, Rng, F, ONE, V3};
use super::reef::{draw_motes, respawn, sand, step_motes, Anemone, Coral, Mote, Rock, Stand};
use alloc::vec::Vec;

/// How the camera moves: it stays at the first anemone, or it travels from one to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motion { Aquarium, Travel }

pub const SEG: F = q!(8.0);
pub const WINDOW: usize = 12;
const BEHIND: i64 = 2;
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

/// A segment of the reef: its number and what stands in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Segment { pub id: i64, pub rocks: [Rock; 4], pub nrocks: usize, pub corals: [Stand; 7], pub ncorals: usize }

/// The camera: its schedule's clock (ms), where it is along the reef (absolute, Q16 units) and how fast it goes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Camera { pub clock: i64, pub abs: i64, pub speed: F, pub look: V3 }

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
pub struct World {
    pub seed: u64, pub motion: Motion, pub density: u8, pub speed: u8,
    /// The absolute number of the segment where z = 0.
    pub origin: i64,
    pub segs: Vec<Segment>, pub fish: Vec<Fish>, pub anemones: Vec<Anemone>, pub motes: Vec<Mote>, corals: Vec<Coral>,
    pub cam: Camera, pub steps: u64, rng: Rng, visitors: u64,
    /// How many times positions were moved back by a segment, and fish that left.
    pub rebased: u64, pub retired: u64, pub made: u64,
}

impl World {
    /// The reef for `seed`, or None when its memory is refused.
    pub fn new(seed: u64, motion: Motion, density: u8, speed: u8) -> Option<Self> {
        let mut w = World { seed, motion, density: density.clamp(1, 5), speed: speed.min(10), origin: 0, segs: Vec::new(), fish: Vec::new(), anemones: Vec::new(),
                            motes: Vec::new(), corals: Vec::new(), cam: Camera::default(), steps: 0, rng: Rng::new(hash(seed, 0x51A7)), visitors: 0, rebased: 0, retired: 0, made: 0 };
        w.segs.try_reserve_exact(WINDOW).ok()?;
        w.fish.try_reserve_exact(MAX_FISH).ok()?;
        w.anemones.try_reserve_exact(MAX_ANEMONES).ok()?;
        w.motes.try_reserve_exact(MOTES).ok()?;
        w.corals.try_reserve_exact(CORAL_SHAPES).ok()?;
        for k in 0..CORAL_SHAPES { w.corals.push(Coral::grow(hash(seed, 0xC0 + k as u64))); }
        w.cam.clock = if motion == Motion::Travel { -TRAVEL_MS / 2 } else { 0 }; // halfway through the first approach
        w.cam.abs = if motion == Motion::Travel { schedule(w.cam.clock).0 } else { dwell_z(0) };
        w.origin = w.cam.abs.div_euclid(SEG as i64) - BEHIND;
        for id in w.origin..w.origin + WINDOW as i64 { let seg = w.make(id); w.segs.push(seg); }
        let cam = w.camera();
        for _ in 0..MOTES { let mut m = Mote::default(); respawn(&mut m, cam, false, &mut w.rng); w.motes.push(m); }
        Some(w)
    }

    /// The camera's place, counted from the window's start.
    pub fn camera(&self) -> V3 {
        let z = (self.cam.abs - self.origin * SEG as i64) as F;
        let x = match self.motion { Motion::Travel => path_x(self.cam.abs + VIEW_DIST as i64), Motion::Aquarium => path_x(station_z(0)) };
        V3::new(x + self.cam.look.x, CAM_Y + self.cam.look.y, z)
    }

    fn rel(&self, abs: i64) -> F { (abs - self.origin * SEG as i64) as F }

    fn wanderers(&self) -> usize { self.fish.iter().filter(|f| !matches!(f.role, Role::Resident { .. })).count() }
    fn quota(&self) -> usize { (4 + 4 * self.density as usize).min(MAX_FISH - RESIDENTS * MAX_ANEMONES) }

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
                if self.fish.len() < MAX_FISH { self.fish.push(f); self.made += 1; }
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
        // The fish born in this segment, within the population's quota.
        for g in 0..2u64 {
            if rng.unit() >= mul(q!(0.13), self.density as F * ONE) { continue; }
            let z = self.rel(abs0) + rng.range(0, SEG);
            let at = path_x(abs0) + rng.range(-q!(6.0), q!(6.0));
            self.spawn_group((id as u64) << 8 | (0x10 + (g << 4)), V3::new(at, rng.range(FLOOR + q!(0.5), q!(0.6)), z), &mut rng);
        }
        seg
    }

    // A wanderer or a school at `at`, with identities from `base`, if the quota allows.
    fn spawn_group(&mut self, base: u64, at: V3, rng: &mut Rng) {
        let room = self.quota().saturating_sub(self.wanderers());
        if room == 0 { return; }
        let pick = rng.unit();
        let yaw = rng.unit();
        if pick < q!(0.45) && room >= 3 {
            let n = (3 + rng.below(4) as usize).min(room);
            let leader = base;
            for k in 0..n {
                let length = rng.range(q!(0.22), q!(0.32));
                let offset = if k == 0 { V3::default() } else { V3::new(rng.range(-q!(0.9), q!(0.2)), rng.range(-q!(0.3), q!(0.3)), rng.range(-q!(0.6), q!(0.6))) };
                let role = if k == 0 { Role::Wander } else { Role::Follow { leader, offset } };
                let mut f = Fish::new(base + k as u64, Design::Chromis, length, role, at.add(offset), yaw, Rng::new(hash(self.seed, base + k as u64)));
                f.cruise = rng.range(q!(0.7), q!(1.1));
                if k == 0 { self.aim(&mut f); }
                self.fish.push(f);
                self.made += 1;
            }
        } else {
            let (design, length) = if pick < q!(0.75) { (Design::Tang, rng.range(q!(0.45), q!(0.65))) } else { (Design::Clown, rng.range(q!(0.35), q!(0.5))) };
            let mut f = Fish::new(base, design, length, Role::Wander, at, yaw, Rng::new(hash(self.seed, base)));
            self.aim(&mut f);
            self.fish.push(f);
            self.made += 1;
        }
    }

    // A new aim for a fish that reached its last one: a resident circles its anemone or dives into its arms; a
    // wanderer swims past the camera, across the reef or lingers.
    fn aim(&self, f: &mut Fish) {
        let cam = self.camera();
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
                f.target = if r < q!(0.45) {
                    let side = if f.pos.x >= cam.x { ONE } else { -ONE };
                    V3::new(cam.x + mul(side, rng.range(q!(1.5), q!(6.0))), y, cam.z - q!(6.0))
                } else if r < q!(0.8) {
                    let away = if f.pos.x >= cam.x { -ONE } else { ONE };
                    V3::new(f.pos.x + mul(away, rng.range(q!(6.0), q!(12.0))), y, f.pos.z + rng.range(-q!(3.0), q!(3.0)))
                } else {
                    f.pos.add(V3::new(rng.range(-q!(2.5), q!(2.5)), rng.range(-q!(0.5), q!(0.5)), rng.range(-q!(2.5), q!(2.5))))
                };
                f.target.y = f.target.y.clamp(FLOOR + q!(0.35), q!(0.8));
                f.cruise = if f.design == Design::Chromis { rng.range(q!(0.7), q!(1.1)) } else { rng.range(q!(0.5), q!(1.0)) };
                f.timer = rng.range(q!(5.0), q!(12.0));
            }
        }
    }

    /// One step of 50 ms: the camera, the window, every fish, the anemones and the plankton.
    pub fn step(&mut self) {
        self.steps += 1;
        let t = self.time();
        match self.motion {
            Motion::Travel => {
                self.cam.clock += 50 * self.speed as i64 / 5;
                let (abs, v) = schedule(self.cam.clock);
                (self.cam.abs, self.cam.speed) = (abs, v * self.speed as F / 5);
            }
            Motion::Aquarium => {
                // It keeps the first clownfish near the middle, a moment late.
                let home = self.fish.iter().find(|f| matches!(f.role, Role::Resident { station: 0, .. })).map(|f| (f.pos, f.role));
                if let Some((pos, Role::Resident { home, .. })) = home {
                    let want = V3::new(mul(pos.x - home.x, q!(0.35)), mul(pos.y - home.y - q!(0.4), q!(0.25)), 0);
                    self.cam.look = self.cam.look.add(want.sub(self.cam.look).scale(mul(STEP, q!(0.8))));
                }
                self.cam.speed = 0;
            }
        }
        // The window follows the camera: a segment behind it goes, one ahead is made, positions move back by one.
        let cam_seg = self.cam.abs.div_euclid(SEG as i64);
        while cam_seg - BEHIND > self.segs[0].id {
            let gone = self.segs.remove(0);
            self.anemones.retain(|a| a.segment != gone.id);
            let before = self.fish.len();
            self.fish.retain(|f| !matches!(f.role, Role::Resident { station, .. } if station == gone.id));
            self.retired += (before - self.fish.len()) as u64;
            self.rebase(gone.id + 1);
            let next = self.segs[self.segs.len() - 1].id + 1;
            let seg = self.make(next);
            self.segs.push(seg);
        }
        let cam = self.camera();
        // Followers aim at their place beside the leader; a school whose leader left wanders on its own.
        let leaders: Vec<(u64, V3, F, F)> = self.fish.iter().filter(|f| f.role == Role::Wander).map(|f| (f.id, f.pos, f.yaw, f.effort)).collect();
        for i in 0..self.fish.len() {
            let mut f = self.fish[i].clone();
            match f.role {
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
                    let near = f.target.sub(f.pos).len() < q!(0.25);
                    if near && f.rest <= 0 && (f.target.y - home.y) < q!(0.55) && (f.target.x - home.x).abs() < q!(0.4) { f.rest = q!(1.0) + mul(q!(1.5), f.rng.unit()); f.timer = f.rest + q!(0.5); }
                    else if (near && f.rest <= 0) || f.timer <= 0 { self.aim(&mut f); }
                }
                Role::Wander => if f.target.sub(f.pos).len() < q!(0.5) || f.timer <= 0 { self.aim(&mut f); },
            }
            f.step();
            self.fish[i] = f;
        }
        // Fish that left: behind the camera, far to a side or beyond the window. Never one that can be seen.
        let end = WINDOW as F * SEG;
        let before = self.fish.len();
        self.fish.retain(|f| matches!(f.role, Role::Resident { .. }) || (f.pos.z - cam.z > -q!(3.0) && f.pos.z < end - SEG && (f.pos.x - cam.x).abs() < q!(30.0)));
        self.retired += (before - self.fish.len()) as u64;
        // New visitors beyond the fog, every 3 s while the reef has room.
        if self.steps % 60 == 0 && self.wanderers() < self.quota() {
            self.visitors += 1;
            let mut rng = Rng::new(hash(self.seed ^ 0x7155, self.visitors));
            let ahead = (cam.z + FOG_FAR + rng.range(q!(2.0), q!(10.0))).min(end - 2 * SEG);
            let at = V3::new(cam.x + rng.range(-q!(10.0), q!(10.0)), rng.range(FLOOR + q!(0.5), q!(0.6)), ahead);
            self.spawn_group(1 << 62 | self.visitors << 8, at, &mut rng);
        }
        let near: Vec<(V3, F)> = self.fish.iter().filter(|f| self.anemones.iter().any(|a| f.pos.sub(a.centre).len() < q!(3.0))).map(|f| (f.pos, f.length)).collect();
        for a in self.anemones.iter_mut() { a.step(t, &near); }
        step_motes(&mut self.motes, cam, self.cam.speed > 0, t, &mut self.rng);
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
        }
        self.rebased += 1;
    }

    /// The scene's clock in seconds (Q16), wrapping: it only turns sines, whose turns it keeps whole.
    pub fn time(&self) -> F { (self.steps as i64 * STEP as i64) as F }

    /// Everything into `grid`.
    pub fn draw(&self, grid: &mut Grid) {
        let t = self.time();
        let view = View::new(self.camera(), grid.cols, grid.rows, FLOOR);
        grid.clear(&view);
        sand(grid, &view, self.seed, self.origin * (SEG as i64 >> 12), t);
        for s in &self.segs {
            for r in &s.rocks[..s.nrocks] { r.draw(grid, &view, ROCK, REEF); }
            for c in &s.corals[..s.ncorals] { c.draw(&self.corals[c.shape as usize % CORAL_SHAPES], grid, &view, t); }
        }
        for a in &self.anemones { a.draw(grid, &view); }
        for f in &self.fish { f.draw(grid, &view, t); }
        outline(grid, self.steps);
        draw_motes(&self.motes, grid, &view, t);
        shafts(grid, &view, t);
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
        if self.segs.len() != WINDOW { return Err("the window is not 12 segments"); }
        if self.anemones.len() > MAX_ANEMONES { return Err("more anemones than 2"); }
        if self.motes.len() != MOTES { return Err("motes lost or added"); }
        if self.segs[0].id != self.origin { return Err("the origin is not the window's first segment"); }
        if self.segs.windows(2).any(|w| w[1].id != w[0].id + 1) { return Err("the window has a gap"); }
        if self.fish.capacity() > MAX_FISH || self.segs.capacity() > WINDOW + 1 || self.anemones.capacity() > MAX_ANEMONES { return Err("a pool grew"); }
        if !self.fish.iter().all(|f| f.sane(BOUND)) { return Err("a fish beyond its bounds"); }
        if !self.anemones.iter().all(|a| a.sane(BOUND)) { return Err("an anemone beyond its bounds"); }
        let cam = self.camera();
        if cam.z.abs() >= BOUND || self.motes.iter().any(|m| m.p.z.abs() >= BOUND) { return Err("the camera or a mote beyond its bounds"); }
        let mut ids: Vec<u64> = self.fish.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1]) { return Err("two fish with one identity"); }
        Ok(())
    }

    /// A number made from the whole state, to compare runs.
    pub fn digest(&self) -> u64 {
        use core::hash::{Hash, Hasher};
        let mut h = Fnv(0xCBF2_9CE4_8422_2325);
        (self.origin, &self.segs, &self.fish, &self.anemones, &self.motes, &self.cam, self.steps, &self.rng).hash(&mut h);
        h.finish()
    }
}

// FNV-1a, for `digest`.
struct Fnv(u64);
impl core::hash::Hasher for Fnv {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.0 = (self.0 ^ b as u64).wrapping_mul(0x100_0000_01B3); } }
}
