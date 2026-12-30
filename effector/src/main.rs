#![no_std]
#![no_main]
// effector CONFIG [--for SECONDS]: the Effector agent's session (750-EFF-0006, first slice), started from the shell.
// CONFIG is the owner's `effector.conf`; its directory, the only one the shell lends (REQUEST_FILE), also holds
// `token`, `agent_id` and `journal`. As a boot service in a mode, `init` starts it with `--service` (750-KRN-0119,
// 0143): it reads `data/effector/effector.conf` and the owner's token through SLOT_FILE and keeps the token,
// `agent_id` and `journal` in its private `system/effector` (SLOT_VFS, `mind::effector`). It heartbeats, polls, hands
// `collect_file`, `deliver_file`, `collect_logs`, `screenshot`, the service actions and a developer's release
// (`update_agent`, 751-EFF-0023) to `effector_gw` (whose owner's policy decides each, 750-EFF-0007), answers any other
// command `denied`, journals each answer before its ACK (an update's after the restart it asks for), and
// sends the gateway's counters as telemetry every 30 s (750-EFF-0014), over one HTTPS connection to the pinned server.
// Heads and JSON bodies are read by the parser service (MC-11.11); the token is never printed. One line per event.
extern crate alloc;

// Relink when the requested stack size changes.
const _: &[u8] = include_bytes!("../linker.ld");

use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
mod workers;
mod beat;
mod direct_op;
mod route;
use effector::session::{self, Accepted, Artifact, Outcome, RebootStep, Session, Time};
use effector::{bench, config, incoming, journal, telemetry, trial_journal, update, wire};
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_LIFECYCLE, SLOT_NETWORK, SLOT_PARSE, SLOT_TLS, SLOT_VFS};
use mind::effector::{LIVE_SESSION_DIR, OWNER_DIR, SESSION_DIR, SLOT_GATEWAY};
use mind::idl::codec::Text;
use mind::idl::effector as gateway;
use mind::fs::{self, File, MODE_CREATE, MODE_WRITE};
use mind::http::{self, Connection, Method, Transport, Url};
use mind::idl::{init, parse, socket};
use mind::tls;
use mind::ipc::Endpoint;

mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_FILE);

const TLS: Endpoint = Endpoint(SLOT_TLS);
const PARSER: Endpoint = Endpoint(SLOT_PARSE);
const GATEWAY: Endpoint = Endpoint(SLOT_GATEWAY);
const ACTION_S: u64 = 120; // a gateway request's budget when the command names none, from when it is handed over
const LOAD_MS: usize = 10_000; // the load is read this often for the heartbeat and the poll
const BENCH_SLICE_MS: u64 = 200; // performance_measure runs this long between heartbeats
// A measurement the server's `cancel_command` ended (750-EFF-0052): its answer, as the other agents' cancelled ones.
const CANCELLED: &str = r#"{"status":"cancelled","exit_code":-1,"stdout":"","stderr":"","truncated":false,"run_as":"effector","error":"cancelled"}"#;
// The answer the server reads as "nothing of that ID runs here": it then closes the command as cancelled itself.
const NOT_RUNNING: &str = "error:command_not_found";
const REBOOT_DELAY_MS: u32 = 10_000; // the gateway asks init to restart this long after it answers: time to keep and send the result
const QUIET_MS: usize = 40_000; // after the last heartbeat, how long the agent waits for the restart before it goes on
const UPDATE_S: u64 = 1800; // an update's budget when the command names none: the download, the staging and the apply
const PACKAGE_S: u64 = 600; // a package's fixed budget: the download, the checks and the install (contract 1.5)
const RESTART_WAIT_MS: usize = 60_000; // after an apply the updater accepted, the restart comes within this or not at all
const UPDATE_LOOK_MS: usize = 2000; // after the restart, the updater's view is read this often until it answers
const BODY_MAX: usize = 16384;
// A request waits this long for a byte: TCP resends a segment lost twice at 3 s (1 + 2 s, smoltcp's RTO), so a burst of
// Wi-Fi loss would otherwise cost a new connection and TLS handshake every few seconds (DRV, 2026-10-23).
const REQUEST_MS: usize = 10_000;
const CONNECT_MS: u32 = 10_000;
const RECONNECT_MAX_MS: usize = 30_000;
const PIECE: usize = 32768; // the gateway's transfers move this much a call
const RAW: usize = 3 * 4096; // an artifact is encoded this much at a time (a multiple of 3: base64 without padding)
const INLINE_MAX: u64 = 8 << 20; // an artifact's bytes, so its ACK as base64 stays below the server's 12 MiB

fn now() -> usize { mind::time::uptime_ms() }
// The server's time less the device's, in seconds, from the `Date` of the server's last answer; 0 until one came
// (801-EFF-0027). An RTC in local time, or off by hours, then judges no command.
static CLOCK_OFFSET: core::sync::atomic::AtomicI64 = core::sync::atomic::AtomicI64::new(0);
// The offset, a second's rounding apart: what the log last said of it.
static CLOCK_SAID: core::sync::atomic::AtomicI64 = core::sync::atomic::AtomicI64::new(0);

/// The time as the server keeps it: the device's clock with the offset its last answer showed.
fn server_unix() -> Option<u64> {
    mind::rtc::unix_time().map(|t| t.saturating_add_signed(CLOCK_OFFSET.load(core::sync::atomic::Ordering::Relaxed)))
}

/// The offset from an answer's `Date`, kept whole: under 2 s apart it counts as none.
fn clock_from(date: Option<u64>) {
    use core::sync::atomic::Ordering::Relaxed;
    let (Some(server), Some(device)) = (date, mind::rtc::unix_time()) else { return };
    let offset = server as i64 - device as i64;
    let offset = if offset.abs() < 2 { 0 } else { offset };
    CLOCK_OFFSET.store(offset, Relaxed);
    if (offset - CLOCK_SAID.load(Relaxed)).abs() > 60 {
        CLOCK_SAID.store(offset, Relaxed);
        mind::println!("EFFECTOR: THE DEVICE CLOCK IS {} S OFF THE SERVER'S: COMMANDS ARE JUDGED BY THE SERVER'S TIME", offset);
    }
}

fn time() -> Time { Time { monotonic_ms: now() as u64, unix_seconds: server_unix() } }
fn jitter() -> u32 { mind::random::u64().unwrap_or(0) as u32 }

// Started by init with `--service`: a failure then waits before it ends the process (801-EFF-0028).
static SERVICE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
// Longer than init's restart window over its budget (3 in 60 s), so a failing start is restarted for ever, never
// quarantined: only a deliberate switch-off stops the agent (801, S5).
const FAIL_PAUSE_MS: usize = 31_000;

fn fail(what: core::fmt::Arguments) -> ! {
    mind::println!("EFFECTOR: {}", what);
    if SERVICE.load(core::sync::atomic::Ordering::Relaxed) {
        mind::println!("EFFECTOR: ENDING IN {} S, SO THAT init STARTS IT AGAIN", FAIL_PAUSE_MS / 1000);
        mind::time::sleep(FAIL_PAUSE_MS);
    }
    mind::process::exit_with(1)
}

// The last heartbeat after init's stop notice is under way, and when its time ends (801-EFF-0036).
static LAST: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static LAST_UNTIL: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
// Of the notice's 2 s, what the last heartbeat may take, connection included: the agent ends within the notice either way.
const LAST_MS: usize = 1500;

// A wait for the network ends at once on a stop notice, or once the last heartbeat's time is over (801-EFF-0036).
fn cut_short() -> bool {
    use core::sync::atomic::Ordering::Relaxed;
    if LAST.load(Relaxed) { now() >= LAST_UNTIL.load(Relaxed) } else { workers::stop_marked().is_some() }
}

const PAIRED: bool = route::enabled(cfg!(target_arch = "aarch64"), option_env!("MIND_POCO_USB_NET"),
                                    option_env!("MIND_POCO_WCN_STATION"), option_env!("MIND_POCO_SCAN_BENCH"));

fn link_failure(direction: route::Direction, cause: route::Failure) -> http::Error {
    if let Some((direction, cause)) = route::diagnostic(PAIRED, || LAST.load(core::sync::atomic::Ordering::Relaxed), direction, cause) {
        mind::println!("EFFECTOR: LINK {:?} {:?}", direction, cause);
    }
    http::Error::Transport
}

fn check_link(direction: route::Direction, deadline: u64) -> Result<(), http::Error> {
    route::check(now() as u64, deadline, cut_short).map_err(|cause| link_failure(direction, cause))
}

// A TLS session of the flow grant; a receive waits up to `idle_ms` for a byte, so every request is bounded.
struct Link { session: u32, default_card: Option<u8>, limits: Rc<Cell<incoming::Limits>>, progress: Rc<Cell<usize>> }
impl Transport for Link {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, deadline) = (0, (now() as u64).saturating_add(REQUEST_MS as u64).min(self.limits.get().deadline_ms));
        while sent < data.len() {
            check_link(route::Direction::Send, deadline)?;
            let end = data.len().min(sent + 4096);
            let n = match tls::send(TLS, self.session, &data[sent..end]) {
                Ok(Ok(n)) => n as usize, Ok(Err(tls::Error::Again)) => 0,
                Ok(Err(tls::Error::Timeout)) => return Err(link_failure(route::Direction::Send, route::Failure::TlsTimeout)),
                Ok(Err(_)) => return Err(link_failure(route::Direction::Send, route::Failure::Tls)),
                Err(_) => return Err(link_failure(route::Direction::Send, route::Failure::Ipc)),
            };
            if n > 0 { beat::session::progress(); }
            check_link(route::Direction::Send, deadline)?;
            if n == 0 { mind::time::sleep(2); }
            sent += n;
        }
        Ok(())
    }
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let deadline = self.limits.get().until(now() as u64);
        let length = buffer.len().min(4096);
        loop {
            check_link(route::Direction::Receive, deadline)?;
            match tls::receive(TLS, self.session, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) if n > 0 => {
                    self.progress.set(now());
                    beat::session::progress();
                    check_link(route::Direction::Receive, deadline)?;
                    return Ok(n as usize);
                }
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {}
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                Ok(Err(tls::Error::Timeout)) => return Err(link_failure(route::Direction::Receive, route::Failure::TlsTimeout)),
                Ok(Err(_)) => return Err(link_failure(route::Direction::Receive, route::Failure::Tls)),
                Err(_) => return Err(link_failure(route::Direction::Receive, route::Failure::Ipc)),
            }
            check_link(route::Direction::Receive, deadline)?;
            mind::time::sleep(2);
        }
    }
}
impl Drop for Link { fn drop(&mut self) { let _ = tls::close(TLS, self.session); } }

// A TCP socket stays on its original interface. Replace it only between requests, before borrowing a body.
fn before_request(open: &mut Option<Box<Connection<Link>>>, last: bool) -> Option<u8> {
    if !route::sample(PAIRED, last) { return None; }
    let Ok(Ok(cards)) = socket::cards(Endpoint(SLOT_NETWORK)) else { return None };
    let current = route::selected(cards.as_slice().iter().filter(|c| c.default).map(|c| (c.card, c.present && c.up && c.configured)));
    if open.as_mut().is_some_and(|c| route::renew(c.transport().default_card, current)) {
        *open = None;
        if let Some(card) = current { mind::println!("EFFECTOR: RENEW IDLE TLS, DEFAULT CARD {}", card); }
    }
    current
}

/// The heartbeat worker's connection (801-EFF-0039): its own TLS session on the copy of the flow lent to it, pinned as
/// the session's is, and its own requests; nothing else of the session's.
mod beat_link {
    use super::*;
    pub type Open = Box<Connection<Link>>;

    fn connect(s: &beat::Settings, default_card: Option<u8>) -> Option<Open> {
        let session = match tls::attach(TLS, SLOT_NETWORK) { Ok(Ok(x)) => x, _ => return None };
        let mut pins = mind::idl::codec::List::<tls::Pin, 2>::default();
        for (kind, digest) in &s.pins {
            let mut d = mind::idl::codec::List::default();
            for b in digest { d.push(*b); }
            pins.push(tls::Pin { kind: if *kind == 1 { tls::PinKind::Spki } else { tls::PinKind::Leaf }, digest: d });
        }
        match tls::connect_pins(TLS, session, &s.tls_name, s.address, s.port, pins.as_slice(), CONNECT_MS) {
            Ok(Ok(_)) => Some(Box::new(Connection::new(Link { session, default_card, limits: Rc::new(Cell::new(incoming::Limits::REQUEST)), progress: Rc::new(Cell::new(0)) }))),
            _ => { let _ = tls::close(TLS, session); None }
        }
    }

    /// One heartbeat with `body`; its HTTP status, None without an answer (the connection is then dropped).
    pub fn send(open: &mut Option<Open>, s: &beat::Settings, body: &[u8]) -> Option<u16> {
        let default_card = before_request(open, false);
        if open.is_none() { *open = connect(s, default_card); }
        let url = Url::parse(&s.url).ok()?;
        let mut authorization = String::from("Bearer ");
        authorization.push_str(&s.token);
        let all = [("Content-Type", "application/json"), ("X-Effector-Agent-ID", s.agent_id.as_str()), ("Authorization", authorization.as_str())];
        let headers = if s.token.is_empty() { &all[..2] } else { &all[..] };
        let mut parser = mind::parse::Service(PARSER);
        let mut source = body;
        let status = {
            let connection = open.as_deref_mut()?;
            let mut response = connection.request(Method::Post, &url, headers, Some((body.len() as u64, &mut source as &mut dyn http::Source)), &mut parser, false).ok();
            match response.as_mut() {
                Some(r) => {
                    let mut chunk = [0u8; 1024];
                    let mut whole = true;
                    loop { match r.read(&mut chunk) { Ok(0) => break, Ok(_) => {} Err(_) => { whole = false; break } } }
                    whole.then_some(r.status)
                }
                None => None,
            }
        };
        if status.is_none() || open.as_ref().is_some_and(|c| !c.open()) { *open = None; }
        status
    }
}

struct DownloadClock;
impl incoming::Clock for DownloadClock {
    fn response(&self, head: &http::Head) { clock_from(head.date); }
    fn now_ms(&self) -> u64 { now() as u64 }
    fn interrupted(&self) -> bool { cut_short() }
}
struct Incoming<'a> { agent: &'a mut Agent, route: &'a str, query: &'a str, handle: u32 }
impl incoming::Clock for Incoming<'_> {
    fn now_ms(&self) -> u64 { now() as u64 }
    fn interrupted(&self) -> bool { cut_short() }
}
struct IncomingTarget(u32);
impl incoming::Target for IncomingTarget {
    fn write(&mut self, offset: u64, bytes: &[u8]) -> Result<(), session::Failure> {
        match gateway::write(GATEWAY, self.0, offset, bytes) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(failure(e)),
            Err(_) => Err(session::Failure::Io),
        }
    }
}
impl incoming::Peer for Incoming<'_> {
    fn pause(&mut self, milliseconds: u64) { mind::time::sleep(milliseconds as usize); }
    fn retry(&mut self, attempt: u8, offset: u64, error: incoming::Error) {
        mind::println!("EFFECTOR: DOWNLOAD {} RESUME {} AT {}: {:?} {:?}", self.route, attempt, offset, error.phase, error.cause);
    }
    fn attempt(&mut self, transfer: &mut incoming::Transfer) -> Result<(), incoming::Error> {
        use incoming::{Error, Phase};
        transfer.check(&DownloadClock, Phase::Connect)?;
        // The transfer owns its finite retry schedule, apart from the idle agent's reconnect schedule.
        self.agent.reconnect_at = 0;
        self.agent.connect_until(transfer.deadline()).ok_or(Error::http(Phase::Connect, http::Error::Transport))?;
        let mut connection = self.agent.connection.take().unwrap();
        let limits = connection.transport().limits.clone();
        let progress = connection.transport().progress.clone();
        let text = alloc::format!("https://{}:{}{}{}{}", self.agent.config.host(), self.agent.config.port(), self.agent.config.base_path(), self.route, self.query);
        let authorization = alloc::format!("Bearer {}", self.agent.token);
        let headers = [("X-Effector-Agent-ID", self.agent.agent_id.as_str()), ("Authorization", authorization.as_str())];
        let headers = if self.agent.token.is_empty() { &headers[..1] } else { &headers[..] };
        let result = Url::parse(&text).map_err(|e| Error::http(Phase::Head, e)).and_then(|url| {
            incoming::receive(&mut connection, &url, headers, &mut mind::parse::Service(PARSER), transfer,
                &mut IncomingTarget(self.handle), &DownloadClock, &limits)
        });
        // Authenticated bytes, not empty polls, keep a long transfer from looking like server silence.
        self.agent.answered_at = self.agent.answered_at.max(progress.get());
        limits.set(incoming::Limits::REQUEST);
        if result.is_ok() && connection.open() { self.agent.connection = Some(connection); }
        result
    }
}

