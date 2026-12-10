#![no_std]
#![no_main]
// SSH service `ssh` (351-NET-0027, Appendix B.6): files read over SFTP, and terminals on other machines (265-NET-0111),
// for programs, through flows they lend (idl/ssh.wit 1.1). The protocol is the `ssh` crate (351-NET-0026), in steps:
// curve25519-sha256 with strict key exchange, a server known by the SHA-256 of its ssh-ed25519 host key alone,
// chacha20-poly1305, one session channel. The login is the device key's: the key service signs each one (`ssh-login`,
// idl/keystore.wit 1.2), so this service never holds the key. It has no network access of its own: every connection
// goes through the client's socket capability. Each request waits on its own server alone: its answer is deferred, and
// the loop serves the other sessions and moves every connection's bytes meanwhile (MC-5.1). Random bytes come from
// RDRAND only: without it every connection is refused. Holds: the key service's client with BADGE_KEY_SSH (slot 4).
extern crate alloc;

mod admit;

use alloc::boxed::Box;
use alloc::vec::Vec;

use mind::abi::BootInfo;
use mind::idl::codec::List;
use mind::idl::keystore::{self, Purpose as KeyPurpose};
use mind::idl::socket;
use mind::idl::ssh::{self as api, Error};
use mind::idl::wire::{self, Call};
use mind::ipc::{self, Endpoint};
use ssh::{Answer, Client, Phase, Purpose, Terminal};

const RECEIVED: usize = 9;
const KEYS: Endpoint = Endpoint(4);
const FILES: usize = 8; // open files per session
const CHUNK: usize = 4096; // the most one socket call moves
const OUTPUT_MAX: usize = 16 * 1024; // idl/ssh.wit `receive`
const WAIT_MS: u64 = 15_000; // the longest an SFTP request waits for its server
const RECEIVE_MS: u64 = 1000; // the longest a `receive` waits
const POLL_MS: u32 = 32; // the longest between two looks at the connections while they are quiet

fn now() -> u64 { mind::time::uptime_ms() as u64 }

fn socket_error(error: socket::Error) -> Error {
    match error {
        socket::Error::NoNetwork | socket::Error::Unreachable => Error::NoNetwork,
        socket::Error::Refused => Error::Refused,
        socket::Error::Timeout | socket::Error::Again => Error::Timeout,
        socket::Error::Closed => Error::Closed,
        socket::Error::Denied => Error::Denied,
        socket::Error::NoSocket | socket::Error::Limit => Error::Limit,
        socket::Error::NotFound => Error::NotFound,
        socket::Error::Invalid => Error::Invalid,
    }
}

// The flow cannot be used (revoked lease, no stack): the client's network access is what failed.
fn flow<T>(result: mind::sys::Result<Result<T, socket::Error>>) -> Result<T, Error> {
    result.map_err(|_| Error::Denied)?.map_err(socket_error)
}

fn ssh_error(error: ssh::Error) -> Error {
    match error {
        ssh::Error::Io | ssh::Error::Closed | ssh::Error::Disconnected => Error::Closed,
        ssh::Error::Again => Error::Timeout,
        ssh::Error::Protocol | ssh::Error::Algorithms | ssh::Error::Signature | ssh::Error::Mac => Error::Protocol,
        ssh::Error::HostKey => Error::HostKey,
        ssh::Error::Refused => Error::Refused,
        ssh::Error::Status(2) => Error::NotFound,
        ssh::Error::Status(3) => Error::Permission,
        ssh::Error::Status(_) => Error::Failed,
        ssh::Error::NoKey => Error::NoKey,
        ssh::Error::Random => Error::NoEntropy,
    }
}

/// The device key, as the key service gives it: its public half, and a signature for each login.
struct Device { public: [u8; 32] }

