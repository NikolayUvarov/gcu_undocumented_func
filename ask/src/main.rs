#![no_std]
#![no_main]
// ask (260-AGT-0002): a console language-model client built on `libmind::llm`.
// Non-secret provider profiles live in `system/own/ask/ask.conf` (`SLOT_OWN`, 000-KRN-0170); API keys live in
// `keystore` (`SLOT_SECRETS`, 000-NET-0045), entered with no echo through `shell.wit`'s `secret-line` (`SLOT_SHELL`,
// 000-APP-0126) or piped on standard input, never on the command line (MC-10.3, MC-11.9). Requests go over HTTPS alone
// (`BADGE_TLS_NO_DEVICE`, MC-11.6), through the program's flow grant or a runtime consent question (`socket.wit` 2.8,
// 000-NET-0049), with HTTP heads and untrusted JSON parsed by the isolated `parse` service (`SLOT_PARSE`, MC-11.11).
extern crate alloc;

mod config;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use config::{
    AskQuery, Command, ConfigFile, ConfigSet, DEFAULT_MAX_TOKENS, EXIT_API_ERROR,
    EXIT_CERTIFICATE, EXIT_CONFIG, EXIT_MODEL_REFUSAL, EXIT_NO_CONNECTION, EXIT_NO_HOST, EXIT_OK,
    EXIT_SECURITY_REFUSED, EXIT_STREAM_ERROR, EXIT_TIMEOUT, EXIT_TLS_ERROR, EXIT_USAGE,
};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_NETWORK, SLOT_NN, SLOT_PARSE, SLOT_SECRETS, SLOT_SHELL,
    SLOT_TLS,
};
use mind::http::{self, Connection, Transport, Url};
use mind::idl::{keystore, shell, socket};
use mind::ipc::Endpoint;
use mind::llm::{
    self, Message, ModelInfo, NndService, ParseService, ProviderKind, Request, SecretKey,
    StopReason, StreamEvent, SystemBlock, TokenCountSource,
};
use mind::tls;

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_NETWORK
        | REQUEST_PARSE
        | REQUEST_TLS
        | REQUEST_OWN
        | REQUEST_SECRETS
        | REQUEST_SECRET_LINE
        | REQUEST_NN
);

const CONFIG_FILE: &str = "ask.conf";
const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const PARSE: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);
const IDLE_MS: usize = 60_000;
const ANSWER_MS: usize = 90_000;
const ANSWER_POLL_MS: usize = 250;
const SECRET_MAX: usize = 16 * 1024;
const PROMPT_MAX: usize = 256 * 1024;

struct Fail(i32, String);

fn now() -> usize { mind::time::uptime_ms() }

fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        unsafe { core::ptr::write_volatile(b, 0); }
    }
}

struct TlsLink {
    session: u32,
    deadline: usize,
}

impl TlsLink {
    fn until(&self, ms: usize) -> usize { (now() + ms).min(self.deadline) }
}

