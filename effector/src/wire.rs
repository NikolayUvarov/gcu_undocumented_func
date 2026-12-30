//! The agent's side of contract 1.0 (docs/effector/protocol.md): request bodies written by `json`, and the server's
//! answers read from the values the parser service gives (750-EFF-0006). A missing or mistyped field, a duplicate key
//! or too many values refuses the answer; unknown fields are skipped.
use crate::json::Writer;
use crate::session::Command;

/// The largest answer the agent reads, in values: contract 1.0's bound (docs/effector/protocol.md), which `parse` keeps too.
pub const VALUES_MAX: usize = 1024;
pub const COMMANDS_MAX: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Object, Array, String, Number, True, False, Null }

/// One value as `parse.json` answers it: kind, the index of its object or array, its key, its text.
#[derive(Clone, Copy, Debug)]
pub struct Value<'a> { pub kind: Kind, pub parent: Option<u16>, pub key: &'a str, pub text: &'a str }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Shape, Duplicate, Missing, Type, Bounds, Write }

impl From<crate::json::Error> for Error { fn from(_: crate::json::Error) -> Self { Error::Write } }

/// What the heartbeat says (contract 1.0's minimal heartbeat; 1.2: the command held and the load).
#[derive(Clone, Copy, Debug)]
pub struct Heartbeat<'a> {
    pub agent_id: &'a str,
    pub hostname: &'a str,
    pub arch: &'a str,
    pub agent_version: &'a str,
    pub stopping: bool,
    pub agent_time: Option<&'a str>,
    /// The command the agent holds until the server takes its answer: its one slot is occupied meanwhile, so the server
    /// does not take idle reports for an unconfirmed execution (Effector ahelp, `agent_execution_unconfirmed`).
    pub busy: Option<Busy<'a>>,
    /// The one-minute load, for the server's load gate.
    pub load: Option<Load>,
    /// A fallback's report (801's S2, 801-EFF-0029): the server's `update` field.
    pub update: Option<Fallback<'a>>,
    /// The agent's state is on the RAM disk of a live boot, gone at the next one (205-EFF-0042): sent as
    /// `state_persistence: "volatile"`, which the server does not keep yet (its JSON decoding passes it by).
    pub volatile: bool,
    /// The server's native contract 1.6 (750-EFF-0044, its task 114): this boot's ID, whether the owner allows a
    /// restart, and whether an update's trial is unsettled; the server sends `reboot` only to an agent that says these.
    pub native: Native<'a>,
    /// Single-use LAN operations offered (750-EFF-0046): only when the owner set them up and they can be served.
    pub direct: Option<DirectOffer<'a>>,
}

/// The native contract's fields (1.6): `boot_id` (1 to 128 letters, digits, `.`, `-`, `_`, new at each boot; none
/// when the agent has none), `reboot_allowed` and `update_trial_pending`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Native<'a> { pub boot_id: &'a str, pub reboot_allowed: bool, pub trial_pending: bool }

/// The native contract this agent speaks.
pub const NATIVE_CONTRACT: &str = "1.6";

/// Whether `id` is a boot ID as the server takes one (its `validBootID`).
pub fn boot_id_valid(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id != "." && id != ".." && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
}

/// Repeat the current heartbeat identity only for the exact live log source.
pub fn ring_boot_id<'a>(path: &str, id: &'a str) -> Option<&'a str> {
    (path == "ring" && boot_id_valid(id)).then_some(id)
}

/// The server's authority over a direct operation (750-EFF-0046): `{"command_id": ID, "direct_check": true}` on
/// `/api/commands/ack`, answered `direct_active` equal to the ID while it holds.
pub fn direct_check<'b>(buf: &'b mut [u8], command: &str) -> Result<&'b [u8], Error> {
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("command_id", command)?;
    w.field_bool("direct_check", true)?;
    w.end()?;
    Ok(w.finish()?)
}

/// One operation done in a LAN session (750-EFF-0050), as reported to the server: never its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectEvent<'a> {
    pub seq: u64, pub op: &'a str,
    /// The command (`exec`) or the path (`put`, `get`).
    pub subject: &'a str,
    /// For `put` and `get`: the size and SHA-256 moved; 0 and empty otherwise.
    pub size: u64, pub sha256: &'a str,
    pub status: &'a str, pub exit_code: u64, pub error: &'a str, pub at: &'a str,
}