/// A file the gateway opened, read in its pieces as an upload's body.
struct Pieces { handle: u32, offset: u64, size: u64, piece: Vec<u8>, at: usize, end: usize, failed: Option<session::Failure> }
impl http::Source for Pieces {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        if self.at == self.end {
            if self.offset >= self.size { return Ok(0); }
            match gateway::read(GATEWAY, self.handle, self.offset, &mut self.piece) {
                Ok(Ok(0)) | Err(_) => { self.failed = Some(session::Failure::Io); return Err(http::Error::Transport); }
                Ok(Ok(n)) => { self.at = 0; self.end = n; self.offset += n as u64; }
                Ok(Err(e)) => { self.failed = Some(failure(e)); return Err(http::Error::Transport); }
            }
        }
        let n = buffer.len().min(self.end - self.at);
        buffer[..n].copy_from_slice(&self.piece[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// An answer's ACK with its artifact (`system/effector/artifact`, after its header line) as base64: `wire::artifact_ack`'s
/// text, the data encoded a piece at a time, then `wire::ARTIFACT_SUFFIX`.
struct Inline { file: File, at: usize, end: usize, raw: Vec<u8>, text: Vec<u8>, sent: usize, done: bool }
impl http::Source for Inline {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        while self.sent == self.text.len() {
            if self.done { return Ok(0); }
            self.text.clear();
            self.sent = 0;
            if self.at < self.end {
                let want = (self.end - self.at).min(RAW);
                let n = self.file.read_at(self.at, &mut self.raw[..want]).map_err(|_| http::Error::Transport)?;
                if n != want { return Err(http::Error::Transport); }
                self.text.resize(4 * RAW.div_ceil(3), 0);
                let written = wire::base64(&self.raw[..n], &mut self.text);
                self.text.truncate(written);
                self.at += n;
            } else {
                self.text.extend_from_slice(wire::ARTIFACT_SUFFIX);
                self.done = true;
            }
        }
        let n = buffer.len().min(self.text.len() - self.sent);
        buffer[..n].copy_from_slice(&self.text[self.sent..self.sent + n]);
        self.sent += n;
        Ok(n)
    }
}

/// A `performance_measure` under way (750-EFF-0016): its command, kept until its result is, and when it came.
struct Running {
    id: String, agent_id: String, action: String, program: String, payload: String, expires_unix: Option<u64>,
    received: Time, bench: Box<bench::Bench>, file: Option<File>,
    conditions: bench::Conditions, baseline_until: usize, sample_at: usize,
}

/// A developer's release applied before the restart this boot may follow (751-EFF-0023): its command, whether the
/// machine restarted since, when the agent started looking, init's last word on the trial and when it confirmed it.
struct UpdateWait { pending: update::Pending, restarted: bool, since: usize, look_at: usize, trial: Option<update::Trial>, confirmed_at: Option<usize> }

/// The machine's processor time and the agent's own, from the gateway's counters.
fn cpu_now() -> Option<bench::Cpu> {
    let s = gateway::sample(GATEWAY).ok().filter(|s| s.cpus > 0)?;
    let own = s.services.as_slice().iter().find(|l| l.name.as_str() == "effector").map_or(0, |l| l.run_ns);
    Some(bench::Cpu { busy_ns: s.busy_ns, idle_ns: s.idle_ns, own_ns: own })
}

/// The benchmark's file in the private directory.
struct BenchFile<'a>(&'a mut Option<File>);
impl bench::Disk for BenchFile<'_> {
    fn write_at(&mut self, offset: u64, data: &[u8]) -> bool { self.0.as_mut().is_some_and(|f| f.write_at(offset as usize, data).ok() == Some(data.len())) }
    fn flush(&mut self) -> bool { self.0.as_ref().is_some_and(|f| f.flush().is_ok()) }
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> usize { self.0.as_ref().and_then(|f| f.read_at(offset as usize, out).ok()).unwrap_or(0) }
}

/// What the artifact file's first line says: `<command> <size> <sha256> <truncated 0|1> <name>`.
struct Kept { command: String, size: usize, sha256: String, truncated: bool, name: String, start: usize, ends_unix: u64 }

fn failure(e: gateway::Error) -> session::Failure {
    use session::Failure as F;
    match e {
        gateway::Error::Denied => F::Denied, gateway::Error::NoPolicy => F::NoPolicy, gateway::Error::NotFound => F::NotFound,
        gateway::Error::Bounds => F::Bounds, gateway::Error::Digest => F::Digest, gateway::Error::Busy => F::Busy,
        gateway::Error::Expired => F::Expired, gateway::Error::Audit => F::Audit, gateway::Error::Malformed => F::Malformed,
        gateway::Error::Unsupported => F::Unsupported, _ => F::Io,
    }
}

/// vfs_server's PID as init lists it; 0 when init does not say.
// Release the service list before dispatching a command.
#[inline(never)]
fn vfs_pid() -> u64 {
    match init::list(Endpoint(SLOT_LIFECYCLE)) {
        Ok(Ok(list)) => list.as_slice().iter().find(|s| s.name.as_str() == "vfs_server" && s.running).map_or(0, |s| s.pid),
        _ => 0,
    }
}

/// A gateway's error for a package, as contract 1.5 names its refusals.
fn package_failure(e: gateway::Error) -> session::Failure {
    use session::Failure as F;
    match e {
        gateway::Error::Signature => F::Signature, gateway::Error::Older => F::Older, gateway::Error::Format => F::Format,
        gateway::Error::Arch => F::Arch, gateway::Error::System => F::System, gateway::Error::Space => F::Space,
        gateway::Error::Denied | gateway::Error::NoPolicy => F::Denied, gateway::Error::Bounds => F::Denied,
        gateway::Error::Digest => F::Digest, gateway::Error::Busy => F::Busy, gateway::Error::Unsupported => F::Unsupported,
        _ => F::Io,
    }
}

/// What each refusal checked, for the result's `refused CODE: …` line; the gateway's audit holds the particulars.
fn refusal_text(f: session::Failure) -> &'static str {
    use session::Failure as F;
    match f {
        F::Unsupported => "the command or the archive is not one this build takes (mind-package-1, at most 8 MiB)",
        F::Denied => "the owner's policy has no packages on, no package-key for the application, or a lower max-bytes",
        F::Digest => "the archive's size or SHA-256, or a file's, is not what was announced",
        F::Format => "the ZIP, manifest.json or MANIFEST breaks contract 1.5",
        F::Signature => "MANIFEST.SIG does not verify under a key the owner's policy trusts for the name",
        F::Arch => "the package is not for this machine's architecture",
        F::System => "the package needs a newer release than this one",
        F::Older => "the version is not above the installed one",
        F::Space => "data/apps/ has no room; the installed version stays",
        F::Busy => "another transfer is open in the gateway",
        F::Upload => "the archive was not downloaded",
        _ => "the disk or the gateway failed; the installed version stays",
    }
}

/// A gateway's error by its IDL name, for an update's answer (`signature`, `older` and `expired` among them).
fn reason(e: gateway::Error) -> &'static str {
    match e { gateway::Error::Signature => "signature", gateway::Error::Older => "older", gateway::Error::Exists => "exists", gateway::Error::Cancelled => "cancelled", e => failure(e).name() }
}

/// The command's origin as the gateway audits it; a field cut to fit says so. `budget_s`: the command's own execution
/// budget, apart from its term in the server's queue.
fn origin(id: &str, initiator: &str, reason: &str, budget_s: u64) -> gateway::Origin {
    fn cut(s: &str, n: usize) -> &str { let mut e = s.len().min(n); while !s.is_char_boundary(e) { e -= 1; } &s[..e] }
    gateway::Origin {
        command: Text::new(cut(id, 64)).unwrap_or_default(), initiator: Text::new(cut(initiator, 128)).unwrap_or_default(),
        reason: Text::new(cut(reason, 512)).unwrap_or_default(), truncated: initiator.len() > 128 || reason.len() > 512,
        deadline_ms: now() as u64 + budget_s * 1000,
    }
}

struct Agent {
    config: config::Config,
    token: String,
    agent_id: String,
    volatile: bool, // its state on a live boot's RAM disk, gone at the next boot (205-EFF-0042)
    hostname: String, // what the heartbeat reports: the machine's name once one is set (750-EFF-0018), else `own_hostname`
    own_hostname: String, // the configuration's, or this machine's own while that was written for another (750-EFF-0017)
    dir: String,
    connection: Option<Box<Connection<Link>>>,
    reconnect_at: usize,
    reconnect_ms: usize,
    body: Vec<u8>,
    activation_noted: bool,
    activated: bool, // the last poll said the server's owner activated this agent
    telemetry_at: usize,
    last: Option<telemetry::Counters>,
    telemetry_said: Option<u16>,
    executed: u64,
    executed_total: u64,
    cpu_model: String,
    load: Option<wire::Load>,
    load_at: usize,
    busy_since: Option<String>,
    held: Option<(String, String)>, // the command taken this run whose answer waits, and its action
    running: Option<Box<Running>>,
    update: Option<Box<UpdateWait>>,
    restart_at: Option<usize>, // a restart the gateway admitted: once its answer is sent, the last heartbeat (750-EFF-0006)
    answered_at: usize, // when the server last answered, whatever the status (801-EFF-0028)
    step: Option<init::AgentStep>, // what init was last told of the way to the server (801-EFF-0031)
    pool: Box<workers::Pool>, // the session's workers: the benchmark's on every CPU, and init's stop notice
    fallback: String, // the updater's line of a refused trial it fell back from, reported in each heartbeat (801-EFF-0029)
    journal_problem: String, // why the journal was not written, once it was not (801-EFF-0032)
    journal_gate: trial_journal::Gate,
    vfs_pid: u64, // vfs_server's PID at this start, as init lists it (0: not said)
    degraded: bool, // the journal cannot be written and vfs_server is the same: commands answered unjournaled
    vfs_checked_at: usize, // when vfs_server's PID is asked again, while the journal cannot be written
    problem: String, // why it did not since, for the log
    quiet_until: usize, // after that heartbeat no other goes, nor a poll, until the restart or this time
    boot_id: String, // this boot's ID for the native contract 1.6, empty when there is none (750-EFF-0044)
    reboot_after: Option<RebootAfter>, // a native reboot answered `accepted`: the gateway is asked once its ACK is taken
    direct_look_at: usize, // when the offer of single-use LAN operations is looked at again (750-EFF-0046)
    direct_cached: Option<direct_op::Offer>, // that offer as last looked at
    direct_pending: Option<direct_op::Pending>, // a direct_v1 command's `direct` object, from its poll until it runs
}

/// A native `reboot` waiting for its answer's ACK, and what the gateway's origin names (750-EFF-0044).
struct RebootAfter { id: String, initiator: String, reason: String }

impl Agent {
    #[inline(never)]
    fn connect(&mut self) -> Option<&mut Connection<Link>> { self.connect_until(u64::MAX) }

    fn connect_until(&mut self, deadline_ms: u64) -> Option<&mut Connection<Link>> {
        if now() as u64 >= deadline_ms || cut_short() { return None; }
        let last = LAST.load(core::sync::atomic::Ordering::Relaxed);
        if self.connection.is_none() && now() < self.reconnect_at && !last { return None; }
        let default_card = before_request(&mut self.connection, last);
        if now() as u64 >= deadline_ms || cut_short() { return None; }
        if self.connection.is_some() { return self.connection.as_deref_mut(); }
        // The last heartbeat's connection waits only what is left of its time.
        let connect_ms = if last { LAST_UNTIL.load(core::sync::atomic::Ordering::Relaxed).saturating_sub(now()).max(1) as u32 } else { CONNECT_MS };
        let connect_ms = (connect_ms as u64).min(deadline_ms.saturating_sub(now() as u64)) as u32;
        if connect_ms == 0 { return None; }
        let mut pins = mind::idl::codec::List::<tls::Pin, 2>::default();
        for p in self.config.pins() {
            let mut digest = mind::idl::codec::List::default();
            for b in p.digest { digest.push(b); }
            pins.push(tls::Pin { kind: match p.kind { config::PinKind::Leaf => tls::PinKind::Leaf, config::PinKind::Spki => tls::PinKind::Spki }, digest });
        }
        let address = self.config.address().unwrap_or(0);
        let attached = tls::attach(TLS, SLOT_NETWORK);
        if !matches!(attached, Ok(Ok(_))) {
            self.problem = alloc::format!("TLS ATTACH {:?}", attached);
            let detail = self.problem.clone();
            self.tell_init(init::AgentStep::NoNetwork, &detail);
        }
        let attempt = attached.ok().and_then(|r| r.ok()).ok_or("attach").and_then(|session| {
            let connect_ms = (connect_ms as u64).min(deadline_ms.saturating_sub(now() as u64)) as u32;
            if connect_ms == 0 || cut_short() { let _ = tls::close(TLS, session); return Err("deadline"); }
            match tls::connect_pins(TLS, session, self.config.tls_name(), address, self.config.port(), pins.as_slice(), connect_ms) {
                Ok(Ok(_)) => Ok(session),
                other => {
                    let _ = tls::close(TLS, session);
                    mind::println!("EFFECTOR: TLS CONNECT REFUSED: {:?}", other.map_err(|_| ()));
                    self.problem = alloc::format!("TLS CONNECT {:?}", other.map_err(|_| ()));
                    let detail = self.problem.clone();
                    let step = if matches!(other, Ok(Err(tls::Error::NoNetwork | tls::Error::Refused | tls::Error::Timeout | tls::Error::Denied))) { init::AgentStep::NoNetwork } else { init::AgentStep::NoTls };
                    self.tell_init(step, &detail);
                    Err("connect")
                }
            }
        });
        match attempt {
            Ok(session) => {
                if now() as u64 >= deadline_ms || cut_short() { let _ = tls::close(TLS, session); return None; }
                mind::println!("EFFECTOR: CONNECTED TO {} (PINNED)", self.config.host());
                self.reconnect_ms = 1000;
                self.connection = Some(Box::new(Connection::new(Link { session, default_card, limits: Rc::new(Cell::new(incoming::Limits::REQUEST)), progress: Rc::new(Cell::new(0)) })));
                self.connection.as_deref_mut()
            }
            Err(_) => {
                self.reconnect_at = now() + self.reconnect_ms;
                self.reconnect_ms = (self.reconnect_ms * 2).min(RECONNECT_MAX_MS);
                None
            }
        }
    }

    /// One request; the body read into `self.body`. A transport or framing failure drops the connection.
    #[inline(never)]
    fn request(&mut self, method: Method, route: &str, query: &str, body: Option<&[u8]>) -> Option<u16> {
        let mut source = body.unwrap_or(&[]);
        let length = body.map(|b| b.len() as u64);
        self.send(method, route, query, "application/json", length.map(|n| (n, &mut source as &mut dyn http::Source)), None)
    }

