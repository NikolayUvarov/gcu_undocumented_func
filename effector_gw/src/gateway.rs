//! The gateway's decisions and effects (750-EFF-0007), apart from IPC so the host can test them: each request of
//! `idl/effector.wit` is checked against its deadline and the owner's policy, audited before it is answered (a failed
//! audit write refuses it, MC-10.6), and done through `Machine`, the authorities `init` gives the service. A developer's
//! release goes to `updater` as it arrives (751-EFF-0023), which checks it and asks `init` for `remote-update` itself.
use alloc::{collections::VecDeque, string::String, vec, vec::Vec};
use crate::audit;
use crate::package::{self, Operation, Refused};
use crate::policy::{self, Ask, Deny, Policy};
use crate::sha256::Sha256;

pub const CHUNK: usize = 32768;
pub const AUDIT_KEPT: usize = 16;
/// The largest screen PNG that leaves, as the server takes screenshots inline (2 MiB); the policy's `max-bytes` may
/// be lower.
pub const SCREEN_MAX: u64 = 2 << 20;

/// Who asks: the session (`mind::effector::BADGE_SESSION`), the shell for the owner (`BADGE_OWNER`), or a client with
/// any other badge, which every request refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge { Session, Owner, Bench, Other }

/// Why a request was not done; the IDL's `error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail { Denied, NotFound, Busy, Bounds, Digest, Exists, Expired, Audit, Io, Signature, Older, Malformed, Cancelled, Unsupported, NoPolicy, Format, Arch, System, Space }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState { Running, Stopped, Quarantined, Absent }

/// Who asked and why, as the server gave it (the IDL's `origin`).
#[derive(Clone, Copy, Debug)]
pub struct Origin<'a> { pub command: &'a str, pub initiator: &'a str, pub reason: &'a str, pub truncated: bool, pub deadline_ms: u64 }

/// An open transfer out of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer { pub handle: u32, pub size: u64, pub sha256: [u8; 32], pub truncated: bool }

/// The machine's state for the heartbeat.
#[derive(Clone, Debug, Default)]
pub struct Status { pub uptime_ms: u64, pub memory_used: u64, pub memory_total: u64, pub services: Vec<(String, ServiceState)>, pub policy: bool, pub busy: bool }

/// A boot service's process as telemetry counts it (the IDL's `load`, 1.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Load { pub name: String, pub state: Option<ServiceState>, pub pid: u64, pub run_ns: u64, pub started_ns: u64, pub memory: u64 }

/// The telemetry counters (the IDL's `sample`, 1.1): no file, log or screen data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    pub cpus: u16, pub busy_ns: u64, pub idle_ns: u64, pub uptime_ms: u64, pub memory_total: u64, pub memory_free: u64,
    pub services: Vec<Load>, pub volumes: Vec<(String, u64, u64)>,
    /// The machine's name as `sysmon` answers it (`mindcore` when none is set); empty without `sysmon`.
    pub hostname: String,
}

/// The updater's view (the IDL's `update-state`, 1.5): its `status` as `update.wit` gives it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateState { pub slot: u8, pub trial: bool, pub running: u64, pub recorded: u8, pub confirmed: bool, pub staged: u64, pub failure: String }

/// The agent's mark on the screen (750-EFF-0015, `display.wit` 1.2's `remote-state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark { Unconnected, Reading, Changing }

/// How long a report of the session's connection holds: after it, the mark is grey (the session stopped or hung).
pub const CONNECTION_MS: u64 = 3000;

