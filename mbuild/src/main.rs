#![no_std]
#![no_main]
// mbuild (650-DEV-0014): stage 2 of issue 650, on-target build submission client without a native compiler.
// Inspects an `mgit` checkout (`status`, `diff`), confines VFS authority to the target worktree before any network
// traffic (MC-3.1, MC-3.4), submits `base_commit` + local working-tree diffs over pinned TLS 1.3 (MC-11.6) with
// HMAC-SHA256 authentication (never logging secrets, MC-10.3), parses all server HTTP heads and JSON through
// `SLOT_PARSE` (MC-11.11, MC-12.4), and leaves image installation solely to MIND Core's `updater` self-update
// trial boot with last-known-good (issues 350, 351, 351-UPD-0009; MC-9.1..9.6, MC-12.3).
extern crate alloc;

mod args;
mod crypto;
mod diff;
mod store;
mod wire;
mod worktree;

pub(crate) use mind::{inflate, sha256};

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use args::{Command, RemoteOpts, TokenSource};
use crypto::{derive_token_key, hex_encode, sign_mbuild_auth};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_LIFECYCLE, SLOT_NETWORK, SLOT_PARSE, SLOT_SECRETS, SLOT_STOREFS,
    SLOT_TLS, SLOT_UPDATE_READ, SLOT_VFS,
};
use mind::fs::{Dir, File};
use mind::http::{self, Connection, Method, Transport, Url};
use mind::idl::{keystore, parse, socket, update};
use mind::ipc::Endpoint;
use mind::tls;
use wire::{
    decode_error_detail, decode_job_report, encode_submit_json, FlatNode, FlatNodeKind, JobReport, SavedConfig,
    JOBS_PREFIX, SUBMIT_PATH,
};
use worktree::{ChangeKind, FsEntry, WorktreeFs, WorktreeStatus};

#[cfg(target_arch = "x86_64")]
const DEFAULT_ARCH: &str = "x86_64";
#[cfg(target_arch = "aarch64")]
const DEFAULT_ARCH: &str = "aarch64";

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_FILES
        | REQUEST_NETWORK
        | REQUEST_TLS
        | REQUEST_PARSE
        | REQUEST_SECRETS
        | REQUEST_OWN
        | REQUEST_UPDATE_READ,
    memory: 64
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const PARSER: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);
const UPDATE_READ: Endpoint = Endpoint(SLOT_UPDATE_READ);
const SLOT_SCOPED_DIR: usize = SLOT_LIFECYCLE;

const CONFIG_FILE: &str = "mbuild.conf";
const TOKEN_SECRET: &str = "mbuild-token";
const AUTH_HEADER: &str = "Mbuild-Auth";
const IDLE_MS: usize = 20_000;
const ANSWER_MS: usize = 90_000;
const ANSWER_POLL_MS: usize = 250;
const POLL_JOB_MS: usize = 400;
const PARSED_MAX: usize = 16384;

struct Fail(i32, String);

fn now() -> usize {
    mind::time::uptime_ms()
}

struct PinnedTls {
    session: u32,
    deadline: usize,
}

impl PinnedTls {
    fn until(&self, ms: usize) -> usize {
        now().saturating_add(ms).min(self.deadline)
    }
}

impl Transport for PinnedTls {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0, self.until(IDLE_MS));
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            let n = match tls::send(TLS, self.session, &data[sent..end]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(tls::Error::Again)) => 0,
                _ => return Err(http::Error::Transport),
            };
            if n == 0 {
                if now() >= until {
                    return Err(http::Error::Transport);
                }
                mind::time::sleep(5);
            }
            sent += n;
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let (until, length) = (self.until(IDLE_MS), buffer.len().min(4096));
        loop {
            match tls::receive(TLS, self.session, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) if n > 0 => return Ok(n),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {}
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                _ => return Err(http::Error::Transport),
            }
            if now() >= until {
                return Err(http::Error::Transport);
            }
            mind::time::sleep(5);
        }
    }
}

impl Drop for PinnedTls {
    fn drop(&mut self) {
        let _ = tls::close(TLS, self.session);
    }
}