/// A session's report: `{"command_id": ID, "direct_events": [...]}` on `/api/commands/ack`.
pub fn direct_events<'b>(buf: &'b mut [u8], command: &str, events: &[DirectEvent<'_>]) -> Result<&'b [u8], Error> {
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("command_id", command)?;
    w.key("direct_events")?; w.array()?;
    for e in events {
        w.object()?;
        w.field_u64("seq", e.seq)?;
        w.field_str("op", e.op)?;
        w.field_str(if e.op == "exec" { "command" } else { "path" }, e.subject)?;
        if e.op != "exec" { w.field_u64("size", e.size)?; w.field_str("sha256", e.sha256)?; }
        w.field_str("status", e.status)?;
        w.field_u64("exit_code", e.exit_code)?;
        if !e.error.is_empty() { w.field_str("error", e.error)?; }
        w.field_str("at", e.at)?;
        w.end()?;
    }
    w.end()?;
    w.end()?;
    Ok(w.finish()?)
}

/// A LAN session's acceptance (750-EFF-0050, the server's task 121): `{"command_id": ID, "status": "accepted",
/// "direct_session": {"expires_at": T}}` on `/api/commands/ack`, sent once it listens; the operation stays running.
pub fn direct_session_accepted<'b>(buf: &'b mut [u8], command: &str, expires_at: &str) -> Result<&'b [u8], Error> {
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("command_id", command)?;
    w.field_str("status", "accepted")?;
    w.key("direct_session")?; w.object()?; w.field_str("expires_at", expires_at)?; w.end()?;
    w.end()?;
    Ok(w.finish()?)
}

/// Whether the answer to `direct_check` names `command` active.
pub fn direct_active(values: &[Value<'_>], command: &str) -> Result<bool, Error> {
    root(values)?;
    let [active] = members(values, 0, ["direct_active"])?;
    Ok(optional_string(values, active)? == command && !command.is_empty())
}

/// A native `reboot`'s answer before the restart, `{"status":"accepted","boot_id":ID}`, or its refusal or failure,
/// `{"status":"denied"|"failed","error":WHY}` (contract 1.6).
pub fn reboot_result<'b>(buf: &'b mut [u8], status: &str, boot_id: &str, error: &str) -> Result<&'b [u8], Error> {
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("status", status)?;
    if status == "accepted" { w.field_str("boot_id", boot_id)?; } else { w.field_str("error", error)?; }
    w.end()?;
    Ok(w.finish()?)
}

// An ACK for anything but this exact accepted answer cannot trigger a native restart.
pub fn restart_ack_matches(json: &str, boot_id: &str) -> bool {
    let mut buf = [0u8; 256];
    boot_id_valid(boot_id) && reboot_result(&mut buf, "accepted", boot_id, "").is_ok_and(|v| v == json.as_bytes())
}

/// A trial the updater refused and fell back from (801-UPD-0037): the refused version and the updater's line, kept
/// until a trial is confirmed. Sent as `update: {state: "rolled_back", build_number, result}`, the field the server
/// keeps for its other agents' updates (`UpdateStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fallback<'a> { pub version: Option<u64>, pub result: &'a str }

/// The fallback in the updater's `failure`, `version V in slot S, falling back to slot T: WHY`; None for any other.
pub fn fallback(failure: &str) -> Option<Fallback<'_>> {
    let rest = failure.strip_prefix("version ")?;
    if !failure.contains("falling back to slot") { return None; }
    let version = rest.split(' ').next().and_then(|v| v.parse().ok());
    Some(Fallback { version, result: failure })
}

/// The command held: since when (RFC 3339), its ID and action.
#[derive(Clone, Copy, Debug)]
pub struct Busy<'a> { pub since: &'a str, pub command: &'a str, pub action: &'a str }

/// The load as the server reads it on Linux (Effector ahelp, "Load gate"): 100 x the one-minute load average / the
/// cores, and the average itself, both in thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load { pub percent: u64, pub average: u64, pub cores: u16 }

impl Load {
    /// From the load average x 100 and the online cores; none without cores.
    pub fn new(average_x100: u32, cores: u16) -> Option<Self> {
        (cores > 0).then(|| Self { percent: average_x100 as u64 * 1000 / cores as u64, average: average_x100 as u64 * 10, cores })
    }
}