/// The authorities `init` gives the gateway (750-KRN-0119); the service binds them, the host tests fake them.
pub trait Machine {
    fn uptime_ms(&mut self) -> u64;
    fn memory(&mut self) -> (u64, u64);
    fn services(&mut self) -> Vec<(String, ServiceState)>;
    fn control(&mut self, name: &str, action: policy::Action) -> Result<ServiceState, Fail>;
    /// A log source (`ring`, `boot`) read whole, at most `max` bytes: the bytes and whether more were cut.
    fn log(&mut self, source: &str, max: u64) -> Result<(Vec<u8>, bool), Fail>;
    /// A file's size; paths are in the server's form (`data/…`, `log:/…`), already allowed by the policy.
    fn size(&mut self, path: &str) -> Result<u64, Fail>;
    fn read(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Fail>;
    fn exists(&mut self, path: &str) -> bool;
    /// Writes at `offset` of a temporary file beside `path` (created at offset 0).
    fn write_temporary(&mut self, path: &str, offset: u64, data: &[u8]) -> Result<(), Fail>;
    /// Flushes the temporary file and gives it `path`'s name; `replace` lets it take an existing file's place.
    fn publish(&mut self, path: &str, replace: bool) -> Result<(), Fail>;
    fn discard_temporary(&mut self, path: &str);
    /// Reads a published file under its own name, below the policy's delivery root.
    fn read_published(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Fail>;
    /// One audit line, to the system log and the owner's audit file; false if it could not be written.
    fn audit(&mut self, line: &str) -> bool;
    /// The owner's policy file, read whole (at most `policy::FILE_MAX` + 1 bytes).
    fn policy_file(&mut self) -> Result<Vec<u8>, Fail>;
    /// What is on the screen now, as a PNG no larger than `max` bytes (`bounds` if it is).
    fn screen(&mut self, max: u64) -> Result<Vec<u8>, Fail>;
    /// The telemetry counters.
    fn sample(&mut self) -> Sample;
    /// The one-minute load average x 100 (0: unknown).
    fn load(&mut self) -> u32;
    /// Asks `init` to restart the machine, which it does only under the owner's `reboot on` (750-KRN-0154).
    fn reboot(&mut self) -> Result<(), Fail>;
    /// The owner's `remote-update`, as `init` says it now (`init.wit` 1.11 `mode`); false when it does not say.
    fn remote_update(&mut self) -> bool;
    /// The updater's `install-begin` for the gateway's command `command`: its handle; `denied` while `remote-update` is off.
    fn install_begin(&mut self, size: u64, sha256: &str, command: &str) -> Result<u32, Fail>;
    fn install_write(&mut self, handle: u32, offset: u64, data: &[u8]) -> Result<(), Fail>;
    /// The updater's `install-commit`: the bundle checked and its release staged in the other slot; the version.
    fn install_commit(&mut self, handle: u32) -> Result<u64, Fail>;
    /// The updater's `apply`: the trial's boot record written and `init` asked to restart, which it does at once.
    fn apply(&mut self, tries: u8) -> Result<(), Fail>;
    /// The owner's verified channel version and running version, without release bytes.
    fn discover(&mut self) -> Result<(u64, u64), Fail>;
    /// The updater's `status`; `None` without the gateway's client of it.
    fn update_state(&mut self) -> Option<UpdateState>;
    /// Writes at `offset` of the package archive being received, in the scope of `data/apps/` (created at offset 0).
    fn package_write(&mut self, offset: u64, data: &[u8]) -> Result<(), Fail>;
    /// The archive received, of `size` bytes, read back and done (`package::run`, with `apppkg` and the policy's keys),
    /// then removed.
    fn package_run(&mut self, size: u64, operation: Operation, policy: &Policy) -> Result<package::Report, Refused>;
    fn package_discard(&mut self);
}

enum Out { Bytes(Vec<u8>), File(String) }
struct Outgoing { handle: u32, command: String, size: u64, source: Out }
/// Where incoming bytes go: a file under the delivery root, hashed as they come, or the updater's own staging (its handle).
enum Sink { File { path: String, replace: bool, hash: Sha256 }, Updater(u32), Package { operation: Operation, hash: Sha256 } }
struct Incoming { handle: u32, command: String, size: u64, sha256: [u8; 32], written: u64, sink: Sink }

/// A delivered file as read back under its name (750-EFF-0021): what the server is told is what is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivered { pub path: String, pub size: u64, pub sha256: [u8; 32] }

/// A published file's size and SHA-256, read through to its end; reading stops past `limit` bytes.
fn read_back(m: &mut dyn Machine, path: &str, limit: u64) -> Result<(u64, [u8; 32]), Fail> {
    let (mut hash, mut buf, mut at) = (Sha256::new(), vec![0u8; CHUNK], 0u64);
    while at <= limit {
        let n = m.read_published(path, at, &mut buf)?;
        if n == 0 { break; }
        hash.update(&buf[..n]);
        at += n as u64;
    }
    Ok((at, hash.finish()))
}

pub struct Gateway {
    policy: Option<Policy>,
    policy_sha256: [u8; 32],
    policy_read_ms: u64,
    out: Option<Outgoing>,
    inc: Option<Incoming>,
    next_handle: u32,
    kept: VecDeque<String>,
    connection: Option<(bool, bool, u64)>, // the session's last report: connected, activated, when (uptime ms)
    bench: Option<Bench>,
    next_bench: u32,
    caller: u64, // the PID the request in hand comes from (`called_by`)
    owner: u64, // the PID that opened the open transfer
}

/// A line the session handed a bench program (100005-EFF-0049): its number, text, whether the program took it, its
/// answer once given, and when it is dropped unanswered (uptime ms).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Bench { id: u32, line: String, taken: bool, answer: Option<String>, until_ms: u64 }

/// How long a bench line waits for its answer.
pub const BENCH_MS: u64 = 30_000;
/// The longest bench line and answer.
pub const BENCH_LINE_MAX: usize = 128;
pub const BENCH_ANSWER_MAX: usize = 256;

fn printable(text: &str) -> bool { text.bytes().all(|b| (0x20..0x7f).contains(&b)) }

impl Default for Gateway { fn default() -> Self { Self::new() } }

fn deny(d: Deny) -> Fail { match d { Deny::TooLarge => Fail::Bounds, Deny::Path => Fail::Malformed, _ => Fail::Denied } }

fn hex(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes { s.push(b"0123456789abcdef"[(b >> 4) as usize] as char); s.push(b"0123456789abcdef"[(b & 15) as usize] as char); }
    s
}

fn unhex(s: &str) -> Option<[u8; 32]> {
    let b = s.as_bytes();
    if b.len() != 64 { return None; }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let d = |c: u8| match c { b'0'..=b'9' => Some(c - b'0'), b'a'..=b'f' => Some(c - b'a' + 10), _ => None };
        out[i] = d(b[2 * i])? << 4 | d(b[2 * i + 1])?;
    }
    Some(out)
}

impl Gateway {
    pub fn new() -> Self {
        Self { policy: None, policy_sha256: [0; 32], policy_read_ms: 0, out: None, inc: None, next_handle: 1, kept: VecDeque::new(), connection: None, bench: None, next_bench: 1, caller: 0, owner: 0 }
    }

