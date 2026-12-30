// The updater reaches this check only after init has confirmed the trial.
use super::{plan, slots::Record};

// A failed delivery left A152 running. Only the paired B154 trial can trim after readback.
pub fn expected_trial(slot: u8, version: u64) -> bool {
    slot == b'B' && version == 154
}

pub fn confirmed_pair(records: [Option<Record>; 2], running: u8) -> bool {
    matches!(running, b'A' | b'B') && plan::newest(records).is_some_and(|(_, active)| {
        active.confirmed && active.slot == running && active.fallback == plan::other(running) && active.tries == 0
    })
}