pub fn arch() -> &'static str { if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" } }

pub fn heartbeat<'b>(buf: &'b mut [u8], h: &Heartbeat<'_>) -> Result<&'b [u8], Error> {
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("agent_id", h.agent_id)?;
    w.field_str("hostname", h.hostname)?;
    w.field_str("os_version", "mindcore")?;
    w.field_str("arch", h.arch)?;
    w.field_str("run_mode", "service")?;
    w.field_str("username", "effector")?;
    w.field_str("agent_version", h.agent_version)?;
    w.key("programs")?; w.array()?; w.end()?;
    w.field_str("system_state", if h.stopping { "shutting_down" } else { "running" })?;
    if h.volatile { w.field_str("state_persistence", "volatile")?; }
    w.field_str("native_contract", NATIVE_CONTRACT)?;
    if boot_id_valid(h.native.boot_id) { w.field_str("boot_id", h.native.boot_id)?; }
    w.field_bool("reboot_allowed", h.native.reboot_allowed && boot_id_valid(h.native.boot_id))?;
    w.field_bool("update_trial_pending", h.native.trial_pending)?;
    if let Some(d) = h.direct {
        w.key("direct")?; w.object()?;
        w.field_str("address", d.address)?; w.field_u64("port", d.port as u64)?; w.field_str("certificate_sha256", d.certificate_sha256)?;
        if d.session { w.field_bool("session", true)?; }
        w.end()?;
    }
    w.field_bool("busy", h.busy.is_some())?;
    if let Some(b) = h.busy {
        w.field_str("busy_since", b.since)?;
        w.key("executing_commands")?; w.array()?;
        w.object()?; w.field_str("command_id", b.command)?; w.field_str("action", b.action)?; w.field_str("started_at", b.since)?; w.end()?;
        w.end()?;
    }
    w.field_u64("max_concurrent_commands", 1)?;
    w.field_u64("occupied_queues", h.busy.is_some() as u64)?;
    w.field_u64("free_slots", h.busy.is_none() as u64)?;
    w.field_bool("config_auto_update_enabled", false)?;
    w.field_str("transport_mode", "https_only")?;
    w.field_str("transport", "https")?;
    // Its actions run within their fixed budget: no reservation extends one (Effector ahelp, build 232, the fixed mode).
    w.field_bool("renewable_execution_timeout", false)?;
    if let Some(t) = h.agent_time { w.field_str("agent_time", t)?; }
    if let Some(f) = h.update {
        w.key("update")?; w.object()?;
        w.field_str("state", "rolled_back")?;
        if let Some(v) = f.version { w.field_u64("build_number", v)?; }
        w.field_str("result", f.result)?;
        w.end()?;
    }
    if let Some(l) = h.load {
        w.key("load")?; w.object()?;
        w.field_decimal("load_percent", l.percent)?; w.field_decimal("load_average", l.average)?; w.field_u64("cpu_cores", l.cores as u64)?;
        w.end()?;
    }
    w.end()?;
    Ok(w.finish()?)
}

/// `{"command_id": ID, "result": RESULT}`: the result is the command's JSON result as a string (contract 1.0).
pub fn ack<'b>(buf: &'b mut [u8], command_id: &str, result_json: &str) -> Result<&'b [u8], Error> {
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("command_id", command_id)?;
    w.field_str("result", result_json)?;
    w.end()?;
    Ok(w.finish()?)
}

/// A completed result whose `stdout` says what was done: a delivery's `delivered PATH SIZE SHA256` (contract 1.3).
pub fn completed_result<'b>(buf: &'b mut [u8], stdout: &str) -> Result<&'b [u8], Error> { exec_result(buf, 0, stdout, "") }

/// A command's result as the other agents report one: `completed` with exit status 0, else `failed` with the status
/// and `error` (`exit status N`).
pub fn exec_result<'b>(buf: &'b mut [u8], exit_code: u64, stdout: &str, error: &str) -> Result<&'b [u8], Error> {
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("status", if exit_code == 0 { "completed" } else { "failed" })?;
    w.field_u64("exit_code", exit_code)?;
    w.field_str("stdout", stdout)?;
    w.field_str("stderr", "")?;
    w.field_bool("truncated", false)?;
    w.field_str("run_as", "effector")?;
    if exit_code != 0 { w.field_str("error", error)?; }
    w.end()?;
    Ok(w.finish()?)
}