impl Transport for TlsLink {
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
                if now() >= until { return Err(http::Error::Transport); }
                mind::time::sleep(5);
            }
            sent += n;
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let (until, length) = (self.until(IDLE_MS), buffer.len().min(4096));
        loop {
            let got = match tls::receive(TLS, self.session, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                Ok(Err(tls::Error::Again)) => 0,
                _ => return Err(http::Error::Transport),
            };
            if got > 0 { return Ok(got); }
            if now() >= until { return Err(http::Error::Transport); }
            mind::time::sleep(5);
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
    for byte in address.iter_mut() { *byte = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

enum Refused {
    Grant,
    Fail(Fail),
}

impl From<Fail> for Refused {
    fn from(f: Fail) -> Self { Refused::Fail(f) }
}

fn resolve(host: &str) -> Result<u32, Refused> {
    if let Some(addr) = ipv4(host) { return Ok(addr); }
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
        Ok(Err(err)) => return Err(Fail(EXIT_NO_CONNECTION, format!("{}:{}: NOT IN ITS GRANT, AND NOT ASKED ({:?})", url.host, url.port, err))),
        Err(_) => return Err(Fail(EXIT_NO_CONNECTION, format!("{}: NO NETWORK GRANT", url.host))),
    };
    if !quiet {
        mind::println!("ASK: {}:{} IS NOT IN ITS GRANT: THE USER IS ASKED", url.host, url.port);
    }
    let asked = now();
    loop {
        let ruling = match socket::asked(STACK, id) {
            Ok(Ok(r)) => r,
            _ => return Err(Fail(EXIT_NO_CONNECTION, format!("{}:{}: ITS QUESTION WAS LOST", url.host, url.port))),
        };
        match ruling.state {
            socket::QuestionState::Allowed => return Ok(ruling.address),
            socket::QuestionState::Refused => return Err(Fail(EXIT_NO_CONNECTION, format!("{}:{}: REFUSED BY THE USER", url.host, url.port))),
            socket::QuestionState::Pending if now() >= deadline => return Err(Fail(EXIT_TIMEOUT, "THE TIME IS UP (--max-time)".into())),
            socket::QuestionState::Pending if now() - asked >= ANSWER_MS => {
                return Err(Fail(EXIT_NO_CONNECTION, format!("{}:{}: NO ANSWER TO ITS QUESTION", url.host, url.port)));
            }
            socket::QuestionState::Pending => { mind::time::sleep(ANSWER_POLL_MS); }
        }
    }
}

fn tls_open(url: &Url<'_>, address: u32, deadline: usize) -> Result<TlsLink, Refused> {
    let wait = deadline.saturating_sub(now()).clamp(1, 15_000) as u32;
    let session = match tls::attach(TLS, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(err)) => return Err(Fail(EXIT_TLS_ERROR, format!("TLS: {:?}", err)).into()),
        Err(_) => return Err(Fail(EXIT_TLS_ERROR, "NO TLS CLIENT (THE LAUNCHER LENT NONE)".into()).into()),
    };
    let failed = match tls::connect(TLS, session, url.host, address, url.port, false, wait) {
        Ok(Ok(_)) => None,
        Ok(Err(tls::Error::Certificate)) => Some(Fail(EXIT_CERTIFICATE, format!("{}: CERTIFICATE REFUSED", url.host)).into()),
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
    Ok(TlsLink { session, deadline })
}

#[inline(never)]
fn connect_https(url: &Url<'_>, deadline: usize, quiet: bool) -> Result<Box<Connection<TlsLink>>, Fail> {
    let link = match resolve(url.host).and_then(|addr| tls_open(url, addr, deadline)) {
        Ok(link) => link,
        Err(Refused::Fail(fail)) => return Err(fail),
        Err(Refused::Grant) => match tls_open(url, ask_flow(url, deadline, quiet)?, deadline) {
            Ok(link) => link,
            Err(Refused::Fail(fail)) => return Err(fail),
            Err(Refused::Grant) => return Err(Fail(EXIT_NO_CONNECTION, format!("{}:{}: DENIED, THOUGH ALLOWED", url.host, url.port))),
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
        return Err(Fail(EXIT_CONFIG, "NO OWN DIRECTORY GIVEN BY LOADER (RUN 'ask' BY ITS NAME)".into()));
    }
    let mut buf = vec![0u8; 16 * 1024];
    match mind::fs::own::read(CONFIG_FILE, &mut buf) {
        Ok(n) => {
            let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_CONFIG, "ask.conf IS NOT UTF-8".into()))?;
            ConfigFile::parse(text).map_err(|why| Fail(EXIT_CONFIG, why))
        }
        Err(mind::fs::Error::NotFound) => Ok(ConfigFile::default()),
        Err(err) => Err(Fail(EXIT_CONFIG, format!("ask.conf: {:?}", err))),
    }
}

fn save_config(cfg: &ConfigFile) -> Result<(), Fail> {
    if !mind::fs::own::given() {
        return Err(Fail(EXIT_CONFIG, "NO OWN DIRECTORY GIVEN BY LOADER (RUN 'ask' BY ITS NAME)".into()));
    }
    let encoded = cfg.encode();
    mind::fs::own::write(CONFIG_FILE, encoded.as_bytes()).map_err(|err| Fail(EXIT_CONFIG, format!("ask.conf: {:?}", err)))
}

