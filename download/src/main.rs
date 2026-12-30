#![no_std]
#![no_main]
extern crate alloc;
// download FILE URL [--sha256 HEX] [--tries N] [--pin HEX]: downloads URL into FILE over HTTP/1.1 with mind::http
// (351-NET-0001), over TLS 1.3 for https (351-NET-0002). A
// file already partly there, and a connection cut midway, are resumed with `Range`. The network is the flow grant its
// launcher got from the policy broker (name lookups too, with a `download dns` line), the file a client confined to its
// directory (REQUEST_FILE). The response head is parsed by the parser service (REQUEST_PARSE, 109-NET-0009), which holds
// neither; download checks what it says against what it asked for. https runs a session of the TLS service over the
// same flow grant (REQUEST_TLS); the server is verified against the system's roots, or by its pinned key (--pin).
// sftp reads the file through the SSH service over the same flow grant (REQUEST_SSH, 351-NET-0027), logged in with the
// device key, the server known by its pinned host key alone.
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, ERR_TIMEOUT, SLOT_FILE, SLOT_NETWORK, SLOT_PARSE, SLOT_SSH, SLOT_TLS};
use mind::fs::{self, File, MODE_CREATE, MODE_WRITE};
use mind::http::{self, Head, Parser, Sink, Transport, Url};
use mind::idl::{socket, ssh, wire};
use mind::tls;
use core::sync::atomic::{AtomicUsize, Ordering};
use mind::ipc::Endpoint;

mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_FILE | REQUEST_PARSE | REQUEST_TLS | REQUEST_SSH);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SSH: Endpoint = Endpoint(SLOT_SSH);
const SFTP_READ: u64 = 32 * 1024; // ssh.wit's largest read
const IDLE_MS: usize = 15_000; // no progress for this long: the connection counts as cut
const STAGE: usize = 64 * 1024; // the body is written to the file in pieces of this size
// No call to the stack, the TLS service, a parser or the loader waits longer, so a stalled connection ends in another
// try or an error rather than a hang (requests-NET.md, the resume that hung on i9). Above the services' own 10 s.
const CALL_MS: u32 = 60_000;
// No flush or read of the file's check waits longer: one 16 KiB read, or a flush of a 64-sector cache (audit H13).
const FILE_MS: u32 = 60_000;
const PROGRESS: usize = 8 << 20; // the check logs its progress after each this many bytes read back
// The endpoint of this download's own parser, ended on every way out (109-NET-0010); 0: the shared service.
static OWN_PARSER: AtomicUsize = AtomicUsize::new(0);

fn now() -> usize { mind::time::uptime_ms() }

fn timed_out<T>(result: &mind::sys::Result<T>) -> bool { matches!(result, Err(mind::sys::Error::Other(ERR_TIMEOUT))) }

// A TCP connection of the flow grant.
struct Tcp { socket: u32 }

impl Transport for Tcp {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, deadline) = (0, now() + IDLE_MS);
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            match socket::tcp_send(STACK, self.socket, &data[sent..end]) {
                Ok(Ok(0)) if now() < deadline => { mind::time::sleep(5); }
                Ok(Ok(n)) if n > 0 => sent += n as usize,
                _ => return Err(http::Error::Transport),
            }
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let deadline = now() + IDLE_MS;
        let length = buffer.len().min(4096);
        loop {
            match socket::tcp_receive(STACK, self.socket, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) if n > 0 => return Ok(n),
                Ok(Err(socket::Error::Closed)) => return Ok(0),
                Ok(Ok(_)) | Ok(Err(socket::Error::Again)) if now() < deadline => { mind::time::sleep(2); }
                _ => return Err(http::Error::Transport),
            }
        }
    }
}

impl Drop for Tcp { fn drop(&mut self) { let _ = socket::close(STACK, self.socket); } }

// A TLS session of the TLS service over the flow grant.
struct Tls { session: u32 }

