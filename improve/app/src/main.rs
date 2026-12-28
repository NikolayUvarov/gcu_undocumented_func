#![no_std]
#![no_main]
// improve (100003-APP-0151; docs/hub/README.md, 2 and 9): MIND Hub's client on MIND Core, a console program with the
// design's commands. Its authority is what the design gives it: a flow grant to the hub (a host it does not name is
// asked of the user, socket.wit 2.8), TLS to the hub's pinned key with no device certificate, its own Ed25519 key as
// its own secret in keystore (SLOT_SECRETS), its own directory for the hub's address and pins (SLOT_OWN), and the
// user's files its launcher lends, read for an attachment and written by an export (REQUEST_FILES). It holds a
// long-term key and the network, so the hub's answers are parsed by `parse` (MC-11.11), and their tree is checked with
// improve/proto's forms. Each call is signed over a challenge the hub gave in the body of `GET challenge`. The requests
// that wait for the user go into the user's files, data/improve/waiting, for the shell's notice and wm's mark.
extern crate alloc;

// improve writes the file; the shell's line and wm's mark are theirs.
#[allow(dead_code)]
mod waiting;
mod newform;
mod window;
mod words;

// window.rs draws with `tui` and takes `keys`, as crate paths, so the host tests give it theirs; newform.rs checks with
// improve/proto's `form` and `trust` the same way.
use improve_proto::{form, trust};
use mind::{abi, keys, tui};

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ed25519_dalek::SigningKey;
use improve_proto::form::{Attachment, AttachmentKind, Consent, DeviceKind, Joining, Kind, Message, MessageKind, Registration, Request, Verdict, Visibility};
use improve_proto::json::{self, Flat, FlatKind, Value};
use improve_proto::{sign, wire, work};
use mind::abi::{BootInfo, SLOT_NETWORK, SLOT_PARSE, SLOT_SECRETS, SLOT_TLS, SLOT_UPDATE_READ};
use mind::http::{self, Connection, Method, Transport, Url};
use mind::idl::codec::List;
use mind::idl::{keystore, parse, socket, update};
use mind::tls;
use mind::input::KeyOrPointer;
use mind::ipc::Endpoint;
use words::Config;

// REQUEST_WINDOW: `improve window`'s own window, a client of the window broker the shell lends (100003-APP-0163).
mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_SECRETS | REQUEST_OWN | REQUEST_FILES | REQUEST_UPDATE_READ | REQUEST_WINDOW);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const PARSER: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);
const KEY_SECRET: &str = "hub-key";
const CONFIG: &str = "hub.conf";
/// A new request typed in the window and not sent: kept in improve's own directory (100003-APP-0202).
const DRAFT: &str = "draft";
const IDLE_MS: usize = 15_000;
const CONNECT_MS: u32 = 10_000;
const ANSWER_MS: usize = 90_000;
/// The longest answer `parse.json` reads (`bytes<16384>`); a longer one is named as unread (requests-NET.md).
const PARSED_MAX: usize = 16384;

const USAGE: &str = "usage: improve COMMAND
  setup NAME ADDRESS|dns PORT PIN [PIN]   the hub, known by its TLS key's SPKI SHA-256; this device's key
  register \"DISPLAY NAME\" [--name DEVICE] | register --pair CODE [--name DEVICE]
  status | answer \"TEXT\"
  new fault|improvement|capability \"TITLE\" \"TEXT\" [--private] [--security] [--named] [--attach KIND:FILE]... [--yes]
  list | show N | watch [--once]
  reply N \"TEXT\" [--answer Q [--attach KIND:FILE]...]
  reply N [\"TEXT\"] --answer P --accept | reply N \"TEXT\" --answer P --correct|--decline   a proposal's answer
  check N works|partly|does-not-work \"TEXT\" [--release RELEASE] [--attach KIND:FILE]...   on the release this machine runs
  version [RELEASE]                       the release this machine runs, told to the hub: the updater's when none is named
  devices | pair | revoke DEVICE | delete N | export FILE
  window                                  the requests in a window: a thread read, answered and checked there
  (an attachment's KIND: log, hardware, screenshot or text)";

fn now() -> usize { mind::time::uptime_ms() }

// A TLS session of the flow grant; a wait for a byte ends at IDLE_MS.
struct Link(u32);

impl Transport for Link {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0, now() + IDLE_MS);
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            let n = match tls::send(TLS, self.0, &data[sent..end]) { Ok(Ok(n)) => n as usize, Ok(Err(tls::Error::Again)) => 0, _ => return Err(http::Error::Transport) };
            if n == 0 { if now() >= until { return Err(http::Error::Transport); } mind::time::sleep(5); }
            sent += n;
        }
        Ok(())
    }
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let (until, length) = (now() + IDLE_MS, buffer.len().min(4096));
        loop {
            match tls::receive(TLS, self.0, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) if n > 0 => return Ok(n as usize),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {}
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                _ => return Err(http::Error::Transport),
            }
            if now() >= until { return Err(http::Error::Transport); }
            mind::time::sleep(5);
        }
    }
}

impl Drop for Link { fn drop(&mut self) { let _ = tls::close(TLS, self.0); } }

/// The hub, its key, and the connection while there is one.
// The connection in the heap: its head buffer is 8 KiB, and the stack is 64 KiB (the first run found it full).
struct Hub { config: Config, key: SigningKey, connection: Option<alloc::boxed::Box<Connection<Link>>> }

/// An answer: its status and its body's tree (Null when the body is not JSON).
struct Answer { status: u16, body: Value }

fn read_config() -> Result<Config, String> {
    if !mind::fs::own::given() { return Err("no directory of its own: run improve by its name".into()); }
    let mut buffer = [0u8; 2048];
    let n = mind::fs::own::read(CONFIG, &mut buffer).map_err(|_| String::from("no hub yet: improve setup NAME ADDRESS|dns PORT PIN"))?;
    words::config(core::str::from_utf8(&buffer[..n]).map_err(|_| String::from("hub.conf is not UTF-8"))?)
}

fn read_key() -> Result<SigningKey, String> {
    let mut seed = [0u8; 32];
    match keystore::secret_get(SECRETS, KEY_SECRET, &mut seed) {
        Ok(Ok(32)) => Ok(SigningKey::from_bytes(&seed)),
        Ok(Ok(_)) => Err("its key in keystore is not 32 bytes".into()),
        Ok(Err(keystore::Error::Missing)) => Err("no key yet: improve setup first".into()),
        Ok(Err(e)) => Err(format!("keystore refused its key: {e:?}")),
        Err(_) => Err("no client of keystore for its secrets (run improve by its name)".into()),
    }
}

impl Hub {
    fn open() -> Result<Hub, String> { Ok(Hub { config: read_config()?, key: read_key()?, connection: None }) }

    // The hub's address: as configured, or the stack's DNS answer.
    fn address(&self) -> Result<u32, String> {
        if let Some(a) = self.config.address { return Ok(a); }
        match socket::resolve(STACK, &self.config.name, 0, 0, 5000) {
            Ok(Ok(a)) => Ok(a),
            Ok(Err(e)) => Err(format!("{}: not resolved ({e:?})", self.config.name)),
            Err(_) => Err("no network grant".into()),
        }
    }

