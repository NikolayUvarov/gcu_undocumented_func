#![no_std]
#![no_main]
// agent (260-AGT-0003): terminal and headless coding and operating agent built on `libmind::llm` and `mind::tui`.
//
// Authority model (MC-3.1, MC-3.4, MC-3.8, MC-3.9, MC-8.1, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11):
// - VFS access is narrowed in-process to the single chosen project directory via `Dir::scope` (read-only at the VFS
//   badge level in `plan` mode), and `SLOT_FILE`, `SLOT_STOREFS` and the initial wider `SLOT_VFS` are dropped before
//   any model interaction begins.
// - Non-secret profiles and session transcripts live in `system/own/agent/` (`SLOT_OWN`, 000-KRN-0170); API keys live
//   exclusively in `keystore` (`SLOT_SECRETS`, 000-NET-0045) and are never written to session files or logs.
// - Model calls go over HTTPS only (`BADGE_TLS_NO_DEVICE`, MC-11.6), through the program's flow grant or runtime consent
//   (`socket.wit` 2.8, 000-NET-0049), with HTTP heads and untrusted JSON parsed by the isolated `parse` service (`SLOT_PARSE`, MC-11.11).
// - Tool outputs are untrusted data (MC-11.5) and never alter `PermissionPolicy`. Every state-changing tool call and
//   user decision is recorded to `logd` (`SLOT_LOG`, MC-10.3).
extern crate alloc;
pub extern crate mindvm;

pub use mind::{car, checkpoint, cid, dag, http, keys, llm, mask, pattern, sha256, tui, worktree};

mod args;
mod ckpt;
mod diff;
mod mcp;
mod mindapp;
mod session;
mod tools;
mod tui_app;
mod webfetch;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use args::{
    format_cost_usd, full_vfs_path, parse_command, shell_scoped_base, split_words, Command,
    ConfigFile, ConfigSet, ModelsQuery, PermissionMode, RunOptions, DEFAULT_CONTEXT_WINDOW,
    DEFAULT_MAX_TOKENS, EXIT_API_ERROR, EXIT_CERTIFICATE, EXIT_CONFIG, EXIT_FENCED, EXIT_MAX_TURNS,
    EXIT_MODEL_REFUSAL, EXIT_NO_CONNECTION, EXIT_NO_HOST, EXIT_OK, EXIT_SECURITY_REFUSED,
    EXIT_STREAM_ERROR, EXIT_TIMEOUT, EXIT_TLS_ERROR, EXIT_USAGE,
};
use ckpt::{CheckpointPersistence, HeldNeeds};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use mcp::{McpCallOutcome, McpDiscoveredTool, McpServerConfig};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_BLOCKSTORE, SLOT_FILE, SLOT_NETWORK, SLOT_NN, SLOT_OWN,
    SLOT_PARSE, SLOT_SECRETS, SLOT_SHELL, SLOT_STOREFS, SLOT_TLS, SLOT_VFS, SLOT_WINDOW,
    SYSCALL_EXIT,
};
use mind::car::{Outcome as CarOutcome, Source as CarSource, Store as CarStore, Target as CarTarget};
use mind::checkpoint::{Error as CkptError, Outcome as CkptOutcome};
use mind::cid::{Cid, Codec};
use mind::dag::Blocks;
use mind::http::{Connection, Method, Transport, Url};
use mind::http_coding;
use mind::idl::{
    blockstore::{self, Update},
    codec::{List, Text},
    keystore, shell, socket, vfs,
};
use mind::ipc::Endpoint;
use mind::llm::{
    JsonValue, JsonWriter, ModelInfo, NndService, ParseService, ProviderKind, Request, SecretKey,
    StopReason, StreamEvent, TokenCount, TurnResponse, WireFormat,
};
use mind::tls;
use session::{
    ApproverObserver, LlmInvoker, LoopError, LoopOutcome, Session, SessionPersistence,
    TurnObserver, SESSION_BYTES_MAX,
};
use tools::{
    tool_definitions_with_mcp, ApprovalDecision, ApprovalProposal, DirItem, FsError,
    HeadlessApprover, PermissionPolicy, Workspace, TOOL_OUTPUT_BYTES_MAX,
};
use tui_app::{EntryKind, TuiApp, UiAction};

mind::request!(
    REQUEST_LINE
        | REQUEST_FILE
        | REQUEST_SHELL
        | REQUEST_NETWORK
        | REQUEST_PARSE
        | REQUEST_TLS
        | REQUEST_OWN
        | REQUEST_SECRETS
        | REQUEST_SECRET_LINE
        | REQUEST_LOG
        | REQUEST_NN
        | REQUEST_BLOCKSTORE
);

const CONFIG_FILE: &str = "agent.conf";
const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const PARSE: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);
const OWN: Endpoint = Endpoint(SLOT_OWN);
const STORE: Endpoint = Endpoint(SLOT_BLOCKSTORE);
const IDLE_MS: usize = 60_000;
const ANSWER_MS: usize = 90_000;
const ANSWER_POLL_MS: usize = 250;
const SECRET_MAX: usize = 16 * 1024;
const SHELL_OUT_MAX: usize = 7000;

static STREAM_CANCELLED: AtomicBool = AtomicBool::new(false);
static STREAM_STOP_SEEN: AtomicBool = AtomicBool::new(false);
static MCP_RPC_SEQ: AtomicU64 = AtomicU64::new(10);
static SESSION_SEED_SEQ: AtomicU64 = AtomicU64::new(1);

struct Fail(i32, String);

fn now() -> usize {
    mind::time::uptime_ms()
}

fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        unsafe {
            core::ptr::write_volatile(b, 0);
        }
    }
}

fn drop_unused_vfs_caps() {
    let _ = mind::ipc::drop_cap(SLOT_VFS);
    let _ = mind::ipc::drop_cap(SLOT_FILE);
    let _ = mind::ipc::drop_cap(SLOT_STOREFS);
}

fn drop_nn_cap() {
    let _ = mind::ipc::drop_cap(SLOT_NN);
}

fn drop_net_caps() {
    let _ = mind::ipc::drop_cap(SLOT_NETWORK);
    let _ = mind::ipc::drop_cap(SLOT_TLS);
}

struct TlsLink {
    session: u32,
    deadline: usize,
    poll_esc_cancel: bool,
}

impl TlsLink {
    fn until(&self, ms: usize) -> usize {
        (now() + ms).min(self.deadline)
    }

    fn check_cancelled(&self) -> bool {
        if STREAM_STOP_SEEN.load(Ordering::Relaxed) {
            return false;
        }
        if STREAM_CANCELLED.load(Ordering::Relaxed) {
            return true;
        }
        if self.poll_esc_cancel {
            while let Some(k) = mind::input::read_key() {
                if k.is_escape() {
                    STREAM_CANCELLED.store(true, Ordering::Relaxed);
                    return true;
                }
            }
        }
        false
    }
}

impl Transport for TlsLink {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0, self.until(IDLE_MS));
        while sent < data.len() {
            if self.check_cancelled() {
                return Err(http::Error::Transport);
            }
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
                {
                    mind::time::sleep(5);
                }
            }
            sent += n;
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let (until, length) = (self.until(IDLE_MS), buffer.len().min(4096));
        loop {
            if self.check_cancelled() {
                return Err(http::Error::Transport);
            }
            let got = match tls::receive(TLS, self.session, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                Ok(Err(tls::Error::Again)) => 0,
                _ => return Err(http::Error::Transport),
            };
            if got > 0 {
                return Ok(got);
            }
            if now() >= until {
                return Err(http::Error::Transport);
            }
            {
                mind::time::sleep(5);
            }
        }
    }
}

impl Drop for TlsLink {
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
        Refused::Fail(f)
    }
}

fn resolve(host: &str) -> Result<u32, Refused> {
    if let Some(addr) = ipv4(host) {
        return Ok(addr);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(addr)) => Ok(addr),
        Ok(Err(socket::Error::Denied)) => Err(Refused::Grant),
        Ok(Err(err)) => Err(Fail(EXIT_NO_HOST, format!("{}: NOT RESOLVED ({:?})", host, err)).into()),
        Err(_) => Err(Fail(EXIT_NO_HOST, format!("{}: NO NETWORK GRANT", host)).into()),
    }
}

fn ask_flow_reason(url: &Url<'_>, deadline: usize, quiet: bool, reason: &str) -> Result<u32, Fail> {
    let id = match socket::ask(STACK, url.host, url.port, reason) {
        Ok(Ok(id)) => id,
        Ok(Err(err)) => {
            return Err(Fail(
                EXIT_NO_CONNECTION,
                format!("{}:{}: NOT IN ITS GRANT, AND NOT ASKED ({:?})", url.host, url.port, err),
            ))
        }
        Err(_) => return Err(Fail(EXIT_NO_CONNECTION, format!("{}: NO NETWORK GRANT", url.host))),
    };
    if !quiet {
        mind::println!("AGENT: {}:{} IS NOT IN ITS GRANT: THE USER IS ASKED", url.host, url.port);
    }
    let asked = now();
    loop {
        let ruling = match socket::asked(STACK, id) {
            Ok(Ok(r)) => r,
            _ => {
                return Err(Fail(
                    EXIT_NO_CONNECTION,
                    format!("{}:{}: ITS QUESTION WAS LOST", url.host, url.port),
                ))
            }
        };
        match ruling.state {
            socket::QuestionState::Allowed => return Ok(ruling.address),
            socket::QuestionState::Refused => {
                return Err(Fail(
                    EXIT_NO_CONNECTION,
                    format!("{}:{}: REFUSED BY THE USER", url.host, url.port),
                ))
            }
            socket::QuestionState::Pending if now() >= deadline => {
                return Err(Fail(EXIT_TIMEOUT, "THE TIME IS UP (--max-time)".into()))
            }
            socket::QuestionState::Pending if now() - asked >= ANSWER_MS => {
                return Err(Fail(
                    EXIT_NO_CONNECTION,
                    format!("{}:{}: NO ANSWER TO ITS QUESTION", url.host, url.port),
                ));
            }
            socket::QuestionState::Pending => {
                mind::time::sleep(ANSWER_POLL_MS);
            }
        }
    }
}

fn tls_open(url: &Url<'_>, address: u32, deadline: usize, poll_esc_cancel: bool) -> Result<TlsLink, Refused> {
    let wait = deadline.saturating_sub(now()).clamp(1, 15_000) as u32;
    let session = match tls::attach(TLS, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(err)) => return Err(Fail(EXIT_TLS_ERROR, format!("TLS: {:?}", err)).into()),
        Err(_) => return Err(Fail(EXIT_TLS_ERROR, "NO TLS CLIENT (THE LAUNCHER LENT NONE)".into()).into()),
    };
    let failed = match tls::connect(TLS, session, url.host, address, url.port, false, wait) {
        Ok(Ok(_)) => None,
        Ok(Err(tls::Error::Certificate)) => {
            Some(Fail(EXIT_CERTIFICATE, format!("{}: CERTIFICATE REFUSED", url.host)).into())
        }
        Ok(Err(tls::Error::Timeout)) => Some(Fail(EXIT_TIMEOUT, format!("{}: NO ANSWER", url.host)).into()),
        Ok(Err(tls::Error::Denied)) => Some(Refused::Grant),
        Ok(Err(err @ (tls::Error::Refused | tls::Error::NoNetwork))) => {
            Some(Fail(EXIT_NO_CONNECTION, format!("{}:{}: {:?}", url.host, url.port, err)).into())
        }
        Ok(Err(err)) => Some(Fail(EXIT_TLS_ERROR, format!("{}: TLS {:?}", url.host, err)).into()),
        Err(err) => Some(Fail(EXIT_TLS_ERROR, format!("{}: TLS {:?}", url.host, err)).into()),
    };
    if let Some(refused) = failed {
        let _ = tls::close(TLS, session);
        return Err(refused);
    }
    Ok(TlsLink { session, deadline, poll_esc_cancel })
}

#[inline(never)]
fn connect_https_with_policy(
    url: &Url<'_>,
    deadline: usize,
    quiet: bool,
    poll_esc_cancel: bool,
    allow_net_ask: bool,
    reason: &str,
) -> Result<Box<Connection<TlsLink>>, Fail> {
    let link = match resolve(url.host).and_then(|addr| tls_open(url, addr, deadline, poll_esc_cancel)) {
        Ok(link) => link,
        Err(Refused::Fail(fail)) => return Err(fail),
        Err(Refused::Grant) if !allow_net_ask => {
            return Err(Fail(
                EXIT_NO_CONNECTION,
                format!("{}:{}: NOT IN ITS GRANT (--no-ask REFUSED RUNTIME FLOW QUESTION)", url.host, url.port),
            ))
        }
        Err(Refused::Grant) => {
            let addr = ask_flow_reason(url, deadline, quiet, reason)?;
            match tls_open(url, addr, deadline, poll_esc_cancel) {
                Ok(link) => link,
                Err(Refused::Fail(fail)) => return Err(fail),
                Err(Refused::Grant) => {
                    return Err(Fail(
                        EXIT_NO_CONNECTION,
                        format!("{}:{}: DENIED, THOUGH ALLOWED", url.host, url.port),
                    ))
                }
            }
        }
    };
    Ok(Box::new(Connection::new(link)))
}

