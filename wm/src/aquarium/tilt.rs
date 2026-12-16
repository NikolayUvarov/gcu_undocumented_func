//! The phone's tilt steering the aquarium (100005-APP-0206): the accelerometer's reading in the panel's axes, turned
//! into the desk's, read against a base held 45° forward (sitting) or 45° back (lying) as a stick to dive or climb and
//! to turn. A dead zone of 4°, full at 30°, eased over 150 ms; level once readings stop for a second. The POCO C40's
//! sensor is an accelerometer alone, so the tilt comes from gravity. The same reading holds the horizon level with the
//! ground when the owner asks (100005-APP-0214). No system calls: tests/aquarium_host.rs.
use super::math::{atan2, mul, sqrt64, turn_to, F, ONE};

/// What the tilt steers from: nothing, the phone held 45° forward (sitting) or 45° back (lying, the screen over you).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Steering { Off, Forward, Back }

impl Steering {
    pub const ALL: [Steering; 3] = [Steering::Off, Steering::Forward, Steering::Back];

    /// Its name in `data/wm.conf` (`aquarium-steer`).
    pub fn name(self) -> &'static str { match self { Steering::Off => "off", Steering::Forward => "tilt-forward", Steering::Back => "tilt-back" } }

    pub fn parse(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|s| s.name() == name) }

    /// The base's pitch: the angle the face makes with the vertical, towards the sky (turns).
    fn base(self) -> Option<F> { match self { Steering::Off => None, Steering::Forward => Some(ONE / 8), Steering::Back => Some(-ONE / 8) } }
}

/// The desk's turn, clockwise from its pixels into the panel's (display.wit 1.8's `orientation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Turn { #[default] Up, Right, Down, Left }

/// The accelerometer's reading in mg, in the panel's axes as Android takes them: x to its right edge, y to its top edge
/// and z out of its face, the reaction to gravity (lying face up it reads z = +1000).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Reading { pub x: i32, pub y: i32, pub z: i32 }

/// The stick: `dive` from −ONE (climb fully) to ONE (dive fully) and `turn` from −ONE (left) to ONE (right).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stick { pub dive: F, pub turn: F }

/// The dead zone and the tilt that steers fully (turns: 4° and 30°).
pub const DEAD: F = ONE * 4 / 360;
pub const FULL: F = ONE * 30 / 360;
/// A reading's ease and how long one is good for (ms).
pub const EASE_MS: u64 = 150;
pub const STALE_MS: u64 = 1000;
// Under 0.3 g up cannot be told from down: falling, or no reading.
const WEAK_MG: i64 = 300;

// The reading along the desk's right and its top edge, the desk turned by `turn`.
fn desk(r: Reading, turn: Turn) -> (i64, i64) {
    let (x, y) = match turn { Turn::Up => (r.x, r.y), Turn::Right => (-r.y, r.x), Turn::Down => (-r.x, -r.y), Turn::Left => (r.y, -r.x) };
    (x as i64, y as i64)
}

/// The tilt from the base as a stick, the desk turned by `turn`: the top edge tilted away dives, towards you climbs, and
/// tilted to the right (its right edge down, or turned clockwise as a wheel) turns right. None when off or too weak.
pub fn stick(steering: Steering, r: Reading, turn: Turn) -> Option<Stick> {
    let base = steering.base()?;
    let ((x, y), z) = (desk(r, turn), r.z as i64);
    if x * x + y * y + z * z < WEAK_MG * WEAK_MG { return None; }
    // the face's tilt towards the sky, and the tilt about it within the face (positive to the right)
    let pitch = atan2(z as F, sqrt64(x * x + y * y));
    let roll = atan2(-x as F, y as F);
    Some(Stick { dive: shaped(pitch - base), turn: shaped(roll) })
}

// An angle past the dead zone, as a part of the full tilt with its sign.
fn shaped(a: F) -> F {
    let past = ((a.abs() - DEAD) as i64 * ONE as i64 / (FULL - DEAD) as i64).clamp(0, ONE as i64) as F;
    if a < 0 { -past } else { past }
}

/// Where the aquarium's horizon lies (`aquarium-horizon`, 100005-APP-0214): along the screen, or level with the ground
/// whatever the phone's turn as a wheel, the picture turned against it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Horizon { #[default] Screen, Level }

impl Horizon {
    pub const ALL: [Horizon; 2] = [Horizon::Screen, Horizon::Level];
    pub fn name(self) -> &'static str { match self { Horizon::Screen => "screen", Horizon::Level => "level" } }
    pub fn parse(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|h| h.name() == name) }
}

/// The least of gravity across the face that says which way the desk is turned (mg): nearer than about 15° to lying
/// flat, the angle is the sensor's noise.
pub const LEAN_MG: i64 = 250;

/// How far the desk is turned clockwise as a wheel from upright (turns, −½ to ½): the angle of the reaction to gravity
/// across the face from the desk's top edge, the desk turned by `turn` (100005-APP-0214). None lying nearly flat.
pub fn roll(r: Reading, turn: Turn) -> Option<F> {
    let (x, y) = desk(r, turn);
    if x * x + y * y < LEAN_MG * LEAN_MG { return None; }
    Some(atan2(-x as F, y as F))
}

/// The horizon's turn on the screen (100005-APP-0214): the angle asked for and the one shown, eased towards it the short
/// way round over `EASE_MS`; within a two-thousandth of a turn it is the one asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Level { pub want: F, pub now: F }

impl Level {
    pub fn ease(&mut self, ms: u64) {
        let gap = turn_to(self.now, self.want);
        if gap.abs() <= ONE / 2048 { self.now = self.want; return; }
        let k = (ms as i64 * ONE as i64 / (EASE_MS + ms) as i64) as F;
        self.now = (self.now.wrapping_add(mul(gap, k)) << 16) >> 16;
    }
}

/// The stick the world steers by: the one asked for, and the one now, eased towards it a step at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pilot { pub want: Stick, pub now: Stick }

impl Pilot {
    /// One step of `step_ms` on: the stick now a step's share of the way to the one asked for.
    pub fn ease(&mut self, step_ms: u64) {
        let k = (step_ms as i64 * ONE as i64 / (EASE_MS + step_ms) as i64) as F;
        self.now.dive += mul(self.want.dive - self.now.dive, k);
        self.now.turn += mul(self.want.turn - self.now.turn, k);
    }
}
