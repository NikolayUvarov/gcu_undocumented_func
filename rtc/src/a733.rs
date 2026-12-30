// Seed the volatile UTC clock once from the optional HYM8563. Never undo an operator's or timed's set.
use crate::{hym8563, memory};

pub struct Seed {
    pub clock: memory::Memory,
    next: u64,
    finished: bool,
    logged: u8,
}

impl Seed {
    pub const fn new() -> Self {
        Self { clock: memory::Memory::new(), next: 0, finished: false, logged: 0 }
    }

    // The RTC starts before the optional I2C service. No polling task and no waiting for its start.
    pub fn due(&self, now: u64) -> bool {
        !self.finished && now >= self.next && self.clock.read(now).is_none()
    }

    pub fn failed(&mut self, now: u64, absent: bool) -> bool {
        self.next = now.saturating_add(if absent { 1_000_000_000 } else { 30_000_000_000 });
        // A late peer must not hide the first failure of the actual read.
        let class = if absent { 1 } else { 2 };
        let first = self.logged & class == 0;
        self.logged |= class;
        first
    }

    pub fn set(&mut self, days: u32, seconds: u32, now: u64) -> bool {
        if !self.clock.set(days, seconds, now) { return false; }
        self.finished = true;
        true
    }

    pub fn sample<B: hym8563::Bus>(&mut self, bus: &mut B, now: impl FnOnce() -> u64)
        -> Result<(u32, u32), hym8563::Error<B::Error>>
    {
        let (days, seconds) = hym8563::read(bus)?;
        if self.finished || !self.set(days, seconds, now()) { return Err(hym8563::Error::Range); }
        Ok((days, seconds))
    }
}