fn require_secrets_client() -> Result<(), Fail> {
    if mind::dev::cap_info(SLOT_SECRETS).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(EXIT_CONFIG, "NO SECRETS CLIENT IN SLOT_SECRETS (RUN 'ask' BY ITS NAME)".into()));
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
                format!("key set {}: NO CONSOLE TO TYPE AT (IN A SCRIPT, PIPE THE KEY ON STDIN)", name),
            ));
        }
        let mut prompt = format!("API KEY FOR {}", name);
        let mut cut = prompt.len().min(80);
        while !prompt.is_char_boundary(cut) { cut -= 1; }
        prompt.truncate(cut);
        match shell::secret_line(Endpoint(SLOT_SHELL), &prompt, &mut buf[..256]) {
            Ok(Ok(mut n)) => {
                while n > 0 && matches!(buf[n - 1], b'\n' | b'\r' | b' ' | b'\t') { n -= 1; }
                Ok(n)
            }
            Ok(Err(shell::Error::Declined)) => Err(Fail(EXIT_USAGE, format!("key set {}: DECLINED AT THE CONSOLE", name))),
            Ok(Err(err)) => Err(Fail(EXIT_USAGE, format!("key set {}: SHELL REFUSED SECRET LINE ({:?})", name, err))),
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

    // Validate visible-ASCII key format before storing in keystore; never include raw bytes in errors.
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
            mind::println!("ASK: KEY {:?} KEPT IN KEYSTORE ({} BYTES)", name, len);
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
                mind::println!("ASK: NO KEYS IN KEYSTORE");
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
        Ok(Ok(true)) => { mind::println!("ASK: KEY {:?} REMOVED", name); Ok(()) }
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
        Ok(Err(keystore::Error::Missing)) => {
            Err(Fail(EXIT_CONFIG, format!("KEY {:?} NOT FOUND IN KEYSTORE (RUN 'ask key set {}')", name, name)))
        }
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
        "ASK: PROFILE {}{} format={} url={} model={} version={} key={}",
        p.name,
        def_mark,
        p.format,
        p.url,
        if p.model.is_empty() { "(none)" } else { p.model.as_str() },
        p.version,
        p.key_name.as_deref().unwrap_or("none")
    );
    Ok(())
}

fn config_default(name: &str) -> Result<(), Fail> {
    let mut cfg = load_config()?;
    let _ = cfg.get_profile(Some(name)).map_err(|why| Fail(EXIT_CONFIG, why))?;
    cfg.default_profile = Some(name.to_string());
    save_config(&cfg)?;
    mind::println!("ASK: DEFAULT PROFILE IS {}", name);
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
    mind::println!("ASK: PROFILE {} REMOVED", name);
    Ok(())
}

fn config_show() -> Result<(), Fail> {
    let cfg = load_config()?;
    if cfg.profiles.is_empty() {
        mind::println!("ASK: NO PROFILES CONFIGURED (USE 'ask config set')");
        return Ok(());
    }
    for p in &cfg.profiles {
        let mark = if cfg.default_profile.as_deref() == Some(p.name.as_str()) { "*" } else { " " };
        mind::println!(
            "{} {} format={} model={} version={} key={} max_tokens={} url={}",
            mark,
            p.name,
            p.format,
            p.model,
            p.version,
            p.key_name.as_deref().unwrap_or("none"),
            p.max_tokens,
            p.url
        );
    }
    Ok(())
}

#[inline(never)]
fn read_prompt(arg_prompt: Option<&str>) -> Result<String, Fail> {
    let mut piped = Vec::new();
    if mind::io::has_input() {
        let mut chunk = vec![0u8; 4096];
        loop {
            match mind::io::read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if piped.len() + n > PROMPT_MAX {
                        return Err(Fail(EXIT_USAGE, "PIPED PROMPT EXCEEDS 256 KiB".into()));
                    }
                    piped.extend_from_slice(&chunk[..n]);
                }
                Err(err) => return Err(Fail(EXIT_USAGE, format!("STDIN READ FAILED: {:?}", err))),
            }
        }
    }
    let piped_str = core::str::from_utf8(&piped)
        .map_err(|_| Fail(EXIT_USAGE, "PIPED INPUT IS NOT VALID UTF-8".into()))?
        .trim();

    match (arg_prompt.map(str::trim).filter(|s| !s.is_empty()), (!piped_str.is_empty()).then_some(piped_str)) {
        (Some(a), Some(p)) => Ok(format!("{}\n\n{}", a, p)),
        (Some(a), None) => Ok(a.to_string()),
        (None, Some(p)) => Ok(p.to_string()),
        (None, None) => Err(Fail(EXIT_USAGE, "NO PROMPT GIVEN (PASS A PROMPT OR PIPE TEXT ON STDIN; TRY 'help ask')".into())),
    }
}