    pub fn policy_loaded(&self) -> bool { self.policy.is_some() }

    /// Writes the audit line before the reply; a request whose line cannot be written is not done (MC-10.6).
    fn audited(&mut self, m: &mut dyn Machine, origin: Option<&Origin<'_>>, request: &str, decision: &str, result: &str) -> bool {
        let e = audit::Entry {
            uptime_ms: m.uptime_ms(), command: origin.map_or("", |o| o.command), request, decision, result,
            initiator: origin.map_or("owner", |o| o.initiator), reason: origin.map_or("", |o| o.reason),
        };
        let line = audit::format(&e);
        if !m.audit(line.as_str()) { return false; }
        if self.kept.len() == AUDIT_KEPT { self.kept.pop_front(); }
        self.kept.push_back(String::from(line.as_str()));
        true
    }

    /// The common path of a request from the session: its badge, its deadline, the policy's decision, the audit.
    /// `Ok(())` lets the caller do it; the caller audits the outcome when it differs from `allow`.
    // Why a request is refused, before its audit; none when it is allowed.
    fn refusal(&self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, ask: Option<Ask<'_>>) -> Option<Fail> {
        if badge != Badge::Session { Some(Fail::Denied) }
        else if o.deadline_ms <= m.uptime_ms() { Some(Fail::Expired) }
        else if self.policy.is_none() { Some(Fail::NoPolicy) }
        else { ask.and_then(|a| self.policy.as_ref().unwrap().decide(a).err()).map(deny) }
    }

    fn admit(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, request: &str, ask: Option<Ask<'_>>) -> Result<(), Fail> {
        let refusal = self.refusal(m, badge, o, ask);
        let decision = match refusal { None => "allow", Some(f) => fail_name(f) };
        if !self.audited(m, Some(o), request, decision, if refusal.is_none() { "admitted" } else { "refused" }) { return Err(Fail::Audit); }
        refusal.map_or(Ok(()), Err)
    }

    fn handle(&mut self) -> u32 { self.owner = self.caller; let h = self.next_handle; self.next_handle = self.next_handle.wrapping_add(1).max(1); h }

    pub fn status(&mut self, m: &mut dyn Machine) -> Status {
        let (used, total) = m.memory();
        Status {
            uptime_ms: m.uptime_ms(), memory_used: used, memory_total: total,
            services: m.services(),
            policy: self.policy.is_some(), busy: self.out.is_some() || self.inc.is_some(),
        }
    }

    /// The telemetry counters, for the session and the owner.
    pub fn sample(&mut self, m: &mut dyn Machine, badge: Badge) -> Sample {
        if badge == Badge::Other { Sample::default() } else { m.sample() }
    }

    /// The session's report of its link to the server; another client's is ignored.
    pub fn connection(&mut self, m: &mut dyn Machine, badge: Badge, connected: bool, active: bool) {
        if badge == Badge::Session { self.connection = Some((connected, active, m.uptime_ms())); }
    }

    /// The agent's mark now: grey unless the session reported within `CONNECTION_MS` that it is connected and
    /// activated; then red if the policy lets it change the machine, yellow if it may only read.
    pub fn mark(&self, now_ms: u64) -> Mark {
        match self.connection {
            Some((true, true, at)) if now_ms.saturating_sub(at) < CONNECTION_MS =>
                if self.policy.as_ref().is_some_and(|p| p.may_change()) { Mark::Changing } else { Mark::Reading },
            _ => Mark::Unconnected,
        }
    }

    /// The one-minute load average x 100, for the session's heartbeat and poll and for the owner.
    pub fn load(&mut self, m: &mut dyn Machine, badge: Badge) -> u32 {
        if badge == Badge::Other { 0 } else { m.load() }
    }

    pub fn service_control(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, name: &str, action: policy::Action) -> Result<ServiceState, Fail> {
        let word = match action { policy::Action::Start => "start", policy::Action::Stop => "stop", policy::Action::Restart => "restart" };
        let request = alloc::format!("service-control {} {}", name, word);
        self.admit(m, badge, o, &request, Some(Ask::Service(name, action)))?;
        let result = m.control(name, action);
        let _ = self.audited(m, Some(o), &request, "done", match &result { Ok(_) => "completed", Err(f) => fail_name(*f) });
        result
    }

    fn open(&mut self, o: &Origin<'_>, size: u64, truncated: bool, source: Out, sha256: [u8; 32]) -> Transfer {
        let handle = self.handle();
        self.out = Some(Outgoing { handle, command: String::from(o.command), size, source });
        Transfer { handle, size, sha256, truncated }
    }

    pub fn open_log(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, source: &str) -> Result<Transfer, Fail> {
        let request = alloc::format!("open-log {}", source);
        if self.out.is_some() || self.inc.is_some() { self.audited(m, Some(o), &request, "busy", "refused"); return Err(Fail::Busy); }
        self.admit(m, badge, o, &request, Some(Ask::Log(source)))?;
        let max = self.policy.as_ref().map_or(0, |p| p.max_bytes());
        let (bytes, truncated) = match m.log(source, max) { Ok(r) => r, Err(f) => { let _ = self.audited(m, Some(o), &request, "done", fail_name(f)); return Err(f); } };
        let sha = crate::sha256::digest(&bytes);
        let size = bytes.len() as u64;
        Ok(self.open(o, size, truncated, Out::Bytes(bytes), sha))
    }