fn ipv4(text: &str) -> Option<u32> {
    let mut address = [0u8; 4];
    let mut parts = text.split('.');
    for byte in address.iter_mut() {
        *byte = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

enum Refused {
    Grant,
    Fail(Fail),
}

impl From<Fail> for Refused {
    fn from(f: Fail) -> Self {
        Self::Fail(f)
    }
}

fn resolve_host(host: &str) -> Result<u32, Refused> {
    if let Some(addr) = ipv4(host) {
        return Ok(addr);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(addr)) => Ok(addr),
        Ok(Err(socket::Error::Denied)) => Err(Refused::Grant),
        Ok(Err(err)) => Err(Fail(args::PIN_OR_TLS_ERR, format!("{host}: DNS NOT RESOLVED ({err:?})")).into()),
        Err(_) => Err(Fail(args::PIN_OR_TLS_ERR, format!("{host}: NO NETWORK GRANT")).into()),
    }
}

fn ask_user_flow(url: &Url, deadline: usize) -> Result<u32, Fail> {
    let id = match socket::ask(STACK, url.host, url.port, "the pinned mbuildd build server") {
        Ok(Ok(id)) => id,
        Ok(Err(err)) => {
            return Err(Fail(
                args::PIN_OR_TLS_ERR,
                format!("{}:{}: NOT IN NETWORK GRANT ({err:?})", url.host, url.port),
            ))
        }
        Err(_) => return Err(Fail(args::PIN_OR_TLS_ERR, format!("{}: NO NETWORK GRANT", url.host))),
    };
    mind::println!("MBUILD: {}:{} IS NOT IN ITS GRANT: ASKING THE OPERATOR", url.host, url.port);
    let asked = now();
    loop {
        let ruling = match socket::asked(STACK, id) {
            Ok(Ok(r)) => r,
            _ => return Err(Fail(args::PIN_OR_TLS_ERR, format!("{}:{}: QUESTION LOST", url.host, url.port))),
        };
        match ruling.state {
            socket::QuestionState::Allowed => return Ok(ruling.address),
            socket::QuestionState::Refused => {
                return Err(Fail(args::PIN_OR_TLS_ERR, format!("{}:{}: REFUSED BY OPERATOR", url.host, url.port)))
            }
            socket::QuestionState::Pending if now() >= deadline => {
                return Err(Fail(args::TIMEOUT_ERR, String::from("BUILD REQUEST TIMED OUT (--max-time)")))
            }
            socket::QuestionState::Pending if now() - asked >= ANSWER_MS => {
                return Err(Fail(args::PIN_OR_TLS_ERR, format!("{}:{}: NO ANSWER TO FLOW QUESTION", url.host, url.port)))
            }
            socket::QuestionState::Pending => {
                mind::time::sleep(ANSWER_POLL_MS);
            }
        }
    }
}

fn open_pinned_tls(url: &Url, address: u32, pin: &[u8; 32], deadline: usize) -> Result<u32, Refused> {
    if !url.https {
        return Err(Fail(
            args::PIN_OR_TLS_ERR,
            format!("{}: PLAIN HTTP REFUSED: mbuild REQUIRES PINNED TLS 1.3 (MC-11.6)", url.authority),
        )
        .into());
    }
    let wait = deadline.saturating_sub(now()).clamp(1, 15_000) as u32;
    let session = match tls::attach(TLS, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(err)) => return Err(Fail(args::PIN_OR_TLS_ERR, format!("TLS ATTACH: {err:?}")).into()),
        Err(_) => return Err(Fail(args::PIN_OR_TLS_ERR, String::from("NO TLS CLIENT IN SLOT_TLS")).into()),
    };
    let failed = match tls::connect_pinned(TLS, session, url.host, address, url.port, pin, wait) {
        Ok(Ok(_)) => None,
        Ok(Err(tls::Error::Certificate)) => Some(
            Fail(
                args::PIN_OR_TLS_ERR,
                format!("{}:{}: SERVER KEY DOES NOT MATCH PINNED SPKI SHA-256 (MC-11.6)", url.host, url.port),
            )
            .into(),
        ),
        Ok(Err(tls::Error::Denied)) => Some(Refused::Grant),
        Ok(Err(tls::Error::Timeout)) => Some(Fail(args::TIMEOUT_ERR, format!("{}:{}: TLS TIMEOUT", url.host, url.port)).into()),
        Ok(Err(err)) => Some(Fail(args::PIN_OR_TLS_ERR, format!("{}:{}: TLS {err:?}", url.host, url.port)).into()),
        Err(err) => Some(Fail(args::PIN_OR_TLS_ERR, format!("{}:{}: TLS IPC {err:?}", url.host, url.port)).into()),
    };
    if let Some(refused) = failed {
        let _ = tls::close(TLS, session);
        return Err(refused);
    }
    Ok(session)
}

