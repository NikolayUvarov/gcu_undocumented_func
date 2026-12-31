//! Host tests of the SSH server's role (112-NET-0071) against OpenSSH's client: the server runs in a thread on
//! 127.0.0.1 with a test owner (one listed key, a console of three commands, a temporary directory as its files), and
//! `ssh`, `scp` and `sftp` talk to it with keys ssh-keygen makes. Checked: the host key as known_hosts names it; a
//! command run; a console with a terminal; an unlisted key, a password and a key without the console's right refused;
//! a file copied up and down whole with scp (SFTP), sftp's directory work, a path outside the root refused; each login,
//! refusal and write in the owner's log. Keys exchanged again (265-NET-0112): at OpenSSH's client's bound and at the
//! server's own, and an exchange whose algorithms do not agree ending the session with its reason, in both roles.
//! Needs OpenSSH's client from 8.7 (`MIND_SSH`, default ssh; `scp -s`) and ssh-keygen.
#![cfg(feature = "server")]
use ssh::server::{self, Attrs, Event, Files, Owner, Rights, NO_SUCH_FILE, PERMISSION_DENIED, FAILURE};
mod common;
use common::Driven;
use ssh::{Answer, Error, Io, Keys, Purpose};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 { out.push(if i <= chunk.len() { B64[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); }
    }
    out
}

fn unbase64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut n, mut bits) = (0u32, 0);
    for c in text.bytes().take_while(|&c| c != b'=') {
        n = n << 6 | B64.iter().position(|&b| b == c).expect("base64") as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((n >> bits) as u8); }
    }
    out
}

fn random(out: &mut [u8]) -> bool { std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).is_ok() }

struct Tcp(TcpStream);

impl Io for Tcp {
    fn send(&mut self, data: &[u8]) -> Result<(), Error> { self.0.write_all(data).map_err(|_| Error::Io) }
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        loop {
            match self.0.read(buffer) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                other => return other.map_err(|_| Error::Io),
            }
        }
    }
}

struct HostKey(ed25519_dalek::SigningKey);

impl Keys for HostKey {
    fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }
    fn sign(&mut self, data: &[u8]) -> Option<[u8; 64]> {
        use ed25519_dalek::Signer;
        // The host key signs the exchange hash alone: 32 bytes.
        assert_eq!(data.len(), 32, "the host key signs an exchange hash");
        Some(self.0.sign(data).to_bytes())
    }
}

// The owner's files: a directory on the host, below which every path is.
struct Dir { root: PathBuf, open: HashMap<u32, std::fs::File>, next: u32 }

fn host(e: std::io::Error) -> u32 { if e.kind() == std::io::ErrorKind::NotFound { NO_SUCH_FILE } else { FAILURE } }

impl Dir {
    fn at(&self, path: &str) -> PathBuf { self.root.join(path.trim_start_matches('/')) }
    fn attrs(m: &std::fs::Metadata) -> Attrs { Attrs { size: m.len(), directory: m.is_dir(), modified: 0 } }
}

impl Files for Dir {
    fn open(&mut self, path: &str, write: bool, create: bool, truncate: bool) -> Result<u32, u32> {
        let file = std::fs::OpenOptions::new().read(true).write(write).create(create && write).truncate(truncate && write).open(self.at(path)).map_err(host)?;
        self.next += 1;
        self.open.insert(self.next, file);
        Ok(self.next)
    }
    fn read(&mut self, handle: u32, offset: u64, out: &mut [u8]) -> Result<usize, u32> {
        use std::os::unix::fs::FileExt;
        self.open.get(&handle).ok_or(FAILURE)?.read_at(out, offset).map_err(host)
    }
    fn write(&mut self, handle: u32, offset: u64, data: &[u8]) -> Result<(), u32> {
        use std::os::unix::fs::FileExt;
        self.open.get(&handle).ok_or(FAILURE)?.write_all_at(data, offset).map_err(host)
    }
    fn close(&mut self, handle: u32) -> Result<(), u32> { self.open.remove(&handle).map(drop).ok_or(FAILURE) }
    fn stat(&mut self, path: &str) -> Result<Attrs, u32> { std::fs::metadata(self.at(path)).map(|m| Dir::attrs(&m)).map_err(host) }
    fn fstat(&mut self, handle: u32) -> Result<Attrs, u32> { self.open.get(&handle).ok_or(FAILURE)?.metadata().map(|m| Dir::attrs(&m)).map_err(host) }
    fn list(&mut self, path: &str) -> Result<Vec<(String, Attrs)>, u32> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(self.at(path)).map_err(host)? {
            let entry = entry.map_err(host)?;
            out.push((entry.file_name().to_string_lossy().into_owned(), Dir::attrs(&entry.metadata().map_err(host)?)));
        }
        Ok(out)
    }
    fn remove(&mut self, path: &str) -> Result<(), u32> { std::fs::remove_file(self.at(path)).map_err(host) }
    fn mkdir(&mut self, path: &str) -> Result<(), u32> { std::fs::create_dir(self.at(path)).map_err(host) }
    fn rmdir(&mut self, path: &str) -> Result<(), u32> { std::fs::remove_dir(self.at(path)).map_err(host) }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), u32> { if to == "/" { return Err(PERMISSION_DENIED); } std::fs::rename(self.at(from), self.at(to)).map_err(host) }
}

