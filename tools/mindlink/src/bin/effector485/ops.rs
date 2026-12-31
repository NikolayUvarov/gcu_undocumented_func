//! effector485's operations, as on Effector (docs/effector.md): each with an id, an idempotency key and a reason; queued,
//! run one at a time over the cable, read for their status and output, cancelled by id. They are kept in a state file,
//! so a restarted daemon finds its queue and follows the programs it had started. A lease (800-LNK-0021) holds the
//! machine for one session: the others' operations that change it wait, reads pass. Several machines may share the
//! cable, each at its address (800-LNK-0026): an operation and a lease are for one of them, named by its `agent_id`.
use crate::json::{obj, s, Value};
use crate::stage::Place;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The statuses an operation ends in.
pub const FINAL: [&str; 5] = ["completed", "failed", "cancelled", "timeout", "lost"];
/// The output kept for each operation: its last bytes.
pub const OUTPUT_KEPT: usize = 256 * 1024;
/// A program's limit when the request names none, and the largest.
pub const RUN_TIMEOUT: u64 = 600;
pub const RUN_TIMEOUT_MAX: u64 = 86_400;
/// `stage`'s limit when the request names none: the tree's put, some 10 minutes at 460 800 bit/s, and the update.
pub const STAGE_TIMEOUT: u64 = 3600;
/// Ended operations kept in the state file; the oldest go first.
const ENDED_KEPT: usize = 500;
/// The output kept of all ended operations together, the newest first: the state file is written whole at each change.
const OUTPUTS_KEPT: usize = 2 * 1024 * 1024;

/// The kinds, and the fields each needs besides `kind`, `idempotency_key` and `reason`.
pub const KINDS: [(&str, &[&str]); 20] = [
    ("hello", &[]), ("put", &["file"]), ("get", &["name", "file"]), ("list", &[]), ("stat", &["name"]), ("mkdir", &["name"]),
    ("move", &["from", "to"]), ("delete", &["name"]), ("rmdir", &["name"]), ("run", &["name"]), ("install", &["file"]),
    ("uninstall", &["name"]), ("log", &[]), ("reboot", &[]), ("shell", &["line"]), ("replace", &["unit"]),
    ("key", &["names"]), ("type", &["text"]), ("pointer", &["steps"]), ("stage", &["dir"]),
];
/// The kinds that only read the other end: they pass a lease that is not theirs.
pub const READS: [&str; 5] = ["hello", "log", "list", "stat", "get"];
/// A lease's longest term in minutes; it may be renewed without limit.
pub const LEASE_MINUTES_MAX: u64 = 60;

pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

/// The machine at `address` as the API names it: `link` for the one without an address (a cable of one, as before
/// 800-LNK-0026), `link-<n>` for the others.
pub fn agent_name(address: u8) -> String { if address == 0 { "link".into() } else { format!("link-{address}") } }

pub struct Op {
    pub id: String,
    /// The machine it is for.
    pub agent: String,
    pub kind: String,
    /// The request as submitted.
    pub params: Value,
    pub key: String,
    pub reason: String,
    pub status: String,
    pub created: u64,
    pub started: Option<u64>,
    pub finished: Option<u64>,
    /// The last OUTPUT_KEPT bytes of what it printed or listed, and how many there were in all.
    pub output: Vec<u8>,
    pub output_bytes: u64,
    /// What it came to: exit_code, error, run, pid, size, sha256 and the like.
    pub result: Value,
    /// A cancel asked for and not yet carried out: its key and reason.
    pub cancel: Option<(String, String)>,
    /// A program it started: the other end's run, the output read so far, when it must end.
    pub run: Option<u32>,
    pub cursor: u64,
    pub deadline: Option<u64>,
    /// `stage` after its put: how far the other end's log is read for the updater's verdict.
    pub place: Option<Place>,
    /// The lease it was sent under: while that lasts, it runs when other sessions' operations wait.
    pub session: Option<String>,
}

impl Op {
    pub fn ended(&self) -> bool { FINAL.contains(&self.status.as_str()) }

    pub fn print(&mut self, bytes: &[u8]) {
        self.output.extend_from_slice(bytes);
        self.output_bytes += bytes.len() as u64;
        let over = self.output.len().saturating_sub(OUTPUT_KEPT);
        self.output.drain(..over);
    }

    pub fn finish(&mut self, status: &str) {
        self.status = status.to_string();
        self.finished = Some(now());
        self.cancel = None;
        self.place = None;
    }

    pub fn fail(&mut self, error: &str) {
        self.result.set("error", s(error));
        self.finish("failed");
    }

