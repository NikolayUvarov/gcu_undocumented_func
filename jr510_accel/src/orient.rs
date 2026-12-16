//! Integer-only gravity-based screen orientation classifier with flat-table hold, angular hysteresis, debounce settle
//! count, rotation lock switch, and manual override (100005-MOB-0046).
//! Phone body frame convention (Android / standard portrait phone):
//!   +X right edge, +Y top edge, +Z out of screen.
//!   Upright Portrait0:    gravity ≈ (0, +1000, 0)
//!   Landscape90 (CCW):    gravity ≈ (+1000, 0, 0)
//!   Upside-down Port180:  gravity ≈ (0, -1000, 0)
//!   Landscape270 (CW):    gravity ≈ (-1000, 0, 0)
//! No `mind` dependency and no floating point: soft-float safe on aarch64 and host-tested in tests/jr510_accel_host.rs.
#![allow(dead_code)]

use crate::chip::Sample;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Portrait0,
    Landscape90,
    Portrait180,
    Landscape270,
}

impl Orientation {
    pub fn degrees(self) -> u16 {
        match self {
            Orientation::Portrait0 => 0,
            Orientation::Landscape90 => 90,
            Orientation::Portrait180 => 180,
            Orientation::Landscape270 => 270,
        }
    }

    pub fn is_portrait(self) -> bool {
        matches!(self, Orientation::Portrait0 | Orientation::Portrait180)
    }

    pub fn name(self) -> &'static str {
        match self {
            Orientation::Portrait0 => "portrait-0",
            Orientation::Landscape90 => "landscape-90",
            Orientation::Portrait180 => "portrait-180",
            Orientation::Landscape270 => "landscape-270",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Minimum |g|^2 in mg^2 to accept a sample (default 600^2 = 0.6g, rejects free-fall).
    pub min_mag_sq_mg2: i64,
    /// Maximum |g|^2 in mg^2 to accept a sample (default 1500^2 = 1.5g, rejects sharp shock/shake).
    pub max_mag_sq_mg2: i64,
    /// Minimum in-plane (X,Y) magnitude^2 in mg^2 (default 420^2 ≈ sin(25°), holds orientation when flat on table).
    pub min_xy_sq_mg2: i64,
    /// Hysteresis ratio scaled by 100: dominant axis must exceed secondary axis by `hyst_pct / 100` (default 143 ≈ tan(55°)).
    pub hyst_pct: i64,
    /// Consecutive candidate samples required before committing a new orientation (default 3 = 300 ms at 10 Hz).
    pub settle_samples: u8,
    /// Whether upside-down Portrait180 is allowed (default false on phones unless enabled).
    pub allow_portrait_180: bool,
}

impl Config {
    pub const DEFAULT: Config = Config {
        min_mag_sq_mg2: 600 * 600,
        max_mag_sq_mg2: 1500 * 1500,
        min_xy_sq_mg2: 420 * 420,
        hyst_pct: 143,
        settle_samples: 3,
        allow_portrait_180: false,
    };
}

pub struct Classifier {
    current: Orientation,
    locked: bool,
    pending: Option<(Orientation, u8)>,
    config: Config,
}

impl Classifier {
    pub fn new(initial: Orientation, locked: bool, config: Config) -> Self {
        Classifier { current: initial, locked, pending: None, config }
    }

    pub fn current(&self) -> Orientation {
        self.current
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// Toggles the rotation lock switch (e.g. from the Power-key menu).
    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
        self.pending = None;
    }

    /// Applies an explicit manual rotation choice (works even while auto-rotation is locked).
    pub fn set_manual(&mut self, orient: Orientation) -> bool {
        self.pending = None;
        if self.current != orient {
            self.current = orient;
            true
        } else {
            false
        }
    }

    /// A gap breaks the run of consecutive readings without changing the lock or current orientation.
    pub fn missed_sample(&mut self) {
        self.pending = None;
    }

    /// Feeds one gravity sample (milli-g). Returns `Some(new_orientation)` only when unlocked and settled.
    pub fn feed(&mut self, s: Sample) -> Option<Orientation> {
        let before = self.current;
        self.settled(s).filter(|turn| *turn != before)
    }

    // A restarted client also needs the first settled reading, even if it matches the default portrait.
    fn settled(&mut self, s: Sample) -> Option<Orientation> {
        let Some(candidate) = self.classify_instant(s).filter(|_| !self.locked) else {
            self.missed_sample();
            return None;
        };
        let count = match self.pending {
            Some((prev, count)) if prev == candidate => count.saturating_add(1),
            _ => 1,
        };
        self.pending = Some((candidate, count));
        if count < self.config.settle_samples.max(1) { return None; }
        self.current = candidate;
        Some(candidate)
    }

    fn classify_instant(&self, s: Sample) -> Option<Orientation> {
        let x = s.x_mg as i64;
        let y = s.y_mg as i64;
        let z = s.z_mg as i64;
        let xy_sq = x * x + y * y;
        let mag_sq = xy_sq + z * z;
        if mag_sq < self.config.min_mag_sq_mg2 || mag_sq > self.config.max_mag_sq_mg2 {
            return None;
        }
        if xy_sq < self.config.min_xy_sq_mg2 {
            return None;
        }
        let ax = x.abs();
        let ay = y.abs();

        // Hold current orientation inside the diagonal hysteresis band (35..55 deg) and when switching portrait<->landscape.
        let strong_portrait = ay * 100 >= ax * self.config.hyst_pct;
        let strong_landscape = ax * 100 >= ay * self.config.hyst_pct;
        if !strong_portrait && !strong_landscape {
            return None;
        }

        let cand = if strong_portrait {
            if y >= 0 {
                Orientation::Portrait0
            } else if self.config.allow_portrait_180 {
                Orientation::Portrait180
            } else {
                return None;
            }
        } else if x >= 0 {
            Orientation::Landscape90
        } else {
            Orientation::Landscape270
        };

        Some(cand)
    }
}

/// A new turn is immediate after debounce. Retry a failed call and periodically refresh a restarted compositor.
#[derive(Default)]
pub struct Reports {
    last: Option<(Orientation, usize, bool)>,
}

impl Reports {
    pub fn next(&self, classifier: &mut Classifier, sample: Sample, now: usize) -> Option<Orientation> {
        let turn = classifier.settled(sample)?;
        if let Some((old, at, delivered)) = self.last {
            let interval = if delivered { 2_000 } else { 500 };
            if turn == old && now.wrapping_sub(at) < interval { return None; }
        }
        Some(turn)
    }

    pub fn sent(&mut self, turn: Orientation, now: usize, delivered: bool) {
        self.last = Some((turn, now, delivered));
    }
}

/// Native panel axes after the calibrated mount. The desk applies the quarter turn once.
pub fn axes(sample: Sample) -> [u16; 3] {
    [sample.x_mg, sample.y_mg, sample.z_mg].map(|v| v as i16 as u16)
}
