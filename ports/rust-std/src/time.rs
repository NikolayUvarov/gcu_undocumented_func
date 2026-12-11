//! `std::time` (`Duration`, `Instant`, `SystemTime`, `UNIX_EPOCH`) over `libmind_posix.a` `clock_gettime`
//! (650-DEV-0004).

use core::ops::{Add, AddAssign, Sub};
pub use core::time::Duration;
use crate::pal::{self, CTimespec};

fn clock_ns(clk_id: i32) -> u128 {
    let mut ts = CTimespec::default();
    if unsafe { pal::clock_gettime(clk_id, &mut ts) } == 0 && ts.tv_sec >= 0 {
        (ts.tv_sec as u128) * 1_000_000_000u128 + (ts.tv_nsec.max(0) as u128)
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant(u128);

impl Instant {
    pub fn now() -> Self {
        Self(clock_ns(pal::CLOCK_MONOTONIC))
    }

    pub fn checked_duration_since(&self, earlier: Instant) -> Option<Duration> {
        let diff = self.0.checked_sub(earlier.0)?;
        Some(Duration::new((diff / 1_000_000_000) as u64, (diff % 1_000_000_000) as u32))
    }

    pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
        self.checked_duration_since(earlier).unwrap_or(Duration::ZERO)
    }

    pub fn duration_since(&self, earlier: Instant) -> Duration {
        self.saturating_duration_since(earlier)
    }

    pub fn elapsed(&self) -> Duration {
        Self::now().saturating_duration_since(*self)
    }
}

impl Add<Duration> for Instant {
    type Output = Instant;
    fn add(self, rhs: Duration) -> Instant {
        Instant(self.0.saturating_add(rhs.as_nanos()))
    }
}

impl AddAssign<Duration> for Instant {
    fn add_assign(&mut self, rhs: Duration) {
        *self = *self + rhs;
    }
}

impl Sub<Instant> for Instant {
    type Output = Duration;
    fn sub(self, other: Instant) -> Duration {
        self.duration_since(other)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SystemTime(u128);

pub const UNIX_EPOCH: SystemTime = SystemTime(0);

#[derive(Clone, Debug)]
pub struct SystemTimeError(Duration);

impl SystemTimeError {
    pub fn duration(&self) -> Duration {
        self.0
    }
}

impl SystemTime {
    pub fn now() -> Self {
        Self(clock_ns(pal::CLOCK_REALTIME))
    }

    pub fn duration_since(&self, earlier: SystemTime) -> Result<Duration, SystemTimeError> {
        if self.0 >= earlier.0 {
            let diff = self.0 - earlier.0;
            Ok(Duration::new((diff / 1_000_000_000) as u64, (diff % 1_000_000_000) as u32))
        } else {
            let diff = earlier.0 - self.0;
            Err(SystemTimeError(Duration::new((diff / 1_000_000_000) as u64, (diff % 1_000_000_000) as u32)))
        }
    }
}