struct ResolvedCall {
    kind: ProviderKind,
    url: String,
    model: String,
    version: String,
    key_name: Option<String>,
    max_tokens: u32,
}

fn drop_nn_cap() {
    let _ = mind::ipc::drop_cap(SLOT_NN);
}

fn drop_net_caps() {
    let _ = mind::ipc::drop_cap(SLOT_NETWORK);
    let _ = mind::ipc::drop_cap(SLOT_TLS);
}

fn resolve_call(q: &AskQuery, require_model: bool) -> Result<ResolvedCall, Fail> {
    let direct_nnd = q.format.as_deref().is_some_and(|f| ProviderKind::parse(f) == Some(ProviderKind::Nnd));
    let direct_remote = q.format.is_some() && q.url.is_some() && (!require_model || q.model.is_some());
    // Load ask.conf if own-directory is available; allow full CLI flags (-f/-u/-m/-k or -f nnd) even without ask.conf.
    let cfg = if mind::fs::own::given() { load_config()? } else { ConfigFile::default() };
    let profile = if cfg.profiles.is_empty() && (direct_remote || direct_nnd) {
        None
    } else {
        match cfg.get_profile(q.provider.as_deref()) {
            Ok(p) => Some(p),
            Err(_) if direct_remote || direct_nnd => None,
            Err(why) => return Err(Fail(EXIT_CONFIG, why)),
        }
    };

    let fmt_str = q.format.as_deref()
        .or_else(|| profile.map(|p| p.format.as_str()))
        .or(q.provider.as_deref())
        .ok_or_else(|| Fail(EXIT_CONFIG, "NO PROVIDER FORMAT CONFIGURED (PASS --format)".into()))?;
    let kind = ProviderKind::parse(fmt_str).ok_or_else(|| {
        Fail(
            EXIT_CONFIG,
            format!("UNKNOWN PROVIDER FORMAT {:?} (EXPECTED anthropic, openai-chat, openai-responses, gemini, nnd)", fmt_str),
        )
    })?;

    // Drop whichever authority this invocation does not use (MC-3.1, MC-3.8).
    match kind {
        ProviderKind::Nnd => drop_net_caps(),
        ProviderKind::Remote(_) => drop_nn_cap(),
    }

    // Do not inherit format-specific version/URL from a default profile when `-f` selected a different format.
    let same_kind_profile = profile.filter(|p| ProviderKind::parse(&p.format) == Some(kind));

    let url = match kind {
        ProviderKind::Nnd => String::from("nnd"),
        ProviderKind::Remote(_) => {
            let u = q.url.clone()
                .or_else(|| same_kind_profile.map(|p| p.url.clone()))
                .filter(|u| !u.is_empty() && u != "nnd")
                .ok_or_else(|| Fail(EXIT_CONFIG, "NO ENDPOINT URL CONFIGURED (PASS -u https://...)".into()))?;
            check_https_url(&u)?;
            u
        }
    };

    let model = q.model.clone()
        .or_else(|| same_kind_profile.map(|p| p.model.clone()))
        .map(|m| m.trim().to_string())
        .unwrap_or_default();
    if require_model && model.is_empty() {
        return Err(Fail(EXIT_CONFIG, "NO MODEL CONFIGURED (CHOOSE A MODEL IN CONFIG OR WITH -m)".into()));
    }

    let version = q.version.clone()
        .or_else(|| same_kind_profile.map(|p| p.version.clone()).filter(|v| !v.is_empty()))
        .unwrap_or_else(|| kind.default_version().to_string());
    kind.check_version(&version).map_err(|e| Fail(EXIT_CONFIG, format!("{}", e)))?;

    let key_name = match kind {
        ProviderKind::Nnd => None,
        ProviderKind::Remote(_) => match &q.key_name {
            Some(override_key) => override_key.clone(),
            None => same_kind_profile.and_then(|p| p.key_name.clone()),
        },
    };

    let max_tokens = q.max_tokens.or_else(|| profile.map(|p| p.max_tokens)).unwrap_or(DEFAULT_MAX_TOKENS);

    Ok(ResolvedCall { kind, url, model, version, key_name, max_tokens })
}

