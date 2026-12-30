//! The server's side after the transport (112-NET-0071): public-key logins (RFC 4252) with ssh-ed25519 keys the owner
//! lists, each with what it may do; up to four session channels (RFC 4254), each a console (`shell` or `exec`), the
//! SFTP subsystem (version 3, draft-ietf-secsh-filexfer-02) or the old SCP protocol over the owner's files. No passwords, no
//! keyboard-interactive, no port forwarding, no agent or X11. The I/O, the host key, the console and the files are the
//! owner's (`Io`, `Keys`, `Owner`, `Files`), so `cargo test` runs it on the host against OpenSSH's client.
use crate::line::{Editor, Step};
use crate::login::{self, USERAUTH_REQUEST};
use crate::scp::{self, Copy, Next};
use crate::pipe::Pipe;
use crate::transport::{Accept, Transport, DISCONNECT, PACKET_MAX};
use crate::wire::{Reader, Writer};
use crate::{Error, Keys};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

const SERVICE_REQUEST: u8 = 5;
const SERVICE_ACCEPT: u8 = 6;
const USERAUTH_FAILURE: u8 = 51;
const USERAUTH_SUCCESS: u8 = 52;
const USERAUTH_PK_OK: u8 = 60;
const CHANNEL_OPEN: u8 = 90;
const CHANNEL_OPEN_CONFIRMATION: u8 = 91;
const CHANNEL_OPEN_FAILURE: u8 = 92;
const CHANNEL_WINDOW_ADJUST: u8 = 93;
const CHANNEL_DATA: u8 = 94;
const CHANNEL_EXTENDED_DATA: u8 = 95;
const CHANNEL_EOF: u8 = 96;
const CHANNEL_CLOSE: u8 = 97;
const CHANNEL_REQUEST: u8 = 98;
const CHANNEL_SUCCESS: u8 = 99;
const CHANNEL_FAILURE: u8 = 100;

/// Logins tried on one connection before it is ended.
pub const ATTEMPTS: u32 = 6;
/// The window the server gives a channel's client, and the largest packet it takes.
const WINDOW: u32 = 512 * 1024;
const PACKET: u32 = 32 * 1024;
/// What keys draw is sent in parts of about this size: a key in a long line draws all that follows it.
const DRAWN_MAX: usize = 8 * 1024;
/// The longest console line taken, in characters, and SFTP message.
pub use crate::line::LINE_MAX;
pub const SFTP_MAX: usize = 256 * 1024;

/// What a key may do once logged in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rights { pub console: bool, pub files: bool }

