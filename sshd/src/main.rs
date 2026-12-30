#![no_std]
#![no_main]
// sshd (112-NET-0072): logins into a MIND machine with the keys its owner lists, and file copy over SFTP (OpenSSH's
// `scp` since 9.0, and `sftp`). The protocol is the `ssh` crate's server role (112-NET-0071). init starts it only when
// the owner's policy gives program `sshd` a flow, and gives it that flow (whose listening grant must name TCP 22),
// keystore's client badged for `ssh-host` (the device key signs each key exchange; it never leaves keystore, MC-11.9),
// and a writable scope of the owner's data/. Nothing else: no other files, no keys, no devices (MC-11.4).
// The keys: data/ssh/authorized_keys, read at each connection; each line names what its key may do (`console`,
// `files`). SFTP reaches data/ but data/ssh/. Nothing listens until the file lists a key. Up to four sessions at once,
// three of one key, so that another key always finds one (265-NET-0114), and two connections more that have not logged
// in yet, the next ones waiting in the listener's queue: one task serves them all in turn. A login within 30 s, then
// 10 min of silence at most; 10 connections a minute from one address. The console's commands are the shell's, through
// its client in SLOT_SHELL, which init lends only once the shell takes a remote session's lines on their own rule
// (requests-APP.md): without it a key's console right is not used. Each login with its key's fingerprint, each refusal,
// each console command's word, each file written or removed and each session's end is one line in the system log; no
// session's data is (MC-10.3).
extern crate alloc;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, SLOT_NETWORK, SLOT_SHELL, SLOT_VFS};
use mind::idl::keystore::{self, Purpose};
use mind::idl::{shell, socket};
use mind::ipc::Endpoint;
use ssh::keys::{self, Listed};
use ssh::server::{Attrs, Event, Files, Owner, Rights, Session, FAILURE, NO_SUCH_FILE, PERMISSION_DENIED};

const FLOW: Endpoint = Endpoint(SLOT_NETWORK);
const KEYS: Endpoint = Endpoint(4);
const SHELL: Endpoint = Endpoint(SLOT_SHELL);
const ROOT: &str = "data";
const KEYS_FILE: &str = "data/ssh/authorized_keys";
const KEYS_FILE_MAX: usize = 64 * 1024;
const USER: &[u8] = b"mind";
const PORT: u16 = 22;
const BACKLOG: u8 = 4;
const LOGIN_MS: u64 = 30_000; // from the connection to a login
const IDLE_MS: u64 = 600_000; // the longest a session waits for its client
const PER_MINUTE: u32 = 10; // connections a minute from one address
const SESSIONS: usize = 4; // logged in at once
const OF_ONE_KEY: usize = 3; // of them, with one key
const LOGINS: usize = 2; // connections taken at once that have not logged in yet
const FAREWELL_MS: u64 = 2_000; // the longest a session that ended is kept for what it has to send
const PAUSE_MAX: usize = 50; // ms between looks while nothing moves
const AGAIN_MS: usize = 10_000; // between looks for the keys file, and tries to listen
const CHUNK: usize = 4096; // the most one socket call moves
const WRITE_MAX: u64 = 1 << 30; // bytes one session may write
const OPEN_MAX: usize = 8; // files one session holds open
const ANSWER_MAX: usize = 7000; // shell.wit `run`'s answer
const LINE_MAX: usize = 240; // shell.wit `run`'s line

fn now() -> u64 { mind::time::uptime_ms() as u64 }

fn dotted(address: u32) -> String { let [a, b, c, d] = address.to_be_bytes(); format!("{a}.{b}.{c}.{d}") }

fn random(out: &mut [u8]) -> bool { mind::random::fill(out) }

// A user name or a word as the log may show it: printable ASCII, at most 64 bytes.
fn printable(bytes: &[u8]) -> String { bytes.iter().take(64).map(|&b| if (0x21..0x7F).contains(&b) { b as char } else { '?' }).collect() }

/// The device key as the host key: its public half, and keystore's signature of each exchange hash (`ssh-host`).
struct HostKey([u8; 32]);

impl ssh::Keys for HostKey {
    fn public(&self) -> [u8; 32] { self.0 }
    fn sign(&mut self, data: &[u8]) -> Option<[u8; 64]> {
        let mut signature = [0u8; 64];
        match keystore::sign(KEYS, Purpose::SshHost, data, &mut signature) { Ok(Ok(64)) => Some(signature), _ => None }
    }
}

