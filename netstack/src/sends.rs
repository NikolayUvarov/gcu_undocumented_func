//! What became of the frames handed to a card, counted apart (801-NET-0093, 100005-NET-0132): a card whose driver
//! answers no, one whose driver does not answer in time, and one whose link is down lose frames for different reasons.
use core::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate { Taken, Refused, Unanswered, LinkDown }

impl Fate {
    /// `answer`: whether the driver took the frame, or None when it did not answer in time; `up`: the link as last read.
    pub fn of(answer: Option<bool>, up: bool) -> Self {
        match answer {
            Some(true) => Self::Taken,
            _ if !up => Self::LinkDown,
            Some(false) => Self::Refused,
            None => Self::Unanswered,
        }
    }
}

/// One card's frames by fate, since the stack started.
pub struct Counts([AtomicU64; 4]);

impl Counts {
    pub const NEW: Self = Self([const { AtomicU64::new(0) }; 4]);
    pub fn add(&self, fate: Fate) { self.0[fate as usize].fetch_add(1, Ordering::Relaxed); }
    pub fn taken(&self) -> u64 { self.0[Fate::Taken as usize].load(Ordering::Relaxed) }
    pub fn read(&self) -> Tally { Tally([0, 1, 2, 3].map(|i| self.0[i].load(Ordering::Relaxed))) }
}

/// Counts at one moment, or between two.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tally(pub [u64; 4]);

impl Tally {
    pub fn since(self, earlier: Self) -> Self { Self([0, 1, 2, 3].map(|i| self.0[i].saturating_sub(earlier.0[i]))) }
    pub fn any(self) -> bool { self.0.iter().any(|&n| n > 0) }
}

impl core::fmt::Display for Tally {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} FRAMES TAKEN, {} REFUSED, {} UNANSWERED, {} WITH THE LINK DOWN", self.0[0], self.0[1], self.0[2], self.0[3])
    }
}
