//! JR510 role policy for 100005-KRN-0406. Exercised on the host until the two drivers can acknowledge stop.

const STEADY_MS: u64 = 200;
const MAX_GAP_MS: u64 = 50;
const STOP_MS: u64 = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role { Idle, Gadget, Host }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Supply { Absent, External, Sourcing, Fault }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sample {
    pub grounded: bool,
    pub supply: Supply,
}

// None means either read failed. Sourced VBUS is never evidence of a PC.
fn requested(owner: Role, sample: Option<Sample>) -> Option<Role> {
    let sample = sample?;
    match (sample.grounded, sample.supply) {
        (false, Supply::External) => Some(Role::Gadget),
        (false, Supply::Absent) => Some(Role::Idle),
        (true, Supply::Absent) if owner != Role::Host => Some(Role::Host),
        (true, Supply::Sourcing) if owner == Role::Host => Some(Role::Host),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action { Hold, CutPower, Stop(Role), End(Role), Reset, Start(Role), Quarantine }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase { Observe, Cutting, Stopping(u64), Ending, Resetting, Starting(Role), Blocked }

pub struct Policy {
    owner: Role,
    pending: Option<(Role, u64, u64)>,
    phase: Phase,
}

impl Policy {
    pub fn boot(owner: Role) -> Self {
        Self { owner, pending: None, phase: Phase::Observe }
    }

    // A phase is left only by its matching completion. No planned role survives a stop.
    pub fn sample(&mut self, now: u64, sample: Option<Sample>) -> Action {
        if let Phase::Stopping(since) = self.phase {
            if !now.checked_sub(since).is_some_and(|dt| dt < STOP_MS) {
                self.phase = Phase::Ending;
                return Action::End(self.owner);
            }
        }
        if self.phase != Phase::Observe { return Action::Hold; }
        let target = requested(self.owner, sample);
        if self.owner == Role::Host && target != Some(Role::Host)
            || self.owner != Role::Host && matches!(sample, Some(Sample { supply: Supply::Sourcing | Supply::Fault, .. })) {
            self.pending = None;
            self.phase = Phase::Cutting;
            return Action::CutPower;
        }
        let Some(role) = target.filter(|r| *r != self.owner) else {
            self.pending = None;
            return Action::Hold;
        };
        let since = match self.pending {
            Some((other, since, last)) if other == role && matches!(now.checked_sub(last), Some(0..=MAX_GAP_MS)) => since,
            _ => now,
        };
        if now - since < STEADY_MS {
            self.pending = Some((role, since, now));
            return Action::Hold;
        }
        self.pending = None;
        if self.owner != Role::Idle { return self.stop(now); }
        self.phase = Phase::Starting(role);
        Action::Start(role)
    }

    // An exit outside the requested sequence can also leave VBUS on.
    pub fn lost(&mut self, role: Role) -> Action {
        if self.owner == Role::Idle || role != self.owner || self.phase != Phase::Observe { return Action::Hold; }
        self.pending = None;
        if role == Role::Host {
            self.phase = Phase::Cutting;
            return Action::CutPower;
        }
        self.phase = Phase::Resetting;
        Action::Reset
    }

    fn stop(&mut self, now: u64) -> Action {
        self.phase = Phase::Stopping(now);
        Action::Stop(self.owner)
    }

    fn block(&mut self) -> Action {
        self.phase = Phase::Blocked;
        Action::Quarantine
    }

    pub fn power_cut(&mut self, now: u64, verified: bool) -> Action {
        if self.phase != Phase::Cutting { return Action::Hold; }
        if !verified { return self.block(); }
        if self.owner != Role::Idle { return self.stop(now); }
        self.phase = Phase::Observe;
        Action::Hold
    }

    // The caller must have observed the outgoing process exit before Reset.
    pub fn exited(&mut self, role: Role, gone: bool) -> Action {
        if self.owner != role || !matches!(self.phase, Phase::Stopping(_) | Phase::Ending) { return Action::Hold; }
        if !gone { return self.block(); }
        self.phase = Phase::Resetting;
        Action::Reset
    }

    pub fn reset(&mut self, ok: bool) -> Action {
        if self.phase != Phase::Resetting { return Action::Hold; }
        if !ok { return self.block(); }
        self.owner = Role::Idle;
        self.phase = Phase::Observe;
        Action::Hold
    }

    // Start is synchronous. Recheck ID and supply before boost, verify the resulting supply before returning.
    pub fn started(&mut self, role: Role, ok: bool, sample: Option<Sample>) -> Action {
        if self.phase != Phase::Starting(role) { return Action::Hold; }
        self.owner = role;
        if !ok || requested(role, sample) != Some(role) {
            if role != Role::Host { return self.block(); }
            self.phase = Phase::Cutting;
            return Action::CutPower;
        }
        self.phase = Phase::Observe;
        Action::Hold
    }
}