struct TestOwner { keys: Vec<([u8; 32], Rights)>, files: Dir, log: Arc<Mutex<Vec<String>>> }

impl Owner for TestOwner {
    fn rights(&mut self, user: &[u8], key: &[u8; 32]) -> Option<Rights> {
        if user != b"mind" { return None; }
        self.keys.iter().find(|(k, _)| k == key).map(|&(_, r)| r)
    }
    fn command(&mut self, line: &str, out: &mut dyn FnMut(&[u8])) -> bool {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("echo", rest) => out(format!("{rest}\n").as_bytes()),
            ("ps", _) => out(b"PID NAME\n1 init\n"),
            ("exit", _) => return false,
            _ => out(b"ERROR: UNKNOWN COMMAND\n"),
        }
        true
    }
    fn prompt(&self) -> &str { "MIND> " }
    fn files(&mut self) -> &mut dyn Files { &mut self.files }
    fn event(&mut self, event: Event<'_>) {
        let line = match event {
            Event::Login { user, key } => format!("LOGIN {} SHA256:{}", String::from_utf8_lossy(user), base64(&key).trim_end_matches('=')),
            Event::Refused { user, why } => format!("REFUSED {} ({why})", String::from_utf8_lossy(user)),
            Event::Command { line } => format!("COMMAND {line}"),
            Event::Wrote { path } => format!("WROTE {path}"),
            Event::Removed { path } => format!("REMOVED {path}"),
            Event::End { why } => format!("END {why}"),
        };
        self.log.lock().unwrap().push(line);
    }
}

// The seed of the key this crate's own client logs in with.
const OUR_CLIENT: [u8; 32] = [3; 32];

struct ClientKey(ed25519_dalek::SigningKey);

impl Keys for ClientKey {
    fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }
    fn sign(&mut self, data: &[u8]) -> Option<[u8; 64]> { use ed25519_dalek::Signer; Some(self.0.sign(data).to_bytes()) }
}

struct Fixture { dir: PathBuf, port: u16, log: Arc<Mutex<Vec<String>>>, files: PathBuf, host: [u8; 32] }

fn keygen(path: &Path) -> [u8; 32] {
    let made = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-C", "test", "-f"]).arg(path).status().expect("ssh-keygen");
    assert!(made.success());
    let public = std::fs::read_to_string(path.with_extension("pub")).unwrap();
    let blob = unbase64(public.split_whitespace().nth(1).unwrap());
    blob[blob.len() - 32..].try_into().unwrap()
}

// A server with two listed keys (the console and files, the files alone) and one key that is not listed.
fn start(tag: &str) -> Fixture { start_with(tag, None) }

// As `start`, the server exchanging keys again past `limit` bytes either way when given.
fn start_with(tag: &str, limit: Option<u64>) -> Fixture {
    let dir = std::env::temp_dir().join(format!("mind-sshd-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let both = keygen(&dir.join("both"));
    let only_files = keygen(&dir.join("files-only"));
    let only_console = keygen(&dir.join("console-only"));
    let _ = keygen(&dir.join("stranger"));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let seed = [7u8; 32];
    let host = ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes();
    let (thread_log, root) = (log.clone(), files.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let ours = ed25519_dalek::SigningKey::from_bytes(&OUR_CLIENT).verifying_key().to_bytes();
            let mut owner = TestOwner { keys: vec![(both, Rights { console: true, files: true }), (only_files, Rights { console: false, files: true }), (only_console, Rights { console: true, files: false }), (ours, Rights { console: true, files: true })],
                                        files: Dir { root: root.clone(), open: HashMap::new(), next: 0 }, log: thread_log.clone() };
            // Each connection in a thread of its own, as `sshd` serves several in turn.
            std::thread::spawn(move || common::serve(Tcp(stream), &mut HostKey(ed25519_dalek::SigningKey::from_bytes(&seed)), &mut owner, random, limit));
        }
    });
    // known_hosts names the host key as the server's own: StrictHostKeyChecking=yes then proves its signature.
    let blob = ssh::login::key_blob(&host);
    std::fs::write(dir.join("known_hosts"), format!("[127.0.0.1]:{port} ssh-ed25519 {}\n", base64(&blob))).unwrap();
    Fixture { dir, port, log, files, host }
}