impl Transport for Tls {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, deadline) = (0, now() + IDLE_MS);
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            match tls::send(TLS, self.session, &data[sent..end]) {
                Ok(Ok(n)) if n > 0 => sent += n as usize,
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) if now() < deadline => { mind::time::sleep(5); }
                _ => return Err(http::Error::Transport),
            }
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let deadline = now() + IDLE_MS;
        let length = buffer.len().min(4096);
        loop {
            match tls::receive(TLS, self.session, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) if n > 0 => return Ok(n),
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) if now() < deadline => { mind::time::sleep(2); }
                _ => return Err(http::Error::Transport),
            }
        }
    }
}

impl Drop for Tls { fn drop(&mut self) { let _ = tls::close(TLS, self.session); } }

// The connection of one GET: plain TCP, or TLS over it.
enum Link { Tcp(Tcp), Tls(Tls) }

impl Transport for Link {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> { match self { Link::Tcp(t) => t.send(data), Link::Tls(t) => t.send(data) } }
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> { match self { Link::Tcp(t) => t.receive(buffer), Link::Tls(t) => t.receive(buffer) } }
}

// What a connection attempt came to: a link, a failure worth another try, or one that asking again will not change.
enum Connected { Link(Link), Retry, Fatal(tls::Error) }

fn connect(url: &Url, (address, port): (u32, u16), pin: Option<&[u8; 32]>) -> Connected {
    if !url.https {
        let connected = socket::tcp_connect(STACK, address, port, 10_000);
        if timed_out(&connected) { mind::println!("DOWNLOAD: CONNECT: NO ANSWER FROM THE STACK IN {} S", CALL_MS / 1000); return Connected::Retry; }
        return match connected {
            Ok(Ok(socket)) => Connected::Link(Link::Tcp(Tcp { socket })),
            Ok(Err(error)) => { mind::println!("DOWNLOAD: CONNECT: {:?}", error); Connected::Retry }
            Err(_) => fail(format_args!("NO NETWORK GRANT")),
        };
    }
    // The TLS service gets a child of the flow grant: the policy that applies to download applies to the session.
    let attached = tls::attach(TLS, SLOT_NETWORK);
    if timed_out(&attached) { mind::println!("DOWNLOAD: CONNECT: NO ANSWER FROM THE TLS SERVICE IN {} S", CALL_MS / 1000); return Connected::Retry; }
    let session = match attached {
        Ok(Ok(session)) => session,
        Ok(Err(error)) => return Connected::Fatal(error),
        Err(_) => fail(format_args!("NO TLS SERVICE")),
    };
    let link = Tls { session };
    let connected = match pin {
        Some(pin) => tls::connect_pinned(TLS, session, url.host, address, port, pin, 10_000),
        None => tls::connect(TLS, session, url.host, address, port, false, 10_000),
    };
    if timed_out(&connected) { mind::println!("DOWNLOAD: CONNECT: NO ANSWER FROM THE TLS SERVICE IN {} S", CALL_MS / 1000); return Connected::Retry; }
    match connected {
        Ok(Ok(_)) => Connected::Link(Link::Tls(link)),
        Ok(Err(error @ (tls::Error::Refused | tls::Error::Timeout | tls::Error::Closed | tls::Error::NoNetwork))) => { mind::println!("DOWNLOAD: CONNECT: {:?}", error); Connected::Retry }
        Ok(Err(error)) => Connected::Fatal(error),
        Err(_) => fail(format_args!("NO TLS SERVICE")),
    }
}

// The file, written in pieces of STAGE bytes (on the heap: the stack is 64 KiB).
struct Output { file: File, stage: Vec<u8>, staged: usize, at: u64, failed: bool }

impl Output {
    fn flush(&mut self) -> Result<(), http::Error> {
        if self.staged > 0 {
            // The file's writes keep no limit: CALL_MS is for the network's side.
            let written = wire::with_timeout(0, || self.file.write_at(self.at as usize, &self.stage[..self.staged]));
            if written != Ok(self.staged) { self.failed = true; return Err(http::Error::Sink); }
            self.at += self.staged as u64;
            self.staged = 0;
        }
        Ok(())
    }
}

