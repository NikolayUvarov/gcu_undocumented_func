// Accepted clients precede bounded bulk work; a started radio action keeps the shared IPC deadline.
pub const RECEIVE_FRAMES: usize = 8;
pub const RECEIVE_MS: u64 = 100;

pub fn run<S, R>(state: &mut S, request: R, dispatch: impl FnOnce(&mut S, R), ready: impl FnOnce(&S) -> bool, background: impl FnOnce(&mut S)) {
    dispatch(state, request);
    if ready(state) { background(state); }
}

pub fn receive_batch<S>(state: &mut S, mut now_ms: impl FnMut() -> u64, mut receive: impl FnMut(&mut S) -> bool) {
    let start = now_ms();
    for _ in 0..RECEIVE_FRAMES {
        let now = now_ms();
        if now < start || now - start >= RECEIVE_MS { break; }
        if !receive(state) { break; }
    }
}

// When a FullMAC radio is asked for its frames and events (100004-NET-0108): after a request passed to it, once its `wait` answered,
// while the last ask brought something, and a poll period after an ask that found nothing; not at every client's call. A joined station
// asks for an event only when one is named or a period went by: else each frame costs an ask that finds none (205-NET-0149).
#[derive(Default)]
pub struct Asking { passed: bool, brought: bool, event: bool, empty_at: Option<u64>, event_at: Option<u64>, told: Option<bool> }
impl Asking {
    pub fn passed(&mut self) { (self.passed, self.event) = (true, true); }
    /// The radio's `wait` answered: with frames, or for an event alone.
    pub fn woken(&mut self, event: bool) { self.passed = true; self.event |= event; }
    pub fn due(&self, now: u64, period: u64) -> bool { self.passed || self.brought || self.event || over(self.empty_at, now, period) }
    /// Whether this turn asks for the events too. Until the link is up always, so that they come before the frames that follow them.
    pub fn events(&mut self, joined: bool, now: u64, period: u64) -> bool {
        let ask = core::mem::take(&mut self.event) || !joined || over(self.event_at, now, period);
        if ask { self.event_at = Some(now); }
        ask
    }
    /// An event came: the next turn asks for another.
    pub fn event_came(&mut self) { self.event = true; }
    pub fn asked(&mut self, brought: bool, now: u64) { (self.passed, self.brought) = (false, brought); self.told = Some(brought || self.told == Some(true)); if !brought { self.empty_at = Some(now); } }
    /// Whether the asks since the last call brought something; None without one: the thread at the radio's `wait` is told (205-NET-0146).
    pub fn told(&mut self) -> Option<bool> { self.told.take() }
}
fn over(at: Option<u64>, now: u64, period: u64) -> bool { at.map_or(true, |at| now < at || now - at >= period) }

// A FullMAC radio's next frame is taken only while the stack's queue has room, so none is dropped after it (100004-NET-0109).
#[derive(Default)]
pub struct Room { pub stops: u64, pub highest: usize }
impl Room {
    pub fn take(&mut self, queued: usize, capacity: usize) -> bool {
        self.highest = self.highest.max(queued);
        if queued < capacity { return true; }
        self.stops += 1;
        false
    }
}
