//! What a read of the store's medium takes from the driver (307-STO-0042, 310-STO-0056). The sectors held answer a read
//! inside them. A read that runs past them keeps those it needs, moved to the front, and reads on from where they end,
//! so a pass, whose record may start inside a window it read already, asks the driver for each sector once. A read
//! where they end, or with none held (a pass or a scrub step starting), reads ahead from its own first sector; any
//! other takes only what it asks, so the nodes a mount reads here and there to size its trees do not each take 64 KiB.

/// How a read of `count` sectors is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// From the sectors held.
    Held,
    /// The `kept` sectors held from its first move to the front, and `take` sectors read at `from`, where they ended,
    /// follow them: it is then answered from those held.
    Onward { kept: usize, from: u64, take: usize },
    /// From `take` sectors read at its own first sector: as many as the driver gives, or (out of sequence) its own.
    Fresh { take: usize },
    /// As asked, nothing held: the medium ends before a read ahead would hold it.
    Direct,
}

/// The plan for `count` sectors at `lba`, with `held` sectors held from `at`, on a medium of `sectors`, the driver giving
/// at most `most` sectors a call into a buffer of `room` sectors.
pub fn plan(lba: u64, count: usize, at: u64, held: usize, sectors: u64, most: usize, room: usize) -> Plan {
    let end = at + held as u64;
    if lba >= at && lba + count as u64 <= end { return Plan::Held; }
    if lba >= at && lba < end {
        let kept = (end - lba) as usize;
        let take = sectors.saturating_sub(end).min(most as u64).min(room.saturating_sub(kept) as u64) as usize;
        if take >= count - kept { return Plan::Onward { kept, from: end, take }; }
    }
    let ahead = sectors.saturating_sub(lba).min(most.min(room) as u64) as usize;
    if ahead < count { return Plan::Direct; }
    Plan::Fresh { take: if held == 0 || lba == end { ahead } else { count } }
}