fn file_error(error: mind::fs::Error) -> u32 {
    match error { mind::fs::Error::NotFound => NO_SUCH_FILE, mind::fs::Error::Denied | mind::fs::Error::ReadOnly => PERMISSION_DENIED, _ => FAILURE }
}

/// The owner's files a session reaches: data/ but data/ssh/, through init's scope.
struct Disk { open: Vec<(u32, mind::fs::File, bool)>, next: u32, written: u64 }

impl Disk {
    // A path below the files' root (server::normal's form) as mind::fs names it; the keys' directory is refused.
    fn local(path: &str) -> Result<String, u32> {
        if keys::under_dir(path) { return Err(PERMISSION_DENIED); }
        Ok(format!("{ROOT}{}", if path == "/" { "" } else { path }))
    }
    fn file(&mut self, handle: u32) -> Result<&mut (u32, mind::fs::File, bool), u32> { self.open.iter_mut().find(|(h, _, _)| *h == handle).ok_or(FAILURE) }
    fn attrs(m: &mind::fs::Metadata) -> Attrs { Attrs { size: m.size as u64, directory: m.is_dir, modified: 0 } }
}

impl Files for Disk {
    fn open(&mut self, path: &str, write: bool, create: bool, truncate: bool) -> Result<u32, u32> {
        let local = Self::local(path)?;
        if self.open.len() >= OPEN_MAX { return Err(FAILURE); }
        let mode = if write { mind::fs::MODE_WRITE | if create { mind::fs::MODE_CREATE } else { 0 } | if truncate { mind::fs::MODE_TRUNCATE } else { 0 } } else { 0 };
        let file = mind::fs::File::open_mode(&local, mode).map_err(file_error)?;
        self.next = self.next.wrapping_add(1) & 0x7FFF_FFFF;
        self.open.push((self.next, file, false));
        Ok(self.next)
    }
    fn read(&mut self, handle: u32, offset: u64, out: &mut [u8]) -> Result<usize, u32> {
        let (_, file, _) = self.file(handle)?;
        let Ok(offset) = usize::try_from(offset) else { return Ok(0) };
        if offset >= file.size() { return Ok(0); }
        file.read_at(offset, out).map_err(file_error)
    }
    fn write(&mut self, handle: u32, offset: u64, data: &[u8]) -> Result<(), u32> {
        if self.written + data.len() as u64 > WRITE_MAX { return Err(FAILURE); }
        self.written += data.len() as u64;
        let (_, file, written) = self.file(handle)?;
        let offset = usize::try_from(offset).ok().filter(|&o| o <= u32::MAX as usize).ok_or(FAILURE)?;
        *written = true;
        match file.write_at(offset, data) { Ok(n) if n == data.len() => Ok(()), Ok(_) => Err(FAILURE), Err(e) => Err(file_error(e)) }
    }
    fn close(&mut self, handle: u32) -> Result<(), u32> {
        let at = self.open.iter().position(|(h, _, _)| *h == handle).ok_or(FAILURE)?;
        let (_, file, written) = self.open.swap_remove(at);
        // A file written is flushed as it closes, so that what scp copied is on the medium when it says so.
        if written { file.flush().map_err(file_error)?; }
        Ok(())
    }
    fn stat(&mut self, path: &str) -> Result<Attrs, u32> { mind::fs::metadata(&Self::local(path)?).map(|m| Self::attrs(&m)).map_err(file_error) }
    fn fstat(&mut self, handle: u32) -> Result<Attrs, u32> { self.file(handle)?.1.metadata().map(|m| Self::attrs(&m)).map_err(file_error) }
    fn list(&mut self, path: &str) -> Result<Vec<(String, Attrs)>, u32> {
        let local = Self::local(path)?;
        let mut out = Vec::new();
        mind::fs::list(&local, |e| {
            let name = e.name_str();
            // The keys' directory is not shown at the root, as it is not reached.
            if name == "." || name == ".." || (path == "/" && keys::under_dir(name)) || out.len() >= 4096 { return; }
            out.push((String::from(name), Attrs { size: e.size as u64, directory: e.is_dir, modified: 0 }));
        }).map_err(file_error)?;
        Ok(out)
    }
    fn remove(&mut self, path: &str) -> Result<(), u32> { mind::fs::remove(&Self::local(path)?).map_err(file_error) }
    fn mkdir(&mut self, path: &str) -> Result<(), u32> { mind::fs::mkdir(&Self::local(path)?).map_err(file_error) }
    fn rmdir(&mut self, path: &str) -> Result<(), u32> { mind::fs::remove(&Self::local(path)?).map_err(file_error) }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), u32> {
        if to == "/" { return Err(PERMISSION_DENIED); }
        mind::fs::rename(&Self::local(from)?, &Self::local(to)?).map_err(file_error)
    }
}