impl ssh::Keys for Device {
    fn public(&self) -> [u8; 32] { self.public }
    fn sign(&mut self, data: &[u8]) -> Option<[u8; 64]> {
        let mut signature = [0u8; 64];
        match keystore::sign(KEYS, KeyPurpose::SshLogin, data, &mut signature) { Ok(Ok(64)) => Some(signature), _ => None }
    }
}

fn random(out: &mut [u8]) -> bool { mind::random::fill(out) }

/// A request answered once its server answered.
enum Waiting { Connect(Call), Terminal(Call), HostKey(Call), Open(Call), Size(Call), Read(Call), CloseFile(Call), Receive(Call, u64) }

/// What a deferred request is answered with.
enum Done { Unit, Key([u8; 32]), File(u32), Size(u64), Data(Vec<u8>), Output(Box<api::Output>) }

fn finish(waiting: Waiting, result: Result<Done, Error>) {
    let unit = |r: &Result<Done, Error>| r.as_ref().map(|_| ()).map_err(|e| *e);
    let _ = match waiting {
        Waiting::Connect(call) => api::reply_connect(call, unit(&result)),
        Waiting::Terminal(call) => api::reply_terminal(call, unit(&result)),
        Waiting::CloseFile(call) => api::reply_close_file(call, unit(&result)),
        Waiting::HostKey(call) => match result { Ok(Done::Key(key)) => api::reply_host_key(call, Ok(&key[..])), Ok(_) => api::reply_host_key(call, Err(Error::Protocol)), Err(e) => api::reply_host_key(call, Err(e)) },
        Waiting::Open(call) => api::reply_open(call, match result { Ok(Done::File(n)) => Ok(n), Ok(_) => Err(Error::Protocol), Err(e) => Err(e) }),
        Waiting::Size(call) => api::reply_size(call, match result { Ok(Done::Size(n)) => Ok(n), Ok(_) => Err(Error::Protocol), Err(e) => Err(e) }),
        Waiting::Read(call) => match result { Ok(Done::Data(d)) => api::reply_read(call, Ok(&d[..])), Ok(_) => api::reply_read(call, Err(Error::Protocol)), Err(e) => api::reply_read(call, Err(e)) },
        Waiting::Receive(call, _) => match result { Ok(Done::Output(o)) => api::reply_receive(call, Ok(&*o)), Ok(_) => api::reply_receive(call, Err(Error::Protocol)), Err(e) => api::reply_receive(call, Err(e)) },
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Sftp, HostKey, Console, Command }

impl Kind {
    fn name(self) -> &'static str { match self { Kind::Sftp => "SFTP", Kind::HostKey => "HOST KEY", Kind::Console => "A CONSOLE", Kind::Command => "A COMMAND" } }
}

/// A session's connection: its socket on the lent flow, and the protocol in steps.
struct Link { flow: Endpoint, socket: u32, opening: bool, gone: bool, client: Client, kind: Kind, public: [u8; 32], user: List<u8, 64>, since: u64, why: Option<ssh::Error> }

impl Drop for Link { fn drop(&mut self) { if !self.gone { let _ = socket::close(self.flow, self.socket); } } }

struct Session {
    id: u32,
    owner: u64,
    flow: usize,
    peer: (u32, u16),
    link: Option<Link>,
    files: Vec<(u32, ssh::Handle)>,
    next_file: u32,
    waiting: Option<Waiting>,
    deadline: u64,
    lost: Option<Error>,
    told: bool,
}

/// What a connection is asked for.
struct Ask<'a> { kind: Kind, address: u32, port: u16, user: &'a str, pin: &'a [u8], terminal: Option<Terminal>, timeout: u32 }

struct Service { sessions: Vec<Box<Session>>, next: u32 }

fn dotted(address: u32) -> [u8; 4] { address.to_be_bytes() }

fn output(link: &mut Link) -> Result<Box<api::Output>, Error> {
    let mut out = Box::new(api::Output { data: List::default(), closed: false, ended: false, exit_status: 0 });
    let mut bytes = alloc::vec![0u8; OUTPUT_MAX];
    let n = link.client.take(&mut bytes).map_err(ssh_error)?;
    out.data = List::from_slice(&bytes[..n]).unwrap_or_default();
    out.closed = link.client.closed() && link.client.available() == 0;
    if let Some(status) = link.client.exit_status() { out.ended = true; out.exit_status = status; }
    Ok(out)
}

impl Service {
    fn index(&self, id: u32, pid: u64) -> Result<usize, Error> { self.sessions.iter().position(|s| s.id == id && s.owner == pid).ok_or(Error::NotFound) }

    // A session that takes a request now: its own, with none waiting.
    fn free(&mut self, id: u32, pid: u64) -> Result<&mut Session, Error> {
        let index = self.index(id, pid)?;
        let session = &mut *self.sessions[index];
        if session.waiting.is_some() { return Err(Error::Invalid); }
        Ok(session)
    }

    fn attach(&mut self, flow: usize, pid: u64) -> Result<u32, Error> {
        if let Err(why) = admit::admit(self.sessions.iter().map(|s| s.owner), pid) {
            match why {
                admit::Refused::Client => mind::println!("[SSH] PID {} REFUSED A SESSION: IT HOLDS {}", pid, admit::PER_CLIENT),
                admit::Refused::All => mind::println!("[SSH] PID {} REFUSED A SESSION: {} HELD IN ALL", pid, admit::IN_ALL),
            }
            return Err(Error::Limit);
        }
        // A child of the lent capability: the client's revocation removes it too.
        let flow = ipc::mint(flow, u8::MAX, 0, 0).map_err(|_| Error::Limit)?;
        self.next = self.next.wrapping_add(1).max(1);
        self.sessions.push(Box::new(Session { id: self.next, owner: pid, flow, peer: (0, 0), link: None, files: Vec::new(), next_file: 0, waiting: None, deadline: 0, lost: None, told: false }));
        Ok(self.next)
    }

    // Begins a connection: TCP opened on the lent flow, the protocol's first bytes queued; the request then waits.
    fn begin(&mut self, id: u32, pid: u64, ask: Ask) -> Result<(), Error> {
        let pin: [u8; 32] = if ask.kind == Kind::HostKey { [0; 32] } else { ask.pin.try_into().map_err(|_| Error::Invalid)? };
        if ask.kind != Kind::HostKey && !ssh::login::user_fits(ask.user.as_bytes()) { return Err(Error::Invalid); }
        let session = self.free(id, pid)?;
        if session.link.is_some() { return Err(Error::Invalid); }
        let a = dotted(ask.address);
        if !mind::random::available() {
            mind::println!("[SSH] SESSION {} OF PID {}: NO {}: REFUSED", id, pid, mind::random::source());
            return Err(Error::NoEntropy);
        }
        // Nothing is signed for the host key alone, so the device key is not asked for.
        let public = if ask.kind == Kind::HostKey { [0; 32] } else {
            match keystore::public_key(KEYS) {
                Ok(Ok(key)) if key.as_slice().len() == 32 => key.as_slice().try_into().unwrap_or([0; 32]),
                _ => { mind::println!("[SSH] SESSION {} OF PID {}: NO DEVICE KEY", id, pid); return Err(Error::NoKey); }
            }
        };
        let purpose = match ask.terminal { Some(t) => Purpose::Terminal(t), None if ask.kind == Kind::HostKey => Purpose::HostKey, None => Purpose::Sftp };
        let mut client = Client::new(purpose, ask.user.as_bytes(), pin, random).map_err(ssh_error)?;
        // Its keys exchanged again an hour after the last, as past 1 GiB (265-NET-0112).
        client.clock(now);
        let endpoint = Endpoint(session.flow);
        let socket = flow(socket::tcp_open(endpoint, ask.address, ask.port))
            .inspect_err(|e| mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} NOT REACHED: {:?}", id, pid, a[0], a[1], a[2], a[3], ask.port, e))?;
        let user = List::from_slice(ask.user.as_bytes()).unwrap_or_default();
        session.link = Some(Link { flow: endpoint, socket, opening: true, gone: false, client, kind: ask.kind, public, user, since: now(), why: None });
        session.peer = (ask.address, ask.port);
        session.deadline = now() + ask.timeout.clamp(100, 60_000) as u64;
        session.lost = None;
        session.told = false;
        Ok(())
    }

    // The request `call` waits on its session's server: answered by `settle` or `fail`.
    fn wait(&mut self, id: u32, pid: u64, mut call: Call, waiting: fn(Call) -> Waiting, deadline: Option<u64>) {
        let Ok(index) = self.index(id, pid) else { return finish(waiting(call), Err(Error::NotFound)) };
        if call.defer().is_err() {
            self.sessions[index].link = None;
            return finish(waiting(call), Err(Error::Limit));
        }
        let session = &mut *self.sessions[index];
        if let Some(deadline) = deadline { session.deadline = deadline; }
        session.waiting = Some(waiting(call));
    }

    // A ready connection of `kinds`, its session taking a request.
    fn ready(&mut self, id: u32, pid: u64, kinds: &[Kind]) -> Result<&mut Session, Error> {
        let session = self.free(id, pid)?;
        if let Some(error) = session.lost { return Err(error); }
        match &session.link {
            Some(link) if kinds.contains(&link.kind) && link.client.phase() == Phase::Ready => Ok(session),
            Some(link) if link.client.phase() != Phase::Ready => Err(Error::Invalid),
            Some(_) => Err(Error::Invalid),
            None => Err(Error::Closed),
        }
    }

    fn open(&mut self, id: u32, pid: u64, path: &str) -> Result<(), Error> {
        let session = self.ready(id, pid, &[Kind::Sftp])?;
        if session.files.len() >= FILES { return Err(Error::Limit); }
        session.link.as_mut().unwrap().client.open(path.as_bytes()).map_err(ssh_error)
    }

    fn size(&mut self, id: u32, pid: u64, file: u32) -> Result<(), Error> {
        let session = self.ready(id, pid, &[Kind::Sftp])?;
        let handle = &session.files.iter().find(|(n, _)| *n == file).ok_or(Error::NotFound)?.1;
        session.link.as_mut().unwrap().client.size(handle).map_err(ssh_error)
    }

    fn read(&mut self, id: u32, pid: u64, file: u32, offset: u64, length: u32) -> Result<(), Error> {
        let session = self.ready(id, pid, &[Kind::Sftp])?;
        let handle = &session.files.iter().find(|(n, _)| *n == file).ok_or(Error::NotFound)?.1;
        session.link.as_mut().unwrap().client.read(handle, offset, length).map_err(ssh_error)
    }

    fn close_file(&mut self, id: u32, pid: u64, file: u32) -> Result<(), Error> {
        let session = self.ready(id, pid, &[Kind::Sftp])?;
        let index = session.files.iter().position(|(n, _)| *n == file).ok_or(Error::NotFound)?;
        let (_, handle) = session.files.swap_remove(index);
        session.link.as_mut().unwrap().client.close(handle).map_err(ssh_error)
    }

    fn send(&mut self, id: u32, pid: u64, data: &[u8]) -> Result<u32, Error> {
        let session = self.ready(id, pid, &[Kind::Console, Kind::Command])?;
        let link = session.link.as_mut().unwrap();
        if link.client.closed() { return Err(Error::Closed); }
        link.client.write(data).map(|n| n as u32).map_err(ssh_error)
    }

    // What came, now; None when nothing did and the channel is open: the request waits.
    fn receive(&mut self, id: u32, pid: u64) -> Result<Option<Box<api::Output>>, Error> {
        let session = self.ready(id, pid, &[Kind::Console, Kind::Command])?;
        let link = session.link.as_mut().unwrap();
        if link.client.available() == 0 && !link.client.closed() && !link.gone { return Ok(None); }
        output(link).map(Some)
    }

    fn resize(&mut self, id: u32, pid: u64, cols: u16, rows: u16) -> Result<(), Error> {
        let session = self.ready(id, pid, &[Kind::Console, Kind::Command])?;
        session.link.as_mut().unwrap().client.resize(cols as u32, rows as u32).map_err(ssh_error)
    }

    fn signal(&mut self, id: u32, pid: u64, name: &str) -> Result<(), Error> {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) { return Err(Error::Invalid); }
        let session = self.ready(id, pid, &[Kind::Console, Kind::Command])?;
        session.link.as_mut().unwrap().client.signal(name.as_bytes()).map_err(ssh_error)
    }

    // Moves session `i`'s bytes both ways and takes its protocol a step; then answers its request if it can be.
    // Whether anything moved.
    fn pump(&mut self, i: usize) -> bool {
        let session = &mut *self.sessions[i];
        let Some(link) = session.link.as_mut().filter(|l| !l.gone) else { return false };
        let mut moved = false;
        let result = (|| -> Result<(), Error> {
            if link.opening {
                match flow(socket::tcp_opened(link.flow, link.socket)) {
                    Ok(()) => { link.opening = false; moved = true; }
                    Err(Error::Timeout) => return Ok(()),
                    Err(error) => return Err(error),
                }
            }
            let mut buffer = [0u8; CHUNK];
            loop {
                let room = link.client.room().min(CHUNK);
                if room == 0 { break; }
                match flow(socket::tcp_receive(link.flow, link.socket, room as u32, &mut buffer[..room])) {
                    Ok(n) if n > 0 => { link.client.input(&buffer[..n]).map_err(ssh_error)?; moved = true; }
                    Ok(_) | Err(Error::Timeout) => break,
                    Err(Error::Closed) => { link.client.input_ended(); moved = true; break; }
                    Err(error) => return Err(error),
                }
            }
            let stepped = link.client.step(&mut Device { public: link.public });
            loop {
                let out = link.client.output();
                if out.is_empty() { break; }
                let n = flow(socket::tcp_send(link.flow, link.socket, &out[..out.len().min(CHUNK)]))? as usize;
                if n == 0 { break; }
                link.client.sent(n);
                moved = true;
            }
            match stepped {
                Ok(_) => Ok(()),
                // A terminal's server closed the connection after the channel: its last bytes stay to be taken.
                Err(ssh::Error::Closed) if link.client.closed() => { let _ = socket::close(link.flow, link.socket); link.gone = true; Ok(()) }
                Err(error) => { link.why = Some(error); Err(ssh_error(error)) }
            }
        })();
        match result {
            Ok(()) => self.settle(i),
            Err(error) => self.fail(i, error),
        }
        moved
    }

    // Answers session `i`'s request once what it waits for came, or its deadline passed.
    fn settle(&mut self, i: usize) {
        let session = &mut *self.sessions[i];
        let (id, pid, a, port) = (session.id, session.owner, dotted(session.peer.0), session.peer.1);
        let Some(link) = session.link.as_mut() else { return };
        // A terminal's end, logged once: its kind, how it ended and its bytes, never the bytes themselves (MC-10.2).
        if link.client.closed() && !session.told {
            session.told = true;
            let (got, gave) = link.client.counts();
            match link.client.exit_status() {
                Some(status) => mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} {} ENDED, EXIT STATUS {}, {} BYTES IN, {} OUT", id, pid, a[0], a[1], a[2], a[3], port, link.kind.name(), status, got, gave),
                None => mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} {} ENDED, NO EXIT STATUS, {} BYTES IN, {} OUT", id, pid, a[0], a[1], a[2], a[3], port, link.kind.name(), got, gave),
            }
        }
        let Some(waiting) = session.waiting.take() else { return };
        let late = now() >= session.deadline;
        let phase = link.client.phase();
        let done = match &waiting {
            Waiting::Connect(_) | Waiting::Terminal(_) if phase == Phase::Ready => {
                let user = core::str::from_utf8(link.user.as_slice()).unwrap_or("?");
                mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} BY ITS PINNED HOST KEY, LOGGED IN AS {} WITH THE DEVICE KEY: {}", id, pid, a[0], a[1], a[2], a[3], port, user, link.kind.name());
                Some(Ok(Done::Unit))
            }
            Waiting::HostKey(_) => match phase {
                Phase::HostKey(key) => {
                    mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} HOST KEY SHA256 {:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}..., NOTHING SIGNED", id, pid, a[0], a[1], a[2], a[3], port, key[0], key[1], key[2], key[3], key[4], key[5], key[6], key[7]);
                    session.link = None;
                    Some(Ok(Done::Key(key)))
                }
                _ => None,
            },
            Waiting::Open(_) | Waiting::Size(_) | Waiting::Read(_) | Waiting::CloseFile(_) => match link.client.answer() {
                Some(Ok(Answer::Handle(handle))) => {
                    session.next_file = session.next_file.wrapping_add(1).max(1);
                    session.files.push((session.next_file, handle));
                    Some(Ok(Done::File(session.next_file)))
                }
                Some(Ok(Answer::Size(Some(size)))) => Some(Ok(Done::Size(size))),
                Some(Ok(Answer::Size(None))) => Some(Err(Error::NotFound)),
                Some(Ok(Answer::Data(data))) => Some(Ok(Done::Data(data))),
                Some(Ok(Answer::Done)) => Some(Ok(Done::Unit)),
                Some(Err(error)) => Some(Err(ssh_error(error))),
                None => None,
            },
            Waiting::Receive(_, until) => {
                if link.client.available() > 0 || link.client.closed() || link.gone || now() >= *until { Some(output(link).map(Done::Output)) } else { None }
            }
            Waiting::Connect(_) | Waiting::Terminal(_) => None,
        };
        match done {
            Some(result) => finish(waiting, result),
            None if late && !matches!(waiting, Waiting::Receive(..)) => { session.waiting = Some(waiting); self.fail(i, Error::Timeout); }
            None => session.waiting = Some(waiting),
        }
    }

    // Session `i`'s connection failed: logged, closed, and its request answered; a terminal's next request is told.
    fn fail(&mut self, i: usize, error: Error) {
        let session = &mut *self.sessions[i];
        let (id, pid, a, port) = (session.id, session.owner, dotted(session.peer.0), session.peer.1);
        let ready = session.link.as_ref().is_some_and(|l| l.client.phase() == Phase::Ready);
        if let Some(link) = session.link.as_ref() {
            let (got, gave) = link.client.counts();
            if ready {
                // The protocol's own reason when it has one (a key exchange whose algorithms do not agree: Algorithms).
                match link.why {
                    Some(why) => mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} {} LOST ({:?}, {:?}), {} BYTES IN, {} OUT", id, pid, a[0], a[1], a[2], a[3], port, link.kind.name(), error, why, got, gave),
                    None => mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} {} LOST ({:?}), {} BYTES IN, {} OUT", id, pid, a[0], a[1], a[2], a[3], port, link.kind.name(), error, got, gave),
                }
            } else {
                let why = match error {
                    Error::HostKey => "REFUSED: NOT THE PINNED HOST KEY, NOTHING SIGNED",
                    Error::Refused => "THE SERVER REFUSED THE LOGIN OR THE CHANNEL",
                    Error::NoKey => "NO SIGNATURE FROM THE KEY SERVICE",
                    Error::Timeout => "NO ANSWER BEFORE ITS DEADLINE",
                    _ if link.opening => "NOT REACHED",
                    _ => "FAILED",
                };
                mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} {} ({:?}) AFTER {} MS", id, pid, a[0], a[1], a[2], a[3], port, why, error, now() - link.since);
            }
        }
        session.link = None;
        session.files.clear();
        if ready { session.lost = Some(error); }
        if let Some(waiting) = session.waiting.take() { finish(waiting, Err(error)); }
    }

    fn end(&mut self, index: usize) {
        let mut session = self.sessions.swap_remove(index);
        if let Some(waiting) = session.waiting.take() { finish(waiting, Err(Error::Closed)); }
        let flow = session.flow;
        // The connection's socket closes with it, then the lent flow goes.
        drop(session);
        let _ = ipc::drop_cap(flow);
    }

    fn close(&mut self, id: u32, pid: u64) -> Result<(), Error> {
        let index = self.index(id, pid)?;
        if self.sessions[index].waiting.is_some() { return Err(Error::Invalid); }
        let session = &*self.sessions[index];
        if let Some(link) = session.link.as_ref().filter(|l| matches!(l.kind, Kind::Console | Kind::Command) && !session.told) {
            let (a, (got, gave)) = (dotted(session.peer.0), link.client.counts());
            mind::println!("[SSH] SESSION {} OF PID {}: {}.{}.{}.{}:{} {} CLOSED BY ITS CLIENT, {} BYTES IN, {} OUT", id, pid, a[0], a[1], a[2], a[3], session.peer.1, link.kind.name(), got, gave);
        }
        self.end(index);
        Ok(())
    }

    // Sessions of processes that ended.
    fn expire(&mut self) {
        while let Some(index) = self.sessions.iter().position(|s| !mind::process::alive(s.owner)) {
            mind::println!("[SSH] PROCESS {} ENDED: SESSION {} CLOSED", self.sessions[index].owner, self.sessions[index].id);
            self.end(index);
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("ssh — the SSH service: reads files over SFTP and keeps terminals on other machines for programs, through the flows they lend, logged in as the device, each login signed by keystore.");
    let mut service = Service { sessions: Vec::new(), next: 0 };
    let (entropy, outcome) = if mind::random::available() { ("RANDOM FROM ", "") } else { ("NO ", ": EVERY CONNECTION WILL BE REFUSED") };
    mind::println!("[SSH] READY: SFTP READS AND TERMINALS, LOGINS SIGNED BY THE KEY SERVICE, {}{}{}", entropy, mind::random::source(), outcome);
    let mut scratch = Box::new([0u8; api::REQUEST_MAX]);
    let (mut checked, mut poll) = (0u64, 1u32);
    loop {
        if now() - checked >= 1000 { checked = now(); service.expire(); }
        let live = service.sessions.iter().any(|s| s.link.as_ref().is_some_and(|l| !l.gone));
        match Endpoint::SERVICE.recv_timeout(RECEIVED, if live { poll } else { 1000 }) {
            Ok(request) if request.is_call => { serve(&mut service, &request, &mut scratch); poll = 1; }
            Ok(_) | Err(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)) => {}
            // Started by hand rather than by init: no endpoint of its own to serve.
            Err(_) => { mind::println!("[SSH] NO ENDPOINT TO SERVE: NOTHING TO DO"); mind::process::exit_with(1) }
        }
        // Every connection's bytes, and the requests they answer; looked at more often while they move.
        let mut moved = false;
        for i in 0..service.sessions.len() { moved |= service.pump(i); }
        for i in 0..service.sessions.len() { if service.sessions[i].link.is_none() || service.sessions[i].link.as_ref().is_some_and(|l| l.gone) { service.settle(i); } }
        poll = if moved { 1 } else { (poll * 2).min(POLL_MS) };
    }
}

