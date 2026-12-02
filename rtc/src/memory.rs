// A clock held in memory, for a machine whose RTC init does not lend (100004-MOB-0016): none until it is set, then the
// time set counted on by the monotonic clock; lost when rtc or the machine restarts. Shared with tests/sunxi_rtc_host.rs.

/// The last day rtc.wit takes, 2099-12-31.
const LAST_DAY: u64 = 36_524;

pub struct Memory { set: Option<(u64, u64)> } // seconds since 2000-01-01 when set, and the monotonic clock's ns then

impl Memory {
    pub const fn new() -> Memory { Memory { set: None } }
    /// Takes `seconds` since midnight of day `days` since 2000-01-01 as the time at `now_ns`; false out of range.
    pub fn set(&mut self, days: u32, seconds: u32, now_ns: u64) -> bool {
        if seconds >= 86_400 || days as u64 > LAST_DAY { return false; }
        self.set = Some((days as u64 * 86_400 + seconds as u64, now_ns));
        true
    }
    /// The day and its second at `now_ns`; none before a set, or past 2099.
    pub fn read(&self, now_ns: u64) -> Option<(u32, u32)> {
        let (at, ns) = self.set?;
        let now = at + now_ns.saturating_sub(ns) / 1_000_000_000;
        (now / 86_400 <= LAST_DAY).then_some(((now / 86_400) as u32, (now % 86_400) as u32))
    }
}