    pub fn open_file(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, path: &str) -> Result<Transfer, Fail> {
        let request = alloc::format!("open-file {}", path);
        if self.out.is_some() || self.inc.is_some() { self.audited(m, Some(o), &request, "busy", "refused"); return Err(Fail::Busy); }
        // The size is not known until the path is allowed: decide the path first, the size after.
        self.admit(m, badge, o, &request, Some(Ask::Collect(path, 0)))?;
        let size = match m.size(path) { Ok(s) => s, Err(f) => { let _ = self.audited(m, Some(o), &request, "done", fail_name(f)); return Err(f); } };
        if let Err(d) = self.policy.as_ref().unwrap().decide(Ask::Collect(path, size)) {
            let _ = self.audited(m, Some(o), &request, "too-large", "refused");
            return Err(deny(d));
        }
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; CHUNK];
        let mut at = 0u64;
        while at < size {
            let n = match m.read(path, at, &mut buf) { Ok(0) => break, Ok(n) => n, Err(f) => { let _ = self.audited(m, Some(o), &request, "done", fail_name(f)); return Err(f); } };
            hash.update(&buf[..n]);
            at += n as u64;
        }
        if at != size { let _ = self.audited(m, Some(o), &request, "done", "io"); return Err(Fail::Io); }
        Ok(self.open(o, size, false, Out::File(String::from(path)), hash.finish()))
    }

    /// The screen as a PNG (`screen on` in the policy): the compositor marks the capture with its red dot (750-KRN-0153).
    pub fn open_screen(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>) -> Result<Transfer, Fail> {
        let request = "open-screen";
        if self.out.is_some() || self.inc.is_some() { self.audited(m, Some(o), request, "busy", "refused"); return Err(Fail::Busy); }
        self.admit(m, badge, o, request, Some(Ask::Screen))?;
        let max = self.policy.as_ref().map_or(0, |p| p.max_bytes()).min(SCREEN_MAX);
        let png = match m.screen(max).and_then(|p| if p.len() as u64 <= max { Ok(p) } else { Err(Fail::Bounds) }) {
            Ok(p) => p,
            Err(f) => { let _ = self.audited(m, Some(o), request, "done", fail_name(f)); return Err(f); }
        };
        let sha = crate::sha256::digest(&png);
        let size = png.len() as u64;
        let _ = self.audited(m, Some(o), request, "done", &alloc::format!("{} bytes", size));
        Ok(self.open(o, size, false, Out::Bytes(png), sha))
    }

    /// A restart of the machine (`reboot on`), `delay_ms` (at most 600000) after the answer, so the session keeps and sends
    /// its result first. Returns the delay; the caller answers, waits it, then calls `restart`.
    pub fn reboot(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, delay_ms: u32) -> Result<u32, Fail> {
        let request = alloc::format!("reboot in {} ms", delay_ms);
        if delay_ms > 600_000 { let _ = self.audited(m, Some(o), &request, "bounds", "refused"); return Err(Fail::Bounds); }
        match self.admit(m, badge, o, &request, Some(Ask::Reboot)) {
            // MC-10.6's mode for an audit that cannot be written, stated before it is needed (801-EFF-0032): every audited
            // request is refused but the restart, which recovers the machine; its line is in the system log alone, as
            // `Machine::audit` writes it there before the file. `init` decides it again under the owner's policy.
            Err(Fail::Audit) if self.refusal(m, badge, o, Some(Ask::Reboot)).is_none() => Ok(delay_ms),
            r => r.map(|()| delay_ms),
        }
    }

    /// Whether `reboot` would be admitted now by the policy (`reboot on`), for the session's heartbeat (750-EFF-0044):
    /// audits nothing, changes nothing. `init`'s lifecycle client is the caller's to check.
    pub fn reboot_allowed(&self, badge: Badge) -> bool {
        badge == Badge::Session && self.policy.as_ref().is_some_and(|p| p.decide(Ask::Reboot).is_ok())
    }

    /// Whether the policy says `direct on` (750-EFF-0046), for the session's offer: audits nothing, changes nothing.
    pub fn direct_allowed(&self, badge: Badge) -> bool {
        badge == Badge::Session && self.policy.as_ref().is_some_and(|p| p.decide(Ask::Direct).is_ok())
    }

    /// The longest LAN session the policy allows, in minutes (750-EFF-0050): `direct-session N` with `direct on`; 0 for
    /// none, and to any client but the session. Audits nothing, changes nothing.
    pub fn direct_session_minutes(&self, badge: Badge) -> u16 {
        if badge != Badge::Session { return 0; }
        self.policy.as_ref().map_or(0, |p| p.direct_session_minutes())
    }

    /// The session hands the bench program a line (100005-EFF-0049) under `bench on`, audited; `busy` while another
    /// waits. Its number.
    pub fn bench_put(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, line: &str) -> Result<u32, Fail> {
        if line.is_empty() || line.len() > BENCH_LINE_MAX || !printable(line) { let _ = self.audited(m, Some(o), "bench", "malformed", "refused"); return Err(Fail::Malformed); }
        let now = m.uptime_ms();
        if self.bench.as_ref().is_some_and(|b| now < b.until_ms) { let _ = self.audited(m, Some(o), "bench", "busy", "refused"); return Err(Fail::Busy); }
        self.admit(m, badge, o, &alloc::format!("bench {}", line), Some(Ask::Bench))?;
        let id = self.next_bench;
        self.next_bench = self.next_bench.wrapping_add(1).max(1);
        self.bench = Some(Bench { id, line: String::from(line), taken: false, answer: None, until_ms: now + BENCH_MS });
        Ok(id)
    }