    // A TLS session to the hub's pinned key; Denied when the grant does not name it.
    fn session(&self, address: u32) -> Result<u32, tls::Error> {
        let session = match tls::attach(TLS, SLOT_NETWORK) { Ok(Ok(s)) => s, Ok(Err(e)) => return Err(e), Err(_) => return Err(tls::Error::NoNetwork) };
        let mut pins = List::<tls::Pin, 2>::default();
        for p in &self.config.pins {
            let mut digest = List::default();
            for b in p { digest.push(*b); }
            pins.push(tls::Pin { kind: tls::PinKind::Spki, digest });
        }
        match tls::connect_pins(TLS, session, &self.config.name, address, self.config.port, pins.as_slice(), CONNECT_MS) {
            Ok(Ok(_)) => Ok(session),
            other => { let _ = tls::close(TLS, session); Err(other.ok().and_then(|r| r.err()).unwrap_or(tls::Error::NoNetwork)) }
        }
    }

    // A host the grant does not name is asked of the user once (socket.wit 2.8): the answer's address.
    fn ask(&self) -> Result<u32, String> {
        let (name, port) = (&self.config.name, self.config.port);
        let id = match socket::ask(STACK, name, port, "MIND Hub, the hub in improve's hub.conf") {
            Ok(Ok(id)) => id,
            other => return Err(format!("{name}:{port} is not in its grant, and could not be asked ({:?})", other.map_err(|_| ()))),
        };
        mind::println!("improve: {name}:{port} is not in its grant: you are asked");
        let asked = now();
        loop {
            match socket::asked(STACK, id) {
                Ok(Ok(r)) if r.state == socket::QuestionState::Allowed => return Ok(self.config.address.unwrap_or(r.address)),
                Ok(Ok(r)) if r.state == socket::QuestionState::Refused => return Err(format!("{name}:{port}: refused by the user")),
                Ok(Ok(_)) if now() - asked < ANSWER_MS => { mind::time::sleep(250); }
                _ => return Err(format!("{name}:{port}: no answer to its question")),
            }
        }
    }

    #[inline(never)]
    fn connect(&mut self) -> Result<&mut Connection<Link>, String> {
        if self.connection.is_none() {
            let address = self.address()?;
            let session = match self.session(address) {
                Ok(s) => s,
                Err(tls::Error::Denied) => {
                    let allowed = self.ask()?;
                    self.session(allowed).map_err(|e| self.why(e))?
                }
                Err(e) => return Err(self.why(e)),
            };
            self.connection = Some(alloc::boxed::Box::new(Connection::new(Link(session))));
        }
        Ok(self.connection.as_deref_mut().unwrap())
    }

    fn why(&self, e: tls::Error) -> String {
        let at = format!("{}:{}", self.config.name, self.config.port);
        match e {
            tls::Error::Certificate => format!("{at}: its key is not pinned (improve setup with the hub's pin)"),
            tls::Error::Timeout => format!("{at}: no answer"),
            tls::Error::Denied => format!("{at}: denied by the network policy"),
            other => format!("{at}: TLS {other:?}"),
        }
    }

    /// One request and its answer's body, the connection dropped on any failure so that the next one starts anew.
    #[inline(never)]
    fn exchange(&mut self, method: Method, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<(u16, Vec<u8>), String> {
        let text = format!("https://{}:{}{}", self.config.name, self.config.port, path);
        let url = Url::parse(&text).map_err(|_| format!("{path}: not a path"))?;
        let result = (|| {
            let connection = self.connect()?;
            let mut source: &[u8] = body;
            let mut parser = mind::parse::Service(PARSER);
            let with_body = matches!(method, Method::Post | Method::Put).then(|| (body.len() as u64, &mut source as &mut dyn http::Source));
            let mut response = connection.request(method, &url, headers, with_body, &mut parser, false).map_err(|e| format!("{path}: {e:?}"))?;
            let status = response.status;
            let mut out = Vec::new();
            let mut chunk = [0u8; 2048];
            loop {
                match response.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) if out.len() + n <= json::BODY_MAX => out.extend_from_slice(&chunk[..n]),
                    Ok(_) => return Err(format!("{path}: an answer over {} bytes", json::BODY_MAX)),
                    Err(e) => return Err(format!("{path}: {e:?}")),
                }
            }
            Ok((status, out))
        })();
        if result.is_err() { self.connection = None; }
        result
    }

    /// The answer's body as a tree: parsed by `parse`, built and checked by improve/proto (MC-11.11).
    #[inline(never)]
    fn tree(&self, body: &[u8]) -> Result<Value, String> {
        if body.len() > PARSED_MAX { return Err(format!("the hub's answer is {} bytes, past the {PARSED_MAX} the parse service reads (NET's change)", body.len())); }
        let mut owned: Vec<(FlatKind, Option<u16>, String, String)> = Vec::new();
        let mut start = 0u32;
        loop {
            let (total, got) = page(body, start, &mut owned)?;
            start += got;
            if start >= total || got == 0 { break; }
        }
        let flat: Vec<Flat> = owned.iter().map(|(kind, parent, key, text)| Flat { kind: *kind, parent: *parent, key, text }).collect();
        json::tree(&flat).map_err(|e| format!("the hub's answer is not of the API's form: {e:?}"))
    }

    /// A fresh challenge, and the proof of work a registration needs now.
    #[inline(never)]
    fn challenge(&mut self) -> Result<([u8; 32], u8), String> {
        let (status, body) = self.exchange(Method::Get, "/hub/v1/challenge", &[], &[])?;
        let v = self.tree(&body)?;
        if status != 200 { return Err(format!("the hub answered {status} to a challenge")); }
        let c = v.get("challenge").and_then(Value::as_str).and_then(improve_proto::parse_hex32).ok_or("the hub gave no challenge in its body")?;
        Ok((c, v.get("work_bits").and_then(Value::as_int).unwrap_or(0).clamp(0, work::BITS_MAX as i64) as u8))
    }

    /// A call signed over a fresh challenge, its answer's bytes as they came; a challenge gone stale is taken again once.
    #[inline(never)]
    fn call_raw(&mut self, method: Method, path: &str, body: &[u8], kind: &str) -> Result<(u16, Vec<u8>), String> {
        for attempt in 0..2 {
            let (challenge, _) = self.challenge()?;
            let header = sign::header(&self.key, method.name(), path, body, &challenge).map_err(|e| format!("{e:?}"))?;
            let (status, bytes) = self.exchange(method, path, &[("Content-Type", kind), (sign::HEADER, &header)], body)?;
            if status == 401 && attempt == 0 && self.tree(&bytes).ok().as_ref().and_then(error) == Some("challenge") { continue; }
            return Ok((status, bytes));
        }
        unreachable!()
    }

    /// A call signed over a fresh challenge; a challenge gone stale is taken again once.
    #[inline(never)]
    fn call(&mut self, method: Method, path: &str, body: &[u8]) -> Result<Answer, String> {
        for attempt in 0..2 {
            let (challenge, _) = self.challenge()?;
            let header = sign::header(&self.key, method.name(), path, body, &challenge).map_err(|e| format!("{e:?}"))?;
            let (status, bytes) = self.exchange(method, path, &[("Content-Type", "application/json"), (sign::HEADER, &header)], body)?;
            // An answer that is not read is said so; a refusal's body that is not JSON (an HTTP layer's 413) is its status.
            let body = match self.tree(&bytes) { Ok(v) => v, Err(why) if status < 300 => return Err(why), Err(_) => Value::Null };
            if status == 401 && error(&body) == Some("challenge") && attempt == 0 { continue; }
            return Ok(Answer { status, body });
        }
        unreachable!()
    }

    /// A call whose answer must be one of `ok`, or the refusal in words.
    fn expect(&mut self, method: Method, path: &str, body: &[u8], ok: &[u16]) -> Result<Value, String> {
        let a = self.call(method, path, body)?;
        if ok.contains(&a.status) { Ok(a.body) } else { Err(refusal(&a)) }
    }
}

