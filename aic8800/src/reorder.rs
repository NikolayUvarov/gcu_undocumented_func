//! The order of an access point's frames within a Block Ack session (205-DRV-0198). The chip hands frames up as they were heard, so
//! one that was sent again comes after its followers: those wait here, by priority (TID), until it comes or GAP_NS is over. No
//! message tells of a session's begin or end: the chip marks each frame that needs its order kept, and the first one opens the window.

/// Sequence numbers (12 bits) in a window, at most how long a missing one is waited for, and the records held for all priorities.
pub const WINDOW: u16 = 64;
pub const GAP_NS: u64 = 50_000_000;
pub const SLOTS: usize = 64;
/// The longest record held: an MPDU of 3895 bytes, the most the station announces, and its RX header.
pub const SLOT: usize = 4096;
pub const BYTES: usize = SLOTS * SLOT;
const TIDS: usize = 8;
const NONE: u8 = 0xFF;

#[derive(Clone, Copy)]
struct Tid {
    open: bool,
    /// The number awaited; of the 64 before it, those that came (bit 0: the last one).
    expected: u16,
    seen: u64,
    /// When the wait for the present gap began.
    since: u64,
    held: usize,
    /// The slot of each number held, by its low six bits.
    slots: [u8; WINDOW as usize],
}

/// What went by, for the log: frames that waited, came after their turn, came twice, and numbers given up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts { pub waited: u32, pub late: u32, pub twice: u32, pub missing: u32 }

pub struct Reorder<'b> { store: &'b mut [u8], lengths: [u16; SLOTS], used: u64, tids: [Tid; TIDS], bytes: usize, pub counts: Counts }

impl<'b> Reorder<'b> {
    /// `store`: BYTES for the records held.
    pub fn new(store: &'b mut [u8]) -> Self {
        Self { store, lengths: [0; SLOTS], used: 0, tids: [Tid { open: false, expected: 0, seen: 0, since: 0, held: 0, slots: [NONE; WINDOW as usize] }; TIDS], bytes: 0, counts: Counts::default() }
    }

    /// The bytes of the records held.
    pub fn bytes(&self) -> usize { self.bytes }

    /// The association is over, or another begins: what is held goes, and every window closes.
    pub fn clear(&mut self) {
        (self.used, self.bytes) = (0, 0);
        for t in &mut self.tids { (t.open, t.held, t.slots) = (false, 0, [NONE; WINDOW as usize]); }
    }

    /// A record marked for its order: up it goes with those that waited for it, or it waits itself.
    pub fn take(&mut self, record: &[u8], tid: u8, number: u16, now: u64, up: &mut dyn FnMut(&[u8])) {
        let k = tid as usize % TIDS;
        let number = number & 0xFFF;
        if !self.tids[k].open { (self.tids[k].open, self.tids[k].expected, self.tids[k].seen) = (true, number, 0); }
        let ahead = distance(self.tids[k].expected, number);
        if ahead >= 0x800 {
            // Its turn is over: it goes up unless it is known to have come. Further back than that nothing is known.
            let back = 0x1000 - ahead;
            if back <= 64 {
                let bit = 1u64 << (back - 1);
                if self.tids[k].seen & bit != 0 { self.counts.twice = self.counts.twice.saturating_add(1); return; }
                self.tids[k].seen |= bit;
            }
            self.counts.late = self.counts.late.saturating_add(1);
            return up(record);
        }
        if ahead < WINDOW && self.tids[k].slots[(number % WINDOW) as usize] != NONE { self.counts.twice = self.counts.twice.saturating_add(1); return; }
        // Past the window: what it leaves behind is given up.
        if ahead >= WINDOW { self.advance(k, number.wrapping_sub(WINDOW - 1) & 0xFFF, up); self.tids[k].since = now; }
        let free = (!self.used).trailing_zeros() as usize;
        if self.tids[k].expected != number && free < SLOTS && record.len() <= SLOT {
            self.store[free * SLOT..free * SLOT + record.len()].copy_from_slice(record);
            self.lengths[free] = record.len() as u16;
            self.used |= 1 << free;
            self.bytes += record.len();
            self.counts.waited = self.counts.waited.saturating_add(1);
            let t = &mut self.tids[k];
            t.slots[(number % WINDOW) as usize] = free as u8;
            if t.held == 0 { t.since = now; }
            t.held += 1;
            return self.run(k, now, up);
        }
        // Its turn, or no room to hold it: what is missing before it is given up then.
        self.advance(k, number, up);
        self.tids[k].step(true);
        up(record);
        self.run(k, now, up);
    }

