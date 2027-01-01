// One fair driver-wait budget per client-service turn (550-NET-0032).
pub const TURN_MS: u32 = 250;
pub const CARD_MS: u32 = 2000;
pub const WINDOW_MS: u64 = 5000;
pub const LOOK_MS: u64 = 1000;
// With less than this left of a card's time no call to it is begun: a driver answers in some ms, and what it did not answer in time is a frame lost.
pub const CALL_MS: u32 = 20;
const BUCKET_MS: u64 = 500;
const BUCKETS: usize = (WINDOW_MS / BUCKET_MS) as usize + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit { pub index: usize, pub started_ms: u64, pub remaining_ms: u32 }

#[derive(Clone, Copy)]
struct Bucket { tag: u64, spent_ms: u32 }

#[derive(Clone, Copy)]
struct Account { buckets: [Bucket; BUCKETS] }
impl Account {
    const fn new() -> Self { Self { buckets: [Bucket { tag: 0, spent_ms: 0 }; BUCKETS] } }

    // Keep the entire completion bucket until even its latest instant is at least five seconds old.
    fn remaining(&mut self, now_ms: u64) -> u32 {
        let tag = now_ms / BUCKET_MS;
        let mut spent = 0u64;
        for bucket in &mut self.buckets {
            if tag.saturating_sub(bucket.tag) >= BUCKETS as u64 { bucket.spent_ms = 0; }
            spent += bucket.spent_ms as u64;
        }
        (CARD_MS as u64).saturating_sub(spent) as u32
    }

    fn charge(&mut self, started_ms: u64, now_ms: u64) -> u32 {
        let tag = now_ms / BUCKET_MS;
        let bucket = &mut self.buckets[tag as usize % BUCKETS];
        if bucket.tag != tag { *bucket = Bucket { tag, spent_ms: 0 }; }
        let elapsed = now_ms.saturating_sub(started_ms).min(u32::MAX as u64) as u32;
        bucket.spent_ms = bucket.spent_ms.saturating_add(elapsed);
        elapsed
    }
}

// Whether an absent card is asked now: at once the first time (`tried_ms` None), then every LOOK_MS (000-NET-0138).
pub fn look(tried_ms: Option<u64>, now_ms: u64) -> bool { tried_ms.is_none_or(|tried| now_ms.saturating_sub(tried) >= LOOK_MS) }

pub struct Turn<const CARDS: usize> {
    next: usize, left: usize, end_ms: u64, active: Option<Visit>, accounts: [Account; CARDS],
    last_ms: u64, clock_failed: bool,
    /// Visits each card was passed over for, its CARD_MS in WINDOW_MS spent (801-NET-0093).
    pub passed: [u64; CARDS],
    pub charged_ms: [u64; CARDS],
}
impl<const CARDS: usize> Turn<CARDS> {
    pub const fn new() -> Self {
        Self { next: 0, left: 0, end_ms: 0, active: None, accounts: [Account::new(); CARDS], last_ms: 0, clock_failed: false, passed: [0; CARDS], charged_ms: [0; CARDS] }
    }
    pub fn begin(&mut self, now_ms: u64) {
        if !self.advance(now_ms) { return; }
        self.finish(now_ms);
        self.left = CARDS; self.end_ms = now_ms.saturating_add(TURN_MS as u64);
    }

    // Charge the elapsed visit, including CPU work; never interpret quota exhaustion as device death.
    pub fn finish(&mut self, now_ms: u64) {
        if !self.advance(now_ms) { return; }
        if let Some(visit) = self.active.take() {
            let charged = self.accounts[visit.index].charge(visit.started_ms, now_ms);
            let total = &mut self.charged_ms[visit.index];
            *total = total.saturating_add(charged as u64);
        }
    }

    fn advance(&mut self, now_ms: u64) -> bool {
        if now_ms < self.last_ms { self.clock_failed = true; }
        self.last_ms = now_ms;
        !self.clock_failed
    }

    // Advance only for a visited slot; a turn that ends early resumes at its next slot.
    pub fn next(&mut self, now_ms: u64) -> Option<Visit> {
        if !self.advance(now_ms) || self.active.is_some() { return None; }
        let turn_left = self.end_ms.saturating_sub(now_ms).min(TURN_MS as u64);
        if turn_left < CALL_MS as u64 { return None; }
        while self.left != 0 {
            let index = self.next;
            self.next = (self.next + 1) % CARDS;
            self.left -= 1;
            let remaining_ms = (self.accounts[index].remaining(now_ms) as u64).min(turn_left) as u32;
            if remaining_ms < CALL_MS { self.passed[index] += 1; continue; }
            let visit = Visit { index, started_ms: now_ms, remaining_ms };
            self.active = Some(visit);
            return Some(visit);
        }
        None
    }
}

// For a running ring, group only consecutive large TCP payloads in the same millisecond.
#[derive(Default)]
pub struct Wake {
    bulk: u8,
    prompt: bool,
}

impl Wake {
    pub fn queued(&mut self, tcp_data: usize) {
        if tcp_data < 1024 { self.prompt = true; }
        else { self.bulk = self.bulk.saturating_add(1); }
    }

    pub fn due(&mut self, age_ms: u64, pending: bool, ready: bool) -> bool {
        let new = self.bulk != 0 || self.prompt;
        if !new && !pending && age_ms < 300 { return false; }
        if ready && age_ms == 0 && !self.prompt && self.bulk < 4 { return false; }
        *self = Self::default();
        true
    }

    pub fn deferred(&self) -> bool { self.bulk != 0 }
}
