// POCO low-charge decision for the supervisor (100005-MOB-0099). No PMIC access or shutdown authority.
use super::reading::{Reading, POLL_MS};

const CRITICAL: u8 = 3;
const GRACE_MS: u64 = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Battery,
    External,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Unknown,
    Clear,
    Low,
    VeryLow,
    Countdown(u64),
    WaitingForSample,
    WaitingForWrites,
    RequestShutdown,
}

#[derive(Default)]
pub struct LowCharge {
    last: Option<Reading>,
    last_clock: Option<u64>,
    low_seen: bool,
    deadline: Option<u64>,
    requested: bool,
}

impl LowCharge {
    fn cancel(&mut self, state: State) -> State {
        self.low_seen = false;
        self.deadline = None;
        state
    }

    // The supervisor must sample the source now, including on cable changes and just before a request.
    pub fn observe(&mut self, now: u64, reading: Option<Reading>, source: Source, writes_excluded: bool) -> State {
        if self.requested {
            return State::Clear;
        }
        if self.last_clock.is_some_and(|last| now < last) {
            return self.cancel(State::Unknown);
        }
        self.last_clock = Some(now);
        if source != Source::Battery {
            return self.cancel(if source == Source::External { State::Clear } else { State::Unknown });
        }
        let Some(sample) = reading.filter(|s| s.percent <= 100).and_then(|s| s.fresh(now)) else {
            return self.cancel(State::Unknown);
        };
        let new = self.last != Some(sample);
        if let Some(old) = self.last {
            if new && sample.sampled_ms.saturating_sub(old.sampled_ms) < POLL_MS {
                return self.cancel(State::Unknown);
            }
            if old.fresh(sample.sampled_ms).is_none() {
                self.cancel(State::Unknown);
            }
        }
        self.last = Some(sample);
        if sample.percent > CRITICAL {
            return self.cancel(match sample.percent {
                4..=5 => State::VeryLow,
                6..=10 => State::Low,
                _ => State::Clear,
            });
        }
        if new {
            if self.low_seen {
                if self.deadline.is_none() {
                    let Some(until) = now.checked_add(GRACE_MS) else { return self.cancel(State::Unknown) };
                    self.deadline = Some(until);
                }
            } else {
                self.low_seen = true;
            }
        }
        let Some(deadline) = self.deadline else { return State::VeryLow };
        if now < deadline {
            return State::Countdown(deadline - now);
        }
        if sample.sampled_ms < deadline || !new {
            return State::WaitingForSample;
        }
        // Only the owner can exclude new update writes through commit. A stale idle snapshot is insufficient.
        if !writes_excluded {
            return State::WaitingForWrites;
        }
        self.requested = true;
        State::RequestShutdown
    }
}