    /// One request, its body (if any) read from `body` up to its announced length; the answer's body goes to `sink`
    /// (false stops it) or, without one, into `self.body`. Every request names the agent (`X-Effector-Agent-ID`), by
    /// which the server counts its traffic.
    fn send(&mut self, method: Method, route: &str, query: &str, content_type: &str, body: Option<(u64, &mut dyn http::Source)>,
            mut sink: Option<&mut dyn FnMut(&[u8]) -> bool>) -> Option<u16> {
        // init's stop notice before a request: the last heartbeat goes instead (801-EFF-0036).
        if !LAST.load(core::sync::atomic::Ordering::Relaxed) && workers::stop_marked().is_some() { self.stop_now(None); }
        let mut text = String::new();
        text.push_str("https://"); text.push_str(self.config.host());
        if self.config.port() != 443 { let _ = core::fmt::write(&mut text, format_args!(":{}", self.config.port())); }
        text.push_str(self.config.base_path()); text.push_str(route); text.push_str(query);
        let mut authorization = String::from("Bearer ");
        authorization.push_str(&self.token);
        let send_token = !self.token.is_empty();
        let agent_id = self.agent_id.clone();
        let mut buffer = core::mem::take(&mut self.body);
        buffer.clear();
        let result = (|| {
            let url = Url::parse(&text).ok()?;
            let connection = self.connect()?;
            let mut parser = mind::parse::Service(PARSER);
            // `token none`: the server asks no agent token, so none is sent.
            let all = [("Content-Type", content_type), ("X-Effector-Agent-ID", agent_id.as_str()), ("Authorization", authorization.as_str())];
            let headers = if send_token { &all[..] } else { &all[..2] };
            let sent = connection.request(method, &url, headers, body, &mut parser, false);
            let mut response = match sent { Ok(r) => r, Err(e) => { mind::println!("EFFECTOR: {} {}: {:?}", method.name(), route, e); return None; } };
            let status = response.status;
            clock_from(response.head.date);
            let mut chunk = [0u8; 2048];
            loop {
                match response.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) if sink.is_some() && status == 200 => if !(sink.as_mut().unwrap())(&chunk[..n]) { return None; },
                    Ok(n) if buffer.len() + n <= BODY_MAX => buffer.extend_from_slice(&chunk[..n]),
                    Ok(_) => { mind::println!("EFFECTOR: {} ANSWER OVER {} BYTES", route, BODY_MAX); return None; }
                    Err(e) => { mind::println!("EFFECTOR: {} BODY: {:?}", route, e); return None; }
                }
            }
            Some(status)
        })();
        self.body = buffer;
        // Any answer shows the path to the server works; after a long silence the log says it is back (801-EFF-0028).
        match result {
            Some(_) => {
                let silent_s = (now() - self.answered_at) / 1000;
                if silent_s >= 60 { mind::println!("EFFECTOR: THE SERVER ANSWERS AGAIN, AFTER {} S ({})", silent_s, self.problem); }
                self.answered_at = now();
            }
            None if self.connection.is_some() => self.problem = alloc::format!("{} {}: NO ANSWER", method.name(), route),
            None => {}
        }
        if result.is_none() { self.connection = None; }
        if self.connection.as_ref().is_some_and(|c| !c.open()) { self.connection = None; }
        // A request the notice cut short: its connection is gone, and the last heartbeat goes on a new one at once.
        if !LAST.load(core::sync::atomic::Ordering::Relaxed) && workers::stop_marked().is_some() { self.stop_now(None); }
        result
    }

    /// init's stop notice (750-KRN-0194): one last heartbeat, `shutting_down`, within the time left of the notice's 2 s,
    /// then the end (750-EFF-0006, 801-EFF-0036). Called between two requests or from one the notice cut short.
    fn stop_now(&mut self, reason: Option<init::StopReason>) -> ! {
        use core::sync::atomic::Ordering::Relaxed;
        let reason = reason.or(workers::stop_marked());
        LAST_UNTIL.store(now() + LAST_MS, Relaxed);
        LAST.store(true, Relaxed);
        // No heartbeat of the worker's after this one (801-EFF-0039).
        if !beat::session::stop() { self.end_beat_on_the_way(); }
        let outcome = self.heartbeat(true, None);
        mind::println!("EFFECTOR: init STOPS IT ({:?}): SHUTTING_DOWN SENT ({:?}), ENDING", reason, outcome);
        mind::process::exit_with(0)
    }

    // A request of the heartbeat worker's is on the way as the session's `shutting_down` goes: the worker ends first, so
    // that none of its follows (801-EFF-0039).
    fn end_beat_on_the_way(&mut self) {
        if self.pool.end_beat() { mind::println!("EFFECTOR: THE HEARTBEAT WORKER'S REQUEST WAS ON THE WAY: THE WORKER ENDED FIRST"); }
        else { mind::println!("EFFECTOR: THE HEARTBEAT WORKER'S REQUEST WAS ON THE WAY AND THE WORKER COULD NOT BE ENDED"); }
    }

    /// The body as `parse.json` reads it, checked by `check`.
    #[inline(never)]
    fn answer<T>(&self, check: impl FnOnce(&[wire::Value<'_>]) -> Result<T, wire::Error>) -> Result<T, wire::Error> {
        self.parsed(&self.body, check)
    }

    /// The values `parse.json` reads in `text` (an answer's body, or a command's payload), checked by `check`.
    #[inline(never)]
    fn parsed<T>(&self, text: &[u8], check: impl FnOnce(&[wire::Value<'_>]) -> Result<T, wire::Error>) -> Result<T, wire::Error> {
        let mut owned: Vec<(wire::Kind, Option<u16>, String, String)> = Vec::new();
        let mut start = 0u32;
        loop {
            let (total, got) = self.page(text, start, &mut owned)?;
            start += got;
            if start >= total || got == 0 { break; }
        }
        let values: Vec<wire::Value<'_>> = owned.iter().map(|(k, p, key, text)| wire::Value { kind: *k, parent: *p, key, text }).collect();
        check(&values)
    }

    // One page of `parse.json`'s answer into `owned`: the page lives in this frame only (the stack is 64 KiB).
    #[inline(never)]
    fn page(&self, text: &[u8], start: u32, owned: &mut Vec<(wire::Kind, Option<u16>, String, String)>) -> Result<(u32, u32), wire::Error> {
        let result = parse::json(PARSER, text, start);
        let Ok(Ok(page)) = &result else { return Err(wire::Error::Shape) };
        if page.values as usize > wire::VALUES_MAX { return Err(wire::Error::Bounds); }
        for v in page.page.as_slice() {
            let kind = match v.kind {
                parse::JsonKind::Object => wire::Kind::Object, parse::JsonKind::Array => wire::Kind::Array, parse::JsonKind::String => wire::Kind::String,
                parse::JsonKind::Number => wire::Kind::Number, parse::JsonKind::True => wire::Kind::True, parse::JsonKind::False => wire::Kind::False,
                parse::JsonKind::Null => wire::Kind::Null,
            };
            owned.push((kind, (v.parent != u16::MAX).then_some(v.parent), String::from(v.key.as_str()), String::from(v.text.as_str())));
        }
        Ok((page.values, page.page.as_slice().len() as u32))
    }

    #[inline(never)]
    fn heartbeat(&mut self, stopping: bool, waiting: Option<session::Id>) -> Outcome {
        // The offer of single-use LAN operations, looked at before the heartbeat borrows the rest (750-EFF-0046).
        let offer = if stopping { None } else { self.direct_offer().cloned() };
        // A benchmark under way, or an update waiting for its restart, holds the one slot as an answer waiting does.
        let own = self.running.as_ref().map(|r| (r.id.as_str(), r.action.as_str())).or(self.update.as_ref().map(|u| (u.pending.id.as_str(), u.pending.action.as_str())));
        let waiting = waiting.or_else(|| own.and_then(|(id, _)| session::Id::command(id).ok()));
        // Room for the longest IDs, the machine's name and a fallback's line of 256 bytes, escaped (801-EFF-0035).
        let mut buf = [0u8; 2048];
        let mut stamp = [0u8; 20];
        let agent_time = mind::rtc::unix_time().map(|t| wire::rfc3339_utc(t, &mut stamp));
        // Busy from the first heartbeat that finds an answer waiting, until the server takes it.
        match (waiting, self.busy_since.is_some()) {
            (Some(_), false) => { let mut since = [0u8; 20]; self.busy_since = Some(String::from(server_unix().map_or("1970-01-01T00:00:00Z", |t| wire::rfc3339_utc(t, &mut since)))); }
            (None, true) => { self.busy_since = None; self.held = None; }
            _ => {}
        }
        let action = match (&self.held, own, waiting) {
            (_, Some((id, action)), Some(w)) if id == w.as_str() => action,
            (Some((held, action)), _, Some(w)) if held == w.as_str() => action.as_str(),
            _ => "",
        };
        let busy = waiting.as_ref().zip(self.busy_since.as_deref()).map(|(w, since)| wire::Busy { since, command: w.as_str(), action });
        let h = wire::Heartbeat { agent_id: &self.agent_id, hostname: &self.hostname, arch: wire::arch(), agent_version: env!("CARGO_PKG_VERSION"), stopping, agent_time, busy, load: self.load,
            update: wire::fallback(&self.fallback), volatile: self.volatile,
            native: wire::Native { boot_id: &self.boot_id, reboot_allowed: !stopping && matches!(gateway::reboot_allowed(GATEWAY), Ok(true)),
                                   trial_pending: self.update.is_some() || self.journal_gate.held() },
            direct: offer.as_ref().map(|o| wire::DirectOffer { address: &o.address, port: o.port, certificate_sha256: &o.certificate, session: o.session }) };
        let Ok(body) = wire::heartbeat(&mut buf, &h) else { return Outcome::Permanent };
        let body: Vec<u8> = body.to_vec();
        let Some(status) = self.request(Method::Post, "/api/heartbeat", "", Some(&body)) else { return Outcome::Retry };
        let ok = status == 200 && self.answer(wire::ok_answer).is_ok();
        if !ok { mind::println!("EFFECTOR: HEARTBEAT ANSWERED {}", status); }
        // The server's word on this boot (801-EFF-0031): `accepted` confirms a trial, any other the reason it is refused.
        if ok { self.tell_init(init::AgentStep::Accepted, ""); } else { self.tell_init(init::AgentStep::Refused, &alloc::format!("HTTP {}", status)); }
        session::outcome(status, ok)
    }

    fn ack_step(&mut self, session: &mut Session) {
        match session.next_ack(time()) {
            Ok(Some(ack)) => {
                let outcome = self.ack(&ack, session.answered(ack.record.id));
                let _ = session.ack_done(ack, outcome, now() as u64, jitter());
                // A native reboot's `accepted` is taken: only now is the gateway asked (contract 1.6, 750-EFF-0044).
                if let Some(r) = self.reboot_after.take_if(|r| r.id == ack.record.id.as_str()) {
                    match outcome { Outcome::Accepted => self.native_restart(r), Outcome::Retry => self.reboot_after = Some(r), _ => mind::println!("EFFECTOR: {}: reboot's ACK REFUSED: NO RESTART", r.id) }
                }
                if outcome != Outcome::Retry { self.finished(&ack.record); }
                // The agent is free again: ask for the next command at once.
                if outcome == Outcome::Accepted && !session.busy() { session.wake(now() as u64); }
            }
            Ok(None) => {}
            Err(e) => mind::println!("EFFECTOR: ACK SCHEDULE: {:?}", e),
        }
    }

    // `answered`: the command was answered before for good, and this is a redelivery of it (750-EFF-0033).
    #[inline(never)]
    fn ack(&mut self, ack: &session::Ack, answered: bool) -> Outcome {
        if ack.record.result == session::Final::Reported {
            if let Some(outcome) = self.ack_result(ack) { return outcome; }
            // A server ACK of the fallback io error cannot authorize a restart.
            self.reboot_after.take_if(|r| r.id == ack.record.id.as_str());
            if answered { return self.ack_again(ack, "RESULT", "its result"); }
            mind::println!("EFFECTOR: THE RESULT OF {} IS GONE: ANSWERED io", ack.record.id.as_str());
        }
        if let session::Final::Captured(kind) = ack.record.result {
            if let Some(outcome) = self.ack_artifact(ack, kind) { return outcome; }
            if answered { return self.ack_again(ack, "ARTIFACT", "its artifact"); }
            mind::println!("EFFECTOR: THE ARTIFACT OF {} IS GONE: ANSWERED io", ack.record.id.as_str());
        }
        let mut buf = [0u8; 1024];
        let Ok(body) = wire::ack(&mut buf, ack.record.id.as_str(), ack.record.result.result_json()) else { return Outcome::Permanent };
        let body: Vec<u8> = body.to_vec();
        let Some(status) = self.request(Method::Post, "/api/commands/ack", "", Some(&body)) else { return Outcome::Retry };
        let ok = status == 200 && self.answer(wire::ok_answer).is_ok();
        mind::println!("EFFECTOR: ACK {} {} {}", ack.record.id.as_str(), ack.record.result.status(), if ok { "ACCEPTED" } else { "NOT ACCEPTED" });
        session::outcome(status, ok)
    }

    /// The ACK of a result with its artifact, streamed from the private file it was kept in; `None` if that file does
    /// not hold this command's artifact.
    #[inline(never)]
    fn ack_artifact(&mut self, ack: &session::Ack, kind: Artifact) -> Option<Outcome> {
        let file = File::open(&self.path("artifact")).ok()?;
        let kept = kept(&file)?;
        if kept.command != ack.record.id.as_str() || file.size() != kept.start + kept.size { return None; }
        // Past the command's run time the server has ended it and keeps nothing of a late answer but its status: the
        // answer goes at once, naming the artifact, rather than tying the agent up sending megabytes (750-EFF-0025).
        if kept.ends_unix != 0 && server_unix().is_some_and(|t| t >= kept.ends_unix) {
            let line = alloc::format!("not sent: the server had ended the command; {} {} {}", kept.name, kept.size, kept.sha256);
            let mut buf = [0u8; 1024];
            let result = wire::exec_result(&mut buf, 0, &line, "").ok()?.to_vec();
            let result = core::str::from_utf8(&result).ok()?;
            let mut body = [0u8; 1536];
            let body = wire::ack(&mut body, ack.record.id.as_str(), result).ok()?.to_vec();
            let Some(status) = self.request(Method::Post, "/api/commands/ack", "", Some(&body)) else { return Some(Outcome::Retry) };
            let ok = status == 200 && self.answer(wire::ok_answer).is_ok();
            mind::println!("EFFECTOR: ACK {} completed LATE, WITHOUT {} ({} BYTES) {}", ack.record.id.as_str(), kept.name, kept.size, if ok { "ACCEPTED" } else { "NOT ACCEPTED" });
            return Some(session::outcome(status, ok));
        }
        // A PNG's width and height, from its header chunk.
        let mut head = [0u8; 24];
        let picture = (kind == Artifact::Screen && file.read_at(kept.start, &mut head).ok() == Some(24))
            .then(|| (u32::from_be_bytes([head[16], head[17], head[18], head[19]]), u32::from_be_bytes([head[20], head[21], head[22], head[23]])));
        let content_type = if kind == Artifact::Screen { "image/png" } else { "text/plain; charset=utf-8" };
        let a = wire::Artifact { name: &kept.name, content_type, size: kept.size as u64, sha256: &kept.sha256, truncated: kept.truncated, picture };
        let mut buf = alloc::vec![0u8; 2048];
        let prefix = wire::artifact_ack(&mut buf, ack.record.id.as_str(), &a).ok()?.to_vec();
        let length = prefix.len() as u64 + wire::base64_len(kept.size as u64) + wire::ARTIFACT_SUFFIX.len() as u64;
        let mut source = Inline { file, at: kept.start, end: kept.start + kept.size, raw: alloc::vec![0; RAW], text: prefix, sent: 0, done: false };
        let Some(status) = self.send(Method::Post, "/api/commands/ack", "", "application/json", Some((length, &mut source)), None) else { return Some(Outcome::Retry) };
        let ok = status == 200 && self.answer(wire::ok_answer).is_ok();
        mind::println!("EFFECTOR: ACK {} completed WITH {} ({} BYTES) {}", ack.record.id.as_str(), kept.name, kept.size, if ok { "ACCEPTED" } else { "NOT ACCEPTED" });
        Some(session::outcome(status, ok))
    }

    /// A redelivered command answered before whose result or artifact is no longer kept: completed, as it was, saying its
    /// first answer carried it. The action is not run again; the server keeps its first result (750-EFF-0033).
    #[inline(never)]
    fn ack_again(&mut self, ack: &session::Ack, what: &str, said: &str) -> Outcome {
        let line = alloc::format!("answered before: {} went with its first answer and is not kept for a repeat", said);
        let mut buf = [0u8; 1024];
        let Ok(result) = wire::exec_result(&mut buf, 0, &line, "") else { return Outcome::Permanent };
        let Ok(result) = core::str::from_utf8(result) else { return Outcome::Permanent };
        let mut body = [0u8; 1536];
        let Ok(body) = wire::ack(&mut body, ack.record.id.as_str(), result) else { return Outcome::Permanent };
        let body: Vec<u8> = body.to_vec();
        let Some(status) = self.request(Method::Post, "/api/commands/ack", "", Some(&body)) else { return Outcome::Retry };
        let ok = status == 200 && self.answer(wire::ok_answer).is_ok();
        mind::println!("EFFECTOR: ACK {} completed AGAIN, ITS {} NOT KEPT: {}", ack.record.id.as_str(), what, if ok { "ACCEPTED" } else { "NOT ACCEPTED" });
        session::outcome(status, ok)
    }

    /// The ACK of a measured result, from the private file it was kept in; `None` if that file does not hold it.
    #[inline(never)]
    fn ack_result(&mut self, ack: &session::Ack) -> Option<Outcome> {
        let bytes = read_file(&self.path("result"), 8192)?;
        let end = bytes.iter().position(|&b| b == b'\n')?;
        if &bytes[..end] != ack.record.id.as_str().as_bytes() { return None; }
        let json = core::str::from_utf8(&bytes[end + 1..]).ok()?;
        if self.reboot_after.as_ref().is_some_and(|r| r.id == ack.record.id.as_str())
            && !wire::restart_ack_matches(json, &self.boot_id) { return None; }
        let mut buf = alloc::vec![0u8; 8192];
        let body = wire::ack(&mut buf, ack.record.id.as_str(), json).ok()?.to_vec();
        let Some(status) = self.request(Method::Post, "/api/commands/ack", "", Some(&body)) else { return Some(Outcome::Retry) };
        let ok = status == 200 && self.answer(wire::ok_answer).is_ok();
        mind::println!("EFFECTOR: ACK {} completed WITH ITS RESULT {}", ack.record.id.as_str(), if ok { "ACCEPTED" } else { "NOT ACCEPTED" });
        Some(session::outcome(status, ok))
    }

    /// An answer that needs no more ACK: its `done` line, and its artifact removed. A measured result stays until the next
    /// one replaces it, so a redelivery of the last gets the same answer again (750-EFF-0033).
    #[inline(never)]
    fn finished(&self, record: &session::Record) {
        if !self.journal_gate.writable() { return; }
        let mut line = [0u8; journal::LINE_MAX];
        let n = journal::done_line(record, &mut line);
        let path = self.path("journal");
        let written = File::open_mode(&path, MODE_WRITE).and_then(|mut f| { let at = f.size(); f.write_at(at, &line[..n])?; f.flush() });
        if written.is_err() { mind::println!("EFFECTOR: JOURNAL: THE DONE LINE OF {} WAS NOT WRITTEN", record.id.as_str()); }
        if matches!(record.result, session::Final::Captured(_)) { let _ = fs::remove(&self.path("artifact")); }
    }

    /// The journal written again whole (a record was dropped to make room): to `journal.new`, then put in its place.
    #[inline(never)]
    fn rewrite_journal(&mut self, session: &Session) -> bool {
        match self.journal_gate.rewrite(&mut JournalFiles { dir: &self.dir }, session) {
            Ok(()) => true,
            Err(e) => { self.journal_problem = alloc::format!("REWRITE: {:?}", e); false }
        }
    }

    /// One more command answered: the session's count and the total kept across restarts (`executed`).
    fn count_executed(&mut self) {
        self.executed += 1;
        self.executed_total += 1;
        let text = alloc::format!("{}\n", self.executed_total);
        let _ = File::open_mode(&self.path("executed"), MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE).and_then(|mut f| { f.write_at(0, text.as_bytes())?; f.flush() });
    }

    #[inline(never)]
    fn append_journal(&mut self, record: &session::Record) -> bool {
        if !self.journal_gate.writable() { return false; }
        let path = self.path("journal");
        let mut file = match File::open_mode(&path, MODE_WRITE | MODE_CREATE) { Ok(f) => f, Err(e) => { self.journal_problem = alloc::format!("OPEN: {:?}", e); return false } };
        if file.size() == 0 { if let Err(e) = file.write_at(0, journal::HEADER.as_bytes()) { self.journal_problem = alloc::format!("HEADER: {:?}", e); return false; } }
        let mut line = [0u8; journal::LINE_MAX];
        let n = journal::line(record, &mut line);
        let at = file.size();
        match file.write_at(at, &line[..n]) { Ok(w) if w == n => {}, other => { self.journal_problem = alloc::format!("WRITE: {:?}", other.map(|_| ())); return false } }
        if let Err(e) = file.flush() { self.journal_problem = alloc::format!("FLUSH: {:?}", e); return false; }
        true
    }


    /// One poll: each command is journaled with its answer before the answer is sent (MC-6.6).
    #[inline(never)]
    fn poll(&mut self, session: &mut Session) -> (Outcome, bool) {
        if self.journal_gate.held() { return (Outcome::Retry, false); }
        let mut took_command = false;
        // While an answer waits for its ACK the agent takes no new command: the server delivers each command once, so
        // `at_capacity=1` asks it to hold them (contract 1.0) rather than hand over one that would be refused.
        let full = session.busy() || self.running.is_some() || self.update.is_some();
        let mut query = alloc::format!("?agent_id={}{}", self.agent_id, if full { "&at_capacity=1" } else { "" });
        // The load on every poll too (Effector ahelp, "Load gate").
        if let Some(l) = self.load { let _ = core::fmt::write(&mut query, format_args!("&load_percent={}.{:03}", l.percent / 1000, l.percent % 1000)); }
        let outcome = match self.request(Method::Get, "/api/commands/poll", &query, None) {
            None => Outcome::Retry,
            Some(200) => match self.answer(|v| wire::commands(v).map(|c| (c.count, c.activation_required, c.list.map(|d| d.map(|d| (String::from(d.command.id), String::from(d.command.agent_id), String::from(d.command.action), String::from(d.command.program), String::from(d.command.payload), d.command.expires_unix, String::from(d.initiator), String::from(d.reason),
                    String::from(d.operation), d.direct.map(|x| (String::from(x.peer), String::from(x.key_sha256), String::from(x.certificate_sha256), x.minutes, x.ops)))))))) {
                Ok((count, activation, list)) => {
                    if activation && !self.activation_noted { mind::println!("EFFECTOR: THE SERVER WAITS FOR THE OWNER TO ACTIVATE THIS AGENT"); self.activation_noted = true; }
                    self.activated = !activation;
                    took_command = count > 0;
                    for (id, agent_id, action, program, payload, expires_unix, initiator, reason, operation, direct) in list.iter().take(count).flatten() {
                        let command = session::Command { id, agent_id, action, program, payload, expires_unix: *expires_unix };
                        // A direct_v1 or direct_session_v1 command's `direct` object, for its run (750-EFF-0046, 0050).
                        if action == "direct_v1" || action == "direct_session_v1" {
                            self.direct_pending = direct.as_ref().map(|(peer, key, certificate, minutes, ops)| direct_op::Pending { id: id.clone(), operation: operation.clone(),
                                peer: peer.clone(), key_sha256: key.clone(), certificate_sha256: certificate.clone(), minutes: *minutes, ops: *ops });
                        }
                        // With the journal not written, nothing is stored: each command is answered at once (801-EFF-0032).
                        if session.journal_failed() { self.unjournaled(session, command, initiator, reason); continue; }
                        // An action the gateway serves runs once, for a new command in time whose answer the journal
                        // has room for; any other is denied.
                        let gateway_ok = mind::dev::cap_info(SLOT_GATEWAY).0 == CAP_KIND_ENDPOINT;
                        let admitted = time();
                        // The benchmark runs a slice at a time between heartbeats; its answer is kept when it ends.
                        if action == "performance_measure" && self.running.is_none() && session.runnable(&command, admitted) {
                            self.start_bench(command, admitted);
                            continue;
                        }
                        if self.running.as_ref().is_some_and(|r| &r.id == id) || self.update.as_ref().is_some_and(|u| &u.pending.id == id) { continue; }
                        let received = if gateway_ok {
                            session.dispatch(command, admitted, |at| self.act_held(command, at, initiator, reason))
                        } else { session.receive(command, admitted) };
                        self.keep_answer(session, received, id, action);
                    }
                    Outcome::Accepted
                }
                Err(e) => { mind::println!("EFFECTOR: POLL ANSWER REFUSED: {:?}", e); Outcome::Retry }
            },
            Some(status) => { mind::println!("EFFECTOR: POLL ANSWERED {}", status); session::outcome(status, false) }
        };
        (outcome, took_command)
    }

    // The only unjournaled actions are health and a policy-approved restart (801-EFF-0032).
    #[inline(never)]
    fn unjournaled(&mut self, session: &mut Session, cmd: session::Command<'_>, initiator: &str, reason: &str) {
        use session::{Failure, Final};
        let session::Command { id, action, payload, .. } = cmd;
        let idle = self.running.is_none() && self.update.is_none() && !self.journal_gate.held()
            && self.reboot_after.is_none() && self.restart_at.is_none();
        if idle && session.recovery_candidate(&cmd, time()) {
            self.recovery_reboot(session, cmd, initiator, reason);
            return;
        }
        let command = if action == "exec_v1" { self.parsed(payload.as_bytes(), |v| wire::exec_command(v).map(String::from)).ok() } else { None };
        let reboot = idle && command.as_deref().is_some_and(|c| c.trim() == "reboot")
            && session.recovery_request(&cmd, time());
        // The health check reads and changes nothing, so it is answered too, unhealthy and naming the journal's failing
        // step (never its contents): a bench tells a lost journal from a lost connection (801-EFF-0048).
        let health = command.as_deref().is_some_and(|c| c.trim() == "health");
        let mut text = [0u8; 1024];
        let mut said = health.then(|| {
            let state = health_line().map_or_else(|| String::from("no gateway"), |(_, l)| String::from(l.split_once(": ").map_or(l.as_str(), |(_, rest)| rest)));
            let line = alloc::format!("unhealthy: {}; the agent's journal cannot be written ({}): only health and a policy-approved restart are available; use native reboot to verify a new boot ID", state, self.journal_problem);
            wire::exec_result(&mut text, 1, &line, "journal").ok().and_then(|j| core::str::from_utf8(j).ok()).map(String::from)
        }).flatten();
        let answer = if !reboot { Final::Failed(Failure::Journal) } else {
            match gateway::reboot(GATEWAY, &origin(id, initiator, reason, ACTION_S), REBOOT_DELAY_MS) {
                Ok(Ok(())) => {
                    self.restart_at = Some(now() + REBOOT_DELAY_MS as usize);
                    said = wire::completed_result(&mut text, "restart scheduled; verify a new boot_id after init checks owner policy")
                        .ok().and_then(|j| core::str::from_utf8(j).ok()).map(String::from);
                    Final::Completed
                }
                Ok(Err(e)) => Final::Failed(failure(e)),
                Err(_) => Final::Failed(Failure::Unsupported),
            }
        };
        let mut buf = [0u8; 1024];
        let status = match wire::ack(&mut buf, id, said.as_deref().unwrap_or(answer.result_json())) {
            Ok(body) => { let body = body.to_vec(); self.request(Method::Post, "/api/commands/ack", "", Some(&body)) }
            Err(_) => None,
        };
        let taken = if status == Some(200) && self.answer(wire::ok_answer).is_ok() { "ACCEPTED" } else { "NOT ACCEPTED" };
        if reboot { mind::println!("EFFECTOR: THE JOURNAL CANNOT BE WRITTEN: reboot {} ANSWERED {} WITHOUT IT, {}", id, answer.status(), taken); }
        else if said.is_some() { mind::println!("EFFECTOR: THE JOURNAL CANNOT BE WRITTEN: health {} ANSWERED UNHEALTHY WITHOUT IT, {}", id, taken); }
        else { mind::println!("EFFECTOR: {} {} REFUSED UNJOURNALED (journal), {}", id, action, taken); }
    }

    /// `collect_file` through the gateway (750-EFF-0007): opened there (the owner's policy decides, the gateway audits),
    /// then its bytes uploaded with their SHA-256 as the server's `/api/commands/file` takes them.
    #[inline(never)]
    fn collect_file(&mut self, id: &str, payload: &str, o: &gateway::Origin) -> session::Final {
        use session::{Failure, Final};
        let Ok((path, max)) = self.parsed(payload.as_bytes(), |v| wire::collect(v).map(|c| (String::from(c.path), c.max_bytes))) else {
            return Final::Failed(Failure::Malformed);
        };
        let opened = match gateway::open_file(GATEWAY, o, &path) {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => return Final::Failed(failure(e)),
            Err(_) => return Final::Failed(Failure::Unsupported),
        };
        let result = if opened.truncated || max.is_some_and(|m| opened.size > m) { Final::Failed(Failure::Bounds) } else {
            let query = alloc::format!("?agent_id={}&command_id={}&sha256={}", self.agent_id, id, opened.sha256.as_str());
            let mut body = Pieces { handle: opened.handle, offset: 0, size: opened.size, piece: alloc::vec![0; 32768], at: 0, end: 0, failed: None };
            let status = self.send(Method::Post, "/api/commands/file", &query, "application/octet-stream", Some((opened.size, &mut body)), None);
            match (status, body.failed) {
                (_, Some(f)) => Final::Failed(f),
                (Some(201), None) => Final::Completed,
                _ => Final::Failed(Failure::Upload),
            }
        };
        let _ = gateway::close(GATEWAY, opened.handle);
        result
    }

    /// A command's answer made durable before its ACK (MC-6.6), and said in one line.
    fn keep_answer(&mut self, session: &mut Session, received: Result<Accepted, session::Error>, id: &str, action: &str) {
        if self.journal_gate.held() { return; }
        match received {
            Ok(Accepted::Store(store)) => {
                let durable = if store.rewrite { self.rewrite_journal(session) } else { self.append_journal(&store.record) };
                if durable { self.count_executed(); self.held = Some((String::from(id), String::from(action))); }
                let result = store.record.result;
                let why = if let session::Final::Failed(f) = result { f.name() } else { "" };
                mind::println!("EFFECTOR: {} {} {}{}{}{}", result.status().to_ascii_uppercase(), id, action, if why.is_empty() { "" } else { ": " }, why, if durable { "" } else { " (JOURNAL WRITE FAILED)" });
                let _ = session.stored(store, durable);
            }
            Ok(Accepted::Replay) => mind::println!("EFFECTOR: REPEATED {}: THE SAVED ANSWER AGAIN", id),
            Ok(Accepted::InProgress) => {}
            Err(e) => mind::println!("EFFECTOR: COMMAND {} REFUSED: {:?}", id, e),
        }
    }

    /// `performance_measure` begun (750-EFF-0016): the server's `duration_seconds`, else 60.
    fn start_bench(&mut self, command: session::Command<'_>, received: Time) {
        let session::Command { id, agent_id, action, program, payload, expires_unix } = command;
        let duration = self.parsed(payload.as_bytes(), wire::duration_seconds).ok().flatten().unwrap_or(60);
        self.pool.cpus = self.last.as_ref().map_or(1, |c| c.cpus);
        let file = File::open_mode(&self.path("bench"), MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE).ok();
        self.running = Some(Box::new(Running {
            id: String::from(id), agent_id: String::from(agent_id), action: String::from(action), program: String::from(program),
            payload: String::from(payload), expires_unix, received, bench: Box::new(bench::Bench::new(duration)), file,
            conditions: bench::Conditions::default(), baseline_until: now() + 1000, sample_at: 0,
        }));
        // A baseline second first: what the machine did before the run (the server's cpu_before_percent).
        if let (Some(r), Some(c)) = (self.running.as_mut(), cpu_now()) { r.conditions.begin(c); }
        mind::println!("EFFECTOR: STARTED {} performance_measure ({} S)", id, duration);
    }

    /// The benchmark's next slice; when it ends, its result is kept and journaled like any answer.
    #[inline(never)]
    fn bench_step(&mut self, session: &mut Session) {
        // An answer waiting for its ACK keeps the one slot: the measurement waits, so its own answer is never refused.
        if session.busy() { return; }
        let Some(r) = self.running.as_mut() else { return };
        if now() < r.baseline_until && !r.bench.cancelled() { return; }
        if r.sample_at == 0 || now() >= r.sample_at {
            if let Some(c) = cpu_now() { if r.sample_at == 0 { r.conditions.baseline(c) } else { r.conditions.sample(c) } }
            r.sample_at = now() + 1000;
        }
        let mut clock = || now() as u64;
        let done = r.bench.step(&mut clock, BENCH_SLICE_MS, &mut BenchFile(&mut r.file), &mut *self.pool);
        if !done { return; }
        let mut r = self.running.take().unwrap();
        if let Some(c) = cpu_now() { r.conditions.sample(c); }
        let _ = fs::remove(&self.path("bench"));
        if r.bench.cancelled() {
            mind::println!("EFFECTOR: {} performance_measure CANCELLED", r.id);
            let answer = if self.keep_result(&r.id, CANCELLED.as_bytes()) { session::Final::Reported } else { session::Final::Failed(session::Failure::Io) };
            let command = session::Command { id: &r.id, agent_id: &r.agent_id, action: &r.action, program: &r.program, payload: &r.payload, expires_unix: r.expires_unix };
            let received = session.receive_with(command, r.received, answer);
            self.keep_answer(session, received, &r.id, &r.action);
            return;
        }
        let cpus = self.last.as_ref().map_or(1, |c| c.cpus);
        let mut buf = alloc::vec![0u8; 4096];
        let kept = r.bench.result(&mut buf, cpus, &self.cpu_model, wire::arch(), env!("CARGO_PKG_VERSION"), Some(&r.conditions)).ok()
            .is_some_and(|json| self.keep_result(&r.id, json));
        let answer = if kept { session::Final::Reported } else { session::Final::Failed(session::Failure::Io) };
        let command = session::Command { id: &r.id, agent_id: &r.agent_id, action: &r.action, program: &r.program, payload: &r.payload, expires_unix: r.expires_unix };
        let received = session.receive_with(command, r.received, answer);
        self.keep_answer(session, received, &r.id, &r.action);
    }

    /// A measured result kept in the private `result` file, after a line naming its command, until it is acknowledged.
    fn keep_result(&self, id: &str, json: &[u8]) -> bool {
        let Ok(mut f) = File::open_mode(&self.path("result"), MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE) else { return false };
        let head = alloc::format!("{}\n", id);
        f.write_at(0, head.as_bytes()).ok() == Some(head.len()) && f.write_at(head.len(), json).ok() == Some(json.len()) && f.flush().is_ok()
    }

    /// The action of a command the gateway serves, or `None` for one it does not (answered `denied`).
    #[inline(never)]
    /// `act` with the heartbeat worker sending meanwhile (801-EFF-0039): the session's body with this command busy, the
    /// worker told the session is held until `act` returns. The worker stops on its own if no progress comes.
    fn act_held(&mut self, command: session::Command<'_>, admitted: Time, initiator: &str, reason: &str) -> Option<session::Final> {
        self.beat_body(Some((command.id, command.action)));
        let before = beat::session::report().accepted;
        let _ = beat::session::active(true);
        let done = self.act(command, admitted, initiator, reason);
        let _ = beat::session::active(false);
        let r = beat::session::report();
        if r.accepted > before { mind::println!("EFFECTOR: {}: {} HEARTBEATS SENT BY THE WORKER MEANWHILE", command.id, r.accepted - before); }
        done
    }

    /// The body the heartbeat worker sends while the session is held: this heartbeat's, with `busy` naming the command
    /// in hand and without the agent's time, which would be stale.
    #[inline(never)]
    fn beat_body(&self, busy: Option<(&str, &str)>) {
        let mut buf = [0u8; 2048];
        let mut since = [0u8; 20];
        let since = server_unix().map_or("1970-01-01T00:00:00Z", |t| wire::rfc3339_utc(t, &mut since));
        let busy = busy.map(|(command, action)| wire::Busy { since, command, action });
        let h = wire::Heartbeat { agent_id: &self.agent_id, hostname: &self.hostname, arch: wire::arch(), agent_version: env!("CARGO_PKG_VERSION"), stopping: false, agent_time: None,
            busy, load: self.load, update: wire::fallback(&self.fallback), volatile: self.volatile,
            native: wire::Native { boot_id: &self.boot_id, reboot_allowed: false, trial_pending: self.update.is_some() || self.journal_gate.held() },
            // The offer stays in the worker's heartbeats too: a direct operation holds the session (750-EFF-0046).
            direct: self.direct_cached.as_ref().map(|o| wire::DirectOffer { address: &o.address, port: o.port, certificate_sha256: &o.certificate, session: o.session }) };
        if let Ok(body) = wire::heartbeat(&mut buf, &h) { beat::session::body(body); }
    }

    /// The updater's state through the gateway, with the heartbeat worker sending meanwhile (801-EFF-0039): a busy
    /// updater (keeping a release in the store after a restart, MOB's POCO) answers late, and the session's loop waits.
    /// A wait over 2 s is logged, beside the gateway's own measure.
    #[inline(never)]
    fn updater_state(&self) -> Option<gateway::UpdateState> {
        let was = beat::session::active(true);
        if !was { self.beat_body(None); }
        let (begun, sent) = (now(), beat::session::report().accepted);
        let answer = gateway::update_state(GATEWAY).ok();
        if !was { let _ = beat::session::active(false); }
        let took = now() - begun;
        if took >= 2000 { mind::println!("EFFECTOR: THE UPDATER'S STATE TOOK {} MS; THE HEARTBEAT WORKER SENT {} MEANWHILE", took, beat::session::report().accepted - sent); }
        answer
    }

    fn act(&mut self, command: session::Command<'_>, admitted: Time, initiator: &str, reason: &str) -> Option<session::Final> {
        use session::{Failure, Final};
        let session::Command { id, action, program, payload, .. } = command;
        // The command's own budget, else the server's default for its kind (services 180 s, screenshots 30 s).
        // `deploy` in its MIND form: a fixed 600 s (contract 1.5, `mind-package-1`).
        let default = match action { "start_service" | "stop_service" | "restart_service" => 180, "screenshot" => 30, "update_agent" => UPDATE_S, "deploy" => PACKAGE_S, _ => ACTION_S };
        let budget = if payload.trim_start().starts_with('{') { self.parsed(payload.as_bytes(), wire::timeout_seconds).ok().flatten() } else { None }.unwrap_or(default);
        let o = origin(id, initiator, reason, budget);
        let service = |a| {
            // The server names a program; on MIND Core a program the owner's policy lets be controlled is a boot service.
            let r = gateway::service_control(GATEWAY, &o, program, a);
            match r { Ok(Ok(_)) => Final::Completed, Ok(Err(e)) => Final::Failed(failure(e)), Err(_) => Final::Failed(Failure::Unsupported) }
        };
        Some(match action {
            "collect_file" => self.collect_file(id, payload, &o),
            "deliver_file" => self.deliver_file(id, payload, &o),
            "deploy" => self.deploy(id, payload, &o),
            "update_agent" => self.update_agent(command, admitted, &o),
            "reboot" => self.native_reboot(id, program, payload, initiator, reason),
            "direct_v1" => self.direct_operation(id, payload, &o),
            // A LAN session (750-EFF-0050): many local operations for N minutes under one admission.
            "direct_session_v1" => self.direct_session(id, initiator, reason),
            "collect_logs" => self.collect_logs(id, payload, &o),
            "cancel_command" => self.cancel_command(id, payload),
            "screenshot" => {
                let opened = gateway::open_screen(GATEWAY, &o);
                self.capture(id, opened, Artifact::Screen, "screenshot.png", &o)
            }
            // The server's `exec` with the command `reboot`: the gateway's restart, under the owner's `reboot on`.
            "exec_v1" => {
                let command = self.parsed(payload.as_bytes(), |v| wire::exec_command(v).map(String::from)).ok()?;
                // The server's health check runs its program's health command, `health` for MIND (750-EFF-0022).
                if command.trim() == "health" { return Some(self.health(id)); }
                if command.trim() == "update check" { return Some(self.check_channel(id, &o)); }
                // panelgrid's controls (100005-EFF-0049, for 100005-MOB-0078): one line handed to the bench program.
                if let Some(line) = command.trim().strip_prefix("panelgrid ") { return Some(self.bench(id, line.trim(), &o)); }
                if command.trim() != "reboot" { return None; }
                match gateway::reboot(GATEWAY, &o, REBOOT_DELAY_MS) {
                    Ok(Ok(())) => {
                        mind::println!("EFFECTOR: {}: THE MACHINE RESTARTS IN {} S", id, REBOOT_DELAY_MS / 1000);
                        self.restart_at = Some(now() + REBOOT_DELAY_MS as usize);
                        Final::Completed
                    }
                    Ok(Err(e)) => Final::Failed(failure(e)),
                    Err(_) => Final::Failed(Failure::Unsupported),
                }
            }
            "start_service" => service(gateway::ServiceAction::Start),
            "stop_service" => service(gateway::ServiceAction::Stop),
            "restart_service" => service(gateway::ServiceAction::Restart),
            _ => return None,
        })
    }

    /// No command arguments or download handles cross the gateway on this path.
    #[inline(never)]
    fn check_channel(&mut self, id: &str, o: &gateway::Origin) -> session::Final {
        use gateway::Error as E;
        match gateway::update_check(GATEWAY, o, false) {
            Ok(Ok(r)) if !r.staged && !r.restarting && r.offered == 0 =>
                self.update_answer(id, 0, &alloc::format!("running {}: no newer release", r.running), ""),
            Ok(Ok(r)) if !r.staged && !r.restarting && r.offered > r.running =>
                self.update_answer(id, 0, &alloc::format!("running {}: verified offer {}, not staged", r.running, r.offered), ""),
            Ok(Err(E::NotFound)) => self.update_answer(id, 1, "no owner source configured", "no-source"),
            Ok(Err(E::Io)) => self.update_answer(id, 1, "channel unavailable", "io"),
            Ok(Err(e)) => self.update_answer(id, 1, "update check refused", reason(e)),
            _ => self.update_answer(id, 1, "no valid update report", "unsupported"),
        }
    }

    /// The server's `cancel_command` (750-EFF-0052): the command it names, if it runs here. A measurement ends at its
    /// next step and answers `cancelled`; an update applied and waiting for its restart cannot be undone (`busy`). Any
    /// other ran within one poll and is answered already, or never came: `error:command_not_found`, as the Linux agent
    /// says it, so the server closes it as cancelled itself.
    #[inline(never)]
    fn cancel_command(&mut self, id: &str, payload: &str) -> session::Final {
        use session::{Failure, Final};
        let target = payload.trim();
        if target.is_empty() || target == id { return Final::Failed(Failure::Malformed); }
        if let Some(r) = self.running.as_mut().filter(|r| r.id == target) {
            r.bench.cancel();
            mind::println!("EFFECTOR: {}: {} performance_measure ENDS AT ITS NEXT STEP", id, target);
            return Final::Completed;
        }
        if self.update.as_ref().is_some_and(|u| u.pending.id == target) {
            mind::println!("EFFECTOR: {}: {} IS APPLIED AND WAITS FOR ITS RESTART: NOT CANCELLED", id, target);
            return Final::Failed(Failure::Busy);
        }
        mind::println!("EFFECTOR: {}: {} DOES NOT RUN HERE", id, target);
        if self.keep_result(id, NOT_RUNNING.as_bytes()) { Final::Reported } else { Final::Failed(Failure::Io) }
    }

    // A failed journal leaves no result file to trust. Construct the native ACK in memory.
    #[inline(never)]
    fn recovery_reboot(&mut self, session: &mut Session, cmd: session::Command<'_>, initiator: &str, reason: &str) {
        let allowed = wire::boot_id_valid(&self.boot_id) && matches!(gateway::reboot_allowed(GATEWAY), Ok(true));
        let mut result = [0u8; 256];
        let json = if allowed { wire::reboot_result(&mut result, "accepted", &self.boot_id, "") }
            else { wire::reboot_result(&mut result, "denied", "", "reboot not allowed by the owner") };
        let Some(json) = json.ok().and_then(|v| core::str::from_utf8(v).ok()) else { return };
        let mut buf = [0u8; 512];
        let Ok(body) = wire::ack(&mut buf, cmd.id, json) else { return };
        let taken = self.request(Method::Post, "/api/commands/ack", "", Some(body)) == Some(200) && self.answer(wire::ok_answer).is_ok();
        mind::println!("EFFECTOR: {}: RECOVERY REBOOT ALLOWED {} ACK TAKEN {}", cmd.id, allowed, taken);
        if allowed && taken {
            let r = RebootAfter { id: String::from(cmd.id), initiator: String::from(initiator), reason: String::from(reason) };
            if session.recovery_ack(&cmd, time(), Outcome::Accepted) { self.native_restart(r); }
            else { self.restart_failed(&r, "restart no longer admissible after ACK"); }
        }
    }

    /// The server's native `reboot` (contract 1.6, 750-EFF-0044). Refused unless the program field is empty, this boot
    /// has an ID and the owner's policy allows a restart now; else answered `accepted` with this boot's ID, and the
    /// gateway is asked only once that answer's ACK is taken (`ack_step`). No `completed` follows: the server completes
    /// the operation when this agent's heartbeat names a new boot ID.
    #[inline(never)]
    fn native_reboot(&mut self, id: &str, program: &str, payload: &str, initiator: &str, reason: &str) -> session::Final {
        use session::{Failure, Final};
        let allowed = program.is_empty() && payload.is_empty() && wire::boot_id_valid(&self.boot_id) && matches!(gateway::reboot_allowed(GATEWAY), Ok(true));
        let mut buf = [0u8; 256];
        let json = if allowed { wire::reboot_result(&mut buf, "accepted", &self.boot_id, "") } else { wire::reboot_result(&mut buf, "denied", "", "reboot not allowed by the owner") };
        let Ok(json) = json else { return Final::Failed(Failure::Io) };
        if !self.keep_result(id, json) { return Final::Failed(Failure::Io); }
        if allowed {
            mind::println!("EFFECTOR: {}: reboot ACCEPTED IN BOOT {}: THE RESTART WAITS FOR THIS ANSWER'S ACK", id, self.boot_id);
            self.reboot_after = Some(RebootAfter { id: String::from(id), initiator: String::from(initiator), reason: String::from(reason) });
        } else {
            mind::println!("EFFECTOR: {}: reboot DENIED: {}", id, if self.boot_id.is_empty() { "NO BOOT ID" } else { "NOT ALLOWED BY THE OWNER'S POLICY" });
        }
        Final::Reported
    }

    /// The restart of a native `reboot` whose `accepted` the server took: the gateway admits it again under the policy
    /// and asks init; a refusal is sent as the command's `failed` answer, outside the journal, which already holds it done.
    #[inline(never)]
    fn native_restart(&mut self, r: RebootAfter) {
        let o = origin(&r.id, &r.initiator, &r.reason, ACTION_S);
        let why = match gateway::reboot(GATEWAY, &o, 0) {
            Ok(Ok(())) => {
                mind::println!("EFFECTOR: {}: INIT ACCEPTED THE RESTART (BOOT {})", r.id, self.boot_id);
                self.restart_at = Some(now());
                return;
            }
            Ok(Err(e)) => alloc::format!("orderly restart refused: {:?}", e),
            Err(_) => String::from("orderly restart refused: no gateway"),
        };
        self.restart_failed(&r, &why);
    }

    #[inline(never)]
    fn restart_failed(&mut self, r: &RebootAfter, why: &str) {
        let mut result = [0u8; 256];
        let mut body = [0u8; 512];
        let Ok(result) = wire::reboot_result(&mut result, "failed", "", &why) else { return };
        let Ok(result) = core::str::from_utf8(result) else { return };
        let Ok(body) = wire::ack(&mut body, &r.id, result) else { return };
        let body = body.to_vec();
        let taken = self.request(Method::Post, "/api/commands/ack", "", Some(&body)) == Some(200) && self.answer(wire::ok_answer).is_ok();
        mind::println!("EFFECTOR: {}: reboot FAILED ({}), {}", r.id, why, if taken { "ANSWERED" } else { "NOT ANSWERED" });
    }

    /// A bench line (100005-EFF-0049): the server's `exec` of `panelgrid <line>` handed through the gateway, under the
    /// owner's `bench on`, to the bench program (panelgrid), and its one-line answer back: exit 0 for `OK …`, 1 for a
    /// refusal. The program's `--session` and `--seq` make a repeated line safe; a redelivered command gets this saved
    /// answer, the line not handed again.
    #[inline(never)]
    fn bench(&mut self, id: &str, line: &str, o: &gateway::Origin) -> session::Final {
        use session::{Failure, Final};
        let put = match gateway::bench_put(GATEWAY, o, line) {
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return Final::Failed(failure(e)),
            Err(_) => return Final::Failed(Failure::Unsupported),
        };
        let until = now() + 35_000;
        let answer = loop {
            match gateway::bench_result(GATEWAY, put) {
                Ok(Ok(a)) => break Ok(String::from(a.as_str())),
                Ok(Err(gateway::Error::Busy)) if now() < until => { mind::time::sleep(50); }
                Ok(Err(e)) => break Err(e),
                Err(_) => break Err(gateway::Error::Io),
            }
        };
        let answer = match answer {
            Ok(a) => a,
            Err(gateway::Error::Expired) => { mind::println!("EFFECTOR: {}: panelgrid DID NOT ANSWER IN 30 S", id); return Final::Failed(Failure::Expired); }
            Err(e) => return Final::Failed(failure(e)),
        };
        let ok = answer.starts_with("OK");
        let mut buf = [0u8; 1024];
        let kept = wire::exec_result(&mut buf, if ok { 0 } else { 1 }, &answer, if ok { "" } else { "refused by panelgrid" }).ok().is_some_and(|json| self.keep_result(id, json));
        mind::println!("EFFECTOR: {}: panelgrid {}", id, answer);
        if kept { Final::Reported } else { Final::Failed(Failure::Io) }
    }

    /// The health check (750-EFF-0022), from the gateway's status: healthy when the owner's policy is loaded and no boot
    /// service is quarantined; otherwise `failed`, exit status 1, naming why. Kept until the server takes it.
    #[inline(never)]
    fn health(&mut self, id: &str) -> session::Final {
        use session::{Failure, Final};
        let Some((healthy, line)) = health_line() else { return Final::Failed(Failure::Unsupported) };
        let mut buf = [0u8; 1024];
        let kept = wire::exec_result(&mut buf, if healthy { 0 } else { 1 }, &line, "exit status 1").ok().is_some_and(|json| self.keep_result(id, json));
        mind::println!("EFFECTOR: {}: {}", id, line);
        if kept { Final::Reported } else { Final::Failed(Failure::Io) }
    }

    /// `collect_logs`: `ring` (the system log) and `boot` (the last boot's log) through `open-log`, any other path
    /// through `open-file`; the text goes back inline, as the other agents' logs do.
    #[inline(never)]
    fn collect_logs(&mut self, id: &str, payload: &str, o: &gateway::Origin) -> session::Final {
        let path = if payload.trim_start().starts_with('{') {
            match self.parsed(payload.as_bytes(), |v| wire::log_path(v).map(String::from)) { Ok(p) => p, Err(_) => return session::Final::Failed(session::Failure::Malformed) }
        } else { String::from(payload.trim()) };
        // Startup can have rolled out of the live ring. This marker grants no access to it.
        if let Some(boot) = wire::ring_boot_id(&path, &self.boot_id) {
            mind::println!("EFFECTOR: BOOT ID {} (NATIVE CONTRACT {})", boot, wire::NATIVE_CONTRACT);
        }
        let (opened, name) = match path.as_str() {
            "ring" | "boot" => (gateway::open_log(GATEWAY, o, &path), alloc::format!("{}.log", path)),
            p => (gateway::open_file(GATEWAY, o, p), String::from(p.rsplit(['/', ':']).next().unwrap_or("collected.log"))),
        };
        self.capture(id, opened, Artifact::Log, &name, o)
    }

    /// An opened transfer kept as the answer's artifact, then closed.
    fn capture(&mut self, id: &str, opened: mind::sys::Result<core::result::Result<gateway::Transfer, gateway::Error>>, kind: Artifact, name: &str, o: &gateway::Origin) -> session::Final {
        use session::{Failure, Final};
        let opened = match opened {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => { mind::println!("EFFECTOR: {}: THE GATEWAY ANSWERED {:?}", id, e); return Final::Failed(failure(e)) }
            Err(e) => { mind::println!("EFFECTOR: {}: NO ANSWER FROM THE GATEWAY: {:?}", id, e); return Final::Failed(Failure::Unsupported) }
        };
        // The run time's end in Unix seconds, so that it holds across a restart: an answer later than it goes without
        // its artifact (750-EFF-0025).
        let ends_unix = server_unix().map_or(0, |t| t + o.deadline_ms.saturating_sub(now() as u64) / 1000);
        let kept = self.keep(id, &opened, name, ends_unix);
        if let Err(f) = kept { mind::println!("EFFECTOR: {}: {} BYTES NOT KEPT: {}", id, opened.size, f.name()); }
        let _ = gateway::close(GATEWAY, opened.handle);
        match kept { Ok(()) => Final::Captured(kind), Err(f) => Final::Failed(f) }
    }

    /// Copies an open transfer into the private `artifact` file, after a header line naming the command, checking the
    /// SHA-256 the gateway announced: it stays there until its answer is acknowledged.
    #[inline(never)]
    fn keep(&mut self, id: &str, t: &gateway::Transfer, name: &str, ends_unix: u64) -> Result<(), session::Failure> {
        use session::Failure;
        if t.size > INLINE_MAX { return Err(Failure::Bounds); }
        let name: String = name.chars().filter(|c| c.is_ascii_graphic() && *c != '"' && *c != '\\').take(64).collect();
        let header = alloc::format!("{} {} {} {} {} {}\n", id, t.size, t.sha256.as_str(), t.truncated as u8, if name.is_empty() { "artifact" } else { &name }, ends_unix);
        let mut file = File::open_mode(&self.path("artifact"), MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE).map_err(|_| Failure::Io)?;
        file.write_at(0, header.as_bytes()).map_err(|_| Failure::Io)?;
        let mut piece = alloc::vec![0u8; PIECE];
        let mut hash = effector::sha256::Sha256::new();
        let mut offset = 0u64;
        while offset < t.size {
            let n = match gateway::read(GATEWAY, t.handle, offset, &mut piece) {
                Ok(Ok(0)) | Err(_) => return Err(Failure::Io),
                Ok(Ok(n)) => n,
                Ok(Err(e)) => return Err(failure(e)),
            };
            hash.update(&piece[..n]);
            if file.write_at(header.len() + offset as usize, &piece[..n]).ok() != Some(n) { return Err(Failure::Io); }
            offset += n as u64;
        }
        let digest = hash.finish();
        let hex: String = digest.iter().map(|b| alloc::format!("{:02x}", b)).collect();
        if hex != t.sha256.as_str() { return Err(Failure::Digest); }
        file.flush().map_err(|_| Failure::Io)
    }

    /// `deliver_file`: the bytes downloaded from `/api/commands/file` straight into the gateway, which checks their size
    /// and SHA-256 before the file takes its name under the policy's delivery root (750-KRN-0120).
    #[inline(never)]
    fn deliver_file(&mut self, id: &str, payload: &str, o: &gateway::Origin) -> session::Final {
        use session::{Failure, Final};
        let Ok((path, size, sha256, overwrite)) = self.parsed(payload.as_bytes(), |v| wire::deliver(v).map(|d| (String::from(d.path), d.size, String::from(d.sha256), d.overwrite))) else {
            return Final::Failed(Failure::Malformed);
        };
        let handle = match gateway::deliver_begin(GATEWAY, o, &path, size, &sha256, overwrite) {
            Ok(Ok(h)) => h,
            Ok(Err(e)) => return Final::Failed(failure(e)),
            Err(_) => return Final::Failed(Failure::Unsupported),
        };
        let result = self.download(id, size, handle, o.deadline_ms);
        match result.and_then(|()| match gateway::deliver_commit(GATEWAY, handle) { Ok(Ok(d)) => Ok(d), Ok(Err(e)) => Err(failure(e)), Err(_) => Err(Failure::Io) }) {
            Ok(d) => {
                // The answer names the file as the gateway read it back (750-EFF-0021); delivered either way.
                let stdout = alloc::format!("delivered {} {} {}", d.path.as_str(), d.size, d.sha256.as_str());
                let mut buf = [0u8; 1024];
                let kept = wire::completed_result(&mut buf, &stdout).ok().is_some_and(|json| self.keep_result(id, json));
                if kept { Final::Reported } else { Final::Completed }
            }
            Err(f) => { let _ = gateway::close(GATEWAY, handle); Final::Failed(f) }
        }
    }

    /// The command's file from `/api/commands/file`, written into the gateway's incoming transfer `handle` in its pieces,
    /// in order; more than `size` bytes is `digest`.
    #[inline(never)]
    fn download(&mut self, id: &str, size: u64, handle: u32, deadline: u64) -> Result<(), session::Failure> {
        let query = alloc::format!("?agent_id={}&command_id={}", self.agent_id, id);
        self.fetch_into("/api/commands/file", &query, size, handle, deadline)
    }

    /// Resumes only from gateway-confirmed bytes, with the original execution deadline and a whole-file digest at commit.
    #[inline(never)]
    fn fetch_into(&mut self, route: &str, query: &str, size: u64, handle: u32, deadline: u64) -> Result<(), session::Failure> {
        let result = incoming::run(&mut Incoming { agent: self, route, query, handle }, size, deadline);
        if workers::stop_marked().is_some() { self.stop_now(None); }
        result.map_err(|f| {
            mind::println!("EFFECTOR: DOWNLOAD {} FAILED {:?} AT {}/{} AFTER {} CONNECTIONS: {:?}", route, f.error.phase, f.offset, size, f.attempts, f.error.cause);
            f.error.failure()
        })
    }

    /// `deploy` in its MIND form (750-EFF-0008, contract 1.5 `mind-package-1`): the archive from
    /// `/api/deployment/download/{id}` straight into the gateway, which checks its size and SHA-256, then the package's
    /// signature, version and files, and installs or removes it under `data/apps/`. The outcome goes to the server's
    /// `/api/deployment/result` first, then in the ACK; both say the same.
    #[inline(never)]
    fn deploy(&mut self, id: &str, payload: &str, o: &gateway::Origin) -> session::Final {
        use session::{Failure, Final};
        let started = server_unix().unwrap_or(0);
        let Some(p) = wire::package(payload) else {
            mind::println!("EFFECTOR: DEPLOY {} REFUSED: NOT mind-package-1", id);
            return Final::Failed(Failure::Unsupported);
        };
        let action = match p.operation { "install" => gateway::PackageAction::Install, "reinstall" => gateway::PackageAction::Reinstall, _ => gateway::PackageAction::Uninstall };
        let (package_id, operation) = (String::from(p.id), String::from(p.operation));
        let done = (|| {
            let handle = match gateway::package_begin(GATEWAY, o, action, p.size, p.sha256) {
                Ok(Ok(h)) => h, Ok(Err(e)) => return Err(package_failure(e)), Err(_) => return Err(Failure::Unsupported),
            };
            let route = alloc::format!("/api/deployment/download/{}", package_id);
            if let Err(f) = self.fetch_into(&route, "", p.size, handle, o.deadline_ms) { let _ = gateway::close(GATEWAY, handle); return Err(f); }
            match gateway::package_commit(GATEWAY, handle) {
                Ok(Ok(r)) => Ok(r),
                Ok(Err(e)) => Err(package_failure(e)),
                Err(e) => { mind::println!("EFFECTOR: THE GATEWAY DID NOT ANSWER THE PACKAGE'S COMMIT: {:?}", e); Err(Failure::Io) }
            }
        })();
        let line = match &done {
            Ok(r) if operation == "deinstall" => alloc::format!("removed {} {}", r.name.as_str(), if r.previous.as_str().is_empty() { "none" } else { r.previous.as_str() }),
            Ok(r) => alloc::format!("installed {} {} {} {} {}", r.name.as_str(), r.version.as_str(), r.arch.as_str(), r.files, r.manifest.as_str()),
            Err(f) => alloc::format!("refused {}: {}", f.name(), refusal_text(*f)),
        };
        mind::println!("EFFECTOR: DEPLOY {} {} {}: {}", id, operation, package_id, line);
        // The server's DeploymentResult, then the ACK (contract 1.5, section 3).
        let mut buf = [0u8; 2048];
        let d = wire::Deployed { agent_id: &self.agent_id, package_id: &package_id, operation: &operation, success: done.is_ok(), stdout: &line, started, finished: server_unix().unwrap_or(0) };
        match wire::deployment_result(&mut buf, &d).map(|b| b.to_vec()) {
            Ok(body) => match self.request(Method::Post, "/api/deployment/result", "", Some(&body)) {
                Some(200) if self.answer(wire::ok_answer).is_ok() => {}
                status => mind::println!("EFFECTOR: DEPLOYMENT RESULT OF {} ANSWERED {:?}", id, status),
            },
            Err(e) => mind::println!("EFFECTOR: DEPLOYMENT RESULT OF {} NOT WRITTEN: {:?}", id, e),
        }
        match done {
            Ok(_) => {
                let mut buf = [0u8; 1024];
                let kept = wire::completed_result(&mut buf, &line).ok().is_some_and(|json| self.keep_result(id, json));
                if kept { Final::Reported } else { Final::Completed }
            }
            Err(f) => Final::Failed(f),
        }
    }

    /// `update_agent` (751-EFF-0023): a developer's release bundle downloaded straight into the gateway, which streams it
    /// to the updater under the policy's `update apply`; the updater refuses it unless the owner's `remote-update` is on,
    /// before a byte is downloaded. Once staged, the command is kept in the private `update` file and the release applied:
    /// the machine restarts, and `update_step` answers after it. Only what ends before the restart is answered here.
    #[inline(never)]
    fn update_agent(&mut self, command: session::Command<'_>, admitted: Time, o: &gateway::Origin) -> session::Final {
        use session::{Failure, Final};
        let session::Command { id, payload, .. } = command;
        // A live boot keeps nothing across the restart an update asks for: its answer would be lost (205-EFF-0042).
        if self.volatile {
            mind::println!("EFFECTOR: {}: NO UPDATE ON A LIVE BOOT: THE STATE IS VOLATILE, AND THE ANSWER WOULD NOT OUTLIVE THE RESTART", id);
            return Final::Failed(Failure::Unsupported);
        }
        let Ok((size, sha256, version, tries)) = self.parsed(payload.as_bytes(), |v| wire::update(v).map(|u| (u.size, String::from(u.sha256), u.version, u.tries))) else {
            return Final::Failed(Failure::Malformed);
        };
        let handle = match gateway::update_begin(GATEWAY, o, size, &sha256) {
            Ok(Ok(h)) => h,
            Ok(Err(e)) => { mind::println!("EFFECTOR: {}: THE UPDATE REFUSED: {}", id, reason(e)); return Final::Failed(failure(e)) }
            Err(_) => return Final::Failed(Failure::Unsupported),
        };
        mind::println!("EFFECTOR: {}: A RELEASE OF {} BYTES TO THE UPDATER", id, size);
        if let Err(f) = self.download(id, size, handle, o.deadline_ms) { let _ = gateway::close(GATEWAY, handle); return Final::Failed(f); }
        let staged = match gateway::update_commit(GATEWAY, handle) {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => return self.update_answer(id, 1, &alloc::format!("not staged: {}", reason(e)), reason(e)),
            Err(_) => return Final::Failed(Failure::Io),
        };
        if version.is_some_and(|v| v != staged) {
            return self.update_answer(id, 1, &alloc::format!("staged version {}, not the {} the command names: not applied", staged, version.unwrap_or(0)), "version");
        }
        let running = self.updater_state().map_or(0, |s| s.running);
        let boot_unix = mind::rtc::unix_time().map(|t| t.saturating_sub(now() as u64 / 1000));
        let pending = update::Pending::new(command, admitted, now() as u64, boot_unix, running, staged);
        // Kept and flushed before the apply: the restart leaves no time after it.
        let kept = update::write(&pending).is_some_and(|text| {
            File::open_mode(&self.path("update"), MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE).and_then(|mut f| { f.write_at(0, text.as_bytes())?; f.flush() }).is_ok()
        });
        if !kept { return self.update_answer(id, 1, &alloc::format!("version {} staged, not applied: the command could not be kept across the restart", staged), "io"); }
        mind::println!("EFFECTOR: {}: VERSION {} STAGED; APPLIED WITH {} TRIES: THE MACHINE RESTARTS", id, staged, tries);
        // The server hears of the restart before it comes (750-EFF-0006): the apply restarts the machine at once.
        self.last_heartbeat();
        let applied = gateway::update_apply(GATEWAY, o, tries);
        if let Ok(Err(e)) = applied {
            let _ = fs::remove(&self.path("update"));
            return self.update_answer(id, 1, &alloc::format!("version {} staged, not applied: {}", staged, reason(e)), reason(e));
        }
        // Accepted (or the gateway went down with the machine): the restart comes now.
        let until = now() + RESTART_WAIT_MS;
        while now() < until { mind::time::sleep(500); }
        let _ = fs::remove(&self.path("update"));
        self.update_answer(id, 1, &alloc::format!("the restart did not come: version {} stays staged", staged), "restart")
    }

    /// The updater's word on the last trial (801-EFF-0029): a refused one it fell back from is reported in each heartbeat's
    /// `update`, until the updater confirms a trial and forgets it.
    fn look_at_updates(&mut self) {
        if mind::dev::cap_info(SLOT_GATEWAY).0 != CAP_KIND_ENDPOINT { return; }
        let Some(u) = self.updater_state() else { return };
        let failure = u.failure.as_str();
        let line = if wire::fallback(failure).is_some() { String::from(failure) } else { String::new() };
        if line != self.fallback {
            if !line.is_empty() { mind::println!("EFFECTOR: A FALLBACK, REPORTED TO THE SERVER: {}", line); }
            self.fallback = line;
        }
    }

    /// Tells `init` how far the way to the server got (`init.wit` 1.13 `agent-step`): a trial is confirmed on `accepted`,
    /// and any other step is its reason if refused (801's S1 and S2, 801-KRN-0242). Said only when it changes; once
    /// accepted, an update waiting for its confirmation counts from now (801-EFF-0031).
    fn tell_init(&mut self, step: init::AgentStep, detail: &str) {
        if self.step == Some(step) { return; }
        if mind::dev::cap_info(SLOT_LIFECYCLE).0 != CAP_KIND_ENDPOINT { return; }
        let mut end = detail.len().min(64);
        while !detail.is_char_boundary(end) { end -= 1; }
        let accepted = trial_journal::notice(&mut self.step, step, || {
            match mind::idl::wire::with_timeout(200, || init::agent_step(Endpoint(SLOT_LIFECYCLE), step, &detail[..end])) {
                Ok(Ok(())) => true,
                other => { mind::println!("EFFECTOR: init WAS NOT TOLD {:?}: {:?}", step, other.map_err(|_| ())); false }
            }
        });
        if accepted && step == init::AgentStep::Accepted { if let Some(u) = self.update.as_mut() { u.since = now(); } }
    }

    /// One heartbeat saying `shutting_down`, before a restart the agent knows of; then no heartbeat or poll until the
    /// restart, or `QUIET_MS` if it does not come (750-EFF-0006).
    fn last_heartbeat(&mut self) {
        // The connection may have closed while the agent worked (an update's staging takes minutes on a slow machine):
        // a failed try drops it, and the next opens a new one.
        if !beat::session::quiet() { self.end_beat_on_the_way(); }
        let mut outcome = Outcome::Retry;
        for _ in 0..3 {
            outcome = self.heartbeat(true, None);
            if outcome != Outcome::Retry { break; }
        }
        mind::println!("EFFECTOR: THE MACHINE RESTARTS: SHUTTING_DOWN SENT ({:?})", outcome);
        self.quiet_until = now() + QUIET_MS;
    }

    /// An update's answer, kept in the private `result` file until it is acknowledged.
    fn update_answer(&mut self, id: &str, exit_code: u64, stdout: &str, error: &str) -> session::Final {
        mind::println!("EFFECTOR: {}: {}", id, stdout);
        let mut buf = [0u8; 1024];
        let kept = wire::exec_result(&mut buf, exit_code, stdout, error).ok().is_some_and(|json| self.keep_result(id, json));
        if kept { session::Final::Reported } else { session::Final::Failed(session::Failure::Io) }
    }

    /// After the restart an update asked for: its command answered from the updater's view once that settles, when no
    /// older answer waits; journaled before its ACK, then its file removed.
    #[inline(never)]
    fn update_step(&mut self, session: &mut Session) {
        if self.journal_gate.held() { return; }
        {
            let Some(u) = self.update.as_mut() else { return };
            if now() < u.look_at || session.busy() { return; }
            u.look_at = now() + UPDATE_LOOK_MS;
        }
        let state = self.updater_state();
        let Some(u) = self.update.as_mut() else { return };
        let view = state.as_ref().filter(|s| s.slot != 0 || s.running != 0).map(|s| update::View {
            slot: s.slot, trial: s.trial, running: s.running, recorded: s.recorded, confirmed: s.confirmed, staged: s.staged, failure: s.failure.as_str(),
        });
        // init's word on this boot (801-EFF-0034): the updater's lag is counted from its confirmation.
        let trial = match init::boot(Endpoint(SLOT_LIFECYCLE)) { Ok(Ok(b)) => Some(update::trial(b.trial, b.deciding, b.confirmed)), _ => None };
        if trial == Some(update::Trial::Confirmed) && u.confirmed_at.is_none() { u.confirmed_at = Some(now()); }
        if trial != u.trial {
            let said = match trial {
                Some(update::Trial::Deciding) => "THE TRIAL IS DECIDING: NO ANSWER, NOTHING KEPT CHANGES", Some(update::Trial::Confirmed) => "THE TRIAL IS CONFIRMED",
                Some(update::Trial::Refused) => "THE TRIAL IS REFUSED: THE SLOT BEFORE ANSWERS", Some(update::Trial::NoTrial) => "NO TRIAL", None => "NOTHING",
            };
            mind::println!("EFFECTOR: THE KEPT UPDATE {}: init SAYS {}", u.pending.id, said);
            u.trial = trial;
        }
        let verdict = update::verdict(&u.pending, u.restarted, view.as_ref(), trial, (now() - u.confirmed_at.unwrap_or(u.since)) as u64);
        let update::Verdict::Answer { exit_code, stdout, error } = verdict else { return };
        let u = self.update.take().unwrap();
        let p = &u.pending;
        let answer = self.update_answer(&p.id, exit_code, &stdout, error);
        // Received before the restart: its term in the server's queue is judged at that time.
        let received = Time { monotonic_ms: now() as u64, unix_seconds: p.received_unix.or(server_unix()) };
        let command = session::Command { id: &p.id, agent_id: &p.agent_id, action: &p.action, program: &p.program, payload: &p.payload, expires_unix: p.expires_unix };
        let received = session.receive_with(command, received, answer);
        let durable = matches!(received, Ok(Accepted::Store(_)) | Ok(Accepted::Replay));
        self.keep_answer(session, received, &p.id, &p.action);
        if durable { let _ = fs::remove(&self.path("update")); }
    }

    fn trial_journal_step(&mut self, session: &mut Session) {
        if session.stopping() || cut_short() { return; }
        if !self.journal_gate.check_due(now() as u64) { return; }
        let trial = mind::idl::wire::with_timeout(200, || init::boot(Endpoint(SLOT_LIFECYCLE))).ok().and_then(Result::ok)
            .map(|b| update::trial(b.trial, b.deciding, b.confirmed));
        match self.journal_gate.observe(trial, &mut JournalFiles { dir: &self.dir }, session) {
            Ok(true) => { mind::println!("EFFECTOR: TRIAL CONFIRMED: JOURNAL COMPACTED, SAVED ANSWERS RESUME"); session.wake(now() as u64); }
            Ok(false) => {}
            Err(e) => mind::println!("EFFECTOR: TRIAL CONFIRMED BUT JOURNAL MAINTENANCE FAILED: {:?}; COMMANDS AND ACKS STILL HELD", e),
        }
    }

    /// One telemetry sample (750-EFF-0014): the gateway's counters and the network cards, rates against the last one.
    #[inline(never)]
    fn telemetry(&mut self) {
        if mind::dev::cap_info(SLOT_GATEWAY).0 != CAP_KIND_ENDPOINT { return; }
        self.look_at_updates();
        let s = match gateway::sample(GATEWAY) { Ok(s) => s, Err(e) => return self.no_telemetry(alloc::format!("NO SAMPLE FROM THE GATEWAY: {:?}", e)) };
        // Without the system monitor there is no processor count, which the server requires.
        // The machine's name as `sysmon` answers it (750-EFF-0018): a name set by the shell's `hostname` is reported from
        // the next heartbeat; with none set (`mindcore`) the agent's own stands.
        let named = s.hostname.as_str();
        let name = if named.is_empty() || named == "mindcore" { self.own_hostname.as_str() } else { named };
        if name != self.hostname {
            mind::println!("EFFECTOR: HOSTNAME {} ({})", name, if name == named { "THE MACHINE'S NAME" } else { "THE AGENT'S OWN" });
            self.hostname = String::from(name);
        }
        if s.cpus == 0 { return self.no_telemetry(String::from("THE GATEWAY COUNTS NO PROCESSORS")); }
        let Some(unix) = server_unix() else { return self.no_telemetry(String::from("NO CLOCK")) };
        let state = |st: gateway::ServiceState| match st {
            gateway::ServiceState::Running => "running", gateway::ServiceState::Stopped => "stopped",
            gateway::ServiceState::Quarantined => "quarantined", gateway::ServiceState::Absent => "not_found",
        };
        let counters = telemetry::Counters {
            cpus: s.cpus, busy_ns: s.busy_ns, idle_ns: s.idle_ns, uptime_ms: s.uptime_ms, memory_total: s.memory_total, memory_free: s.memory_free,
            services: s.services.as_slice().iter().map(|l| telemetry::Load { name: String::from(l.name.as_str()), state: state(l.state), pid: l.pid, run_ns: l.run_ns, started_ns: l.started_ns, memory: l.memory }).collect(),
            volumes: s.volumes.as_slice().iter().map(|v| telemetry::Space { name: String::from(v.name.as_str()), bytes: v.bytes, free: v.free }).collect(),
        };
        let cards = cards();
        let mut stamp = [0u8; 20];
        let sampled_at = String::from(wire::rfc3339_utc(unix, &mut stamp));
        let sample_id = alloc::format!("s{}-{}", unix, s.uptime_ms);
        let id = telemetry::Identity { sample_id: &sample_id, sampled_at: &sampled_at, cpu_model: &self.cpu_model, arch: wire::arch(), executed: self.executed, executed_total: self.executed_total };
        let mut buf = alloc::vec![0u8; telemetry::BODY_MAX];
        let Ok(body) = telemetry::sample(&mut buf, &counters, self.last.as_ref(), &cards, &id) else { mind::println!("EFFECTOR: TELEMETRY OVER {} BYTES", telemetry::BODY_MAX); return };
        let body = body.to_vec();
        self.last = Some(counters);
        // One line when what the server answers changes, not one every 30 s; a lost connection says so itself.
        let Some(status) = self.request(Method::Post, "/api/telemetry", "", Some(&body)) else { return };
        if self.telemetry_said != Some(status) {
            if status == 204 { mind::println!("EFFECTOR: TELEMETRY SENT ({} BYTES), EVERY {} S", body.len(), telemetry::PERIOD_MS / 1000); }
            else { mind::println!("EFFECTOR: TELEMETRY ANSWERED {}", status); }
            self.telemetry_said = Some(status);
        }
    }

    /// Why no telemetry is sent, once until it is sent again.
    fn no_telemetry(&mut self, why: String) {
        if self.telemetry_said != Some(0) { mind::println!("EFFECTOR: TELEMETRY NOT SENT: {}", why); self.telemetry_said = Some(0); }
    }

    fn path(&self, name: &str) -> String { let mut p = self.dir.clone(); p.push('/'); p.push_str(name); p }
}

/// The network cards as the session's grant sees them (`socket.wit` 2.5: a grant may ask `interfaces` and `cards`).
fn cards() -> Vec<telemetry::Card> {
    let network = Endpoint(SLOT_NETWORK);
    let Ok(Ok(cards)) = socket::cards(network) else { return Vec::new() };
    let interfaces = socket::interfaces(network).ok().and_then(|r| r.ok());
    cards.as_slice().iter().filter(|c| c.present).map(|c| {
        let i = interfaces.as_ref().and_then(|l| l.as_slice().iter().find(|i| i.card == c.card).copied());
        telemetry::Card { card: c.card, wireless: c.kind == socket::CardKind::Wireless, up: c.up, mac: i.map_or(0, |i| i.mac), address: i.map_or(0, |i| i.address) }
    }).collect()
}

/// The processor's name as it gives it (x86's CPUID brand string); empty where user code cannot read it.
fn cpu_model() -> String {
    #[cfg(target_arch = "x86_64")]
    {
        #[allow(unused_unsafe)]
        let leaf = |n: u32| unsafe { core::arch::x86_64::__cpuid(n) };
        if leaf(0x8000_0000).eax >= 0x8000_0004 {
            let mut bytes = Vec::with_capacity(48);
            for n in 0x8000_0002..=0x8000_0004 { let r = leaf(n); for v in [r.eax, r.ebx, r.ecx, r.edx] { bytes.extend_from_slice(&v.to_le_bytes()); } }
            let text: String = bytes.iter().take_while(|&&b| b != 0).filter(|b| b.is_ascii_graphic() || **b == b' ').map(|&b| b as char).collect();
            return String::from(text.split_whitespace().collect::<Vec<_>>().join(" ").as_str());
        }
    }
    String::new()
}

/// The artifact file's header line.
fn kept(file: &File) -> Option<Kept> {
    let mut head = [0u8; 256];
    let n = file.read_at(0, &mut head).ok()?;
    let end = head[..n].iter().position(|&b| b == b'\n')?;
    let line = core::str::from_utf8(&head[..end]).ok()?;
    let mut w = line.split(' ');
    let (command, size, sha256, truncated, name) = (w.next()?, w.next()?.parse().ok()?, w.next()?, w.next()?, w.next()?);
    // When the command's run time ends, in Unix seconds (750-EFF-0025); 0, or a file kept before it: not known.
    let ends_unix = match w.next() { Some(t) => t.parse().ok()?, None => 0 };
    if w.next().is_some() || sha256.len() != 64 { return None; }
    Some(Kept { command: String::from(command), size, sha256: String::from(sha256), truncated: truncated == "1", name: String::from(name), start: end + 1, ends_unix })
}

fn read_file(path: &str, max: usize) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    if file.size() > max { return None; }
    let mut out = alloc::vec![0u8; file.size()];
    let mut at = 0;
    while at < out.len() {
        let n = file.read_at(at, &mut out[at..]).ok()?;
        if n == 0 { return None; }
        at += n;
    }
    Some(out)
}

struct JournalFiles<'a> { dir: &'a str }
impl JournalFiles<'_> {
    fn path(&self, name: trial_journal::Name) -> String { alloc::format!("{}/{}", self.dir, name.as_str()) }
}
impl trial_journal::Files for JournalFiles<'_> {
    fn read(&mut self, name: trial_journal::Name, max: usize) -> Result<Option<Vec<u8>>, trial_journal::Error> {
        use trial_journal::Error;
        let file = match File::open(&self.path(name)) { Ok(f) => f, Err(fs::Error::NotFound) => return Ok(None), Err(_) => return Err(Error::Io) };
        if file.size() > max { return Err(Error::Bounds); }
        let mut bytes = alloc::vec![0; file.size()];
        let mut at = 0;
        while at < bytes.len() {
            let n = file.read_at(at, &mut bytes[at..]).map_err(|_| Error::Io)?;
            if n == 0 || n > bytes.len() - at { return Err(Error::Io); }
            at += n;
        }
        Ok(Some(bytes))
    }
    fn write_new(&mut self, bytes: &[u8], mode: trial_journal::WriteMode) -> Result<(), trial_journal::Error> {
        use trial_journal::{Error::Replace, Name, Step, WriteMode};
        let path = self.path(Name::New);
        let mut file = if mode == WriteMode::Reuse {
            let f = File::open_mode(&path, MODE_WRITE).map_err(|e| Replace(Step::ReadNew, e))?;
            if f.size() != 0 { return Err(Replace(Step::CheckNew, fs::Error::Conflict)); }
            f.flush().map_err(|e| Replace(Step::FlushNew, e))?;
            if f.metadata().map_err(|e| Replace(Step::ReadNew, e))?.size != 0 {
                return Err(Replace(Step::CheckNew, fs::Error::Conflict));
            }
            f
        } else {
            File::open_mode(&path, MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE).map_err(|e| Replace(Step::OpenNew, e))?
        };
        // File::size is stale after a failed multi-chunk write. Stat the live VFS handle.
        let n = file.write_at(0, bytes).map_err(|e| {
            let empty = mode == WriteMode::Recover && e == fs::Error::Io && file.metadata().is_ok_and(|m| m.size == 0);
            Replace(if empty { Step::WriteEmpty } else { Step::WriteNew }, e)
        })?;
        if n != bytes.len() { return Err(Replace(Step::ShortWrite, fs::Error::Io)); }
        file.flush().map_err(|e| Replace(Step::FlushNew, e))
    }
    fn remove_journal(&mut self) -> Result<(), trial_journal::Error> {
        use trial_journal::{Error::Replace, Name, Step};
        match fs::remove(&self.path(Name::Journal)) {
            Ok(()) | Err(fs::Error::NotFound) => Ok(()),
            Err(e) => Err(Replace(Step::RemoveOld, e)),
        }
    }
    fn promote(&mut self) -> Result<(), trial_journal::Error> {
        use trial_journal::{Error::Replace, Name, Step};
        fs::rename(&self.path(Name::New), &self.path(Name::Journal)).map_err(|e| Replace(Step::Promote, e))
    }
}