fn connect_pinned(url: &Url, pin: &[u8; 32], deadline: usize) -> Result<Box<Connection<PinnedTls>>, Fail> {
    let session = match resolve_host(url.host).and_then(|addr| open_pinned_tls(url, addr, pin, deadline)) {
        Ok(s) => s,
        Err(Refused::Fail(f)) => return Err(f),
        Err(Refused::Grant) => {
            let addr = ask_user_flow(url, deadline)?;
            match open_pinned_tls(url, addr, pin, deadline) {
                Ok(s) => s,
                Err(Refused::Fail(f)) => return Err(f),
                Err(Refused::Grant) => {
                    return Err(Fail(
                        args::PIN_OR_TLS_ERR,
                        format!("{}:{}: DENIED BY NETWORK POLICY", url.host, url.port),
                    ))
                }
            }
        }
    };
    Ok(Box::new(Connection::new(PinnedTls { session, deadline })))
}

#[inline(never)]
fn https_json_call(
    method: Method,
    server_base: &str,
    path: &str,
    pin: &[u8; 32],
    auth_key: &[u8; 32],
    body: &[u8],
    deadline: usize,
) -> Result<(u16, Vec<FlatNode>), Fail> {
    let full = format!("{}{}", server_base.trim_end_matches('/'), path);
    let url = Url::parse(&full).map_err(|_| Fail(args::USAGE_ERR, format!("{full}: INVALID HTTPS URL")))?;
    if !url.https {
        return Err(Fail(
            args::PIN_OR_TLS_ERR,
            format!("{full}: PLAIN HTTP REFUSED: PINNED TLS 1.3 REQUIRED (MC-11.6)"),
        ));
    }

    let mut conn = connect_pinned(&url, pin, deadline)?;
    let auth_val = sign_mbuild_auth(auth_key, method.name(), path, body);
    let headers: &[(&str, &str)] = if matches!(method, Method::Post) {
        &[("Content-Type", "application/json"), (AUTH_HEADER, &auth_val)]
    } else {
        &[(AUTH_HEADER, &auth_val)]
    };
    let mut src: &[u8] = body;
    let body_arg = matches!(method, Method::Post).then(|| (src.len() as u64, &mut src as &mut dyn http::Source));
    let mut parser = mind::parse::Service(PARSER);

    let mut resp = conn
        .request(method, &url, headers, body_arg, &mut parser, false)
        .map_err(|e| Fail(args::PROTOCOL_ERR, format!("HTTP {path}: {e:?}")))?;
    let status = resp.status;
    let mut raw_body = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        match resp.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) if raw_body.len() + n <= PARSED_MAX => raw_body.extend_from_slice(&chunk[..n]),
            Ok(_) => {
                return Err(Fail(
                    args::PROTOCOL_ERR,
                    format!("{path}: SERVER JSON EXCEEDS {PARSED_MAX} BYTES (MC-11.11)"),
                ))
            }
            Err(e) => return Err(Fail(args::PROTOCOL_ERR, format!("{path}: READ {e:?}"))),
        }
    }
    let nodes = parse_json_via_service(&raw_body)?;
    Ok((status, nodes))
}

/// Parses server JSON strictly through `SLOT_PARSE` (`MC-11.11`).
#[inline(never)]
fn parse_json_via_service(body: &[u8]) -> Result<Vec<FlatNode>, Fail> {
    if body.is_empty() {
        return Err(Fail(args::PROTOCOL_ERR, String::from("EMPTY JSON ANSWER FROM SERVER")));
    }
    let mut nodes = Vec::new();
    let mut start = 0u32;
    loop {
        let (total, got) = parse_json_page(body, start, &mut nodes)?;
        start += got;
        if start >= total || got == 0 {
            break;
        }
    }
    Ok(nodes)
}