    /// The session asks for line `id`'s answer: given (the line then done), `busy` while it waits, `expired` once its
    /// time passed (the line then dropped), `not-found` for no such line.
    pub fn bench_result(&mut self, m: &mut dyn Machine, badge: Badge, id: u32) -> Result<String, Fail> {
        if badge != Badge::Session { return Err(Fail::Denied); }
        let now = m.uptime_ms();
        let Some(b) = self.bench.as_mut().filter(|b| b.id == id) else { return Err(Fail::NotFound) };
        if let Some(answer) = b.answer.take() { self.bench = None; return Ok(answer); }
        if now >= b.until_ms { self.bench = None; return Err(Fail::Expired); }
        Err(Fail::Busy)
    }

    /// A bench program takes the line waiting for it, once.
    pub fn bench_take(&mut self, m: &mut dyn Machine, badge: Badge) -> Result<(u32, String), Fail> {
        if badge != Badge::Bench { return Err(Fail::Denied); }
        let now = m.uptime_ms();
        match self.bench.as_mut() {
            Some(b) if !b.taken && now < b.until_ms => { b.taken = true; Ok((b.id, b.line.clone())) }
            _ => Err(Fail::NotFound),
        }
    }

    /// A bench program answers the line it took.
    pub fn bench_answer(&mut self, m: &mut dyn Machine, badge: Badge, id: u32, answer: &str) -> Result<(), Fail> {
        if badge != Badge::Bench { return Err(Fail::Denied); }
        if answer.len() > BENCH_ANSWER_MAX || !printable(answer) { return Err(Fail::Malformed); }
        let now = m.uptime_ms();
        match self.bench.as_mut() {
            Some(b) if b.id == id && b.taken && b.answer.is_none() && now < b.until_ms => { b.answer = Some(String::from(answer)); Ok(()) }
            _ => Err(Fail::NotFound),
        }
    }

    /// The restart `reboot` admitted: `init` checks the owner's policy again and restarts the machine, or refuses.
    pub fn restart(&mut self, m: &mut dyn Machine, command: &str) -> Result<(), Fail> {
        let result = m.reboot();
        let o = Origin { command, initiator: "", reason: "", truncated: false, deadline_ms: u64::MAX };
        let _ = self.audited(m, Some(&o), "reboot", "done", match &result { Ok(()) => "restarting", Err(f) => fail_name(*f) });
        result
    }

    /// Up to `CHUNK` bytes of the open transfer from `offset`; an empty answer is its end. A file that changed size
    /// since it was opened is an `io` failure: what leaves must be what was hashed.
    pub fn read(&mut self, m: &mut dyn Machine, badge: Badge, handle: u32, offset: u64, out: &mut [u8]) -> Result<usize, Fail> {
        if badge != Badge::Session { return Err(Fail::Denied); }
        let Some(t) = self.out.as_ref().filter(|t| t.handle == handle) else { return Err(Fail::NotFound) };
        if offset > t.size { return Err(Fail::Bounds); }
        let want = ((t.size - offset) as usize).min(out.len()).min(CHUNK);
        match &t.source {
            Out::Bytes(b) => { out[..want].copy_from_slice(&b[offset as usize..offset as usize + want]); Ok(want) }
            Out::File(p) => {
                let p = p.clone();
                if m.size(&p)? != t.size { return Err(Fail::Io); }
                let n = m.read(&p, offset, &mut out[..want])?;
                if n != want { return Err(Fail::Io); }
                Ok(n)
            }
        }
    }

    /// The PID the next request comes from: a transfer keeps the PID that opened it (801-EFF-0039).
    pub fn called_by(&mut self, pid: u64) { self.caller = pid; }

    /// A transfer whose session has ended (init stopped or restarted it mid-transfer) is dropped when another session
    /// calls: its temporary file discarded, the drop audited. Kept, it would leave every later transfer `busy` until the
    /// gateway itself restarted (801-EFF-0039). Whether one was dropped.
    pub fn drop_abandoned(&mut self, m: &mut dyn Machine, alive: &dyn Fn(u64) -> bool) -> bool {
        if self.out.is_none() && self.inc.is_none() { return false; }
        if self.owner == 0 || self.owner == self.caller || alive(self.owner) { return false; }
        let command = match (&self.out, &self.inc) { (Some(t), _) => t.command.clone(), (_, Some(i)) => i.command.clone(), _ => String::new() };
        self.out = None;
        match self.inc.take().map(|i| i.sink) {
            Some(Sink::File { path, .. }) => m.discard_temporary(&path),
            Some(Sink::Package { .. }) => m.package_discard(),
            _ => {}
        }
        let request = alloc::format!("transfer of pid {}", self.owner);
        let o = Origin { command: &command, initiator: "", reason: "", truncated: false, deadline_ms: u64::MAX };
        let _ = self.audited(m, Some(&o), &request, "allow", "abandoned");
        self.owner = 0;
        true
    }