fn print_model_info(info: &ModelInfo) {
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
    mind::println!("{}", line);
}

fn query_local_nnd() -> Result<(llm::NndServiceStatus, Vec<llm::NndLoadedModel>), Fail> {
    if mind::dev::cap_info(SLOT_NN).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(EXIT_CONFIG, "NO NND CLIENT IN SLOT_NN (START 'nnd' OR LAUNCH FROM THE SHELL)".into()));
    }
    let mut svc = NndService(Endpoint(SLOT_NN));
    llm::inspect_nnd(&mut svc).map_err(|why| Fail(EXIT_CONFIG, why))
}

fn run_models(q: &AskQuery) -> Result<(), Fail> {
    let resolved = resolve_call(q, false)?;
    match resolved.kind {
        ProviderKind::Nnd => {
            let (st, loaded) = query_local_nnd()?;
            mind::println!(
                "ASK: NND version={} quota_mib={} used_bytes={} workers={}/{} loaded_models={} sessions={}",
                resolved.version,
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
                    print_model_info(info);
                }
            }
            Ok(())
        }
        ProviderKind::Remote(wf) => {
            if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
                return Err(Fail(
                    EXIT_SECURITY_REFUSED,
                    "NO PARSER SERVICE IN SLOT_PARSE: REFUSING TO PARSE EXTERNAL PROVIDER RESPONSES IN-PROCESS (MC-11.11)".into(),
                ));
            }
            let secret = match resolved.key_name.as_deref() {
                Some(name) => Some(read_secret_key(name)?),
                None => None,
            };
            let deadline = now().saturating_add(q.max_time_secs as usize * 1000);
            let url = check_https_url(&resolved.url)?;
            let mut conn = connect_https(&url, deadline, q.quiet)?;
            let mut http_parser = mind::parse::Service(PARSE);
            let mut json_parser = ParseService(PARSE);

            let single_id = q
                .prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| q.model.as_deref().map(str::trim).filter(|s| !s.is_empty()));

            if let Some(model_id) = single_id {
                let info = llm::get_model(
                    conn.as_mut(),
                    &url,
                    wf,
                    &resolved.version,
                    secret.as_ref(),
                    model_id,
                    &mut http_parser,
                    &mut json_parser,
                    None,
                )
                .map_err(|e| map_llm_error(e, deadline))?;
                print_model_info(&info);
            } else {
                let list = llm::list_models(
                    conn.as_mut(),
                    &url,
                    wf,
                    &resolved.version,
                    secret.as_ref(),
                    &mut http_parser,
                    &mut json_parser,
                    None,
                )
                .map_err(|e| map_llm_error(e, deadline))?;
                if list.is_empty() {
                    mind::println!("ASK: NO MODELS RETURNED");
                } else {
                    for info in &list {
                        print_model_info(info);
                    }
                }
            }
            Ok(())
        }
    }
}

fn run_count(q: &AskQuery) -> Result<(), Fail> {
    let resolved = resolve_call(q, true)?;
    let wf = match resolved.kind {
        ProviderKind::Nnd => {
            let (st, loaded) = query_local_nnd()?;
            return Err(Fail(EXIT_CONFIG, llm::honest_generative_refusal(&st, &loaded, &resolved.model)));
        }
        ProviderKind::Remote(wf) => wf,
    };
    if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_SECURITY_REFUSED,
            "NO PARSER SERVICE IN SLOT_PARSE: REFUSING TO PARSE EXTERNAL PROVIDER RESPONSES IN-PROCESS (MC-11.11)".into(),
        ));
    }
    let prompt_text = read_prompt(q.prompt.as_deref())?;
    let secret = match resolved.key_name.as_deref() {
        Some(name) => Some(read_secret_key(name)?),
        None => None,
    };
    let mut req = Request::new(&resolved.model, resolved.max_tokens, vec![Message::user_text(prompt_text)]);
    if let Some(sys) = &q.system {
        if !sys.is_empty() {
            req.system.push(SystemBlock::new(sys.clone()));
        }
    }
    let url = check_https_url(&resolved.url)?;
    let tc = if llm::prepare_count_tokens(url.path, wf, &resolved.version, secret.as_ref(), &req)
        .map_err(|e| Fail(EXIT_CONFIG, format!("{}", e)))?
        .is_some()
    {
        let deadline = now().saturating_add(q.max_time_secs as usize * 1000);
        let mut conn = connect_https(&url, deadline, q.quiet)?;
        let mut http_parser = mind::parse::Service(PARSE);
        let mut json_parser = ParseService(PARSE);
        llm::count_tokens(
            conn.as_mut(),
            &url,
            wf,
            &resolved.version,
            secret.as_ref(),
            &req,
            &mut http_parser,
            &mut json_parser,
            None,
        )
        .map_err(|e| map_llm_error(e, deadline))?
    } else {
        llm::estimate_request_tokens(&req)
    };

    match tc.source {
        TokenCountSource::ProviderExact => {
            mind::println!("ASK: model={} input_tokens={} source=provider-exact", resolved.model, tc.input_tokens);
        }
        TokenCountSource::Estimated => {
            mind::println!(
                "ASK: model={} input_tokens={} source=estimated (provider exposes no token-count endpoint, MC-12.3)",
                resolved.model,
                tc.input_tokens
            );
        }
    }
    Ok(())
}