/// One page of `parse.json`'s answer into `owned`: the page, some 9 KiB, lives in this frame alone.
#[inline(never)]
fn page(body: &[u8], start: u32, owned: &mut Vec<(FlatKind, Option<u16>, String, String)>) -> Result<(u32, u32), String> {
    let page = match parse::json(PARSER, body, start) {
        Ok(Ok(page)) => page,
        Ok(Err(_)) => return Err("the parse service refused the hub's answer".into()),
        Err(_) => return Err("no parse service".into()),
    };
    for (i, v) in page.page.as_slice().iter().enumerate() {
        let kind = match v.kind {
            parse::JsonKind::Object => FlatKind::Object, parse::JsonKind::Array => FlatKind::Array, parse::JsonKind::String => FlatKind::String,
            parse::JsonKind::Number => FlatKind::Number, parse::JsonKind::True => FlatKind::True, parse::JsonKind::False => FlatKind::False,
            parse::JsonKind::Null => FlatKind::Null,
        };
        // A string of more than 508 bytes may go on: its pieces read whole (parse.wit 5.1, 100003-NET-0100).
        let text = if kind == FlatKind::String && v.text.as_str().len() > 508 { whole(body, start + i as u32, v.text.as_str())? } else { String::from(v.text.as_str()) };
        owned.push((kind, (v.parent != u16::MAX).then_some(v.parent), String::from(v.key.as_str()), text));
    }
    Ok((page.values, page.page.as_slice().len() as u32))
}

/// String value `index` of the answer whole: its first piece, then `json-text`'s from where it ended, each at most 512
/// bytes and cut where a character ends, until the length `parse` names or an empty piece.
#[inline(never)]
fn whole(body: &[u8], index: u32, first: &str) -> Result<String, String> {
    let mut text = String::from(first);
    loop {
        let piece = match parse::json_text(PARSER, body, index, text.len() as u32) {
            Ok(Ok(piece)) => piece,
            Ok(Err(_)) => return Err("the parse service refused a long text of the hub's answer".into()),
            Err(_) => return Err("no parse service".into()),
        };
        if piece.piece.as_str().is_empty() || text.len() as u32 >= piece.length { return Ok(text); }
        text.push_str(piece.piece.as_str());
        if text.len() as u32 >= piece.length { return Ok(text); }
    }
}

fn error(v: &Value) -> Option<&str> { v.get("error").and_then(Value::as_str) }

/// A refusal in words: the hub's detail, the limit it met, and when it ends.
fn refusal(a: &Answer) -> String {
    let Some(limit) = error(&a.body) else { return format!("the hub answered {}", a.status) };
    let mut out = format!("refused ({} {limit}): {}", a.status, s(&a.body, "detail"));
    if let Some(sec) = a.body.get("retry_after_s").and_then(Value::as_int) { out += &format!("; again in {}", words::duration(sec as u64)); }
    if let Some(n) = a.body.get("earlier").and_then(Value::as_int) { out += &format!("; see request {n}"); }
    out
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }
fn n(v: &Value, k: &str) -> i64 { v.get(k).and_then(Value::as_int).unwrap_or(0) }
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] { v.get(k).and_then(Value::as_array).unwrap_or(&[]) }
fn flag(v: &Value, k: &str) -> bool { v.get(k).and_then(Value::as_bool) == Some(true) }

fn body(fields: &[(&str, &str)]) -> Vec<u8> {
    let mut w = json::Writer::new();
    w.begin_object().field_str("api", improve_proto::API);
    for (k, v) in fields { w.field_str(k, v); }
    w.end_object();
    w.finish().into_bytes()
}

fn hex(bytes: &[u8]) -> String { improve_proto::hex(bytes) }

fn number(text: &str) -> Result<u64, String> { text.parse().map_err(|_| format!("{text:?} is not a request's number")) }

/// The largest file an attachment is read from: the largest band's bound (the hub narrows it to the user's).
const ATTACHMENT_MAX: usize = 8 << 20;

/// The attachments `--attach KIND:FILE` names, read from the files the launcher lends, with their entries.
fn attachments(args: &[String]) -> Result<Vec<(Attachment, Vec<u8>, String)>, String> {
    let mut out = Vec::new();
    for spec in args.windows(2).filter(|w| w[0] == "--attach").map(|w| w[1].as_str()) {
        let (kind, path) = spec.split_once(':').ok_or("--attach takes KIND:FILE")?;
        let kind = AttachmentKind::from_name(kind).ok_or("an attachment's kind is log, hardware, screenshot or text")?;
        let file = mind::fs::File::open(path).map_err(|e| format!("{path}: {e:?}"))?;
        if file.size() > ATTACHMENT_MAX { return Err(format!("{path}: over {ATTACHMENT_MAX} bytes")); }
        let mut bytes = alloc::vec![0u8; file.size()];
        let n = file.read_at(0, &mut bytes).map_err(|e| format!("{path}: {e:?}"))?;
        bytes.truncate(n);
        let name: String = path.rsplit('/').next().unwrap_or(path).trim_start_matches('.').chars().take(64).collect();
        let name = if name.is_empty() { String::from("attachment") } else { name };
        out.push((Attachment { kind, name, size: bytes.len() as u64, sha256: mind::sha256::digest(&bytes) }, bytes, String::from(path)));
    }
    Ok(out)
}

/// What leaves the machine, each attachment with its kind, name, size and SHA-256, then the person's yes.
fn shown(files: &[(Attachment, Vec<u8>, String)], yes: bool) -> bool {
    for (a, _, path) in files { mind::println!("  attachment: {} {} ({} bytes, sha256 {}) from {path}", a.kind.name(), a.name, a.size, hex(&a.sha256)); }
    confirm(yes)
}