/// What an answer carries back (contract 1.1, as the server's other agents send screenshots): its bytes go into the
/// result as base64, which the server keeps as the operation's artifact. `picture`: a PNG's width and height.
#[derive(Clone, Copy, Debug)]
pub struct Artifact<'a> { pub name: &'a str, pub content_type: &'a str, pub size: u64, pub sha256: &'a str, pub truncated: bool, pub picture: Option<(u32, u32)> }

/// What follows an artifact's base64 text in its ACK: the end of the data string, of the artifact, of the result, of
/// the ACK (the result is a string, so its quotes are escaped).
pub const ARTIFACT_SUFFIX: &[u8] = b"\\\"}}\"}";

/// The ACK of a completed result with an artifact up to its base64 text, which `ARTIFACT_SUFFIX` follows. The data is
/// the artifact's last member, so the text before it is what `ack` writes with the data empty.
pub fn artifact_ack<'b>(buf: &'b mut [u8], command_id: &str, a: &Artifact<'_>) -> Result<&'b [u8], Error> {
    let mut inner = [0u8; 1024];
    let mut w = Writer::new(&mut inner);
    w.object()?;
    w.field_str("status", "completed")?;
    w.field_u64("exit_code", 0)?;
    w.field_str("stdout", "")?;
    w.field_str("stderr", "")?;
    w.field_bool("truncated", a.truncated)?;
    w.field_str("run_as", "effector")?;
    w.key("artifact")?;
    w.object()?;
    w.field_str("name", a.name)?;
    w.field_str("content_type", a.content_type)?;
    w.field_str("encoding", "base64")?;
    w.field_u64("size", a.size)?;
    w.field_str("sha256", a.sha256)?;
    if let Some((width, height)) = a.picture {
        w.key("metadata")?; w.object()?; w.field_u64("width", width as u64)?; w.field_u64("height", height as u64)?; w.end()?;
    }
    w.field_str("data", "")?;
    w.end()?;
    w.end()?;
    let result = core::str::from_utf8(w.finish()?).map_err(|_| Error::Write)?;
    let n = ack(buf, command_id, result)?.len();
    if !buf[..n].ends_with(ARTIFACT_SUFFIX) { return Err(Error::Write); }
    Ok(&buf[..n - ARTIFACT_SUFFIX.len()])
}

/// The length of `n` bytes as base64 (with padding).
pub fn base64_len(n: u64) -> u64 { n.div_ceil(3) * 4 }

/// `input` as base64 into `out` (at least `base64_len(input.len())` bytes); only the last piece of a stream may have a
/// length that is not a multiple of 3. Returns the bytes written.
pub fn base64(input: &[u8], out: &mut [u8]) -> usize {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut n = 0;
    for group in input.chunks(3) {
        let v = (group[0] as u32) << 16 | (*group.get(1).unwrap_or(&0) as u32) << 8 | *group.get(2).unwrap_or(&0) as u32;
        out[n] = ALPHABET[(v >> 18) as usize & 63];
        out[n + 1] = ALPHABET[(v >> 12) as usize & 63];
        out[n + 2] = if group.len() > 1 { ALPHABET[(v >> 6) as usize & 63] } else { b'=' };
        out[n + 3] = if group.len() > 2 { ALPHABET[v as usize & 63] } else { b'=' };
        n += 4;
    }
    n
}

/// The members of object `at`: refused if a key comes twice; `wanted` keys are returned by position.
fn members<const N: usize>(values: &[Value<'_>], at: usize, wanted: [&str; N]) -> Result<[Option<usize>; N], Error> {
    if values.get(at).map(|v| v.kind) != Some(Kind::Object) { return Err(Error::Shape); }
    let mut found = [None; N];
    for (i, v) in values.iter().enumerate().skip(at + 1) {
        if v.parent != Some(at as u16) { continue; }
        if values[at + 1..i].iter().any(|o| o.parent == Some(at as u16) && o.key == v.key) { return Err(Error::Duplicate); }
        if let Some(slot) = wanted.iter().position(|w| *w == v.key) { found[slot] = Some(i); }
    }
    Ok(found)
}

fn root(values: &[Value<'_>]) -> Result<(), Error> {
    if values.len() > VALUES_MAX { return Err(Error::Bounds); }
    match values.first() { Some(v) if v.kind == Kind::Object && v.parent.is_none() => Ok(()), _ => Err(Error::Shape) }
}

fn string<'a>(values: &[Value<'a>], at: Option<usize>) -> Result<&'a str, Error> {
    let v = values[at.ok_or(Error::Missing)?];
    if v.kind == Kind::String { Ok(v.text) } else { Err(Error::Type) }
}