#[inline(never)]
fn parse_json_page(body: &[u8], start: u32, nodes: &mut Vec<FlatNode>) -> Result<(u32, u32), Fail> {
    let page = match parse::json(PARSER, body, start) {
        Ok(Ok(p)) => p,
        Ok(Err(_)) => return Err(Fail(args::PROTOCOL_ERR, String::from("SLOT_PARSE REFUSED MALFORMED SERVER JSON (MC-11.11)"))),
        Err(_) => return Err(Fail(args::PROTOCOL_ERR, String::from("NO PARSER SERVICE IN SLOT_PARSE (MC-11.11)"))),
    };
    for (i, v) in page.page.as_slice().iter().enumerate() {
        let kind = match v.kind {
            parse::JsonKind::Object => FlatNodeKind::Object,
            parse::JsonKind::Array => FlatNodeKind::Array,
            parse::JsonKind::String => FlatNodeKind::String,
            parse::JsonKind::Number => FlatNodeKind::Number,
            parse::JsonKind::True => FlatNodeKind::Bool(true),
            parse::JsonKind::False => FlatNodeKind::Bool(false),
            parse::JsonKind::Null => FlatNodeKind::Null,
        };
        let text = if kind == FlatNodeKind::String && v.text.as_str().len() > 508 {
            read_long_json_string(body, start + i as u32, v.text.as_str())?
        } else {
            String::from(v.text.as_str())
        };
        nodes.push(FlatNode {
            kind,
            parent: (v.parent != u16::MAX).then_some(v.parent),
            key: String::from(v.key.as_str()),
            text,
        });
    }
    Ok((page.values, page.page.as_slice().len() as u32))
}

#[inline(never)]
fn read_long_json_string(body: &[u8], index: u32, first: &str) -> Result<String, Fail> {
    let mut out = String::from(first);
    loop {
        let piece = match parse::json_text(PARSER, body, index, out.len() as u32) {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(Fail(args::PROTOCOL_ERR, String::from("SLOT_PARSE REFUSED LONG JSON STRING"))),
            Err(_) => return Err(Fail(args::PROTOCOL_ERR, String::from("NO PARSER SERVICE IN SLOT_PARSE"))),
        };
        if piece.piece.as_str().is_empty() || out.len() as u32 >= piece.length {
            return Ok(out);
        }
        out.push_str(piece.piece.as_str());
        if out.len() as u32 >= piece.length {
            return Ok(out);
        }
    }
}

/// Directory-confined VFS backend for `WorktreeFs` (`MC-3.1`, `MC-3.4`).
struct VfsScopedFs {
    base: String,
}

impl VfsScopedFs {
    fn confine_readonly(target_dir: &str) -> Result<Self, Fail> {
        if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
            mind::fs::use_endpoint(Endpoint(SLOT_FILE));
        }
        let clean = target_dir.trim_end_matches('/');
        if clean.is_empty() {
            return Err(Fail(args::USAGE_ERR, String::from("WORKTREE MUST NAME A DIRECTORY PATH")));
        }
        let dir = Dir::open(clean).map_err(|e| Fail(args::WORKTREE_ERR, format!("{clean}: {e:?}")))?;
        dir.scope(false, SLOT_SCOPED_DIR)
            .map_err(|e| Fail(args::WORKTREE_ERR, format!("{clean}: CANNOT CONFINE VFS SCOPE ({e:?})")))?;
        drop(dir);

        mind::fs::use_scope(Endpoint(SLOT_SCOPED_DIR), clean);
        let _claimed = Dir::open(clean).map_err(|e| Fail(args::WORKTREE_ERR, format!("{clean}: SCOPE OPEN ({e:?})")))?;
        for slot in [SLOT_FILE, SLOT_VFS, SLOT_STOREFS] {
            if mind::dev::cap_info(slot).0 != 0 {
                let _ = mind::ipc::drop_cap(slot);
            }
        }
        Ok(Self {
            base: String::from(clean),
        })
    }

    fn full_path(&self, rel: &str) -> String {
        if rel.is_empty() {
            return self.base.clone();
        }
        if self.base.ends_with(':') {
            format!("{}{}", self.base, rel)
        } else {
            format!("{}/{}", self.base, rel)
        }
    }
}

impl WorktreeFs for VfsScopedFs {
    type Error = mind::fs::Error;

