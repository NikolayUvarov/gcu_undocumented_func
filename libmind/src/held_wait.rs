//! A driver's `wait` held by a thread beside a service's loop, which it wakes (205-NET-0146). The thread carries no frame and decides
//! nothing: it waits in the driver, then in a call to the service's own endpoint until the loop has read the driver.
use crate::ipc::{self, Endpoint, Message, Received};
use crate::sys::Result;
use crate::{thread, time};
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU32, Ordering};

const WAKE: usize = 0x574F_4B45; // a wake's first word, which tells it from another call this process might make to itself
const STACK_BYTES: usize = 16 * 1024;
/// The pause after a `wait` that failed or could not be held: the period at which the loop looks by itself.
pub const PAUSE_MS: usize = 10;
/// Wakes in a row that may bring nothing (the loop had read the driver before them) until the thread pauses as after a failure.
pub const EMPTY_RUN: u32 = 4;

/// What the thread does after a wake the loop answered: whether it pauses, and the wakes in a row that brought nothing.
pub fn after(brought: bool, empty: u32) -> (bool, u32) {
    if brought { (false, 0) } else if empty + 1 >= EMPTY_RUN { (true, 0) } else { (false, empty + 1) }
}
/// Which source a request to the service's endpoint names in a wake's form. Whose it is, its sender alone says.
pub fn source(request: &Received, sources: usize) -> Option<usize> {
    (request.data[0] == WAKE && request.is_call && request.irq.is_none() && request.data[1] < sources).then_some(request.data[1])
}

// What the threads and the loop share: the drivers wanted, and the last number each thread was answered with.
struct Shared<const N: usize> { wanted: [AtomicU32; N], echo: [AtomicU32; N] }

/// The threads of one service, one for each of its `N` drivers, started when its driver is first wanted.
pub struct HeldWaits<const N: usize> {
    service: Endpoint, wait: fn(usize) -> bool,
    /// This process's own PID, once learned, and what it is learned by: the sender of a call answered with a number, and that number.
    /// A thread writes the number into `echo`; a client that made the same call was answered too, but writes nothing here.
    own: Option<u64>, asked: Option<(u64, usize, u32)>, number: u32,
    shared: Arc<Shared<N>>, started: [bool; N], replies: [usize; N],
    /// Wakes of each driver, for the service's own lines.
    pub wakes: [u64; N],
}
impl<const N: usize> HeldWaits<N> {
    /// `wait` holds the driver's call and says whether something is waiting there; it runs on the threads.
    pub fn new(service: Endpoint, wait: fn(usize) -> bool) -> Self {
        Self { service, wait, own: None, asked: None, number: 0, shared: Arc::new(Shared { wanted: [const { AtomicU32::new(0) }; N], echo: [const { AtomicU32::new(0) }; N] }), started: [false; N], replies: [0; N], wakes: [0; N] }
    }

    /// Whether the loop reads this driver now: its thread waits only while it does. An error, given once, means the loop's own period is all there is.
    pub fn want(&mut self, index: usize, wanted: bool) -> Result<()> {
        let word = &self.shared.wanted[index];
        if word.swap(wanted as u32, Ordering::Release) != wanted as u32 && wanted { let _ = thread::futex_wake(word, 1); }
        if !wanted || self.started[index] { return Ok(()); }
        self.started[index] = true;
        let (service, wait, shared) = (self.service, self.wait, Arc::clone(&self.shared));
        thread::spawn_with_stack(STACK_BYTES, move || hold(service, index, wait, &shared.wanted[index], &shared.echo[index])).map(core::mem::forget)
    }

    /// A request that is a wake is kept unanswered until `read`; true when it was one.
    pub fn take(&mut self, request: &Received) -> bool {
        let Some(index) = source(request, N) else { return false };
        if self.own.is_none() {
            self.own = self.asked.filter(|&(_, at, number)| self.shared.echo[at].load(Ordering::Acquire) == number).map(|(sender, ..)| sender);
            if self.own.is_none() {
                // Answered at once, as if it had brought something: a thread comes again without a pause.
                self.number = self.number.checked_add(1).unwrap_or(1);
                self.asked = Some((request.sender, index, self.number));
                let _ = ipc::reply(&Message::new(1, self.number as usize));
                return true;
            }
        }
        if self.own != Some(request.sender) { return false; }
        self.wakes[index] += 1;
        self.replies[index] = ipc::save_reply().unwrap_or(0);
        true
    }

    /// Whether this driver's thread waits for the loop's answer.
    pub fn held(&self, index: usize) -> bool { self.replies[index] != 0 }

    /// The loop has read this driver (`brought`: it had something): its thread may wait there again. A driver passed over, its budget
    /// spent, is not reported, so that its thread stays in the call until the driver's next turn.
    pub fn read(&mut self, index: usize, brought: bool) {
        let slot = core::mem::take(&mut self.replies[index]);
        if slot != 0 { let _ = ipc::reply_saved(slot, &Message::new(brought as usize, 0)); }
    }
}

fn hold(service: Endpoint, index: usize, wait: fn(usize) -> bool, wanted: &AtomicU32, echo: &AtomicU32) {
    let mut empty = 0;
    loop {
        while wanted.load(Ordering::Acquire) == 0 { let _ = thread::futex_wait(wanted, 0, 0); }
        let mut pause = true;
        if wait(index) {
            if let Ok(answer) = service.call(&Message::new(WAKE, index), 0) {
                if answer.data[1] != 0 { echo.store(answer.data[1] as u32, Ordering::Release); }
                (pause, empty) = after(answer.data[0] != 0, empty);
            }
        }
        if pause { let _ = time::sleep(PAUSE_MS); }
    }
}