#[inline(never)]
fn connect_https(
    url: &Url<'_>,
    deadline: usize,
    quiet: bool,
    poll_esc_cancel: bool,
) -> Result<Box<Connection<TlsLink>>, Fail> {
    connect_https_with_policy(
        url,
        deadline,
        quiet,
        poll_esc_cancel,
        true,
        "the configured language model provider",
    )
}

fn check_https_url(raw: &str) -> Result<Url<'_>, Fail> {
    let parsed = Url::parse(raw).map_err(|_| Fail(EXIT_CONFIG, format!("{:?}: NOT A VALID https:// URL", raw)))?;
    if !parsed.https {
        return Err(Fail(
            EXIT_SECURITY_REFUSED,
            format!("{}: PLAIN HTTP REFUSED FOR LANGUAGE MODEL API CALLS; USE https:// (MC-11.6)", raw),
        ));
    }
    Ok(parsed)
}

fn load_config() -> Result<ConfigFile, Fail> {
    if !mind::fs::own::given() {
        return Err(Fail(EXIT_CONFIG, "NO OWN DIRECTORY GIVEN BY LOADER (RUN 'agent' BY ITS NAME)".into()));
    }
    let mut buf = vec![0u8; 16 * 1024];
    match mind::fs::own::read(CONFIG_FILE, &mut buf) {
        Ok(n) => {
            let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_CONFIG, "agent.conf IS NOT UTF-8".into()))?;
            ConfigFile::parse(text).map_err(|why| Fail(EXIT_CONFIG, why))
        }
        Err(mind::fs::Error::NotFound) => Ok(ConfigFile::default()),
        Err(err) => Err(Fail(EXIT_CONFIG, format!("agent.conf: {:?}", err))),
    }
}

fn save_config(cfg: &ConfigFile) -> Result<(), Fail> {
    if !mind::fs::own::given() {
        return Err(Fail(EXIT_CONFIG, "NO OWN DIRECTORY GIVEN BY LOADER (RUN 'agent' BY ITS NAME)".into()));
    }
    let encoded = cfg.encode();
    mind::fs::own::write(CONFIG_FILE, encoded.as_bytes()).map_err(|err| Fail(EXIT_CONFIG, format!("agent.conf: {:?}", err)))
}

fn require_secrets_client() -> Result<(), Fail> {
    if mind::dev::cap_info(SLOT_SECRETS).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(EXIT_CONFIG, "NO SECRETS CLIENT IN SLOT_SECRETS (RUN 'agent' BY ITS NAME)".into()));
    }
    Ok(())
}

fn key_set(name: &str) -> Result<(), Fail> {
    require_secrets_client()?;
    let mut buf = vec![0u8; SECRET_MAX];
    let len_res: Result<usize, Fail> = if mind::io::has_input() {
        let mut total = 0;
        loop {
            if total == buf.len() {
                break Err(Fail(EXIT_USAGE, "PIPED API KEY EXCEEDS 16384 BYTES".into()));
            }
            match mind::io::read(&mut buf[total..]) {
                Ok(0) => {
                    while total > 0 && matches!(buf[total - 1], b'\n' | b'\r' | b' ' | b'\t') {
                        total -= 1;
                    }
                    break Ok(total);
                }
                Ok(n) => total += n,
                Err(err) => break Err(Fail(EXIT_USAGE, format!("STDIN READ FAILED: {:?}", err))),
            }
        }
    } else {
        if mind::dev::cap_info(SLOT_SHELL).0 != CAP_KIND_ENDPOINT {
            wipe(&mut buf);
            return Err(Fail(
                EXIT_USAGE,
                format!("key set {}: RUN 'agent --line key set {}' OR PIPE THE KEY ON STDIN", name, name),
            ));
        }
        let mut prompt = format!("API KEY FOR {}", name);
        let mut cut = prompt.len().min(80);
        while !prompt.is_char_boundary(cut) {
            cut -= 1;
        }
        prompt.truncate(cut);
        match shell::secret_line(Endpoint(SLOT_SHELL), &prompt, &mut buf[..256]) {
            Ok(Ok(mut n)) => {
                while n > 0 && matches!(buf[n - 1], b'\n' | b'\r' | b' ' | b'\t') {
                    n -= 1;
                }
                Ok(n)
            }
            Ok(Err(shell::Error::Declined)) => Err(Fail(EXIT_USAGE, format!("key set {}: DECLINED AT THE CONSOLE", name))),
            Ok(Err(err)) => Err(Fail(EXIT_USAGE, format!("key set {}: SHELL REFUSED SECRET LINE ({:?}); PASS --line", name, err))),
            Err(err) => Err(Fail(EXIT_USAGE, format!("key set {}: SECRET LINE IPC FAILED ({:?})", name, err))),
        }
    };

    let len = match len_res {
        Ok(n) => n,
        Err(fail) => {
            wipe(&mut buf);
            return Err(fail);
        }
    };

    let valid = core::str::from_utf8(&buf[..len]).ok().and_then(|s| SecretKey::new(s).ok());
    if valid.is_none() {
        wipe(&mut buf);
        return Err(Fail(EXIT_USAGE, format!("key set {}: KEY MUST BE NON-EMPTY VISIBLE ASCII WITHOUT SPACES", name)));
    }
    drop(valid);

    let stored = keystore::secret_put(SECRETS, name, &buf[..len]);
    wipe(&mut buf);
    match stored {
        Ok(Ok(())) => {
            mind::println!("AGENT: KEY {:?} KEPT IN KEYSTORE ({} BYTES)", name, len);
            Ok(())
        }
        Ok(Err(err)) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE REFUSED {:?}: {:?}", name, err))),
        Err(err) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE CALL FAILED: {:?}", err))),
    }
}

fn key_list() -> Result<(), Fail> {
    require_secrets_client()?;
    match keystore::secret_list(SECRETS) {
        Ok(Ok(names)) => {
            if names.as_slice().is_empty() {
                mind::println!("AGENT: NO KEYS IN KEYSTORE");
            } else {
                for entry in names.as_slice() {
                    mind::println!("{}", entry.as_str());
                }
            }
            Ok(())
        }
        Ok(Err(err)) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE: {:?}", err))),
        Err(err) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE CALL FAILED: {:?}", err))),
    }
}

fn key_delete(name: &str) -> Result<(), Fail> {
    require_secrets_client()?;
    match keystore::secret_delete(SECRETS, name) {
        Ok(Ok(true)) => {
            mind::println!("AGENT: KEY {:?} REMOVED", name);
            Ok(())
        }
        Ok(Ok(false)) => Err(Fail(EXIT_CONFIG, format!("KEY {:?} WAS NOT IN KEYSTORE", name))),
        Ok(Err(err)) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE: {:?}", err))),
        Err(err) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE CALL FAILED: {:?}", err))),
    }
}

fn read_secret_key(name: &str) -> Result<SecretKey, Fail> {
    require_secrets_client()?;
    let mut buf = vec![0u8; SECRET_MAX];
    let got = keystore::secret_get(SECRETS, name, &mut buf);
    let result = match got {
        Ok(Ok(n)) => match core::str::from_utf8(&buf[..n]).ok().and_then(|s| SecretKey::new(s).ok()) {
            Some(k) => Ok(k),
            None => Err(Fail(EXIT_CONFIG, format!("KEY {:?} IN KEYSTORE IS NOT VALID VISIBLE ASCII", name))),
        },
        Ok(Err(keystore::Error::Missing)) => Err(Fail(
            EXIT_CONFIG,
            format!("KEY {:?} NOT FOUND IN KEYSTORE (RUN 'agent --line key set {}')", name, name),
        )),
        Ok(Err(err)) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE {:?}: {:?}", name, err))),
        Err(err) => Err(Fail(EXIT_CONFIG, format!("KEYSTORE CALL FAILED: {:?}", err))),
    };
    wipe(&mut buf);
    result
}

fn config_set(cs: ConfigSet) -> Result<(), Fail> {
    let mut cfg = load_config()?;
    {
        let p = cfg.ensure_profile(&cs.name).map_err(|why| Fail(EXIT_CONFIG, why))?;
        if let Some(fmt_name) = cs.format {
            let kind = ProviderKind::parse(&fmt_name).ok_or_else(|| {
                Fail(
                    EXIT_USAGE,
                    format!("UNKNOWN FORMAT {:?} (EXPECTED anthropic, openai-chat, openai-responses, gemini, nnd)", fmt_name),
                )
            })?;
            p.format = kind.as_str().to_string();
            if p.version.is_empty() {
                p.version = kind.default_version().to_string();
            }
            if kind == ProviderKind::Nnd && cs.key_name.is_none() && p.url.is_empty() {
                p.key_name = None;
            }
        }
        if let Some(url) = cs.url {
            if p.format != "nnd" && !url.eq_ignore_ascii_case("nnd") && !url.eq_ignore_ascii_case("none") {
                check_https_url(&url)?;
            }
            p.url = url;
        }
        if let Some(model) = cs.model {
            if model.trim().is_empty() {
                return Err(Fail(EXIT_USAGE, "MODEL NAME MUST NOT BE EMPTY".into()));
            }
            p.model = model.trim().to_string();
        }
        if let Some(key_opt) = cs.key_name {
            p.key_name = key_opt;
        }
        if let Some(ver) = cs.version {
            p.version = ver;
        }
        if let Some(max_tok) = cs.max_tokens {
            p.max_tokens = max_tok;
        }
        if let Some(cw) = cs.context_window {
            p.context_window = cw;
        }
        if let Some(ic) = cs.input_cost_micros {
            p.input_cost_micros_per_mtok = Some(ic);
        }
        if let Some(oc) = cs.output_cost_micros {
            p.output_cost_micros_per_mtok = Some(oc);
        }

        if p.format.is_empty() {
            return Err(Fail(
                EXIT_USAGE,
                format!("PROFILE {:?} NEEDS --format <anthropic|openai-chat|openai-responses|gemini|nnd>", cs.name),
            ));
        }
        let kind = ProviderKind::parse(&p.format).ok_or_else(|| Fail(EXIT_CONFIG, format!("INVALID FORMAT {:?}", p.format)))?;
        if p.version.is_empty() {
            p.version = kind.default_version().to_string();
        }
        kind.check_version(&p.version).map_err(|e| Fail(EXIT_CONFIG, format!("{}", e)))?;
        match kind {
            ProviderKind::Nnd => {
                if p.url.is_empty() {
                    p.url = String::from("nnd");
                }
            }
            ProviderKind::Remote(_) => {
                if p.url.is_empty() {
                    return Err(Fail(EXIT_USAGE, format!("PROFILE {:?} NEEDS --url <https://...>", cs.name)));
                }
                check_https_url(&p.url)?;
                if p.model.is_empty() {
                    return Err(Fail(EXIT_USAGE, format!("PROFILE {:?} NEEDS --model <model> (NO MODEL IS HARDCODED)", cs.name)));
                }
            }
        }
    }
    if cs.make_default || cfg.default_profile.is_none() {
        cfg.default_profile = Some(cs.name.clone());
    }
    save_config(&cfg)?;
    let p = cfg.get_profile(Some(&cs.name)).map_err(|why| Fail(EXIT_CONFIG, why))?;
    let def_mark = if cfg.default_profile.as_deref() == Some(cs.name.as_str()) { " (default)" } else { "" };
    mind::println!(
        "AGENT: PROFILE {}{} format={} url={} model={} version={} key={} context_window={}",
        p.name,
        def_mark,
        p.format,
        p.url,
        if p.model.is_empty() { "(none)" } else { p.model.as_str() },
        p.version,
        p.key_name.as_deref().unwrap_or("none"),
        p.context_window
    );
    Ok(())
}

fn config_default(name: &str) -> Result<(), Fail> {
    let mut cfg = load_config()?;
    let _ = cfg.get_profile(Some(name)).map_err(|why| Fail(EXIT_CONFIG, why))?;
    cfg.default_profile = Some(name.to_string());
    save_config(&cfg)?;
    mind::println!("AGENT: DEFAULT PROFILE IS {}", name);
    Ok(())
}

fn config_remove(name: &str) -> Result<(), Fail> {
    let mut cfg = load_config()?;
    let before = cfg.profiles.len();
    cfg.profiles.retain(|p| p.name != name);
    if cfg.profiles.len() == before {
        return Err(Fail(EXIT_CONFIG, format!("PROFILE {:?} NOT FOUND", name)));
    }
    if cfg.default_profile.as_deref() == Some(name) {
        cfg.default_profile = cfg.profiles.first().map(|p| p.name.clone());
    }
    save_config(&cfg)?;
    mind::println!("AGENT: PROFILE {} REMOVED", name);
    Ok(())
}