fn map_llm_error(err: llm::Error, deadline: usize) -> Fail {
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

fn run_query(q: &AskQuery) -> Result<(), Fail> {
    let resolved = resolve_call(q, true)?;
    let wf = match resolved.kind {
        ProviderKind::Nnd => {
            let (st, loaded) = query_local_nnd()?;
            return Err(Fail(EXIT_CONFIG, llm::honest_generative_refusal(&st, &loaded, &resolved.model)));
        }
        ProviderKind::Remote(wf) => wf,
    };
    // Enforce isolated parsing (MC-11.11): refuse to talk to external servers without the parser service.
    if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_SECURITY_REFUSED,
            "NO PARSER SERVICE IN SLOT_PARSE: REFUSING TO PARSE EXTERNAL PROVIDER RESPONSES IN-PROCESS (MC-11.11)".into(),
        ));
    }
    let prompt_text = read_prompt(q.prompt.as_deref())?;
    let secret = match resolved.key_name.as_deref() {
        Some(name) => Some(read_secret_key(name)?),
        None => None,
    };

    let mut req = Request::new(&resolved.model, resolved.max_tokens, vec![Message::user_text(prompt_text)]);
    if let Some(sys) = &q.system {
        if !sys.is_empty() {
            req.system.push(SystemBlock::new(sys.clone()));
        }
    }

    let deadline = now().saturating_add(q.max_time_secs as usize * 1000);
    let url = check_https_url(&resolved.url)?;
    let mut http_parser = mind::parse::Service(PARSE);
    let mut json_parser = ParseService(PARSE);
    let mut conn: Option<Box<Connection<TlsLink>>> = None;

    let mut attempt = 0u32;
    let turn = loop {
        if now() >= deadline {
            return Err(Fail(EXIT_TIMEOUT, "THE TIME IS UP (--max-time)".into()));
        }
        if conn.as_ref().is_none_or(|c| !c.open()) {
            conn = Some(connect_https(&url, deadline, q.quiet)?);
        }
        let mut printed_any = false;
        let mut ended_newline = false;
        let result = llm::stream_turn(
            conn.as_deref_mut().unwrap(),
            &url,
            wf,
            &resolved.version,
            secret.as_ref(),
            &req,
            &mut http_parser,
            &mut json_parser,
            None,
            &mut |ev| {
                if let StreamEvent::TextDelta(piece) = ev {
                    if !piece.is_empty() {
                        printed_any = true;
                        ended_newline = piece.ends_with('\n');
                        mind::print!("{}", piece);
                    }
                }
            },
        );
        match result {
            Ok(turn) => {
                if printed_any && !ended_newline {
                    mind::println!();
                }
                break turn;
            }
            // Never retry once deltas have already streamed to output (MC-6.6).
            Err(llm::Error::Api(api)) if !printed_any && api.class.is_retryable() && attempt < q.retries => {
                let backoff_secs = api.retry_after_secs.unwrap_or(1u64 << attempt.min(4)).max(1);
                let wait_ms = (backoff_secs.saturating_mul(1000) as usize).min(deadline.saturating_sub(now()));
                if wait_ms == 0 || now() + wait_ms >= deadline {
                    return Err(Fail(EXIT_API_ERROR, format!("{}", llm::Error::Api(api))));
                }
                if !q.quiet {
                    mind::println!("ASK: HTTP {} ({:?}), RETRYING IN {} S...", api.status, api.class, (wait_ms + 999) / 1000);
                }
                mind::time::sleep(wait_ms);
                attempt += 1;
            }
            Err(err) => {
                if printed_any && !ended_newline {
                    mind::println!();
                }
                return Err(map_llm_error(err, deadline));
            }
        }
    };

    if !q.quiet {
        let shown_model = if turn.model.is_empty() { resolved.model.as_str() } else { turn.model.as_str() };
        let mut status = format!(
            "ASK: model={} stop={} in={} out={}",
            shown_model,
            turn.stop_reason.as_str(),
            turn.usage.input_tokens,
            turn.usage.output_tokens
        );
        if turn.usage.cache_read_input_tokens > 0 {
            status.push_str(&format!(" cache_read={}", turn.usage.cache_read_input_tokens));
        }
        if turn.usage.cache_creation_input_tokens > 0 {
            status.push_str(&format!(" cache_write={}", turn.usage.cache_creation_input_tokens));
        }
        mind::println!("{}", status);
    }

    if turn.stop_reason == StopReason::Refusal {
        return Err(Fail(EXIT_MODEL_REFUSAL, "THE MODEL REFUSED THE REQUEST".into()));
    }
    Ok(())
}