    fn read_file(&self, rel_path: &str) -> Result<Vec<u8>, Self::Error> {
        let full = self.full_path(rel_path);
        let f = File::open(&full)?;
        let mut buf = alloc::vec![0u8; f.size()];
        let n = f.read_at(0, &mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }

    fn list_dir(&self, rel_dir: &str) -> Result<Vec<FsEntry>, Self::Error> {
        let full = self.full_path(rel_dir);
        let dir = Dir::open(&full)?;
        let mut entries = Vec::new();
        dir.list(|e| {
            entries.push(FsEntry {
                name: String::from(e.name_str()),
                is_dir: e.is_dir,
                size: e.size as u64,
            });
        })?;
        Ok(entries)
    }
}

fn load_saved_config() -> Option<SavedConfig> {
    if !mind::fs::own::given() {
        return None;
    }
    let mut buf = [0u8; 2048];
    let n = mind::fs::own::read(CONFIG_FILE, &mut buf).ok()?;
    let text = core::str::from_utf8(&buf[..n]).ok()?;
    SavedConfig::parse(text).ok()
}

fn load_token_key(source: Option<&TokenSource>) -> Result<[u8; 32], Fail> {
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
        mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    }
    match source {
        Some(TokenSource::Inline(secret)) => {
            derive_token_key(secret).map_err(|why| Fail(args::AUTH_ERR, String::from(why)))
        }
        Some(TokenSource::File(path)) => {
            let f = File::open(path).map_err(|e| Fail(args::AUTH_ERR, format!("TOKEN FILE {path}: {e:?}")))?;
            if f.size() > 4096 {
                return Err(Fail(args::AUTH_ERR, format!("TOKEN FILE {path} EXCEEDS 4096 BYTES")));
            }
            let mut buf = alloc::vec![0u8; f.size()];
            let n = f.read_at(0, &mut buf).map_err(|e| Fail(args::AUTH_ERR, format!("TOKEN FILE {path}: {e:?}")))?;
            let text = core::str::from_utf8(&buf[..n])
                .map_err(|_| Fail(args::AUTH_ERR, format!("TOKEN FILE {path} IS NOT UTF-8")))?;
            derive_token_key(text).map_err(|why| Fail(args::AUTH_ERR, String::from(why)))
        }
        None => {
            if mind::dev::cap_info(SLOT_SECRETS).0 != CAP_KIND_ENDPOINT {
                return Err(Fail(
                    args::AUTH_ERR,
                    String::from("NO AUTH TOKEN: PASS --token-file <PATH> OR RUN mbuild setup --token-file <PATH> (MC-10.3)"),
                ));
            }
            let mut key = [0u8; 32];
            match keystore::secret_get(SECRETS, TOKEN_SECRET, &mut key) {
                Ok(Ok(32)) => Ok(key),
                Ok(Err(keystore::Error::Missing)) => Err(Fail(
                    args::AUTH_ERR,
                    String::from("NO AUTH TOKEN IN KEYSTORE: PASS --token-file <PATH> OR RUN mbuild setup (MC-10.3)"),
                )),
                Ok(Ok(_)) => Err(Fail(args::AUTH_ERR, String::from("STORED KEYSTORE SECRET IS NOT 32 BYTES"))),
                Ok(Err(e)) => Err(Fail(args::AUTH_ERR, format!("KEYSTORE REFUSED SECRET: {e:?}"))),
                Err(_) => Err(Fail(args::AUTH_ERR, String::from("KEYSTORE DID NOT ANSWER"))),
            }
        }
    }
}

fn resolve_remote_target(remote: &RemoteOpts) -> Result<(String, [u8; 32], String), Fail> {
    let saved = load_saved_config();
    let server = match (&remote.server, saved.as_ref()) {
        (Some(s), _) => s.clone(),
        (None, Some(cfg)) => cfg.server.clone(),
        (None, None) => {
            return Err(Fail(
                args::USAGE_ERR,
                String::from("NO BUILD SERVER NAMED: PASS --server https://<HOST>:<PORT> OR RUN mbuild setup"),
            ))
        }
    };
    // Explicit pin is mandatory whenever `--server` overrides `mbuild.conf` or no pin was saved (`MC-11.6`).
    let pin = match (&remote.pin, &remote.server, saved.as_ref()) {
        (Some(p), _, _) => *p,
        (None, None, Some(cfg)) => cfg.pin,
        (None, Some(s), Some(cfg)) if s == &cfg.server => cfg.pin,
        (None, _, _) => {
            return Err(Fail(
                args::PIN_OR_TLS_ERR,
                String::from("UNPINNED SERVER REFUSED: PASS --pin <64-HEX-SPKI-SHA256> (MC-11.6)"),
            ))
        }
    };
    let arch = remote
        .arch
        .clone()
        .or_else(|| saved.and_then(|c| c.arch))
        .unwrap_or_else(|| String::from(DEFAULT_ARCH));
    Ok((server, pin, arch))
}