fn config_show() -> Result<(), Fail> {
    let cfg = load_config()?;
    if cfg.profiles.is_empty() {
        mind::println!("AGENT: NO PROFILES CONFIGURED (USE 'agent --line config set')");
        return Ok(());
    }
    for p in &cfg.profiles {
        let mark = if cfg.default_profile.as_deref() == Some(p.name.as_str()) { "*" } else { " " };
        mind::println!(
            "{} {} format={} model={} version={} key={} max_tokens={} context_window={} url={}",
            mark,
            p.name,
            p.format,
            p.model,
            p.version,
            p.key_name.as_deref().unwrap_or("none"),
            p.max_tokens,
            p.context_window,
            p.url
        );
    }
    for srv in &cfg.mcp_servers {
        mind::println!(
            "  mcp {} authority={} url={} summary={:?}",
            srv.name,
            srv.authority.as_str(),
            srv.url,
            srv.summary
        );
    }
    Ok(())
}

fn mcp_add(srv: McpServerConfig) -> Result<(), Fail> {
    let mut cfg = load_config()?;
    let line = format!(
        "AGENT: MCP {} authority={} url={} summary={:?}",
        srv.name,
        srv.authority.as_str(),
        srv.url,
        srv.summary
    );
    cfg.upsert_mcp_server(srv).map_err(|why| Fail(EXIT_CONFIG, why))?;
    save_config(&cfg)?;
    mind::println!("{}", line);
    Ok(())
}

fn mcp_remove(name: &str) -> Result<(), Fail> {
    let mut cfg = load_config()?;
    let before = cfg.mcp_servers.len();
    cfg.mcp_servers.retain(|s| s.name != name);
    if cfg.mcp_servers.len() == before {
        return Err(Fail(EXIT_CONFIG, format!("MCP SERVER {:?} NOT FOUND", name)));
    }
    save_config(&cfg)?;
    mind::println!("AGENT: MCP {} REMOVED", name);
    Ok(())
}

fn mcp_list() -> Result<(), Fail> {
    let cfg = load_config()?;
    if cfg.mcp_servers.is_empty() {
        mind::println!("AGENT: NO MCP SERVERS CONFIGURED (USE 'agent --line mcp add')");
        return Ok(());
    }
    for srv in &cfg.mcp_servers {
        mind::println!(
            "{} authority={} url={} summary={:?}",
            srv.name,
            srv.authority.as_str(),
            srv.url,
            srv.summary
        );
    }
    Ok(())
}

// --- Blockstore format-4 checkpoints (`SLOT_BLOCKSTORE`) & own-directory fallback (`SLOT_OWN`) ---

fn has_blockstore() -> bool {
    mind::dev::cap_info(SLOT_BLOCKSTORE).0 == CAP_KIND_ENDPOINT
}

#[derive(Clone, Copy)]
struct BlockstoreClient;

impl checkpoint::Store for BlockstoreClient {
    fn put(&mut self, data: &[u8]) -> Result<Cid, CkptError> {
        let mut out = [0u8; 36];
        match blockstore::put(STORE, blockstore::Codec::Raw, data, &mut out) {
            Ok(Ok(n)) => Cid::from_bytes(&out[..n]).map_err(|_| CkptError::Store),
            _ => Err(CkptError::Store),
        }
    }

    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, CkptError> {
        match blockstore::get(STORE, &cid.to_bytes(), out) {
            Ok(Ok(n)) => Ok(n),
            _ => Err(CkptError::Store),
        }
    }

    fn snapshot(&mut self, names: [&str; 2]) -> Result<[(u64, Option<Cid>); 2], CkptError> {
        let texts = names.map(|n| Text::new(n).unwrap_or_default());
        let Ok(Ok(heads)) = blockstore::snapshot(STORE, &texts) else {
            return Err(CkptError::Store);
        };
        let mut out = [(0, None); 2];
        for (o, h) in out.iter_mut().zip(heads.as_slice()) {
            *o = (h.version, Cid::from_bytes(h.root.as_slice()).ok());
        }
        Ok(out)
    }

    fn commit(&mut self, names: [&str; 2], expected: u64, roots: [Cid; 2]) -> Result<u64, CkptError> {
        let updates = [0, 1].map(|k| Update {
            name: Text::new(names[k]).unwrap_or_default(),
            expected,
            root: List::from_slice(&roots[k].to_bytes()).unwrap_or_default(),
        });
        match blockstore::commit(STORE, &updates) {
            Ok(Ok(done)) => done.versions.as_slice().first().copied().ok_or(CkptError::Store),
            Ok(Err(blockstore::Error::Conflict)) => Err(CkptError::Fenced),
            _ => Err(CkptError::Store),
        }
    }
}

impl Blocks for BlockstoreClient {
    fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, dag::Error> {
        let bs_codec = match codec {
            Codec::Raw => blockstore::Codec::Raw,
            Codec::DagCbor => blockstore::Codec::DagCbor,
        };
        let mut out = [0u8; 36];
        match blockstore::put(STORE, bs_codec, data, &mut out) {
            Ok(Ok(n)) => Cid::from_bytes(&out[..n]).map_err(|_| dag::Error::Store),
            Ok(Err(blockstore::Error::Full)) => Err(dag::Error::Full),
            Ok(Err(blockstore::Error::Corrupt)) => Err(dag::Error::Corrupt),
            _ => Err(dag::Error::Store),
        }
    }

    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        match blockstore::get(STORE, &cid.to_bytes(), out) {
            Ok(Ok(n)) => Ok(n),
            Ok(Err(blockstore::Error::NotFound)) => Err(dag::Error::NotFound),
            Ok(Err(blockstore::Error::Corrupt)) => Err(dag::Error::Corrupt),
            _ => Err(dag::Error::Store),
        }
    }

    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> {
        match blockstore::has(STORE, &cid.to_bytes()) {
            Ok(Ok(h)) => Ok(h),
            _ => Err(dag::Error::Store),
        }
    }
}

impl worktree::Names for BlockstoreClient {
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<Option<u64>, dag::Error> {
        match blockstore::publish(STORE, name, expected, &root.to_bytes()) {
            Ok(Ok(done)) => Ok(Some(done.version)),
            Ok(Err(blockstore::Error::Conflict)) => Ok(None),
            _ => Err(dag::Error::Store),
        }
    }

    fn version(&mut self, name: &str) -> Result<u64, dag::Error> {
        let Ok(Ok(heads)) = blockstore::snapshot(STORE, &[Text::new(name).unwrap_or_default()]) else {
            return Err(dag::Error::Store);
        };
        heads.as_slice().first().map(|h| h.version).ok_or(dag::Error::Store)
    }
}

impl CarStore for BlockstoreClient {
    fn snapshot(&mut self, names: &[&str], heads: &mut [(u64, Option<Cid>)]) -> Result<(), dag::Error> {
        let mut texts = [Text::<64>::default(); car::NAMES];
        for (text, name) in texts.iter_mut().zip(names) {
            *text = Text::new(name).ok_or(dag::Error::Store)?;
        }
        match blockstore::snapshot(STORE, &texts[..names.len()]) {
            Ok(Ok(got)) if got.as_slice().len() == names.len() => {
                for (head, g) in heads.iter_mut().zip(got.as_slice()) {
                    *head = (g.version, Cid::from_bytes(g.root.as_slice()).ok());
                }
                Ok(())
            }
            _ => Err(dag::Error::Store),
        }
    }

    fn collect(&mut self) -> Result<u64, dag::Error> {
        match blockstore::collect(STORE) {
            Ok(Ok(c)) => Ok(c.blocks as u64),
            _ => Err(dag::Error::Store),
        }
    }
}

struct CarFileInput(mind::fs::File);
impl CarSource for CarFileInput {
    fn read_at(&mut self, at: u64, out: &mut [u8]) -> Result<usize, car::Error> {
        let Ok(at32) = u32::try_from(at) else { return Ok(0); };
        let most = out.len().min((u32::MAX - at32) as usize);
        self.0.read_at(at32 as usize, &mut out[..most]).map_err(|_| car::Error::File)
    }
}

struct CarFileOutput<'p> {
    path: &'p str,
    file: Option<mind::fs::File>,
    size: u64,
}
impl CarFileOutput<'_> {
    fn close(self, whole: bool) -> bool {
        let Some(file) = self.file else { return false; };
        if whole && file.flush().is_ok() {
            return true;
        }
        drop(file);
        let _ = mind::fs::remove(self.path);
        false
    }
}
impl CarTarget for CarFileOutput<'_> {
    fn write(&mut self, data: &[u8]) -> Result<(), car::Error> {
        if self.size + data.len() as u64 > u32::MAX as u64 {
            return Err(car::Error::File);
        }
        if self.file.is_none() {
            self.file = Some(mind::fs::File::create(self.path).map_err(|_| car::Error::File)?);
        }
        let f = self.file.as_mut().unwrap();
        if f.write(data).ok() != Some(data.len()) {
            return Err(car::Error::File);
        }
        self.size += data.len() as u64;
        Ok(())
    }
}

#[inline(never)]
fn list_blockstore_sessions() -> Vec<(String, bool)> {
    if !has_blockstore() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut after = Text::<64>::default();
    let mut buf = vec![0u8; checkpoint::MAX];
    loop {
        let Ok(Ok(page)) = blockstore::names(STORE, "checkpoint/agent.", after.as_str()) else {
            break;
        };
        let slice = page.as_slice();
        if slice.is_empty() {
            break;
        }
        for entry in slice {
            let name = entry.name.as_str();
            if let Some(id) = name.strip_prefix("checkpoint/agent.") {
                if !id.is_empty() && !id.contains('/') {
                    let is_rel = Cid::from_bytes(entry.root.as_slice())
                        .ok()
                        .and_then(|cid| blockstore::get(STORE, &cid.to_bytes(), &mut buf).ok()?.ok())
                        .is_some_and(|n| buf[..n].starts_with(checkpoint::RELEASED));
                    out.push((id.to_string(), is_rel));
                }
            }
        }
        if slice.len() == 16 {
            after = slice.last().unwrap().name;
        } else {
            break;
        }
    }
    out
}

#[inline(never)]
fn list_own_session_ids() -> Vec<String> {
    if !mind::fs::own::given() {
        return Vec::new();
    }
    let Ok(Ok(root)) = vfs::root(OWN, "") else { return Vec::new(); };
    let Ok(Ok(dir)) = vfs::open_dir(OWN, root, "sessions", false) else {
        let _ = vfs::close(OWN, root);
        return Vec::new();
    };
    let mut ids = Vec::new();
    let mut start = 0u32;
    while let Ok(Ok(entries)) = vfs::list(OWN, dir, start) {
        if entries.is_empty() {
            break;
        }
        for e in entries.as_slice() {
            if !e.directory {
                if let Some(stem) = e.name.as_str().strip_suffix(".json") {
                    ids.push(stem.to_string());
                }
            }
        }
        start += entries.len() as u32;
    }
    let _ = vfs::close(OWN, dir);
    let _ = vfs::close(OWN, root);
    ids.sort();
    ids
}