/// One connection's side of the owner: the keys read for it, its log lines, its files, the key it logged in with, and
/// those of the other sessions, as they stand before each step.
struct Peer { keys: Vec<Listed>, name: String, console: bool, files: Disk, key: Option<[u8; 32]>, others: Vec<[u8; 32]> }

fn named(rights: Rights) -> &'static str {
    match (rights.console, rights.files) { (true, true) => "THE CONSOLE AND THE FILES", (true, false) => "THE CONSOLE", (false, true) => "THE FILES", _ => "NOTHING" }
}

impl Owner for Peer {
    fn rights(&mut self, user: &[u8], key: &[u8; 32]) -> Option<Rights> {
        if user != USER { return None; }
        let listed = self.keys.iter().find(|k| &k.key == key)?;
        // Without the shell's client a console right gives nothing yet.
        Some(Rights { console: listed.rights.console && self.console, files: listed.rights.files })
    }
    fn command(&mut self, line: &str, out: &mut dyn FnMut(&[u8])) -> bool {
        if matches!(line, "exit" | "logout") { return false; }
        if line.len() > LINE_MAX { out(b"refused: a line longer than 240 bytes\n"); return true; }
        let mut answer = alloc::vec![0u8; ANSWER_MAX];
        match shell::run(SHELL, line, &mut answer) {
            Ok(Ok(n)) => out(&answer[..n.min(ANSWER_MAX)]),
            Ok(Err(e)) => out(format!("the shell did not run it: {:?}\n", e).as_bytes()),
            Err(_) => out(b"the shell does not answer\n"),
        }
        true
    }
    fn prompt(&self) -> &str { "mind$ " }
    fn files(&mut self) -> &mut dyn Files { &mut self.files }
    fn full(&mut self, key: &[u8; 32]) -> Option<&'static str> {
        if self.others.len() >= SESSIONS { return Some("four sessions are open"); }
        if self.others.iter().filter(|k| *k == key).count() >= OF_ONE_KEY { return Some("three sessions of this key are open"); }
        self.key = Some(*key);
        None
    }
    fn event(&mut self, event: Event<'_>) {
        let peer = &self.name;
        match event {
            Event::Login { user, key } => {
                let listed = self.keys.iter().find(|k| mind::sha256::digest(&ssh::login::key_blob(&k.key)) == key);
                let rights = listed.map_or(Rights { console: false, files: false }, |k| k.rights);
                let unused = if rights.console && !self.console { ", ITS CONSOLE RIGHT UNUSED: THE SHELL LENDS NO REMOTE CONSOLE YET" } else { "" };
                mind::println!("[SSHD] LOGIN AS {} FROM {} WITH {} ({}): {}{}", printable(user), peer, keys::fingerprint(&key),
                               listed.map_or("", |k| k.comment.as_str()), named(rights), unused);
            }
            Event::Refused { user, why } => mind::println!("[SSHD] A LOGIN AS {} FROM {} REFUSED: {}", printable(user), peer, why),
            Event::Command { line } => mind::println!("[SSHD] CONSOLE FROM {}: {}", peer, printable(line.split_whitespace().next().unwrap_or("").as_bytes()).to_ascii_uppercase()),
            Event::Wrote { path } => mind::println!("[SSHD] {} WROTE {}{}", peer, ROOT, path),
            Event::Removed { path } => mind::println!("[SSHD] {} REMOVED {}{}", peer, ROOT, path),
            Event::End { why } => mind::println!("[SSHD] SESSION FROM {} ENDED ({}): {} BYTES WRITTEN", peer, why, self.files.written),
        }
    }
}

/// The owner's keys, as the file holds them now; its lines left out are logged when the file changes.
struct Keyring { seen: Option<[u8; 32]> }