impl Sink for Output {
    fn begin(&mut self, start: u64, _total: u64) -> Result<(), http::Error> {
        self.flush()?;
        // The server sends the whole file again: what was there goes.
        if (self.file.size() as u64) > start && self.file.truncate(start as usize).is_err() { self.failed = true; return Err(http::Error::Sink); }
        self.at = start;
        Ok(())
    }

    fn write(&mut self, offset: u64, mut data: &[u8]) -> Result<(), http::Error> {
        if offset != self.at + self.staged as u64 { return Err(http::Error::Sink); }
        while !data.is_empty() {
            let take = data.len().min(STAGE - self.staged);
            self.stage[self.staged..self.staged + take].copy_from_slice(&data[..take]);
            self.staged += take;
            data = &data[take..];
            if self.staged == STAGE { self.flush()?; }
        }
        Ok(())
    }
}

// A resume's request and its head in the log, so that a stall shows the step it stopped at.
struct Traced<'a, T> { inner: &'a mut T, offset: u64, on: bool }

impl<T: Transport> Transport for Traced<'_, T> {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let sent = self.inner.send(data);
        if core::mem::take(&mut self.on) { mind::println!("DOWNLOAD: ASKED FOR THE REST FROM BYTE {}{}", self.offset, if sent.is_ok() { "" } else { ": NOT SENT" }); }
        sent
    }
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> { self.inner.receive(buffer) }
}

impl<T: Parser> Parser for Traced<'_, T> {
    fn head(&mut self, head: &[u8]) -> Result<Head, http::Error> {
        let parsed = self.inner.head(head);
        if self.on {
            match &parsed { Ok(h) => mind::println!("DOWNLOAD: ITS HEAD PARSED: STATUS {}", h.status), Err(e) => mind::println!("DOWNLOAD: ITS HEAD NOT PARSED: {:?}", e) }
        }
        parsed
    }
}

// An sftp:// URL: sftp://USER@HOST[:PORT]/PATH, the path as the server takes it.
struct SftpUrl<'a> { user: &'a str, host: &'a str, port: u16, path: &'a str }

impl<'a> SftpUrl<'a> {
    fn parse(url: &'a str) -> Option<Self> {
        let rest = url.strip_prefix("sftp://")?;
        let (authority, path) = rest.split_at(rest.find('/')?);
        let (user, server) = authority.split_once('@')?;
        let (host, port) = match server.rsplit_once(':') { Some((host, port)) => (host, port.parse::<u16>().ok().filter(|&p| p != 0)?), None => (server, 22) };
        let fits = |s: &str, max: usize| !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_graphic());
        (fits(user, 64) && fits(host, 253) && fits(path, 255)).then_some(SftpUrl { user, host, port, path })
    }
}

// A session of the SSH service, closed on every way out.
struct SshSession(u32);
impl Drop for SshSession { fn drop(&mut self) { let _ = ssh::close(SSH, self.0); } }