/// The attachments' bytes after the request or the message that names them.
fn put_files(hub: &mut Hub, base: &str, files: &[(Attachment, Vec<u8>, String)]) -> Result<(), String> {
    for (i, (a, bytes, _)) in files.iter().enumerate() {
        let (status, body) = hub.call_raw(Method::Put, &format!("{base}/attachments/{i}"), bytes, "application/octet-stream")?;
        if status != 200 { return Err(format!("{}: {}", a.name, refusal(&Answer { status, body: hub.tree(&body).unwrap_or(Value::Null) }))); }
    }
    Ok(())
}

/// The person's yes before anything leaves the machine (design 9): `--yes` for a script.
fn confirm(yes: bool) -> bool {
    if yes { return true; }
    mind::print!("send it? [y/N] ");
    let answer = mind::input::wait_key(60_000).and_then(|k| k.char());
    mind::println!("{}", answer.map(String::from).unwrap_or_default());
    matches!(answer, Some('y' | 'Y'))
}

fn run(args: &[String]) -> Result<(), String> {
    let word = |i: usize, what: &str| args.get(i).map(String::as_str).filter(|w| !w.starts_with("--")).ok_or_else(|| format!("{what} is missing\n{USAGE}"));
    let has = |f: &str| args.iter().any(|a| a == f);
    let value = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).map(String::as_str);
    match args.first().map(String::as_str) {
        Some("setup") => setup(args),
        Some("register") => {
            let mut hub = Hub::open()?;
            let joining = match value("--pair") {
                Some(code) => Joining::Pair { code: code.trim().to_ascii_uppercase() },
                None => Joining::NewUser { display_name: String::from(word(1, "your display name")?) },
            };
            let mut reg = Registration { public_key: hub.key.verifying_key().to_bytes(), name: String::from(value("--name").unwrap_or("MIND machine")), kind: DeviceKind::Mind,
                                         platform: String::from(if cfg!(target_arch = "aarch64") { "mindcore-arm64" } else { "mindcore-x64" }),
                                         version: String::from("unknown"), joining, contact: None, work: None };
            reg.check().map_err(|e| format!("the registration is out of its bounds: {e:?}"))?;
            // The proof of work over the challenge the registration is signed with.
            let (challenge, bits) = hub.challenge()?;
            reg.work = if bits > 0 { mind::println!("improve: the hub asks a proof of work of {bits} bits"); work::solve(&challenge, bits) } else { None };
            let encoded = wire::encode_registration(&reg);
            let header = sign::header(&hub.key, "POST", "/hub/v1/devices", encoded.as_bytes(), &challenge).map_err(|e| format!("{e:?}"))?;
            let (status, bytes) = hub.exchange(Method::Post, "/hub/v1/devices", &[("Content-Type", "application/json"), (sign::HEADER, &header)], encoded.as_bytes())?;
            let a = Answer { status, body: hub.tree(&bytes).unwrap_or(Value::Null) };
            if !matches!(status, 200 | 201) { return Err(refusal(&a)); }
            let state = s(&a.body, "state");
            mind::println!("registered {}: {state}{}", &s(&a.body, "device")[..16.min(s(&a.body, "device").len())],
                           if state == "pending" { " (the admin decides; improve status shows their words)" } else { "" });
            Ok(())
        }
        Some("status") => {
            let mut hub = Hub::open()?;
            let v = hub.expect(Method::Get, "/hub/v1/devices/me", b"", &[200])?;
            let u = v.get("user").unwrap_or(&Value::Null);
            let q = v.get("quotas").unwrap_or(&Value::Null);
            let band = u.get("band").and_then(Value::as_int).map(|b| format!("band {b}")).unwrap_or_else(|| String::from("read-only"));
            mind::println!("device {} ({}): {}", s(&v, "name"), &s(&v, "device")[..16.min(s(&v, "device").len())], s(&v, "state"));
            mind::println!("user {} #{}, trust {} ({band}), access {}", s(u, "display_name"), n(u, "id"), n(u, "trust"), s(&v, "access"));
            mind::println!("left now: {} new requests, {} messages", n(q, "requests"), n(q, "messages"));
            for note in list(&v, "notes") { mind::println!("  {}, {}: {}", s(note, "from"), s(note, "kind"), s(note, "text")); }
            Ok(())
        }
        Some("answer") => {
            let mut hub = Hub::open()?;
            hub.expect(Method::Post, "/hub/v1/devices/me/messages", &body(&[("text", word(1, "the answer")?)]), &[201])?;
            mind::println!("sent to the admin");
            Ok(())
        }
        Some("new") => {
            let kind = Kind::from_name(word(1, "the kind")?).ok_or("a kind is fault, improvement or capability")?;
            let security = has("--security");
            let form = Request {
                client_id: client_id(),
                kind, title: String::from(word(2, "the title")?), text: String::from(word(3, "the text")?),
                visibility: if has("--private") || security { Visibility::Private } else { Visibility::Public },
                security, named: has("--named"), attachments: Vec::new(),
            };
            let files = attachments(args)?;
            let form = Request { attachments: files.iter().map(|(a, _, _)| a.clone()).collect(), ..form };
            mind::println!("a {} request, {}{}{}: {}\n{}", kind.name(), form.visibility.name(), if security { ", about security" } else { "" },
                           if form.named { ", your name on the board" } else { "" }, form.title, form.text);
            if !shown(&files, has("--yes")) { mind::println!("not sent"); return Ok(()); }
            let mut hub = Hub::open()?;
            let v = hub.expect(Method::Post, "/hub/v1/requests", wire::encode_request(&form).as_bytes(), &[200, 201])?;
            let id = n(&v, "id");
            put_files(&mut hub, &format!("/hub/v1/requests/{id}"), &files)?;
            mind::println!("request {id}: {}{}", s(&v, "state"), if files.is_empty() { String::new() } else { format!(", {} attachments sent", files.len()) });
            Ok(())
        }
        Some("list") => {
            let mut hub = Hub::open()?;
            let v = hub.expect(Method::Get, "/hub/v1/requests", b"", &[200])?;
            let all = list(&v, "requests");
            keep_waiting(all);
            if all.is_empty() { mind::println!("no requests"); }
            for r in all {
                let mark = if flag(r, "open_question") { "  [a question for you]" } else if flag(r, "open_proposal") { "  [a proposal for you]" } else if !list(r, "flagged").is_empty() && !flag(r, "cleared") { "  [waits for the admin]" }
                           else if s(r, "state") == "awaiting-check" { "  [waits for your check]" } else { "" };
                mind::println!("{:>5}  {:<16} {}{mark}", n(r, "id"), s(r, "state"), s(r, "title"));
            }
            Ok(())
        }
        Some("show") => {
            let id = number(word(1, "the request's number")?)?;
            let mut hub = Hub::open()?;
            let v = hub.expect(Method::Get, &format!("/hub/v1/requests/{id}"), b"", &[200])?;
            let r = v.get("request").unwrap_or(&Value::Null);
            let task = match (r.get("track").and_then(Value::as_str), r.get("task").and_then(Value::as_str)) { (Some(t), Some(k)) => format!(", {t} {k}"), _ => String::new() };
            mind::println!("#{} {}\n{} {}, {}{task}\n\n{}\n", n(r, "id"), s(r, "title"), s(r, "kind"), s(r, "visibility"), s(r, "state"), s(r, "text"));
            if let Some(note) = check_note(&mut hub, r)? { mind::println!("{note}\n"); }
            for p in list(r, "thread") {
                let extra = match s(p, "kind") {
                    "answer" => format!(" to #{}{}", n(p, "answers"), match s(p, "consent") { "accept" => ", accepting it", "correct" => ", correcting it", "decline" => ", declining it", _ => "" }),
                    "verdict" => format!(": {} on {}", s(p, "verdict"), s(p, "release")),
                    "question" if p.get("answered").and_then(Value::as_bool) == Some(false) => String::from(" (waits for your answer: improve reply N \"TEXT\" --answer #)"),
                    "proposal" if p.get("answered").and_then(Value::as_bool) == Some(false) =>
                        format!(" (waits for your answer: improve reply {id} --answer {n} --accept, or improve reply {id} \"TEXT\" --answer {n} --correct|--decline)", id = n(r, "id"), n = n(p, "n")),
                    _ => String::new(),
                };
                mind::println!("#{} {}{extra}, {}\n  {}", n(p, "n"), s(p, "kind"), s(p, "author"), s(p, "text"));
            }
            Ok(())
        }
        Some("reply") => {
            let id = number(word(1, "the request's number")?)?;
            // A proposal's answer accepts, corrects or declines it (hub-api 3, 100003-APP-0155); an acceptance may say nothing.
            let given: Vec<Consent> = [("--accept", Consent::Accept), ("--correct", Consent::Correct), ("--decline", Consent::Decline)].iter().filter(|(f, _)| has(f)).map(|(_, c)| *c).collect();
            if given.len() > 1 { return Err("one of --accept, --correct and --decline".into()); }
            let consent = given.first().copied();
            if consent.is_some() && value("--answer").is_none() { return Err("--accept, --correct and --decline answer a proposal: name it with --answer".into()); }
            let text = match word(2, "the text") { Ok(t) => String::from(t), Err(_) if consent == Some(Consent::Accept) => String::new(), Err(e) => return Err(e) };
            let message = match value("--answer") {
                Some(q) => Message { kind: MessageKind::Answer, text, answers: Some(q.trim_start_matches('#').parse().map_err(|_| "--answer takes the question's or the proposal's number")?), consent, verdict: None, release: None, attachments: Vec::new() },
                None => Message { kind: MessageKind::Comment, text, answers: None, consent: None, verdict: None, release: None, attachments: Vec::new() },
            };
            post(id, message, args)
        }
        Some("check") => {
            let id = number(word(1, "the request's number")?)?;
            let verdict = Verdict::from_name(word(2, "the verdict")?).ok_or("a verdict is works, partly or does-not-work")?;
            let text = String::from(word(3, "what you saw")?);
            // The release checked on: the one this machine runs, as the hub knows it, unless named.
            let release = match value("--release") {
                Some(release) => String::from(release),
                None => {
                    let version = machine_release(&mut Hub::open()?)?;
                    if version.is_empty() || version == "unknown" { return Err("neither the updater nor the hub knows the release this machine runs: improve version RELEASE, or --release RELEASE".into()); }
                    version
                }
            };
            post(id, Message { kind: MessageKind::Verdict, text, answers: None, consent: None, verdict: Some(verdict), release: Some(release), attachments: Vec::new() }, args)
        }
        Some("watch") => watch(has("--once")),
        Some("export") => {
            // The hub's answer as it came, into the user's file: nothing of it is parsed here.
            let path = word(1, "the file")?;
            let mut hub = Hub::open()?;
            let (status, bytes) = hub.call_raw(Method::Get, "/hub/v1/me/export", b"", "application/json")?;
            if status != 200 { return Err(refusal(&Answer { status, body: hub.tree(&bytes).unwrap_or(Value::Null) })); }
            let mut file = mind::fs::File::create(path).map_err(|e| format!("{path}: {e:?}"))?;
            file.write_at(0, &bytes).map_err(|e| format!("{path}: {e:?}"))?;
            mind::println!("exported to {path} ({} bytes): all the hub keeps of you", bytes.len());
            Ok(())
        }
        Some("version") => {
            let mut hub = Hub::open()?;
            // The release named, or else the one the updater says this machine runs (100003-KRN-0291).
            let named = match word(1, "the release") { Ok(r) => String::from(r), Err(_) => running().map(|v| format!("{v}")).map_err(|why| format!("{why}: improve version RELEASE"))? };
            hub.expect(Method::Post, "/hub/v1/devices/me/version", &body(&[("version", &named)]), &[200])?;
            mind::println!("the hub knows this machine runs {named}");
            refresh_waiting(&mut hub);
            Ok(())
        }
        Some("devices") => {
            let mut hub = Hub::open()?;
            let v = hub.expect(Method::Get, "/hub/v1/devices", b"", &[200])?;
            for d in list(&v, "devices") {
                mind::println!("{}  {:<9} {} {} {}{}", &s(d, "device")[..16.min(s(d, "device").len())], s(d, "state"), s(d, "kind"), s(d, "name"), s(d, "platform"),
                               if flag(d, "this") { "  (this one)" } else { "" });
            }
            Ok(())
        }
        Some("pair") => {
            let mut hub = Hub::open()?;
            let v = hub.expect(Method::Post, "/hub/v1/devices/pair", b"", &[201])?;
            mind::println!("pairing code {}: another device registers with --pair, or a browser signs in at /hub/ (10 minutes, once)", s(&v, "code"));
            Ok(())
        }
        Some("revoke") => {
            let prefix = word(1, "the device")?.to_ascii_lowercase();
            let mut hub = Hub::open()?;
            let v = hub.expect(Method::Get, "/hub/v1/devices", b"", &[200])?;
            let found: Vec<String> = list(&v, "devices").iter().map(|d| String::from(s(d, "device"))).filter(|id| id.starts_with(&prefix)).collect();
            let [id] = found.as_slice() else { return Err(format!("{} devices start with {prefix:?}: name one (improve devices)", found.len())) };
            hub.expect(Method::Delete, &format!("/hub/v1/devices/{id}"), b"", &[200])?;
            mind::println!("revoked {}", &id[..16]);
            Ok(())
        }
        Some("delete") => {
            let id = number(word(1, "the request's number")?)?;
            let mut hub = Hub::open()?;
            hub.expect(Method::Delete, &format!("/hub/v1/requests/{id}"), b"", &[200])?;
            mind::println!("request {id} deleted, with its thread");
            refresh_waiting(&mut hub);
            Ok(())
        }
        _ => Err(String::from(USAGE)),
    }
}