    /// A record of a priority whose session is over: what was held goes up first.
    pub fn close(&mut self, tid: u8, up: &mut dyn FnMut(&[u8])) {
        let k = tid as usize % TIDS;
        while self.tids[k].held > 0 { self.first(k, up); }
        self.tids[k].open = false;
    }

    /// Gaps waited for long enough are given up, and what waited behind them goes up.
    pub fn due(&mut self, now: u64, up: &mut dyn FnMut(&[u8])) {
        for k in 0..TIDS {
            if self.tids[k].held == 0 || now.saturating_sub(self.tids[k].since) < GAP_NS { continue; }
            while self.tids[k].slots[(self.tids[k].expected % WINDOW) as usize] == NONE { self.first(k, up); }
            self.run(k, now, up);
        }
    }

    /// How long until `due` has something to do, in ns.
    pub fn left(&self, now: u64) -> Option<u64> { self.tids.iter().filter(|t| t.held > 0).map(|t| GAP_NS.saturating_sub(now.saturating_sub(t.since))).min() }

    // The records from the awaited number on that are there; a gap after them is a new one.
    fn run(&mut self, k: usize, now: u64, up: &mut dyn FnMut(&[u8])) {
        while self.tids[k].slots[(self.tids[k].expected % WINDOW) as usize] != NONE { self.first(k, up); self.tids[k].since = now; }
    }

    // Up to number `to`, what is held going up and the rest given up.
    fn advance(&mut self, k: usize, to: u16, up: &mut dyn FnMut(&[u8])) { while self.tids[k].expected != to { self.first(k, up); } }

    // Past the awaited number: its record up if it is held.
    fn first(&mut self, k: usize, up: &mut dyn FnMut(&[u8])) {
        let t = &mut self.tids[k];
        let slot = core::mem::replace(&mut t.slots[(t.expected % WINDOW) as usize], NONE);
        t.step(slot != NONE);
        if slot == NONE { self.counts.missing = self.counts.missing.saturating_add(1); return; }
        t.held -= 1;
        let (at, length) = (slot as usize * SLOT, self.lengths[slot as usize] as usize);
        self.used &= !(1 << slot);
        self.bytes -= length;
        up(&self.store[at..at + length]);
    }
}

impl Tid {
    fn step(&mut self, came: bool) { (self.expected, self.seen) = (self.expected.wrapping_add(1) & 0xFFF, self.seen << 1 | came as u64); }
}

// How far `number` is ahead of `from`, modulo 4096: 2048 and more is behind.
fn distance(from: u16, number: u16) -> u16 { number.wrapping_sub(from) & 0xFFF }

