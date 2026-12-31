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

// When a FullMAC radio is asked for its events and frames (100004-NET-0108): after a request passed to it, while the
// last ask brought something, and a poll period after an ask that found nothing; not at every client's call.
#[derive(Default)]
pub struct Asking { passed: bool, brought: bool, empty_at: Option<u64>, told: Option<bool> }
impl Asking {
    pub fn passed(&mut self) { self.passed = true; }
    pub fn due(&self, now: u64, period: u64) -> bool { self.passed || self.brought || self.empty_at.map_or(true, |at| now < at || now - at >= period) }
    pub fn asked(&mut self, brought: bool, now: u64) { (self.passed, self.brought) = (false, brought); self.told = Some(brought || self.told == Some(true)); if !brought { self.empty_at = Some(now); } }
    /// Whether the asks since the last call brought something; None without one: the thread at the radio's `wait` is told (205-NET-0146).
    pub fn told(&mut self) -> Option<bool> { self.told.take() }
}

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