// What an SFTP attempt came to: the file's size once all of it is in `output`, a cut or a failure worth another try,
// or a refusal that asking again will not change.
enum Sftp { Done(u64), Retry, Fatal(&'static str, ssh::Error) }

// One SFTP attempt: a session over a child of the flow grant, the login, the file read from where `output` ends.
fn sftp_attempt(url: &SftpUrl, address: u32, pin: &[u8; 32], output: &mut Output, resuming: bool) -> Sftp {
    let session = match ssh::attach(SSH, SLOT_NETWORK) {
        Ok(Ok(session)) => SshSession(session),
        Ok(Err(error)) => return Sftp::Fatal("ATTACH", error),
        Err(_) => { mind::println!("DOWNLOAD: CONNECT: NO ANSWER FROM THE SSH SERVICE"); return Sftp::Retry }
    };
    match ssh::connect(SSH, session.0, address, url.port, url.user, pin, 10_000) {
        Ok(Ok(())) => {}
        Ok(Err(error @ (ssh::Error::Refused | ssh::Error::Timeout | ssh::Error::Closed | ssh::Error::NoNetwork))) => { mind::println!("DOWNLOAD: CONNECT: {:?}", error); return Sftp::Retry }
        Ok(Err(error)) => return Sftp::Fatal("CONNECT", error),
        Err(_) => { mind::println!("DOWNLOAD: CONNECT: NO ANSWER FROM THE SSH SERVICE"); return Sftp::Retry }
    }
    let file = match ssh::open(SSH, session.0, url.path) {
        Ok(Ok(file)) => file,
        Ok(Err(error)) => return Sftp::Fatal("OPEN", error),
        Err(_) => return Sftp::Retry,
    };
    let total = match ssh::size(SSH, session.0, file) {
        Ok(Ok(total)) => total,
        Ok(Err(error)) => return Sftp::Fatal("SIZE", error),
        Err(_) => return Sftp::Retry,
    };
    // A file longer than the server's is not a part of it: it starts again.
    let start = if output.at > total { 0 } else { output.at };
    if output.begin(start, total).is_err() { return Sftp::Fatal("WRITE", ssh::Error::Failed); }
    if resuming && start > 0 { mind::println!("DOWNLOAD: ASKED FOR THE REST FROM BYTE {}", start); }
    let mut buffer = alloc::vec![0u8; SFTP_READ as usize];
    let mut offset = start;
    while offset < total {
        let length = (total - offset).min(SFTP_READ) as u32;
        match ssh::read(SSH, session.0, file, offset, length, &mut buffer) {
            Ok(Ok(got)) if got > 0 => {
                if output.write(offset, &buffer[..got]).is_err() { return Sftp::Fatal("WRITE", ssh::Error::Failed); }
                offset += got as u64;
            }
            // The server's file ended before the size it gave, or the connection went: what came is kept.
            Ok(Ok(_)) | Ok(Err(ssh::Error::Closed | ssh::Error::Timeout | ssh::Error::Refused | ssh::Error::NoNetwork)) | Err(_) => {
                if output.flush().is_err() { return Sftp::Fatal("WRITE", ssh::Error::Failed); }
                mind::println!("DOWNLOAD: CONNECTION CUT AT {} OF {}, RESUMING", output.at, total);
                return Sftp::Retry;
            }
            Ok(Err(error)) => return Sftp::Fatal("READ", error),
        }
    }
    let _ = ssh::close_file(SSH, session.0, file);
    if output.flush().is_err() { return Sftp::Fatal("WRITE", ssh::Error::Failed); }
    Sftp::Done(total)
}

fn ipv4(text: &str) -> Option<u32> {
    let mut address = [0u8; 4]; let mut parts = text.split('.');
    for byte in address.iter_mut() { *byte = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

fn hex(digest: &[u8; 32]) -> [u8; 64] {
    let mut out = [0u8; 64];
    for (k, b) in digest.iter().enumerate() { out[2 * k] = b"0123456789abcdef"[(b >> 4) as usize]; out[2 * k + 1] = b"0123456789abcdef"[(b & 15) as usize]; }
    out
}

// A file call that failed after FILE_MS got no answer: fs::Error tells a timeout from a missing service no further.
fn unanswered(took: usize) -> bool { took >= FILE_MS as usize }

// The SHA-256 of the file as it is on the disk: flushed, then read back. Each step's time is logged, the reads' share
// apart from the hashing's, and a call to the file service that does not come back in FILE_MS ends the program with
// the step named (audit H13: a recheck that printed nothing for 300 s).
fn sha256(path: &str, file: &File) -> [u8; 32] {
    let started = now();
    let flushed = wire::with_timeout(FILE_MS, || file.flush());
    let took = now() - started;
    match flushed {
        Ok(()) => mind::println!("DOWNLOAD: FLUSHED IN {} MS", took),
        Err(_) if unanswered(took) => fail(format_args!("THE FILE SERVICE DID NOT FLUSH {} IN {} S", path, FILE_MS / 1000)),
        Err(error) => fail(format_args!("CANNOT FLUSH {}: {:?}", path, error)),
    }
    let mut hash = mind::sha256::Sha256::new();
    let mut buffer = [0u8; fs::CHUNK];
    let (size, started) = (file.size(), now());
    let (mut offset, mut next, mut reading, mut longest) = (0, PROGRESS, 0, 0);
    let report = |offset, reading, longest| mind::println!("DOWNLOAD: READ BACK {} OF {} BYTES IN {} MS ({} MS IN READS, THE LONGEST {} MS)", offset, size, now() - started, reading, longest);
    while offset < size {
        let asked = now();
        let read = wire::with_timeout(FILE_MS, || file.read_at(offset, &mut buffer));
        let took = now() - asked;
        let got = match read {
            Ok(0) => fail(format_args!("CANNOT READ {} BACK: IT ENDS AT {} OF {} BYTES", path, offset, size)),
            Ok(got) => got,
            Err(_) if unanswered(took) => fail(format_args!("THE FILE SERVICE DID NOT ANSWER A READ OF {} AT {} IN {} S", path, offset, FILE_MS / 1000)),
            Err(error) => fail(format_args!("CANNOT READ {} BACK AT {}: {:?}", path, offset, error)),
        };
        (reading, longest) = (reading + took, longest.max(took));
        hash.update(&buffer[..got]);
        offset += got;
        if offset >= next && offset < size { report(offset, reading, longest); next = offset + PROGRESS; }
    }
    report(offset, reading, longest);
    hash.finish()
}

fn fail(what: core::fmt::Arguments) -> ! {
    mind::println!("DOWNLOAD: {}", what);
    let own = OWN_PARSER.swap(0, Ordering::Relaxed);
    if own != 0 { mind::parse::end_session(Endpoint(own)); }
    mind::process::exit_with(1)
}

// The client the launcher lent is confined to the file's directory; the file is opened there, to be written on.
fn open_output(path: &str) -> Output {
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
        let (volume, rest) = fs::split(path);
        let parent = rest.rfind('/').map_or("", |i| &rest[..i]);
        let mut base = [0u8; 300];
        let len = volume.len() + 1 + parent.len();
        if len <= base.len() {
            base[..volume.len()].copy_from_slice(volume.as_bytes());
            base[volume.len()] = b':';
            base[volume.len() + 1..len].copy_from_slice(parent.as_bytes());
            let base = core::str::from_utf8(&base[..len]).unwrap_or("");
            fs::use_scope(Endpoint(SLOT_FILE), if volume.is_empty() { parent } else { base });
        }
    }
    let file = match File::open_mode(path, MODE_WRITE | MODE_CREATE) { Ok(file) => file, Err(error) => fail(format_args!("CANNOT OPEN {}: {:?}", path, error)) };
    let output = Output { at: file.size() as u64, file, stage: alloc::vec![0; STAGE], staged: 0, failed: false };
    if output.at > 0 { mind::println!("DOWNLOAD: RESUMING {} AT {}", path, output.at); }
    output
}

// A host's address: A.B.C.D, or a name the stack looks up (a `download dns` policy line).
fn resolve(host: &str) -> u32 {
    match ipv4(host) {
        Some(address) => address,
        None => match socket::resolve(STACK, host, 0, 0, 5000) {
            Ok(Ok(address)) => address,
            Ok(Err(error)) => fail(format_args!("CANNOT LOOK UP {}: {:?}", host, error)),
            Err(_) => fail(format_args!("NO NETWORK GRANT")),
        },
    }
}

// The end of a download: how it went, then the file's SHA-256 as it is on the disk, against the one expected.
fn finish(path: &str, output: &Output, already: bool, total: u64, started: usize, connections: u32, expected: Option<&str>) {
    if already {
        mind::println!("DOWNLOAD: ALREADY COMPLETE, {} BYTES", total);
    } else {
        mind::println!("DOWNLOAD: DONE {} BYTES IN {} MS, {} CONNECTIONS", total, now() - started, connections);
    }
    let digest = hex(&sha256(path, &output.file));
    let digest = core::str::from_utf8(&digest).unwrap_or("");
    match expected {
        None => mind::println!("DOWNLOAD: SHA256 {}", digest),
        Some(h) if h.eq_ignore_ascii_case(digest) => mind::println!("DOWNLOAD: SHA256 {} MATCHES", digest),
        Some(_) => fail(format_args!("SHA256 {} DOES NOT MATCH", digest)),
    }
}

// sftp://: the file read through the SSH service, resumed from where the file ends, each attempt's calls bounded.
fn sftp(path: &str, url: &SftpUrl, pin: Option<&[u8; 32]>, tries: u32, expected: Option<&str>) {
    let Some(pin) = pin else { fail(format_args!("sftp:// NEEDS --pin: THE SHA-256 OF THE SERVER'S HOST KEY")) };
    if mind::dev::cap_info(SLOT_SSH).0 != CAP_KIND_ENDPOINT { fail(format_args!("SFTP NEEDS AN SSH CLIENT, AND NONE WAS LENT")); }
    if mind::dev::cap_info(SLOT_NETWORK).0 != CAP_KIND_ENDPOINT { fail(format_args!("NO NETWORK GRANT")); }
    let mut output = open_output(path);
    let (address, already, started) = (resolve(url.host), output.at, now());
    let mut connections = 0;
    let total = loop {
        if connections == tries { fail(format_args!("GAVE UP AFTER {} CONNECTIONS AT {} BYTES", connections, output.at)); }
        connections += 1;
        let resuming = output.at > 0 || connections > 1;
        let attempt = wire::with_timeout(CALL_MS, || sftp_attempt(url, address, pin, &mut output, resuming));
        if output.failed { fail(format_args!("CANNOT WRITE {}", path)); }
        match attempt {
            Sftp::Done(total) => break total,
            Sftp::Retry => { mind::time::sleep(1000); }
            Sftp::Fatal("WRITE", _) => fail(format_args!("CANNOT WRITE {}", path)),
            Sftp::Fatal(step, error) => fail(format_args!("SFTP: {}: {:?}", step, error)),
        }
    };
    finish(path, &output, already == total && connections == 1, total, started, connections, expected);
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("download — downloads a file over HTTP/1.1, HTTPS or SFTP, resuming one already partly there and a connection cut midway.\nUsage: download FILE URL [--sha256 HEX] [--tries N] [--pin HEX]\n  URL: http[s]://HOST[:PORT]/PATH or sftp://USER@HOST[:PORT]/PATH; HOST is A.B.C.D or a name (looked up with a\n  `download dns` policy line).\n  --sha256: the file's expected SHA-256; --tries: connections before giving up (default 5).\n  --pin: for https, the SHA-256 of the server's public key (SubjectPublicKeyInfo), trusted by it alone; for sftp, which\n  needs it, the SHA-256 of the server's ssh-ed25519 host key blob. sftp logs in as USER with the device key.\nIt reaches only what netpolicy.txt grants download; https is verified against tlsroots.pem without --pin.");
    let mut words = mind::process::args_str().split_whitespace();
    const USAGE: &str = "USAGE: download FILE URL [--sha256 HEX] [--tries N] [--pin HEX]";
    let (Some(path), Some(url)) = (words.next(), words.next()) else { fail(format_args!("{}", USAGE)) };
    let (mut expected, mut tries, mut pin) = (None, 5u32, None);
    let hex64 = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
    while let Some(word) = words.next() {
        match (word, words.next()) {
            ("--sha256", Some(h)) if hex64(h) => expected = Some(h),
            ("--tries", Some(n)) if n.parse::<u32>().is_ok_and(|n| n > 0) => tries = n.parse().unwrap_or(5),
            ("--pin", Some(h)) if hex64(h) => pin = Some(core::array::from_fn::<u8, 32, _>(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0))),
            _ => fail(format_args!("{}", USAGE)),
        }
    }
    if url.starts_with("sftp://") {
        let Some(sftp_url) = SftpUrl::parse(url) else { fail(format_args!("NOT AN sftp://USER@HOST[:PORT]/PATH URL: {}", url)) };
        return sftp(path, &sftp_url, pin.as_ref(), tries, expected);
    }
    let Ok(mut url) = Url::parse(url) else { fail(format_args!("NOT AN http://, https:// OR sftp:// URL: {}", url)) };
    if pin.is_some() && !url.https { fail(format_args!("--pin IS FOR https:// AND sftp:// URLS")); }
    if url.https && mind::dev::cap_info(SLOT_TLS).0 != CAP_KIND_ENDPOINT { fail(format_args!("HTTPS NEEDS A TLS CLIENT, AND NONE WAS LENT")); }
    if mind::dev::cap_info(SLOT_NETWORK).0 != CAP_KIND_ENDPOINT { fail(format_args!("NO NETWORK GRANT")); }
    // It does not parse response heads itself: without the parser service it does not download (MC-11.11).
    if mind::dev::cap_info(SLOT_PARSE).0 != CAP_KIND_ENDPOINT { fail(format_args!("NO PARSER SERVICE")); }
    // A parser process of this download's own (109-NET-0010); the shared service where the loader starts none.
    let mut parser = match mind::parse::Session::own(Endpoint::LOADER) {
        Ok(own) => { OWN_PARSER.store(own.endpoint().0, Ordering::Relaxed); own }
        Err(why) => { mind::println!("DOWNLOAD: NO PARSER OF ITS OWN ({:?}): THE SHARED SERVICE PARSES", why); mind::parse::Session::shared(Endpoint(SLOT_PARSE)) }
    };
    let mut output = open_output(path);
    let address = resolve(url.host);
    let way = mind::proxy::way(STACK, &mut url, address); // to the server, or to the grant's proxy (104000-NET-0123)
    if url.proxied { mind::println!("DOWNLOAD: THROUGH THE PROXY"); }
    let started = now();
    let mut connections = 0;
    let got = loop {
        if connections == tries { fail(format_args!("GAVE UP AFTER {} CONNECTIONS AT {} BYTES", connections, output.at)); }
        connections += 1;
        let offset = output.at;
        let restarts = parser.restarts();
        // Every call of this attempt is bounded (CALL_MS), the closing of its connection too.
        let result = wire::with_timeout(CALL_MS, || {
            let mut link = match connect(&url, way, pin.as_ref()) {
                Connected::Link(link) => link,
                Connected::Retry => return None,
                // A server that is not the one trusted, or a TLS service that cannot serve: asking again changes nothing.
                Connected::Fatal(error) => fail(format_args!("TLS: {:?}", error)),
            };
            let resuming = offset > 0 || connections > 1;
            let mut transport = Traced { inner: &mut link, offset, on: resuming };
            let mut parsing = Traced { inner: &mut parser, offset, on: resuming };
            Some(http::get(&mut transport, &url, offset, &mut output, &mut parsing))
        });
        let Some(result) = result else { mind::time::sleep(1000); continue };
        // Its parser had ended meanwhile and another was started: the endpoint to end on the way out changed.
        if parser.restarts() != restarts {
            mind::println!("DOWNLOAD: ITS PARSER HAD ENDED, ANOTHER ONE PARSES");
            OWN_PARSER.store(if parser.pid().is_some() { parser.endpoint().0 } else { 0 }, Ordering::Relaxed);
        }
        if output.flush().is_err() || output.failed { fail(format_args!("CANNOT WRITE {}", path)); }
        match result {
            Ok(got) if got.start == 0 && offset > 0 && got.complete() => { mind::println!("DOWNLOAD: THE SERVER SENT THE WHOLE FILE AGAIN"); break got; }
            Ok(got) if got.complete() => break got,
            Ok(got) => mind::println!("DOWNLOAD: CONNECTION CUT AT {} OF {}, RESUMING", got.end, got.total),
            // Status, length, range: the server's answer will not change by asking again.
            Err(http::Error::Transport) => mind::println!("DOWNLOAD: NO ANSWER, TRYING AGAIN"),
            Err(error) => fail(format_args!("HTTP: {:?}", error)),
        }
    };
    finish(path, &output, got.end == got.start && got.start > 0, got.total, started, connections, expected);
}