#[cfg(test)]
mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    struct Bench { r: Reorder<'static>, up: Vec<u16>, now: u64 }
    impl Bench {
        fn new() -> Self { Self { r: Reorder::new(Box::leak(vec![0; BYTES].into_boxed_slice())), up: Vec::new(), now: 1 } }
        fn take(&mut self, number: u16) { self.take_of(0, number, 100) }
        fn take_of(&mut self, tid: u8, number: u16, length: usize) {
            let mut record = vec![0u8; length];
            record[..2].copy_from_slice(&number.to_le_bytes());
            let up = &mut self.up;
            self.r.take(&record, tid, number, self.now, &mut |r| up.push(u16::from_le_bytes([r[0], r[1]])));
        }
        fn due(&mut self) { let up = &mut self.up; self.r.due(self.now, &mut |r| up.push(u16::from_le_bytes([r[0], r[1]]))); }
        fn up(&mut self) -> Vec<u16> { core::mem::take(&mut self.up) }
    }

    #[test]
    fn frames_in_order_pass_and_one_sent_again_is_waited_for() {
        let mut b = Bench::new();
        for n in [4094, 4095, 0, 1] { b.take(n); }
        assert_eq!((b.up(), b.r.counts, b.r.left(b.now)), (vec![4094, 4095, 0, 1], Counts::default(), None));
        for n in [3, 5, 4] { b.take(n); }
        assert_eq!((b.up(), b.r.bytes()), (vec![], 300));
        b.take(2);
        assert_eq!((b.up(), b.r.bytes(), b.r.left(b.now)), (vec![2, 3, 4, 5], 0, None));
        assert_eq!(b.r.counts, Counts { waited: 3, ..Counts::default() });
        // Twice: one held, one that went up, one far back whose fate is no longer known.
        for n in [8, 8, 5, 4094] { b.take(n); }
        assert_eq!((b.up(), b.r.counts.twice), (vec![], 3));
        for n in 6..200 { b.take(n); }
        assert_eq!(b.up(), (6..200).collect::<Vec<_>>());
        b.take(100);
        assert_eq!((b.up(), b.r.counts.late), (vec![100], 1));
    }

    #[test]
    fn a_gap_is_waited_for_so_long_and_a_late_frame_still_goes_up_once() {
        let mut b = Bench::new();
        for n in [10, 12, 13, 16] { b.take(n); }
        assert_eq!((b.up(), b.r.left(b.now)), (vec![10], Some(GAP_NS)));
        b.now += GAP_NS - 1;
        b.due();
        assert_eq!((b.up(), b.r.left(b.now)), (vec![], Some(1)));
        b.now += 1;
        b.due();
        assert_eq!((b.up(), b.r.counts.missing, b.r.left(b.now)), (vec![12, 13], 1, Some(GAP_NS)), "the next gap has its own wait");
        for n in [11, 11, 14] { b.take(n); }
        assert_eq!((b.up(), b.r.counts), (vec![11, 14], Counts { waited: 3, late: 1, twice: 1, missing: 1 }));
        b.now += GAP_NS;
        b.due();
        assert_eq!((b.up(), b.r.bytes()), (vec![16], 0));
        b.now += 10 * GAP_NS;
        b.due();
        assert_eq!(b.up(), vec![]);
    }

    #[test]
    fn a_number_past_the_window_moves_it_and_leaves_the_oldest_gaps() {
        let mut b = Bench::new();
        for n in [0, 2, 3, 40] { b.take(n); }
        assert_eq!(b.up(), vec![0]);
        b.take(65);
        assert_eq!((b.up(), b.r.counts.missing), (vec![2, 3], 1), "65 needs a window from 2 on");
        b.take(2000);
        assert_eq!((b.up(), b.r.bytes()), (vec![40, 65], 100));
        // Another priority has its own window; the chip's word that the session is over sends up what waits.
        b.take_of(5, 7, 100);
        b.take_of(5, 9, 100);
        assert_eq!(b.up(), vec![7]);
        let up = &mut b.up;
        b.r.close(5, &mut |r| up.push(u16::from_le_bytes([r[0], r[1]])));
        assert_eq!((b.up(), b.r.bytes()), (vec![9], 100));
        b.take_of(5, 1, 100);
        assert_eq!(b.up(), vec![1], "a new session begins where its first frame says");
        b.r.clear();
        b.take(3);
        assert_eq!((b.up(), b.r.bytes()), (vec![3], 0));
    }

    #[test]
    fn a_record_that_cannot_be_held_gives_up_what_is_before_it() {
        let mut b = Bench::new();
        for n in [0, 2, 4] { b.take(n); }
        b.take_of(0, 5, SLOT + 1);
        assert_eq!((b.up(), b.r.bytes()), (vec![0, 2, 4, 5], 0));
        // Two priorities fill the slots; the next one of either has no room.
        b.take_of(1, 100, 60);
        for n in 0..63 { b.take_of(1, 102 + n, 60); }
        b.take(7);
        assert_eq!((b.up(), b.r.used), (vec![100], u64::MAX));
        b.take(8 + 1);
        assert_eq!(b.up(), vec![7, 9]);
    }

    #[test]
    fn each_frame_of_a_lossy_air_goes_up_once_and_only_those_that_came_late_out_of_order() {
        let mut b = Bench::new();
        let mut seed = 0x2545_F491u32;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
        // Each number is heard after up to 40 others at random, some twice, some never.
        let mut heard: Vec<(u32, u32)> = Vec::new();
        let (mut lost, total) = (0usize, 20_000u32);
        for n in 0..total {
            match next() % 100 { 0 => { lost += 1; continue; } 1..=4 => heard.push((n + next() % 40, n)), _ => {} }
            heard.push((n + if next() % 10 == 0 { next() % 40 } else { 0 }, n));
        }
        heard.sort();
        heard[0].1 = 0;
        for &(_, n) in &heard { b.now += 20_000; b.take((n % 4096) as u16); b.due(); }
        b.now += 100 * GAP_NS;
        for _ in 0..WINDOW { b.due(); b.now += GAP_NS; }
        let up = b.up();
        let distinct = { let mut d: Vec<u32> = heard.iter().map(|h| h.1).collect(); d.sort(); d.dedup(); d.len() };
        assert_eq!(up.len(), distinct, "{lost} lost, {:?}", b.r.counts);
        let back = up.windows(2).filter(|w| distance(w[0], w[1]) >= 0x800).count() as u32;
        assert!(back <= b.r.counts.late, "{back} steps back, {:?}", b.r.counts);
        assert!(b.r.counts.waited > 1000 && b.r.counts.twice > 100);
    }

    #[test]
    fn numbers_as_an_ill_minded_sender_gives_them_lose_no_record_and_hold_no_more_than_the_store() {
        let mut b = Bench::new();
        let mut seed = 0x1357_9BDFu32;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
        let (mut taken, mut up, mut number) = (0usize, 0usize, 0u16);
        for _ in 0..300_000 {
            // Near the last one, across half of all numbers, or anywhere.
            number = match next() % 8 { 0 => next() as u16, 1 => number.wrapping_add(2048), 2 => number.wrapping_sub(next() as u16 % 70), _ => number.wrapping_add(next() as u16 % 5) };
            let length = if next() % 64 == 0 { SLOT + 1 } else { 60 + next() as usize % (SLOT - 59) };
            b.take_of(next() as u8, number, length);
            taken += 1;
            if next() % 50 == 0 { let up = &mut b.up; b.r.close(next() as u8, &mut |r| up.push(u16::from_le_bytes([r[0], r[1]]))); }
            b.now += next() as u64 % 4_000_000;
            b.due();
            up += b.up().len();
            assert!(b.r.bytes() <= BYTES && b.r.left(b.now).is_none_or(|ns| ns <= GAP_NS));
            assert_eq!(b.r.used.count_ones() as usize, b.r.tids.iter().map(|t| t.held).sum::<usize>());
            assert_eq!(taken, up + b.r.used.count_ones() as usize + b.r.counts.twice as usize);
        }
        for tid in 0..TIDS as u8 { let up = &mut b.up; b.r.close(tid, &mut |r| up.push(u16::from_le_bytes([r[0], r[1]]))); }
        assert_eq!((b.r.bytes(), b.r.used, taken), (0, 0, up + b.up().len() + b.r.counts.twice as usize));
    }
}