/// The health check's verdict and line (750-EFF-0022), from the gateway's status: healthy when the owner's policy is
/// loaded and no boot service is quarantined. None without the gateway.
fn health_line() -> Option<(bool, String)> {
    let s = gateway::status(GATEWAY).ok()?;
    let services = s.services.as_slice();
    let running = services.iter().filter(|v| v.state == gateway::ServiceState::Running).count();
    let quarantined: Vec<&str> = services.iter().filter(|v| v.state == gateway::ServiceState::Quarantined).map(|v| v.name.as_str()).collect();
    let healthy = s.policy && quarantined.is_empty();
    let mut line = alloc::format!("{}: up {} s, {} services running", if healthy { "healthy" } else { "unhealthy" }, s.uptime_ms / 1000, running);
    if !quarantined.is_empty() { line.push_str(&alloc::format!(", quarantined: {}", quarantined.join(" "))); }
    if !s.policy { line.push_str(", no owner's policy loaded"); }
    Some((healthy, line))
}

/// The heartbeat worker (801-EFF-0039), with the connection's settings: the session's heartbeats go on while it is held.
#[inline(never)]
fn start_beat(agent: &mut Agent) {
    let c = &agent.config;
    let mut url = String::from("https://");
    url.push_str(c.host());
    if c.port() != 443 { let _ = core::fmt::write(&mut url, format_args!(":{}", c.port())); }
    url.push_str(c.base_path()); url.push_str("/api/heartbeat");
    let pins = c.pins().map(|p| (match p.kind { config::PinKind::Leaf => 0u8, config::PinKind::Spki => 1 }, p.digest)).collect();
    let settings = beat::Settings { url, tls_name: String::from(c.tls_name()), address: c.address().unwrap_or(0), port: c.port(), pins,
                                    token: agent.token.clone(), agent_id: agent.agent_id.clone() };
    match settings.encode() { Some(bytes) => agent.pool.start_beat(&bytes), None => mind::println!("EFFECTOR: NO HEARTBEAT WORKER: THE SETTINGS DO NOT FIT ITS PAGE") }
}

