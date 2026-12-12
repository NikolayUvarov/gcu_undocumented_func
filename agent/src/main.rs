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

pub use mind::{keys, llm, mask, pattern, tui};

mod args;
mod diff;
mod session;
mod tools;
mod tui_app;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use args::{
    format_cost_usd, full_vfs_path, parse_command, shell_scoped_base, split_words, Command,
    ConfigFile, ConfigSet, PermissionMode, RunOptions, DEFAULT_CONTEXT_WINDOW, DEFAULT_MAX_TOKENS,
    EXIT_API_ERROR, EXIT_CERTIFICATE, EXIT_CONFIG, EXIT_MAX_TURNS, EXIT_MODEL_REFUSAL,
    EXIT_NO_CONNECTION, EXIT_NO_HOST, EXIT_OK, EXIT_SECURITY_REFUSED, EXIT_STREAM_ERROR,
    EXIT_TIMEOUT, EXIT_TLS_ERROR, EXIT_USAGE,
};
use core::sync::atomic::{AtomicBool, Ordering};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK, SLOT_OWN, SLOT_PARSE, SLOT_SECRETS,
    SLOT_SHELL, SLOT_STOREFS, SLOT_TLS, SLOT_VFS, SLOT_WINDOW, SYSCALL_EXIT,
};
use mind::http::{self, Connection, Transport, Url};
use mind::idl::{keystore, shell, socket, vfs};
use mind::ipc::Endpoint;
use mind::llm::{
    JsonWriter, ParseService, Request, SecretKey, StopReason, StreamEvent, TurnResponse, WireFormat,
};
use mind::tls;
use session::{ApproverObserver, LlmInvoker, LoopError, LoopOutcome, Session, TurnObserver};
use tools::{
    tool_definitions, ApprovalDecision, ApprovalProposal, DirItem, FsError, HeadlessApprover,
    PermissionPolicy, Workspace,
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
);

const CONFIG_FILE: &str = "agent.conf";
const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const PARSE: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);
const OWN: Endpoint = Endpoint(SLOT_OWN);
const IDLE_MS: usize = 60_000;
const ANSWER_MS: usize = 90_000;
const ANSWER_POLL_MS: usize = 250;
const SECRET_MAX: usize = 16 * 1024;
const SESSION_BYTES_MAX: usize = 256 * 1024;
const SHELL_OUT_MAX: usize = 7000;

static STREAM_CANCELLED: AtomicBool = AtomicBool::new(false);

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

fn ask_flow(url: &Url<'_>, deadline: usize, quiet: bool) -> Result<u32, Fail> {
    let id = match socket::ask(STACK, url.host, url.port, "the configured language model provider") {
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
fn connect_https(
    url: &Url<'_>,
    deadline: usize,
    quiet: bool,
    poll_esc_cancel: bool,
) -> Result<Box<Connection<TlsLink>>, Fail> {
    let link = match resolve(url.host).and_then(|addr| tls_open(url, addr, deadline, poll_esc_cancel)) {
        Ok(link) => link,
        Err(Refused::Fail(fail)) => return Err(fail),
        Err(Refused::Grant) => match tls_open(url, ask_flow(url, deadline, quiet)?, deadline, poll_esc_cancel) {
            Ok(link) => link,
            Err(Refused::Fail(fail)) => return Err(fail),
            Err(Refused::Grant) => {
                return Err(Fail(
                    EXIT_NO_CONNECTION,
                    format!("{}:{}: DENIED, THOUGH ALLOWED", url.host, url.port),
                ))
            }
        },
    };
    Ok(Box::new(Connection::new(link)))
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
            let wf = WireFormat::parse(&fmt_name).ok_or_else(|| {
                Fail(
                    EXIT_USAGE,
                    format!("UNKNOWN FORMAT {:?} (EXPECTED anthropic, openai-chat, openai-responses, gemini)", fmt_name),
                )
            })?;
            p.format = wf.as_str().to_string();
            if p.version.is_empty() {
                p.version = wf.default_version().to_string();
            }
        }
        if let Some(url) = cs.url {
            check_https_url(&url)?;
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
                format!("PROFILE {:?} NEEDS --format <anthropic|openai-chat|openai-responses|gemini>", cs.name),
            ));
        }
        let wf = WireFormat::parse(&p.format).ok_or_else(|| Fail(EXIT_CONFIG, format!("INVALID FORMAT {:?}", p.format)))?;
        if p.version.is_empty() {
            p.version = wf.default_version().to_string();
        }
        wf.check_version(&p.version).map_err(|e| Fail(EXIT_CONFIG, format!("{}", e)))?;
        if p.url.is_empty() {
            return Err(Fail(EXIT_USAGE, format!("PROFILE {:?} NEEDS --url <https://...>", cs.name)));
        }
        check_https_url(&p.url)?;
        if p.model.is_empty() {
            return Err(Fail(EXIT_USAGE, format!("PROFILE {:?} NEEDS --model <model> (NO MODEL IS HARDCODED)", cs.name)));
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
        p.model,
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
    Ok(())
}