#[inline(never)]
fn list_all_session_entries() -> Vec<(String, bool)> {
    let mut entries = list_blockstore_sessions();
    for own_id in list_own_session_ids() {
        if !entries.iter().any(|(id, _)| id == &own_id) {
            entries.push((own_id, false));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

fn next_session_seed() -> u64 {
    let seq = SESSION_SEED_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Some(hw) = mind::random::u64() {
        hw ^ seq.wrapping_mul(0x9e3779b97f4a7c15)
    } else {
        mind::time::monotonic_ns()
            ^ mind::time::rdtsc().rotate_left(21)
            ^ seq.wrapping_mul(0x9e3779b97f4a7c15)
    }
}

fn next_own_random_session_id(existing_ids: &[String]) -> String {
    for _ in 0..32 {
        let candidate = ckpt::format_session_id_from_seed(next_session_seed());
        if !existing_ids.iter().any(|e| e == &candidate) {
            return candidate;
        }
    }
    ckpt::format_session_id_from_seed(next_session_seed())
}

fn write_latest_pointer(id: &str) {
    if mind::fs::own::given() && ensure_sessions_dir().is_ok() {
        let _ = mind::fs::own::write("sessions/latest", id.as_bytes());
    }
}

fn resolve_resume_target_id(wanted: &str) -> Result<String, Fail> {
    if wanted != "latest" {
        return Ok(wanted.to_string());
    }
    let entries = list_all_session_entries();
    if mind::fs::own::given() {
        let mut id_buf = [0u8; 64];
        if let Ok(n) = mind::fs::own::read("sessions/latest", &mut id_buf) {
            let s = core::str::from_utf8(&id_buf[..n]).unwrap_or("").trim();
            if !s.is_empty() && entries.iter().any(|(id, rel)| id == s && !*rel) {
                return Ok(s.to_string());
            }
        }
    }
    entries
        .iter()
        .rev()
        .find(|(_, rel)| !*rel)
        .map(|(id, _)| id.clone())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO SAVED SESSION FOUND TO RESUME".into()))
}

fn ensure_sessions_dir() -> Result<(), Fail> {
    if !mind::fs::own::given() {
        return Err(Fail(EXIT_CONFIG, "NO OWN DIRECTORY GIVEN BY LOADER".into()));
    }
    let root = vfs::root(OWN, "")
        .map_err(|_| Fail(EXIT_CONFIG, "SLOT_OWN IPC FAILED".into()))?
        .map_err(|e| Fail(EXIT_CONFIG, format!("SLOT_OWN ROOT: {:?}", e)))?;
    let sub = vfs::open_dir(OWN, root, "sessions", true);
    let _ = vfs::close(OWN, root);
    match sub {
        Ok(Ok(dir)) => {
            let _ = vfs::close(OWN, dir);
            Ok(())
        }
        Ok(Err(e)) => Err(Fail(EXIT_CONFIG, format!("system/own/agent/sessions: {:?}", e))),
        Err(_) => Err(Fail(EXIT_CONFIG, "SLOT_OWN OPEN_DIR FAILED".into())),
    }
}

fn save_session_own(session: &Session) -> Result<(), Fail> {
    if !mind::fs::own::given() {
        return Ok(());
    }
    ensure_sessions_dir()?;
    let json = session.encode_json();
    let file_path = format!("sessions/{}.json", session.id);
    mind::fs::own::write(&file_path, json.as_bytes())
        .map_err(|e| Fail(EXIT_CONFIG, format!("SAVE {}: {:?}", file_path, e)))?;
    let _ = mind::fs::own::write("sessions/latest", session.id.as_bytes());
    Ok(())
}

fn load_session_own(target_id: &str) -> Result<Session, Fail> {
    if !mind::fs::own::given() {
        return Err(Fail(EXIT_CONFIG, "NO OWN DIRECTORY GIVEN BY LOADER (CANNOT RESUME SESSION)".into()));
    }
    let path = format!("sessions/{}.json", target_id);
    let mut buf = vec![0u8; SESSION_BYTES_MAX];
    let n = mind::fs::own::read(&path, &mut buf)
        .map_err(|e| Fail(EXIT_CONFIG, format!("SESSION {:?} NOT READABLE ({:?})", target_id, e)))?;
    let mut parser = ParseService(PARSE);
    Session::decode_json(&buf[..n], &mut parser).map_err(|why| Fail(EXIT_CONFIG, why))
}

enum ActivePersistence {
    Checkpoint(Box<CheckpointPersistence<BlockstoreClient>>),
    OwnFallback { next_id: u64 },
}

impl ActivePersistence {
    fn log_if_fenced(err: &LoopError) {
        if let LoopError::ApiCode(code, msg) = err {
            if *code == EXIT_FENCED {
                let _ = mind::log::write(mind::log::INFO, &format!("[AGENT] {}", msg));
            }
        }
    }
}

impl SessionPersistence for ActivePersistence {
    fn begin_effect(&mut self, session: &mut Session, tool_use_id: &str, what: &str) -> Result<u64, LoopError> {
        match self {
            ActivePersistence::Checkpoint(c) => {
                let res = c.begin_effect(session, tool_use_id, what);
                if let Err(ref e) = res {
                    Self::log_if_fenced(e);
                } else {
                    write_latest_pointer(&session.id);
                }
                res
            }
            ActivePersistence::OwnFallback { next_id } => {
                *next_id += 1;
                session.set_journal_effect_id(tool_use_id, *next_id);
                save_session_own(session).map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?;
                Ok(*next_id)
            }
        }
    }

    fn settle_effect(&mut self, session: &Session, effect_id: u64, outcome: CkptOutcome) -> Result<(), LoopError> {
        match self {
            ActivePersistence::Checkpoint(c) => {
                let res = c.settle_effect(session, effect_id, outcome);
                if let Err(ref e) = res {
                    Self::log_if_fenced(e);
                } else {
                    write_latest_pointer(&session.id);
                }
                res
            }
            ActivePersistence::OwnFallback { .. } => {
                save_session_own(session).map_err(|Fail(c, m)| LoopError::ApiCode(c, m))
            }
        }
    }

    fn save_turn(&mut self, session: &Session) -> Result<(), LoopError> {
        match self {
            ActivePersistence::Checkpoint(c) => {
                let res = c.save_turn(session);
                if let Err(ref e) = res {
                    Self::log_if_fenced(e);
                } else {
                    write_latest_pointer(&session.id);
                }
                res
            }
            ActivePersistence::OwnFallback { .. } => {
                save_session_own(session).map_err(|Fail(c, m)| LoopError::ApiCode(c, m))
            }
        }
    }
}

fn current_held_needs(line_mode: bool) -> HeldNeeds {
    HeldNeeds {
        store_major: has_blockstore().then_some(mind::idl::blockstore::VERSION.0),
        project_major: (mind::dev::cap_info(SLOT_VFS).0 == CAP_KIND_ENDPOINT)
            .then_some(mind::idl::vfs::VERSION.0),
        shell_major: (!line_mode && mind::dev::cap_info(SLOT_SHELL).0 == CAP_KIND_ENDPOINT)
            .then_some(mind::idl::shell::VERSION.0),
        llm_major: (mind::dev::cap_info(SLOT_TLS).0 == CAP_KIND_ENDPOINT)
            .then_some(mind::idl::tls::VERSION.0),
    }
}

fn sessions_list() -> Result<(), Fail> {
    let entries = list_all_session_entries();
    if entries.is_empty() {
        mind::println!("AGENT: NO SAVED SESSIONS");
        return Ok(());
    }
    let latest = resolve_resume_target_id("latest").unwrap_or_default();
    for (id, is_rel) in &entries {
        let mark = if !*is_rel && id == &latest { "*" } else { " " };
        if *is_rel {
            mind::println!("{} {} (released)", mark, id);
        } else {
            mind::println!("{} {}", mark, id);
        }
    }
    Ok(())
}

fn bind_file_slot_for_car(raw_args: &str) -> Result<(), Fail> {
    let _ = mind::ipc::drop_cap(SLOT_VFS);
    let _ = mind::ipc::drop_cap(SLOT_STOREFS);
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(EXIT_CONFIG, "NO FILE CAPABILITY IN SLOT_FILE FOR CAR ARCHIVE".into()));
    }
    let shell_base = shell_scoped_base(raw_args);
    mind::fs::use_scope(Endpoint(SLOT_FILE), &shell_base);
    Ok(())
}

fn move_session_cmd(session_id: &str, car_path: &str, raw_args: &str) -> Result<(), Fail> {
    if !has_blockstore() {
        drop_unused_vfs_caps();
        return Err(Fail(EXIT_CONFIG, "NO BLOCKSTORE CLIENT IN SLOT_BLOCKSTORE FOR --move".into()));
    }
    bind_file_slot_for_car(raw_args)?;
    let mut store = BlockstoreClient;
    let output = CarFileOutput { path: car_path, file: None, size: 0 };
    let res = ckpt::move_session_to_car(&mut store, session_id, output);
    let (out_target, ckpt_epoch, exported, already_released) = match res {
        Ok(v) => v,
        Err((c, m)) => {
            let _ = mind::ipc::drop_cap(SLOT_FILE);
            return Err(Fail(c, m));
        }
    };
    let flushed = out_target.close(true);
    let _ = mind::ipc::drop_cap(SLOT_FILE);
    if !flushed {
        return Err(Fail(EXIT_CONFIG, format!("FAILED TO FLUSH CAR ARCHIVE {:?}", car_path)));
    }
    let hex = llm::hex_encode_32(&exported.digest);
    if already_released {
        mind::println!(
            "AGENT: RELEASED {} BEFORE: RE-EXPORTED EPOCH {} TO {} ({} BLOCKS, {} BYTES, SHA-256 {})",
            session_id,
            ckpt_epoch,
            car_path,
            exported.blocks,
            exported.bytes,
            hex
        );
    } else {
        mind::println!(
            "AGENT: RELEASED {} AND MOVED EPOCH {} TO {} ({} BLOCKS, {} BYTES, SHA-256 {}) (MC-6.12)",
            session_id,
            ckpt_epoch,
            car_path,
            exported.blocks,
            exported.bytes,
            hex
        );
    }
    Ok(())
}

fn import_session_cmd(car_path: &str, raw_args: &str) -> Result<(), Fail> {
    if !has_blockstore() {
        drop_unused_vfs_caps();
        return Err(Fail(EXIT_CONFIG, "NO BLOCKSTORE CLIENT IN SLOT_BLOCKSTORE FOR --import".into()));
    }
    bind_file_slot_for_car(raw_args)?;
    let file = mind::fs::File::open(car_path)
        .map_err(|e| Fail(EXIT_CONFIG, format!("CANNOT OPEN CAR ARCHIVE {:?} ({:?})", car_path, e)))?;
    let mut store = BlockstoreClient;
    let res = ckpt::import_session_car(&mut store, CarFileInput(file));
    let _ = mind::ipc::drop_cap(SLOT_FILE);
    let (imported, outcomes) = res.map_err(|(c, m)| Fail(c, m))?;
    for (name, outcome) in &outcomes {
        if let Some(id) = name.strip_prefix("checkpoint/agent.") {
            if !id.contains('/') {
                write_latest_pointer(id);
            }
        }
        match outcome {
            CarOutcome::Published(v) => mind::println!("PUBLISHED {} VERSION {}", name, v),
            CarOutcome::Same(v) => mind::println!("SAME {} VERSION {}", name, v),
            CarOutcome::Conflict { version, .. } => mind::println!("CONFLICT {} VERSION {}", name, version),
        }
    }
    let hex = llm::hex_encode_32(&imported.checked.digest);
    mind::println!(
        "AGENT: IMPORTED {}: {} NAMES, {} BLOCKS ({} STORED, {} REPAIRED, {} HELD), {} BYTES, SHA-256 {}",
        car_path,
        imported.checked.names,
        imported.checked.blocks,
        imported.stored,
        imported.repaired,
        imported.held,
        imported.checked.bytes,
        hex
    );
    Ok(())
}

fn settle_session_cmd(session_id: &str, settle_done: bool) -> Result<(), Fail> {
    if !has_blockstore() {
        return Err(Fail(EXIT_CONFIG, "NO BLOCKSTORE CLIENT IN SLOT_BLOCKSTORE FOR --settle".into()));
    }
    if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_SECURITY_REFUSED,
            "NO PARSER SERVICE IN SLOT_PARSE FOR --settle SESSION STATE (MC-11.11)".into(),
        ));
    }
    let outcome = if settle_done { CkptOutcome::Done } else { CkptOutcome::Failed };
    let word = if settle_done { "done" } else { "failed" };
    let mut store = BlockstoreClient;
    let mut parser = ParseService(PARSE);
    let (count, new_epoch) = ckpt::settle_pending_effects(&mut store, session_id, outcome, &mut parser)
        .map_err(|(c, m)| Fail(c, m))?;
    mind::println!(
        "AGENT: SETTLED {} PENDING EFFECT(S) IN SESSION {} AS {} (EPOCH {}) (MC-6.10)",
        count,
        session_id,
        word,
        new_epoch
    );
    Ok(())
}

// --- In-process VFS narrowing and ScopedVfsWorkspace ---

fn map_fs_error(e: mind::fs::Error) -> FsError {
    match e {
        mind::fs::Error::NotFound => FsError::NotFound,
        mind::fs::Error::Denied | mind::fs::Error::ReadOnly => FsError::Denied,
        mind::fs::Error::IsDirectory => FsError::IsDirectory,
        mind::fs::Error::NotDirectory => FsError::NotDirectory,
        mind::fs::Error::NoSpace | mind::fs::Error::NoMemory => FsError::NoSpace,
        mind::fs::Error::Invalid | mind::fs::Error::Name => FsError::Invalid,
        _ => FsError::Io,
    }
}

/// Narrows VFS access strictly to `opts.project_dir` via `Dir::scope` (read-only in `plan` mode) and drops every wider
/// filesystem capability (`SLOT_VFS`, `SLOT_STOREFS`, `SLOT_FILE`) before any model turn executes (MC-3.1, MC-3.4, MC-3.8).
fn narrow_project_vfs_scope(opts: &RunOptions, raw_args: &str) -> Result<(), Fail> {
    let _ = mind::ipc::drop_cap(SLOT_VFS);
    let _ = mind::ipc::drop_cap(SLOT_STOREFS);
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(EXIT_CONFIG, "NO PROJECT DIRECTORY CLIENT LENT IN SLOT_FILE".into()));
    }
    let shell_base = shell_scoped_base(raw_args);
    mind::fs::use_scope(Endpoint(SLOT_FILE), &shell_base);
    let dir = mind::fs::Dir::open(&opts.project_dir).map_err(|e| {
        let _ = mind::ipc::drop_cap(SLOT_FILE);
        Fail(EXIT_CONFIG, format!("PROJECT DIRECTORY {:?} CANNOT BE OPENED ({:?})", opts.project_dir, e))
    })?;
    let writable = opts.mode != PermissionMode::Plan;
    if let Err(e) = dir.scope(writable, SLOT_VFS) {
        drop(dir);
        let _ = mind::ipc::drop_cap(SLOT_FILE);
        return Err(Fail(EXIT_CONFIG, format!("FAILED TO NARROW VFS SCOPE TO {:?} ({:?})", opts.project_dir, e)));
    }
    drop(dir);
    let _ = mind::ipc::drop_cap(SLOT_FILE);
    mind::fs::use_scope(Endpoint(SLOT_VFS), &opts.project_dir);
    Ok(())
}