fn optional_string<'a>(values: &[Value<'a>], at: Option<usize>) -> Result<&'a str, Error> {
    match at { None => Ok(""), Some(i) if values[i].kind == Kind::Null => Ok(""), some => string(values, some) }
}

/// `{"status": "ok", ...}`: what heartbeat, ACK and the deployment result answer on success.
pub fn ok_answer(values: &[Value<'_>]) -> Result<(), Error> {
    root(values)?;
    let [status] = members(values, 0, ["status"])?;
    if string(values, status)? == "ok" { Ok(()) } else { Err(Error::Shape) }
}

/// One command as delivered, with what the gateway's audit will need.
#[derive(Clone, Copy, Debug)]
pub struct Delivered<'a> { pub command: Command<'a>, pub initiator: &'a str, pub reason: &'a str, pub operation: &'a str, pub direct: Option<Direct<'a>> }

/// A `direct_v1` command's `direct` object (750-EFF-0046, the server's task 115): the executor's IPv4, the SHA-256 of
/// its one-time key, and the certificate it pinned. A `direct_session_v1` command's (750-EFF-0050) adds the session's
/// `minutes` (None when not named) and `ops`, the operations it may carry as `direct::OP_*` bits (all three when not named).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Direct<'a> { pub peer: &'a str, pub key_sha256: &'a str, pub certificate_sha256: &'a str, pub minutes: Option<u64>, pub ops: u8 }

/// The heartbeat's offer of single-use LAN operations: the private address, the port, the certificate's SHA-256, and
/// whether the owner allows LAN sessions too (`session`, 750-EFF-0050).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectOffer<'a> { pub address: &'a str, pub port: u16, pub certificate_sha256: &'a str, pub session: bool }

/// A poll's answer: its commands in order, and whether the server waits for the owner to activate this agent.
#[derive(Clone, Copy, Debug)]
pub struct Commands<'a> { pub list: [Option<Delivered<'a>>; COMMANDS_MAX], pub count: usize, pub activation_required: bool }

pub fn commands<'a>(values: &[Value<'a>]) -> Result<Commands<'a>, Error> {
    root(values)?;
    let [list, activation] = members(values, 0, ["commands", "activation_required"])?;
    let activation_required = match activation.map(|i| values[i].kind) {
        None | Some(Kind::False) => false, Some(Kind::True) => true, Some(_) => return Err(Error::Type),
    };
    let mut out = Commands { list: [None; COMMANDS_MAX], count: 0, activation_required };
    let list = list.ok_or(Error::Missing)?;
    match values[list].kind {
        Kind::Null => return Ok(out),
        Kind::Array => {}
        _ => return Err(Error::Type),
    }
    for (i, v) in values.iter().enumerate().skip(list + 1) {
        if v.parent != Some(list as u16) { continue; }
        if out.count == COMMANDS_MAX { return Err(Error::Bounds); }
        let [id, agent, action, program, payload, expires, initiator, reason, operation, direct] =
            members(values, i, ["id", "agent_id", "action", "program_name", "new_hostport", "expires_at", "initiator", "reason", "operation", "direct"])?;
        let direct = match direct.map(|d| values[d].kind) {
            None | Some(Kind::Null) => None,
            Some(Kind::Object) => {
                let d = direct.unwrap();
                let [peer, key, certificate, minutes, ops] = members(values, d, ["peer", "key_sha256", "certificate_sha256", "minutes", "ops"])?;
                let minutes = match minutes.map(|m| values[m]) {
                    None => None,
                    Some(v) if v.kind == Kind::Null => None,
                    Some(v) if v.kind == Kind::Number => Some(v.text.parse::<u64>().map_err(|_| Error::Type)?),
                    Some(_) => return Err(Error::Type),
                };
                let ops = match ops.map(|o| (o, values[o].kind)) {
                    None | Some((_, Kind::Null)) => crate::direct::OP_EXEC | crate::direct::OP_PUT | crate::direct::OP_GET,
                    Some((o, Kind::Array)) => {
                        let mut bits = 0u8;
                        for v in values.iter().skip(o + 1).filter(|v| v.parent == Some(o as u16)) {
                            if v.kind != Kind::String { return Err(Error::Type); }
                            bits |= crate::direct::op_bit(v.text).ok_or(Error::Type)?;
                        }
                        bits
                    }
                    Some(_) => return Err(Error::Type),
                };
                Some(Direct { peer: string(values, peer)?, key_sha256: string(values, key)?, certificate_sha256: string(values, certificate)?, minutes, ops })
            }
            Some(_) => return Err(Error::Type),
        };
        let expires_unix = match optional_string(values, expires)? { "" => None, t => rfc3339(t).ok_or(Error::Type)? };
        out.list[out.count] = Some(Delivered {
            command: Command {
                id: string(values, id)?, agent_id: string(values, agent)?, action: string(values, action)?,
                program: string(values, program)?, payload: string(values, payload)?, expires_unix,
            },
            initiator: optional_string(values, initiator)?, reason: optional_string(values, reason)?,
            operation: optional_string(values, operation)?, direct,
        });
        out.count += 1;
    }
    Ok(out)
}