fn serve(service: &mut Service, request: &ipc::Received, scratch: &mut [u8; api::REQUEST_MAX]) {
    let pid = request.sender;
    let _ = match api::decode(request, RECEIVED, scratch) {
        Err(reason) => wire::reject(reason),
        Ok((api::Request::Attach { flow }, call)) => api::reply_attach(call, service.attach(flow, pid)),
        Ok((api::Request::Connect { session, address, port, user, pin, timeout_ms }, call)) => {
            match service.begin(session, pid, Ask { kind: Kind::Sftp, address, port, user: user.as_str(), pin, terminal: None, timeout: timeout_ms }) {
                Ok(()) => { service.wait(session, pid, call, Waiting::Connect, None); Ok(()) }
                Err(error) => api::reply_connect(call, Err(error)),
            }
        }
        Ok((api::Request::HostKey { session, address, port, timeout_ms }, call)) => {
            match service.begin(session, pid, Ask { kind: Kind::HostKey, address, port, user: "", pin: &[], terminal: None, timeout: timeout_ms }) {
                Ok(()) => { service.wait(session, pid, call, Waiting::HostKey, None); Ok(()) }
                Err(error) => api::reply_host_key(call, Err(error)),
            }
        }
        Ok((api::Request::Terminal { session, address, port, user, pin, term, cols, rows, command, timeout_ms }, call)) => {
            let kind = if command.as_str().is_empty() { Kind::Console } else { Kind::Command };
            let terminal = Terminal { term: term.as_str().as_bytes().to_vec(), cols: cols as u32, rows: rows as u32, command: command.as_str().as_bytes().to_vec() };
            let valid = term.as_str().bytes().all(|b| b.is_ascii_graphic()) && cols > 0 && rows > 0;
            match valid.then_some(()).ok_or(Error::Invalid).and_then(|_| service.begin(session, pid, Ask { kind, address, port, user: user.as_str(), pin, terminal: Some(terminal), timeout: timeout_ms })) {
                Ok(()) => { service.wait(session, pid, call, Waiting::Terminal, None); Ok(()) }
                Err(error) => api::reply_terminal(call, Err(error)),
            }
        }
        Ok((api::Request::Open { session, path }, call)) => match service.open(session, pid, path.as_str()) {
            Ok(()) => { service.wait(session, pid, call, Waiting::Open, Some(now() + WAIT_MS)); Ok(()) }
            Err(error) => api::reply_open(call, Err(error)),
        },
        Ok((api::Request::Size { session, file }, call)) => match service.size(session, pid, file) {
            Ok(()) => { service.wait(session, pid, call, Waiting::Size, Some(now() + WAIT_MS)); Ok(()) }
            Err(error) => api::reply_size(call, Err(error)),
        },
        Ok((api::Request::Read { session, file, offset, length }, call)) => match service.read(session, pid, file, offset, length) {
            Ok(()) => { service.wait(session, pid, call, Waiting::Read, Some(now() + WAIT_MS)); Ok(()) }
            Err(error) => api::reply_read(call, Err(error)),
        },
        Ok((api::Request::CloseFile { session, file }, call)) => match service.close_file(session, pid, file) {
            Ok(()) => { service.wait(session, pid, call, Waiting::CloseFile, Some(now() + WAIT_MS)); Ok(()) }
            Err(error) => api::reply_close_file(call, Err(error)),
        },
        Ok((api::Request::Close { session }, call)) => api::reply_close(call, service.close(session, pid)),
        Ok((api::Request::Send { session, data }, call)) => api::reply_send(call, service.send(session, pid, data)),
        Ok((api::Request::Receive { session, wait_ms }, call)) => match service.receive(session, pid) {
            Ok(Some(out)) => api::reply_receive(call, Ok(&*out)),
            Ok(None) => {
                let until = now() + (wait_ms as u64).min(RECEIVE_MS);
                service.wait(session, pid, call, |call| Waiting::Receive(call, 0), None);
                if let Ok(index) = service.index(session, pid) {
                    if let Some(Waiting::Receive(_, at)) = service.sessions[index].waiting.as_mut() { *at = until; }
                }
                Ok(())
            }
            Err(error) => api::reply_receive(call, Err(error)),
        },
        Ok((api::Request::Resize { session, cols, rows }, call)) => api::reply_resize(call, service.resize(session, pid, cols, rows)),
        Ok((api::Request::Signal { session, name }, call)) => api::reply_signal(call, service.signal(session, pid, name.as_str())),
    };
}