fn print_summary() {
    mind::println!("MBUILD: ON-TARGET REMOTE BUILD CLIENT (mbuild/1 -> 350/351 SELF-UPDATE TRIAL BOOT, 650-DEV-0014)");
    if mind::dev::cap_info(SLOT_UPDATE_READ).0 == CAP_KIND_ENDPOINT {
        if let Ok(st) = update::status(UPDATE_READ) {
            match st.slot {
                0 => mind::println!("MBUILD: RUNNING FROM ROOT VOLUME (VERSION {})", st.running),
                s => mind::println!(
                    "MBUILD: RUNNING SLOT {}{}, VERSION {}, STAGED {}",
                    s as char,
                    if st.trial && !st.confirmed { " ON TRIAL" } else { " (CONFIRMED)" },
                    st.running,
                    st.staged
                ),
            }
        }
    }
    match load_saved_config() {
        Some(cfg) => mind::println!(
            "MBUILD: CONFIGURED SERVER {} (PIN {}..., ARCH {})",
            cfg.server,
            &hex_encode(&cfg.pin)[..16],
            cfg.arch.as_deref().unwrap_or(DEFAULT_ARCH)
        ),
        None => mind::println!("MBUILD: NO SAVED SERVER (RUN mbuild setup --server https://... --pin <64-HEX>)"),
    }
    let has_secret = mind::dev::cap_info(SLOT_SECRETS).0 == CAP_KIND_ENDPOINT
        && {
            let mut key = [0u8; 32];
            matches!(keystore::secret_get(SECRETS, TOKEN_SECRET, &mut key), Ok(Ok(32)))
        };
    mind::println!(
        "MBUILD: AUTH TOKEN IN KEYSTORE: {}",
        if has_secret { "SEALED (VALUE NEVER SHOWN, MC-10.3)" } else { "NOT SET" }
    );
    mind::println!("MBUILD: COMMANDS: mbuild status <DIR> | mbuild diff <DIR> | mbuild setup ... | mbuild submit <DIR> [--wait]");
}

fn print_worktree_status(dir: &str, st: &WorktreeStatus) {
    mind::println!(
        "MBUILD: WORKTREE {} AT BASE {} ({} TRACKED)",
        dir,
        st.base_commit,
        st.tracked_count
    );
    if st.changes.is_empty() {
        mind::println!("MBUILD: CLEAN WORKING TREE (0 CHANGES)");
        return;
    }
    for c in &st.changes {
        match &c.kind {
            ChangeKind::Added { new_oid, sha256, new_bytes } => {
                mind::println!(
                    "  A {} blob={} sha256={} ({} B)",
                    c.path,
                    new_oid,
                    hex_encode(sha256),
                    new_bytes.len()
                );
            }
            ChangeKind::Modified {
                old_oid,
                new_oid,
                sha256,
                new_bytes,
                ..
            } => {
                mind::println!(
                    "  M {} old={} new={} sha256={} ({} B)",
                    c.path,
                    old_oid,
                    new_oid,
                    hex_encode(sha256),
                    new_bytes.len()
                );
            }
            ChangeKind::Deleted { old_oid, .. } => {
                mind::println!("  D {} old={}", c.path, old_oid);
            }
        }
    }
    mind::println!(
        "MBUILD: {} CHANGE(S) ({} ADDED, {} MODIFIED, {} DELETED, {} PATCH BYTES)",
        st.changes.len(),
        st.added_count,
        st.modified_count,
        st.deleted_count,
        st.total_patch_bytes
    );
}

