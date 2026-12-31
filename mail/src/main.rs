#![no_std]
#![no_main]
// mail (261-COM-0005; issues/261-mail-client.md): MIND Core console electronic mail client over implicit-TLS IMAP4rev2
// (RFC 9051) and message submission (RFC 6409 / RFC 8314).
//
// Authority (MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11):
// - flow grants for the configured IMAP and submission hosts and ports alone (SLOT_NETWORK);
// - the launcher's TLS 1.3 client badged BADGE_TLS_NO_DEVICE (SLOT_TLS), verified against tlsroots.pem or SPKI pin;
// - an isolated per-session `parse --session` helper (SLOT_PARSE / Endpoint::LOADER, STAT CAPS=1, parse.wit 5.3,
//   MC-11.11) for all untrusted IMAP4rev2 server responses, RFC 5322 / MIME structures & decoded parts, and HTML
//   documents;
// - its own directory (SLOT_OWN, 000-KRN-0170) for account configuration and bounded envelope/message cache;
// - its own secrets in keystore (SLOT_SECRETS, 000-NET-0045) for passwords or OAuth2 tokens, read via --password-file,
//   --token-file, or no-echo shell::secret_line (never on argv) and wiped in memory immediately after AUTHENTICATE;
// - user file write capability (SLOT_FILE) activated only when --save-attachments writes into ram: or data/.
extern crate alloc;

mod cli;
#[allow(dead_code)]
#[path = "tui.rs"]
mod ui;

pub use mind::{font16, keys, tui};

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cli::{
    AccountConfig, CliAuth, Command, FlagChange, ServerEndpoint, EXIT_CERT, EXIT_DENIED, EXIT_NET, EXIT_SERVER,
    EXIT_STATE, EXIT_USAGE, OK, STAGE1_DISCLAIMER, USAGE,
};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK, SLOT_PARSE, SLOT_SECRETS, SLOT_SHELL, SLOT_TLS, SLOT_WINDOW,
    SYSCALL_EXIT,
};
use mind::fs::File;
use mind::html;
use mind::idl::codec::List;
use mind::idl::{keystore, shell, socket};
use mind::ipc::Endpoint;
use mind::mail::{
    self, AuthMethod, ImapEnvelope, ImapResponse, ImapStatus, ImapUntagged, SmtpCapabilities, SmtpReply, SmtpStream,
    DEFAULT_MAX_SMTP_FRAME,
};
use mind::mime::{self, Address, OutgoingAttachment, OutgoingMail};
use mind::tls;

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_NETWORK
        | REQUEST_TLS
        | REQUEST_PARSE
        | REQUEST_SECRETS
        | REQUEST_OWN
        | REQUEST_FILES
        | REQUEST_SECRET_LINE
        | REQUEST_WINDOW
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);

const CONNECT_MS: u32 = 10_000;
const IO_IDLE_MS: usize = 20_000;
const MAX_STDIN_BODY: usize = 256 * 1024;
const MAX_ATTACH_BYTES: usize = 4 * 1024 * 1024;
const CACHE_MAX: usize = 16 * 1024;

struct Fail(i32, String);

fn now_ms() -> usize {
    mind::time::uptime_ms()
}

fn unix_now_utc() -> u64 {
    // 2000-01-01T00:00:00Z is 946_684_800 Unix seconds.
    mind::rtc::local_now_in(mind::rtc::Zone::UTC)
        .map(|(days, secs)| 946_684_800u64 + days as u64 * 86_400 + secs as u64)
        .unwrap_or(1_767_225_600)
}

fn wipe_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe { core::ptr::write_volatile(b, 0) };
    }
}

fn wipe_string(mut s: String) {
    // Safety: overwriting bytes with ASCII 0 before dropping the String buffer.
    unsafe {
        let bytes = s.as_bytes_mut();
        wipe_bytes(bytes);
    }
    drop(s);
}

fn to_auth_method(a: CliAuth) -> AuthMethod {
    match a {
        CliAuth::Plain => AuthMethod::Plain,
        CliAuth::XOAuth2 => AuthMethod::XOAuth2,
        CliAuth::OAuthBearer => AuthMethod::OAuthBearer,
    }
}

fn secret_slot_name(account: &str) -> String {
    format!("m.{account}")
}

struct TlsPipe {
    session: u32,
}

impl TlsPipe {
    fn connect(ep: &ServerEndpoint, pin: Option<&[u8; 32]>) -> Result<Self, Fail> {
        let ip = resolve_host(&ep.host, ep.address, ep.port)?;
        let session = open_tls_session(&ep.host, ip, ep.port, pin)?;
        Ok(Self { session })
    }

    fn send_all(&mut self, data: &[u8]) -> Result<(), Fail> {
        let (mut sent, until) = (0usize, now_ms() + IO_IDLE_MS);
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            let n = match tls::send(TLS, self.session, &data[sent..end]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(tls::Error::Again)) => 0,
                other => {
                    return Err(Fail(
                        EXIT_NET,
                        format!("TLS send failed ({:?})", other.map_err(|_| ())),
                    ))
                }
            };
            if n == 0 {
                if now_ms() >= until {
                    return Err(Fail(EXIT_NET, String::from("TLS send timed out")));
                }
                mind::time::sleep(5);
            }
            sent += n;
        }
        Ok(())
    }

    fn recv_some(&mut self, out: &mut [u8]) -> Result<usize, Fail> {
        let (until, cap) = (now_ms() + IO_IDLE_MS, out.len().min(4096));
        loop {
            match tls::receive(TLS, self.session, cap as u32, &mut out[..cap]) {
                Ok(Ok(n)) if n > 0 => return Ok(n as usize),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {}
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                other => {
                    return Err(Fail(
                        EXIT_NET,
                        format!("TLS receive failed ({:?})", other.map_err(|_| ())),
                    ))
                }
            }
            if now_ms() >= until {
                return Err(Fail(EXIT_NET, String::from("TLS receive timed out")));
            }
            mind::time::sleep(5);
        }
    }
}

impl Drop for TlsPipe {
    fn drop(&mut self) {
        let _ = tls::close(TLS, self.session);
    }
}

fn resolve_host(host: &str, address: Option<u32>, port: u16) -> Result<u32, Fail> {
    if let Some(ip) = address {
        return Ok(ip);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(ip)) => Ok(ip),
        Ok(Err(socket::Error::Denied)) => Err(Fail(
            EXIT_DENIED,
            format!("{host}:{port}: refused by the network policy (no flow grant for mail, MC-11.6)"),
        )),
        Ok(Err(e)) => Err(Fail(EXIT_NET, format!("{host}: DNS resolution failed ({e:?})"))),
        Err(_) => Err(Fail(
            EXIT_DENIED,
            format!("{host}:{port}: no network capability granted (MC-11.6)"),
        )),
    }
}

fn open_tls_session(host: &str, address: u32, port: u16, pin: Option<&[u8; 32]>) -> Result<u32, Fail> {
    let session = match tls::attach(TLS, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(tls::Error::Denied)) => {
            return Err(Fail(
                EXIT_DENIED,
                format!("{host}:{port}: refused by the network policy (no flow grant for mail, MC-11.6)"),
            ))
        }
        Ok(Err(e)) => return Err(Fail(EXIT_NET, format!("TLS attach failed ({e:?})"))),
        Err(_) => return Err(Fail(EXIT_NET, String::from("no TLS client lent by launcher"))),
    };
    let outcome = match pin {
        Some(spki) => {
            let mut pins = List::<tls::Pin, 2>::default();
            let mut digest = List::default();
            for &b in spki {
                digest.push(b);
            }
            pins.push(tls::Pin {
                kind: tls::PinKind::Spki,
                digest,
            });
            tls::connect_pins(TLS, session, host, address, port, pins.as_slice(), CONNECT_MS)
        }
        None => tls::connect(TLS, session, host, address, port, false, CONNECT_MS),
    };
    match outcome {
        Ok(Ok(_)) => Ok(session),
        other => {
            let _ = tls::close(TLS, session);
            match other {
                Ok(Err(tls::Error::Denied)) => Err(Fail(
                    EXIT_DENIED,
                    format!("{host}:{port}: refused by the network policy (no flow grant for mail, MC-11.6)"),
                )),
                Ok(Err(tls::Error::Certificate)) => Err(Fail(
                    EXIT_CERT,
                    format!("{host}:{port}: server TLS certificate or SPKI pin refused"),
                )),
                Ok(Err(tls::Error::Timeout)) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS connect timed out"))),
                Ok(Err(e)) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS failed ({e:?})"))),
                Err(e) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS IPC failed ({e:?})"))),
                Ok(Ok(_)) => unreachable!(),
            }
        }
    }
}

fn ensure_own() -> Result<(), Fail> {
    if mind::fs::own::given() {
        Ok(())
    } else {
        Err(Fail(
            EXIT_STATE,
            String::from("no own data directory: run mail by its program name"),
        ))
    }
}

fn resolve_active_account(override_name: Option<&str>) -> Result<String, Fail> {
    ensure_own()?;
    if let Some(name) = override_name {
        cli::validate_account_label(name).map_err(|e| Fail(EXIT_USAGE, e))?;
        return Ok(String::from(name));
    }
    let mut buf = [0u8; 64];
    let n = mind::fs::own::read("active", &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            String::from("no mail account configured: run 'mail setup <email> --imap ... --smtp ...'"),
        )
    })?;
    let name = core::str::from_utf8(&buf[..n])
        .map_err(|_| Fail(EXIT_STATE, String::from("corrupt active account file")))?
        .trim();
    cli::validate_account_label(name).map_err(|e| Fail(EXIT_STATE, e))?;
    Ok(String::from(name))
}