// --- Own-directory session persistence (`system/own/agent/sessions/`) ---

fn list_saved_session_ids() -> Vec<String> {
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

fn next_session_id() -> String {
    let existing = list_saved_session_ids();
    let mut max_n = 0u32;
    for id in &existing {
        if let Some(num) = id.strip_prefix('s').and_then(|s| s.parse::<u32>().ok()) {
            max_n = max_n.max(num);
        }
    }
    format!("s{:04}", max_n.saturating_add(1))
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

fn save_session(session: &Session) -> Result<(), Fail> {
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

fn load_session(wanted: &str) -> Result<Session, Fail> {
    if !mind::fs::own::given() {
        return Err(Fail(EXIT_CONFIG, "NO OWN DIRECTORY GIVEN BY LOADER (CANNOT RESUME SESSION)".into()));
    }
    let target_id = if wanted == "latest" {
        let mut id_buf = [0u8; 64];
        match mind::fs::own::read("sessions/latest", &mut id_buf) {
            Ok(n) => {
                let s = core::str::from_utf8(&id_buf[..n]).unwrap_or("").trim();
                if s.is_empty() {
                    return Err(Fail(EXIT_CONFIG, "NO SAVED SESSION FOUND TO RESUME".into()));
                }
                s.to_string()
            }
            Err(_) => {
                let ids = list_saved_session_ids();
                ids.last().cloned().ok_or_else(|| Fail(EXIT_CONFIG, "NO SAVED SESSION FOUND TO RESUME".into()))?
            }
        }
    } else {
        wanted.to_string()
    };

    let path = format!("sessions/{}.json", target_id);
    let mut buf = vec![0u8; SESSION_BYTES_MAX];
    let n = mind::fs::own::read(&path, &mut buf)
        .map_err(|e| Fail(EXIT_CONFIG, format!("SESSION {:?} NOT READABLE ({:?})", target_id, e)))?;
    let mut parser = ParseService(PARSE);
    Session::decode_json(&buf[..n], &mut parser).map_err(|why| Fail(EXIT_CONFIG, why))
}

fn sessions_list() -> Result<(), Fail> {
    let ids = list_saved_session_ids();
    if ids.is_empty() {
        mind::println!("AGENT: NO SAVED SESSIONS");
        return Ok(());
    }
    let mut latest_buf = [0u8; 64];
    let latest = mind::fs::own::read("sessions/latest", &mut latest_buf)
        .ok()
        .and_then(|n| core::str::from_utf8(&latest_buf[..n]).ok())
        .map(str::trim)
        .unwrap_or("");
    for id in &ids {
        let mark = if id == latest { "*" } else { " " };
        mind::println!("{} {}", mark, id);
    }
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

struct ScopedVfsWorkspace {
    base: String,
    allow_shell_rpc: bool,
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

    fn audit(&mut self, record: &str) {
        let _ = mind::log::write(mind::log::INFO, record);
    }
}

// --- Provider resolution & TLS LLM invoker ---

struct ResolvedProfile {
    profile_name: String,
    format: WireFormat,
    url: String,
    model: String,
    version: String,
    key_name: Option<String>,
    max_tokens: u32,
    context_window: u64,
    in_cost_micros: Option<u64>,
    out_cost_micros: Option<u64>,
}

fn resolve_profile(opts: &RunOptions) -> Result<ResolvedProfile, Fail> {
    let cfg = if mind::fs::own::given() { load_config()? } else { ConfigFile::default() };
    let profile = if cfg.profiles.is_empty() && opts.format.is_some() && opts.url.is_some() && opts.model.is_some() {
        None
    } else {
        match cfg.get_profile(opts.provider.as_deref()) {
            Ok(p) => Some(p),
            Err(_) if opts.format.is_some() && opts.url.is_some() && opts.model.is_some() => None,
            Err(why) => return Err(Fail(EXIT_CONFIG, why)),
        }
    };

    let fmt_str = opts
        .format
        .as_deref()
        .or_else(|| profile.map(|p| p.format.as_str()))
        .or(opts.provider.as_deref())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO WIRE FORMAT CONFIGURED (PASS --format)".into()))?;
    let format = WireFormat::parse(fmt_str).ok_or_else(|| {
        Fail(
            EXIT_CONFIG,
            format!("UNKNOWN WIRE FORMAT {:?} (EXPECTED anthropic, openai-chat, openai-responses, gemini)", fmt_str),
        )
    })?;

    let url = opts
        .url
        .clone()
        .or_else(|| profile.map(|p| p.url.clone()))
        .filter(|u| !u.is_empty())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO ENDPOINT URL CONFIGURED (PASS -u https://...)".into()))?;
    check_https_url(&url)?;

    let model = opts
        .model
        .clone()
        .or_else(|| profile.map(|p| p.model.clone()))
        .filter(|m| !m.trim().is_empty())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO MODEL CONFIGURED (CHOOSE A MODEL IN CONFIG OR WITH -m)".into()))?;

    let version = opts
        .version
        .clone()
        .or_else(|| profile.map(|p| p.version.clone()).filter(|v| !v.is_empty()))
        .unwrap_or_else(|| format.default_version().to_string());
    format.check_version(&version).map_err(|e| Fail(EXIT_CONFIG, format!("{}", e)))?;

    let key_name = match &opts.key_name {
        Some(override_key) => override_key.clone(),
        None => profile.and_then(|p| p.key_name.clone()),
    };

    let max_tokens = opts.max_tokens.or_else(|| profile.map(|p| p.max_tokens)).unwrap_or(DEFAULT_MAX_TOKENS);
    let context_window = opts
        .context_window
        .or_else(|| profile.map(|p| p.context_window))
        .unwrap_or(DEFAULT_CONTEXT_WINDOW);

    Ok(ResolvedProfile {
        profile_name: profile.map(|p| p.name.clone()).or_else(|| opts.provider.clone()).unwrap_or_else(|| format.as_str().to_string()),
        format,
        url,
        model,
        version,
        key_name,
        max_tokens,
        context_window,
        in_cost_micros: profile.and_then(|p| p.input_cost_micros_per_mtok),
        out_cost_micros: profile.and_then(|p| p.output_cost_micros_per_mtok),
    })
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
    conn: Option<Box<Connection<TlsLink>>>,
}

impl LlmInvoker for TlsLlmInvoker {
    fn invoke(
        &mut self,
        request: &Request,
        on_event: &mut dyn FnMut(&StreamEvent) -> bool,
    ) -> Result<TurnResponse, LoopError> {
        STREAM_CANCELLED.store(false, Ordering::Relaxed);
        let deadline = now().saturating_add(self.max_time_secs as usize * 1000);
        let url = check_https_url(&self.url_raw).map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?;
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        let mut attempt = 0u32;

        loop {
            if STREAM_CANCELLED.load(Ordering::Relaxed) {
                self.conn = None;
                return Err(LoopError::Cancelled);
            }
            if now() >= deadline {
                self.conn = None;
                return Err(LoopError::ApiCode(EXIT_TIMEOUT, "THE TIME IS UP (--max-time)".into()));
            }
            if self.conn.as_ref().is_none_or(|c| !c.open()) {
                self.conn = Some(
                    connect_https(&url, deadline, self.quiet, self.poll_esc_cancel)
                        .map_err(|Fail(c, m)| LoopError::ApiCode(c, m))?,
                );
            }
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
                    if matches!(
                        ev,
                        StreamEvent::TextDelta(_)
                            | StreamEvent::ThinkingDelta(_)
                            | StreamEvent::ToolUseStart { .. }
                            | StreamEvent::ToolInputDelta { .. }
                    ) {
                        streamed_any = true;
                    }
                    if !on_event(&ev) {
                        STREAM_CANCELLED.store(true, Ordering::Relaxed);
                    }
                },
            );

            if STREAM_CANCELLED.load(Ordering::Relaxed) {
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

fn run_agent(info: &'static BootInfo, opts: RunOptions, raw_args: &str) -> Result<(), Fail> {
    if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
        drop_unused_vfs_caps();
        return Err(Fail(
            EXIT_SECURITY_REFUSED,
            "NO PARSER SERVICE IN SLOT_PARSE: REFUSING TO PARSE EXTERNAL PROVIDER RESPONSES IN-PROCESS (MC-11.11)".into(),
        ));
    }
    if opts.line_mode && opts.prompt.is_none() {
        drop_unused_vfs_caps();
        return Err(Fail(
            EXIT_USAGE,
            "--line RUNS WITHOUT A TUI SCREEN: PASS -p \"<task>\" OR A SUBCOMMAND (key, config, sessions), OR OMIT --line".into(),
        ));
    }

    narrow_project_vfs_scope(&opts, raw_args)?;
    let resolved = resolve_profile(&opts)?;
    let secret = match resolved.key_name.as_deref() {
        Some(name) => Some(read_secret_key(name)?),
        None => None,
    };

    // With `--line`, SLOT_SHELL holds the secret-line badge rather than `shell.wit` `run`.
    let mut ws = ScopedVfsWorkspace {
        base: opts.project_dir.clone(),
        allow_shell_rpc: !opts.line_mode,
    };

    let mut session = match opts.resume.as_deref() {
        Some(wanted) => {
            let mut s = load_session(wanted)?;
            s.project_dir = opts.project_dir.clone();
            s.profile_name = resolved.profile_name.clone();
            s.model = resolved.model.clone();
            s
        }
        None => Session::new(
            next_session_id(),
            opts.project_dir.clone(),
            resolved.profile_name.clone(),
            resolved.model.clone(),
        ),
    };
    session.load_project_instructions(&ws);

    let tools = tool_definitions();
    let is_headless = opts.prompt.is_some();
    let mut policy = PermissionPolicy::new(opts.mode, is_headless, opts.allowed_tools.clone());
    let mut invoker = TlsLlmInvoker {
        format: resolved.format,
        url_raw: resolved.url.clone(),
        version: resolved.version.clone(),
        secret,
        max_time_secs: opts.max_time_secs,
        retries: opts.retries,
        quiet: opts.json_output || !is_headless,
        poll_esc_cancel: !is_headless,
        conn: None,
    };

    if let Some(prompt_text) = opts.prompt.as_deref() {
        let mut headless_approver = HeadlessApprover;
        let mut obs = ApproverObserver::new(&mut headless_approver);
        let res = session::run_turn_loop(
            &mut session,
            prompt_text,
            &tools,
            resolved.max_tokens,
            resolved.context_window,
            opts.max_turns,
            &mut ws,
            &mut policy,
            &mut invoker,
            &mut obs,
        );
        let _ = save_session(&session);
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
    let Some(mut term) = tui::Terminal::open(info, &title) else {
        return Err(Fail(EXIT_CONFIG, "NO SCREEN OR WINDOW AVAILABLE FOR TUI (USE --line -p FOR HEADLESS CONSOLE)".into()));
    };
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        mind::println!("AGENT: NO WINDOW MANAGER SHOWS ITS WINDOW (START wm OR RUN ON A CONSOLE)");
        mind::sys::call(SYSCALL_EXIT, 1, 0);
        unreachable!();
    }

    let mut app = TuiApp::new();
    app.in_cost_micros = resolved.in_cost_micros;
    app.out_cost_micros = resolved.out_cost_micros;
    app.populate_from_session(&session);
    if session.project_instructions.is_some() {
        app.push_entry(EntryKind::System, "Loaded project instructions from project root.");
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
                let _ = save_session(&session);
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
                    let _ = save_session(&session);
                } else {
                    app.push_entry(EntryKind::System, "Too few turns to compact.");
                }
            }
            UiAction::SubmitPrompt(user_prompt) => {
                app.busy = true;
                app.status_note = String::from("Calling model…");
                let res = {
                    let mut obs = TuiObserver { term: &mut term, app: &mut app };
                    obs.redraw(&session, policy.mode(), None, None);
                    session::run_turn_loop(
                        &mut session,
                        &user_prompt,
                        &tools,
                        resolved.max_tokens,
                        resolved.context_window,
                        opts.max_turns,
                        &mut ws,
                        &mut policy,
                        &mut invoker,
                        &mut obs,
                    )
                };
                app.busy = false;
                app.finish_streaming();
                let _ = save_session(&session);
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
                        app.push_entry(EntryKind::System, "[Turn cancelled by Esc]");
                        app.status_note = String::from("Turn cancelled.");
                    }
                    Err(LoopError::MaxTurnsReached) => {
                        app.push_entry(EntryKind::Error, &format!("Stopped after {} turns (--max-turns).", opts.max_turns));
                        app.status_note = String::from("Max turns reached.");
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
            key_set(&name)
        }
        Command::KeyList => {
            drop_unused_vfs_caps();
            key_list()
        }
        Command::KeyDelete { name } => {
            drop_unused_vfs_caps();
            key_delete(&name)
        }
        Command::ConfigSet(cs) => {
            drop_unused_vfs_caps();
            config_set(cs)
        }
        Command::ConfigDefault { name } => {
            drop_unused_vfs_caps();
            config_default(&name)
        }
        Command::ConfigRemove { name } => {
            drop_unused_vfs_caps();
            config_remove(&name)
        }
        Command::ConfigShow => {
            drop_unused_vfs_caps();
            config_show()
        }
        Command::SessionsList => {
            drop_unused_vfs_caps();
            sessions_list()
        }
        Command::Run(opts) => run_agent(info, opts, raw_args),
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    // Keep stdout local so only explicit `[AGENT] AUDIT ...` records enter `logd` (MC-10.3).
    mind::log::keep_output_local();
    mind::about!(
        "agent — terminal and headless coding and operating agent (260-AGT-0003).\n\
         Usage:\n\
           agent --line key set <name>               store an API key in keystore (typed with no echo, or piped on stdin)\n\
           agent --line key list | delete <name>     list secret names (never values) or delete one\n\
           agent --line config set <profile> --format <anthropic|openai-chat|openai-responses|gemini> \\\n\
               --url <https://...> --model <model> [--key <name|none>] [--version <ver>] [--context-window <n>] [--default]\n\
           agent --line config show | default <profile> | remove <profile>\n\
           agent --line sessions                     list saved sessions in system/own/agent/sessions/\n\
           agent [<dir>] [--mode ask|allow|plan] [--resume [<id>]]\n\
           agent [<dir>] [--line] -p \"<task>\" [--json] [--mode ask|allow|plan] [--allow <tool,...>] [--resume [<id>]]\n\
         VFS access is narrowed in-process to <dir> (`ram:` when omitted); state-changing tools require user diff approval\n\
         in ask mode (or --allow in -p) and are audited to logd (MC-10.3). API keys never appear on the CLI or in sessions."
    );

    let raw_args = mind::process::args_str();
    let code = match split_words(raw_args) {
        Err(why) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            drop_unused_vfs_caps();
            mind::println!("AGENT: {} (help agent)", why);
            EXIT_USAGE
        }
        Ok(words) => match parse_command(&words) {
            Err((code, why)) => {
                let _ = mind::ipc::drop_cap(SLOT_WINDOW);
                drop_unused_vfs_caps();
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