fn poll_job_until_done(
    job_id: &str,
    server: &str,
    pin: &[u8; 32],
    auth_key: &[u8; 32],
    wait: bool,
    deadline: usize,
) -> Result<JobReport, Fail> {
    let path = format!("{JOBS_PREFIX}{job_id}");
    loop {
        let (http_status, nodes) = https_json_call(Method::Get, server, &path, pin, auth_key, b"", deadline)?;
        if http_status == 401 {
            return Err(Fail(args::AUTH_ERR, String::from("AUTHENTICATION REFUSED BY mbuildd (401, MC-10.3)")));
        }
        if http_status != 200 {
            let why = decode_error_detail(&nodes).unwrap_or_else(|| format!("HTTP {http_status}"));
            return Err(Fail(args::PROTOCOL_ERR, format!("JOB QUERY REFUSED ({http_status}): {why}")));
        }
        let report = decode_job_report(&nodes).map_err(|why| Fail(args::PROTOCOL_ERR, why))?;
        match report.status.as_str() {
            "ready" => return Ok(report),
            "failed" => {
                return Err(Fail(
                    args::BUILD_FAILED_ERR,
                    format!("JOB {} FAILED ON BUILD SERVER: {}", report.job_id, report.log_summary),
                ))
            }
            _ if !wait => return Ok(report),
            _ => {
                if now() >= deadline {
                    return Err(Fail(
                        args::TIMEOUT_ERR,
                        format!("JOB {} STILL {} AFTER --max-time", report.job_id, report.status),
                    ));
                }
                mind::time::sleep(POLL_JOB_MS);
            }
        }
    }
}

fn print_job_outcome(report: &JobReport) {
    if report.status == "ready" {
        mind::println!(
            "MBUILD: JOB {} READY: SIGNED RELEASE VERSION {} ON CHANNEL {} (ARCH {}, TOOLCHAIN {}, MANIFEST {})",
            report.job_id,
            report.release_version,
            report.channel,
            report.arch,
            report.toolchain,
            report.manifest_sha256
        );
        mind::println!(
            "MBUILD: KEY-ROLE NOTICE (351-UPD-0009, MC-9.4, MC-9.6, MC-12.3): INSTALL SOLELY THROUGH SELF-UPDATE TRIAL BOOT (`update check`, `update fetch`, `update apply`)"
        );
    } else {
        mind::println!(
            "MBUILD: JOB {} STATUS {} (BASE {}, ARCH {}): {}",
            report.job_id,
            report.status.to_ascii_uppercase(),
            report.base_commit,
            report.arch,
            report.log_summary
        );
    }
}