fn load_config(account: &str) -> Result<AccountConfig, Fail> {
    ensure_own()?;
    let path = format!("{account}.conf");
    let mut buf = [0u8; 2048];
    let n = mind::fs::own::read(&path, &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            format!("account '{account}' is not configured: run 'mail setup' first"),
        )
    })?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_STATE, format!("{path} is not UTF-8")))?;
    cli::decode_account_config(text).map_err(|e| Fail(EXIT_STATE, e))
}

fn save_config(cfg: &AccountConfig) -> Result<(), Fail> {
    ensure_own()?;
    let path = format!("{}.conf", cfg.account);
    mind::fs::own::write(&path, cli::encode_account_config(cfg).as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    mind::fs::own::write("active", cfg.account.as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("active: {e:?}")))
}

/// Reads a secret from `--password-file` / `--token-file` or interactively with no echo via `shell::secret_line`.
fn acquire_secret_input(file_opt: Option<&str>, user: &str, host: &str, out: &mut [u8]) -> Result<usize, Fail> {
    if let Some(path) = file_opt {
        let f = File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
        let n = f
            .read_at(0, out)
            .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
        let mut len = n;
        while len > 0 && matches!(out[len - 1], b'\r' | b'\n') {
            out[len - 1] = 0;
            len -= 1;
        }
        if len == 0 {
            return Err(Fail(EXIT_USAGE, format!("{path}: secret file is empty")));
        }
        return Ok(len);
    }

    if mind::dev::cap_info(SLOT_SHELL).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_USAGE,
            String::from(
                "no console secret line available (running in a script): supply --password-file <path> or --token-file <path>",
            ),
        ));
    }
    let mut prompt = format!("SECRET FOR {user} AT {host}");
    let mut cut = prompt.len().min(80);
    while !prompt.is_char_boundary(cut) {
        cut -= 1;
    }
    prompt.truncate(cut);
    match shell::secret_line(Endpoint(SLOT_SHELL), &prompt, out) {
        Ok(Ok(n)) if n > 0 => Ok(n),
        Ok(Ok(_)) => Err(Fail(EXIT_USAGE, String::from("empty secret entered"))),
        Ok(Err(shell::Error::Declined)) => Err(Fail(EXIT_USAGE, String::from("secret prompt declined (Esc)"))),
        Ok(Err(e)) => Err(Fail(EXIT_STATE, format!("shell secret prompt failed ({e:?})"))),
        Err(e) => Err(Fail(EXIT_STATE, format!("shell secret IPC failed ({e:?})"))),
    }
}

/// Builds a SASL base64 credential from `secret_bytes`, immediately wiping the caller's plaintext secret buffer.
fn build_sasl_from_secret(
    auth: CliAuth,
    login: &str,
    host: &str,
    port: u16,
    secret_bytes: &mut [u8],
    secret_len: usize,
) -> Result<String, Fail> {
    let res = match auth {
        CliAuth::Plain => mail::sasl_plain(login, &secret_bytes[..secret_len]),
        CliAuth::XOAuth2 => match core::str::from_utf8(&secret_bytes[..secret_len]) {
            Ok(tok) => mail::sasl_xoauth2(login, tok),
            Err(_) => Err(mail::MailError::InvalidArgument("OAuth2 token is not UTF-8")),
        },
        CliAuth::OAuthBearer => match core::str::from_utf8(&secret_bytes[..secret_len]) {
            Ok(tok) => mail::sasl_oauthbearer(login, host, port, tok),
            Err(_) => Err(mail::MailError::InvalidArgument("OAuth2 token is not UTF-8")),
        },
    };
    wipe_bytes(secret_bytes);
    res.map_err(|e| Fail(EXIT_USAGE, format!("credential encoding failed ({e:?})")))
}

fn load_sasl_from_keystore(cfg: &AccountConfig, host: &str, port: u16) -> Result<String, Fail> {
    let slot = secret_slot_name(&cfg.account);
    let mut raw = [0u8; 1024];
    let n = match keystore::secret_get(SECRETS, &slot, &mut raw) {
        Ok(Ok(n)) if n > 0 => n as usize,
        Ok(Err(keystore::Error::Missing)) => {
            return Err(Fail(
                EXIT_STATE,
                format!("no credential for '{}' in keystore: run 'mail setup' first", cfg.account),
            ))
        }
        other => {
            wipe_bytes(&mut raw);
            return Err(Fail(
                EXIT_STATE,
                format!("keystore refused credential read ({:?})", other.map_err(|_| ())),
            ));
        }
    };
    build_sasl_from_secret(cfg.auth, &cfg.login, host, port, &mut raw, n)
}

fn start_parse_session() -> Result<mind::parse::Session, Fail> {
    if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_DENIED,
            String::from("no parser capability granted (MC-11.11)"),
        ));
    }
    mind::parse::Session::own(Endpoint::LOADER).map_err(|e| {
        Fail(
            EXIT_STATE,
            format!("isolated parse --session helper unavailable ({e:?}, MC-11.11)"),
        )
    })
}

// ============================================================================
// IMAP4rev2 client session (framed & parsed out-of-process in `parse --session`)
// ============================================================================

struct ImapSession<'p> {
    pipe: TlsPipe,
    parser: &'p mut mind::parse::Session,
    queue: Vec<ImapResponse>,
    tag_seq: u32,
}

impl<'p> ImapSession<'p> {
    #[inline(never)]
    fn connect_authenticated(
        cfg: &AccountConfig,
        sasl_b64: String,
        parser: &'p mut mind::parse::Session,
    ) -> Result<Self, Fail> {
        if let Err(e) = parser.imap_reset() {
            wipe_string(sasl_b64);
            return Err(Fail(
                EXIT_STATE,
                format!("parse session IMAP reset failed ({e:?}, MC-11.11)"),
            ));
        }
        let ep = ServerEndpoint {
            host: cfg.imap_host.clone(),
            address: cfg.imap_address,
            port: cfg.imap_port,
        };
        let pipe = match TlsPipe::connect(&ep, cfg.imap_pin.as_ref()) {
            Ok(p) => p,
            Err(e) => {
                wipe_string(sasl_b64);
                return Err(e);
            }
        };
        let mut sess = Self {
            pipe,
            parser,
            queue: Vec::new(),
            tag_seq: 0,
        };

        // Read greeting (`* OK` or `* PREAUTH`).
        let greeting = sess.next_response()?;
        let preauth = match greeting {
            ImapResponse::Untagged(ImapUntagged::Status {
                status: ImapStatus::Ok, ..
            }) => false,
            ImapResponse::Untagged(ImapUntagged::Status {
                status: ImapStatus::PreAuth,
                ..
            }) => true,
            ImapResponse::Untagged(ImapUntagged::Status {
                status: ImapStatus::Bye,
                text,
                ..
            }) => {
                wipe_string(sasl_b64);
                return Err(Fail(EXIT_SERVER, format!("IMAP server closed greeting: {text}")));
            }
            _ => false,
        };

        if preauth {
            wipe_string(sasl_b64);
            return Ok(sess);
        }

        // Two-step AUTHENTICATE <MECH> works identically on IMAP4rev2 and IMAP4rev1 servers with or without SASL-IR.
        let tag = sess.next_tag();
        let cmd = mail::imap_authenticate(&tag, to_auth_method(cfg.auth), None)
            .map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
        if let Err(e) = sess.pipe.send_all(cmd.as_bytes()) {
            wipe_string(sasl_b64);
            return Err(e);
        }

        loop {
            match sess.next_response() {
                Ok(ImapResponse::Continuation(_)) => {
                    let mut line = Vec::with_capacity(sasl_b64.len() + 2);
                    line.extend_from_slice(sasl_b64.as_bytes());
                    line.extend_from_slice(b"\r\n");
                    wipe_string(sasl_b64);
                    let res = sess.pipe.send_all(&line);
                    wipe_bytes(&mut line);
                    res?;
                    break;
                }
                Ok(ImapResponse::Tagged {
                    tag: rtag,
                    status,
                    text,
                    ..
                }) if rtag == tag => {
                    wipe_string(sasl_b64);
                    if status == ImapStatus::Ok {
                        return Ok(sess);
                    }
                    return Err(Fail(EXIT_SERVER, format!("IMAP AUTHENTICATE refused: {text}")));
                }
                Ok(_) => {}
                Err(e) => {
                    wipe_string(sasl_b64);
                    return Err(e);
                }
            }
        }

        // Wait for tagged completion of AUTHENTICATE (responding with empty `\r\n` if server sends an OAuth error `+`).
        loop {
            match sess.next_response()? {
                ImapResponse::Continuation(_) => {
                    sess.pipe.send_all(b"\r\n")?;
                }
                ImapResponse::Tagged {
                    tag: rtag,
                    status,
                    text,
                    ..
                } if rtag == tag => {
                    if status == ImapStatus::Ok {
                        return Ok(sess);
                    }
                    return Err(Fail(EXIT_SERVER, format!("IMAP login refused: {text}")));
                }
                _ => {}
            }
        }
    }

    fn next_tag(&mut self) -> String {
        self.tag_seq += 1;
        format!("a{:03}", self.tag_seq)
    }

    fn next_response(&mut self) -> Result<ImapResponse, Fail> {
        let mut buf = alloc::vec![0u8; 4096];
        loop {
            if !self.queue.is_empty() {
                return Ok(self.queue.remove(0));
            }
            let n = self.pipe.recv_some(&mut buf)?;
            if n == 0 {
                return Err(Fail(EXIT_NET, String::from("IMAP server closed connection unexpectedly")));
            }
            let batch = self
                .parser
                .imap_feed_and_drain(&buf[..n])
                .map_err(|e| Fail(EXIT_NET, format!("malformed IMAP frame ({e:?}, MC-11.11)")))?;
            self.queue.extend(batch);
        }
    }