    /// As the API answers it; `position` in the queue while queued (1 is next).
    pub fn json(&self, position: Option<usize>, full: bool) -> Value {
        let time = |t: Option<u64>| t.map_or(Value::Null, |t| Value::Num(t as f64));
        let mut result = self.result.clone();
        let text = String::from_utf8_lossy(&self.output);
        // The API answers the output's end; the state file keeps all of it.
        let shown = if full { &text[..] } else { tail(&text, 64 * 1024) };
        result.set("stdout", s(shown));
        result.set("output_bytes", Value::Num(self.output_bytes as f64));
        let mut v = obj(vec![
            ("id", s(&self.id)), ("agent_id", s(&self.agent)), ("kind", s(&self.kind)), ("status", s(&self.status)), ("idempotency_key", s(&self.key)),
            ("reason", s(&self.reason)), ("params", self.params.clone()), ("created_at", Value::Num(self.created as f64)),
            ("started_at", time(self.started)), ("finished_at", time(self.finished)), ("result", result),
        ]);
        if let Some(p) = position { v.set("queue_position", Value::Num(p as f64)); }
        if let Some((key, reason)) = &self.cancel { v.set("cancel", obj(vec![("idempotency_key", s(key)), ("reason", s(reason))])); }
        if let Some(session) = &self.session { v.set("reservation_session_id", s(session)); }
        if full {
            if let Some(run) = self.run { v.set("run", Value::Num(run as f64)); v.set("cursor", Value::Num(self.cursor as f64)); }
            if let Some(d) = self.deadline { v.set("deadline", Value::Num(d as f64)); }
            if let Some(p) = &self.place { v.set("place", s(&p.text())); }
        }
        v
    }

    fn from_json(v: &Value) -> Option<Op> {
        let num = |k: &str| v.num(k).map(|n| n as u64);
        let mut result = v.get("result").cloned().unwrap_or(Value::Obj(Vec::new()));
        let stdout = result.str("stdout").unwrap_or("").as_bytes().to_vec();
        let bytes = result.num("output_bytes").unwrap_or(stdout.len() as f64) as u64;
        if let Value::Obj(fields) = &mut result { fields.retain(|(k, _)| k != "stdout" && k != "output_bytes"); }
        Some(Op {
            id: v.str("id")?.to_string(), agent: v.str("agent_id").unwrap_or("link").to_string(), kind: v.str("kind")?.to_string(),
            params: v.get("params")?.clone(),
            key: v.str("idempotency_key")?.to_string(), reason: v.str("reason").unwrap_or("").to_string(),
            status: v.str("status")?.to_string(), created: num("created_at").unwrap_or(0), started: num("started_at"),
            finished: num("finished_at"), output: stdout, output_bytes: bytes, result,
            cancel: v.get("cancel").and_then(|c| Some((c.str("idempotency_key")?.to_string(), c.str("reason")?.to_string()))),
            run: num("run").map(|r| r as u32), cursor: num("cursor").unwrap_or(0), deadline: num("deadline"),
            place: v.str("place").and_then(Place::parse),
            session: v.str("reservation_session_id").map(str::to_string),
        })
    }
}

/// An operation as a command, for the daemon's log: its kind and fields whole, but for the secret a shell line's
/// `tpm seal` takes, which stays out of the log as it does in MIND Core's (link/src/main.rs).
pub fn command(kind: &str, params: &Value) -> String {
    let mut out = kind.to_string();
    if let Value::Obj(fields) = params {
        for (name, value) in fields {
            let text = match value { Value::Str(v) => v.clone(), v => v.text() };
            let text = if kind == "shell" && name == "line" { sealed(&text) } else { text };
            out.push_str(&format!(" {name}={text}"));
        }
    }
    out
}

fn sealed(line: &str) -> String {
    let mut words = line.split_whitespace();
    match (words.next(), words.next()) {
        (Some(a), Some(b)) if a.eq_ignore_ascii_case("tpm") && b.eq_ignore_ascii_case("seal") => format!("{a} {b} [THE SECRET IS NOT LOGGED]"),
        _ => line.to_string(),
    }
}

/// The last `max` bytes of `text`, cut at a character's start.
pub fn tail(text: &str, max: usize) -> &str {
    let mut from = text.len().saturating_sub(max);
    while !text.is_char_boundary(from) { from += 1; }
    &text[from..]
}

/// The alphabet of a lease's session and PIN: no 0, O, 1 or I to misread.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// `n` characters of ALPHABET from SipHash under the keys std draws from the OS for each RandomState.
fn random(n: usize) -> String {
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    let mut out = String::new();
    while out.len() < n {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(DRAWN.fetch_add(1, Ordering::Relaxed));
        h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        let mut v = h.finish();
        for _ in 0..12.min(n - out.len()) { out.push(ALPHABET[(v % 32) as usize] as char); v /= 32; }
    }
    out
}

/// Equal strings, compared in a time that does not depend on where they differ.
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0 }

/// A time of day in UTC, HH:MM:SS.
pub fn utc(t: u64) -> String { format!("{:02}:{:02}:{:02}", t / 3600 % 24, t / 60 % 60, t % 60) }

/// A lease on the machine (800-LNK-0021), as on the Effector server's terminal reservations, but for two things: the
/// others' operations wait rather than being refused, and the lease has a reason everyone sees.
#[derive(Clone, Debug, PartialEq)]
pub struct Lease { pub agent: String, pub session: String, pub pin: String, pub owner: String, pub reason: String, pub created: u64, pub expires: u64, pub minutes: u64, pub renewals: u64 }

impl Lease {
    /// As the API answers it: never with its PIN.
    pub fn json(&self, now: u64) -> Value {
        obj(vec![
            ("session_id", s(&self.session)), ("agent_id", s(&self.agent)), ("owner", s(&self.owner)), ("reason", s(&self.reason)),
            ("created_at", Value::Num(self.created as f64)), ("expires_at", Value::Num(self.expires as f64)),
            ("remaining_seconds", Value::Num(self.expires.saturating_sub(now) as f64)),
            ("duration_minutes", Value::Num(self.minutes as f64)), ("renewal_attempts", Value::Num(self.renewals as f64)),
        ])
    }

