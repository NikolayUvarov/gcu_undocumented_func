// The updater reaches this check only after init has confirmed the trial.
use super::{plan, slots::Record};

// Boot 207 retained these two versions before the paired A155 trial.
pub const PRIOR: [(u32, u64); 2] = [(130, 152), (131, 154)];
pub const FALLBACK: u64 = PRIOR[1].1;

pub fn expected_trial(slot: u8, version: u64) -> bool {
    slot == b'A' && version == 155
}

pub fn confirmed_pair(records: [Option<Record>; 2], running: u8) -> bool {
    matches!(running, b'A' | b'B') && plan::newest(records).is_some_and(|(_, active)| {
        active.confirmed && active.slot == running && active.fallback == plan::other(running) && active.tries == 0
    })
}