#[inline(never)]
fn fetch_https_page(raw_url: &str, max_time_secs: u32, allow_net_ask: bool, quiet: bool) -> Result<String, String> {
    if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
        return Err("fetch_url refused: no isolated parser service in SLOT_PARSE (MC-11.11)".into());
    }
    let mut current_url = webfetch::validate_fetch_url(raw_url)?;
    let deadline = now().saturating_add(max_time_secs as usize * 1000);
    let mut http_parser = mind::parse::Service(PARSE);

    for hop in 0..=webfetch::FETCH_REDIRECTS_MAX {
        if now() >= deadline {
            return Err("fetch_url timed out (--max-time)".into());
        }
        let parsed = Url::parse(&current_url).map_err(|_| format!("{:?}: invalid URL", current_url))?;
        if !parsed.https {
            return Err(format!("{}: plain http:// refused (MC-11.6)", current_url));
        }
        let reason = if hop == 0 {
            "a web page requested by agent's fetch_url tool"
        } else {
            "an HTTPS redirect from agent's fetch_url tool"
        };
        let mut conn = connect_https_with_policy(&parsed, deadline, quiet, false, allow_net_ask, reason)
            .map_err(|Fail(_, msg)| msg)?;
        let headers = [
            ("user-agent", "mind-agent/0.1"),
            ("accept", "text/html, text/plain, application/xhtml+xml, application/json;q=0.9, */*;q=0.1"),
            ("accept-encoding", "gzip, deflate"),
        ];
        let mut resp = conn
            .request(Method::Get, &parsed, &headers, None, &mut http_parser, true)
            .map_err(|e| format!("{}: HTTP {:?}", current_url, e))?;
        let head = resp.head;

        if matches!(head.status, 301 | 302 | 303 | 307 | 308) {
            if hop == webfetch::FETCH_REDIRECTS_MAX {
                return Err(format!("{}: exceeded {} redirects", raw_url, webfetch::FETCH_REDIRECTS_MAX));
            }
            let loc = head.location.as_str();
            current_url = webfetch::resolve_https_redirect(&current_url, loc)?;
            continue;
        }

        let mut body = Vec::new();
        http_coding::decode(&mut resp, webfetch::FETCH_RAW_BYTES_MAX, &mut |piece| {
            body.extend_from_slice(piece);
            true
        })
        .map_err(|e| format!("{}: body decode failed ({:?})", current_url, e))?;

        if !(200..300).contains(&head.status) {
            return Err(format!("{}: HTTP {}", current_url, head.status));
        }

        return webfetch::extract_readable_page(&current_url, head.media.as_str(), &body, TOOL_OUTPUT_BYTES_MAX);
    }
    Err(format!("{}: exceeded {} redirects", raw_url, webfetch::FETCH_REDIRECTS_MAX))
}

struct ScopedVfsWorkspace {
    base: String,
    allow_shell_rpc: bool,
    max_time_secs: u32,
    allow_net_ask: bool,
    quiet_net: bool,
}

impl Workspace for ScopedVfsWorkspace {
    fn read_file(&self, rel_path: &str, max_bytes: usize) -> Result<Vec<u8>, FsError> {
        let full = full_vfs_path(&self.base, rel_path);
        let mut f = mind::fs::File::open(&full).map_err(map_fs_error)?;
        if f.size() > max_bytes {
            return Err(FsError::Invalid);
        }
        let mut buf = vec![0u8; f.size()];
        let n = f.read(&mut buf).map_err(map_fs_error)?;
        buf.truncate(n);
        Ok(buf)
    }

    fn write_file(&mut self, rel_path: &str, data: &[u8]) -> Result<(), FsError> {
        let full = full_vfs_path(&self.base, rel_path);
        let mut f = mind::fs::File::create(&full).map_err(map_fs_error)?;
        f.write(data).map_err(map_fs_error)?;
        f.flush().map_err(map_fs_error)?;
        Ok(())
    }

    fn make_dir(&mut self, rel_path: &str) -> Result<(), FsError> {
        let full = full_vfs_path(&self.base, rel_path);
        match mind::fs::mkdir(&full) {
            Ok(()) | Err(mind::fs::Error::Exists) => Ok(()),
            Err(e) => Err(map_fs_error(e)),
        }
    }

    fn list_dir(&self, rel_path: &str) -> Result<Vec<DirItem>, FsError> {
        let full = full_vfs_path(&self.base, rel_path);
        let dir = mind::fs::Dir::open(&full).map_err(map_fs_error)?;
        let mut items = Vec::new();
        dir.list(|entry| {
            let name = entry.name_str();
            if name != "." && name != ".." {
                items.push(DirItem {
                    name: name.to_string(),
                    size: entry.size,
                    is_dir: entry.is_dir,
                });
            }
        })
        .map_err(map_fs_error)?;
        Ok(items)
    }

    fn run_command(&mut self, line: &str) -> Result<String, String> {
        if !self.allow_shell_rpc || mind::dev::cap_info(SLOT_SHELL).0 != CAP_KIND_ENDPOINT {
            return Err(
                "run_command unavailable: no lent shell.wit command client in SLOT_SHELL (start agent inside wm's shell window)"
                    .into(),
            );
        }
        let mut out = vec![0u8; SHELL_OUT_MAX];
        match shell::run(Endpoint(SLOT_SHELL), line, &mut out) {
            Ok(Ok(n)) => Ok(String::from_utf8_lossy(&out[..n]).into_owned()),
            Ok(Err(shell::Error::Declined)) => Err("Command declined by the user in the shell window.".into()),
            Ok(Err(shell::Error::Refused)) => Err("Command refused by shell.wit policy.".into()),
            Ok(Err(err)) => Err(format!("shell.wit run failed: {:?}", err)),
            Err(err) => Err(format!("shell.wit IPC failed: {:?}", err)),
        }
    }

    fn fetch_url(&mut self, url: &str) -> Result<String, String> {
        fetch_https_page(url, self.max_time_secs, self.allow_net_ask, self.quiet_net)
    }

    fn call_mcp_tool(
        &mut self,
        server: &McpServerConfig,
        raw_tool_name: &str,
        arguments: &JsonValue,
    ) -> Result<McpCallOutcome, String> {
        if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
            return Err("MCP call refused: no isolated parser service in SLOT_PARSE (MC-11.11)".into());
        }
        let clean_url = mcp::validate_mcp_url(&server.url)?;
        let parsed = Url::parse(&clean_url).map_err(|_| format!("{:?}: invalid MCP URL", clean_url))?;
        let deadline = now().saturating_add(self.max_time_secs as usize * 1000);
        let mut conn = connect_https_with_policy(
            &parsed,
            deadline,
            self.quiet_net,
            false,
            self.allow_net_ask,
            "an MCP tool call from agent to a configured MCP server",
        )
        .map_err(|Fail(_, msg)| msg)?;
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        let req_id = MCP_RPC_SEQ.fetch_add(1, Ordering::Relaxed);
        mcp::mcp_call_tool(
            conn.as_mut(),
            &parsed,
            raw_tool_name,
            arguments,
            req_id,
            true,
            TOOL_OUTPUT_BYTES_MAX,
            &mut http_parser,
            &mut json_parser,
        )
    }

    fn audit(&mut self, record: &str) {
        let _ = mind::log::write(mind::log::INFO, record);
    }
}

// --- Provider resolution, Models API, local nnd & TLS LLM invoker ---

struct ResolvedProfile {
    profile_name: String,
    kind: ProviderKind,
    url: String,
    model: String,
    version: String,
    key_name: Option<String>,
    max_tokens: u32,
    context_window: u64,
    in_cost_micros: Option<u64>,
    out_cost_micros: Option<u64>,
    mcp_servers: Vec<McpServerConfig>,
}

fn resolve_profile(opts: &RunOptions) -> Result<ResolvedProfile, Fail> {
    let direct_nnd = opts.format.as_deref().is_some_and(|f| ProviderKind::parse(f) == Some(ProviderKind::Nnd));
    let direct_remote = opts.format.is_some() && opts.url.is_some() && opts.model.is_some();
    let cfg = if mind::fs::own::given() { load_config()? } else { ConfigFile::default() };
    let profile = if cfg.profiles.is_empty() && (direct_remote || direct_nnd) {
        None
    } else {
        match cfg.get_profile(opts.provider.as_deref()) {
            Ok(p) => Some(p),
            Err(_) if direct_remote || direct_nnd => None,
            Err(why) => return Err(Fail(EXIT_CONFIG, why)),
        }
    };

    let fmt_str = opts
        .format
        .as_deref()
        .or_else(|| profile.map(|p| p.format.as_str()))
        .or(opts.provider.as_deref())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO PROVIDER FORMAT CONFIGURED (PASS --format)".into()))?;
    let kind = ProviderKind::parse(fmt_str).ok_or_else(|| {
        Fail(
            EXIT_CONFIG,
            format!("UNKNOWN PROVIDER FORMAT {:?} (EXPECTED anthropic, openai-chat, openai-responses, gemini, nnd)", fmt_str),
        )
    })?;

    match kind {
        ProviderKind::Nnd => drop_net_caps(),
        ProviderKind::Remote(_) => drop_nn_cap(),
    }

    let same_kind_profile = profile.filter(|p| ProviderKind::parse(&p.format) == Some(kind));

    let url = match kind {
        ProviderKind::Nnd => String::from("nnd"),
        ProviderKind::Remote(_) => {
            let u = opts
                .url
                .clone()
                .or_else(|| same_kind_profile.map(|p| p.url.clone()))
                .filter(|u| !u.is_empty() && u != "nnd")
                .ok_or_else(|| Fail(EXIT_CONFIG, "NO ENDPOINT URL CONFIGURED (PASS -u https://...)".into()))?;
            check_https_url(&u)?;
            u
        }
    };

    let model = opts
        .model
        .clone()
        .or_else(|| same_kind_profile.map(|p| p.model.clone()))
        .filter(|m| !m.trim().is_empty())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO MODEL CONFIGURED (CHOOSE A MODEL IN CONFIG OR WITH -m)".into()))?;

    let version = opts
        .version
        .clone()
        .or_else(|| same_kind_profile.map(|p| p.version.clone()).filter(|v| !v.is_empty()))
        .unwrap_or_else(|| kind.default_version().to_string());
    kind.check_version(&version).map_err(|e| Fail(EXIT_CONFIG, format!("{}", e)))?;

    let key_name = match kind {
        ProviderKind::Nnd => None,
        ProviderKind::Remote(_) => match &opts.key_name {
            Some(override_key) => override_key.clone(),
            None => same_kind_profile.and_then(|p| p.key_name.clone()),
        },
    };

    let max_tokens = opts.max_tokens.or_else(|| profile.map(|p| p.max_tokens)).unwrap_or(DEFAULT_MAX_TOKENS);
    let context_window = opts
        .context_window
        .or_else(|| profile.map(|p| p.context_window))
        .unwrap_or(DEFAULT_CONTEXT_WINDOW);

    Ok(ResolvedProfile {
        profile_name: profile.map(|p| p.name.clone()).or_else(|| opts.provider.clone()).unwrap_or_else(|| kind.as_str().to_string()),
        kind,
        url,
        model,
        version,
        key_name,
        max_tokens,
        context_window,
        in_cost_micros: profile.and_then(|p| p.input_cost_micros_per_mtok),
        out_cost_micros: profile.and_then(|p| p.output_cost_micros_per_mtok),
        mcp_servers: cfg.mcp_servers,
    })
}

fn format_model_info(info: &ModelInfo) -> String {
    let mut line = format!("model={}", info.id);
    if let Some(cw) = info.context_window {
        line.push_str(&format!(" context_window={}", cw));
    }
    if let Some(max_out) = info.max_output_tokens {
        line.push_str(&format!(" max_output_tokens={}", max_out));
    }
    if let Some(name) = &info.display_name {
        line.push_str(&format!(" name={:?}", name));
    }
    line
}

fn query_local_nnd() -> Result<(llm::NndServiceStatus, Vec<llm::NndLoadedModel>), Fail> {
    if mind::dev::cap_info(SLOT_NN).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(EXIT_CONFIG, "NO NND CLIENT IN SLOT_NN (START 'nnd' OR LAUNCH FROM THE SHELL)".into()));
    }
    let mut svc = NndService(Endpoint(SLOT_NN));
    llm::inspect_nnd(&mut svc).map_err(|why| Fail(EXIT_CONFIG, why))
}