/// RFC 3339 time to Unix seconds: `None` inside for Go's zero time (no expiry); refused if malformed.
/// A `collect_file` command's payload (`new_hostport`, Effector's `FileTransferOperation`): the path, and the most the
/// server takes if it says; other fields are skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Collect<'a> { pub path: &'a str, pub max_bytes: Option<u64> }

pub fn collect<'a>(values: &[Value<'a>]) -> Result<Collect<'a>, Error> {
    root(values)?;
    let [path, max] = members(values, 0, ["path", "max_bytes"])?;
    let path = string(values, path)?;
    if path.is_empty() || path.len() > 256 { return Err(Error::Bounds); }
    let max_bytes = match max {
        None => None,
        Some(i) if values[i].kind == Kind::Number => Some(values[i].text.parse::<u64>().map_err(|_| Error::Type)?),
        Some(_) => return Err(Error::Type),
    };
    Ok(Collect { path, max_bytes })
}

/// A `deliver_file` payload (Effector's FileTransferOperation): where, how many bytes with which SHA-256, and whether an
/// existing file may be replaced. The gateway's policy decides the path; `max_bytes` bounds the announced size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deliver<'a> { pub path: &'a str, pub size: u64, pub sha256: &'a str, pub overwrite: bool }

pub fn deliver<'a>(values: &[Value<'a>]) -> Result<Deliver<'a>, Error> {
    root(values)?;
    let [path, size, sha256, overwrite, max] = members(values, 0, ["path", "size", "sha256", "overwrite", "max_bytes"])?;
    let path = string(values, path)?;
    if path.is_empty() || path.len() > 256 { return Err(Error::Bounds); }
    let number = |at: Option<usize>| match at.map(|i| values[i]) {
        None => Ok(None),
        Some(v) if v.kind == Kind::Number => v.text.parse::<u64>().map(Some).map_err(|_| Error::Type),
        Some(_) => Err(Error::Type),
    };
    let size = number(size)?.ok_or(Error::Missing)?;
    if number(max)?.is_some_and(|m| size > m) { return Err(Error::Bounds); }
    let sha256 = string(values, sha256)?;
    if sha256.len() != 64 || !sha256.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) { return Err(Error::Type); }
    let overwrite = match overwrite.map(|i| values[i].kind) { None | Some(Kind::False) => false, Some(Kind::True) => true, Some(_) => return Err(Error::Type) };
    Ok(Deliver { path, size, sha256, overwrite })
}

/// An `update_agent` payload for MIND (751-EFF-0023): the uploaded bundle's size and SHA-256, the version it must stage
/// if the server names one, and the trial boot's tries (1–9, default 1); other fields are skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update<'a> { pub size: u64, pub sha256: &'a str, pub version: Option<u64>, pub tries: u8 }

