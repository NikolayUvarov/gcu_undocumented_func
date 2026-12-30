//! The level meter (269-APP-0270): each channel's peak in dBFS, falling as a meter's bar does, and the highest of the
//! last moments held beside it. No system calls: tests/rec_host.rs.

/// The least level shown; digital silence is below it.
pub const FLOOR: i32 = -60;
/// How fast the bar falls, and how long the highest level stays.
const FALL_DB_S: u64 = 30;
const HOLD_MS: u64 = 1500;

/// Left and right: `now` in tenths of a dB, `hold` in dB.
pub struct Meter { now: [i32; 2], hold: [i32; 2], held: [u64; 2], fell: u64, /** The highest level of all, in dBFS. */ pub peak: i32 }

impl Default for Meter { fn default() -> Self { Self { now: [FLOOR * 10; 2], hold: [FLOOR; 2], held: [0; 2], fell: 0, peak: -90 } } }

impl Meter {
    /// Left and right samples heard at `ms`; `db` gives a peak's dBFS (`mind::voice::meter`).
    pub fn take(&mut self, samples: &[i16], ms: u64, db: impl Fn(i16) -> i32) {
        self.fall(ms);
        for c in 0..2 {
            let peak = samples.iter().skip(c).step_by(2).map(|s| s.saturating_abs()).max().unwrap_or(0);
            let level = db(peak);
            self.peak = self.peak.max(level);
            self.now[c] = self.now[c].max(level * 10);
            if level >= self.hold[c] || ms >= self.held[c] + HOLD_MS { (self.hold[c], self.held[c]) = (level.max(FLOOR), ms); }
        }
    }

    /// The levels to show at `ms`: each channel's bar and the level held, in dBFS from `FLOOR` to 0.
    pub fn shown(&mut self, ms: u64) -> [(i32, i32); 2] {
        self.fall(ms);
        [0, 1].map(|c| ((self.now[c] / 10).min(0), self.hold[c]))
    }

    // Before a level is taken as well: one just heard is shown as high as it was.
    fn fall(&mut self, ms: u64) {
        let fall = (ms.saturating_sub(self.fell) * FALL_DB_S / 100).min(1000) as i32;
        if fall > 0 { self.fell = ms; }
        for now in &mut self.now { *now = (*now - fall).max(FLOOR * 10); }
    }
}