fn models_cmd(mq: ModelsQuery) -> Result<(), Fail> {
    let direct_nnd = mq.format.as_deref().is_some_and(|f| ProviderKind::parse(f) == Some(ProviderKind::Nnd));
    let direct_remote = mq.format.is_some() && mq.url.is_some();
    let cfg = if mind::fs::own::given() { load_config()? } else { ConfigFile::default() };
    let profile = if cfg.profiles.is_empty() && (direct_remote || direct_nnd) {
        None
    } else {
        match cfg.get_profile(mq.provider.as_deref()) {
            Ok(p) => Some(p),
            Err(_) if direct_remote || direct_nnd => None,
            Err(why) => return Err(Fail(EXIT_CONFIG, why)),
        }
    };

    let fmt_str = mq
        .format
        .as_deref()
        .or_else(|| profile.map(|p| p.format.as_str()))
        .or(mq.provider.as_deref())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO PROVIDER FORMAT CONFIGURED (PASS --format)".into()))?;
    let kind = ProviderKind::parse(fmt_str).ok_or_else(|| {
        Fail(
            EXIT_CONFIG,
            format!("UNKNOWN PROVIDER FORMAT {:?} (EXPECTED anthropic, openai-chat, openai-responses, gemini, nnd)", fmt_str),
        )
    })?;

    let same_kind_profile = profile.filter(|p| ProviderKind::parse(&p.format) == Some(kind));

    let version = mq
        .version
        .clone()
        .or_else(|| same_kind_profile.map(|p| p.version.clone()).filter(|v| !v.is_empty()))
        .unwrap_or_else(|| kind.default_version().to_string());
    kind.check_version(&version).map_err(|e| Fail(EXIT_CONFIG, format!("{}", e)))?;

    match kind {
        ProviderKind::Nnd => {
            drop_net_caps();
            let (st, loaded) = query_local_nnd()?;
            mind::println!(
                "AGENT: NND version={} quota_mib={} used_bytes={} workers={}/{} loaded_models={} sessions={}",
                version,
                st.quota_bytes >> 20,
                st.used_bytes,
                st.workers_active,
                st.workers_max,
                st.loaded_models,
                st.active_sessions
            );
            let infos = llm::nnd_models_to_info(&loaded);
            if infos.is_empty() {
                mind::println!("(no nrl.model/0 packages currently loaded in nnd)");
            } else {
                for info in &infos {
                    mind::println!("{}", format_model_info(info));
                }
            }
            Ok(())
        }
        ProviderKind::Remote(wf) => {
            drop_nn_cap();
            if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
                return Err(Fail(
                    EXIT_SECURITY_REFUSED,
                    "NO PARSER SERVICE IN SLOT_PARSE: REFUSING TO PARSE EXTERNAL PROVIDER RESPONSES IN-PROCESS (MC-11.11)".into(),
                ));
            }
            let url_raw = mq
                .url
                .or_else(|| same_kind_profile.map(|p| p.url.clone()))
                .filter(|u| !u.is_empty() && u != "nnd")
                .ok_or_else(|| Fail(EXIT_CONFIG, "NO ENDPOINT URL CONFIGURED (PASS -u https://...)".into()))?;
            let url = check_https_url(&url_raw)?;
            let key_name = match mq.key_name {
                Some(override_key) => override_key,
                None => same_kind_profile.and_then(|p| p.key_name.clone()),
            };
            let secret = match key_name.as_deref() {
                Some(name) => Some(read_secret_key(name)?),
                None => None,
            };
            let deadline = now().saturating_add(mq.max_time_secs as usize * 1000);
            let mut conn = connect_https(&url, deadline, false, false)?;
            let mut http_parser = mind::parse::Service(PARSE);
            let mut json_parser = ParseService(PARSE);

            if let Some(model_id) = mq.model_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let info = llm::get_model(
                    conn.as_mut(),
                    &url,
                    wf,
                    &version,
                    secret.as_ref(),
                    model_id,
                    &mut http_parser,
                    &mut json_parser,
                    None,
                )
                .map_err(|e| map_llm_fail(e, deadline))?;
                mind::println!("{}", format_model_info(&info));
            } else {
                let list = llm::list_models(
                    conn.as_mut(),
                    &url,
                    wf,
                    &version,
                    secret.as_ref(),
                    &mut http_parser,
                    &mut json_parser,
                    None,
                )
                .map_err(|e| map_llm_fail(e, deadline))?;
                if list.is_empty() {
                    mind::println!("AGENT: NO MODELS RETURNED");
                } else {
                    for info in &list {
                        mind::println!("{}", format_model_info(info));
                    }
                }
            }
            Ok(())
        }
    }
}

fn map_llm_fail(err: llm::Error, deadline: usize) -> Fail {
    let code = match &err {
        llm::Error::Http(_) if now() >= deadline => EXIT_TIMEOUT,
        llm::Error::Api(_) => EXIT_API_ERROR,
        llm::Error::UnsupportedApiVersion { .. }
        | llm::Error::UnsupportedBackendVersion { .. }
        | llm::Error::MissingKey
        | llm::Error::MissingModel
        | llm::Error::InvalidKey(_)
        | llm::Error::InvalidRequest(_) => EXIT_CONFIG,
        _ => EXIT_STREAM_ERROR,
    };
    Fail(code, format!("{}", err))
}

struct TlsLlmInvoker {
    format: WireFormat,
    url_raw: String,
    version: String,
    secret: Option<SecretKey>,
    max_time_secs: u32,
    retries: u32,
    quiet: bool,
    poll_esc_cancel: bool,
    allow_net_ask: bool,
    conn: Option<Box<Connection<TlsLink>>>,
}

impl TlsLlmInvoker {
    fn ensure_conn<'a>(&mut self, url: &Url<'a>, deadline: usize) -> Result<(), LoopError> {
        if self.conn.as_ref().is_none_or(|c| !c.open()) {
            self.conn = Some(
                connect_https_with_policy(
                    url,
                    deadline,
                    self.quiet,
                    self.poll_esc_cancel,
                    self.allow_net_ask,
                    "a request from agent to the configured LLM provider",
                )
                .map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?,
            );
        }
        Ok(())
    }

    fn list_models_lines(&mut self) -> Result<Vec<String>, String> {
        let deadline = now().saturating_add(self.max_time_secs as usize * 1000);
        let url_raw = self.url_raw.clone();
        let url = check_https_url(&url_raw).map_err(|Fail(_, m)| m)?;
        self.ensure_conn(&url, deadline).map_err(|e| match e {
            LoopError::ApiCode(_, m) => m,
            _ => String::from("connection cancelled"),
        })?;
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        let res = llm::list_models(
            self.conn.as_deref_mut().unwrap(),
            &url,
            self.format,
            &self.version,
            self.secret.as_ref(),
            &mut http_parser,
            &mut json_parser,
            None,
        );
        if self.conn.as_ref().is_some_and(|c| !c.open()) {
            self.conn = None;
        }
        match res {
            Ok(list) if list.is_empty() => Ok(vec![String::from("No models returned by provider.")]),
            Ok(list) => Ok(list.iter().map(format_model_info).collect()),
            Err(e) => {
                self.conn = None;
                Err(format!("{}", e))
            }
        }
    }
}

impl LlmInvoker for TlsLlmInvoker {
    fn discover_context_window(&mut self, model: &str) -> Result<Option<u64>, LoopError> {
        let trimmed = model.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let deadline = now().saturating_add(self.max_time_secs as usize * 1000);
        let url_raw = self.url_raw.clone();
        let url = check_https_url(&url_raw).map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?;
        self.ensure_conn(&url, deadline)?;
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        let res = llm::get_model(
            self.conn.as_deref_mut().unwrap(),
            &url,
            self.format,
            &self.version,
            self.secret.as_ref(),
            trimmed,
            &mut http_parser,
            &mut json_parser,
            None,
        );
        if self.conn.as_ref().is_some_and(|c| !c.open()) {
            self.conn = None;
        }
        match res {
            Ok(info) => Ok(info.context_window),
            Err(llm::Error::Api(api)) if matches!(api.status, 401 | 403) => {
                self.conn = None;
                Err(LoopError::ApiCode(EXIT_API_ERROR, format!("{}", llm::Error::Api(api))))
            }
            // OpenAI-compatible servers that do not expose `GET /v1/models/{id}` fall back cleanly to default window.
            Err(_) => Ok(None),
        }
    }

    fn count_tokens(&mut self, request: &Request) -> Result<TokenCount, LoopError> {
        if !matches!(self.format, WireFormat::AnthropicMessages | WireFormat::Gemini) {
            return Ok(llm::estimate_request_tokens(request));
        }
        let deadline = now().saturating_add(self.max_time_secs as usize * 1000);
        let url_raw = self.url_raw.clone();
        let url = check_https_url(&url_raw).map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?;
        self.ensure_conn(&url, deadline)?;
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        let res = llm::count_tokens(
            self.conn.as_deref_mut().unwrap(),
            &url,
            self.format,
            &self.version,
            self.secret.as_ref(),
            request,
            &mut http_parser,
            &mut json_parser,
            None,
        );
        if self.conn.as_ref().is_some_and(|c| !c.open()) {
            self.conn = None;
        }
        match res {
            Ok(tc) => Ok(tc),
            Err(_) => Ok(llm::estimate_request_tokens(request)),
        }
    }

    fn invoke(
        &mut self,
        request: &Request,
        on_event: &mut dyn FnMut(&StreamEvent) -> bool,
    ) -> Result<TurnResponse, LoopError> {
        STREAM_CANCELLED.store(false, Ordering::Relaxed);
        let deadline = now().saturating_add(self.max_time_secs as usize * 1000);
        let url_raw = self.url_raw.clone();
        let url = check_https_url(&url_raw).map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?;
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        let mut attempt = 0u32;

        loop {
            if !STREAM_STOP_SEEN.load(Ordering::Relaxed) && STREAM_CANCELLED.load(Ordering::Relaxed) {
                self.conn = None;
                return Err(LoopError::Cancelled);
            }
            if now() >= deadline {
                self.conn = None;
                return Err(LoopError::ApiCode(EXIT_TIMEOUT, "THE TIME IS UP (--max-time)".into()));
            }
            STREAM_STOP_SEEN.store(false, Ordering::Relaxed);
            self.ensure_conn(&url, deadline)?;
            let mut streamed_any = false;
            let result = llm::stream_turn(
                self.conn.as_deref_mut().unwrap(),
                &url,
                self.format,
                &self.version,
                self.secret.as_ref(),
                request,
                &mut http_parser,
                &mut json_parser,
                None,
                &mut |ev| {
                    if matches!(ev, StreamEvent::MessageStop { .. }) {
                        STREAM_STOP_SEEN.store(true, Ordering::Relaxed);
                    }
                    if matches!(
                        ev,
                        StreamEvent::TextDelta(_)
                            | StreamEvent::ThinkingDelta(_)
                            | StreamEvent::ToolUseStart { .. }
                            | StreamEvent::ToolInputDelta { .. }
                    ) {
                        streamed_any = true;
                    }
                    if !on_event(&ev) && !STREAM_STOP_SEEN.load(Ordering::Relaxed) {
                        STREAM_CANCELLED.store(true, Ordering::Relaxed);
                    }
                },
            );

            if let Ok(turn) = result {
                return Ok(turn);
            }

            if !STREAM_STOP_SEEN.load(Ordering::Relaxed) && STREAM_CANCELLED.load(Ordering::Relaxed) {
                self.conn = None;
                return Err(LoopError::Cancelled);
            }

            match result {
                Ok(turn) => return Ok(turn),
                Err(llm::Error::Api(api)) if !streamed_any && api.class.is_retryable() && attempt < self.retries => {
                    let backoff_secs = api.retry_after_secs.unwrap_or(1u64 << attempt.min(4)).max(1);
                    let wait_ms = (backoff_secs.saturating_mul(1000) as usize).min(deadline.saturating_sub(now()));
                    if wait_ms == 0 || now() + wait_ms >= deadline {
                        return Err(LoopError::ApiCode(EXIT_API_ERROR, format!("{}", llm::Error::Api(api))));
                    }
                    {
                        mind::time::sleep(wait_ms);
                    }
                    attempt += 1;
                }
                Err(err) => {
                    self.conn = None;
                    let code = match &err {
                        llm::Error::Http(_) if now() >= deadline => EXIT_TIMEOUT,
                        llm::Error::Api(_) => EXIT_API_ERROR,
                        llm::Error::UnsupportedApiVersion { .. }
                        | llm::Error::UnsupportedBackendVersion { .. }
                        | llm::Error::MissingKey
                        | llm::Error::MissingModel
                        | llm::Error::InvalidKey(_)
                        | llm::Error::InvalidRequest(_) => EXIT_CONFIG,
                        _ => EXIT_STREAM_ERROR,
                    };
                    return Err(LoopError::ApiCode(code, format!("{}", err)));
                }
            }
        }
    }
}

enum ProviderInvoker {
    Remote(TlsLlmInvoker),
    Nnd { model: String, version: String },
}

impl ProviderInvoker {
    fn list_models_lines(&mut self) -> Result<Vec<String>, String> {
        match self {
            ProviderInvoker::Remote(remote) => remote.list_models_lines(),
            ProviderInvoker::Nnd { version, .. } => {
                let (st, loaded) = query_local_nnd().map_err(|Fail(_, m)| m)?;
                let mut lines = vec![format!(
                    "NND version={} quota_mib={} used_bytes={} workers={}/{} loaded_models={} sessions={}",
                    version,
                    st.quota_bytes >> 20,
                    st.used_bytes,
                    st.workers_active,
                    st.workers_max,
                    st.loaded_models,
                    st.active_sessions
                )];
                let infos = llm::nnd_models_to_info(&loaded);
                if infos.is_empty() {
                    lines.push(String::from("(no nrl.model/0 packages currently loaded in nnd)"));
                } else {
                    for info in &infos {
                        lines.push(format_model_info(info));
                    }
                }
                Ok(lines)
            }
        }
    }
}