pub fn update<'a>(values: &[Value<'a>]) -> Result<Update<'a>, Error> {
    root(values)?;
    let [size, sha256, version, tries] = members(values, 0, ["size", "sha256", "version", "tries"])?;
    let number = |at: Option<usize>| match at.map(|i| values[i]) {
        None => Ok(None),
        Some(v) if v.kind == Kind::Null => Ok(None),
        Some(v) if v.kind == Kind::Number => v.text.parse::<u64>().map(Some).map_err(|_| Error::Type),
        Some(_) => Err(Error::Type),
    };
    let size = number(size)?.ok_or(Error::Missing)?;
    if size == 0 { return Err(Error::Bounds); }
    let sha256 = string(values, sha256)?;
    if sha256.len() != 64 || !sha256.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) { return Err(Error::Type); }
    let tries = match number(tries)? { None => 1, Some(t) if (1..=9).contains(&t) => t as u8, Some(_) => return Err(Error::Bounds) };
    Ok(Update { size, sha256, version: number(version)?, tries })
}

/// An `exec_v1` payload's command (Effector's ExecOperation). MIND runs none: the agent maps only `reboot` to the
/// gateway's restart, under the owner's `reboot on`; every other command is denied.
pub fn exec_command<'a>(values: &[Value<'a>]) -> Result<&'a str, Error> {
    root(values)?;
    let [command] = members(values, 0, ["command"])?;
    string(values, command)
}

/// A command's own execution budget (`timeout_seconds`, 1–3600) when its payload names one; it is apart from the
/// command's term in the server's queue (Effector ahelp, "Reservation lease, queue waiting and command runtime").
pub fn timeout_seconds(values: &[Value<'_>]) -> Result<Option<u64>, Error> {
    root(values)?;
    let [t] = members(values, 0, ["timeout_seconds"])?;
    match t.map(|i| values[i]) {
        None => Ok(None),
        Some(v) if v.kind == Kind::Number => v.text.parse::<u64>().ok().filter(|s| (1..=3600).contains(s)).map(Some).ok_or(Error::Bounds),
        Some(_) => Err(Error::Type),
    }
}

/// A `performance_measure` payload's `duration_seconds` (Effector's PerformanceOperation, 1–300), if it names one.
pub fn duration_seconds(values: &[Value<'_>]) -> Result<Option<u64>, Error> {
    root(values)?;
    let [d] = members(values, 0, ["duration_seconds"])?;
    match d.map(|i| values[i]) {
        None => Ok(None),
        Some(v) if v.kind == Kind::Number => v.text.parse::<u64>().ok().filter(|s| (1..=300).contains(s)).map(Some).ok_or(Error::Bounds),
        Some(_) => Err(Error::Type),
    }
}

/// A `collect_logs` payload: JSON with `path` (Effector's CollectLogOperation), or the path itself.
pub fn log_path<'a>(values: &[Value<'a>]) -> Result<&'a str, Error> {
    root(values)?;
    let [path] = members(values, 0, ["path"])?;
    let path = string(values, path)?;
    if path.is_empty() || path.len() > 256 { return Err(Error::Bounds); }
    Ok(path)
}

