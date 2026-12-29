// The updater reaches this check only after init has confirmed the trial.
use super::{plan, slots::Record};

pub fn confirmed_pair(records: [Option<Record>; 2], running: u8) -> bool {
    matches!(running, b'A' | b'B') && plan::newest(records).is_some_and(|(_, active)| {
        active.confirmed && active.slot == running && active.fallback == plan::other(running) && active.tries == 0
    })
}