impl Fixture {
    fn options(&self, key: &str) -> Vec<String> {
        ["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "-o", "IdentitiesOnly=yes", "-o", "LogLevel=ERROR", "-o", "ConnectTimeout=20"]
            .iter().map(|s| s.to_string())
            .chain(["-o".into(), format!("UserKnownHostsFile={}", self.dir.join("known_hosts").display()), "-i".into(), self.dir.join(key).display().to_string()])
            .collect()
    }
    fn ssh(&self, key: &str, extra: &[&str], stdin: &[u8]) -> Output {
        let mut child = Command::new(std::env::var("MIND_SSH").unwrap_or("ssh".into())).args(self.options(key)).args(["-p", &self.port.to_string()]).args(extra)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("ssh");
        child.stdin.take().unwrap().write_all(stdin).unwrap();
        child.wait_with_output().unwrap()
    }
    // The old SCP protocol, the default until OpenSSH 9.0 (265-NET-0115).
    fn old_scp(&self, key: &str, more: &[&str], from: &str, to: &str) -> Output {
        Command::new("scp").args(self.options(key)).args(more).args(["-O", "-P", &self.port.to_string(), from, to]).output().expect("scp")
    }
    // `-s`: SFTP, which scp uses by default only from OpenSSH 9.0; the old one is `old_scp`'s.
    fn scp(&self, key: &str, from: &str, to: &str) -> Output {
        Command::new("scp").args(self.options(key)).args(["-s", "-P", &self.port.to_string(), from, to]).output().expect("scp")
    }
    fn log(&self) -> String { self.log.lock().unwrap().join("\n") }
    // scp with OpenSSH's debug log and more options: how many key exchanges it finished, from its log.
    fn scp_counted(&self, key: &str, more: &[&str], from: &str, to: &str) -> (Output, usize) {
        let mut options = self.options(key);
        let at = options.iter().position(|o| o == "LogLevel=ERROR").unwrap();
        options.drain(at - 1..=at);
        let o = Command::new("scp").args(&options).args(["-o", "LogLevel=DEBUG1"]).args(more).args(["-s", "-P", &self.port.to_string(), from, to]).output().expect("scp");
        let exchanges = String::from_utf8_lossy(&o.stderr).matches("SSH2_MSG_NEWKEYS received").count();
        (o, exchanges)
    }
    // The owner's log, once it holds `line` (the server's thread may still be ending).
    fn logged(&self, line: &str) -> String {
        for _ in 0..200 { if self.log().contains(line) { break; } std::thread::sleep(std::time::Duration::from_millis(25)); }
        self.log()
    }
}

// 16 MiB up with scp and back, `more` given to it: the exchanges OpenSSH finished each way.
fn sixteen_mib(f: &Fixture, more: &[&str]) -> (usize, usize) {
    let data: Vec<u8> = (0..16u32 << 20).map(|i| (i * 31 + i / 4093) as u8).collect();
    let (local, back) = (f.dir.join("sixteen.bin"), f.dir.join("sixteen-back.bin"));
    std::fs::write(&local, &data).unwrap();
    let (o, up) = f.scp_counted("files-only", more, local.to_str().unwrap(), "mind@127.0.0.1:/sixteen.bin");
    assert!(o.status.success(), "{}\n{}", text(&o), f.log());
    let (o, down) = f.scp_counted("files-only", more, "mind@127.0.0.1:/sixteen.bin", back.to_str().unwrap());
    assert!(o.status.success(), "{}\n{}", text(&o), f.log());
    use sha2::Digest;
    let sum = |d: &[u8]| -> [u8; 32] { sha2::Sha256::digest(d).into() };
    assert_eq!(sum(&std::fs::read(f.files.join("sixteen.bin")).unwrap()), sum(&data), "written whole");
    assert_eq!(sum(&std::fs::read(&back).unwrap()), sum(&data), "read back whole");
    (up, down)
}

// A KEXINIT whose ciphers this crate does not have.
fn kexinit_without_our_cipher() -> Vec<u8> {
    let mut w = ssh::wire::Writer::new(20);
    w.raw(&[1; 16]);
    for list in [&b"curve25519-sha256"[..], b"ssh-ed25519", b"aes128-ctr", b"aes128-ctr", b"hmac-sha2-256", b"hmac-sha2-256", b"none", b"none", b"", b""] { w.string(list); }
    w.bool(false).u32(0);
    w.data
}

fn text(o: &Output) -> String { format!("status {:?}\nout: {}\nerr: {}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)) }

#[test]
fn a_command_and_a_console() {
    let f = start("console");
    assert_eq!(f.host, ed25519_dalek::SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes());
    let o = f.ssh("both", &["mind@127.0.0.1", "echo", "hello", "mind"], b"");
    assert!(o.status.success() && o.stdout == b"hello mind\n", "{}\n{}", text(&o), f.log());
    let o = f.ssh("both", &["mind@127.0.0.1", "ps"], b"");
    assert_eq!(String::from_utf8_lossy(&o.stdout), "PID NAME\n1 init\n", "{}", text(&o));
    // A console with a terminal: each key echoed, lines CR LF, `exit` ends it.
    let o = f.ssh("both", &["-tt", "mind@127.0.0.1"], b"echo one\nnosuch\nexit\n");
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("MIND> echo one\r\none\r\nMIND> nosuch\r\nERROR: UNKNOWN COMMAND\r\nMIND> exit\r\n"), "{}", text(&o));
    let log = f.log();
    assert!(log.contains("LOGIN mind SHA256:") && log.contains("COMMAND echo hello mind") && log.contains("COMMAND nosuch") && log.contains("END closed"), "{log}");
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn a_console_edits_its_line() {
    // 265-NET-0113, through OpenSSH's client with a terminal: Cyrillic whole, the keys, the lines before, the bound.
    let f = start("editing");
    let long = "ж".repeat(server::LINE_MAX + 9);
    let keys = format!("echo Привет, мир\necho two\x1b[D\x1b[D\x1b[3~T\x1b[1;5D\x1b[1;5D\x1b[C\x7fE\x1b[F!\n\x1b[A\x1b[A\n\x1b[A\x1b[A?\n{long}\nexit\n");
    let o = f.ssh("both", &["-tt", "mind@127.0.0.1"], keys.as_bytes());
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("MIND> echo Привет, мир\r\nПривет, мир\r\nMIND> echo two"), "{}", text(&o));
    let log = f.log();
    let commands: Vec<&str> = log.lines().filter_map(|l| l.strip_prefix("COMMAND ")).collect();
    let bound = "ж".repeat(server::LINE_MAX);
    assert_eq!(commands, ["echo Привет, мир", "Echo tTo!", "echo Привет, мир", "Echo tTo!?", &bound, "exit"], "{}", text(&o));
    // One command, given with the login, is bounded in characters as well.
    let o = f.ssh("both", &["mind@127.0.0.1", &format!("echo {}", "ж".repeat(server::LINE_MAX - 5))], b"");
    assert!(o.status.success() && o.stdout.len() == 2 * (server::LINE_MAX - 5) + 1, "{}", o.stdout.len());
    let o = f.ssh("both", &["mind@127.0.0.1", &format!("echo {}", "ж".repeat(server::LINE_MAX - 4))], b"");
    assert!(!o.status.success() && o.stdout.is_empty(), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn several_channels_in_one_connection() {
    // 265-NET-0114: OpenSSH's connection sharing (ControlMaster) opens each later session as a channel of the first.
    let f = start("channels");
    let control = f.dir.join("control");
    let shared = |master: &str| ["-o".to_string(), format!("ControlPath={}", control.display()), "-o".into(), format!("ControlMaster={master}")];
    let port = f.port.to_string();
    // The first: a console with a terminal, its keys typed below while the others run.
    let mut console = Command::new("ssh").args(f.options("both")).args(shared("yes")).args(["-tt", "-p", &port, "mind@127.0.0.1"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    for _ in 0..400 { if control.exists() { break; } std::thread::sleep(std::time::Duration::from_millis(25)); }
    let (local, back) = (f.dir.join("blob.bin"), f.dir.join("back.bin"));
    let data: Vec<u8> = (0..20_000_000u32).map(|i| (i * 31 % 251) as u8).collect();
    std::fs::write(&local, &data).unwrap();
    let copy = |old: bool, from: &str, to: &str| Command::new("scp").args(f.options("both")).args(shared("no")).args([if old { "-O" } else { "-s" }, "-P", &port, from, to]).spawn().unwrap();
    let mut up = copy(false, local.to_str().unwrap(), "mind@127.0.0.1:/up.bin");
    let mut old = copy(true, local.to_str().unwrap(), "mind@127.0.0.1:/old.bin");
    let mut keys = console.stdin.take().unwrap();
    let mut lines = 0;
    while up.try_wait().unwrap().is_none() || old.try_wait().unwrap().is_none() {
        writeln!(keys, "echo {lines}").unwrap();
        lines += 1;
        f.logged(&format!("COMMAND echo {}", lines - 1));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(up.wait().unwrap().success() && old.wait().unwrap().success(), "{}", f.log());
    for name in ["up.bin", "old.bin"] { assert!(std::fs::read(f.files.join(name)).unwrap() == data, "{name} written whole"); }
    assert!(copy(false, "mind@127.0.0.1:/up.bin", back.to_str().unwrap()).wait().unwrap().success());
    assert!(std::fs::read(&back).unwrap() == data, "read back whole");
    // Every line ran while the copies went on: the console waited for neither.
    let log = f.log();
    let at = |line: &str| log.lines().position(|l| l == line).unwrap_or_else(|| panic!("{line}: {log}"));
    assert!(lines > 5 && at("WROTE /up.bin") < at(&format!("COMMAND echo {}", lines - 1)), "{lines} lines");
    // One connection, one login: the channels are its own.
    assert_eq!(log.matches("LOGIN mind").count(), 1, "{log}");
    keys.write_all(b"exit\n").unwrap();
    let o = console.wait_with_output().unwrap();
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("echo 0\r\n0\r\n"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&f.dir);
}

// A transport logged in with this crate's client key, its channels opened and driven by hand.
struct Raw { t: ssh::transport::Transport<Tcp>, random: fn(&mut [u8]) -> bool }

impl Raw {
    fn login(f: &Fixture) -> Raw {
        use ed25519_dalek::Signer;
        use ssh::wire::Writer;
        let mut rnd = |b: &mut [u8]| random(b);
        let mut t = ssh::transport::Transport::new(Tcp(TcpStream::connect(("127.0.0.1", f.port)).unwrap()));
        let mut kex = t.start(&mut rnd).unwrap();
        let pin: [u8; 32] = { use sha2::Digest; sha2::Sha256::digest(ssh::login::key_blob(&f.host)).into() };
        assert_eq!(t.exchange(&mut kex, Some(&pin), &mut rnd), Ok(ssh::transport::Kexed::Done));
        let key = ed25519_dalek::SigningKey::from_bytes(&OUR_CLIENT);
        let public = key.verifying_key().to_bytes();
        let mut raw = Raw { t, random };
        raw.send(Writer::new(5).string(b"ssh-userauth"));
        assert_eq!(raw.next()[0], 6);
        let mut sig = Writer::default();
        sig.string(b"ssh-ed25519").string(&key.sign(&ssh::login::signed_data(&raw.t.session_id, b"mind", &public)).to_bytes());
        raw.send(Writer::new(50).string(b"mind").string(b"ssh-connection").string(b"publickey").bool(true).string(b"ssh-ed25519").string(&ssh::login::key_blob(&public)).string(&sig.data));
        assert_eq!(raw.next(), [52]);
        raw
    }
    fn send(&mut self, w: &ssh::wire::Writer) { let random = self.random; self.t.send(&w.data, &mut |b| random(b)).unwrap(); }
    fn next(&mut self) -> Vec<u8> { let random = self.random; self.t.next(&mut |b| random(b)).unwrap() }
    // A channel with a window of `window` for the server; its number there, or the reason it was refused for.
    fn open(&mut self, window: u32) -> Result<u32, u32> {
        self.send(ssh::wire::Writer::new(90).string(b"session").u32(77).u32(window).u32(32768));
        let p = self.next();
        let mut r = ssh::wire::Reader::new(&p[1..]);
        assert_eq!(r.u32(), Ok(77));
        let n = r.u32().unwrap();
        if p[0] == 91 { Ok(n) } else { assert_eq!(p[0], 92); Err(n) }
    }
    fn sftp(&mut self, channel: u32) {
        self.send(ssh::wire::Writer::new(98).u32(channel).string(b"subsystem").bool(true).string(b"sftp"));
        assert_eq!(self.next()[0], 99);
    }
    // One SFTP request (`body` after its id) and its answer's kind and what follows its id.
    fn ask(&mut self, channel: u32, kind: u8, body: &[u8]) -> (u8, Vec<u8>) {
        let mut m = ssh::wire::Writer::new(kind);
        m.u32(1).raw(body);
        let mut framed = ssh::wire::Writer::default();
        framed.string(&m.data);
        self.send(ssh::wire::Writer::new(94).u32(channel).string(&framed.data));
        let p = self.next();
        assert_eq!(p[0], 94, "{p:?}");
        let mut r = ssh::wire::Reader::new(&p[5..]);
        let message = r.string().unwrap();
        (message[4], message[9..].to_vec())
    }
}

#[test]
fn channels_are_bounded_and_keep_to_themselves() {
    use ssh::wire::{Reader, Writer};
    let f = start("bounded");
    std::fs::write(f.files.join("a"), b"hello").unwrap();
    let mut raw = Raw::login(&f);
    let open: Vec<u32> = (0..server::CHANNELS).map(|_| raw.open(1 << 20).unwrap()).collect();
    // A fifth is refused (resource shortage), the connection goes on; one closed makes room.
    assert_eq!(raw.open(1 << 20), Err(4));
    for &c in &open[..2] { raw.sftp(c); }
    let mut body = Writer::default();
    body.string(b"/a").u32(1).u32(0);
    let (kind, handle) = raw.ask(open[0], 3, &body.data);
    assert_eq!(kind, 102);
    let mut read = Writer::default();
    read.raw(&handle).u64(0).u32(16);
    assert_eq!(raw.ask(open[0], 5, &read.data), (103, [&[0, 0, 0, 5][..], b"hello"].concat()));
    // The other channel does not reach the first one's file, by reading, by its attributes or by closing it.
    for (ask, body) in [(5, &read.data), (8, &handle), (4, &handle)] {
        let (kind, status) = raw.ask(open[1], ask, body);
        assert!(kind == 101 && Reader::new(&status).u32() == Ok(server::FAILURE), "request {ask}: {kind} {status:?}");
    }
    assert_eq!(raw.ask(open[0], 5, &read.data).0, 103);
    raw.send(Writer::new(97).u32(open[0]));
    assert_eq!(raw.next()[0], 97);
    assert_eq!(raw.open(1 << 20), Ok(open[0]));
    // More data than the window it was given ends the connection: a console whose output the client gives no room for.
    raw.send(Writer::new(97).u32(open[3]));
    assert_eq!(raw.next()[0], 97);
    let chunk = vec![b'x'; 32 * 1024];
    let stuck = raw.open(0).unwrap();
    raw.send(Writer::new(98).u32(stuck).string(b"shell").bool(true));
    let mut failed = None;
    for i in 0..64 {
        let mut w = Writer::new(94);
        w.u32(stuck).string(&chunk);
        let random = raw.random;
        if raw.t.send(&w.data, &mut |b| random(b)).is_err() { failed = Some(i); break; }
    }
    assert!(f.logged("END protocol").contains("END protocol"), "{failed:?} {}", f.log());
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn a_terminals_new_size_is_taken() {
    // The columns of `pty-req`, then of `window-change`, by where a long line goes on to the next row (a space, then CR).
    let f = start("resized");
    let pin: [u8; 32] = { use sha2::Digest; sha2::Sha256::digest(ssh::login::key_blob(&f.host)).into() };
    let mut key = ClientKey(ed25519_dalek::SigningKey::from_bytes(&OUR_CLIENT));
    let terminal = ssh::Terminal { term: b"xterm".to_vec(), cols: 20, rows: 24, command: Vec::new() };
    let mut session = Driven::connect(Purpose::Terminal(terminal), f.port, "mind", pin, &mut key).expect("logged in");
    session.read_until(&mut key, "MIND> ").unwrap();
    session.write(&mut key, b"echo 6789012345678").unwrap();
    assert_eq!(session.read_until(&mut key, "8").unwrap(), "echo 678901234 \r5678");
    session.write(&mut key, b"\r").unwrap();
    session.read_until(&mut key, "MIND> ").unwrap();
    session.client.resize(12, 24).unwrap();
    session.write(&mut key, b"echo 6789").unwrap();
    assert_eq!(session.read_until(&mut key, "9").unwrap(), "echo 6 \r789");
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn refusals() {
    let f = start("refusals");
    let o = f.ssh("stranger", &["mind@127.0.0.1", "ps"], b"");
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("Permission denied (publickey)"), "{}", text(&o));
    // A client that would use a password: the server names publickey alone, so none is sent.
    let o = f.ssh("both", &["-o", "PubkeyAuthentication=no", "-o", "PreferredAuthentications=password,keyboard-interactive", "mind@127.0.0.1", "ps"], b"");
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("Permission denied (publickey)"), "{}", text(&o));
    let o = f.ssh("both", &["root@127.0.0.1", "ps"], b"");
    assert!(!o.status.success(), "{}", text(&o));
    // The key with the files' right alone gets no console.
    let o = f.ssh("files-only", &["mind@127.0.0.1", "ps"], b"");
    assert!(!o.status.success() && o.stdout.is_empty(), "{}", text(&o));
    // A server whose host key known_hosts does not name is refused by the client.
    std::fs::write(f.dir.join("known_hosts"), format!("[127.0.0.1]:{} ssh-ed25519 {}\n", f.port, base64(&ssh::login::key_blob(&[9; 32])))).unwrap();
    let o = f.ssh("both", &["mind@127.0.0.1", "ps"], b"");
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("HOST IDENTIFICATION HAS CHANGED"), "{}", text(&o));
    let log = f.log();
    assert!(log.contains("REFUSED mind (a key not listed)") && log.contains("REFUSED root (a key not listed)"), "{log}");
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn files_with_scp_and_sftp() {
    let f = start("files");
    let local = f.dir.join("blob.bin");
    let data: Vec<u8> = (0..300_000u32).map(|i| (i * 31 % 251) as u8).collect();
    std::fs::write(&local, &data).unwrap();
    let remote = format!("mind@127.0.0.1:/blob.bin");
    let o = f.scp("files-only", local.to_str().unwrap(), &remote);
    assert!(o.status.success(), "{}\n{}", text(&o), f.log());
    assert_eq!(std::fs::read(f.files.join("blob.bin")).unwrap(), data, "written whole");
    let back = f.dir.join("back.bin");
    let o = f.scp("files-only", &remote, back.to_str().unwrap());
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(std::fs::read(&back).unwrap(), data, "read back whole");
    // Outside the root: refused, nothing written above it.
    let o = f.scp("files-only", local.to_str().unwrap(), "mind@127.0.0.1:/../outside.bin");
    assert!(!o.status.success(), "{}", text(&o));
    assert!(!f.dir.join("outside.bin").exists());
    // sftp's directory work.
    let batch = f.dir.join("batch");
    std::fs::write(&batch, "mkdir sub\nput blob.bin sub/b2.bin\nls -l sub\nrename sub/b2.bin sub/b3.bin\nget sub/b3.bin\nrm sub/b3.bin\nrmdir sub\nmkdir Документы\nput blob.bin Документы/Ёж.bin\n").unwrap();
    let o = Command::new("sftp").args(f.options("files-only")).args(["-P", &f.port.to_string(), "-b"]).arg(&batch).arg("mind@127.0.0.1").current_dir(&f.dir).output().unwrap();
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("b2.bin"), "{}", text(&o));
    assert_eq!(std::fs::read(f.dir.join("b3.bin")).unwrap(), data);
    assert!(!f.files.join("sub").exists());
    // Names past ASCII (265-NET-0113).
    assert_eq!(std::fs::read(f.files.join("Документы/Ёж.bin")).unwrap(), data);
    let log = f.log();
    assert!(log.contains("WROTE /blob.bin") && log.contains("WROTE /sub/b2.bin") && log.contains("REMOVED /sub/b3.bin") && log.contains("REMOVED /sub"), "{log}");
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn files_with_the_old_scp_protocol() {
    let f = start("old-scp");
    let (local, back) = (f.dir.join("blob.bin"), f.dir.join("back.bin"));
    // More than the window the client gives, and a length of no bytes.
    let data: Vec<u8> = (0..5_000_000u32).map(|i| (i * 31 % 251) as u8).collect();
    std::fs::write(&local, &data).unwrap();
    std::fs::create_dir(f.files.join("Документы")).unwrap();
    let local_name = local.to_str().unwrap();
    for (to, written) in [("mind@127.0.0.1:", "blob.bin"), ("mind@127.0.0.1:/other.bin", "other.bin"), ("mind@127.0.0.1:Документы", "Документы/blob.bin"), ("mind@127.0.0.1:'my file.bin'", "my file.bin"), ("mind@127.0.0.1:it\\'s\\ new", "it's new")] {
        // With `-p` the times come first, and are read past.
        let o = f.old_scp("files-only", &["-p"], local_name, to);
        assert!(o.status.success(), "{to}: {}\n{}", text(&o), f.log());
        assert!(std::fs::read(f.files.join(written)).unwrap() == data, "{written} written whole");
        assert!(f.log().contains(&format!("WROTE /{written}")), "{}", f.log());
    }
    // OpenSSH's client compares the name with what it asked for, by a shell's backslashes alone.
    for from in ["mind@127.0.0.1:/blob.bin", "mind@127.0.0.1:Документы/blob.bin", "mind@127.0.0.1:my\\ file.bin"] {
        let _ = std::fs::remove_file(&back);
        let o = f.old_scp("files-only", &[], from, back.to_str().unwrap());
        assert!(o.status.success(), "{from}: {}\n{}", text(&o), f.log());
        assert!(std::fs::read(&back).unwrap() == data, "{from} read back whole");
    }
    let empty = f.dir.join("empty");
    std::fs::write(&empty, b"").unwrap();
    assert!(f.old_scp("both", &[], empty.to_str().unwrap(), "mind@127.0.0.1:").status.success());
    assert!(f.old_scp("both", &[], "mind@127.0.0.1:empty", back.to_str().unwrap()).status.success());
    assert_eq!(std::fs::read(&back).unwrap(), b"");
    // Two files at once go into a directory alone.
    let two = |to: &str| Command::new("scp").args(f.options("files-only")).args(["-O", "-P", &f.port.to_string(), local_name, empty.to_str().unwrap(), to]).output().unwrap();
    assert!(two("mind@127.0.0.1:Документы").status.success() && f.files.join("Документы/empty").exists());
    let o = two("mind@127.0.0.1:blob.bin");
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("/blob.bin: not a directory"), "{}", text(&o));
    // Refused, each with its reason: a path above the root, a directory, a file that is not there, `-r` both ways.
    std::fs::create_dir(f.dir.join("tree")).unwrap();
    for (more, from, to, reason) in [(&[][..], local_name, "mind@127.0.0.1:../outside.bin", "a path outside the files"), (&[], "mind@127.0.0.1:/Документы", back.to_str().unwrap(), "not a regular file"),
                                     (&[], "mind@127.0.0.1:none", back.to_str().unwrap(), "/none: no such file"), (&[], local_name, "mind@127.0.0.1:none/x.bin", "/none/x.bin: no such file"),
                                     (&["-r"], f.dir.join("tree").to_str().unwrap(), "mind@127.0.0.1:", "SFTP alone"), (&["-r"], "mind@127.0.0.1:Документы", f.dir.to_str().unwrap(), "SFTP alone")] {
        let o = f.old_scp("files-only", more, from, to);
        assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains(reason), "{from} {to}: {}", text(&o));
    }
    assert!(!f.dir.join("outside.bin").exists() && !f.files.join("tree").exists());
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn the_old_protocols_lines_are_checked() {
    // What OpenSSH's `scp` would not send, over its `ssh`: a name that is a way elsewhere, a line without end, a file cut
    // short; and a key without the files' right.
    let f = start("old-scp-lines");
    std::fs::create_dir(f.files.join("d")).unwrap();
    let send = |key: &str, command: &str, bytes: &[u8]| f.ssh(key, &["mind@127.0.0.1", command], bytes);
    for name in ["../up", "..", ".", "a/b", ""] {
        let o = send("files-only", "scp -t d", format!("C0644 1 {name}\nx\0").as_bytes());
        assert!(o.status.code() == Some(1) && String::from_utf8_lossy(&o.stdout).contains("not a file's name"), "{name:?}: {}", text(&o));
    }
    for line in ["C0644 -1 a\n", "C0644 99999999999999999999999 a\n", "C 1 a\n", "Cxx 1 a\n", "\n", "hello\n"] {
        let o = send("files-only", "scp -t d", line.as_bytes());
        assert!(o.status.code() == Some(1) && String::from_utf8_lossy(&o.stdout).contains("not a file's line"), "{line:?}: {}", text(&o));
    }
    let o = send("files-only", "scp -t d", &[b'C'; 5000]);
    assert!(o.status.code() == Some(1) && String::from_utf8_lossy(&o.stdout).contains("a line too long"), "{}", text(&o));
    assert_eq!(std::fs::read_dir(f.files.join("d")).unwrap().count(), 0, "nothing written");
    let o = send("files-only", "scp -t d", b"C0644 10 short\n12345");
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let o = send("files-only", "scp -t d", b"T1 0 1 0\nC0644 2 a\nok\0C0644 3 b\nyes\0");
    assert!(o.status.success() && o.stdout == [0; 6], "{}", text(&o));
    assert!(std::fs::read(f.files.join("d/a")).unwrap() == b"ok" && std::fs::read(f.files.join("d/b")).unwrap() == b"yes");
    // Without the files' right the command is a console's line, which knows no `scp`; without the console's, no line is run.
    assert!(String::from_utf8_lossy(&send("console-only", "scp -t d", b"C0644 1 c\nx\0").stdout).contains("UNKNOWN COMMAND"));
    assert!(!send("files-only", "scp d", b"").status.success() && !f.files.join("d/c").exists());
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn this_crates_own_client() {
    // The client of 351-NET-0026 against the server: the host key pinned, a file read over SFTP.
    let f = start("own");
    let data: Vec<u8> = (0..70_000u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(f.files.join("own.bin"), &data).unwrap();
    let pin: [u8; 32] = { use sha2::Digest; sha2::Sha256::digest(ssh::login::key_blob(&f.host)).into() };
    let mut key = ClientKey(ed25519_dalek::SigningKey::from_bytes(&OUR_CLIENT));
    let mut session = Driven::connect(Purpose::Sftp, f.port, "mind", pin, &mut key).expect("logged in");
    let Ok(Answer::Handle(file)) = session.ask(&mut key, |c| c.open(b"/own.bin")) else { panic!("open") };
    assert!(matches!(session.ask(&mut key, |c| c.size(&file)), Ok(Answer::Size(Some(n))) if n == data.len() as u64));
    let mut got = Vec::new();
    loop {
        let at = got.len() as u64;
        let Ok(Answer::Data(chunk)) = session.ask(&mut key, |c| c.read(&file, at, ssh::client::READ_MAX as u32)) else { panic!("read") };
        if chunk.is_empty() { break; }
        got.extend_from_slice(&chunk);
    }
    assert_eq!(got, data);
    assert!(matches!(session.ask(&mut key, |c| c.close(file)), Ok(Answer::Done)));
    assert!(matches!(session.ask(&mut key, |c| c.open(b"/missing.bin")), Err(Error::Status(2))));
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn paths_stay_below_the_root() {
    assert_eq!(server::normal("/a/./b//c").as_deref(), Some("/a/b/c"));
    assert_eq!(server::normal("a/b/../c").as_deref(), Some("/a/c"));
    assert_eq!(server::normal(".").as_deref(), Some("/"));
    assert_eq!(server::normal("/a/../.."), None);
    assert_eq!(server::normal("/a\u{1}"), None);
    assert_eq!(server::normal("/a\u{9b}"), None);
    assert_eq!(server::normal("Документы/../Ёж").as_deref(), Some("/Ёж"));
}

#[test]
fn keys_exchanged_again_at_the_clients_bound() {
    // OpenSSH's client starts an exchange past each MiB (265-NET-0112); the server answers each.
    let f = start("rekey-theirs");
    let (up, down) = sixteen_mib(&f, &["-o", "RekeyLimit=1M"]);
    // Down, the client's KEXINIT waits behind the reads it asked before it (up to 2 MiB): fewer exchanges.
    assert!(up >= 8 && down >= 4, "OpenSSH finished {up} and {down} exchanges");
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn keys_exchanged_again_at_the_servers_bound() {
    // OpenSSH's own bound is 1 GiB: the exchanges past each MiB are the server's.
    let f = start_with("rekey-ours", Some(1 << 20));
    let (up, down) = sixteen_mib(&f, &[]);
    assert!(up >= 8 && down >= 8, "OpenSSH finished {up} and {down} exchanges");
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn keys_exchanged_again_between_this_crates_two_roles() {
    // Both sides past a low bound, so both may start one at once: each takes the other's KEXINIT as its answer.
    let f = start_with("rekey-both", Some(48 << 10));
    let data: Vec<u8> = (0..1u32 << 20).map(|i| (i * 7 % 241) as u8).collect();
    std::fs::write(f.files.join("both.bin"), &data).unwrap();
    let pin: [u8; 32] = { use sha2::Digest; sha2::Sha256::digest(ssh::login::key_blob(&f.host)).into() };
    let mut key = ClientKey(ed25519_dalek::SigningKey::from_bytes(&OUR_CLIENT));
    let mut session = Driven::connect(Purpose::Sftp, f.port, "mind", pin, &mut key).expect("logged in");
    session.client.rekey_limit(40 << 10);
    let Ok(Answer::Handle(file)) = session.ask(&mut key, |c| c.open(b"/both.bin")) else { panic!("open") };
    let mut got = Vec::new();
    loop {
        let at = got.len() as u64;
        let Ok(Answer::Data(chunk)) = session.ask(&mut key, |c| c.read(&file, at, ssh::client::READ_MAX as u32)) else { panic!("read at {at}; {}", f.log()) };
        if chunk.is_empty() { break; }
        got.extend_from_slice(&chunk);
    }
    assert!(got == data, "read whole");
    assert!(session.client.exchanges() >= 16, "{} exchanges", session.client.exchanges());
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn an_exchange_that_does_not_agree_ends_the_session() {
    use ssh::transport::{Kexed, Transport};
    let f = start("rekey-refused");
    let mut rnd = |b: &mut [u8]| random(b);
    // The server's role: a client's later KEXINIT without a cipher it has ends the session, the reason logged.
    let mut t = Transport::new(Tcp(TcpStream::connect(("127.0.0.1", f.port)).unwrap()));
    let mut kex = t.start(&mut rnd).unwrap();
    let pin: [u8; 32] = { use sha2::Digest; sha2::Sha256::digest(ssh::login::key_blob(&f.host)).into() };
    assert_eq!(t.exchange(&mut kex, Some(&pin), &mut rnd), Ok(Kexed::Done));
    t.send(&kexinit_without_our_cipher(), &mut rnd).unwrap();
    assert!(f.logged("END no common algorithm").contains("END no common algorithm"), "{}", f.log());
    // The client's role: the same from its server.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut rnd = |b: &mut [u8]| random(b);
        let (mut t, mut accept) = Transport::serve(Tcp(stream)).unwrap();
        assert_eq!(t.accept(&mut accept, &mut HostKey(ed25519_dalek::SigningKey::from_bytes(&[7; 32])), &mut rnd), Ok(true));
        t.send(&kexinit_without_our_cipher(), &mut rnd).unwrap();
        let _ = t.next(&mut rnd);
    });
    let mut key = ClientKey(ed25519_dalek::SigningKey::from_bytes(&OUR_CLIENT));
    assert!(matches!(Driven::connect(Purpose::Sftp, port, "mind", pin, &mut key), Err(Error::Algorithms)));
    server.join().unwrap();
    let _ = std::fs::remove_dir_all(&f.dir);
}