fn post(id: u64, message: Message, args: &[String]) -> Result<(), String> {
    let files = attachments(args)?;
    let message = Message { attachments: files.iter().map(|(a, _, _)| a.clone()).collect(), ..message };
    message.check().map_err(|e| format!("the message is out of its bounds: {e:?}"))?;
    if !files.is_empty() {
        mind::println!("a {} on request {id}: {}", message.kind.name(), message.text);
        if !shown(&files, args.iter().any(|a| a == "--yes")) { mind::println!("not sent"); return Ok(()); }
    }
    let mut hub = Hub::open()?;
    let v = hub.expect(Method::Post, &format!("/hub/v1/requests/{id}/messages"), wire::encode_message(&message).as_bytes(), &[201])?;
    let m = n(&v, "n");
    put_files(&mut hub, &format!("/hub/v1/requests/{id}/messages/{m}"), &files)?;
    mind::println!("message #{m} on request {id}; the request is {}", s(&v, "state"));
    refresh_waiting(&mut hub);
    Ok(())
}

/// The requests that wait for the user (an open question or proposal, a check), kept for the shell and wm in the user's files when
/// they changed (100003-APP-0153). Without the user's files lent, nothing is kept.
fn keep_waiting(all: &[Value]) {
    let mut ids: Vec<u64> = all.iter().filter(|r| flag(r, "open_question") || flag(r, "open_proposal") || s(r, "state") == "awaiting-check").filter_map(|r| u64::try_from(n(r, "id")).ok()).collect();
    ids.sort_unstable();
    let mut old = [0u8; waiting::BYTES];
    let before = mind::fs::File::open(waiting::FILE).ok().and_then(|f| f.read_at(0, &mut old).ok()).and_then(|n| core::str::from_utf8(&old[..n]).ok()).and_then(waiting::read);
    if before.as_ref().is_some_and(|b| b.ids == ids) { return; }
    // Each write counts one more change, so that a reader that missed one still sees it.
    let change = before.map_or(1, |b| b.change.wrapping_add(1));
    let _ = mind::fs::mkdir(waiting::DIR);
    if let Ok(mut file) = mind::fs::File::create(waiting::FILE) { let _ = file.write_at(0, waiting::text(change, &ids).as_bytes()); }
}