/// This boot's ID for the native contract 1.6 (750-EFF-0044), the same across the agent's restarts and new at each
/// boot. On a Live boot, a random one kept in the private directory on the RAM disk, gone at the next boot; elsewhere
/// `mind-boot-N`, after init's number of this boot's log (`log:bootN.log`). None without either.
#[inline(never)]
fn boot_id(agent: &Agent) -> String {
    if agent.volatile {
        let path = agent.path("boot_id");
        if let Some(kept) = read_file(&path, 130).and_then(|b| String::from_utf8(b).ok()) {
            if wire::boot_id_valid(kept.trim()) { return String::from(kept.trim()); }
        }
        let Some(random) = mind::random::u64() else { return String::new() };
        let id = alloc::format!("mind-live-{:016x}", random);
        let written = File::open_mode(&path, MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE).and_then(|mut f| { f.write_at(0, id.as_bytes())?; f.flush() });
        return if written.is_ok() { id } else { String::new() };
    }
    if mind::dev::cap_info(SLOT_LIFECYCLE).0 != CAP_KIND_ENDPOINT { return String::new(); }
    match init::boot(Endpoint(SLOT_LIFECYCLE)) { Ok(Ok(b)) if b.log != 0 => alloc::format!("mind-boot-{}", b.log), _ => String::new() }
}