    fn run_command(&mut self, tag: &str, cmd: &str) -> Result<Vec<ImapUntagged>, Fail> {
        self.pipe.send_all(cmd.as_bytes())?;
        let mut untagged = Vec::new();
        loop {
            match self.next_response()? {
                ImapResponse::Untagged(u) => untagged.push(u),
                ImapResponse::Tagged {
                    tag: rtag,
                    status,
                    text,
                    ..
                } if rtag == tag => {
                    if status == ImapStatus::Ok {
                        return Ok(untagged);
                    }
                    return Err(Fail(EXIT_SERVER, format!("IMAP refused ({status:?}): {text}")));
                }
                _ => {}
            }
        }
    }

    fn append_message(&mut self, folder: &str, raw_msg: &[u8]) -> Result<(), Fail> {
        self.append_message_with_flags(folder, &["\\Seen"], raw_msg)
    }

    fn append_message_with_flags(&mut self, folder: &str, flags: &[&str], raw_msg: &[u8]) -> Result<(), Fail> {
        let tag = self.next_tag();
        let head = mail::imap_append_start(&tag, folder, flags, raw_msg.len())
            .map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
        self.pipe.send_all(head.as_bytes())?;
        loop {
            match self.next_response()? {
                ImapResponse::Continuation(_) => break,
                ImapResponse::Tagged {
                    tag: rtag,
                    status,
                    text,
                    ..
                } if rtag == tag => {
                    return Err(Fail(EXIT_SERVER, format!("IMAP APPEND refused ({status:?}): {text}")));
                }
                _ => {}
            }
        }
        self.pipe.send_all(raw_msg)?;
        self.pipe.send_all(b"\r\n")?;
        loop {
            match self.next_response()? {
                ImapResponse::Tagged {
                    tag: rtag,
                    status,
                    text,
                    ..
                } if rtag == tag => {
                    if status == ImapStatus::Ok {
                        return Ok(());
                    }
                    return Err(Fail(EXIT_SERVER, format!("IMAP APPEND failed ({status:?}): {text}")));
                }
                _ => {}
            }
        }
    }

    fn logout(mut self) {
        let tag = self.next_tag();
        if let Ok(cmd) = mail::imap_logout(&tag) {
            let _ = self.pipe.send_all(cmd.as_bytes());
        }
    }
}

// ============================================================================
// RFC 6409 SMTP Submission over implicit TLS
// ============================================================================

struct SmtpSession {
    pipe: TlsPipe,
    stream: Box<SmtpStream>,
    queue: Vec<SmtpReply>,
}

impl SmtpSession {
    #[inline(never)]
    fn submit_message(cfg: &AccountConfig, sasl_b64: String, recipients: &[String], raw_msg: &[u8]) -> Result<(), Fail> {
        let ep = ServerEndpoint {
            host: cfg.smtp_host.clone(),
            address: cfg.smtp_address,
            port: cfg.smtp_port,
        };
        let pipe = TlsPipe::connect(&ep, cfg.smtp_pin.as_ref())?;
        let mut sess = Self {
            pipe,
            stream: Box::new(SmtpStream::new(DEFAULT_MAX_SMTP_FRAME)),
            queue: Vec::new(),
        };

        let greeting = match sess.next_reply() {
            Ok(r) => r,
            Err(e) => {
                wipe_string(sasl_b64);
                return Err(e);
            }
        };
        if !greeting.is_positive_completion() {
            wipe_string(sasl_b64);
            return Err(Fail(EXIT_SERVER, greeting.summary()));
        }

        let ehlo = mail::smtp_ehlo("mind.local").map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
        sess.pipe.send_all(ehlo.as_bytes())?;
        let ehlo_reply = match sess.next_reply() {
            Ok(r) => r,
            Err(e) => {
                wipe_string(sasl_b64);
                return Err(e);
            }
        };
        if !ehlo_reply.is_positive_completion() {
            wipe_string(sasl_b64);
            return Err(Fail(EXIT_SERVER, ehlo_reply.summary()));
        }
        let caps = SmtpCapabilities::from_ehlo(&ehlo_reply);
        if let Some(max_sz) = caps.max_size {
            if raw_msg.len() as u64 > max_sz {
                wipe_string(sasl_b64);
                return Err(Fail(
                    EXIT_USAGE,
                    format!("message ({} bytes) exceeds server SIZE limit ({max_sz} bytes)", raw_msg.len()),
                ));
            }
        }

        // Authenticate and immediately wipe SASL base64 string.
        let auth_cmd = match mail::smtp_auth(to_auth_method(cfg.auth), Some(&sasl_b64)) {
            Ok(c) => c,
            Err(e) => {
                wipe_string(sasl_b64);
                return Err(Fail(EXIT_USAGE, format!("{e:?}")));
            }
        };
        wipe_string(sasl_b64);
        let mut auth_bytes = auth_cmd.into_bytes();
        let send_res = sess.pipe.send_all(&auth_bytes);
        wipe_bytes(&mut auth_bytes);
        send_res?;

        let mut auth_reply = sess.next_reply()?;
        if auth_reply.is_positive_intermediate() {
            sess.pipe.send_all(b"\r\n")?;
            auth_reply = sess.next_reply()?;
        }
        if !auth_reply.is_positive_completion() {
            return Err(Fail(EXIT_SERVER, format!("SMTP AUTH refused: {}", auth_reply.summary())));
        }

        let size_arg = caps.max_size.map(|_| raw_msg.len());
        let mail_from = mail::smtp_mail_from(&cfg.email, size_arg).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
        sess.pipe.send_all(mail_from.as_bytes())?;
        let mf_reply = sess.next_reply()?;
        if !mf_reply.is_positive_completion() {
            return Err(Fail(EXIT_SERVER, mf_reply.summary()));
        }

        for rcpt in recipients {
            let cmd = mail::smtp_rcpt_to(rcpt).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
            sess.pipe.send_all(cmd.as_bytes())?;
            let r = sess.next_reply()?;
            if !r.is_positive_completion() {
                return Err(Fail(EXIT_SERVER, format!("RCPT TO <{rcpt}> refused: {}", r.summary())));
            }
        }

        sess.pipe.send_all(mail::smtp_data().as_bytes())?;
        let data_reply = sess.next_reply()?;
        if !data_reply.is_positive_intermediate() {
            return Err(Fail(EXIT_SERVER, data_reply.summary()));
        }

        let stuffed = mail::smtp_dot_stuff(raw_msg);
        sess.pipe.send_all(&stuffed)?;
        let done_reply = sess.next_reply()?;
        if !done_reply.is_positive_completion() {
            return Err(Fail(EXIT_SERVER, done_reply.summary()));
        }

        let _ = sess.pipe.send_all(mail::smtp_quit().as_bytes());
        Ok(())
    }

    fn next_reply(&mut self) -> Result<SmtpReply, Fail> {
        let mut buf = [0u8; 2048];
        loop {
            if !self.queue.is_empty() {
                return Ok(self.queue.remove(0));
            }
            let n = self.pipe.recv_some(&mut buf)?;
            if n == 0 {
                return Err(Fail(EXIT_NET, String::from("SMTP server closed connection unexpectedly")));
            }
            let batch = self
                .stream
                .feed(&buf[..n])
                .map_err(|e| Fail(EXIT_NET, format!("malformed SMTP reply ({e:?})")))?;
            self.queue.extend(batch);
        }
    }
}

// ============================================================================
// Subcommand implementations
// ============================================================================

#[inline(never)]
fn cmd_setup(
    account_override: Option<&str>,
    email: String,
    display_name: String,
    login: Option<String>,
    auth: CliAuth,
    imap: ServerEndpoint,
    smtp: ServerEndpoint,
    secret_file: Option<String>,
    sent_folder: String,
    imap_pin: Option<[u8; 32]>,
    smtp_pin: Option<[u8; 32]>,
) -> Result<(), Fail> {
    ensure_own()?;
    if !mime::is_valid_email_addr(&email) {
        return Err(Fail(EXIT_USAGE, format!("invalid email address '{email}'")));
    }
    let account = match account_override {
        Some(a) => {
            cli::validate_account_label(a).map_err(|e| Fail(EXIT_USAGE, e))?;
            String::from(a)
        }
        None => cli::default_account_from_email(&email),
    };
    let login_user = login.unwrap_or_else(|| email.clone());

    let mut secret_buf = [0u8; 1024];
    let secret_len = acquire_secret_input(secret_file.as_deref(), &login_user, &imap.host, &mut secret_buf)?;

    let cfg = AccountConfig {
        account: account.clone(),
        email,
        display_name,
        login: login_user,
        auth,
        imap_host: imap.host.clone(),
        imap_address: imap.address,
        imap_port: imap.port,
        imap_pin,
        smtp_host: smtp.host,
        smtp_address: smtp.address,
        smtp_port: smtp.port,
        smtp_pin,
        sent_folder,
    };

    // Build SASL from a copy so we can verify IMAP authentication over implicit TLS before saving config, then store
    // the secret in keystore and wipe every copy.
    let mut copy_for_verify = [0u8; 1024];
    copy_for_verify[..secret_len].copy_from_slice(&secret_buf[..secret_len]);
    let sasl = match build_sasl_from_secret(
        cfg.auth,
        &cfg.login,
        &cfg.imap_host,
        cfg.imap_port,
        &mut copy_for_verify,
        secret_len,
    ) {
        Ok(s) => s,
        Err(e) => {
            wipe_bytes(&mut secret_buf);
            return Err(e);
        }
    };

    let mut parser = match start_parse_session() {
        Ok(p) => p,
        Err(e) => {
            wipe_string(sasl);
            wipe_bytes(&mut secret_buf);
            return Err(e);
        }
    };
    let verify_res = ImapSession::connect_authenticated(&cfg, sasl, &mut parser);
    match verify_res {
        Ok(sess) => sess.logout(),
        Err(e) => {
            wipe_bytes(&mut secret_buf);
            return Err(e);
        }
    }

    let slot = secret_slot_name(&account);
    let store_res = keystore::secret_put(SECRETS, &slot, &secret_buf[..secret_len]);
    wipe_bytes(&mut secret_buf);
    match store_res {
        Ok(Ok(())) => {}
        other => {
            return Err(Fail(
                EXIT_STATE,
                format!("keystore refused credential store ({:?})", other.map_err(|_| ())),
            ))
        }
    }

    save_config(&cfg)?;
    mind::println!(
        "mail: configured account '{}' ({}) on {}:{} (IMAP) and {}:{} (submission)",
        cfg.account,
        cfg.email,
        cfg.imap_host,
        cfg.imap_port,
        cfg.smtp_host,
        cfg.smtp_port
    );
    mind::println!("mail: {STAGE1_DISCLAIMER}");
    Ok(())
}