fn dispatch(cmd: Command) -> Result<(), Fail> {
    match cmd {
        Command::KeySet { name } => {
            drop_nn_cap();
            key_set(&name)
        }
        Command::KeyList => {
            drop_nn_cap();
            key_list()
        }
        Command::KeyDelete { name } => {
            drop_nn_cap();
            key_delete(&name)
        }
        Command::ConfigSet(cs) => {
            drop_nn_cap();
            config_set(cs)
        }
        Command::ConfigDefault { name } => {
            drop_nn_cap();
            config_default(&name)
        }
        Command::ConfigRemove { name } => {
            drop_nn_cap();
            config_remove(&name)
        }
        Command::ConfigShow => {
            drop_nn_cap();
            config_show()
        }
        Command::Models(q) => run_models(&q),
        Command::Count(q) => run_count(&q),
        Command::Query(q) => run_query(&q),
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!(
        "ask — one question to a language model over HTTPS (or local nnd status), the answer streamed (260-AGT-0002, 260-AGT-0004).\n\
         Usage:\n\
           ask key set <name>               store an API key in keystore (typed with no echo, or piped on stdin)\n\
           ask key list | delete <name>     list secret names (never values) or delete one\n\
           ask config set <profile> --format <anthropic|openai-chat|openai-responses|gemini|nnd> \\\n\
               [--url <https://...>] [--model <model>] [--key <name|none>] [--version <ver>] [--max-tokens <n>] [--default]\n\
           ask config show | default <profile> | remove <profile>\n\
           ask models [-p PROFILE] [-f FORMAT] [-u URL] [-k KEY_NAME] [MODEL_ID]\n\
           ask count [-p PROFILE] [-m MODEL] [-u URL] [-f FORMAT] [-k KEY_NAME] [-s SYSTEM] [PROMPT...]\n\
           ask [-p PROFILE] [-m MODEL] [-u URL] [-f FORMAT] [-k KEY_NAME] [-s SYSTEM] [-q] [PROMPT...]\n\
         Prompts come from arguments, piped text input, or both. API keys are never accepted on the command line (MC-10.3, MC-11.9).\n\
         Remote calls use HTTPS only (BADGE_TLS_NO_DEVICE, MC-11.6) and the isolated parser service (MC-11.11)."
    );
    let code = match config::split_words(mind::process::args_str()) {
        Err(why) => {
            mind::println!("ASK: {} (help ask)", why);
            EXIT_USAGE
        }
        Ok(words) => match config::parse_command(&words) {
            Err((code, why)) => {
                mind::println!("ASK: {}", why);
                code
            }
            Ok(cmd) => match dispatch(cmd) {
                Ok(()) => EXIT_OK,
                Err(Fail(code, why)) => {
                    mind::println!("ASK: {}", why);
                    code
                }
            },
        },
    };
    mind::process::exit_with(code as u32)
}