    pub fn close(&mut self, m: &mut dyn Machine, badge: Badge, handle: u32) -> Result<(), Fail> {
        if badge != Badge::Session { return Err(Fail::Denied); }
        if self.out.as_ref().is_some_and(|t| t.handle == handle) { self.out = None; return Ok(()); }
        if let Some(i) = self.inc.take() {
            if i.handle == handle {
                match &i.sink { Sink::File { path, .. } => m.discard_temporary(path), Sink::Package { .. } => m.package_discard(), Sink::Updater(_) => {} }
                return Ok(());
            }
            self.inc = Some(i);
        }
        Err(Fail::NotFound)
    }

    pub fn deliver_begin(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, path: &str, size: u64, sha256: &str, replace: bool) -> Result<u32, Fail> {
        let request = alloc::format!("deliver {} {} bytes", path, size);
        if self.out.is_some() || self.inc.is_some() { self.audited(m, Some(o), &request, "busy", "refused"); return Err(Fail::Busy); }
        let Some(sha) = unhex(sha256) else { self.audited(m, Some(o), &request, "malformed", "refused"); return Err(Fail::Malformed) };
        self.admit(m, badge, o, &request, Some(Ask::Deliver(path, size)))?;
        if !replace && m.exists(path) { let _ = self.audited(m, Some(o), &request, "done", "exists"); return Err(Fail::Exists); }
        let handle = self.handle();
        self.inc = Some(Incoming { handle, command: String::from(o.command), size, sha256: sha, written: 0, sink: Sink::File { path: String::from(path), replace, hash: Sha256::new() } });
        Ok(handle)
    }

    /// The next bytes, in order and without gaps; more than announced is `bounds`.
    pub fn write(&mut self, m: &mut dyn Machine, badge: Badge, handle: u32, offset: u64, data: &[u8]) -> Result<(), Fail> {
        if badge != Badge::Session { return Err(Fail::Denied); }
        let Some(i) = self.inc.as_mut().filter(|i| i.handle == handle) else { return Err(Fail::NotFound) };
        if offset != i.written { return Err(Fail::Bounds); }
        if data.len() > CHUNK || i.written + data.len() as u64 > i.size { return Err(Fail::Bounds); }
        match &mut i.sink {
            Sink::File { path, hash, .. } => { m.write_temporary(path, offset, data)?; hash.update(data); }
            Sink::Updater(h) => m.install_write(*h, offset, data)?,
            Sink::Package { hash, .. } => { m.package_write(offset, data)?; hash.update(data); }
        }
        i.written += data.len() as u64;
        Ok(())
    }

    /// Checks size and SHA-256, then publishes. Either way the transfer ends.
    pub fn deliver_commit(&mut self, m: &mut dyn Machine, badge: Badge, handle: u32) -> Result<Delivered, Fail> {
        if badge != Badge::Session { return Err(Fail::Denied); }
        let Some(i) = self.inc.take() else { return Err(Fail::NotFound) };
        if i.handle != handle || matches!(i.sink, Sink::Updater(_)) { self.inc = Some(i); return Err(Fail::NotFound); }
        let Sink::File { path, replace, hash } = i.sink else { self.inc = Some(i); return Err(Fail::NotFound) };
        let request = alloc::format!("deliver {} {} bytes", path, i.size);
        let o = Origin { command: &i.command, initiator: "", reason: "", truncated: false, deadline_ms: u64::MAX };
        let published = if i.written != i.size || hash.finish() != i.sha256 { Err(Fail::Digest) } else { m.publish(&path, replace) };
        if published.is_err() { m.discard_temporary(&path); }
        // Read back under its name: a file that differs from what was announced stays, and is reported as `digest`.
        let result = published.and_then(|()| read_back(m, &path, i.size)).and_then(|(size, sha256)| {
            if size == i.size && sha256 == i.sha256 { Ok(Delivered { path: path.clone(), size, sha256 }) } else { Err(Fail::Digest) }
        });
        // The audit's result field holds the read-back SHA-256's first 16 digits; the server gets all 64.
        let outcome = match &result { Ok(d) => alloc::format!("completed {}", &hex(&d.sha256)[..16]), Err(f) => String::from(fail_name(*f)) };
        if !self.audited(m, Some(&o), &request, "commit", &outcome) && result.is_ok() {
            // Published but not audited: the file stays, the request is reported as the audit failure it is.
            return Err(Fail::Audit);
        }
        result
    }

    /// A package's archive (750-EFF-0008): the policy's `packages on` and `max-bytes`, audited before any byte; the
    /// application's name and its key are checked at the commit, once its MANIFEST is read.
    pub fn package_begin(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, operation: Operation, size: u64, sha256: &str) -> Result<u32, Fail> {
        let request = alloc::format!("package-{} {} bytes", operation_name(operation), size);
        if self.out.is_some() || self.inc.is_some() { self.audited(m, Some(o), &request, "busy", "refused"); return Err(Fail::Busy); }
        let Some(sha) = unhex(sha256) else { self.audited(m, Some(o), &request, "malformed", "refused"); return Err(Fail::Malformed) };
        self.admit(m, badge, o, &request, Some(Ask::Packages(size)))?;
        // Streamed from `.incoming.zip` at the commit (264-UPD-0058): an archive past ARCHIVE_MAX is refused before a byte comes.
        if size > package::ARCHIVE_MAX { let _ = self.audited(m, Some(o), &request, "unsupported", "larger than the gateway takes"); return Err(Fail::Unsupported); }
        let handle = self.handle();
        self.inc = Some(Incoming { handle, command: String::from(o.command), size, sha256: sha, written: 0, sink: Sink::Package { operation, hash: Sha256::new() } });
        Ok(handle)
    }