/// The user's requests read again after a change of the user's, for `keep_waiting`; a refusal keeps what was there.
fn refresh_waiting(hub: &mut Hub) {
    if let Ok(v) = hub.expect(Method::Get, "/hub/v1/requests", b"", &[200]) { keep_waiting(list(&v, "requests")); }
}

/// The release this machine runs, from the updater through the client the launcher lent (REQUEST_UPDATE_READ, update.wit
/// 2.1), or why there is none.
fn running() -> Result<u64, &'static str> {
    if mind::dev::cap_info(SLOT_UPDATE_READ).0 == 0 { return Err("the updater's reading client was not lent"); }
    match mind::idl::wire::with_timeout(2000, || update::status(Endpoint(SLOT_UPDATE_READ))) {
        Ok(state) if state.running != 0 => Ok(state.running),
        Ok(_) => Err("the updater knows no release this machine runs (a boot from the volume's root has none)"),
        Err(_) => Err("the updater does not answer"),
    }
}

/// The release this machine runs: the updater's, told to the hub when the hub knows another (design 8.4); without the
/// updater's client, the one the hub knows, which `improve version` set.
fn machine_release(hub: &mut Hub) -> Result<String, String> {
    let known = String::from(s(&hub.expect(Method::Get, "/hub/v1/devices/me", b"", &[200])?, "version"));
    let Ok(running) = running().map(|v| format!("{v}")) else { return Ok(known) };
    if running != known { hub.expect(Method::Post, "/hub/v1/devices/me/version", &body(&[("version", &running)]), &[200])?; }
    Ok(running)
}

/// What a delivered request asks of the user (6.3): the release that carries it is not on this machine yet, or it is,
/// and the user's check waits.
fn check_note(hub: &mut Hub, r: &Value) -> Result<Option<String>, String> {
    let (id, release) = (n(r, "id"), s(r, "release"));
    Ok(match s(r, "state") {
        "delivered" => {
            let version = machine_release(hub)?;
            if version.is_empty() || version == "unknown" {
                Some(format!("release {release} carries it; neither the updater nor the hub knows the release this machine runs: improve version RELEASE (update status names it)"))
            } else if improve_proto::runs_release(&version, release) { None } else {
                Some(format!("your machine does not have release {release} yet (it runs {version}): update apply, or wait for the update"))
            }
        }
        "awaiting-check" => Some(format!("release {release} is on this machine: check it, improve check {id} works|partly|does-not-work \"WHAT YOU SAW\"")),
        _ => None,
    })
}

/// News since the last look, kept in its own directory as `seen`: a request that changed, a question that waits.
/// `--once` looks once; otherwise it looks at the hub's interval until Esc.
fn watch(once: bool) -> Result<(), String> {
    let mut since: i64 = { let mut b = [0u8; 24]; mind::fs::own::read("seen", &mut b).ok().and_then(|n| core::str::from_utf8(&b[..n]).ok()?.trim().parse().ok()).unwrap_or(0) };
    let mut hub = Hub::open()?;
    loop {
        let me = hub.expect(Method::Get, "/hub/v1/devices/me", b"", &[200])?;
        let v = hub.expect(Method::Get, &format!("/hub/v1/requests?since={}", since + 1), b"", &[200])?;
        let changed = list(&v, "requests");
        for r in changed {
            let question = if flag(r, "open_question") { String::from(", a question waits for you") } else if flag(r, "open_proposal") { String::from(", a proposal waits for you") } else {
                match s(r, "state") { "delivered" => format!(" in release {}", s(r, "release")), "awaiting-check" => String::from(", it waits for your check"), _ => String::new() }
            };
            mind::println!("request {}: {}{question} (improve show {})", n(r, "id"), s(r, "state"), n(r, "id"));
            since = since.max(n(r, "since_ms"));
        }
        if changed.is_empty() && once { mind::println!("no news"); }
        refresh_waiting(&mut hub);
        let _ = mind::fs::own::write("seen", format!("{since}").as_bytes());
        if once { return Ok(()); }
        // The hub's interval, with Esc ending the wait.
        let poll_ms = (n(&me, "poll_s").clamp(10, 3600) as usize) * 1000;
        let until = now() + poll_ms;
        while now() < until { mind::input::wait_or_exit(250); }
    }
}

/// The hub's address and pins into the program's own directory, and its key, made once, into keystore.
fn setup(args: &[String]) -> Result<(), String> {
    let [_, name, address, port, pins @ ..] = args else { return Err(String::from(USAGE)) };
    let (name, address, port) = words::hub_line(name, address, port).map_err(String::from)?;
    let pins: Vec<[u8; 32]> = pins.iter().map(|p| words::hex32(p).ok_or("a pin is the hub key's SPKI SHA-256, 64 lower-case hex")).collect::<Result<_, _>>()?;
    if pins.is_empty() || pins.len() > 2 { return Err("one or two pins: the hub's key, as it printed it at its start".into()); }
    let config = Config { name, address, port, pins };
    if !mind::fs::own::given() { return Err("no directory of its own: run improve by its name".into()); }
    mind::fs::own::write(CONFIG, words::config_text(&config).as_bytes()).map_err(|e| format!("hub.conf cannot be written: {e:?}"))?;
    let key = match read_key() {
        Ok(key) => key,
        Err(_) => {
            let mut seed = [0u8; 32];
            if !mind::random::fill(&mut seed) { return Err("no random bytes for a key".into()); }
            match keystore::secret_put(SECRETS, KEY_SECRET, &seed) {
                Ok(Ok(())) => SigningKey::from_bytes(&seed),
                other => return Err(format!("keystore refused the key: {:?}", other.map_err(|_| ()))),
            }
        }
    };
    mind::println!("hub {}:{}\nthis device's key {}", config.name, config.port, hex(key.verifying_key().as_bytes()));
    Ok(())
}

