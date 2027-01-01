//! A driver's `wait` held by a thread beside a service's loop, which it wakes (205-NET-0146). The thread carries no frame and decides
//! nothing: it waits in the driver, then in a call to the service's own endpoint until the loop has read the driver. That call goes
//! through a client with a badge nobody else is given, so the service needs `CAP_BADGE` on its endpoint.
use crate::abi::CAP_WRITE;
use crate::ipc::{self, Endpoint, Message, Received};
use crate::sys::Result;
use crate::{thread, time};
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU32, Ordering};

const STACK_BYTES: usize = 16 * 1024;
/// The pause after a `wait` that failed or could not be held: the period at which the loop looks by itself.
pub const PAUSE_MS: usize = 10;
/// Wakes in a row that may bring nothing (the loop had read the driver before them) until the thread pauses as after a failure.
pub const EMPTY_RUN: u32 = 4;
/// Requests of clients between two wakes from which on the loop may be busy: it reads its drivers at each of them, and a wake only costs.
pub const BUSY: u32 = 2;
/// It is busy where the wake found it waiting for less than this; and so long it waits, a thread kept, before it looks by itself.
pub const LOOK_MS: u32 = 1;
/// A driver's frames, received and sent, are counted over this long.
pub const WINDOW_MS: u64 = 4;
/// So many in a window are a stream: a wake for each costs more than it saves, so the loop keeps the thread and looks by itself.
pub const STREAM: u32 = 8;
/// With fewer in a window while the loop looks by itself it was none but a talk: a question and an answer a look make two.
pub const STAYS: u32 = 10;
/// After a talk was taken for a stream each wake is answered for so long.
pub const ALONE_MS: u64 = 100;

/// Whether a driver's frames go as a stream.
#[derive(Clone, Copy, Default)]
pub struct Rate { since: u64, frames: u32, alone: u64, pub streams: bool }
impl Rate {
    /// `frames` more were received or sent by `now` (ns).
    pub fn add(&mut self, now: u64, frames: u32) {
        self.frames = self.frames.saturating_add(frames);
        let spent = now.saturating_sub(self.since);
        if spent < WINDOW_MS * 1_000_000 { return; }
        // Frames of a long wait are no rate: only a window's share of them counts.
        let share = self.frames as u64 * WINDOW_MS * 1_000_000 / spent;
        (self.since, self.frames) = (now, 0);
        if self.streams && share < STAYS as u64 { (self.streams, self.alone) = (false, now + ALONE_MS * 1_000_000); }
        else if !self.streams { self.streams = share >= STREAM as u64 && now >= self.alone; }
    }
}

/// What the thread does after a wake the loop answered: whether it pauses, and the wakes in a row that brought nothing.
pub fn after(brought: bool, empty: u32) -> (bool, u32) {
    if brought { (false, 0) } else if empty + 1 >= EMPTY_RUN { (true, 0) } else { (false, empty + 1) }
}

/// The threads of one service, one for each of its `N` drivers, started when its driver is first wanted.
pub struct HeldWaits<const N: usize> {
    /// The client the threads call through, and its badge; an error if it could not be minted.
    caller: Result<Endpoint>, badge: u16, wait: fn(usize) -> bool,
    /// The drivers wanted, on which the threads of the others wait.
    wanted: Arc<[AtomicU32; N]>, started: [bool; N], replies: [usize; N],
    /// Since each driver's last wake: the clients' requests, whether they were many before it, and whether the loop has read anything.
    requests: [u32; N], busy: [bool; N], brought: [bool; N], rates: [Rate; N],
    /// When the loop began to wait for the request it handles, and whether it keeps a thread while it is busy.
    since: u64, keeps: bool,
    /// Wakes of each driver, for the service's own lines.
    pub wakes: [u64; N],
}
impl<const N: usize> HeldWaits<N> {
    /// `badge` is one that no client of the service has, now or later. `wait` holds the driver's call and says whether something is
    /// waiting there; it runs on the threads.
    pub fn new(service: Endpoint, badge: u16, wait: fn(usize) -> bool) -> Self {
        let caller = ipc::mint_badged(service.0, CAP_WRITE, badge).map(Endpoint);
        Self { caller, badge, wait, wanted: Arc::new([const { AtomicU32::new(0) }; N]), started: [false; N], replies: [0; N], requests: [0; N], busy: [false; N], brought: [false; N], rates: [Rate::default(); N], since: 0, keeps: false, wakes: [0; N] }
    }