impl LlmInvoker for ProviderInvoker {
    fn discover_context_window(&mut self, model: &str) -> Result<Option<u64>, LoopError> {
        match self {
            ProviderInvoker::Remote(remote) => remote.discover_context_window(model),
            ProviderInvoker::Nnd { .. } => Ok(None),
        }
    }

    fn count_tokens(&mut self, request: &Request) -> Result<TokenCount, LoopError> {
        match self {
            ProviderInvoker::Remote(remote) => remote.count_tokens(request),
            ProviderInvoker::Nnd { model, .. } => {
                let (st, loaded) = query_local_nnd().map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?;
                Err(LoopError::ApiCode(EXIT_CONFIG, llm::honest_generative_refusal(&st, &loaded, model)))
            }
        }
    }

    fn invoke(
        &mut self,
        request: &Request,
        on_event: &mut dyn FnMut(&StreamEvent) -> bool,
    ) -> Result<TurnResponse, LoopError> {
        match self {
            ProviderInvoker::Remote(remote) => remote.invoke(request, on_event),
            ProviderInvoker::Nnd { model, .. } => {
                let (st, loaded) = query_local_nnd().map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?;
                Err(LoopError::ApiCode(EXIT_CONFIG, llm::honest_generative_refusal(&st, &loaded, model)))
            }
        }
    }
}

// --- Interactive TUI observer ---

struct TuiObserver<'a> {
    term: &'a mut tui::Terminal,
    app: &'a mut TuiApp,
}

impl TuiObserver<'_> {
    fn redraw(&mut self, session: &Session, mode: PermissionMode, approval: Option<&ApprovalProposal>, question: Option<&str>) {
        let cursor = {
            let mut grid = self.term.grid();
            self.app.draw(&mut grid, session, mode, approval, question)
        };
        self.term.set_cursor(cursor);
        self.term.present();
    }
}

impl TurnObserver for TuiObserver<'_> {
    fn on_notice(&mut self, session: &Session, mode: PermissionMode, text: &str) {
        let kind = if text.contains("ERROR") { EntryKind::Error } else { EntryKind::Tool };
        self.app.push_entry(kind, text);
        self.app.status_note = text.to_string();
        self.redraw(session, mode, None, None);
    }

    fn on_stream_event(&mut self, session: &Session, mode: PermissionMode, ev: &StreamEvent) -> bool {
        if matches!(ev, StreamEvent::MessageStop { .. }) {
            return true;
        }
        while let Some(k) = mind::input::read_key() {
            if k.is_escape() {
                return false;
            }
        }
        match ev {
            StreamEvent::TextDelta(piece) => {
                self.app.append_assistant_delta(piece);
                self.redraw(session, mode, None, None);
            }
            StreamEvent::ThinkingDelta(piece) => {
                self.app.append_thinking_delta(piece);
                self.redraw(session, mode, None, None);
            }
            StreamEvent::ToolUseStart { name, .. } => {
                self.app.status_note = format!("Preparing tool call: {}…", name);
                self.redraw(session, mode, None, None);
            }
            _ => {}
        }
        true
    }

    fn approve(&mut self, session: &Session, mode: PermissionMode, proposal: &ApprovalProposal) -> ApprovalDecision {
        self.app.finish_streaming();
        self.app.approval_scroll = 0;
        loop {
            self.redraw(session, mode, Some(proposal), None);
            let Some(key) = mind::input::wait_key_or_modifiers(mind::input::modifiers()) else { continue; };
            let rows = TuiApp::approval_diff_rows(self.term.rows());
            if let Some(decision) = self.app.handle_approval_key(key, proposal.diff.len(), rows) {
                return decision;
            }
        }
    }

    fn ask_user(&mut self, session: &Session, mode: PermissionMode, question: &str) -> Result<String, &'static str> {
        self.app.finish_streaming();
        self.app.ask_input.clear();
        loop {
            self.redraw(session, mode, None, Some(question));
            let Some(key) = mind::input::wait_key_or_modifiers(mind::input::modifiers()) else { continue; };
            match self.app.handle_ask_user_key(key) {
                Ok(Some(answer)) => return Ok(answer),
                Ok(None) => {}
                Err(()) => return Err("User declined ask_user question"),
            }
        }
    }
}

// --- Headless and interactive execution ---

fn format_headless_json(session: &Session, outcome: Option<&LoopOutcome>, status: &str, error: Option<&str>) -> String {
    let mut w = JsonWriter::new();
    w.begin_object();
    w.field_str("status", status);
    w.field_str("session_id", &session.id);
    w.field_str("project_dir", &session.project_dir);
    w.field_str("model", &session.model);
    if let Some(out) = outcome {
        w.field_str("stop_reason", out.stop_reason.as_str());
        w.field_uint("turns_used", out.turns_used as u64);
        w.field_uint("tool_calls", out.tool_calls_executed as u64);
        w.field_str("response", &out.final_text);
    }
    if let Some(err) = error {
        w.field_str("error", err);
    }
    w.key("usage")
        .begin_object()
        .field_uint("input_tokens", session.total_input_tokens)
        .field_uint("output_tokens", session.total_output_tokens)
        .field_uint("cached_tokens", session.total_cached_tokens)
        .end_object();
    w.end_object();
    w.finish()
}

#[inline(never)]
fn init_session_and_persistence(
    opts: &RunOptions,
    resolved: &ResolvedProfile,
    ws: &dyn Workspace,
) -> Result<(Box<Session>, ActivePersistence, Vec<String>), Fail> {
    let mut startup_notices: Vec<String> = Vec::new();
    let (session, persistence) = match opts.resume.as_deref() {
        Some(wanted) => {
            let target_id = resolve_resume_target_id(wanted)?;
            if has_blockstore() {
                let held = current_held_needs(opts.line_mode);
                let mut parser = ParseService(PARSE);
                match ckpt::restore_and_claim(&mut BlockstoreClient, &target_id, held, Some(ws), &mut parser) {
                    Ok(restored) => {
                        startup_notices.extend(restored.unmet_notices.iter().cloned());
                        startup_notices.extend(restored.reconciliation_notices.iter().cloned());
                        let ckpt_p = CheckpointPersistence::from_restored(BlockstoreClient, &target_id, &restored)
                            .map_err(|(c, m)| Fail(c, m))?;
                        write_latest_pointer(&target_id);
                        let mut s = Box::new(restored.session);
                        s.project_dir = opts.project_dir.clone();
                        s.profile_name = resolved.profile_name.clone();
                        s.model = resolved.model.clone();
                        (s, ActivePersistence::Checkpoint(Box::new(ckpt_p)))
                    }
                    Err((code, msg)) if code != EXIT_FENCED && msg.contains("NOT FOUND IN BLOCKSTORE") => {
                        let mut s = Box::new(load_session_own(&target_id)?);
                        startup_notices.extend(s.reconcile_interrupted_effects(Some(ws), false));
                        s.project_dir = opts.project_dir.clone();
                        s.profile_name = resolved.profile_name.clone();
                        s.model = resolved.model.clone();
                        let mut ckpt_p = Box::new(
                            CheckpointPersistence::create_fresh(BlockstoreClient, &target_id)
                                .map_err(|(c, m)| Fail(c, m))?,
                        );
                        ckpt_p.commit_state(&s).map_err(|e| match e {
                            LoopError::ApiCode(c, m) => Fail(c, m),
                            _ => Fail(EXIT_CONFIG, "checkpoint claim failed".into()),
                        })?;
                        write_latest_pointer(&target_id);
                        (s, ActivePersistence::Checkpoint(ckpt_p))
                    }
                    Err((code, msg)) => return Err(Fail(code, msg)),
                }
            } else {
                let mut s = Box::new(load_session_own(&target_id)?);
                startup_notices.extend(s.reconcile_interrupted_effects(Some(ws), false));
                s.project_dir = opts.project_dir.clone();
                s.profile_name = resolved.profile_name.clone();
                s.model = resolved.model.clone();
                let _ = save_session_own(&s);
                (s, ActivePersistence::OwnFallback { next_id: 0 })
            }
        }
        None => {
            let existing_ids: Vec<String> = list_all_session_entries().into_iter().map(|(id, _)| id).collect();
            if has_blockstore() {
                let (new_id, ckpt_p) =
                    CheckpointPersistence::create_fresh_random(BlockstoreClient, &existing_ids, next_session_seed)
                        .map_err(|(c, m)| Fail(c, m))?;
                let s = Box::new(Session::new(
                    new_id,
                    opts.project_dir.clone(),
                    resolved.profile_name.clone(),
                    resolved.model.clone(),
                ));
                (s, ActivePersistence::Checkpoint(Box::new(ckpt_p)))
            } else {
                let new_id = next_own_random_session_id(&existing_ids);
                let s = Box::new(Session::new(
                    new_id,
                    opts.project_dir.clone(),
                    resolved.profile_name.clone(),
                    resolved.model.clone(),
                ));
                (s, ActivePersistence::OwnFallback { next_id: 0 })
            }
        }
    };
    Ok((session, persistence, startup_notices))
}

#[inline(never)]
fn discover_startup_mcp_tools(
    opts: &RunOptions,
    resolved: &ResolvedProfile,
    is_headless: bool,
    startup_notices: &mut Vec<String>,
) -> Vec<McpDiscoveredTool> {
    let mut mcp_tools: Vec<McpDiscoveredTool> = Vec::new();
    if matches!(resolved.kind, ProviderKind::Remote(_)) && !resolved.mcp_servers.is_empty() {
        let deadline = now().saturating_add(opts.max_time_secs as usize * 1000);
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        for srv in &resolved.mcp_servers {
            let res = Url::parse(&srv.url)
                .map_err(|_| format!("invalid URL {:?}", srv.url))
                .and_then(|parsed| {
                    let mut conn = connect_https_with_policy(
                        &parsed,
                        deadline,
                        opts.json_output || !is_headless,
                        false,
                        !opts.no_net_ask,
                        "an MCP server configured in agent.conf",
                    )
                    .map_err(|Fail(_, m)| m)?;
                    mcp::mcp_discover_tools(conn.as_mut(), &parsed, srv, &mut http_parser, &mut json_parser)
                });
            match res {
                Ok(found) => mcp_tools.extend(found),
                Err(why) => startup_notices.push(format!("[mcp:{} ERROR] {}", srv.name, why)),
            }
        }
    }
    mcp_tools
}