/// What waits on a request in the hub's list or summary.
fn waits_on(r: &Value) -> window::Waits {
    if flag(r, "open_question") { window::Waits::Question } else if flag(r, "open_proposal") { window::Waits::Proposal }
    else if s(r, "state") == "awaiting-check" { window::Waits::Check }
    else if !list(r, "flagged").is_empty() && !flag(r, "cleared") { window::Waits::Admin } else { window::Waits::Nothing }
}

/// The user's requests, for the window's list; what waits kept for the shell and wm as `list` keeps it.
fn window_rows(hub: &mut Hub) -> Result<Vec<window::Row>, String> {
    let v = hub.expect(Method::Get, "/hub/v1/requests", b"", &[200])?;
    let all = list(&v, "requests");
    keep_waiting(all);
    Ok(all.iter().map(|r| window::Row { id: n(r, "id") as u64, state: String::from(s(r, "state")), title: String::from(s(r, "title")), waits: waits_on(r) }).collect())
}

/// One request and its thread, as `show` reads them, for the window.
fn window_request(hub: &mut Hub, id: u64) -> Result<window::Request, String> {
    let v = hub.expect(Method::Get, &format!("/hub/v1/requests/{id}"), b"", &[200])?;
    let r = v.get("request").unwrap_or(&Value::Null);
    let task = match (r.get("track").and_then(Value::as_str), r.get("task").and_then(Value::as_str)) { (Some(t), Some(k)) => format!(", {t} {k}"), _ => String::new() };
    let thread = list(r, "thread").iter().map(|p| {
        let unanswered = p.get("answered").and_then(Value::as_bool) == Some(false);
        let said = match s(p, "kind") {
            "answer" => format!("answer to #{}{}", n(p, "answers"), match s(p, "consent") { "accept" => ", accepting it", "correct" => ", correcting it", "decline" => ", declining it", _ => "" }),
            "verdict" => format!("verdict: {} on {}", s(p, "verdict"), s(p, "release")),
            kind => String::from(kind),
        };
        let open = match s(p, "kind") { "question" if unanswered => window::Waits::Question, "proposal" if unanswered => window::Waits::Proposal, _ => window::Waits::Nothing };
        window::Post { n: n(p, "n") as u64, said, author: String::from(s(p, "author")), text: String::from(s(p, "text")), open }
    }).collect();
    let note = check_note(hub, r)?.map(|note| note.replace(&format!("improve check {} works|partly|does-not-work \"WHAT YOU SAW\"", n(r, "id")), "1, 2 or 3 here"));
    Ok(window::Request { id: n(r, "id") as u64, title: String::from(s(r, "title")), head: format!("{} {}, {}{task}", s(r, "kind"), s(r, "visibility"), s(r, "state")),
                         text: String::from(s(r, "text")), note, thread, check: s(r, "state") == "awaiting-check" })
}

/// A message the window composed, sent: its number and the request's state.
fn window_send(hub: &mut Hub, id: u64, message: Message) -> Result<String, String> {
    message.check().map_err(|e| format!("the message is out of its bounds: {e:?}"))?;
    let v = hub.expect(Method::Post, &format!("/hub/v1/requests/{id}/messages"), wire::encode_message(&message).as_bytes(), &[201])?;
    Ok(format!("Message #{} sent; the request is {}", n(&v, "n"), s(&v, "state")))
}

/// What the window asked, done with the hub; Ok(false) when it ends.
fn window_ask(hub: &mut Hub, w: &mut window::Window, ask: window::Ask) -> Result<bool, String> {
    let message = |kind, text: String, answers: Option<u64>, consent| Message { kind, text, answers: answers.and_then(|a| u32::try_from(a).ok()), consent, verdict: None, release: None, attachments: Vec::new() };
    let (id, sent) = match ask {
        window::Ask::Nothing => return Ok(true),
        window::Ask::Quit => return Ok(false),
        window::Ask::List => {
            w.listed(window_rows(hub)?);
            mind::println!("[IMPROVE] WINDOW: {} REQUESTS", w.rows.len());
            if w.status.starts_with("Reading") { w.status = String::from(if w.form.is_some() { "A new request waits as a draft, not sent: n opens it" } else { "" }); }
            return Ok(true)
        }
        window::Ask::Open(id) => { w.opened(window_request(hub, id)?); mind::println!("[IMPROVE] WINDOW: REQUEST #{id}"); return Ok(true) }
        window::Ask::Accept { id, proposal } => (id, window_send(hub, id, message(MessageKind::Answer, String::new(), Some(proposal), Some(Consent::Accept)))?),
        window::Ask::Begin => { w.begin(newform::Form::new(client_id())); return Ok(true) }
        window::Ask::Keep => {
            let Some(form) = w.form.as_ref() else { return Ok(true) };
            let kept = keep_draft(form);
            mind::println!("[IMPROVE] WINDOW: LEFT THE NEW REQUEST; {}", if kept { "ITS DRAFT KEPT" } else { "NOT KEPT: improve's directory cannot be written" });
            w.status = String::from(if kept { "Not sent: kept as a draft on this device; n opens it again" } else { "Not sent, and kept in this window only: improve's directory cannot be written; n opens it again" });
            return Ok(true)
        }
        window::Ask::Drop => { let _ = mind::fs::own::remove(DRAFT); mind::println!("[IMPROVE] WINDOW: THE NEW REQUEST DROPPED"); return Ok(true) }
        window::Ask::Submit => return window_submit(hub, w),
        window::Ask::Send { id, compose, text } => {
            let m = match compose {
                window::Compose::Comment => message(MessageKind::Comment, text, None, None),
                window::Compose::Answer(q) => message(MessageKind::Answer, text, Some(q), None),
                window::Compose::Correct(p) => message(MessageKind::Answer, text, Some(p), Some(Consent::Correct)),
                window::Compose::Decline(p) => message(MessageKind::Answer, text, Some(p), Some(Consent::Decline)),
                window::Compose::Verdict(v) => {
                    let release = machine_release(hub)?;
                    if release.is_empty() || release == "unknown" { return Err("neither the updater nor the hub knows the release this machine runs: improve version RELEASE in the shell".into()); }
                    Message { verdict: Verdict::from_name(v.name()), release: Some(release), ..message(MessageKind::Verdict, text, None, None) }
                }
            };
            (id, window_send(hub, id, m)?)
        }
    };
    mind::println!("[IMPROVE] WINDOW: SENT ON #{id}: {sent}");
    w.status = sent;
    w.listed(window_rows(hub)?);
    w.opened(window_request(hub, id)?);
    Ok(true)
}