fn open_imap_for_account<'p>(
    account_override: Option<&str>,
    parser: &'p mut mind::parse::Session,
) -> Result<(AccountConfig, ImapSession<'p>), Fail> {
    let account = resolve_active_account(account_override)?;
    let cfg = load_config(&account)?;
    let sasl = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port)?;
    let sess = ImapSession::connect_authenticated(&cfg, sasl, parser)?;
    Ok((cfg, sess))
}

#[inline(never)]
fn cmd_folders(account_override: Option<&str>) -> Result<(), Fail> {
    let mut parser = start_parse_session()?;
    let (_cfg, mut sess) = open_imap_for_account(account_override, &mut parser)?;
    let tag = sess.next_tag();
    let cmd = mail::imap_list(&tag, "", "*").map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let items = sess.run_command(&tag, &cmd)?;
    sess.logout();
    let mut count = 0usize;
    for item in items {
        if let ImapUntagged::List { flags, mailbox, .. } = item {
            count += 1;
            if flags.is_empty() {
                mind::println!("{mailbox}");
            } else {
                mind::println!("{mailbox} ({})", flags.join(" "));
            }
        }
    }
    if count == 0 {
        mind::println!("(no folders listed)");
    }
    Ok(())
}

#[inline(never)]
fn cmd_check(account_override: Option<&str>, folder: &str) -> Result<(), Fail> {
    let mut parser = start_parse_session()?;
    let (_cfg, mut sess) = open_imap_for_account(account_override, &mut parser)?;
    let tag = sess.next_tag();
    let cmd = mail::imap_status(&tag, folder).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let items = sess.run_command(&tag, &cmd)?;
    sess.logout();
    let (mut total, mut unseen) = (0u32, 0u32);
    for item in items {
        if let ImapUntagged::MailboxStatus {
            messages,
            unseen: u,
            ..
        } = item
        {
            total = messages.unwrap_or(0);
            unseen = u.unwrap_or(0);
        }
    }
    mind::println!("{}: {} total, {} unseen", html::sanitize_inline(folder), total, unseen);
    Ok(())
}

fn format_flags_badge(flags: &[String]) -> String {
    let seen = flags.iter().any(|f| f.eq_ignore_ascii_case("\\Seen"));
    let flagged = flags.iter().any(|f| f.eq_ignore_ascii_case("\\Flagged"));
    let answered = flags.iter().any(|f| f.eq_ignore_ascii_case("\\Answered"));
    let mut b = String::from("[");
    b.push(if seen { ' ' } else { 'U' });
    if flagged {
        b.push('F');
    }
    if answered {
        b.push('A');
    }
    b.push(']');
    b
}

fn envelope_from_label(env: Option<&ImapEnvelope>) -> String {
    let Some(e) = env else {
        return String::from("(unknown)");
    };
    if let Some(a) = e.from.first() {
        if !a.name.is_empty() {
            format!("{} <{}>", a.name, a.email)
        } else {
            a.email.clone()
        }
    } else {
        String::from("(unknown)")
    }
}

#[inline(never)]
fn cmd_list(account_override: Option<&str>, folder: &str, limit: usize, search: Option<&str>) -> Result<(), Fail> {
    let mut parser = start_parse_session()?;
    let (cfg, mut sess) = open_imap_for_account(account_override, &mut parser)?;
    let sel_tag = sess.next_tag();
    let sel_cmd = mail::imap_select(&sel_tag, folder, true).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let _ = sess.run_command(&sel_tag, &sel_cmd)?;

    let srch_tag = sess.next_tag();
    let srch_cmd = match search {
        Some(q) => mail::imap_uid_search_text(&srch_tag, q),
        None => mail::imap_uid_search_all(&srch_tag),
    }
    .map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let srch_items = sess.run_command(&srch_tag, &srch_cmd)?;

    let mut uids = Vec::new();
    for item in srch_items {
        if let ImapUntagged::Search(list) = item {
            uids.extend(list);
        }
    }
    uids.sort_unstable();
    uids.dedup();
    if uids.is_empty() {
        sess.logout();
        mind::println!("{}: (no matching messages)", html::sanitize_inline(folder));
        return Ok(());
    }

    let start = uids.len().saturating_sub(limit);
    let slice = &uids[start..];
    let uid_set: String = slice
        .iter()
        .map(|u| u.to_string())
        .collect::<Vec<_>>()
        .join(",");

    let f_tag = sess.next_tag();
    let f_cmd = mail::imap_uid_fetch_envelopes(&f_tag, &uid_set).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let f_items = sess.run_command(&f_tag, &f_cmd)?;
    sess.logout();

    let mut cache = String::new();
    for item in f_items {
        if let ImapUntagged::Fetch {
            uid: Some(u),
            flags,
            rfc822_size,
            envelope,
            ..
        } = item
        {
            let badge = format_flags_badge(&flags);
            let from = envelope_from_label(envelope.as_ref());
            let subj = envelope
                .as_ref()
                .map(|e| e.subject.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("(no subject)");
            let sz = rfc822_size.unwrap_or(0);
            let line = format!("UID {u} {badge} {from} — {subj} ({sz} B)");
            mind::println!("{line}");
            if cache.len() + line.len() + 1 <= CACHE_MAX {
                cache.push_str(&line);
                cache.push('\n');
            }
        }
    }
    let _ = mind::fs::own::write(&format!("{}.list", cfg.account), cache.as_bytes());
    Ok(())
}

#[inline(never)]
fn cmd_read(
    account_override: Option<&str>,
    uid: u32,
    folder: &str,
    peek: bool,
    save_dir: Option<&str>,
) -> Result<(), Fail> {
    let mut parser = start_parse_session()?;
    let (cfg, items) = {
        let (cfg, mut sess) = open_imap_for_account(account_override, &mut parser)?;
        let sel_tag = sess.next_tag();
        let sel_cmd = mail::imap_select(&sel_tag, folder, peek).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
        let _ = sess.run_command(&sel_tag, &sel_cmd)?;

        let f_tag = sess.next_tag();
        let f_cmd = mail::imap_uid_fetch_body(&f_tag, uid, peek).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
        let items = sess.run_command(&f_tag, &f_cmd)?;
        sess.logout();
        (cfg, items)
    };

    let mut raw_body = None;
    for item in items {
        if let ImapUntagged::Fetch {
            uid: f_uid,
            body: Some(b),
            ..
        } = item
        {
            if f_uid == Some(uid) || raw_body.is_none() {
                raw_body = Some(b);
            }
        }
    }
    let raw = raw_body.ok_or_else(|| Fail(EXIT_SERVER, format!("UID {uid} not found in {folder}")))?;
    let parsed = parser
        .parse_mime(&raw)
        .map_err(|e| Fail(EXIT_NET, format!("MIME/HTML parse refused ({e:?}, MC-11.11)")))?;
    let helper_pid = parser.pid().unwrap_or(0);

    let fmt_addrs = |list: &[Address]| -> String {
        list.iter().map(Address::display).collect::<Vec<_>>().join(", ")
    };

    let mut rendered = String::new();
    rendered.push_str(&format!("UID: {uid} ({})\n", html::sanitize_inline(folder)));
    if !parsed.from.is_empty() {
        rendered.push_str(&format!("From: {}\n", fmt_addrs(&parsed.from)));
    }
    if !parsed.to.is_empty() {
        rendered.push_str(&format!("To: {}\n", fmt_addrs(&parsed.to)));
    }
    if !parsed.cc.is_empty() {
        rendered.push_str(&format!("Cc: {}\n", fmt_addrs(&parsed.cc)));
    }
    if !parsed.date.is_empty() {
        rendered.push_str(&format!("Date: {}\n", parsed.date));
    }
    rendered.push_str(&format!(
        "Subject: {}\n",
        if parsed.subject.is_empty() {
            "(no subject)"
        } else {
            parsed.subject.as_str()
        }
    ));
    if !parsed.message_id.is_empty() {
        rendered.push_str(&format!("Message-ID: {}\n", parsed.message_id));
    }
    rendered.push_str(&format!(
        "Parser: isolated parse --session helper (PID {helper_pid}, MC-11.11)\n"
    ));
    if parsed.remote_images_blocked > 0 {
        rendered.push_str(&format!(
            "[privacy: {} remote image(s) blocked — never fetched]\n",
            parsed.remote_images_blocked
        ));
    }
    if parsed.body_from_html {
        rendered.push_str("[content: HTML reduced to safe plain text]\n");
    }
    rendered.push('\n');
    rendered.push_str(&parsed.body_text);
    if !rendered.ends_with('\n') {
        rendered.push('\n');
    }

    mind::print!("{rendered}");

    for (idx, att) in parsed.attachments.iter().enumerate() {
        mind::println!(
            "[attachment #{}: {} ({}, {} bytes)]",
            idx + 1,
            att.filename,
            att.media_type,
            att.data.len()
        );
    }

    if let Some(dir) = save_dir {
        if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
            return Err(Fail(
                EXIT_STATE,
                String::from("no writable user file capability granted by launcher for --save-attachments"),
            ));
        }
        mind::fs::use_endpoint(Endpoint(SLOT_FILE));
        for att in &parsed.attachments {
            let safe_name = mime::sanitize_filename(&att.filename);
            let target = if dir == "ram:" {
                format!("ram:{safe_name}")
            } else {
                format!("{}/{safe_name}", dir.trim_end_matches('/'))
            };
            let mut f = File::create(&target).map_err(|e| Fail(EXIT_STATE, format!("{target}: {e:?}")))?;
            f.write_at(0, &att.data)
                .map_err(|e| Fail(EXIT_STATE, format!("{target}: {e:?}")))?;
            let _ = f.flush();
            mind::println!("mail: saved attachment {} ({} bytes)", target, att.data.len());
        }
    }

    let cap = rendered.len().min(CACHE_MAX);
    let mut end = cap;
    while !rendered.is_char_boundary(end) {
        end -= 1;
    }
    let _ = mind::fs::own::write(&format!("{}.last", cfg.account), rendered[..end].as_bytes());
    Ok(())
}