/// What a session did, for the owner's log (MC-10.3): never a session's data.
#[derive(Debug)]
pub enum Event<'a> {
    /// A login: the user and the SHA-256 of its key's blob (OpenSSH's fingerprint).
    Login { user: &'a [u8], key: [u8; 32] },
    /// A login refused, and why.
    Refused { user: &'a [u8], why: &'static str },
    Command { line: &'a str },
    Wrote { path: &'a str },
    Removed { path: &'a str },
    /// The session's end, and why.
    End { why: &'static str },
}

/// A file's attributes as SFTP gives them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attrs { pub size: u64, pub directory: bool, pub modified: u32 }

/// SFTP's status codes the files answer with.
pub const NO_SUCH_FILE: u32 = 2;
pub const PERMISSION_DENIED: u32 = 3;
pub const FAILURE: u32 = 4;
const OK: u32 = 0;
const EOF: u32 = 1;
const BAD_MESSAGE: u32 = 5;
const OP_UNSUPPORTED: u32 = 8;

/// The files the SFTP subsystem reaches, by normalized paths below its root (`/` is the root; no `.`, `..` or empty
/// name in them). An error is an SFTP status code.
pub trait Files {
    fn open(&mut self, path: &str, write: bool, create: bool, truncate: bool) -> Result<u32, u32>;
    /// Up to `out.len()` bytes at `offset`; 0 at the end.
    fn read(&mut self, handle: u32, offset: u64, out: &mut [u8]) -> Result<usize, u32>;
    fn write(&mut self, handle: u32, offset: u64, data: &[u8]) -> Result<(), u32>;
    fn close(&mut self, handle: u32) -> Result<(), u32>;
    fn stat(&mut self, path: &str) -> Result<Attrs, u32>;
    fn fstat(&mut self, handle: u32) -> Result<Attrs, u32>;
    /// A directory's entries, without `.` and `..`.
    fn list(&mut self, path: &str) -> Result<Vec<(String, Attrs)>, u32>;
    fn remove(&mut self, path: &str) -> Result<(), u32>;
    fn mkdir(&mut self, path: &str) -> Result<(), u32>;
    fn rmdir(&mut self, path: &str) -> Result<(), u32>;
    fn rename(&mut self, from: &str, to: &str) -> Result<(), u32>;
}

/// The owner's side of the server.
pub trait Owner {
    /// What ssh-ed25519 key `key` may do as `user`, or None: not listed.
    fn rights(&mut self, user: &[u8], key: &[u8; 32]) -> Option<Rights>;
    /// Runs one console line; what it prints goes to `out`. False: the console ends the session (`exit`).
    fn command(&mut self, line: &str, out: &mut dyn FnMut(&[u8])) -> bool;
    fn prompt(&self) -> &str;
    fn files(&mut self) -> &mut dyn Files;
    fn event(&mut self, event: Event<'_>);
    /// Why no session of `key` can be had now, though it logged in: too many are open.
    fn full(&mut self, _key: &[u8; 32]) -> Option<&'static str> { None }
}

/// `path` below the root, from `/` or relative to it: `.` dropped, `..` taken back; None when it would leave the root
/// or holds a control character.
pub fn normal(path: &str) -> Option<String> {
    if path.chars().any(char::is_control) { return None; }
    let mut names: Vec<&str> = Vec::new();
    for name in path.split('/') {
        match name { "" | "." => {}, ".." => { names.pop()?; }, n => names.push(n) }
    }
    let mut out = String::from("/");
    out.push_str(&names.join("/"));
    Some(out)
}

/// A connection's channels at once.
pub const CHANNELS: usize = 4;
/// The client's bytes held before they are taken as packets: two of the largest.
const INPUT_MAX: usize = 2 * (PACKET_MAX + 64);
/// The bytes to send past which no more of a channel's are queued, and past which no packet of the client is taken.
const OUTPUT_MAX: usize = 64 * 1024;
const OUTPUT_FULL: usize = 2 * OUTPUT_MAX;
/// A channel's waiting messages past which they are joined.
const WAITING_MAX: usize = 32;

/// One session channel (RFC 4254): what the client sent and is not used yet, within the window it was given, and what
/// is to go to it, within its own.
struct Channel {
    remote: u32,
    window: u64,
    packet: usize,
    // The client's bytes used and not given back to its window yet.
    used: u32,
    mode: Mode,
    // The client's data messages, the first of them used up to a place, and their bytes in all.
    waiting: VecDeque<Vec<u8>>,
    at: usize,
    held: usize,
    eof: bool,
    out: Vec<u8>,
    // The exit status due once `out` has gone; then the CLOSE sent, and the client's awaited.
    ends: Option<u32>,
    closing: bool,
    editor: Editor,
    copy: Option<Copy>,
    // The copy's file is being read for the client.
    giving: bool,
    // SFTP: the message being gathered, the files it opened, and the open directories' listings, by handle (a handle
    // with the top bit set).
    message: Vec<u8>,
    files: Vec<u32>,
    dirs: Vec<Option<Vec<(String, Attrs)>>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode { Idle, Console, Sftp, Scp }

enum State { Exchange(Accept), Service, Login(u32), Open }

/// One connection in steps (265-NET-0114): it does no I/O and never waits, so that one task serves several. The caller
/// gives it the client's bytes (`input`), sends what it queued (`output`, then `sent`) and calls `step` after each.
pub struct Session { t: Transport<Pipe>, random: fn(&mut [u8]) -> bool, state: State, rights: Rights, channels: [Option<Channel>; CHANNELS], over: bool }

impl Session {
    /// A connection just accepted: the server's version line is queued.
    pub fn new(random: fn(&mut [u8]) -> bool) -> Result<Self, Error> {
        let (t, accept) = Transport::serve(Pipe::default())?;
        Ok(Session { t, random, state: State::Exchange(accept), rights: Rights { console: false, files: false }, channels: [None, None, None, None], over: false })
    }

    /// How many of the client's bytes `input` takes now.
    pub fn room(&mut self) -> usize { INPUT_MAX.saturating_sub(self.t.held() + self.t.io().incoming.len()) }

    /// The client's bytes, as they came (at most `room`).
    pub fn input(&mut self, data: &[u8]) -> Result<(), Error> {
        if data.len() > self.room() { return Err(Error::Protocol); }
        self.t.io().incoming.extend_from_slice(data);
        Ok(())
    }

    /// The client closed the connection: once its bytes are taken, the next step ends the session.
    pub fn input_ended(&mut self) { self.t.io().ended = true; }

    /// The bytes to send now, and `n` of them sent.
    pub fn output(&mut self) -> &[u8] { &self.t.io().outgoing }
    pub fn sent(&mut self, n: usize) { let out = &mut self.t.io().outgoing; out.drain(..n.min(out.len())); }

    /// Whether a key logged in.
    pub fn logged_in(&self) -> bool { matches!(self.state, State::Open) }

    /// Milliseconds from any fixed point: the keys are exchanged again an hour after the last (265-NET-0112).
    pub fn clock(&mut self, now: fn() -> u64) { self.t.clock(now); }

    /// The bytes either way after which the keys are exchanged again (1 GiB; lower for a test).
    pub fn rekey_limit(&mut self, bytes: u64) { self.t.rekey_limit(bytes); }

    /// Takes the connection as far as the bytes given and the room for its output allow: the key exchange with `host`, a
    /// login, then its channels. An error is the session's end, told to the owner's log with its reason; what is queued
    /// is still to be sent. The client's own leaving is `Closed`.
    pub fn step(&mut self, host: &mut dyn Keys, owner: &mut dyn Owner) -> Result<(), Error> {
        let result = self.advance(host, owner);
        let Err(error) = result else { return Ok(()) };
        let error = if error == Error::Disconnected { Error::Closed } else { error };
        self.end(owner, match error {
            Error::Closed => "closed",
            Error::Refused => "refused",
            Error::Mac => "bad packet",
            Error::Algorithms => "no common algorithm",
            Error::HostKey | Error::NoKey => "host key",
            _ => "protocol",
        });
        Err(error)
    }

    /// The session's end by the caller (a connection lost, or silent too long), or by `step`: its files closed.
    pub fn end(&mut self, owner: &mut dyn Owner, why: &'static str) {
        if core::mem::replace(&mut self.over, true) { return; }
        for c in self.channels.iter_mut().filter_map(Option::as_mut) { c.leave(owner); }
        owner.event(Event::End { why });
    }

    fn advance(&mut self, host: &mut dyn Keys, owner: &mut dyn Owner) -> Result<(), Error> {
        let random = self.random;
        let mut rnd = |b: &mut [u8]| random(b);
        if let State::Exchange(accept) = &mut self.state {
            if !self.t.accept(accept, host, &mut rnd)? { return Ok(()); }
            self.state = State::Service;
        }
        loop {
            let mut moved = false;
            while self.t.io().outgoing.len() < OUTPUT_FULL {
                match self.t.next_serving(&mut rnd, host) { Ok(p) => self.packet(&p, owner)?, Err(Error::Again) => break, Err(e) => return Err(e) }
                moved = true;
            }
            // Each channel in turn, so that none waits for another's copy.
            for i in 0..CHANNELS { moved |= self.work(i, owner)?; }
            if !moved || self.t.io().outgoing.len() >= OUTPUT_MAX { return Ok(()); }
        }
    }

    // What the client's messages ask sent: past what a key exchange holds, the client is at fault.
    fn send(&mut self, payload: &[u8]) -> Result<(), Error> {
        let random = self.random;
        self.t.send(payload, &mut |b| random(b)).map_err(|e| if e == Error::Again { Error::Protocol } else { e })
    }

    fn disconnect(&mut self, reason: u32, why: &str) -> Error {
        let mut w = Writer::new(DISCONNECT);
        w.u32(reason).string(why.as_bytes()).string(b"");
        let _ = self.send(&w.data);
        Error::Refused
    }

    fn packet(&mut self, p: &[u8], owner: &mut dyn Owner) -> Result<(), Error> {
        match self.state {
            State::Exchange(_) => Err(Error::Protocol),
            State::Service => {
                if p[0] != SERVICE_REQUEST || Reader::new(&p[1..]).string()? != b"ssh-userauth" { return Err(self.disconnect(7, "only ssh-userauth")); }
                let mut accept = Writer::new(SERVICE_ACCEPT);
                accept.string(b"ssh-userauth");
                self.state = State::Login(0);
                self.send(&accept.data)
            }
            State::Login(tried) => {
                if p[0] != USERAUTH_REQUEST { return Err(Error::Protocol); }
                self.state = State::Login(tried + 1);
                self.login(&p[1..], owner)?;
                if !self.logged_in() && tried + 1 >= ATTEMPTS { return Err(self.disconnect(14, "too many logins tried")); }
                Ok(())
            }
            State::Open => self.connection(p, owner),
        }
    }

    // One public-key login (RFC 4252), or the question whether a key would do.
    fn login(&mut self, request: &[u8], owner: &mut dyn Owner) -> Result<(), Error> {
        let mut failure = Writer::new(USERAUTH_FAILURE);
        failure.string(b"publickey").bool(false);
        let mut r = Reader::new(request);
        let (user, service, method) = (r.string()?, r.string()?, r.string()?);
        let why = if service != b"ssh-connection" || !login::user_fits(user) { Some("not a user or service taken") }
            // `none` asks which methods there are; the others (password, keyboard-interactive) are not taken.
            else if method == b"none" { return self.send(&failure.data) }
            else if method != b"publickey" { Some("a method other than publickey") } else { None };
        if let Some(why) = why { owner.event(Event::Refused { user, why }); return self.send(&failure.data); }
        let signed = r.bool()?;
        let (algorithm, blob) = (r.string()?, r.string()?);
        let mut key = Reader::new(blob);
        let public: Option<[u8; 32]> = (algorithm == b"ssh-ed25519" && key.string().ok() == Some(&b"ssh-ed25519"[..])).then(|| key.string().ok()?.try_into().ok()).flatten();
        let Some(public) = public else { owner.event(Event::Refused { user, why: "not an ssh-ed25519 key" }); return self.send(&failure.data) };
        let Some(rights) = owner.rights(user, &public) else { owner.event(Event::Refused { user, why: "a key not listed" }); return self.send(&failure.data) };
        if !signed {
            // A query: whether this key would do, before the client signs with it.
            let mut ok = Writer::new(USERAUTH_PK_OK);
            ok.string(algorithm).string(blob);
            return self.send(&ok.data);
        }
        let mut sig = Reader::new(r.string()?);
        let verified = sig.string().ok() == Some(&b"ssh-ed25519"[..]) && sig.string().ok().and_then(|s| <[u8; 64]>::try_from(s).ok()).is_some_and(|s| {
            let data = login::signed_data(&self.t.session_id, user, &public);
            ed25519_dalek::VerifyingKey::from_bytes(&public).is_ok_and(|k| k.verify_strict(&data, &ed25519_dalek::Signature::from_bytes(&s)).is_ok())
        });
        if !verified { owner.event(Event::Refused { user, why: "a signature that does not verify" }); return self.send(&failure.data); }
        // The key is its holder's: only then does it learn, and the log say, that there is no room for it.
        if let Some(why) = owner.full(&public) { owner.event(Event::Refused { user, why }); return Err(self.disconnect(12, why)); }
        use sha2::Digest;
        (self.rights, self.state) = (rights, State::Open);
        owner.event(Event::Login { user, key: sha2::Sha256::digest(blob).into() });
        self.send(&[USERAUTH_SUCCESS])
    }

    // The connection's messages after the login: up to CHANNELS session channels.
    fn connection(&mut self, p: &[u8], owner: &mut dyn Owner) -> Result<(), Error> {
        let mut r = Reader::new(&p[1..]);
        match p[0] {
            CHANNEL_OPEN => {
                let (kind, remote, window, packet) = (r.string()?, r.u32()?, r.u32()?, r.u32()?);
                let free = self.channels.iter().position(Option::is_none);
                let (Some(i), true) = (free, kind == b"session") else {
                    let (reason, why): (u32, &[u8]) = if kind == b"session" { (4, b"four channels are open") } else { (3, b"session channels, and nothing else") };
                    let mut no = Writer::new(CHANNEL_OPEN_FAILURE);
                    no.u32(remote).u32(reason).string(why).string(b"");
                    return self.send(&no.data);
                };
                self.channels[i] = Some(Channel {
                    remote, window: window as u64, packet: packet.clamp(1024, PACKET) as usize, used: 0, mode: Mode::Idle, waiting: VecDeque::new(), at: 0, held: 0, eof: false,
                    out: Vec::new(), ends: None, closing: false, editor: Editor::new(), copy: None, giving: false, message: Vec::new(), files: Vec::new(), dirs: Vec::new(),
                });
                let mut yes = Writer::new(CHANNEL_OPEN_CONFIRMATION);
                yes.u32(remote).u32(i as u32).u32(WINDOW).u32(PACKET);
                self.send(&yes.data)
            }
            CHANNEL_WINDOW_ADJUST | CHANNEL_DATA | CHANNEL_EXTENDED_DATA | CHANNEL_EOF | CHANNEL_CLOSE | CHANNEL_REQUEST => {
                let i = r.u32()? as usize;
                let c = self.channels.get_mut(i).and_then(Option::as_mut).ok_or(Error::Protocol)?;
                match p[0] {
                    CHANNEL_WINDOW_ADJUST => c.window += r.u32()? as u64,
                    CHANNEL_DATA => {
                        let data = r.string()?;
                        // No more than the window it was given.
                        c.held += data.len();
                        if c.held + c.used as usize > WINDOW as usize { return Err(Error::Protocol); }
                        // Many small messages waiting are kept as fewer: each has its cost beside its bytes.
                        let joined = c.waiting.len() >= WAITING_MAX;
                        match c.waiting.back_mut().filter(|last| joined && last.len() < PACKET as usize) {
                            Some(last) => last.extend_from_slice(data),
                            None if !data.is_empty() => c.waiting.push_back(data.to_vec()),
                            None => {}
                        }
                    }
                    CHANNEL_EXTENDED_DATA => { let _ = r.u32()?; c.used += (r.string()?.len() as u32).min(WINDOW); }
                    CHANNEL_EOF => c.eof = true,
                    CHANNEL_CLOSE => {
                        c.leave(owner);
                        let (remote, closed) = (c.remote, c.closing);
                        self.channels[i] = None;
                        if !closed { let mut close = Writer::new(CHANNEL_CLOSE); close.u32(remote); self.send(&close.data)?; }
                    }
                    _ => {
                        let kind = r.string()?;
                        let reply = r.bool()?;
                        let taken = c.request(kind, &mut r, self.rights, owner)?;
                        let mut w = Writer::new(if taken { CHANNEL_SUCCESS } else { CHANNEL_FAILURE });
                        w.u32(c.remote);
                        if reply { self.send(&w.data)?; }
                    }
                }
                Ok(())
            }
            // Anything else of the connection protocol (a global request is answered by `next`): not taken.
            _ => { let mut no = Writer::new(crate::transport::UNIMPLEMENTED); no.u32(0); self.send(&no.data) }
        }
    }

    // One piece of channel `i`'s work: what it has to say sent within the client's window, else the next of what the
    // client sent used. False: it waits for the client, or for the key exchange.
    fn work(&mut self, i: usize, owner: &mut dyn Owner) -> Result<bool, Error> {
        if self.t.paused() { return Ok(false); }
        let room = OUTPUT_MAX.saturating_sub(self.t.io().outgoing.len());
        let Some(c) = self.channels[i].as_mut() else { return Ok(false) };
        // After this side's CLOSE nothing more is said on the channel.
        if c.closing { (c.held, c.at) = (0, 0); c.waiting.clear(); return Ok(false); }
        if !c.out.is_empty() {
            let n = c.out.len().min(c.packet).min(c.window as usize).min(room);
            if n == 0 { return Ok(false); }
            let mut w = Writer::new(CHANNEL_DATA);
            w.u32(c.remote).string(&c.out[..n]);
            c.out.drain(..n);
            c.window -= n as u64;
            self.send(&w.data)?;
            return Ok(true);
        }
        if let Some(status) = c.ends.take() {
            // exit-status, EOF and CLOSE: the channel's end, its mode done.
            c.leave(owner);
            (c.mode, c.closing) = (Mode::Idle, true);
            let remote = c.remote;
            let mut exit = Writer::new(CHANNEL_REQUEST);
            exit.u32(remote).string(b"exit-status").bool(false).u32(status);
            self.send(&exit.data)?;
            for kind in [CHANNEL_EOF, CHANNEL_CLOSE] { let mut w = Writer::new(kind); w.u32(remote); self.send(&w.data)?; }
            return Ok(true);
        }
        let moved = c.take(owner)?;
        // The client's data used: more window once half of it is.
        if c.used >= WINDOW / 2 {
            let mut adjust = Writer::new(CHANNEL_WINDOW_ADJUST);
            adjust.u32(c.remote).u32(core::mem::take(&mut c.used));
            self.send(&adjust.data)?;
        }
        Ok(moved)
    }
}

impl Channel {
    // The channel's end, whoever ends it: its files closed. The exit status of a copy cut short.
    fn leave(&mut self, owner: &mut dyn Owner) -> u32 {
        for handle in self.files.drain(..) { let _ = owner.files().close(handle); }
        self.dirs.clear();
        self.giving = false;
        match self.copy.take().map(|mut copy| copy.end(owner.files())) { Some(Next::Done(status)) => status, _ => 0 }
    }

    fn request(&mut self, kind: &[u8], r: &mut Reader<'_>, rights: Rights, owner: &mut dyn Owner) -> Result<bool, Error> {
        let idle = self.mode == Mode::Idle && !self.closing && self.ends.is_none();
        Ok(match kind {
            // The terminal's columns: after its name in the first, first in the second.
            b"pty-req" if idle => { let columns = r.string().and_then(|_| r.u32()).unwrap_or(0); self.editor.terminal(columns); true }
            b"window-change" if self.editor.has_terminal() => { self.editor.terminal(r.u32()?); true }
            b"shell" if idle && rights.console => { self.mode = Mode::Console; self.editor.prompt(owner.prompt(), &mut self.out); true }
            b"exec" if idle && (rights.console || rights.files) => {
                // One console line, as one typed could be; or the old SCP protocol's command, for the files' right.
                let Some(line) = core::str::from_utf8(r.string()?).ok().filter(|l| l.chars().count() <= LINE_MAX && !l.chars().any(char::is_control)) else { return Ok(false) };
                match Some(line).filter(|_| rights.files).and_then(scp::asked) {
                    Some(Ok(copy)) => { (self.mode, self.copy) = (Mode::Scp, Some(copy)); self.copy(owner, |copy, files, _, out| copy.start(files, out)); }
                    Some(Err(why)) => { self.mode = Mode::Scp; self.out = scp::error(why); self.ends = Some(1); }
                    None if rights.console => { self.mode = Mode::Console; self.run(line.trim(), owner); self.ends = Some(0); }
                    None => return Ok(false),
                }
                true
            }
            b"subsystem" if idle && rights.files && r.string()? == b"sftp" => { self.mode = Mode::Sftp; true }
            _ => false,
        })
    }

    // The next of what the client sent used, as the channel's mode takes it: one console line, one SFTP request, one
    // message of a copy, or the next part of the file it is given.
    fn take(&mut self, owner: &mut dyn Owner) -> Result<bool, Error> {
        if self.giving {
            match self.copy.as_mut().and_then(|copy| copy.read(PACKET as usize, owner.files())) { Some(bytes) => self.out = bytes, None => self.giving = false }
            return Ok(true);
        }
        if self.mode == Mode::Sftp && self.message.len() >= 4 {
            let length = u32::from_be_bytes([self.message[0], self.message[1], self.message[2], self.message[3]]) as usize;
            if length == 0 || length > SFTP_MAX { return Err(Error::Protocol); }
            if self.message.len() >= 4 + length {
                let message: Vec<u8> = self.message.drain(..4 + length).skip(4).collect();
                let answer = self.sftp(&message, owner);
                self.out.extend_from_slice(&(answer.len() as u32).to_be_bytes());
                self.out.extend_from_slice(&answer);
                return Ok(true);
            }
        }
        let Some(data) = self.waiting.pop_front() else {
            // The client's end of its data: the channel's, once all of it is used.
            if !core::mem::take(&mut self.eof) || self.mode == Mode::Idle { return Ok(false); }
            self.ends = Some(self.leave(owner));
            return Ok(true);
        };
        let from = core::mem::take(&mut self.at);
        let used = match self.mode {
            Mode::Idle => data.len(),
            Mode::Sftp => { self.message.extend_from_slice(&data); data.len() }
            Mode::Scp => { self.copy(owner, |copy, files, wrote, out| copy.take(&data, files, wrote, out)); data.len() }
            Mode::Console => self.console(&data, from, owner),
        };
        self.used += (used - from) as u32;
        self.held -= used - from;
        if used < data.len() { self.at = used; self.waiting.push_front(data); }
        Ok(true)
    }

    // A step of the old SCP protocol; then the file's bytes, once the client awaits them, or the copy's end.
    fn copy(&mut self, owner: &mut dyn Owner, step: impl FnOnce(&mut Copy, &mut dyn Files, &mut dyn FnMut(&str), &mut Vec<u8>) -> Next) {
        let Some(copy) = self.copy.as_mut() else { return };
        let mut wrote = Vec::new();
        let next = step(copy, owner.files(), &mut |path| wrote.push(String::from(path)), &mut self.out);
        for path in &wrote { owner.event(Event::Wrote { path }); }
        match next { Next::Wait => {}, Next::Body => self.giving = true, Next::Done(status) => { self.copy = None; self.ends = Some(status); } }
    }

    // A console's keys from `at` on, up to the end of a line or of what is drawn at once: how far they are used. With a
    // terminal a line is edited in it; without one, lines as they come.
    fn console(&mut self, data: &[u8], at: usize, owner: &mut dyn Owner) -> usize {
        for (i, &b) in data.iter().enumerate().skip(at) {
            match self.editor.feed(b, i + 1 == data.len(), &mut self.out) {
                Step::Edited if self.out.len() < DRAWN_MAX => continue,
                Step::Edited => {}
                Step::Line(line) => if self.run(&line, owner) { self.editor.prompt(owner.prompt(), &mut self.out); } else { self.ends = Some(0); },
                Step::Dropped => self.editor.prompt(owner.prompt(), &mut self.out),
                Step::End => self.ends = Some(0),
            }
            return i + 1;
        }
        data.len()
    }

    // Runs one line; false when the console ends the session. A terminal's line ends as CR LF.
    fn run(&mut self, line: &str, owner: &mut dyn Owner) -> bool {
        if line.is_empty() { return true; }
        owner.event(Event::Command { line });
        let (out, terminal) = (&mut self.out, self.editor.has_terminal());
        owner.command(line, &mut |said| for &b in said { if b == b'\n' && terminal { out.push(b'\r'); } out.push(b); })
    }
}

mod sftp {
    pub const INIT: u8 = 1;
    pub const VERSION: u8 = 2;
    pub const OPEN: u8 = 3;
    pub const CLOSE: u8 = 4;
    pub const READ: u8 = 5;
    pub const WRITE: u8 = 6;
    pub const LSTAT: u8 = 7;
    pub const FSTAT: u8 = 8;
    pub const SETSTAT: u8 = 9;
    pub const FSETSTAT: u8 = 10;
    pub const OPENDIR: u8 = 11;
    pub const READDIR: u8 = 12;
    pub const REMOVE: u8 = 13;
    pub const MKDIR: u8 = 14;
    pub const RMDIR: u8 = 15;
    pub const REALPATH: u8 = 16;
    pub const STAT: u8 = 17;
    pub const RENAME: u8 = 18;
    pub const STATUS: u8 = 101;
    pub const HANDLE: u8 = 102;
    pub const DATA: u8 = 103;
    pub const NAME: u8 = 104;
    pub const ATTRS: u8 = 105;
    pub const READ_FLAG: u32 = 1;
    pub const WRITE_FLAG: u32 = 2;
    pub const CREATE: u32 = 8;
    pub const TRUNCATE: u32 = 0x10;
    pub const DIRECTORY: u32 = 1 << 31;
    pub const READ_MAX: u32 = 64 * 1024;
}

// Attributes in a request, read past: SIZE, UIDGID, PERMISSIONS, ACMODTIME, EXTENDED.
fn skip_attrs(r: &mut Reader<'_>) -> Result<(), Error> {
    let flags = r.u32()?;
    if flags & 1 != 0 { r.u64()?; }
    if flags & 2 != 0 { r.u32()?; r.u32()?; }
    if flags & 4 != 0 { r.u32()?; }
    if flags & 8 != 0 { r.u32()?; r.u32()?; }
    if flags & 0x8000_0000 != 0 { for _ in 0..r.u32()? { r.string()?; r.string()?; } }
    Ok(())
}

fn put_attrs(w: &mut Writer, a: &Attrs) {
    let permissions = if a.directory { 0o040755 } else { 0o100644 };
    w.u32(1 | 4 | 8).u64(a.size).u32(permissions).u32(a.modified).u32(a.modified);
}

fn handle(r: &mut Reader<'_>) -> Result<u32, Error> { let h = r.string()?; Ok(u32::from_be_bytes(h.try_into().map_err(|_| Error::Protocol)?)) }

impl Channel {
    // One SFTP request and its answer.
    fn sftp(&mut self, message: &[u8], owner: &mut dyn Owner) -> Vec<u8> {
        let kind = message[0];
        let mut r = Reader::new(&message[1..]);
        if kind == sftp::INIT { let mut w = Writer::new(sftp::VERSION); w.u32(3); return w.data; }
        let Ok(id) = r.u32() else { return status(0, BAD_MESSAGE) };
        self.sftp_request(kind, id, &mut r, owner).unwrap_or_else(|code| status(id, code))
    }

    fn sftp_request(&mut self, kind: u8, id: u32, r: &mut Reader<'_>, owner: &mut dyn Owner) -> Result<Vec<u8>, u32> {
        let path = |r: &mut Reader<'_>| -> Result<String, u32> {
            let p = core::str::from_utf8(r.string().map_err(|_| BAD_MESSAGE)?).map_err(|_| NO_SUCH_FILE)?;
            normal(p).ok_or(PERMISSION_DENIED)
        };
        let bad = |_| BAD_MESSAGE;
        // A handle is the channel's that opened it.
        let own = |h: Result<u32, Error>, files: &[u32]| h.map_err(bad).and_then(|h| if files.contains(&h) { Ok(h) } else { Err(FAILURE) });
        let files = owner.files();
        let done = |result: Result<(), u32>| result.map(|()| status(id, OK));
        match kind {
            sftp::REALPATH => {
                let p = path(r)?;
                let mut w = Writer::new(sftp::NAME);
                w.u32(id).u32(1).string(p.as_bytes()).string(p.as_bytes()).u32(0);
                Ok(w.data)
            }
            sftp::STAT | sftp::LSTAT => { let a = files.stat(&path(r)?)?; let mut w = Writer::new(sftp::ATTRS); w.u32(id); put_attrs(&mut w, &a); Ok(w.data) }
            sftp::FSTAT => { let a = files.fstat(own(handle(r), &self.files)?)?; let mut w = Writer::new(sftp::ATTRS); w.u32(id); put_attrs(&mut w, &a); Ok(w.data) }
            sftp::OPEN => {
                let p = path(r)?;
                let flags = r.u32().map_err(bad)?;
                skip_attrs(r).map_err(bad)?;
                let write = flags & sftp::WRITE_FLAG != 0;
                if flags & (sftp::READ_FLAG | sftp::WRITE_FLAG) == 0 { return Err(BAD_MESSAGE); }
                let h = files.open(&p, write, flags & sftp::CREATE != 0, flags & sftp::TRUNCATE != 0)?;
                self.files.push(h);
                if write { owner.event(Event::Wrote { path: &p }); }
                let mut w = Writer::new(sftp::HANDLE);
                w.u32(id).string(&h.to_be_bytes());
                Ok(w.data)
            }
            sftp::READ => {
                let (h, offset, length) = (own(handle(r), &self.files)?, r.u64().map_err(bad)?, r.u32().map_err(bad)?);
                let mut buffer = alloc::vec![0u8; length.min(sftp::READ_MAX) as usize];
                let n = files.read(h, offset, &mut buffer)?;
                if n == 0 && !buffer.is_empty() { return Err(EOF); }
                let mut w = Writer::new(sftp::DATA);
                w.u32(id).string(&buffer[..n]);
                Ok(w.data)
            }
            sftp::WRITE => { let (h, offset) = (own(handle(r), &self.files)?, r.u64().map_err(bad)?); let data = r.string().map_err(bad)?; done(files.write(h, offset, data)) }
            sftp::CLOSE => {
                let h = handle(r).map_err(bad)?;
                if h & sftp::DIRECTORY != 0 { return match self.dirs.get_mut((h & !sftp::DIRECTORY) as usize).and_then(Option::take) { Some(_) => Ok(status(id, OK)), None => Err(FAILURE) }; }
                let h = own(Ok(h), &self.files)?;
                self.files.retain(|&f| f != h);
                done(files.close(h))
            }
            sftp::OPENDIR => {
                let listing = files.list(&path(r)?)?;
                let slot = self.dirs.iter().position(Option::is_none).unwrap_or(self.dirs.len());
                if slot >= 16 { return Err(FAILURE); }
                if slot == self.dirs.len() { self.dirs.push(None); }
                self.dirs[slot] = Some(listing);
                let mut w = Writer::new(sftp::HANDLE);
                w.u32(id).string(&(slot as u32 | sftp::DIRECTORY).to_be_bytes());
                Ok(w.data)
            }
            sftp::READDIR => {
                let h = handle(r).map_err(bad)?;
                let listing = self.dirs.get_mut((h & !sftp::DIRECTORY) as usize).and_then(Option::as_mut).ok_or(FAILURE)?;
                if listing.is_empty() { return Err(EOF); }
                let batch: Vec<(String, Attrs)> = listing.drain(..listing.len().min(64)).collect();
                let mut w = Writer::new(sftp::NAME);
                w.u32(id).u32(batch.len() as u32);
                for (name, a) in &batch {
                    let long = alloc::format!("{} 1 mind mind {:>10} {}", if a.directory { "drwxr-xr-x" } else { "-rw-r--r--" }, a.size, name);
                    w.string(name.as_bytes()).string(long.as_bytes());
                    put_attrs(&mut w, a);
                }
                Ok(w.data)
            }
            sftp::REMOVE => { let p = path(r)?; let result = files.remove(&p); if result.is_ok() { owner.event(Event::Removed { path: &p }); } done(result) }
            sftp::MKDIR => { let p = path(r)?; skip_attrs(r).map_err(bad)?; done(files.mkdir(&p)) }
            sftp::RMDIR => { let p = path(r)?; let result = files.rmdir(&p); if result.is_ok() { owner.event(Event::Removed { path: &p }); } done(result) }
            sftp::RENAME => { let (from, to) = (path(r)?, path(r)?); let result = files.rename(&from, &to); if result.is_ok() { owner.event(Event::Wrote { path: &to }); } done(result) }
            // Times and permissions are not kept: taken, so that scp's and sftp's own SETSTAT succeed.
            sftp::SETSTAT | sftp::FSETSTAT => Ok(status(id, OK)),
            _ => Err(OP_UNSUPPORTED),
        }
    }
}

fn status(id: u32, code: u32) -> Vec<u8> {
    let text: &[u8] = match code { OK => b"ok", EOF => b"end of file", NO_SUCH_FILE => b"no such file", PERMISSION_DENIED => b"permission denied", BAD_MESSAGE => b"bad message", OP_UNSUPPORTED => b"not supported", _ => b"failure" };
    let mut w = Writer::new(sftp::STATUS);
    w.u32(id).u32(code).string(text).string(b"en");
    w.data
}