/// The machine record beside the kept identity (750-EFF-0017): an identity recorded on another machine was copied here
/// with the disk's settings, so its agent ID, journal and count are set aside and the record is this machine's. The
/// configuration's hostname, written for that machine, gives way to one of this machine's own until the owner names it.
/// Returns the set-aside agent ID. Without a print (no gateway sample) the identity is kept as it is.
#[inline(never)]
fn machine(agent: &mut Agent) -> Option<String> {
    let Ok(sample) = gateway::sample(GATEWAY) else { mind::println!("EFFECTOR: NO MACHINE PRINT (NO GATEWAY SAMPLE): THE IDENTITY KEPT AS IT IS"); return None };
    if agent.cpu_model.is_empty() && sample.memory_total == 0 { mind::println!("EFFECTOR: NO MACHINE PRINT: THE IDENTITY KEPT AS IT IS"); return None; }
    let mut buf = [0u8; config::PRINT_MAX];
    let print = String::from(config::print(&agent.cpu_model, sample.memory_total, &mut buf));
    let path = agent.path("machine");
    let recorded = read_file(&path, config::RECORD_MAX + 2);
    let write = |foreign: &str| {
        let mut out = [0u8; config::RECORD_MAX];
        let bytes = config::record(&print, foreign, &mut out);
        let _ = fs::remove(&path);
        File::open_mode(&path, MODE_WRITE | MODE_CREATE).and_then(|mut f| { f.write_at(0, bytes)?; f.flush() })
    };
    let (foreign_id, foreign_host) = match config::machine(recorded.as_deref(), &print) {
        config::Machine::This { foreign } => (None, String::from(foreign)),
        config::Machine::Unrecorded => {
            if agent.journal_gate.held() { mind::println!("EFFECTOR: TRIAL: MACHINE RECORD LEFT FOR A CONFIRMED START"); }
            else {
                if write("").is_err() { fail(format_args!("CANNOT WRITE {}", path)); }
                mind::println!("EFFECTOR: MACHINE {} RECORDED FOR THE KEPT IDENTITY", print);
            }
            (None, String::new())
        }
        config::Machine::Other { print: there } => {
            if agent.journal_gate.held() { fail(format_args!("TRIAL IDENTITY REFUSED: KEPT MACHINE {} DIFFERS FROM {}; FALLBACK JOURNAL NOT CHANGED", there, print)); }
            let old = read_file(&agent.path("agent_id"), 80).and_then(|b| config::agent_id(&b).map(String::from));
            let (journal, aside) = (agent.path("journal"), agent.path("journal.foreign"));
            let _ = fs::remove(&aside);
            let _ = fs::rename(&journal, &aside);
            for name in ["agent_id", "executed", "journal.new"] { let _ = fs::remove(&agent.path(name)); }
            let host = String::from(agent.config.hostname());
            if write(&host).is_err() { fail(format_args!("CANNOT WRITE {}", path)); }
            mind::println!("EFFECTOR: THE KEPT IDENTITY {} IS ANOTHER MACHINE'S ({}), NOT THIS ONE'S ({}): A NEW AGENT ID; ITS JOURNAL SET ASIDE AS {}",
                           old.as_deref().unwrap_or("(none)"), there, print, aside);
            (old, host)
        }
    };
    if !foreign_host.is_empty() && foreign_host == agent.config.hostname() {
        let mut out = [0u8; config::NAME_MAX];
        agent.hostname = String::from(config::own_hostname(&agent.cpu_model, &mut out));
        agent.own_hostname = agent.hostname.clone();
        mind::println!("EFFECTOR: HOSTNAME {}: {}/effector.conf NAMES {}, ANOTHER MACHINE; THE OWNER MAY NAME THIS ONE THERE", agent.hostname, OWNER_DIR, foreign_host);
    }
    foreign_id
}