    /// For a loop that reads its drivers at each request of its clients: while they ask without a pause, a wake is not answered.
    pub fn keeping(self) -> Self { Self { keeps: true, ..self } }

    /// Whether the loop reads this driver now: its thread waits only while it does. An error, given once, means the loop's own period is all there is.
    pub fn want(&mut self, index: usize, wanted: bool) -> Result<()> {
        let word = &self.wanted[index];
        if word.swap(wanted as u32, Ordering::Release) != wanted as u32 && wanted { let _ = thread::futex_wake(word, 1); }
        if !wanted || self.started[index] { return Ok(()); }
        self.started[index] = true;
        let (caller, wait, wanted) = (self.caller?, self.wait, Arc::clone(&self.wanted));
        thread::spawn_with_stack(STACK_BYTES, move || hold(caller, index, wait, &wanted[index])).map(core::mem::forget)
    }

    /// A request that is a wake is kept unanswered until `read`; true when it was one. Every request the loop received passes here.
    pub fn take(&mut self, request: &Received) -> bool {
        if request.badge != self.badge {
            for requests in &mut self.requests { *requests = requests.saturating_add(1); }
            return false;
        }
        let index = request.data[0].min(N - 1);
        self.busy[index] = core::mem::take(&mut self.requests[index]) >= BUSY && self.keeps && time::monotonic_ns() - self.since < LOOK_MS as u64 * 1_000_000;
        self.wakes[index] += 1;
        self.replies[index] = ipc::save_reply().unwrap_or(0);
        true
    }

    /// How long the loop, about to wait at `now` (ns), may do so for its next request: `ms` where no thread is kept.
    pub fn period(&mut self, ms: u32, now: u64) -> u32 {
        self.since = now;
        if (0..N).any(|index| (self.busy[index] || self.rates[index].streams) && self.held(index)) { ms.min(LOOK_MS) } else { ms }
    }

    /// `frames` more went through this driver, received or sent, by `now` (ns). A loop that says so keeps the thread through a stream.
    pub fn moved(&mut self, index: usize, frames: u32, now: u64) { self.rates[index].add(now, frames); }

    /// No request came within the period: the loop is not busy, and the next `read` answers a kept thread.
    pub fn quiet(&mut self) { self.busy = [false; N]; }

    /// Whether this driver's thread waits for the loop's answer.
    pub fn held(&self, index: usize) -> bool { self.replies[index] != 0 }

    /// The loop has read this driver (`brought`: it had something): its thread may wait there again. A driver passed over, its budget
    /// spent, is not reported, so that its thread stays in the call until the driver's next turn. A busy loop keeps the thread too, and so does a stream.
    pub fn read(&mut self, index: usize, brought: bool) {
        if !self.held(index) { return; }
        self.brought[index] |= brought;
        if self.busy[index] || self.rates[index].streams { return; }
        let _ = ipc::reply_saved(core::mem::take(&mut self.replies[index]), &Message::new(core::mem::take(&mut self.brought[index]) as usize, 0));
    }
}

fn hold(caller: Endpoint, index: usize, wait: fn(usize) -> bool, wanted: &AtomicU32) {
    let mut empty = 0;
    loop {
        while wanted.load(Ordering::Acquire) == 0 { let _ = thread::futex_wait(wanted, 0, 0); }
        let mut pause = true;
        if wait(index) {
            if let Ok(answer) = caller.call(&Message::new(index, 0), 0) { (pause, empty) = after(answer.data[0] != 0, empty); }
        }
        if pause { let _ = time::sleep(PAUSE_MS); }
    }
}
