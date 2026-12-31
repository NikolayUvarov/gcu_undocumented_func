//! The cable shared by the machines on it (800-LNK-0026): one port, and a worker for each machine's address, each with
//! its own client. An exchange takes the line for itself, in the order the workers asked, so the machines are asked
//! one at a time and none waits for another's whole transfer, only for the exchange under way.
use crate::port::Port;
use linkproto::Line;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// What the port gives once it opens, until it has been quiet this long or for at most STALE_MAX: bytes the adapter or the
/// system held from before, dropped (100004-LNK-0052).
const STALE_QUIET: Duration = Duration::from_millis(100);
const STALE_MAX: Duration = Duration::from_secs(1);
/// How long a console's line may pause before it is shown while an exchange holds the line.
const TEXT_PAUSE: Duration = Duration::from_millis(50);

pub struct Bus {
    spec: String,
    baud: u32,
    /// The port, opened at the first exchange and again after it failed.
    port: Mutex<Option<Port>>,
    /// Why it last would not open, read without waiting for the port.
    why: Mutex<String>,
    /// The turns given and the one served: the line goes to the workers in the order they asked.
    turn: Mutex<(u64, u64)>,
    next: Condvar,
    start: Instant,
    /// What was read that is no frame (800-LNK-0039), for the console it belongs to.
    pub stray: Mutex<crate::console::Stray>,
    /// When the line was last typed on as a console: no frame goes out until HUSH after it (800-LNK-0043).
    typed: Mutex<Option<Instant>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

impl Bus {
    pub fn new(spec: &str, baud: u32) -> Arc<Bus> {
        Arc::new(Bus { spec: spec.into(), baud, port: Mutex::new(None), why: Mutex::new(String::new()), turn: Mutex::new((0, 0)), next: Condvar::new(),
                       start: Instant::now(), stray: Mutex::new(crate::console::Stray::new()), typed: Mutex::new(None) })
    }

    /// A serial port, rather than TCP: its wait for an answer comes from its rate.
    pub fn serial(&self) -> bool { !self.spec.contains(':') }

    pub fn spec(&self) -> &str { &self.spec }

    /// Why the port would not open at the last try; empty while it is open.
    pub fn error(&self) -> String { lock(&self.why).clone() }

    pub fn line(self: &Arc<Self>) -> BusLine { BusLine { bus: self.clone(), held: false, first: None, stopped: None } }

    /// The line is typed on now, as a console: input taken, a byte of it written, or a break.
    pub fn typed(&self) { *lock(&self.typed) = Some(Instant::now()); }

    /// What the line holds, read so that a boot's lines are seen as they come; the bytes outside frames found so far,
    /// with the times they came. While an exchange holds the line it reads the line itself, and nothing waits for it:
    /// its text is shown once it pauses (100004-LNK-0052).
    pub fn drain(self: &Arc<Self>) -> Vec<(u64, Vec<u8>)> {
        let mut line = self.line();
        let quiet = line.try_claim().then(|| Self::read_all(&mut line));
        line.release();
        let mut stray = lock(&self.stray);
        match quiet { Some(true) => stray.idle(), Some(false) => {}, None => stray.idle_text(TEXT_PAUSE) }
        std::mem::take(&mut stray.found)
    }

    /// What the line holds, read with the line taken for it; true when it held nothing.
    fn take_in(self: &Arc<Self>) -> bool {
        let mut line = self.line();
        line.claim();
        let quiet = Self::read_all(&mut line);
        line.release();
        quiet
    }

    fn read_all(line: &mut BusLine) -> bool {
        let mut buf = [0u8; 1024];
        let mut quiet = true;
        loop { let n = line.read(&mut buf, 0); if n == 0 { break; } quiet = false; }
        quiet
    }

    /// When the line last carried text outside frames, what it holds now read first (800-LNK-0043).
    pub fn printed(self: &Arc<Self>) -> Option<Instant> {
        self.take_in();
        lock(&self.stray).printed()
    }

    /// Bytes typed on a line no machine answers, written as they are with the line taken for them (800-LNK-0043). They
    /// are not frames, so no hold of the line's frames applies to them.
    pub fn type_raw(self: &Arc<Self>, bytes: &[u8]) -> bool {
        let mut line = self.line();
        line.claim();
        let written = lock(&self.port).as_mut().is_some_and(|p| p.write(bytes));
        self.typed();
        line.release();
        written
    }

    /// A break of `ms` on the line, taken for it; why not, when the port has none or is not open.
    pub fn brk(self: &Arc<Self>, ms: u64) -> Result<(), String> {
        let mut line = self.line();
        line.claim();
        let r = match lock(&self.port).as_mut() { Some(port) => port.brk(ms), None => Err(self.error()) };
        line.release();
        r
    }