#[inline(never)]
fn recover(agent: &mut Agent) -> Box<Session> {
    match agent.journal_gate.restore(&mut JournalFiles { dir: &agent.dir }, &agent.agent_id, now() as u64) {
        Ok(session) => {
            if let Some(e) = agent.journal_gate.failure() {
                agent.journal_problem = alloc::format!("STARTUP MAINTENANCE: {:?}", e);
                mind::println!("EFFECTOR: JOURNAL NOT COMPACTED: {:?}; SAVED ANSWERS KEPT, NEW COMMANDS UNJOURNALED", e);
            }
            session
        }
        Err(e) => fail(format_args!("JOURNAL REFUSED: {:?}", e)),
    }
}

#[inline(never)]
fn start(trial: bool) -> (Box<Agent>, Box<Session>, Option<usize>) {
    let mut words = mind::process::args_str().split_whitespace();
    // Started by init in a mode with `--service` (750-KRN-0119): the owner's directory and its own private one.
    let service_conf = alloc::format!("{}/effector.conf", OWNER_DIR);
    let (service, conf) = match words.next() {
        Some("--service") => (true, service_conf.as_str()),
        Some(c) => (false, c),
        None => fail(format_args!("USAGE: effector CONFIG [--for SECONDS]")),
    };
    SERVICE.store(service, core::sync::atomic::Ordering::Relaxed);
    if service && mind::dev::cap_info(SLOT_VFS).0 != CAP_KIND_ENDPOINT { fail(format_args!("NO PRIVATE DIRECTORY ({})", SESSION_DIR)); }
    let mut run_for = None;
    // On a live boot init names the private directory on the RAM disk (205-KRN-0353, 205-EFF-0042).
    let mut state: Option<&str> = None;
    while let Some(w) = words.next() {
        match (w, mind::effector::state_word(w, LIVE_SESSION_DIR)) {
            ("--for", _) => run_for = words.next().and_then(|s| s.parse::<usize>().ok()).filter(|&s| s > 0),
            (_, Some(Ok(path))) if service => state = Some(path),
            (_, Some(_)) => fail(format_args!("STATE REFUSED: {}: ONLY state={} FROM init ON A LIVE BOOT", w, LIVE_SESSION_DIR)),
            _ => fail(format_args!("UNKNOWN OPTION {}", w)),
        }
    }
    for (slot, what) in [(SLOT_NETWORK, "NETWORK GRANT"), (SLOT_TLS, "TLS CLIENT"), (SLOT_PARSE, "PARSER SERVICE"), (SLOT_FILE, "FILE CLIENT")] {
        if mind::dev::cap_info(slot).0 != CAP_KIND_ENDPOINT { fail(format_args!("NO {}", what)); }
    }
    let (volume, rest) = fs::split(conf);
    let dir_rest = rest.rfind('/').map_or("", |i| &rest[..i]);
    let mut dir = String::new();
    if !volume.is_empty() { dir.push_str(volume); dir.push(':'); }
    dir.push_str(dir_rest);
    fs::use_scope(Endpoint(SLOT_FILE), &dir);
    // The owner's token, read while the owner's directory is in reach; a service keeps it in its private directory.
    let owner_token = read_file(&alloc::format!("{}/token", dir), config::TOKEN_MAX + 2);
    // The owner's agent ID, so a machine written afresh stays the agent the server knows (kept privately at first start).
    let owner_id = read_file(&alloc::format!("{}/agent_id", dir), 80);

    let config = match read_file(conf, config::FILE_MAX).map(|b| config::Config::parse(&b)) {
        Some(Ok(c)) => c,
        Some(Err(e)) => fail(format_args!("CONFIGURATION REFUSED AT LINE {}: {:?}", e.line, e.kind)),
        None => fail(format_args!("CANNOT READ {}", conf)),
    };
    // The paths stay `system/effector/…`; on a live boot the private client asks the RAM disk for them, as link's
    // client does for its files (205-KRN-0346).
    let dir = if service {
        match state { Some(_) => fs::use_scope_at(Endpoint(SLOT_VFS), "", "ram:"), None => fs::use_scope(Endpoint(SLOT_VFS), "") }
        String::from(SESSION_DIR)
    } else { dir };
    // Volatile: gone at the next boot, so no replay, no update kept and no identity across boots is claimed (MC-12.3).
    let volatile = state.is_some();
    let place = String::from(state.unwrap_or(&dir));
    if volatile {
        mind::println!("EFFECTOR: THE STATE IS VOLATILE IN {}, GONE AT THE NEXT BOOT: NO ANSWER REPLAYED, NO UPDATE KEPT AND NO IDENTITY ACROSS BOOTS", place);
    }
    // On trial, the kept identity is not written where the fallback slot reads it (801-EFF-0038). A volatile state is
    // in ram:, which no slot reads, so a Live boot on trial may keep the owner's or a new identity there (205-EFF-0043).
    let guarded = trial && !volatile;
    if trial && volatile { mind::println!("EFFECTOR: TRIAL ON A LIVE BOOT: THE IDENTITY GOES TO {}, WHICH NO FALLBACK SLOT READS", place); }
    let hostname = String::from(config.hostname());
    let mut agent = Box::new(Agent { config, token: String::new(), agent_id: String::new(), own_hostname: hostname.clone(), hostname, dir, volatile, connection: None, reconnect_at: 0, reconnect_ms: 1000, body: Vec::new(), activation_noted: false, activated: false,
        telemetry_at: 0, last: None, telemetry_said: None, executed: 0, executed_total: 0, cpu_model: cpu_model(),
        load: None, load_at: 0, busy_since: None, held: None, running: None, update: None, restart_at: None, quiet_until: 0,
        answered_at: now(), problem: String::from("NOT CONNECTED YET"), step: None, pool: Box::new(workers::Pool::new()), fallback: String::new(), journal_problem: String::new(), journal_gate: trial_journal::Gate::new(trial), vfs_pid: vfs_pid(), degraded: false, vfs_checked_at: 0, boot_id: String::new(), reboot_after: None,
        direct_look_at: 0, direct_cached: None, direct_pending: None });
    let kept = if service && !agent.config.no_token() { read_file(&agent.path("token"), config::TOKEN_MAX + 2) } else { None };
    match kept.as_deref().and_then(config::token).or_else(|| owner_token.as_deref().and_then(config::token)) {
        _ if agent.config.no_token() => mind::println!("EFFECTOR: NO AGENT TOKEN (token none): THE SERVER ASKS NONE"),
        Some(t) => agent.token = String::from(t),
        None => fail(format_args!("NO VALID TOKEN FILE BESIDE THE CONFIGURATION")),
    }
    if service && !agent.config.no_token() && kept.as_deref().and_then(config::token).is_none() {
        if guarded { fail(format_args!("TRIAL IDENTITY REFUSED: NO KEPT PRIVATE TOKEN; FALLBACK FILES NOT CHANGED")); }
        let written = File::open_mode(&agent.path("token"), MODE_WRITE | MODE_CREATE | fs::MODE_TRUNCATE).and_then(|mut f| { f.write_at(0, agent.token.as_bytes())?; f.write_at(agent.token.len(), b"\n")?; f.flush() });
        if written.is_err() { fail(format_args!("CANNOT KEEP THE TOKEN IN {}", place)); }
        mind::println!("EFFECTOR: THE TOKEN IS KEPT IN {}; THE OWNER MAY REMOVE {}/token", place, OWNER_DIR);
    }
    let id_path = agent.path("agent_id");
    // An identity copied from another machine is set aside, and the owner's agent_id with it (750-EFF-0017).
    let foreign_id = if service { machine(&mut agent) } else { None };
    let owner_id = owner_id.filter(|o| foreign_id.is_none() || config::agent_id(o) != foreign_id.as_deref());
    match read_file(&id_path, 80) {
        Some(bytes) => match config::agent_id(&bytes) { Some(id) => agent.agent_id = String::from(id), None => fail(format_args!("agent_id IS MALFORMED")) },
        None if service && owner_id.is_some() => {
            if guarded { fail(format_args!("TRIAL IDENTITY REFUSED: NO KEPT AGENT ID; FALLBACK FILES NOT CHANGED")); }
            let Some(id) = owner_id.as_deref().and_then(config::agent_id) else { fail(format_args!("{}/agent_id IS MALFORMED", OWNER_DIR)) };
            let written = File::open_mode(&id_path, MODE_WRITE | MODE_CREATE).and_then(|mut f| { f.write_at(0, id.as_bytes())?; f.write_at(id.len(), b"\n")?; f.flush() });
            if written.is_err() { fail(format_args!("CANNOT WRITE {}", id_path)); }
            agent.agent_id = String::from(id);
            mind::println!("EFFECTOR: AGENT ID {} FROM {}/agent_id, KEPT IN {}", id, OWNER_DIR, place);
        }
        None => {
            if guarded { fail(format_args!("TRIAL IDENTITY REFUSED: NO KEPT AGENT ID; FALLBACK FILES NOT CHANGED")); }
            let Some(random) = mind::random::u64() else { fail(format_args!("NO RANDOM SOURCE FOR THE AGENT ID")) };
            let mut out = [0u8; 21];
            let id = config::new_agent_id(random, &mut out);
            let written = File::open_mode(&id_path, MODE_WRITE | MODE_CREATE).and_then(|mut f| { f.write_at(0, id.as_bytes())?; f.write_at(id.len(), b"\n")?; f.flush() });
            if written.is_err() { fail(format_args!("CANNOT WRITE {}", id_path)); }
            agent.agent_id = String::from(id);
            mind::println!("EFFECTOR: NEW AGENT ID {}", id);
        }
    }
    if service {
        agent.boot_id = boot_id(&agent);
        if agent.boot_id.is_empty() { mind::println!("EFFECTOR: NO BOOT ID (NO BOOT LOG, NOT A LIVE BOOT): THE SERVER SENDS NO NATIVE reboot"); }
        else { mind::println!("EFFECTOR: BOOT ID {} (NATIVE CONTRACT {})", agent.boot_id, wire::NATIVE_CONTRACT); }
    }
    if service { start_beat(&mut agent); }
    let session = recover(&mut agent);
    let count = session.record_count();
    agent.executed_total = read_file(&agent.path("executed"), 24).and_then(|b| core::str::from_utf8(&b).ok().and_then(|t| t.trim().parse().ok())).unwrap_or(0);
    let waiting = session.journal().filter(|(_, done)| !*done).count();
    // An update applied before a restart (751-EFF-0023): answered once the updater's view settles (`update_step`).
    if let Some(bytes) = read_file(&agent.path("update"), update::FILE_MAX) {
        match update::read(&bytes).filter(|p| p.agent_id == agent.agent_id) {
            Some(pending) => {
                let boot_unix = mind::rtc::unix_time().map(|t| t.saturating_sub(now() as u64 / 1000));
                let restarted = update::restarted(&pending, now() as u64, boot_unix);
                mind::println!("EFFECTOR: UPDATE {} TO VERSION {}: {}", pending.id, pending.staged, if restarted { "THE MACHINE RESTARTED; ITS ANSWER FOLLOWS THE UPDATER'S STATE" } else { "NO RESTART SINCE IT WAS APPLIED" });
                agent.update = Some(Box::new(UpdateWait { pending, restarted, since: now(), look_at: 0, trial: None, confirmed_at: None }));
            }
            None if trial => mind::println!("EFFECTOR: {}/update IS MALFORMED OR ANOTHER AGENT'S: LEFT AS IS ON TRIAL", agent.dir),
            None => { mind::println!("EFFECTOR: {}/update IS MALFORMED OR ANOTHER AGENT'S: REMOVED", agent.dir); let _ = fs::remove(&agent.path("update")); }
        }
    }
    if trial { mind::println!("EFFECTOR: TRIAL: JOURNAL READ ONLY; COMPACTION, COMMANDS AND ACKS WAIT FOR init CONFIRMATION"); }
    mind::println!("EFFECTOR: AGENT {} TO {}{} ({} SAVED RESULTS, {} TO ACKNOWLEDGE)", agent.agent_id, agent.config.host(), agent.config.base_path(), count, waiting);

    (agent, session, run_for)
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    // A worker of the session's (750-KRN-0159): the benchmark's batch on another CPU, or init's stop notice.
    if let Some((index, argument)) = mind::process::worker() { return workers::run(index, argument); }
    mind::about!("effector — the Effector agent's session (750-EFF-0006): heartbeat, poll, the gateway's actions and telemetry with a pinned Effector server.\nUsage: effector data/effector/effector.conf [--for SECONDS]");
    let (mut agent, mut session, run_for) = start(info.boot_slot.trial != 0);
    agent.tell_init(init::AgentStep::Started, "");
    agent.look_at_updates();
    // init's stop notice, awaited on a worker of its own: the session's loop never blocks (750-EFF-0006).
    if SERVICE.load(core::sync::atomic::Ordering::Relaxed) { agent.pool.start_notice(); }
    let started = now();
    let mut stopped_at = None;
    loop {
        let t = time();
        let ms = t.monotonic_ms;
        if let (Some(limit), None) = (run_for, stopped_at) {
            if now() >= started + limit * 1000 { session.stop(ms); stopped_at = Some(now()); mind::println!("EFFECTOR: STOPPING"); }
        }
        if session.shutdown_done() || stopped_at.is_some_and(|s| now() > s + 10_000) { break; }
        // init's stop notice (750-KRN-0194): one last heartbeat, at once, and the end within the notice's 2 s (750-EFF-0006).
        if let workers::Event::Stop(reason) = agent.pool.poll() { agent.stop_now(Some(reason)); }
        if workers::stop_marked().is_some() { agent.stop_now(None); }
        // A journal not written (801-EFF-0032). With vfs_server started again since this start, the agent's file clients
        // expire. On the same VFS allow one more quiet interval if recovery left an empty temporary file.
        if session.journal_failed() && now() >= agent.vfs_checked_at {
            agent.vfs_checked_at = now().saturating_add(10_000);
            let pid = vfs_pid();
            if SERVICE.load(core::sync::atomic::Ordering::Relaxed) && pid != 0 && agent.vfs_pid != 0 && pid != agent.vfs_pid {
                mind::println!("EFFECTOR: THE JOURNAL WAS NOT WRITTEN ({}); vfs_server STARTED AGAIN (PID {}, NOW {}): ENDING, SO THAT init STARTS IT AGAIN WITH NEW FILE CLIENTS",
                    agent.journal_problem, agent.vfs_pid, pid);
                mind::process::exit_with(0);
            }
            if !core::mem::replace(&mut agent.degraded, true) {
                mind::println!("EFFECTOR: THE JOURNAL CANNOT BE WRITTEN ({}), vfs_server PID {}: DEGRADED UNTIL VERIFIED RECOVERY",
                    agent.journal_problem, pid);
            } else if agent.restart_at.is_none() && agent.reboot_after.is_none() && stopped_at.is_none() {
                let mut files = JournalFiles { dir: &agent.dir };
                let recovered = agent.journal_gate.recover_open(&mut files, &mut session, agent.vfs_pid, pid);
                agent.vfs_checked_at = now().saturating_add(10_000);
                match recovered {
                    Ok(true) => {
                        agent.degraded = false;
                        agent.vfs_checked_at = 0;
                        agent.journal_problem.clear();
                        agent.count_executed();
                        session.wake(now() as u64);
                        mind::println!("EFFECTOR: JOURNAL RESTORED AND VERIFIED ON THE SAME BOOT");
                    }
                    Err(e) => {
                        let problem = alloc::format!("RECOVERY: {:?}", e);
                        if agent.journal_problem != problem {
                            mind::println!("EFFECTOR: JOURNAL STILL UNAVAILABLE ({})", problem);
                            agent.journal_problem = problem;
                        }
                    }
                    Ok(false) => {}
                }
            }
        }
        // Only the saved answer may use the reboot delay. Stop notices above still take priority.
        match session.reboot_step(agent.restart_at, now()) {
            RebootStep::AckOnly => {
                agent.ack_step(&mut session);
                mind::time::sleep(20);
                continue;
            }
            RebootStep::Shutdown => { agent.restart_at = None; agent.last_heartbeat(); }
            RebootStep::Normal => agent.restart_at = None,
        }
        let quiet = now() < agent.quiet_until;
        // No answer from the server for `restart-after`: the agent ends itself, and init starts it again with new clients
        // of tls and parse and a new connection, so a restarted service never loses the server. The flow grant stays
        // the one init took at boot (MC-3.13). Not while the machine restarts on purpose or a measurement runs (801-EFF-0028).
        let silent = now() - agent.answered_at;
        if SERVICE.load(core::sync::atomic::Ordering::Relaxed) && !quiet && agent.running.is_none()
            && silent >= agent.config.restart_after_s() as usize * 1000 {
            mind::println!("EFFECTOR: NO ANSWER FROM THE SERVER FOR {} S ({}): ENDING, SO THAT init STARTS IT AGAIN WITH NEW CLIENTS", silent / 1000, agent.problem);
            mind::process::exit_with(0);
        }
        match if quiet { Ok(None) } else { session.heartbeat(ms) } {
            Ok(Some(attempt)) => {
                let outcome = agent.heartbeat(session.stopping(), session.waiting());
                let _ = session.heartbeat_done(attempt, outcome, now() as u64, jitter());
                // The agent's mark on the screen follows this report (750-EFF-0015).
                if mind::dev::cap_info(SLOT_GATEWAY).0 == CAP_KIND_ENDPOINT {
                    let _ = gateway::connection(GATEWAY, agent.connection.is_some() && outcome == Outcome::Accepted, agent.activated && !session.stopping());
                }
            }
            Ok(None) => {}
            Err(e) => fail(format_args!("HEARTBEAT SCHEDULE: {:?}", e)),
        }
        agent.trial_journal_step(&mut session);
        agent.ack_step(&mut session);
        // The load every 10 s, for the heartbeat and the poll; the cores from the last telemetry sample.
        if !quiet && now() >= agent.load_at && mind::dev::cap_info(SLOT_GATEWAY).0 == CAP_KIND_ENDPOINT {
            let cores = agent.last.as_ref().map_or(0, |c| c.cpus);
            agent.load = gateway::load(GATEWAY).ok().and_then(|l| wire::Load::new(l, cores));
            agent.load_at = now() + LOAD_MS;
        }
        // Telemetry every 30 s once the server knows the agent, the first 5 s after.
        if session.registered() && !session.stopping() && !quiet {
            if agent.telemetry_at == 0 { agent.telemetry_at = now() + 5000; }
            if now() >= agent.telemetry_at { agent.telemetry(); agent.telemetry_at = now() + telemetry::PERIOD_MS as usize; }
        }
        if !session.journal_held() { agent.bench_step(&mut session); }
        agent.update_step(&mut session);
        match if quiet { Ok(None) } else { session.poll(now() as u64) } {
            Ok(Some(attempt)) => {
                let (outcome, took_command) = agent.poll(&mut session);
                let _ = session.poll_done(attempt, outcome, now() as u64, jitter());
                // The server hands one command a poll: while it has more, poll again at once (as after a wake-up).
                if took_command { session.wake(now() as u64); }
            }
            Ok(None) => {}
            Err(e) => mind::println!("EFFECTOR: POLL SCHEDULE: {:?}", e),
        }
        mind::time::sleep(20);
    }
    mind::println!("EFFECTOR: STOPPED{}", if session.shutdown_done() { "" } else { " WITHOUT A SHUTDOWN HEARTBEAT" });
}