fn execute(cmd: Command) -> Result<(), Fail> {
    match cmd {
        Command::Summary => {
            print_summary();
            Ok(())
        }
        Command::Setup {
            server,
            pin,
            token,
            arch,
        } => {
            if let Some(tok_src) = token.as_ref() {
                let key = load_token_key(Some(tok_src))?;
                if mind::dev::cap_info(SLOT_SECRETS).0 != CAP_KIND_ENDPOINT {
                    return Err(Fail(args::AUTH_ERR, String::from("NO KEYSTORE SECRETS CAPABILITY (RUN mbuild BY NAME)")));
                }
                keystore::secret_put(SECRETS, TOKEN_SECRET, &key)
                    .map_err(|_| Fail(args::AUTH_ERR, String::from("KEYSTORE IPC FAILED")))?
                    .map_err(|e| Fail(args::AUTH_ERR, format!("KEYSTORE REFUSED SECRET: {e:?}")))?;
            }
            if !mind::fs::own::given() {
                return Err(Fail(args::WORKTREE_ERR, String::from("NO SLOT_OWN DIRECTORY (RUN mbuild BY NAME)")));
            }
            let cfg = SavedConfig { server, pin, arch };
            mind::fs::own::write(CONFIG_FILE, cfg.encode().as_bytes())
                .map_err(|e| Fail(args::WORKTREE_ERR, format!("CANNOT WRITE mbuild.conf: {e:?}")))?;
            mind::println!(
                "MBUILD: SAVED PINNED SERVER {} (SPKI {})",
                cfg.server,
                hex_encode(&cfg.pin)
            );
            Ok(())
        }
        Command::Status { dir } => {
            let fs = VfsScopedFs::confine_readonly(&dir)?;
            let st = worktree::inspect_worktree(&fs).map_err(|e| Fail(args::WORKTREE_ERR, format!("{e}")))?;
            print_worktree_status(&dir, &st);
            Ok(())
        }
        Command::Diff { dir } => {
            let fs = VfsScopedFs::confine_readonly(&dir)?;
            let st = worktree::inspect_worktree(&fs).map_err(|e| Fail(args::WORKTREE_ERR, format!("{e}")))?;
            let text = diff::format_unified_diff(&st);
            if text.is_empty() {
                mind::println!("MBUILD: NO DIFFERENCES AGAINST BASE {}", st.base_commit);
            } else {
                mind::print!("{}", text);
            }
            Ok(())
        }
        Command::Submit { dir, remote } => {
            let (server, pin, arch) = resolve_remote_target(&remote)?;
            // Load secret token BEFORE dropping broader VFS capabilities when confining to `<dir>` (`MC-3.1`, `MC-10.3`).
            let auth_key = load_token_key(remote.token.as_ref())?;
            let fs = VfsScopedFs::confine_readonly(&dir)?;
            let st = worktree::inspect_worktree(&fs).map_err(|e| Fail(args::WORKTREE_ERR, format!("{e}")))?;
            let payload = encode_submit_json(&st, &arch);
            let deadline = now().saturating_add(remote.max_time_s as usize * 1000);

            mind::println!(
                "MBUILD: SUBMITTING BASE {} ({} CHANGE(S), {} BYTES, ARCH {}) TO {} (PINNED TLS 1.3)",
                st.base_commit,
                st.changes.len(),
                st.total_patch_bytes,
                arch,
                server
            );
            let (http_status, nodes) =
                https_json_call(Method::Post, &server, SUBMIT_PATH, &pin, &auth_key, &payload, deadline)?;
            if http_status == 401 {
                return Err(Fail(args::AUTH_ERR, String::from("AUTHENTICATION REFUSED BY mbuildd (401, MC-10.3)")));
            }
            if http_status != 202 && http_status != 200 {
                let why = decode_error_detail(&nodes).unwrap_or_else(|| format!("HTTP {http_status}"));
                return Err(Fail(args::PROTOCOL_ERR, format!("SUBMIT REFUSED ({http_status}): {why}")));
            }
            let submitted = decode_job_report(&nodes).map_err(|why| Fail(args::PROTOCOL_ERR, why))?;
            mind::println!("MBUILD: ACCEPTED JOB {} (STATUS {})", submitted.job_id, submitted.status);
            if remote.wait && submitted.status != "ready" {
                let final_report = poll_job_until_done(&submitted.job_id, &server, &pin, &auth_key, true, deadline)?;
                print_job_outcome(&final_report);
            } else {
                print_job_outcome(&submitted);
            }
            Ok(())
        }
        Command::Job { job_id, remote } => {
            let (server, pin, _) = resolve_remote_target(&remote)?;
            let auth_key = load_token_key(remote.token.as_ref())?;
            for slot in [SLOT_FILE, SLOT_VFS, SLOT_STOREFS] {
                if mind::dev::cap_info(slot).0 != 0 {
                    let _ = mind::ipc::drop_cap(slot);
                }
            }
            let deadline = now().saturating_add(remote.max_time_s as usize * 1000);
            let report = poll_job_until_done(&job_id, &server, &pin, &auth_key, remote.wait, deadline)?;
            print_job_outcome(&report);
            Ok(())
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!(
        "mbuild — on-target remote build submission client over pinned TLS 1.3 + self-update trial boot (650-DEV-0014).\n\
         Usage:\n\
           mbuild                                                  status & configuration summary\n\
           mbuild status <WORKTREE>                                modified/added/deleted files & digests vs .mgit\n\
           mbuild diff <WORKTREE>                                  unified diff of local edits made on the target\n\
           mbuild setup --server https://HOST:PORT --pin <64-HEX> [--token-file PATH] [--arch ARCH]\n\
           mbuild submit <WORKTREE> [--server https://HOST:PORT] [--pin <64-HEX>] [--token-file PATH] [--wait]\n\
           mbuild job <JOB_ID> [--server https://HOST:PORT] [--pin <64-HEX>] [--wait]\n\
         Guarantees & boundaries (MC-9.1..9.6, MC-11.6, MC-11.11, MC-12.3, MC-12.4):\n\
           Speaks mbuild/1 over pinned TLS 1.3 only (refusing plain http:// and unpinned hosts), parses server JSON\n\
           through SLOT_PARSE, and never installs images directly: signed outputs install solely via self-update (351)."
    );
    let code = match args::split(mind::process::args_str()).map_err(|w| (args::USAGE_ERR, w)).and_then(|w| args::parse(&w)) {
        Err((code, why)) => {
            mind::println!("MBUILD: {why}");
            code
        }
        Ok(cmd) => match execute(cmd) {
            Ok(()) => args::OK,
            Err(Fail(code, why)) => {
                mind::println!("MBUILD: {why}");
                code
            }
        },
    };
    mind::process::exit_with(code as u32)
}