    /// The archive's size and SHA-256 checked, then its package checked and installed or removed (`package::run`), each
    /// step's outcome audited. The transfer ends either way, and a refusal leaves the installed version as it was.
    pub fn package_commit(&mut self, m: &mut dyn Machine, badge: Badge, handle: u32) -> Result<package::Report, Refused> {
        let refused = |code, what: &str| Refused { code, what: String::from(what) };
        if badge != Badge::Session { return Err(refused(package::Code::Denied, "not the session's client")); }
        let Some(i) = self.inc.take() else { return Err(refused(package::Code::Io, "no such transfer")) };
        let Sink::Package { operation, hash } = i.sink else { self.inc = Some(i); return Err(refused(package::Code::Io, "no such transfer")) };
        if i.handle != handle { self.inc = Some(Incoming { sink: Sink::Package { operation, hash }, ..i }); return Err(refused(package::Code::Io, "no such transfer")); }
        let request = alloc::format!("package-{} {} bytes", operation_name(operation), i.size);
        let o = Origin { command: &i.command, initiator: "", reason: "", truncated: false, deadline_ms: u64::MAX };
        let result = if i.written != i.size || hash.finish() != i.sha256 {
            m.package_discard();
            Err(refused(package::Code::Digest, "the archive's size or SHA-256 is not the command's"))
        } else {
            match self.policy.as_ref() { Some(p) => m.package_run(i.size, operation, p), None => { m.package_discard(); Err(refused(package::Code::Denied, "no policy")) } }
        };
        let outcome = match &result { Ok(r) => r.line(operation), Err(r) => package::refusal_line(r) };
        if !self.audited(m, Some(&o), &request, "commit", &outcome) && result.is_ok() {
            // Done but not audited: the application stays, the request is reported as the audit failure it is.
            return Err(refused(package::Code::Io, "the audit record was not written"));
        }
        result
    }

    /// A developer's release for the updater (751-EFF-0023): the policy's `update apply`, the owner's `remote-update` as
    /// `init` says it, then the updater's own `install-begin`, which checks that word again; each audited, before any byte.
    pub fn update_begin(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, size: u64, sha256: &str) -> Result<u32, Fail> {
        let request = alloc::format!("update-begin {} bytes", size);
        if self.out.is_some() || self.inc.is_some() { self.audited(m, Some(o), &request, "busy", "refused"); return Err(Fail::Busy); }
        let Some(sha) = unhex(sha256) else { self.audited(m, Some(o), &request, "malformed", "refused"); return Err(Fail::Malformed) };
        self.admit(m, badge, o, &request, Some(Ask::Update(policy::Update::Apply)))?;
        // With the owner's word off nothing reaches the updater, which asks `init` again itself.
        if !m.remote_update() { let _ = self.audited(m, Some(o), &request, "remote-update", "off"); return Err(Fail::Denied); }
        let begun = m.install_begin(size, sha256, o.command);
        if !self.audited(m, Some(o), &request, "updater", match &begun { Ok(_) => "begun", Err(f) => fail_name(*f) }) && begun.is_ok() { return Err(Fail::Audit); }
        let updater = begun?;
        let handle = self.handle();
        self.inc = Some(Incoming { handle, command: String::from(o.command), size, sha256: sha, written: 0, sink: Sink::Updater(updater) });
        Ok(handle)
    }

    /// The whole bundle checked by the updater and its release staged in the other slot: the version. The transfer ends.
    pub fn update_commit(&mut self, m: &mut dyn Machine, badge: Badge, handle: u32) -> Result<u64, Fail> {
        if badge != Badge::Session { return Err(Fail::Denied); }
        let Some(i) = self.inc.take() else { return Err(Fail::NotFound) };
        let Sink::Updater(updater) = i.sink else { self.inc = Some(i); return Err(Fail::NotFound) };
        if i.handle != handle { self.inc = Some(i); return Err(Fail::NotFound); }
        let request = alloc::format!("update-commit {} bytes", i.size);
        let o = Origin { command: &i.command, initiator: "", reason: "", truncated: false, deadline_ms: u64::MAX };
        let staged = if i.written != i.size { Err(Fail::Digest) } else { m.install_commit(updater) };
        let outcome = match &staged { Ok(v) => alloc::format!("staged {}", v), Err(f) => String::from(fail_name(*f)) };
        if !self.audited(m, Some(&o), &request, "commit", &outcome) && staged.is_ok() { return Err(Fail::Audit); }
        staged
    }

    /// The staged release booted on trial with `tries` (`update apply`): audited before the updater is asked, as `init`
    /// restarts the machine at once once it is; only a refusal comes back.
    pub fn update_apply(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, tries: u8) -> Result<(), Fail> {
        let request = alloc::format!("update-apply {} tries", tries);
        if self.out.is_some() || self.inc.is_some() { self.audited(m, Some(o), &request, "busy", "refused"); return Err(Fail::Busy); }
        if !(1..=9).contains(&tries) { self.audited(m, Some(o), &request, "bounds", "refused"); return Err(Fail::Bounds); }
        self.admit(m, badge, o, &request, Some(Ask::Update(policy::Update::Apply)))?;
        if !m.remote_update() { let _ = self.audited(m, Some(o), &request, "remote-update", "off"); return Err(Fail::Denied); }
        if !self.audited(m, Some(o), &request, "updater", "asked") { return Err(Fail::Audit); }
        let applied = m.apply(tries);
        if let Err(f) = applied { let _ = self.audited(m, Some(o), &request, "done", fail_name(f)); }
        applied
    }