pub fn rfc3339(t: &str) -> Option<Option<u64>> {
    let b = t.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !(b[10] == b'T' || b[10] == b't') || b[13] != b':' || b[16] != b':' { return None; }
    let num = |r: core::ops::Range<usize>| -> Option<u64> {
        if !b[r.clone()].iter().all(u8::is_ascii_digit) { return None; }
        core::str::from_utf8(&b[r]).ok()?.parse().ok()
    };
    let (year, month, day, hour, minute, second) = (num(0..4)?, num(5..7)?, num(8..10)?, num(11..13)?, num(14..16)?, num(17..19)?);
    let mut i = 19;
    if b.get(i) == Some(&b'.') { i += 1; let start = i; while b.get(i).map_or(false, u8::is_ascii_digit) { i += 1; } if i == start { return None; } }
    let offset: i64 = match b.get(i) {
        Some(b'Z') | Some(b'z') if i + 1 == b.len() => 0,
        Some(&s @ (b'+' | b'-')) if i + 6 == b.len() && b[i + 3] == b':' => {
            let (h, m) = (num(i + 1..i + 3)? as i64, num(i + 4..i + 6)? as i64);
            if h > 23 || m > 59 { return None; }
            let o = h * 3600 + m * 60; if s == b'+' { o } else { -o }
        }
        _ => return None,
    };
    if !(1..=12).contains(&month) || day == 0 || day > 31 || hour > 23 || minute > 59 || second > 60 { return None; }
    if year == 1 && month == 1 && day == 1 && hour == 0 && minute == 0 && second == 0 && offset == 0 { return Some(None); }
    if year < 1970 { return None; }
    // Days from the civil date (Howard Hinnant's algorithm).
    let (y, m) = if month <= 2 { (year as i64 - 1, month as i64 + 9) } else { (year as i64, month as i64 - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let secs = days * 86400 + hour as i64 * 3600 + minute as i64 * 60 + second as i64 - offset;
    if secs < 0 { None } else { Some(Some(secs as u64)) }
}

/// A `deploy` command's MIND form (750-EFF-0008, contract 1.5): `mind-package-1:<operation>:<package_id>:<size>:<sha256>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Package<'a> { pub operation: &'a str, pub id: &'a str, pub size: u64, pub sha256: &'a str }

/// The largest archive the form allows.
pub const PACKAGE_MAX: u64 = 64 << 20;

/// Reads `new_hostport` as `mind-package-1`: five fields, each in its range, or `None` (the host form `operation:id`,
/// another version, an extra or empty field: all `unsupported`).
pub fn package(text: &str) -> Option<Package<'_>> {
    let mut fields = text.split(':');
    let (version, operation, id, size, sha256) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?, fields.next()?);
    if fields.next().is_some() || version != "mind-package-1" || !matches!(operation, "install" | "deinstall" | "reinstall") { return None; }
    if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) { return None; }
    if size.is_empty() || size.len() > 8 || !size.bytes().all(|b| b.is_ascii_digit()) || size.starts_with('0') { return None; }
    let size: u64 = size.parse().ok().filter(|&n| (1..=PACKAGE_MAX).contains(&n))?;
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { return None; }
    Some(Package { operation, id, size, sha256 })
}

/// The server's `DeploymentResult` for a `mind-package-1` command: one `stdout` line, the times the agent's clock in UTC.
#[derive(Clone, Copy, Debug)]
pub struct Deployed<'a> { pub agent_id: &'a str, pub package_id: &'a str, pub operation: &'a str, pub success: bool, pub stdout: &'a str, pub started: u64, pub finished: u64 }

pub fn deployment_result<'b>(buf: &'b mut [u8], d: &Deployed<'_>) -> Result<&'b [u8], Error> {
    let (mut a, mut b) = ([0u8; 20], [0u8; 20]);
    let mut w = Writer::new(buf);
    w.object()?;
    w.field_str("agent_id", d.agent_id)?;
    w.field_str("package_id", d.package_id)?;
    w.field_str("operation", d.operation)?;
    w.field_str("script", "mind-package-1")?;
    w.field_u64("exit_code", if d.success { 0 } else { 1 })?;
    w.field_str("stdout", d.stdout)?;
    w.field_str("stderr", "")?;
    w.field_str("started_at", rfc3339_utc(d.started, &mut a))?;
    w.field_str("finished_at", rfc3339_utc(d.finished, &mut b))?;
    w.field_bool("success", d.success)?;
    w.end()?;
    Ok(w.finish()?)
}

/// Unix seconds to `YYYY-MM-DDTHH:MM:SSZ`, for `agent_time`.
pub fn rfc3339_utc(unix: u64, out: &mut [u8; 20]) -> &str {
    let days = (unix / 86400) as i64;
    let rem = unix % 86400;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    let fields = [(year as u64, 4), (month as u64, 2), (day as u64, 2), (rem / 3600, 2), (rem / 60 % 60, 2), (rem % 60, 2)];
    let seps = [b'-', b'-', b'T', b':', b':', b'Z'];
    let mut i = 0;
    for ((v, width), sep) in fields.iter().zip(seps) {
        let mut v = *v;
        for k in (0..*width).rev() { out[i + k] = b'0' + (v % 10) as u8; v /= 10; }
        i += width;
        out[i] = sep;
        i += 1;
    }
    core::str::from_utf8(&out[..]).unwrap()
}