    fn from_json(v: &Value) -> Option<Lease> {
        let num = |k: &str| v.num(k).map(|n| n as u64);
        Some(Lease {
            agent: v.str("agent_id").unwrap_or("link").to_string(), session: v.str("session_id")?.to_string(), pin: v.str("pin")?.to_string(), owner: v.str("owner").unwrap_or("").to_string(),
            reason: v.str("reason").unwrap_or("").to_string(), created: num("created_at")?, expires: num("expires_at")?,
            minutes: num("duration_minutes").unwrap_or(LEASE_MINUTES_MAX), renewals: num("renewal_attempts").unwrap_or(0),
        })
    }

    pub fn holder(&self) -> &str { if self.owner.is_empty() { "a session" } else { &self.owner } }

    /// Why another session's operation waits, and why another lease is refused.
    pub fn waiting(&self) -> Value {
        let what = if self.agent == "link" { "the machine" } else { &self.agent };
        let message = format!("{what} is reserved by {} ({}) until {} UTC ({})", self.holder(), self.reason, utc(self.expires), self.session);
        obj(vec![("code", s("terminal_reserved")), ("message", s(&message))])
    }
}

/// What the daemon knows of a machine on the cable: its name in the API, its address, and whether it answers.
#[derive(Default)]
pub struct Link { pub agent: String, pub address: u8, pub port: String, pub online: bool, pub name: String, pub last_seen: u64, pub error: String, pub busy: bool }

/// `changes` counts the changes, so that the page's feeds see one without taking the lock. `links` are the machines
/// on the cable, one for each address the daemon serves; `leases` at most one for each, kept in reservation.json (the
/// machine `link`'s) or reservation-<agent>.json beside the operations. `consoles`: one for each machine, kept only in
/// memory, and on a cable of several one more, `line`, for the bytes outside frames (800-LNK-0039). `hello_held`: why
/// the machines that do not answer get no hello now, `typed` or `printing` (800-LNK-0043).
pub struct State { pub ops: Vec<Op>, next: u64, file: PathBuf, pub links: Vec<Link>, dirty: bool, pub changes: Arc<AtomicU64>, pub leases: Vec<Lease>,
                   pub consoles: Vec<crate::console::Console>, pub hello_held: Option<&'static str> }

/// Why a machine that is online is given nothing but reads for now (000-LNK-0066, 000-LNK-0069).
const BUSY: &str = "its shell runs a line: until it ends only reads are asked of the machine";

/// How a `stage` ends that heard nothing more of its update, and what it leaves.
const NO_VERDICT: &str = "the updater gave no verdict in the time given";
const LEFT: &str = "the release stays at the other end, whose updater may still take it\n";

/// The console of the bytes outside frames on a cable of several machines.
pub const LINE: &str = "line";

/// Where a machine's lease is kept.
fn lease_file(dir: &Path, agent: &str) -> PathBuf {
    dir.join(if agent == "link" { "reservation.json".to_string() } else { format!("reservation-{agent}.json") })
}

/// Writes `file` whole: a new file put on the disk, then renamed over the old, so neither a crash nor a power cut leaves
/// a part of one (800-LNK-0070: without the flush a restart of the PC left the new name on a file of zeros).
fn write_whole(file: &Path, text: &str) -> std::io::Result<()> {
    let part = file.with_extension("json.part");
    let mut out = std::fs::File::create(&part)?;
    std::io::Write::write_all(&mut out, text.as_bytes())?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&part, file)
}

/// What `read` makes of the JSON in `file`; none when there is no such file. A damaged file is set aside under a name of
/// its own and said, not a reason to refuse the start: the cable is a machine's way back (800-LNK-0070).
fn read_kept<T>(file: &Path, lost: &str, read: impl Fn(&Value) -> Option<T>) -> Result<Option<T>, String> {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let parsed = std::str::from_utf8(&bytes).map_err(|e| e.to_string()).and_then(|t| crate::json::parse(t))
        .and_then(|v| read(&v).ok_or_else(|| "not what is kept there".to_string()));
    let why = match parsed { Ok(v) => return Ok(Some(v)), Err(why) => why };
    let aside = file.with_extension(format!("damaged-{}", crate::ops::now()));
    std::fs::rename(file, &aside).map_err(|e| format!("{}: damaged ({why}), and not set aside: {e}", file.display()))?;
    eprintln!("effector485: {}: damaged ({why}); kept as {}. {lost}", file.display(), aside.display());
    Ok(None)
}

#[derive(Debug)]
pub enum Submitted { New(usize), Again(usize) }

