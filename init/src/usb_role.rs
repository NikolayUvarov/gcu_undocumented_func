//! JR510 role policy for 100005-KRN-0406. Exercised on the host until the two drivers can acknowledge stop.

const STEADY_MS: u64 = 200;
const MAX_GAP_MS: u64 = 50;
const STOP_MS: u64 = 200;
const EXIT_MS: u64 = 500;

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
pub enum Cut { HostLost, IdReleased, SupplyFault, ReadFailed, ExternalPower, BoostLost, UnexpectedSource, StartFailed, Recovery }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault { PowerOff, StartFailed, ExitFailed, ExitTimeout, ResetFailed }

// The supervisor logs the action and reason before requesting hardware or process changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action { Hold, CutPower(Cut), Stop(Role), End(Role), Reset, Start(Role), Quarantine(Fault) }

fn cause(sample: Option<Sample>) -> Cut {
    match sample {
        None => Cut::ReadFailed,
        Some(Sample { supply: Supply::Fault, .. }) => Cut::SupplyFault,
        Some(Sample { grounded: false, .. }) => Cut::IdReleased,
        Some(Sample { supply: Supply::External, .. }) => Cut::ExternalPower,
        Some(Sample { supply: Supply::Sourcing, .. }) => Cut::UnexpectedSource,
        _ => Cut::BoostLost,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase { Observe, Cutting(Option<Fault>), Stopping(u64), Ending(u64), Resetting, Starting(Role), Blocked }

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
                self.phase = Phase::Ending(now);
                return Action::End(self.owner);
            }
        }
        if let Phase::Ending(since) = self.phase {
            if !now.checked_sub(since).is_some_and(|dt| dt < EXIT_MS) {
                return self.block(Fault::ExitTimeout);
            }
        }
        if self.phase != Phase::Observe { return Action::Hold; }
        let target = requested(self.owner, sample);
        if self.owner == Role::Host && target != Some(Role::Host)
            || self.owner != Role::Host && matches!(sample, Some(Sample { supply: Supply::Sourcing | Supply::Fault, .. })) {
            self.pending = None;
            self.phase = Phase::Cutting(None);
            return Action::CutPower(cause(sample));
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
            self.phase = Phase::Cutting(None);
            return Action::CutPower(Cut::HostLost);
        }
        self.phase = Phase::Resetting;
        Action::Reset
    }

    fn stop(&mut self, now: u64) -> Action {
        self.phase = Phase::Stopping(now);
        Action::Stop(self.owner)
    }

    fn block(&mut self, reason: Fault) -> Action {
        self.phase = Phase::Blocked;
        Action::Quarantine(reason)
    }

    // One explicit operator request buys one bounded retry. No automatic release of DMA or role selection.
    pub fn retry(&mut self) -> Action {
        if self.phase != Phase::Blocked { return Action::Hold; }
        self.pending = None;
        self.phase = Phase::Cutting(None);
        Action::CutPower(Cut::Recovery)
    }

    pub fn power_cut(&mut self, now: u64, verified: bool) -> Action {
        let Phase::Cutting(fault) = self.phase else { return Action::Hold; };
        if !verified { return self.block(Fault::PowerOff); }
        if let Some(reason) = fault { return self.block(reason); }
        if self.owner != Role::Idle { return self.stop(now); }
        self.phase = Phase::Observe;
        Action::Hold
    }

    // The caller must have observed the outgoing process exit before Reset.
    pub fn exited(&mut self, role: Role, gone: bool) -> Action {
        if self.owner != role || !matches!(self.phase, Phase::Stopping(_) | Phase::Ending(_)) { return Action::Hold; }
        if !gone { return self.block(Fault::ExitFailed); }
        self.phase = Phase::Resetting;
        Action::Reset
    }

    pub fn reset(&mut self, ok: bool) -> Action {
        if self.phase != Phase::Resetting { return Action::Hold; }
        if !ok { return self.block(Fault::ResetFailed); }
        self.owner = Role::Idle;
        self.phase = Phase::Observe;
        Action::Hold
    }

    // Start is synchronous. Recheck ID and supply before boost, verify the resulting supply before returning.
    pub fn started(&mut self, now: u64, role: Role, ok: bool, sample: Option<Sample>) -> Action {
        if self.phase != Phase::Starting(role) { return Action::Hold; }
        self.owner = role;
        if !ok || requested(role, sample) != Some(role) {
            if role == Role::Gadget && !matches!(sample, Some(Sample { supply: Supply::Sourcing | Supply::Fault, .. })) {
                return if ok { self.stop(now) } else { self.block(Fault::StartFailed) };
            }
            self.phase = Phase::Cutting((!ok).then_some(Fault::StartFailed));
            return Action::CutPower(if ok { cause(sample) } else { Cut::StartFailed });
        }
        self.phase = Phase::Observe;
        Action::Hold
    }
}

// Inputs from the board services, never raw register access by the role policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Port {
    pub id_low_before: bool,
    pub id_low_after: bool,
    pub pmic_cable: bool,
    pub part: [u8; 2],
    pub control: u8,
    pub timer: u8,
    pub status: u8,
    pub fault: u8,
    pub vbus: u8,
}

impl Port {
    // Only a complete, single transaction group bracketed by identical ID samples is usable.
    pub fn sample(self) -> Option<Sample> {
        if self.id_low_before != self.id_low_after || self.part != [2, 0xa2] { return None; }
        let boost = self.control & 0x20 != 0;
        let good = self.vbus & 0x80 != 0;
        let cable = self.pmic_cable;
        let supply = if self.fault != 0 || self.status & 3 != 0 {
            Supply::Fault
        } else if boost || self.status >> 5 == 7 {
            // A sourced bus can itself set VBUS_GD. Never infer an incoming cable from that bit alone.
            if boost && self.status == 0xe0 && !cable && self.timer & 0x30 == 0 {
                Supply::Sourcing
            } else {
                Supply::Fault
            }
        } else if cable && good && self.status & 4 != 0 && matches!(self.status >> 5, 1 | 2) {
            Supply::External
        } else if !cable && !good && self.status == 0 && self.timer & 0x30 == 0 {
            Supply::Absent
        } else {
            return None;
        };
        Some(Sample { grounded: self.id_low_before, supply })
    }
}