impl Keyring {
    fn read(&mut self) -> Vec<Listed> {
        let mut buffer = alloc::vec![0u8; KEYS_FILE_MAX];
        let text = match mind::fs::File::open(KEYS_FILE).and_then(|mut f| f.read(&mut buffer)) {
            Ok(n) => core::str::from_utf8(&buffer[..n]).unwrap_or(""),
            Err(_) => "",
        };
        let (listed, left) = keys::parse(text);
        let digest = mind::sha256::digest(text.as_bytes());
        if self.seen != Some(digest) {
            self.seen = Some(digest);
            mind::println!("[SSHD] {}: {} KEYS LISTED", KEYS_FILE, listed.len());
            for (line, why) in left { mind::println!("[SSHD] {} LINE {} LEFT OUT: {}", KEYS_FILE, line, why); }
        }
        listed
    }
}

// Connections a minute by address: the minute's start and its count.
struct Rate(Vec<(u32, u64, u32)>);

impl Rate {
    fn allow(&mut self, address: u32) -> bool {
        let t = now();
        self.0.retain(|&(_, from, _)| t - from < 60_000);
        match self.0.iter_mut().find(|(a, _, _)| *a == address) {
            Some(entry) => { entry.2 += 1; entry.2 <= PER_MINUTE }
            None => { if self.0.len() >= 64 { self.0.remove(0); } self.0.push((address, t, 1)); true }
        }
    }
}

fn public_key() -> [u8; 32] {
    let mut said = false;
    loop {
        if let Ok(Ok(key)) = keystore::public_key(KEYS) { if let Ok(key) = <[u8; 32]>::try_from(key.as_slice()) { return key; } }
        // No key yet: keystore waits for the owner's passphrase, or has no random source.
        if !core::mem::replace(&mut said, true) { mind::println!("[SSHD] NO DEVICE KEY FROM KEYSTORE YET: NOTHING LISTENS; ASKED AGAIN EVERY {} S", AGAIN_MS / 1000); }
        mind::time::sleep(AGAIN_MS);
    }
}

/// A connection being served: its bytes moved between the TCP socket and its session.
struct Live { socket: u32, session: Session, peer: Peer, since: u64, heard: u64, ended: Option<u64> }

impl Drop for Live { fn drop(&mut self) { let _ = socket::close(FLOW, self.socket); } }