    /// The port opened when it is not, or failed.
    fn ready(&self) {
        let mut p = lock(&self.port);
        if p.as_ref().is_some_and(|port| !port.failed()) { return; }
        *p = None;
        match Port::open(&self.spec, self.baud) {
            Ok(mut port) => {
                port.turnaround = Duration::ZERO;
                if let Some(l) = port.latency_ms().filter(|&l| self.serial() && l > 2) {
                    eprintln!("effector485: {}: the FTDI latency timer is {l} ms, which slows every answer (mindlink hello says how to lower it)", port.name);
                }
                let dropped = stale(&mut port);
                if dropped > 0 {
                    eprintln!("effector485: {}: {dropped} bytes the port held from before it opened were dropped", port.name);
                    lock(&self.stray).unseen();
                }
                *p = Some(port);
                lock(&self.why).clear();
            }
            Err(e) => *lock(&self.why) = e,
        }
    }
}

/// What a port just opened gives at once: bytes held from before it opened, read and dropped; how many.
fn stale(port: &mut Port) -> usize {
    let (start, mut last, mut dropped, mut buf) = (Instant::now(), Instant::now(), 0, [0u8; 1024]);
    while start.elapsed() < STALE_MAX && last.elapsed() < STALE_QUIET {
        let n = port.read(&mut buf, 20);
        if n > 0 { (dropped, last) = (dropped + n, Instant::now()); }
        if port.failed() { break; }
    }
    dropped
}

/// Why a frame is held back at the moment it would go (100004-LNK-0052): its exchange's answer was due when the line
/// printed, or the line has been typed on since the worker looked.
pub const PRINTED: &str = "the line printed outside frames where an answer was due: the other end restarted, or its firmware holds the line; nothing more was sent";
pub const TYPED: &str = "the line is typed on as a console: no frame until 60 s after its last input";

/// One worker's way onto the shared port. `held`: it has the line's turn; `first`: when this exchange's first frame
/// went; `stopped`: why a frame was held back since the last look.
pub struct BusLine { bus: Arc<Bus>, held: bool, first: Option<Instant>, stopped: Option<&'static str> }

impl BusLine {
    /// The port is not open, or failed for good.
    pub fn failed(&self) -> bool { lock(&self.bus.port).as_ref().is_none_or(|p| p.failed()) }

    /// Whether a frame was held back since the last look.
    pub fn held_back(&self) -> bool { self.stopped.is_some() }

    /// Why a frame was held back since the last look, if one was.
    pub fn stopped(&mut self) -> Option<&'static str> { self.stopped.take() }

    /// The line's turn at once, when it is free and no worker waits for it.
    fn try_claim(&mut self) -> bool {
        {
            let mut t = lock(&self.bus.turn);
            if t.0 != t.1 { return false; }
            t.0 += 1;
        }
        self.held = true;
        self.bus.ready();
        true
    }
}

impl Line for BusLine {
    fn write(&mut self, bytes: &[u8]) -> bool {
        // A try again after the line printed text where its answer was due: the other end is in its firmware, whose
        // countdown or safe-start window would take the frame's bytes as keys (100004-LNK-0052). Nor any frame on a
        // line typed on since its worker looked: U-Boot would take it as typed.
        let printed = self.first.is_some_and(|first| lock(&self.bus.stray).printed().is_some_and(|t| t > first));
        let typed = lock(&self.bus.typed).is_some_and(|t| t.elapsed() < crate::console::HUSH);
        if printed || typed {
            self.stopped = Some(if printed { PRINTED } else { TYPED });
            return false;
        }
        self.first.get_or_insert_with(Instant::now);
        lock(&self.bus.port).as_mut().is_some_and(|p| p.write(bytes))
    }

    fn read(&mut self, out: &mut [u8], timeout_ms: u32) -> usize {
        let mut p = lock(&self.bus.port);
        match p.as_mut() {
            Some(port) => { let n = port.read(out, timeout_ms); lock(&self.bus.stray).feed(&out[..n]); n }
            None => { drop(p); std::thread::sleep(Duration::from_millis(timeout_ms.min(100) as u64)); 0 }
        }
    }

    fn now_ms(&mut self) -> u64 { self.bus.start.elapsed().as_millis() as u64 }

    fn claim(&mut self) {
        let mut t = lock(&self.bus.turn);
        let mine = t.0;
        t.0 += 1;
        while t.1 != mine { t = self.bus.next.wait(t).unwrap_or_else(|e| e.into_inner()); }
        drop(t);
        (self.held, self.first) = (true, None);
        self.bus.ready();
    }

    fn release(&mut self) {
        if !std::mem::take(&mut self.held) { return; }
        lock(&self.bus.turn).1 += 1;
        self.bus.next.notify_all();
    }
}

/// A worker that panics in an exchange gives its turn back, so the other machines are still served.
impl Drop for BusLine {
    fn drop(&mut self) { self.release(); }
}