#[inline(never)]
fn cmd_move(account_override: Option<&str>, uid: u32, folder: &str, dest_folder: &str) -> Result<(), Fail> {
    let mut parser = start_parse_session()?;
    let (_cfg, mut sess) = open_imap_for_account(account_override, &mut parser)?;
    let sel_tag = sess.next_tag();
    let sel_cmd = mail::imap_select(&sel_tag, folder, false).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let _ = sess.run_command(&sel_tag, &sel_cmd)?;

    let mv_tag = sess.next_tag();
    let uid_s = uid.to_string();
    let mv_cmd = mail::imap_uid_move(&mv_tag, &uid_s, dest_folder).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let _ = sess.run_command(&mv_tag, &mv_cmd)?;
    sess.logout();
    mind::println!(
        "mail: moved UID {uid} from {} to {}",
        html::sanitize_inline(folder),
        html::sanitize_inline(dest_folder)
    );
    Ok(())
}

#[inline(never)]
fn cmd_flag(account_override: Option<&str>, uid: u32, folder: &str, change: FlagChange) -> Result<(), Fail> {
    let mut parser = start_parse_session()?;
    let (_cfg, mut sess) = open_imap_for_account(account_override, &mut parser)?;
    let sel_tag = sess.next_tag();
    let sel_cmd = mail::imap_select(&sel_tag, folder, false).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let _ = sess.run_command(&sel_tag, &sel_cmd)?;

    let (add, flag) = match change {
        FlagChange::Seen(v) => (v, "\\Seen"),
        FlagChange::Flagged(v) => (v, "\\Flagged"),
    };
    let st_tag = sess.next_tag();
    let uid_s = uid.to_string();
    let st_cmd = mail::imap_uid_store_flags(&st_tag, &uid_s, add, flag).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let _ = sess.run_command(&st_tag, &st_cmd)?;
    sess.logout();
    mind::println!(
        "mail: {} {flag} on UID {uid} in {}",
        if add { "set" } else { "cleared" },
        html::sanitize_inline(folder)
    );
    Ok(())
}

fn read_stdin_text() -> Result<String, Fail> {
    if !mind::io::has_input() {
        return Err(Fail(
            EXIT_USAGE,
            String::from("'-' given for body, but no piped standard input was provided"),
        ));
    }
    let mut data = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let n = mind::io::read(&mut chunk).map_err(|e| Fail(EXIT_STATE, format!("stdin: {e:?}")))?;
        if n == 0 {
            break;
        }
        if data.len() + n > MAX_STDIN_BODY {
            return Err(Fail(
                EXIT_USAGE,
                format!("piped body exceeds {MAX_STDIN_BODY}-byte limit"),
            ));
        }
        data.extend_from_slice(&chunk[..n]);
    }
    let s = core::str::from_utf8(&data).map_err(|_| Fail(EXIT_USAGE, String::from("piped body is not UTF-8")))?;
    Ok(String::from(s))
}

fn read_file_bytes(path: &str, max_bytes: usize) -> Result<Vec<u8>, Fail> {
    let f = File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let size = f.size();
    if size > max_bytes {
        return Err(Fail(
            EXIT_USAGE,
            format!("{path}: file size ({size} B) exceeds {max_bytes}-byte limit"),
        ));
    }
    let mut out = alloc::vec![0u8; size];
    let mut at = 0usize;
    while at < size {
        let n = f
            .read_at(at, &mut out[at..])
            .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
        if n == 0 {
            break;
        }
        at += n;
    }
    out.truncate(at);
    Ok(out)
}

fn guess_media_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "txt" | "log" | "md" => "text/plain",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "csv" => "text/csv",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn parse_recipient_specs(specs: &[String]) -> Result<Vec<Address>, Fail> {
    let mut addrs = Vec::new();
    for raw in specs {
        let parsed = mime::parse_address_list(raw);
        if parsed.is_empty() {
            return Err(Fail(EXIT_USAGE, format!("invalid recipient address '{raw}'")));
        }
        for a in parsed {
            if !mime::is_valid_email_addr(&a.email) {
                return Err(Fail(EXIT_USAGE, format!("invalid recipient address '{}'", a.email)));
            }
            addrs.push(a);
        }
    }
    Ok(addrs)
}

#[inline(never)]
fn cmd_send(
    account_override: Option<&str>,
    to_specs: Vec<String>,
    cc_specs: Vec<String>,
    bcc_specs: Vec<String>,
    subject: String,
    body: Option<String>,
    body_file: Option<String>,
    attach_paths: Vec<String>,
    save_sent: bool,
) -> Result<(), Fail> {
    let account = resolve_active_account(account_override)?;
    let cfg = load_config(&account)?;

    let to = parse_recipient_specs(&to_specs)?;
    let cc = parse_recipient_specs(&cc_specs)?;
    let bcc = parse_recipient_specs(&bcc_specs)?;

    let body_text = match (body.as_deref(), body_file.as_deref()) {
        (Some("-"), None) => read_stdin_text()?,
        (Some(t), None) => String::from(t),
        (None, Some(path)) => {
            let bytes = read_file_bytes(path, MAX_STDIN_BODY)?;
            String::from(
                core::str::from_utf8(&bytes)
                    .map_err(|_| Fail(EXIT_USAGE, format!("{path}: body file is not UTF-8")))?,
            )
        }
        _ => return Err(Fail(EXIT_USAGE, String::from("missing message body"))),
    };

    let mut attachments = Vec::with_capacity(attach_paths.len());
    for path in &attach_paths {
        let data = read_file_bytes(path, MAX_ATTACH_BYTES)?;
        let basename = path.rsplit(['/', ':']).next().unwrap_or(path.as_str());
        attachments.push(OutgoingAttachment {
            filename: mime::sanitize_filename(basename),
            media_type: String::from(guess_media_type(basename)),
            data,
        });
    }

    let mut id_rand = [0u8; 16];
    let mut bnd_rand = [0u8; 16];
    if !mind::random::fill(&mut id_rand) || !mind::random::fill(&mut bnd_rand) {
        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for Message-ID")));
    }
    let message_id = mime::generate_message_id(&id_rand, &cfg.email);
    let date = mime::format_rfc5322_date(unix_now_utc());

    let outgoing = OutgoingMail {
        from: Address {
            name: cfg.display_name.clone(),
            email: cfg.email.clone(),
        },
        to: to.clone(),
        cc: cc.clone(),
        bcc: bcc.clone(),
        subject,
        date,
        message_id: message_id.clone(),
        in_reply_to: None,
        references: Vec::new(),
        body_text,
        attachments,
        boundary_seed: bnd_rand,
    };
    let wire = mime::compose_message(&outgoing).map_err(|e| Fail(EXIT_USAGE, format!("compose failed ({e:?})")))?;

    let mut all_rcpts = Vec::with_capacity(to.len() + cc.len() + bcc.len());
    for a in to.iter().chain(cc.iter()).chain(bcc.iter()) {
        if !all_rcpts.iter().any(|r| r == &a.email) {
            all_rcpts.push(a.email.clone());
        }
    }

    // Submit once over RFC 6409 implicit TLS (never auto-resent on single invocation, MC-6.6).
    let smtp_sasl = load_sasl_from_keystore(&cfg, &cfg.smtp_host, cfg.smtp_port)?;
    SmtpSession::submit_message(&cfg, smtp_sasl, &all_rcpts, &wire)?;

    // Append copy to Sent folder over IMAP unless disabled.
    let mut sent_status = String::from("not saved to Sent (--no-sent)");
    if save_sent && !cfg.sent_folder.is_empty() {
        let mut parser = start_parse_session()?;
        let imap_sasl = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port)?;
        match ImapSession::connect_authenticated(&cfg, imap_sasl, &mut parser) {
            Ok(mut imap) => {
                match imap.append_message(&cfg.sent_folder, &wire) {
                    Ok(()) => sent_status = format!("appended to {}", cfg.sent_folder),
                    Err(Fail(_, why)) => sent_status = format!("Sent APPEND warning: {why}"),
                }
                imap.logout();
            }
            Err(Fail(_, why)) => sent_status = format!("Sent APPEND warning: {why}"),
        }
    }

    mind::println!(
        "mail: sent {} to {} ({})",
        message_id,
        all_rcpts.join(", "),
        sent_status
    );
    Ok(())
}