    /// Only the installed source and keys may answer. A check never conveys installation authority.
    pub fn update_check(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, apply: bool) -> Result<(u64, u64), Fail> {
        if apply { return Err(self.not_yet(m, badge, o, "update-check-apply", Ask::Update(policy::Update::Apply))); }
        let request = "update-check";
        self.admit(m, badge, o, request, Some(Ask::Update(policy::Update::Check)))?;
        let result = if self.inc.is_some() { Err(Fail::Busy) } else {
            m.discover().and_then(|(version, running)| {
                if o.deadline_ms <= m.uptime_ms() { return Err(Fail::Expired); }
                Ok((if version > running { version } else { 0 }, running))
            })
        };
        let outcome = match result { Ok((0, _)) => "current", Ok(_) => "offered", Err(f) => fail_name(f) };
        if !self.audited(m, Some(o), request, "done", outcome) { return Err(Fail::Audit); }
        result
    }

    /// The updater's view, for the session and the owner.
    pub fn update_state(&mut self, m: &mut dyn Machine, badge: Badge) -> UpdateState {
        if badge == Badge::Other { UpdateState::default() } else { m.update_state().unwrap_or_default() }
    }

    /// Requests the policy may allow but this build cannot do yet: audited, then `unsupported` (or the denial).
    pub fn not_yet(&mut self, m: &mut dyn Machine, badge: Badge, o: &Origin<'_>, request: &str, ask: Ask<'_>) -> Fail {
        match self.admit(m, badge, o, request, Some(ask)) {
            Err(f) => f,
            Ok(()) => { let _ = self.audited(m, Some(o), request, "done", "unsupported"); Fail::Unsupported }
        }
    }

    /// Cancels the open transfer of that command; anything that already ended is `not-found`.
    pub fn cancel(&mut self, m: &mut dyn Machine, badge: Badge, command: &str) -> Result<(), Fail> {
        if badge != Badge::Session { return Err(Fail::Denied); }
        if self.out.as_ref().is_some_and(|t| t.command == command) { self.out = None; }
        else if self.inc.as_ref().is_some_and(|i| i.command == command) {
            match self.inc.take() {
                Some(Incoming { sink: Sink::File { path, .. }, .. }) => m.discard_temporary(&path),
                Some(Incoming { sink: Sink::Package { .. }, .. }) => m.package_discard(),
                _ => {}
            }
        }
        else { return Err(Fail::NotFound); }
        let o = Origin { command, initiator: "", reason: "", truncated: false, deadline_ms: u64::MAX };
        if self.audited(m, Some(&o), "cancel", "allow", "cancelled") { Ok(()) } else { Err(Fail::Audit) }
    }

    /// The owner only: reads the policy again; one that does not parse leaves none loaded.
    pub fn reload_policy(&mut self, m: &mut dyn Machine, badge: Badge) -> Result<(u16, [u8; 32], u16, u64), Fail> {
        if badge != Badge::Owner { return Err(Fail::Denied); }
        let now = m.uptime_ms();
        let parsed = m.policy_file().and_then(|b| Policy::parse(&b).map(|p| (p, crate::sha256::digest(&b))).map_err(|_| Fail::Malformed));
        let result = match parsed {
            Ok((p, sha)) => { self.policy_sha256 = sha; self.policy = Some(p); self.policy_read_ms = now; Ok((policy::VERSION, sha, p.rules(), now)) }
            Err(f) => { self.policy = None; Err(f) }
        };
        let text = match &result { Ok(_) => alloc::format!("policy {}", hex(&self.policy_sha256)), Err(f) => alloc::format!("policy refused: {}", fail_name(*f)) };
        if !self.audited(m, None, "reload-policy", "owner", &text) { return Err(Fail::Audit); }
        result
    }

    /// The owner only: the last audit lines, newest last.
    pub fn audit_lines(&self, badge: Badge, count: usize) -> Result<Vec<String>, Fail> {
        if badge != Badge::Owner { return Err(Fail::Denied); }
        let skip = self.kept.len().saturating_sub(count.min(AUDIT_KEPT));
        Ok(self.kept.iter().skip(skip).cloned().collect())
    }
}

pub fn fail_name(f: Fail) -> &'static str {
    match f {
        Fail::Denied => "denied", Fail::NotFound => "not-found", Fail::Busy => "busy", Fail::Bounds => "bounds", Fail::Digest => "digest",
        Fail::Exists => "exists", Fail::Expired => "expired", Fail::Audit => "audit", Fail::Io => "io", Fail::Signature => "signature",
        Fail::Older => "older", Fail::Malformed => "malformed", Fail::Cancelled => "cancelled", Fail::Unsupported => "unsupported", Fail::NoPolicy => "no-policy",
        Fail::Format => "format", Fail::Arch => "arch", Fail::System => "system", Fail::Space => "space",
    }
}

/// The contract's name of a package operation.
pub fn operation_name(o: Operation) -> &'static str { match o { Operation::Install => "install", Operation::Reinstall => "reinstall", Operation::Deinstall => "deinstall" } }