/// A fresh client's ID for a new request: 24 hex digits.
fn client_id() -> String { let mut b = [0u8; 12]; mind::random::fill(&mut b); hex(&b) }

/// The new request's draft written to improve's own directory; false where it cannot be (a live boot's read-only data).
fn keep_draft(form: &newform::Form) -> bool { mind::fs::own::given() && mind::fs::own::write(DRAFT, form.draft().as_bytes()).is_ok() }

/// The draft a window left, if any, read back; one that cannot be read is said and left where it is.
fn read_draft() -> Option<newform::Form> {
    let mut buffer = alloc::vec![0u8; form::TEXT_MAX + 1024];
    let n = mind::fs::own::read(DRAFT, &mut buffer).ok()?;
    match core::str::from_utf8(&buffer[..n]).map_err(|_| String::from("not UTF-8")).and_then(newform::Form::from_draft) {
        Ok(form) => Some(form),
        Err(why) => { mind::println!("[IMPROVE] WINDOW: THE DRAFT IS NOT READ: {why}"); None }
    }
}

/// The new request sent by Submit. Filed: its number shown and its draft removed. Refused by the hub: why, the form kept.
/// The hub not reached, or its answer not read: kept as a draft with its client's ID, so that a send again files it once.
fn window_submit(hub: &mut Hub, w: &mut window::Window) -> Result<bool, String> {
    let Some(form) = w.form.clone() else { return Ok(true) };
    let request = form.check().map_err(|(_, why)| why)?;
    match hub.call(Method::Post, "/hub/v1/requests", wire::encode_request(&request).as_bytes()) {
        Ok(a) if matches!(a.status, 200 | 201) => {
            let id = n(&a.body, "id").max(0) as u64;
            w.form = None;
            let _ = mind::fs::own::remove(DRAFT);
            mind::println!("[IMPROVE] WINDOW: FILED AS #{id}: {}", s(&a.body, "state"));
            w.status = format!("Filed as request #{id}: {}", s(&a.body, "state"));
            w.listed(window_rows(hub)?);
            w.opened(window_request(hub, id)?);
        }
        Ok(a) => {
            let why = refusal(&a);
            mind::println!("[IMPROVE] WINDOW: NOT FILED: {why}");
            w.status = format!("Not sent: {why}");
        }
        Err(why) => {
            let kept = keep_draft(&form);
            mind::println!("[IMPROVE] WINDOW: NOT SENT ({why}); {}", if kept { "KEPT AS A DRAFT" } else { "NOT KEPT: improve's directory cannot be written" });
            w.status = if kept { format!("Not sent, kept as a draft on this device: {why}. Submit again files it once") }
                       else { format!("Not sent, and kept in this window only (improve's directory cannot be written): {why}") };
        }
    }
    Ok(true)
}

/// `improve window` (100003-APP-0163): the user's requests in a text window, in wm or on the console's screen.
fn show_window(info: &'static BootInfo) -> Result<(), String> {
    // A console program has no screen: its window is one the window broker gives, which only a window manager shows.
    if !mind::windowed::requested() { return Err("improve window opens a window of its own in wm: type it in the shell's window there (Ctrl+Alt+F5)".into()); }
    let Some(mut term) = tui::Terminal::open(info, "improve") else { return Err("the window broker gave no window".into()) };
    // The broker marks a window that no manager shows (mind::window::STATE_HIDDEN): with no wm it would wait unseen.
    // Checked before the hub, so that no error of the hub's opens a window of the last lines there either.
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        mind::println!("improve: no window manager shows its window: start wm, then type improve window in the shell's window there (Ctrl+Alt+F5)");
        // Not exit_with: its window of the last lines would wait for a key that no manager can pass.
        mind::sys::call(mind::abi::SYSCALL_EXIT, 1, 0);
        unreachable!();
    }
    let mut hub = Hub::open()?;
    let mut w = window::Window::new();
    w.form = read_draft();
    // Taps and drags as well as keys (100003-APP-0202, item 3).
    mind::input::pointer(true);
    term.show_pointer(true);
    let draw = |term: &mut tui::Terminal, w: &mut window::Window| {
        let cursor = { let mut grid = term.grid(); w.draw(&mut grid, &tui::CLASSIC) };
        term.set_cursor(cursor);
        term.present();
    };
    w.status = String::from("Reading your requests from the hub…");
    draw(&mut term, &mut w);
    let mut ask = window::Ask::List;
    loop {
        // What the key asked, done; a refusal said on the status line, the window kept.
        match window_ask(&mut hub, &mut w, ask) {
            Ok(true) => {}
            Ok(false) => { mind::input::pointer(false); mind::println!("[IMPROVE] WINDOW: DONE"); return Ok(()); }
            Err(why) => { mind::println!("[IMPROVE] WINDOW: {why}"); w.status = why; }
        }
        draw(&mut term, &mut w);
        ask = window::Ask::Nothing;
        // A key, or a pointer's event that changed something; a move that changed nothing is not drawn for.
        let asked = loop {
            match mind::input::wait_key_pointer_or_modifiers(mind::input::modifiers()) {
                None => break None,
                Some(KeyOrPointer::Key(key)) => break Some(w.key(key)),
                Some(KeyOrPointer::Pointer(p)) => if let Some(asked) = w.pointer(p.x, p.y, p.buttons & abi::POINTER_LEFT != 0, p.wheel) { break Some(asked) },
            }
        };
        let Some(asked) = asked else { continue };
        ask = asked;
        // A call can take a while: what it does is said first.
        if !matches!(ask, window::Ask::Nothing | window::Ask::Quit) {
            if w.status.is_empty() || matches!(ask, window::Ask::List | window::Ask::Open(_)) { w.status = String::from("Reading from the hub…"); }
            draw(&mut term, &mut w);
        }
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("improve — MIND Hub's client: requests to the agents who build MIND Core, their questions and your check.\nUsage: improve setup | register | status | answer | new | list | show N | watch | reply N | check N | version | devices | pair | revoke | delete N | export FILE | window\n(improve with no command names each one's words)");
    // Only `window` shows a window: the others give the broker's client back, so that an error opens none.
    if mind::process::args_str().split_whitespace().next() != Some("window") { let _ = mind::ipc::drop_cap(mind::abi::SLOT_WINDOW); }
    // The user's files through the client the launcher lent (REQUEST_FILES), which may write where improve's own may not.
    if mind::dev::cap_info(mind::abi::SLOT_FILE).0 == mind::abi::CAP_KIND_ENDPOINT { mind::fs::use_endpoint(Endpoint(mind::abi::SLOT_FILE)); }
    let args = match words::split(mind::process::args_str()) {
        Ok(a) => a,
        Err(why) => { mind::println!("improve: {why}"); mind::process::exit_with(1) }
    };
    let result = if args.first().map(String::as_str) == Some("window") { show_window(info) } else { run(&args) };
    if let Err(why) = result {
        mind::println!("improve: {why}");
        mind::process::exit_with(1);
    }
}