fn clean_cache_token(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(20)
        .collect()
}

fn env_cache_name(account: &str, folder: &str) -> String {
    format!("{account}.e.{}", clean_cache_token(folder))
}

fn msg_cache_name(account: &str, folder: &str, uid: u32) -> String {
    format!("{account}.m.{}.{uid}", clean_cache_token(folder))
}

fn tui_sync_folders(sess: &mut ImapSession<'_>) -> Result<Vec<ui::FolderEntry>, Fail> {
    let tag = sess.next_tag();
    let cmd = mail::imap_list(&tag, "", "*").map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let items = sess.run_command(&tag, &cmd)?;
    let mut raw_folders: Vec<(String, String)> = Vec::new();
    for item in items {
        if let ImapUntagged::List { flags, mailbox, .. } = item {
            let special = flags
                .iter()
                .find(|f| {
                    matches!(
                        f.to_ascii_lowercase().as_str(),
                        "\\sent" | "\\drafts" | "\\trash" | "\\archive" | "\\junk"
                    )
                })
                .cloned()
                .unwrap_or_default();
            raw_folders.push((mailbox, special));
        }
    }
    if raw_folders.is_empty() {
        raw_folders.push((String::from("INBOX"), String::new()));
    }

    let mut out = Vec::with_capacity(raw_folders.len());
    for (name, special_use) in raw_folders {
        let st_tag = sess.next_tag();
        let (mut total, mut unseen) = (0u32, 0u32);
        if let Ok(st_cmd) = mail::imap_status(&st_tag, &name) {
            if let Ok(st_items) = sess.run_command(&st_tag, &st_cmd) {
                for it in st_items {
                    if let ImapUntagged::MailboxStatus {
                        messages,
                        unseen: u,
                        ..
                    } = it
                    {
                        total = messages.unwrap_or(0);
                        unseen = u.unwrap_or(0);
                    }
                }
            }
        }
        out.push(ui::FolderEntry {
            name,
            special_use,
            total,
            unseen,
        });
    }
    Ok(out)
}

