//! A driver's `wait` held by a thread beside a service's loop, which it wakes (205-NET-0146). The thread carries no frame and decides
//! nothing: it waits in the driver, then in a call to the service's own endpoint until the loop has read the driver.
use crate::ipc::{self, Endpoint, Message, Received};
use crate::sys::Result;
use crate::{process, thread, time};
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
/// Which source a request to the service's endpoint wakes the loop for: only a call of this very process is a wake, whatever a
/// client writes into its words or its capability's badge says.
pub fn source(request: &Received, own: u64, sources: usize) -> Option<usize> {
    (own != 0 && request.sender == own && request.is_call && request.irq.is_none() && request.data[0] == WAKE && request.data[1] < sources).then_some(request.data[1])
}

/// The threads of one service, one for each of its `N` drivers, started when its driver is first wanted.
pub struct HeldWaits<const N: usize> {
    service: Endpoint, own: u64, wait: fn(usize) -> bool,
    wanted: Arc<[AtomicU32; N]>, started: [bool; N], replies: [usize; N],
    /// Wakes of each driver, for the service's own lines.
    pub wakes: [u64; N],
}
impl<const N: usize> HeldWaits<N> {
    /// `wait` holds the driver's call and says whether something is waiting there; it runs on the threads.
    pub fn new(service: Endpoint, wait: fn(usize) -> bool) -> Self {
        Self { service, own: process::own_pid().unwrap_or(0), wait, wanted: Arc::new([const { AtomicU32::new(0) }; N]), started: [false; N], replies: [0; N], wakes: [0; N] }
    }

    /// Whether the loop reads this driver now: its thread waits only while it does. An error means the loop's own period is all there is.
    pub fn want(&mut self, index: usize, wanted: bool) -> Result<()> {
        if self.own == 0 { return Ok(()); }
        if self.wanted[index].swap(wanted as u32, Ordering::Release) != wanted as u32 && wanted { let _ = thread::futex_wake(&self.wanted[index], 1); }
        if !wanted || self.started[index] { return Ok(()); }
        self.started[index] = true;
        let (service, wait, wanted) = (self.service, self.wait, Arc::clone(&self.wanted));
        thread::spawn_with_stack(STACK_BYTES, move || hold(service, index, wait, &wanted[index])).map(core::mem::forget)
    }

    /// A request that is a wake is kept unanswered until `read`; true when it was one.
    pub fn take(&mut self, request: &Received) -> bool {
        let Some(index) = source(request, self.own, N) else { return false };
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

fn hold(service: Endpoint, index: usize, wait: fn(usize) -> bool, wanted: &AtomicU32) {
    let mut empty = 0;
    loop {
        while wanted.load(Ordering::Acquire) == 0 { let _ = thread::futex_wait(wanted, 0, 0); }
        let mut pause = true;
        if wait(index) {
            if let Ok(answer) = service.call(&Message::new(WAKE, index), 0) { (pause, empty) = after(answer.data[0] != 0, empty); }
        }
        if pause { let _ = time::sleep(PAUSE_MS); }
    }
}