fn run_agent(info: &'static BootInfo, opts: RunOptions, raw_args: &str) -> Result<(), Fail> {
    if opts.line_mode && opts.prompt.is_none() {
        drop_unused_vfs_caps();
        drop_nn_cap();
        return Err(Fail(
            EXIT_USAGE,
            "--line RUNS WITHOUT A TUI SCREEN: PASS -p \"<task>\" OR A SUBCOMMAND (key, config, sessions, models), OR OMIT --line".into(),
        ));
    }

    narrow_project_vfs_scope(&opts, raw_args)?;
    let resolved = Box::new(resolve_profile(&opts)?);
    if matches!(resolved.kind, ProviderKind::Remote(_)) && mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_SECURITY_REFUSED,
            "NO PARSER SERVICE IN SLOT_PARSE: REFUSING TO PARSE EXTERNAL PROVIDER RESPONSES IN-PROCESS (MC-11.11)".into(),
        ));
    }
    let secret = match resolved.key_name.as_deref() {
        Some(name) => Some(read_secret_key(name)?),
        None => None,
    };

    let is_headless = opts.prompt.is_some();
    // With `--line`, SLOT_SHELL holds the secret-line badge rather than `shell.wit` `run`.
    let mut ws = ScopedVfsWorkspace {
        base: opts.project_dir.clone(),
        allow_shell_rpc: !opts.line_mode,
        max_time_secs: opts.max_time_secs,
        allow_net_ask: !opts.no_net_ask,
        quiet_net: opts.json_output || !is_headless,
    };

    let (mut session, mut persistence, mut startup_notices) =
        init_session_and_persistence(&opts, &resolved, &ws)?;
    session.load_project_instructions(&ws);

    let mcp_tools = discover_startup_mcp_tools(&opts, &resolved, is_headless, &mut startup_notices);

    let tools = tool_definitions_with_mcp(&mcp_tools);
    let mut policy = PermissionPolicy::new(opts.mode, is_headless, opts.allowed_tools.clone());
    let mut invoker = match resolved.kind {
        ProviderKind::Remote(wf) => ProviderInvoker::Remote(TlsLlmInvoker {
            format: wf,
            url_raw: resolved.url.clone(),
            version: resolved.version.clone(),
            secret,
            max_time_secs: opts.max_time_secs,
            retries: opts.retries,
            quiet: opts.json_output || !is_headless,
            poll_esc_cancel: !is_headless,
            allow_net_ask: !opts.no_net_ask,
            conn: None,
        }),
        ProviderKind::Nnd => ProviderInvoker::Nnd {
            model: resolved.model.clone(),
            version: resolved.version.clone(),
        },
    };

    if let Some(prompt_text) = opts.prompt.as_deref() {
        let mut headless_approver = HeadlessApprover;
        let mut obs = ApproverObserver::new(&mut headless_approver);
        obs.notices.extend(startup_notices);
        let res = session::run_turn_loop_persistent(
            &mut session,
            prompt_text,
            &tools,
            &mcp_tools,
            resolved.max_tokens,
            resolved.context_window,
            opts.max_turns,
            &mut ws,
            &mut policy,
            &mut invoker,
            &mut obs,
            &mut persistence,
        );
        match res {
            Ok(outcome) => {
                if opts.json_output {
                    mind::println!("{}", format_headless_json(&session, Some(&outcome), "ok", None));
                } else {
                    for n in &obs.notices {
                        mind::println!("{}", n);
                    }
                    if !outcome.final_text.is_empty() {
                        mind::println!("{}", outcome.final_text);
                    }
                    let mut summary = format!(
                        "AGENT: session={} model={} mode={} stop={} turns={} tools={} in={} out={} cache={}",
                        session.id,
                        session.model,
                        policy.mode().as_str(),
                        outcome.stop_reason.as_str(),
                        outcome.turns_used,
                        outcome.tool_calls_executed,
                        session.total_input_tokens,
                        session.total_output_tokens,
                        session.total_cached_tokens
                    );
                    if let Some(cost) = format_cost_usd(
                        session.total_input_tokens,
                        session.total_output_tokens,
                        resolved.in_cost_micros,
                        resolved.out_cost_micros,
                    ) {
                        summary.push_str(&format!(" cost={}", cost));
                    }
                    mind::println!("{}", summary);
                }
                if outcome.stop_reason == StopReason::Refusal {
                    return Err(Fail(EXIT_MODEL_REFUSAL, "THE MODEL REFUSED THE REQUEST".into()));
                }
                return Ok(());
            }
            Err(err) => {
                let (code, msg) = match err {
                    LoopError::MaxTurnsReached => (EXIT_MAX_TURNS, format!("MAX TURNS ({}) REACHED", opts.max_turns)),
                    LoopError::Cancelled => (EXIT_STREAM_ERROR, "CANCELLED".into()),
                    LoopError::ApiCode(c, m) => (c, m),
                };
                if opts.json_output {
                    mind::println!("{}", format_headless_json(&session, None, "error", Some(&msg)));
                    mind::process::exit_with(code as u32);
                }
                return Err(Fail(code, msg));
            }
        }
    }

    // Full-screen or `wm` window interactive TUI mode.
    let title = if opts.project_dir.is_empty() {
        String::from("MIND Agent")
    } else {
        format!("MIND Agent — {}", opts.project_dir)
    };
    let Some(term_raw) = tui::Terminal::open(info, &title) else {
        return Err(Fail(EXIT_CONFIG, "NO SCREEN OR WINDOW AVAILABLE FOR TUI (USE --line -p FOR HEADLESS CONSOLE)".into()));
    };
    let mut term = Box::new(term_raw);
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        mind::println!("AGENT: NO WINDOW MANAGER SHOWS ITS WINDOW (START wm OR RUN ON A CONSOLE)");
        mind::sys::call(SYSCALL_EXIT, 1, 0);
        unreachable!();
    }

    let mut app = Box::new(TuiApp::new());
    app.in_cost_micros = resolved.in_cost_micros;
    app.out_cost_micros = resolved.out_cost_micros;
    app.populate_from_session(&session);
    if session.project_instructions.is_some() {
        app.push_entry(EntryKind::System, "Loaded project instructions from project root.");
    }
    if !mcp_tools.is_empty() {
        app.push_entry(EntryKind::System, &format!("Discovered {} MCP tool(s).", mcp_tools.len()));
    }
    for notice in &startup_notices {
        let kind = if notice.contains("ERROR") { EntryKind::Error } else { EntryKind::System };
        app.push_entry(kind, notice);
    }

    loop {
        {
            let cursor = {
                let mut grid = term.grid();
                app.draw(&mut grid, &session, policy.mode(), None, None)
            };
            term.set_cursor(cursor);
            term.present();
        }
        let Some(key) = mind::input::wait_key_or_modifiers(mind::input::modifiers()) else { continue; };
        match app.handle_idle_key(key, policy.mode()) {
            UiAction::None => {}
            UiAction::Redraw => {}
            UiAction::Quit => {
                if !session.messages.is_empty() {
                    let _ = persistence.save_turn(&session);
                }
                return Ok(());
            }
            UiAction::SetMode(next_mode) => {
                policy.set_mode_by_user(next_mode);
                ws.audit(&format!("[AGENT] AUDIT mode -> {} (USER, MC-10.3)", next_mode.as_str()));
                app.status_note = format!("Permission mode set to {}", next_mode.label());
            }
            UiAction::Clear => {
                session.messages.clear();
                session.tasks.clear();
                app.entries.clear();
                app.push_entry(EntryKind::System, "Cleared conversation and task list.");
            }
            UiAction::Compact => {
                if let Some(msg) = session.maybe_compact(0) {
                    app.push_entry(EntryKind::System, &msg);
                    if let Err(LoopError::ApiCode(_, err)) = persistence.save_turn(&session) {
                        app.push_entry(EntryKind::Error, &err);
                    }
                } else {
                    app.push_entry(EntryKind::System, "Too few turns to compact.");
                }
            }
            UiAction::ListModels => {
                app.status_note = String::from("Querying models…");
                match invoker.list_models_lines() {
                    Ok(lines) => {
                        app.push_entry(EntryKind::System, &lines.join("\n"));
                        app.status_note = format!("Listed {} model line(s).", lines.len());
                    }
                    Err(err) => {
                        app.push_entry(EntryKind::Error, &err);
                        app.status_note = String::from("Model listing failed.");
                    }
                }
            }
            UiAction::CountTokens => {
                let req = session.build_request(&tools, resolved.max_tokens);
                if req.messages.is_empty() {
                    let est = llm::estimate_request_tokens(&req);
                    let msg = format!("System+tools prefix: input_tokens={}", est.describe());
                    app.push_entry(EntryKind::System, &msg);
                    app.status_note = msg;
                } else {
                    match invoker.count_tokens(&req) {
                        Ok(tc) => {
                            let msg = format!("Preflight token count: input_tokens={}", tc.describe());
                            app.push_entry(EntryKind::System, &msg);
                            app.status_note = msg;
                        }
                        Err(LoopError::ApiCode(_, err)) => {
                            app.push_entry(EntryKind::Error, &err);
                            app.status_note = String::from("Token count failed.");
                        }
                        Err(_) => {
                            app.status_note = String::from("Token count cancelled.");
                        }
                    }
                }
            }
            UiAction::SubmitPrompt(user_prompt) => {
                app.busy = true;
                app.status_note = String::from("Calling model…");
                let res = {
                    let mut obs = TuiObserver { term: &mut term, app: &mut app };
                    obs.redraw(&session, policy.mode(), None, None);
                    session::run_turn_loop_persistent(
                        &mut session,
                        &user_prompt,
                        &tools,
                        &mcp_tools,
                        resolved.max_tokens,
                        resolved.context_window,
                        opts.max_turns,
                        &mut ws,
                        &mut policy,
                        &mut invoker,
                        &mut obs,
                        &mut persistence,
                    )
                };
                app.busy = false;
                app.finish_streaming();
                match res {
                    Ok(outcome) => {
                        app.status_note = format!(
                            "Done ({}, {} turns, {} tools) — session {} saved",
                            outcome.stop_reason.as_str(),
                            outcome.turns_used,
                            outcome.tool_calls_executed,
                            session.id
                        );
                    }
                    Err(LoopError::Cancelled) => {
                        let _ = persistence.save_turn(&session);
                        app.push_entry(EntryKind::System, "[Turn cancelled by Esc]");
                        app.status_note = String::from("Turn cancelled.");
                    }
                    Err(LoopError::MaxTurnsReached) => {
                        app.push_entry(EntryKind::Error, &format!("Stopped after {} turns (--max-turns).", opts.max_turns));
                        app.status_note = String::from("Max turns reached.");
                    }
                    Err(LoopError::ApiCode(code, m)) if code == EXIT_FENCED => {
                        return Err(Fail(code, m));
                    }
                    Err(LoopError::ApiCode(_, m)) => {
                        app.push_entry(EntryKind::Error, &m);
                        app.status_note = String::from("Provider call failed.");
                    }
                }
            }
        }
    }
}

fn dispatch(info: &'static BootInfo, cmd: Command, raw_args: &str) -> Result<(), Fail> {
    match cmd {
        Command::KeySet { name } => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            key_set(&name)
        }
        Command::KeyList => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            key_list()
        }
        Command::KeyDelete { name } => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            key_delete(&name)
        }
        Command::ConfigSet(cs) => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            config_set(cs)
        }
        Command::ConfigDefault { name } => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            config_default(&name)
        }
        Command::ConfigRemove { name } => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            config_remove(&name)
        }
        Command::ConfigShow => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            config_show()
        }
        Command::McpAdd(srv) => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            mcp_add(srv)
        }
        Command::McpRemove { name } => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            mcp_remove(&name)
        }
        Command::McpList => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            mcp_list()
        }
        Command::SessionsList => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            sessions_list()
        }
        Command::Models(mq) => {
            drop_unused_vfs_caps();
            models_cmd(mq)
        }
        Command::MoveSession { session_id, car_path } => {
            drop_nn_cap();
            drop_net_caps();
            move_session_cmd(&session_id, &car_path, raw_args)
        }
        Command::ImportSession { car_path } => {
            drop_nn_cap();
            drop_net_caps();
            import_session_cmd(&car_path, raw_args)
        }
        Command::SettleSession { session_id, settle_done } => {
            drop_unused_vfs_caps();
            drop_nn_cap();
            drop_net_caps();
            settle_session_cmd(&session_id, settle_done)
        }
        Command::Run(opts) => run_agent(info, opts, raw_args),
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    // Keep stdout local so only explicit `[AGENT] AUDIT ...` records enter `logd` (MC-10.3).
    mind::log::keep_output_local();
    mind::about!(
        "agent — terminal and headless coding and operating agent (260-AGT-0003..0006).\n\
         Usage:\n\
           agent --line key set <name>               store an API key in keystore (typed with no echo, or piped on stdin)\n\
           agent --line key list | delete <name>     list secret names (never values) or delete one\n\
           agent --line config set <profile> --format <anthropic|openai-chat|openai-responses|gemini|nnd> \\\n\
               [--url <https://...>] --model <model> [--key <name|none>] [--version <ver>] [--context-window <n>] [--default]\n\
           agent --line config show | default <profile> | remove <profile>\n\
           agent --line mcp add <name> <https://...> <read-only|mutating> \"<stated_authority>\" | remove <name> | list\n\
           agent --line models [<model-id>] [-p <profile>] [-f <format>] [-u <https://...>] [-k <key|none>]\n\
           agent --line sessions                     list sessions in SLOT_BLOCKSTORE / system/own/agent/sessions/\n\
           agent <car-path> --line --move <id>       release session in this store (MC-6.12) and export CAR v1 archive\n\
           agent <car-path> --line --import          import CAR v1 session archive into this store\n\
           agent [<dir>] --line --settle <id> <done|failed>  explicitly settle remaining Pending checkpoint effects (MC-6.10)\n\
           agent [<dir>] [--mode ask|allow|plan] [--resume [<id>]] [--no-ask]\n\
           agent [<dir>] [--line] -p \"<task>\" [--json] [--mode ask|allow|plan] [--allow <tool,...>] [--resume [<id>]] [--no-ask]\n\
         VFS access is narrowed in-process to <dir> (`ram:` when omitted); state-changing tools are journaled as format-4\n\
         checkpoints before & after execution (MC-6.10, Appendix B.4) and audited to logd (MC-10.3)."
    );

    let raw_args = mind::process::args_str();
    let code = match split_words(raw_args) {
        Err(why) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            drop_unused_vfs_caps();
            drop_nn_cap();
            mind::println!("AGENT: {} (help agent)", why);
            EXIT_USAGE
        }
        Ok(words) => match parse_command(&words) {
            Err((code, why)) => {
                let _ = mind::ipc::drop_cap(SLOT_WINDOW);
                drop_unused_vfs_caps();
                drop_nn_cap();
                mind::println!("AGENT: {}", why);
                code
            }
            Ok(cmd) => {
                let uses_window = matches!(&cmd, Command::Run(opts) if opts.prompt.is_none() && !opts.line_mode);
                if !uses_window {
                    let _ = mind::ipc::drop_cap(SLOT_WINDOW);
                }
                match dispatch(info, cmd, raw_args) {
                    Ok(()) => EXIT_OK,
                    Err(Fail(code, why)) => {
                        mind::println!("AGENT: {}", why);
                        code
                    }
                }
            }
        },
    };
    mind::process::exit_with(code as u32)
}