fn tui_sync_envelopes(sess: &mut ImapSession<'_>, account: &str, folder: &str) -> Result<Vec<ui::EnvelopeRow>, Fail> {
    let sel_tag = sess.next_tag();
    let sel_cmd = mail::imap_select(&sel_tag, folder, true).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let _ = sess.run_command(&sel_tag, &sel_cmd)?;

    let srch_tag = sess.next_tag();
    let srch_cmd = mail::imap_uid_search_all(&srch_tag).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let srch_items = sess.run_command(&srch_tag, &srch_cmd)?;

    let mut uids = Vec::new();
    for item in srch_items {
        if let ImapUntagged::Search(list) = item {
            uids.extend(list);
        }
    }
    uids.sort_unstable();
    uids.dedup();
    if uids.is_empty() {
        let _ = mind::fs::own::write(&env_cache_name(account, folder), b"");
        return Ok(Vec::new());
    }

    let start = uids.len().saturating_sub(50);
    let uid_set: String = uids[start..]
        .iter()
        .map(|u| u.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let f_tag = sess.next_tag();
    let f_cmd = mail::imap_uid_fetch_envelopes(&f_tag, &uid_set).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let f_items = sess.run_command(&f_tag, &f_cmd)?;

    let mut rows = Vec::new();
    for item in f_items {
        if let ImapUntagged::Fetch {
            uid: Some(u),
            flags,
            rfc822_size,
            envelope,
            ..
        } = item
        {
            let seen = flags.iter().any(|f| f.eq_ignore_ascii_case("\\Seen"));
            let flagged = flags.iter().any(|f| f.eq_ignore_ascii_case("\\Flagged"));
            let answered = flags.iter().any(|f| f.eq_ignore_ascii_case("\\Answered"));
            let from = envelope_from_label(envelope.as_ref());
            let (subject, date, message_id, in_reply_to) = match envelope.as_ref() {
                Some(e) => (
                    e.subject.clone(),
                    e.date.clone(),
                    e.message_id.clone(),
                    e.in_reply_to.clone(),
                ),
                None => (String::new(), String::new(), String::new(), String::new()),
            };
            rows.push(ui::EnvelopeRow {
                uid: u,
                seen,
                flagged,
                answered,
                from,
                subject,
                date,
                message_id,
                in_reply_to,
                size: rfc822_size.unwrap_or(0),
            });
        }
    }
    rows.sort_by_key(|r| r.uid);
    let _ = mind::fs::own::write(
        &env_cache_name(account, folder),
        ui::encode_envelopes_cache(&rows).as_bytes(),
    );
    Ok(rows)
}

fn load_cached_envelopes(account: &str, folder: &str) -> Vec<ui::EnvelopeRow> {
    let mut buf = alloc::vec![0u8; CACHE_MAX];
    match mind::fs::own::read(&env_cache_name(account, folder), &mut buf) {
        Ok(n) => core::str::from_utf8(&buf[..n])
            .map(ui::decode_envelopes_cache)
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn parse_raw_to_loaded(
    parser: &mut mind::parse::Session,
    folder: &str,
    uid: u32,
    raw: &[u8],
) -> Result<(ui::LoadedMail, Vec<mime::Attachment>), Fail> {
    let parsed = parser
        .parse_mime(raw)
        .map_err(|e| Fail(EXIT_NET, format!("MIME/HTML parse refused ({e:?}, MC-11.11)")))?;
    let fmt_addrs = |list: &[Address]| -> String {
        list.iter().map(Address::display).collect::<Vec<_>>().join(", ")
    };
    let reply_addr = parsed
        .reply_to
        .first()
        .or_else(|| parsed.from.first())
        .map(|a| a.email.clone())
        .unwrap_or_default();
    let att_meta = parsed
        .attachments
        .iter()
        .map(|a| {
            (
                mime::sanitize_filename(&a.filename),
                a.media_type.clone(),
                a.data.len(),
            )
        })
        .collect();
    let loaded = ui::LoadedMail {
        folder: String::from(folder),
        uid,
        from: fmt_addrs(&parsed.from),
        reply_addr,
        to: fmt_addrs(&parsed.to),
        cc: fmt_addrs(&parsed.cc),
        date: parsed.date,
        subject: parsed.subject,
        message_id: parsed.message_id,
        references: parsed.references,
        remote_images_blocked: parsed.remote_images_blocked,
        body_from_html: parsed.body_from_html,
        body_text: parsed.body_text,
        attachments: att_meta,
    };
    Ok((loaded, parsed.attachments))
}

fn tui_fetch_raw_message(
    sess: &mut ImapSession<'_>,
    account: &str,
    folder: &str,
    uid: u32,
) -> Result<Vec<u8>, Fail> {
    let sel_tag = sess.next_tag();
    let sel_cmd = mail::imap_select(&sel_tag, folder, false).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let _ = sess.run_command(&sel_tag, &sel_cmd)?;

    let f_tag = sess.next_tag();
    let f_cmd = mail::imap_uid_fetch_body(&f_tag, uid, false).map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
    let items = sess.run_command(&f_tag, &f_cmd)?;

    let mut raw_body = None;
    for item in items {
        if let ImapUntagged::Fetch {
            uid: f_uid,
            body: Some(b),
            ..
        } = item
        {
            if f_uid == Some(uid) || raw_body.is_none() {
                raw_body = Some(b);
            }
        }
    }
    let raw = raw_body.ok_or_else(|| Fail(EXIT_SERVER, format!("UID {uid} not found in {folder}")))?;
    if raw.len() <= CACHE_MAX {
        let _ = mind::fs::own::write(&msg_cache_name(account, folder, uid), &raw);
    }
    Ok(raw)
}

fn build_draft_wire(cfg: &AccountConfig, draft: &ui::DraftMail) -> Result<(String, Vec<String>, Vec<u8>), Fail> {
    let to_specs: Vec<String> = if draft.to.trim().is_empty() {
        Vec::new()
    } else {
        alloc::vec![draft.to.clone()]
    };
    let cc_specs: Vec<String> = if draft.cc.trim().is_empty() {
        Vec::new()
    } else {
        alloc::vec![draft.cc.clone()]
    };
    let to = parse_recipient_specs(&to_specs)?;
    let cc = parse_recipient_specs(&cc_specs)?;

    let mut attachments = Vec::new();
    let ap = draft.attach_path.trim();
    if !ap.is_empty() {
        let data = read_file_bytes(ap, MAX_ATTACH_BYTES)?;
        let basename = ap.rsplit(['/', ':']).next().unwrap_or(ap);
        attachments.push(OutgoingAttachment {
            filename: mime::sanitize_filename(basename),
            media_type: String::from(guess_media_type(basename)),
            data,
        });
    }

    let mut id_rand = [0u8; 16];
    let mut bnd_rand = [0u8; 16];
    if !mind::random::fill(&mut id_rand) || !mind::random::fill(&mut bnd_rand) {
        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for Message-ID")));
    }
    let message_id = mime::generate_message_id(&id_rand, &cfg.email);
    let date = mime::format_rfc5322_date(unix_now_utc());

    let mut all_rcpts = Vec::with_capacity(to.len() + cc.len());
    for a in to.iter().chain(cc.iter()) {
        if !all_rcpts.iter().any(|r| r == &a.email) {
            all_rcpts.push(a.email.clone());
        }
    }

    let outgoing = OutgoingMail {
        from: Address {
            name: cfg.display_name.clone(),
            email: cfg.email.clone(),
        },
        to,
        cc,
        bcc: Vec::new(),
        subject: draft.subject.clone(),
        date,
        message_id: message_id.clone(),
        in_reply_to: draft.in_reply_to.clone(),
        references: draft.references.clone(),
        body_text: draft.body.clone(),
        attachments,
        boundary_seed: bnd_rand,
    };
    let wire = mime::compose_message(&outgoing).map_err(|e| Fail(EXIT_USAGE, format!("compose failed ({e:?})")))?;
    Ok((message_id, all_rcpts, wire))
}

#[inline(never)]
fn cmd_tui(info: &'static BootInfo, account_override: Option<&str>) -> Result<(), Fail> {
    let account = match resolve_active_account(account_override) {
        Ok(a) => a,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(e);
        }
    };
    let cfg = match load_config(&account) {
        Ok(c) => c,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(e);
        }
    };

    let mut parser = match start_parse_session() {
        Ok(p) => p,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(e);
        }
    };

    if !mind::windowed::requested() {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(
            EXIT_USAGE,
            String::from("mail (TUI) opens a window in wm: start wm, open the shell window (Ctrl+Alt+F5), and run mail there"),
        ));
    }
    let Some(mut term) = tui::Terminal::open(info, "mail") else {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(EXIT_STATE, String::from("window broker gave no window")));
    };
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        mind::println!("mail: no window manager shows its window: start wm, then run mail in the shell's window there (Ctrl+Alt+F5)");
        mind::sys::call(SYSCALL_EXIT, 1, 0);
        unreachable!();
    }

    let label = format!("{} ({}:{})", cfg.email, cfg.imap_host, cfg.imap_port);
    let badge = String::from("Implicit TLS 1.3 | parse --session (MC-11.11) | Stage 1: NO PGP (MC-12.3)");
    let mut screen = ui::MailScreen::new(label, badge);
    let mut current_attachments: Vec<mime::Attachment> = Vec::new();

    let draw = |term: &mut tui::Terminal, screen: &mut ui::MailScreen| {
        let cursor = {
            let mut grid = term.grid();
            screen.draw(&mut grid, &tui::DARK)
        };
        term.set_cursor(cursor);
        term.present();
    };

    screen.status = String::from("Connecting over implicit TLS 1.3 and syncing INBOX…");
    draw(&mut term, &mut screen);

    let refresh_all = |cfg: &AccountConfig,
                       parser: &mut mind::parse::Session,
                       screen: &mut ui::MailScreen,
                       folder: &str,
                       keep_uid: Option<u32>| {
        let sasl = match load_sasl_from_keystore(cfg, &cfg.imap_host, cfg.imap_port) {
            Ok(s) => s,
            Err(Fail(_, why)) => {
                screen.set_envelopes(load_cached_envelopes(&cfg.account, folder), keep_uid);
                screen.status = format!("Offline cache ({why})");
                return;
            }
        };
        match ImapSession::connect_authenticated(cfg, sasl, parser) {
            Ok(mut sess) => {
                if let Ok(folders) = tui_sync_folders(&mut sess) {
                    screen.set_folders(folders, folder);
                }
                match tui_sync_envelopes(&mut sess, &cfg.account, folder) {
                    Ok(envs) => {
                        let count = envs.len();
                        screen.set_envelopes(envs, keep_uid);
                        screen.status = format!("{folder}: {count} message(s) synced");
                    }
                    Err(Fail(_, why)) => {
                        screen.set_envelopes(load_cached_envelopes(&cfg.account, folder), keep_uid);
                        screen.status = format!("Sync error ({why}); showing cached envelopes");
                    }
                }
                sess.logout();
            }
            Err(Fail(_, why)) => {
                screen.set_envelopes(load_cached_envelopes(&cfg.account, folder), keep_uid);
                screen.status = format!("Offline cache ({why})");
            }
        }
    };

    refresh_all(&cfg, &mut parser, &mut screen, "INBOX", None);
    draw(&mut term, &mut screen);

    loop {
        let Some(key) = mind::input::wait_key(400) else {
            if mind::windowed::resize_pending() {
                draw(&mut term, &mut screen);
            }
            continue;
        };
        let action = screen.key(key);
        match action {
            ui::MailAction::None => {}
            ui::MailAction::Quit => return Ok(()),
            ui::MailAction::SelectFolder(folder) => {
                screen.status = format!("Syncing {folder}…");
                draw(&mut term, &mut screen);
                refresh_all(&cfg, &mut parser, &mut screen, &folder, None);
            }
            ui::MailAction::RefreshFolder => {
                let folder = screen.active_folder.clone();
                let keep = screen.selected_envelope().map(|e| e.uid);
                screen.status = format!("Refreshing {folder}…");
                draw(&mut term, &mut screen);
                refresh_all(&cfg, &mut parser, &mut screen, &folder, keep);
            }
            ui::MailAction::OpenMessage { folder, uid } => {
                screen.status = format!("Fetching UID {uid} from {folder}…");
                draw(&mut term, &mut screen);
                let fetched = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port)
                    .and_then(|s| ImapSession::connect_authenticated(&cfg, s, &mut parser))
                    .and_then(|mut sess| {
                        let r = tui_fetch_raw_message(&mut sess, &cfg.account, &folder, uid);
                        let folders = tui_sync_folders(&mut sess).ok();
                        sess.logout();
                        r.map(|raw| (raw, folders))
                    })
                    .and_then(|(raw, folders)| {
                        parse_raw_to_loaded(&mut parser, &folder, uid, &raw).map(|pair| (pair, folders))
                    });
                match fetched {
                    Ok(((loaded, atts), folders_opt)) => {
                        let blocked = loaded.remote_images_blocked;
                        current_attachments = atts;
                        if let Some(folders) = folders_opt {
                            screen.set_folders(folders, &folder);
                        }
                        screen.open_reader(loaded);
                        screen.status = if blocked > 0 {
                            format!("UID {uid}: {blocked} remote image(s) blocked")
                        } else {
                            format!("Viewing UID {uid}")
                        };
                    }
                    Err(Fail(_, why)) => {
                        let mut cbuf = alloc::vec![0u8; CACHE_MAX];
                        if let Ok(n) = mind::fs::own::read(&msg_cache_name(&cfg.account, &folder, uid), &mut cbuf) {
                            match parse_raw_to_loaded(&mut parser, &folder, uid, &cbuf[..n]) {
                                Ok((loaded, atts)) => {
                                    current_attachments = atts;
                                    screen.open_reader(loaded);
                                    screen.status = format!("Viewing cached UID {uid} (offline)");
                                }
                                Err(Fail(_, pwhy)) => screen.status = pwhy,
                            }
                        } else {
                            screen.status = why;
                        }
                    }
                }
            }
            ui::MailAction::StartReply { folder, uid } => {
                screen.status = format!("Loading UID {uid} for reply…");
                draw(&mut term, &mut screen);
                let res = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port)
                    .and_then(|s| ImapSession::connect_authenticated(&cfg, s, &mut parser))
                    .and_then(|mut sess| {
                        let r = tui_fetch_raw_message(&mut sess, &cfg.account, &folder, uid);
                        sess.logout();
                        r
                    })
                    .and_then(|raw| parse_raw_to_loaded(&mut parser, &folder, uid, &raw));
                match res {
                    Ok((loaded, _)) => {
                        let draft = ui::build_reply_draft(&loaded);
                        screen.open_compose(draft, true);
                        screen.status = format!("Replying to UID {uid}");
                    }
                    Err(Fail(_, why)) => screen.status = why,
                }
            }
            ui::MailAction::ToggleFlagged {
                folder,
                uid,
                set_flagged,
            } => {
                screen.status = format!("Updating \\Flagged on UID {uid}…");
                draw(&mut term, &mut screen);
                let flag_res = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port)
                    .and_then(|s| ImapSession::connect_authenticated(&cfg, s, &mut parser))
                    .and_then(|mut sess| {
                        let sel_tag = sess.next_tag();
                        let sel_cmd = mail::imap_select(&sel_tag, &folder, false)
                            .map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
                        let _ = sess.run_command(&sel_tag, &sel_cmd)?;
                        let st_tag = sess.next_tag();
                        let uid_s = uid.to_string();
                        let st_cmd = mail::imap_uid_store_flags(&st_tag, &uid_s, set_flagged, "\\Flagged")
                            .map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
                        let _ = sess.run_command(&st_tag, &st_cmd)?;
                        sess.logout();
                        Ok(())
                    });
                match flag_res {
                    Ok(()) => {
                        refresh_all(&cfg, &mut parser, &mut screen, &folder, Some(uid));
                        screen.status = format!(
                            "{} \\Flagged on UID {uid}",
                            if set_flagged { "Set" } else { "Cleared" }
                        );
                    }
                    Err(Fail(_, why)) => screen.status = why,
                }
            }
            ui::MailAction::MoveMessage {
                folder,
                uid,
                dest_folder,
            } => {
                screen.status = format!("Moving UID {uid} to {dest_folder}…");
                draw(&mut term, &mut screen);
                let mv_res = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port)
                    .and_then(|s| ImapSession::connect_authenticated(&cfg, s, &mut parser))
                    .and_then(|mut sess| {
                        let sel_tag = sess.next_tag();
                        let sel_cmd = mail::imap_select(&sel_tag, &folder, false)
                            .map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
                        let _ = sess.run_command(&sel_tag, &sel_cmd)?;
                        let mv_tag = sess.next_tag();
                        let uid_s = uid.to_string();
                        let mv_cmd = mail::imap_uid_move(&mv_tag, &uid_s, &dest_folder)
                            .map_err(|e| Fail(EXIT_USAGE, format!("{e:?}")))?;
                        let _ = sess.run_command(&mv_tag, &mv_cmd)?;
                        sess.logout();
                        Ok(())
                    });
                match mv_res {
                    Ok(()) => {
                        refresh_all(&cfg, &mut parser, &mut screen, &folder, None);
                        screen.status = format!("Moved UID {uid} to {dest_folder}");
                    }
                    Err(Fail(_, why)) => screen.status = why,
                }
            }
            ui::MailAction::SaveAttachment {
                uid,
                att_index,
                dest_path,
                ..
            } => match cli::validate_save_file(&dest_path) {
                Ok(valid_dest) => {
                    if let Some(att) = current_attachments.get(att_index) {
                        if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
                            screen.status = String::from("No writable user file capability granted by launcher");
                        } else {
                            mind::fs::use_endpoint(Endpoint(SLOT_FILE));
                            match File::create(&valid_dest).and_then(|mut f| {
                                f.write_at(0, &att.data)?;
                                let _ = f.flush();
                                Ok(att.data.len())
                            }) {
                                Ok(n) => {
                                    screen.status = format!("Saved UID {uid} attachment ({n} bytes) to {valid_dest}");
                                }
                                Err(e) => screen.status = format!("{valid_dest}: {e:?}"),
                            }
                        }
                    } else {
                        screen.status = String::from("Attachment not loaded");
                    }
                }
                Err(why) => screen.status = why,
            },
            ui::MailAction::SendDraft(draft) => {
                screen.status = String::from("Submitting message over RFC 6409 implicit TLS…");
                draw(&mut term, &mut screen);
                let send_res = (|| -> Result<String, Fail> {
                    let (msg_id, rcpts, wire) = build_draft_wire(&cfg, &draft)?;
                    let smtp_sasl = load_sasl_from_keystore(&cfg, &cfg.smtp_host, cfg.smtp_port)?;
                    SmtpSession::submit_message(&cfg, smtp_sasl, &rcpts, &wire)?;
                    if !cfg.sent_folder.is_empty() {
                        if let Ok(imap_sasl) = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port) {
                            if let Ok(mut imap) = ImapSession::connect_authenticated(&cfg, imap_sasl, &mut parser) {
                                let _ = imap.append_message(&cfg.sent_folder, &wire);
                                if let Some((ref src_folder, src_uid)) = draft.reply_source {
                                    let sel_t = imap.next_tag();
                                    if let Ok(sc) = mail::imap_select(&sel_t, src_folder, false) {
                                        if imap.run_command(&sel_t, &sc).is_ok() {
                                            let st_t = imap.next_tag();
                                            let uid_s = src_uid.to_string();
                                            if let Ok(fc) = mail::imap_uid_store_flags(&st_t, &uid_s, true, "\\Answered") {
                                                let _ = imap.run_command(&st_t, &fc);
                                            }
                                        }
                                    }
                                }
                                imap.logout();
                            }
                        }
                    }
                    Ok(format!("Sent {msg_id} to {}", rcpts.join(", ")))
                })();
                match send_res {
                    Ok(note) => {
                        let cur_folder = screen.active_folder.clone();
                        let keep = screen.selected_envelope().map(|e| e.uid);
                        screen.finish_compose();
                        refresh_all(&cfg, &mut parser, &mut screen, &cur_folder, keep);
                        screen.status = note;
                    }
                    Err(Fail(_, why)) => {
                        screen.compose_sent_lock = false;
                        screen.status = why;
                    }
                }
            }
            ui::MailAction::SaveDraft(draft) => {
                screen.status = String::from("Saving draft…");
                draw(&mut term, &mut screen);
                match build_draft_wire(&cfg, &draft) {
                    Ok((_, _, wire)) => {
                        if wire.len() <= CACHE_MAX {
                            let _ = mind::fs::own::write(&format!("{}.draft.eml", cfg.account), &wire);
                        }
                        if let Ok(sasl) = load_sasl_from_keystore(&cfg, &cfg.imap_host, cfg.imap_port) {
                            if let Ok(mut imap) = ImapSession::connect_authenticated(&cfg, sasl, &mut parser) {
                                let _ = imap.append_message_with_flags("Drafts", &["\\Seen", "\\Draft"], &wire);
                                imap.logout();
                            }
                        }
                        let cur_folder = screen.active_folder.clone();
                        let keep = screen.selected_envelope().map(|e| e.uid);
                        screen.finish_compose();
                        refresh_all(&cfg, &mut parser, &mut screen, &cur_folder, keep);
                        screen.status = String::from("Saved draft to Drafts and local cache");
                    }
                    Err(Fail(_, why)) => screen.status = why,
                }
            }
        }
        draw(&mut term, &mut screen);
    }
}