impl Live {
    // What came given to the session, the session taken on, and what it has to send sent, without waiting. Whether
    // anything moved, and whether the connection is over.
    fn turn(&mut self, host: &mut HostKey) -> (bool, bool) {
        let mut moved = false;
        if self.ended.is_none() {
            let mut buffer = [0u8; CHUNK];
            let lost = loop {
                let room = self.session.room().min(CHUNK);
                if room == 0 { break false; }
                match socket::tcp_receive(FLOW, self.socket, room as u32, &mut buffer[..room]) {
                    Ok(Ok(n)) if n > 0 => { moved = true; let _ = self.session.input(&buffer[..n.min(room)]); }
                    Ok(Err(socket::Error::Closed)) => { self.session.input_ended(); break false; }
                    Ok(Ok(_)) | Ok(Err(socket::Error::Again | socket::Error::Timeout)) => break false,
                    _ => break true,
                }
            };
            let t = now();
            if moved { self.heard = t; }
            let silent = if self.session.logged_in() { t > self.heard + IDLE_MS } else { t > self.since + LOGIN_MS };
            if lost || silent { self.session.end(&mut self.peer, if lost { "connection lost" } else if self.session.logged_in() { "silent for 10 min" } else { "no login in 30 s" }); return (true, true); }
            if self.session.step(host, &mut self.peer).is_err() { self.ended = Some(t); }
        }
        loop {
            let out = self.session.output();
            if out.is_empty() { return (moved, self.ended.is_some()); }
            let n = match socket::tcp_send(FLOW, self.socket, &out[..out.len().min(CHUNK)]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(socket::Error::Again)) => 0,
                _ => { self.session.end(&mut self.peer, "connection lost"); return (true, true); }
            };
            if n == 0 { return (moved, self.ended.is_some_and(|t| now() > t + FAREWELL_MS)); }
            self.session.sent(n);
            moved = true;
            self.heard = now();
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sshd — the SSH server: logins with the keys data/ssh/authorized_keys lists, file copy over SFTP into data/, the host key in keystore.");
    if mind::dev::cap_info(SLOT_VFS).0 != mind::abi::CAP_KIND_ENDPOINT || !mind::random::available() {
        mind::println!("[SSHD] NO SCOPE OF {}/ OR NO {}: NOTHING LISTENS", ROOT, mind::random::source());
        loop { mind::time::sleep(usize::MAX / 2); }
    }
    mind::fs::use_scope(Endpoint(SLOT_VFS), ROOT);
    let mut host = HostKey(public_key());
    let console = mind::dev::cap_info(SLOT_SHELL).0 == mind::abi::CAP_KIND_ENDPOINT;
    mind::println!("[SSHD] HOST KEY: THE DEVICE KEY, {}", keys::fingerprint(&mind::sha256::digest(&ssh::login::key_blob(&host.0))));
    let mut keyring = Keyring { seen: None };
    let mut said = false;
    while keyring.read().is_empty() {
        if !core::mem::replace(&mut said, true) { mind::println!("[SSHD] NO KEY IN {}: NOTHING LISTENS ON TCP {}; LOOKED FOR AGAIN EVERY {} S", KEYS_FILE, PORT, AGAIN_MS / 1000); }
        mind::time::sleep(AGAIN_MS);
    }
    let listener = loop {
        match socket::tcp_listen(FLOW, PORT, BACKLOG) {
            Ok(Ok(listener)) => break listener,
            // Denied: the policy's listening grant does not name the port; tried again, as the owner may change the policy.
            other => mind::println!("[SSHD] TCP {} NOT LISTENED ON: {:?}; AGAIN IN {} S", PORT, other, AGAIN_MS / 1000),
        }
        mind::time::sleep(AGAIN_MS);
    };
    mind::println!("[SSHD] LISTENING ON TCP {}: UP TO {} SESSIONS AT A TIME, A LOGIN WITHIN {} S, THE CONSOLE {}", PORT, SESSIONS, LOGIN_MS / 1000,
                   if console { "THROUGH THE SHELL" } else { "NOT LENT (THE FILES ALONE)" });
    let mut rate = Rate(Vec::new());
    let mut live: Vec<Live> = Vec::new();
    let mut pause = 1;
    loop {
        let mut moved = false;
        // Past LOGINS that have not logged in the next ones wait in the listener's queue.
        let accepted = if live.iter().filter(|l| !l.session.logged_in()).count() < LOGINS { socket::tcp_accept(FLOW, listener) } else { Ok(Err(socket::Error::Again)) };
        match accepted {
            Ok(Ok(accepted)) => {
                moved = true;
                let name = format!("{}:{}", dotted(accepted.address), accepted.port);
                match (rate.allow(accepted.address), Session::new(random)) {
                    (true, Ok(mut session)) => {
                        // The hour after which the keys are exchanged again (265-NET-0112).
                        session.clock(now);
                        let peer = Peer { keys: keyring.read(), name, console, files: Disk { open: Vec::new(), next: 0, written: 0 }, key: None, others: Vec::new() };
                        live.push(Live { socket: accepted.socket, session, peer, since: now(), heard: now(), ended: None });
                    }
                    (allowed, _) => {
                        if allowed { mind::println!("[SSHD] {} REFUSED: NO SESSION MADE", name); } else { mind::println!("[SSHD] {} REFUSED: MORE THAN {} CONNECTIONS A MINUTE FROM ITS ADDRESS", name, PER_MINUTE); }
                        let _ = socket::close(FLOW, accepted.socket);
                    }
                }
            }
            Ok(Err(socket::Error::Again)) => {}
            other => { mind::println!("[SSHD] ACCEPT FAILED: {:?}", other.map(|r| r.map(|a| a.socket))); mind::time::sleep(1000); }
        }
        let mut i = 0;
        while i < live.len() {
            live[i].peer.others = live.iter().enumerate().filter(|&(k, _)| k != i).filter_map(|(_, l)| l.peer.key).collect();
            let (went, over) = live[i].turn(&mut host);
            moved |= went;
            if over { live.swap_remove(i); } else { i += 1; }
        }
        // Clients that type: short waits; nobody or quiet ones, up to 50 ms between looks.
        if moved { pause = 1; } else { mind::time::sleep(pause); pause = (pause * 2).min(PAUSE_MAX); }
    }
}