impl State {
    /// The state kept in `dir`, for the machines at `addresses` on `port`: queued operations wait again; a program being
    /// followed is followed again; anything else that was running when the daemon stopped is lost, and so is what was
    /// for a machine the daemon no longer serves.
    pub fn load(dir: &Path, port: &str, addresses: &[u8]) -> Result<State, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = dir.join("operations.json");
        let mut ops = read_kept(&file, "The queue and the results start empty: an idempotency key used before is new again", |v| match v {
            Value::Arr(items) => Some(items.iter().filter_map(Op::from_json).collect::<Vec<Op>>()),
            _ => None,
        })?.unwrap_or_default();
        for op in ops.iter_mut().filter(|o| o.status == "running" && o.run.is_none() && o.place.is_none()) {
            op.fail("the daemon stopped while this ran; whether it finished on the other end is not known");
            op.status = "lost".into();
        }
        let links: Vec<Link> = addresses.iter().map(|&a| Link { agent: agent_name(a), address: a, port: port.to_string(), ..Link::default() }).collect();
        let served = links.iter().map(|l| l.agent.as_str()).collect::<Vec<_>>().join(", ");
        for op in ops.iter_mut().filter(|o| !o.ended() && !links.iter().any(|l| l.agent == o.agent)) {
            op.fail(&format!("the daemon no longer serves {} (it serves {served})", op.agent));
            op.status = "lost".into();
        }
        let next = ops.iter().filter_map(|o| o.id.rsplit('-').next()?.parse::<u64>().ok()).max().unwrap_or(0) + 1;
        // A lease outlives a restart; one whose time is up ends at the first look.
        let mut leases = Vec::new();
        for link in &links {
            let lost = "The lease it held is gone: its holder reserves the machine again";
            let Some(mut l) = read_kept(&lease_file(dir, &link.agent), lost, Lease::from_json)? else { continue };
            l.agent = link.agent.clone();
            leases.push(l);
        }
        let consoles = (0..links.len() + usize::from(links.len() > 1)).map(|_| crate::console::Console::new()).collect();
        let mut state = State { ops, next, file, links, dirty: false, changes: Arc::default(), leases, consoles, hello_held: None };
        // A file an older daemon left with every output in it.
        state.prune();
        Ok(state)
    }

    /// Writes the state file when something changed.
    pub fn save(&mut self) {
        if !self.dirty { return; }
        let text = Value::Arr(self.ops.iter().map(|o| o.json(None, true)).collect()).text();
        if write_whole(&self.file, &text).is_ok() { self.dirty = false; }
        else { eprintln!("effector485: {} could not be written", self.file.display()); }
    }

    /// The oldest ended operations dropped beyond ENDED_KEPT, and the outputs of the older ones beyond OUTPUTS_KEPT:
    /// `output_bytes` still says how much there was. It moves every later index, so only the worker calls it, between
    /// operations, where no index is held: a route that pruned inside `save` read past the end and poisoned the state's
    /// lock (800-LNK-0022).
    pub fn prune(&mut self) {
        let (mut ended, mut bytes, mut changed) = (0, 0, false);
        for op in self.ops.iter_mut().rev().filter(|o| o.ended()) {
            ended += 1;
            bytes += op.output.len();
            if bytes > OUTPUTS_KEPT && !op.output.is_empty() { op.output = Vec::new(); changed = true; }
        }
        if ended > ENDED_KEPT {
            let mut over = ended - ENDED_KEPT;
            self.ops.retain(|o| { let drop = over > 0 && o.ended(); over -= usize::from(drop); !drop });
            changed = true;
        }
        if changed { self.touch(); }
    }

    pub fn touch(&mut self) { self.dirty = true; self.changed(); }

    /// A change the state file does not keep: the cable's other end came or went.
    pub fn changed(&self) { self.changes.fetch_add(1, Ordering::Release); }

    pub fn position(&self, index: usize) -> Option<usize> {
        (self.ops[index].status == "queued").then(|| self.ops[..=index].iter().filter(|o| o.status == "queued").count())
    }

    pub fn find(&self, id: &str) -> Option<usize> { self.ops.iter().position(|o| o.id == id) }

    /// An operation as the API answers it: its place in the queue, and why it waits while a lease holds it back.
    pub fn view(&self, index: usize, now: u64) -> Value {
        let mut v = self.ops[index].json(self.position(index), false);
        if let Some(w) = self.waiting(&self.ops[index], now) { v.set("waiting", w); }
        v
    }

    /// The machines' names, for a message.
    pub fn agents(&self) -> String { self.links.iter().map(|l| l.agent.as_str()).collect::<Vec<_>>().join(", ") }

    /// The machine a request names by `agent_id`; on a cable of one, that one when it names none.
    pub fn agent_of(&self, request: &Value) -> Result<String, String> {
        match request.str("agent_id") {
            Some(a) if self.links.iter().any(|l| l.agent == a) => Ok(a.to_string()),
            Some(a) => Err(format!("no machine {a:?} on this cable: {}", self.agents())),
            None if self.links.len() == 1 => Ok(self.links[0].agent.clone()),
            None => Err(format!("this cable has several machines: name one with \"agent_id\" ({})", self.agents())),
        }
    }

    /// A new operation from a request, or the one its idempotency key already made; `session` is the lease the request
    /// holds.
    pub fn submit(&mut self, request: &Value, session: Option<String>) -> Result<Submitted, String> {
        let kind = request.str("kind").ok_or("\"kind\" is missing")?;
        let key = request.str("idempotency_key").filter(|k| !k.is_empty()).ok_or("\"idempotency_key\" is missing")?;
        let reason = request.str("reason").filter(|r| !r.is_empty()).ok_or("\"reason\" is missing")?;
        if let Some(i) = self.ops.iter().position(|o| o.key == key) {
            if self.ops[i].kind != kind { return Err(format!("the idempotency key {key} was used for a {} operation", self.ops[i].kind)); }
            if request.str("agent_id").is_some_and(|a| a != self.ops[i].agent) { return Err(format!("the idempotency key {key} was used for {}", self.ops[i].agent)); }
            return Ok(Submitted::Again(i));
        }
        let agent = self.agent_of(request)?;
        let needs = KINDS.iter().find(|(k, _)| *k == kind).ok_or_else(|| format!("no kind {kind:?}: {}", KINDS.map(|k| k.0).join(", ")))?.1;
        for field in needs { if request.str(field).is_none_or(str::is_empty) { return Err(format!("a {kind} needs \"{field}\"")); } }
        for field in ["file", "dir"] {
            if let Some(f) = request.str(field) { if !Path::new(f).is_absolute() { return Err(format!("\"{field}\" must be an absolute path on this machine")); } }
        }
        if let Some(t) = request.num("timeout_seconds") { if t < 1.0 || t > RUN_TIMEOUT_MAX as f64 { return Err(format!("\"timeout_seconds\" is 1 to {RUN_TIMEOUT_MAX}")); } }
        let mut params = request.clone();
        if let Value::Obj(fields) = &mut params { fields.retain(|(k, _)| !matches!(k.as_str(), "kind" | "idempotency_key" | "reason" | "agent_id")); }
        let id = format!("e485-{:x}-{}", now(), self.next);
        self.next += 1;
        self.ops.push(Op {
            id, agent, kind: kind.into(), params, key: key.into(), reason: reason.into(), status: "queued".into(), created: now(),
            started: None, finished: None, output: Vec::new(), output_bytes: 0, result: Value::Obj(Vec::new()), cancel: None,
            run: None, cursor: 0, deadline: None, place: None, session,
        });
        self.touch();
        Ok(Submitted::New(self.ops.len() - 1))
    }

    /// Asks operation `id` to be cancelled: a queued one is at once, a running one by the worker.
    pub fn cancel(&mut self, id: &str, key: &str, reason: &str) -> Result<usize, (u16, String)> {
        let i = self.find(id).ok_or((404, format!("no operation {id}")))?;
        let op = &mut self.ops[i];
        if op.ended() { return Ok(i); }
        if op.status == "queued" {
            op.result.set("cancel_reason", s(reason));
            op.finish("cancelled");
        } else {
            op.cancel = Some((key.to_string(), reason.to_string()));
        }
        self.touch();
        Ok(i)
    }

    pub fn queued(&self, agent: &str) -> usize { self.ops.iter().filter(|o| o.status == "queued" && o.agent == agent).count() }
    pub fn running(&self, agent: &str) -> usize { self.ops.iter().filter(|o| o.status == "running" && o.agent == agent).count() }

    /// A machine's lease, while its time lasts.
    pub fn lease_at(&self, agent: &str, now: u64) -> Option<&Lease> { self.leases.iter().find(|l| l.agent == agent && l.expires > now) }

    /// The console `agent` names: a machine's, or `line` on a cable of several.
    pub fn console_of(&self, agent: &str) -> Option<usize> {
        if agent == LINE && self.links.len() > 1 { return Some(self.links.len()); }
        self.links.iter().position(|l| l.agent == agent)
    }

    /// Where the bytes outside frames go: the machine's console on a cable of one, else `line`'s.
    pub fn stray_console(&self) -> usize { if self.links.len() > 1 { self.links.len() } else { 0 } }

    /// The line's mode (800-LNK-0043): `link` while a machine on it answers, else `console`, its bytes as they are.
    pub fn mode(&self) -> &'static str { if self.links.iter().any(|l| l.online) { "link" } else { "console" } }

    /// The line is typed on as a console: no hello goes out on it.
    pub fn hushed(&self) -> bool { self.consoles[self.stray_console()].hushed() }

    /// The machines as the API and the page show them: whether each answers, its queue and its lease.
    pub fn endpoints(&self, now: u64) -> Vec<Value> {
        self.links.iter().map(|l| obj(vec![
            ("agent_id", s(&l.agent)), ("address", Value::Num(l.address as f64)), ("port", s(&l.port)), ("online", Value::Bool(l.online)), ("mode", s(self.mode())),
            ("hello_held", if l.online { Value::Null } else { self.hello_held.map_or(Value::Null, s) }),
            ("name", s(&l.name)), ("last_seen", Value::Num(l.last_seen as f64)), ("error", s(&l.error)), ("busy", if l.busy { s(BUSY) } else { Value::Null }), ("parallel_limit", Value::Num(1.0)),
            ("queued", Value::Num(self.queued(&l.agent) as f64)), ("running", Value::Num(self.running(&l.agent) as f64)),
            ("reservation", self.lease_at(&l.agent, now).map_or(Value::Null, |lease| lease.json(now))),
        ])).collect()
    }

    /// Whether `op` may start now: no lease on its machine, the holder's own, or a read.
    pub fn may_run(&self, op: &Op, now: u64) -> bool {
        self.lease_at(&op.agent, now).is_none_or(|l| READS.contains(&op.kind.as_str()) || op.session.as_deref() == Some(l.session.as_str()))
    }

    /// Why a queued operation waits, when a lease that is not its own holds its machine.
    pub fn waiting(&self, op: &Op, now: u64) -> Option<Value> {
        if op.status != "queued" || self.may_run(op, now) { return None; }
        self.lease_at(&op.agent, now).map(Lease::waiting)
    }

    /// A new lease of `minutes` on `agent`, or the one held there already.
    pub fn reserve(&mut self, agent: &str, minutes: u64, reason: &str, owner: &str, now: u64) -> Result<Lease, Lease> {
        self.expire(now);
        if let Some(l) = self.leases.iter().find(|l| l.agent == agent) { return Err(l.clone()); }
        let l = Lease { agent: agent.into(), session: format!("R-{}", random(8)), pin: random(12), owner: owner.into(), reason: reason.into(),
                        created: now, expires: now + minutes * 60, minutes, renewals: 0 };
        eprintln!("effector485: the reservation {} of {}{} began, until {} UTC: {}", l.session, l.holder(), self.on(agent), utc(l.expires), l.reason);
        self.leases.push(l.clone());
        self.lease_changed(agent);
        Ok(l)
    }

    /// " on <agent>" in the log when the cable has several machines.
    fn on(&self, agent: &str) -> String { if self.links.len() > 1 { format!(" on {agent}") } else { String::new() } }

    /// Which lease `session` is, when it is held with `pin`.
    fn held(&self, session: &str, pin: &str, now: u64) -> Result<usize, String> {
        match self.leases.iter().position(|l| l.session == session && l.expires > now) {
            Some(i) if same(&self.leases[i].pin, pin) => Ok(i),
            Some(_) => Err(format!("the PIN of the reservation {session} is wrong")),
            None => Err(format!("the reservation {session} is not held (expired or released)")),
        }
    }

    /// Whether the lease `session` is held on `agent`, with `pin`.
    pub fn holds(&self, agent: &str, session: &str, pin: &str, now: u64) -> Result<(), String> {
        let i = self.held(session, pin, now)?;
        if self.leases[i].agent != agent { return Err(format!("the reservation {session} holds {}, not {agent}", self.leases[i].agent)); }
        Ok(())
    }

    /// The lease made to last `minutes` (its own term when none) from now.
    pub fn renew(&mut self, session: &str, pin: &str, minutes: Option<u64>, now: u64) -> Result<Lease, String> {
        let i = self.held(session, pin, now)?;
        let l = &mut self.leases[i];
        l.minutes = minutes.unwrap_or(l.minutes);
        (l.expires, l.renewals) = (now + l.minutes * 60, l.renewals + 1);
        let l = l.clone();
        self.lease_changed(&l.agent);
        Ok(l)
    }

    pub fn release(&mut self, session: &str, pin: &str, now: u64) -> Result<Lease, String> {
        let i = self.held(session, pin, now)?;
        Ok(self.end(i, "released"))
    }

    /// Ends the leases whose time is up.
    pub fn expire(&mut self, now: u64) {
        while let Some(i) = self.leases.iter().position(|l| l.expires <= now) { self.end(i, "expired"); }
        // A `stage` that waits for the updater ends here, whether or not the other end answers: nothing there is stopped.
        let mut ended = false;
        for op in self.ops.iter_mut().filter(|o| o.status == "running" && o.place.is_some()) {
            if op.cancel.is_some() { op.finish("cancelled"); }
            else if op.deadline.is_some_and(|d| now >= d) { op.result.set("error", s(NO_VERDICT)); op.finish("timeout"); }
            else { continue; }
            op.print(LEFT.as_bytes());
            ended = true;
        }
        if ended { self.touch(); }
    }

    fn end(&mut self, i: usize, how: &str) -> Lease {
        let l = self.leases.remove(i);
        eprintln!("effector485: the reservation {} of {}{} ended: {how}", l.session, l.holder(), self.on(&l.agent));
        self.lease_changed(&l.agent);
        l
    }

    /// Writes the machine's reservation file as save() writes the operations, or removes it with the lease; the feeds
    /// see the change.
    fn lease_changed(&mut self, agent: &str) {
        let file = lease_file(self.file.parent().unwrap_or(Path::new(".")), agent);
        let written = match self.leases.iter().find(|l| l.agent == agent) {
            Some(l) => {
                let mut v = l.json(l.created);
                if let Value::Obj(fields) = &mut v { fields.retain(|(k, _)| k != "remaining_seconds"); }
                v.set("pin", s(&l.pin));
                write_whole(&file, &v.text())
            }
            None => std::fs::remove_file(&file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
        };
        if written.is_err() { eprintln!("effector485: {} could not be written", file.display()); }
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::{command, utc, Op, State, Submitted, ALPHABET};
    use crate::json::parse;

    #[test]
    fn a_lease_holds_back_others_and_ends_at_its_time() {
        let dir = std::env::temp_dir().join(format!("effector485-lease-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let mut st = State::load(&dir, "test", &[0]).unwrap();
        let t = 1_000_000;
        let l = st.reserve("link", 5, "test: a slot update", "EFF", t).unwrap();
        assert!(l.session.starts_with("R-") && l.session.len() == 10 && l.pin.len() == 12, "{l:?}");
        assert!(l.session[2..].bytes().chain(l.pin.bytes()).all(|b| ALPHABET.contains(&b)), "{l:?}");
        assert_eq!(st.reserve("link", 5, "test: another", "DRV", t + 1).unwrap_err(), l);
        let held = l.session.clone();
        // reservation.json brings it back whole, PIN and all.
        assert_eq!(State::load(&dir, "test", &[0]).unwrap().leases, vec![l.clone()]);

        let mut op = |kind: &str, key: &str, session: Option<String>| {
            let request = parse(&format!(r#"{{"kind":"{kind}","name":"x","idempotency_key":"{key}","reason":"test"}}"#)).unwrap();
            match st.submit(&request, session).unwrap() { Submitted::New(i) => i, Submitted::Again(_) => panic!("{key} again") }
        };
        let (theirs, read, mine) = (op("mkdir", "k1", None), op("log", "k2", None), op("mkdir", "k3", Some(l.session.clone())));
        assert!(!st.may_run(&st.ops[theirs], t + 1) && st.may_run(&st.ops[read], t + 1) && st.may_run(&st.ops[mine], t + 1));
        let waiting = st.view(theirs, t + 1);
        let waiting = waiting.get("waiting").unwrap();
        assert_eq!(waiting.str("code"), Some("terminal_reserved"));
        assert_eq!(waiting.str("message"), Some(&*format!("the machine is reserved by EFF (test: a slot update) until 13:51:40 UTC ({})", l.session)));
        assert!(st.view(read, t + 1).get("waiting").is_none() && st.view(mine, t + 1).get("waiting").is_none());
        assert!(st.holds("link", &l.session, "WRONGWRONGWR", t + 1).unwrap_err().contains("PIN"));
        assert!(st.holds("link", "R-AAAAAAAA", &l.pin, t + 1).unwrap_err().contains("not held"));

        // A renewal counts from now; the lease ends at its time, and its file with it.
        let r = st.renew(&l.session, &l.pin, Some(1), t + 200).unwrap();
        assert_eq!((r.expires, r.minutes, r.renewals), (t + 260, 1, 1));
        st.expire(t + 259);
        assert!(!st.leases.is_empty() && !st.may_run(&st.ops[theirs], t + 259));
        assert!(st.may_run(&st.ops[theirs], t + 260) && st.renew(&l.session, &l.pin, None, t + 260).is_err());
        st.expire(t + 260);
        assert!(st.leases.is_empty() && !dir.join("reservation.json").exists());
        assert!(State::load(&dir, "test", &[0]).unwrap().leases.is_empty());

        let l = st.reserve("link", 1, "test: released", "", t + 300).unwrap();
        assert!(st.view(theirs, t + 300).get("waiting").unwrap().str("message").unwrap().contains("reserved by a session (test: released)"));
        assert!(st.release(&l.session, "WRONGWRONGWR", t + 301).is_err() && !st.leases.is_empty());
        assert_eq!(st.release(&l.session, &l.pin, t + 301).unwrap(), l);
        assert!(st.leases.is_empty() && !dir.join("reservation.json").exists());

        // An operation keeps its lease in the state file; one written before leases loads without one.
        assert_eq!(Op::from_json(&st.ops[mine].json(None, true)).unwrap().session, Some(held));
        let old = parse(r#"{"id":"e485-1-1","kind":"hello","params":{},"idempotency_key":"k","status":"completed"}"#).unwrap();
        assert_eq!(Op::from_json(&old).unwrap().session, None);
        assert_eq!(utc(t), "13:46:40");
        std::fs::remove_dir_all(&dir).ok();
    }

    // 800-LNK-0071: a day of log pulls made a state file of 57 MB, written whole at each change.
    #[test]
    fn the_outputs_of_older_operations_are_let_go() {
        let dir = std::env::temp_dir().join(format!("effector485-outputs-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let mut st = State::load(&dir, "test", &[0]).unwrap();
        for n in 0..20 {
            let r = parse(&format!(r#"{{"kind":"log","idempotency_key":"k{n}","reason":"r"}}"#)).unwrap();
            let Ok(Submitted::New(i)) = st.submit(&r, None) else { panic!("submit {n}") };
            st.ops[i].print(&vec![b'a'; super::OUTPUT_KEPT + 5]);
            if n > 0 { st.ops[i].finish("completed"); }
        }
        st.prune();
        // The one that has not ended keeps its output; of the ended ones the newest eight do.
        let kept: Vec<usize> = (0..20).filter(|&i| !st.ops[i].output.is_empty()).collect();
        assert_eq!(kept, [0, 12, 13, 14, 15, 16, 17, 18, 19]);
        assert!(st.ops.iter().all(|o| o.output_bytes == super::OUTPUT_KEPT as u64 + 5));
        st.save();
        assert!(std::fs::metadata(dir.join("operations.json")).unwrap().len() < 3 * 1024 * 1024);
        // A key used before is still known, after a restart too.
        let mut again = State::load(&dir, "test", &[0]).unwrap();
        assert_eq!((again.ops.len(), again.ops[1].output_bytes, again.ops[1].output.len()), (20, super::OUTPUT_KEPT as u64 + 5, 0));
        assert!(matches!(again.submit(&parse(r#"{"kind":"log","idempotency_key":"k3","reason":"r"}"#).unwrap(), None), Ok(Submitted::Again(3))));
        // Nothing more to let go: the file is not written again.
        again.prune();
        assert!(!again.dirty);
        std::fs::remove_dir_all(&dir).ok();
    }

    // 800-LNK-0026: several machines on the cable; an operation and a lease are for one of them.
    #[test]
    fn several_machines_each_with_its_queue_and_lease() {
        let dir = std::env::temp_dir().join(format!("effector485-machines-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let mut st = State::load(&dir, "test", &[1, 2]).unwrap();
        let t = 1_000_000;
        let request = |agent: Option<&str>, key: &str| {
            let a = agent.map_or(String::new(), |a| format!(r#""agent_id":"{a}","#));
            parse(&format!(r#"{{{a}"kind":"mkdir","name":"x","idempotency_key":"{key}","reason":"test"}}"#)).unwrap()
        };
        assert!(st.submit(&request(None, "k0"), None).unwrap_err().contains("name one with \"agent_id\" (link-1, link-2)"));
        assert!(st.submit(&request(Some("link"), "k0"), None).unwrap_err().contains("no machine \"link\""));
        let Ok(Submitted::New(one)) = st.submit(&request(Some("link-1"), "k1"), None) else { panic!() };
        let Ok(Submitted::New(two)) = st.submit(&request(Some("link-2"), "k2"), None) else { panic!() };
        assert!(matches!(st.submit(&request(Some("link-1"), "k1"), None), Ok(Submitted::Again(i)) if i == one));
        assert!(st.submit(&request(Some("link-2"), "k1"), None).unwrap_err().contains("was used for link-1"));
        assert_eq!((st.ops[one].agent.as_str(), st.ops[two].agent.as_str()), ("link-1", "link-2"));
        assert!(st.ops[one].params.get("agent_id").is_none());

        // A lease on link-1 holds back link-1's operations alone, and is not a lease on link-2.
        let l = st.reserve("link-1", 5, "test: an update", "EFF", t).unwrap();
        assert!(!st.may_run(&st.ops[one], t + 1) && st.may_run(&st.ops[two], t + 1));
        assert!(st.view(one, t + 1).get("waiting").unwrap().str("message").unwrap().starts_with("link-1 is reserved by EFF"));
        assert!(st.holds("link-1", &l.session, &l.pin, t + 1).is_ok());
        assert!(st.holds("link-2", &l.session, &l.pin, t + 1).unwrap_err().contains("holds link-1, not link-2"));
        let other = st.reserve("link-2", 5, "test: another", "DRV", t + 2).unwrap();
        assert_eq!(st.queued("link-1") + st.queued("link-2"), 2);
        assert!(dir.join("reservation-link-1.json").exists() && dir.join("reservation-link-2.json").exists());
        st.save();
        let back = State::load(&dir, "test", &[1, 2]).unwrap();
        assert_eq!(back.leases.len(), 2);
        assert_eq!(back.ops[one].agent, "link-1");
        st.release(&l.session, &l.pin, t + 3).unwrap();
        assert!(st.may_run(&st.ops[one], t + 3) && !dir.join("reservation-link-1.json").exists());
        assert_eq!(st.lease_at("link-2", t + 3).map(|l| l.session.clone()), Some(other.session));

        // A daemon that no longer serves link-2 loses its queued operation, and keeps link-1's.
        st.save();
        let fewer = State::load(&dir, "test", &[1]).unwrap();
        assert_eq!((fewer.ops[one].status.as_str(), fewer.ops[two].status.as_str()), ("queued", "lost"));
        assert!(fewer.leases.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    // What a power cut left on 2026-12-30: the file at its length, all zeros. The daemon starts, with the file kept aside.
    #[test]
    fn a_damaged_file_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("effector485-damaged-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let request = parse(r#"{"kind":"mkdir","name":"x","idempotency_key":"k","reason":"test"}"#).unwrap();
        for damage in [&[0u8; 300][..], b"[{", b"{}", b"\xFF\xFE", b""] {
            let mut st = State::load(&dir, "test", &[0]).unwrap();
            assert!(st.ops.is_empty() && st.leases.is_empty(), "{damage:?}");
            assert!(matches!(st.submit(&request, None), Ok(Submitted::New(_))));
            st.reserve("link", 5, "test", "LNK", super::now()).unwrap();
            st.save();
            assert_eq!(State::load(&dir, "test", &[0]).map(|s| (s.ops.len(), s.leases.len())), Ok((1, 1)));
            for file in ["operations.json", "reservation.json"] { std::fs::write(dir.join(file), damage).unwrap(); }
        }
        State::load(&dir, "test", &[0]).unwrap();
        let mut kept: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        kept.retain(|n| !n.contains(".damaged-"));
        assert_eq!(kept, Vec::<String>::new(), "only the files set aside are left");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_command_whole_but_a_seal() {
        let c = |kind, json| command(kind, &parse(json).unwrap());
        assert_eq!(c("shell", r#"{"line":"netpolicy add netcheck 10.0.2.9 icmp"}"#), "shell line=netpolicy add netcheck 10.0.2.9 icmp");
        assert_eq!(c("shell", r#"{"line":"TPM  seal hunter2 more"}"#), "shell line=TPM seal [THE SECRET IS NOT LOGGED]");
        assert_eq!(c("run", r#"{"name":"netcheck","args":"ping:1.2.3.4","timeout_seconds":30}"#), "run name=netcheck args=ping:1.2.3.4 timeout_seconds=30");
        assert_eq!(c("replace", r#"{"unit":"rtc","back":true}"#), "replace unit=rtc back=true");
    }
}