fn dispatch(info: &'static BootInfo, account: Option<String>, cmd: Command) -> Result<(), Fail> {
    if !matches!(cmd, Command::Tui) {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
    }
    let acc = account.as_deref();
    match cmd {
        Command::Help => {
            mind::println!("{USAGE}");
            Ok(())
        }
        Command::Tui => cmd_tui(info, acc),
        Command::Setup {
            email,
            display_name,
            login,
            auth,
            imap,
            smtp,
            secret_file,
            sent_folder,
            imap_pin,
            smtp_pin,
        } => cmd_setup(
            acc,
            email,
            display_name,
            login,
            auth,
            imap,
            smtp,
            secret_file,
            sent_folder,
            imap_pin,
            smtp_pin,
        ),
        Command::Folders => cmd_folders(acc),
        Command::Check { folder } => cmd_check(acc, &folder),
        Command::List {
            folder,
            limit,
            search,
        } => cmd_list(acc, &folder, limit, search.as_deref()),
        Command::Read {
            uid,
            folder,
            peek,
            save_attachments,
        } => cmd_read(acc, uid, &folder, peek, save_attachments.as_deref()),
        Command::Move {
            uid,
            folder,
            dest_folder,
        } => cmd_move(acc, uid, &folder, &dest_folder),
        Command::Flag {
            uid,
            folder,
            change,
        } => cmd_flag(acc, uid, &folder, change),
        Command::Send {
            to,
            cc,
            bcc,
            subject,
            body,
            body_file,
            attachments,
            save_sent,
        } => cmd_send(
            acc,
            to,
            cc,
            bcc,
            subject,
            body,
            body_file,
            attachments,
            save_sent,
        ),
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!(
        "mail — MIND Core electronic mail client over implicit-TLS IMAP4rev2 and RFC 6409 submission (261-COM-0005, 261-COM-0011).\n\
Stage 1 notice (MC-12.3): mail connects over implicit TLS 1.3 (IMAP 993, submission 465) without OpenPGP/S/MIME\n\
end-to-end encryption; untrusted IMAP responses, MIME parts, and HTML bodies are parsed out-of-process in an\n\
isolated parse --session helper (STAT CAPS=1, MC-11.11) after credentials are wiped in memory.\n\
\n\
Usage:\n\
  mail [--account <name>]                      open full-screen interactive mutt-manner TUI in wm\n\
  mail [--account <name>] setup <email> --imap <host[:port]> --smtp <host[:port]>\n\
       [--user <login>] [--name <display>] [--auth plain|xoauth2|oauthbearer]\n\
       [--password-file <path> | --token-file <path>] [--sent-folder <name>]\n\
       [--imap-pin <spki-sha256>] [--smtp-pin <spki-sha256>]\n\
  mail [--account <name>] folders\n\
  mail [--account <name>] check [--folder <name>]\n\
  mail [--account <name>] list [--folder <name>] [--limit <n>] [--search <text>]\n\
  mail [--account <name>] read <uid> [--folder <name>] [--peek] [--save-attachments <dir>]\n\
  mail [--account <name>] move <uid> <dest-folder> [--folder <name>]\n\
  mail [--account <name>] flag <uid> <seen|unseen|flagged|unflagged> [--folder <name>]\n\
  mail [--account <name>] send --to <addr> [--cc <addr>] [--bcc <addr>] --subject <subj>\n\
       [<text|->] [--body-file <path>] [--attach <path>] [--no-sent]\n\
\n\
Secrets (MC-10.3, MC-11.9): passwords and OAuth2 tokens are NEVER accepted on the command line; supply\n\
--password-file/--token-file or type the secret interactively with no echo into keystore (SLOT_SECRETS).\n\
Exit statuses: 0 ok, 2 usage/validation, 3 local config/keystore/file state, 4 network policy denied (MC-11.6),\n\
5 TLS certificate or pin refused, 6 network/protocol error, 7 IMAP/SMTP server refusal."
    );

    let code = match cli::split(mind::process::args_str()).and_then(|w| cli::parse_args(&w)) {
        Err(why) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            mind::println!("mail: {why}");
            EXIT_USAGE
        }
        Ok((account, cmd)) => match dispatch(info, account, cmd) {
            Ok(()) => OK,
            Err(Fail(code, why)) => {
                let _ = mind::ipc::drop_cap(SLOT_WINDOW);
                mind::println!("mail: {why}");
                code
            }
        },
    };
    if code != OK {
        mind::process::exit_with(code as u32);
    }
}
