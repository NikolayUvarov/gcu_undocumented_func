#![no_std]
#![no_main]
// sshc (265-APP-0169): an SSH client, the shell's `ssh`, on libmind's VT100/xterm emulator in a wm window or on a screen of
// its own; with a command, that command's output on the console. The SSH service makes the connection over sshc's own
// flow and logs in with the device key, which keystore signs: sshc parses no SSH packet and holds no key. A server is
// known by data/ssh/known_hosts; a new one's fingerprint is shown and asked about, a changed one refused. The log holds
// the host, the user, the fingerprint and the session's end, never what is typed or shown.
extern crate alloc;

mod escape;
mod hosts;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use escape::{Act, Escape};
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK, SLOT_SSH};
use mind::idl::{socket, ssh};
use mind::input::Code;
use mind::ipc::Endpoint;
use mind::tui::{Terminal, DARK};
use mind::vt::Vt;

mind::request!(REQUEST_NETWORK | REQUEST_SSH | REQUEST_FILES);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const SSH: Endpoint = Endpoint(SLOT_SSH);
const CONNECT_MS: u32 = 15_000;
const POLL_MS: u32 = 20; // receive's wait while nothing is typed
const SEND_MAX: usize = 4096; // ssh.wit's `send`
const ANSWER_MS: usize = 90_000; // the broker refuses an unanswered question at 60 s
const STATUS_UNKNOWN: u32 = 255; // no exit status from the server, or sshc's own failure, as OpenSSH's client

const ABOUT: &str = "ssh (the program sshc) — a terminal on another machine over SSH, logged in with the device key (265-APP-0169).
Usage: ssh [-p PORT] [-t] [--dump FILE] USER@HOST [COMMAND]   (PORT 22 by default)
       ssh --key   (the shell: the device's public key as a line for the server's authorized_keys)
HOST is an IPv4 address or a name. Without COMMAND: the user's shell in a terminal (xterm), its size following the
window. With COMMAND: its output on the console and its exit status as ssh's; -t gives it a terminal too.
Escapes at the start of a line: ~. closes, ~? lists them, ~~ sends one ~. Shift+PgUp/PgDn: the scrollback.
The server is known by data/ssh/known_hosts (OpenSSH's ssh-ed25519 lines, and the fingerprints ssh writes): a new one's
SHA256 fingerprint is asked about (O once, A always, N no), and a changed one refused, both fingerprints shown;
edit the file to change it. --dump FILE writes the screen's text to FILE when the session ends.
It reaches what the network policy gives `sshc` (`sshc 192.168.1.10 tcp 22`; a name also needs `sshc dns`); for
another host it asks you at the shell (N, O, S or A).";

struct Args { port: u16, tty: bool, dump: Option<String>, user: String, host: String, command: String }

/// The arguments: options before USER@HOST, and the rest of the line as it was typed, as the remote shell reads it.
fn parse(text: &str) -> Result<Args, String> {
    let (mut port, mut tty, mut dump) = (22u16, false, None);
    let mut rest = text.trim_start();
    loop {
        let (word, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let after = after.trim_start();
        match word {
            "" => return Err(String::from("USAGE: SSH [-P PORT] [-T] [--DUMP FILE] USER@HOST [COMMAND]")),
            "-t" => { tty = true; rest = after; }
            "-p" | "--dump" => {
                let (value, after) = after.split_once(char::is_whitespace).unwrap_or((after, ""));
                if value.is_empty() { return Err(format!("{} NEEDS A VALUE", word.to_ascii_uppercase())); }
                if word == "-p" { port = value.parse::<u16>().ok().filter(|&p| p != 0).ok_or_else(|| format!("{}: NOT A PORT", value))?; }
                else { dump = Some(String::from(value)); }
                rest = after.trim_start();
            }
            _ if word.starts_with('-') => return Err(format!("UNKNOWN OPTION {}", word)),
            _ => {
                let Some((user, host)) = word.split_once('@').filter(|(u, h)| !u.is_empty() && !h.is_empty()) else {
                    return Err(format!("{}: EXPECTED USER@HOST", word));
                };
                if user.len() > 64 { return Err(String::from("THE USER'S NAME IS LONGER THAN 64 BYTES")); }
                let command = unquoted(after.trim_end());
                if command.len() > 1024 { return Err(String::from("THE COMMAND IS LONGER THAN 1024 BYTES")); }
                return Ok(Args { port, tty, dump, user: String::from(user), host: String::from(host), command: String::from(command) });
            }
        }
    }
}

/// A command quoted whole (`'echo ok'`) without its quotes; any other as it is, for the remote shell to read.
fn unquoted(text: &str) -> &str {
    for q in ['\'', '"'] {
        if let Some(inner) = text.strip_prefix(q).and_then(|t| t.strip_suffix(q)) { if !inner.contains(q) { return inner; } }
    }
    text
}

fn now() -> usize { mind::time::uptime_ms() }

fn ipv4(text: &str) -> Option<u32> {
    let mut address = [0u8; 4];
    let mut parts = text.split('.');
    for byte in address.iter_mut() { *byte = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

/// The screen: the emulator over all but its last line, and that status line.
struct Screen { term: Terminal, vt: Vt, title: String, shown_title: String, back: usize, note: Vec<String> }

impl Screen {
    fn size(term: &Terminal) -> (usize, usize) { (term.cols().max(1), term.rows().saturating_sub(1).max(1)) }

    fn draw(&mut self, pending: bool) {
        let theme = DARK;
        let mut grid = self.term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        self.vt.draw(&mut grid, self.back);
        let first = rows.saturating_sub(1 + self.note.len());
        for (i, line) in self.note.iter().enumerate() { grid.text_padded(0, first + i, line, cols, theme.dialog); }
        let status = rows.saturating_sub(1);
        let mut left = format!(" {}", self.title);
        if !self.vt.title().is_empty() { left = format!("{} — {}", left, self.vt.title()); }
        if self.back > 0 { left = format!("{}  [{} LINES BACK]", left, self.back); }
        let right = if pending { "~ waits: . closes, ? lists " } else { "~? escapes " };
        grid.text_padded(0, status, &left, cols, theme.status);
        grid.text(cols.saturating_sub(right.chars().count()), status, right, theme.status);
        drop(grid);
        if self.vt.title() != self.shown_title {
            self.shown_title = String::from(self.vt.title());
            self.term.set_title(&format!("{} — {}", self.title, self.shown_title));
        }
        let cursor = if self.back == 0 && self.note.is_empty() { self.vt.cursor() } else { None };
        self.term.set_cursor(cursor);
        self.term.present();
    }

    /// A line on the emulator's screen from sshc itself (not the server's).
    fn say(&mut self, text: &str) { self.vt.feed(format!("\r\n\x1b[7m{}\x1b[m\r\n", text).as_bytes()); }

    /// The window's size changed: the emulator follows, and the new size is returned.
    fn refit(&mut self) -> Option<(usize, usize)> {
        let _ = self.term.grid(); // takes the window's new size
        let (cols, rows) = Self::size(&self.term);
        if (cols, rows) == (self.vt.cols(), self.vt.rows()) { return None; }
        self.vt.resize(cols, rows);
        self.term.invalidate();
        Some((self.vt.cols(), self.vt.rows()))
    }
}

/// Where sshc talks to the user: its screen, or the console for a command.
struct Ui { screen: Option<Screen> }

impl Ui {
    fn say(&mut self, text: &str) {
        match self.screen.as_mut() { Some(screen) => { screen.say(text); screen.draw(false); } None => mind::println!("{}", text) }
    }

    /// One of `keys` typed (in small letters); None when no key came in `ANSWER_MS`.
    fn choose(&mut self, keys: &str) -> Option<char> {
        let until = now() + ANSWER_MS;
        while now() < until {
            if let Some(c) = mind::input::wait_key(500).and_then(|k| k.char()).map(|c| c.to_ascii_lowercase()) {
                if keys.contains(c) { return Some(c); }
            }
            if let Some(screen) = self.screen.as_mut() { if screen.refit().is_some() { screen.draw(false); } }
        }
        None
    }
}

/// The host's address: as written, or the stack's DNS answer; Err(None) when the grant does not allow it.
fn resolve(host: &str) -> Result<u32, Option<String>> {
    if let Some(address) = ipv4(host) { return Ok(address); }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(address)) => Ok(address),
        Ok(Err(socket::Error::Denied)) => Err(None),
        Ok(Err(error)) => Err(Some(format!("{}: NOT RESOLVED ({:?})", host, error))),
        Err(_) => Err(Some(String::from("NO NETWORK GRANT (START SSH FROM THE SHELL)"))),
    }
}

/// Asks the user, through the shell, to let the grant reach the host; the address the answer's rule names.
fn ask_grant(ui: &mut Ui, host: &str, port: u16) -> Result<u32, String> {
    let id = match socket::ask(STACK, host, port, "the host on its command line") {
        Ok(Ok(id)) => id,
        Ok(Err(error)) => return Err(format!("NOT IN ITS GRANT, AND NOT ASKED ({:?})", error)),
        Err(_) => return Err(String::from("NO NETWORK GRANT")),
    };
    mind::println!("[SSHC] {}:{} NOT IN ITS GRANT: THE USER IS ASKED", host, port);
    ui.say(&format!("{}:{} is not in sshc's grant. The shell asks you: N no, O once, S this session, A always.", host, port));
    let asked = now();
    loop {
        match socket::asked(STACK, id) {
            Ok(Ok(ruling)) => match ruling.state {
                socket::QuestionState::Allowed => return Ok(ruling.address),
                socket::QuestionState::Refused => return Err(String::from("REFUSED BY THE USER")),
                socket::QuestionState::Pending if now() - asked >= ANSWER_MS => return Err(String::from("NO ANSWER TO ITS QUESTION")),
                socket::QuestionState::Pending => { mind::time::sleep(250); }
            },
            _ => return Err(String::from("ITS QUESTION WAS LOST")),
        }
    }
}

/// Why the SSH service failed a request, in the user's words.
fn words(error: ssh::Error) -> &'static str {
    match error {
        ssh::Error::NoNetwork => "NO NETWORK: THE HOST IS NOT REACHED",
        ssh::Error::Refused => "REFUSED BY THE SERVER: THE CONNECTION, OR THE LOGIN (IS THE DEVICE KEY IN ITS authorized_keys? ssh --key PRINTS IT)",
        ssh::Error::Timeout => "NO ANSWER FROM THE SERVER",
        ssh::Error::Closed => "CLOSED BY THE SERVER",
        ssh::Error::Limit => "THE SSH SERVICE HOLDS AS MANY SESSIONS AS IT TAKES",
        ssh::Error::Denied => "DENIED BY THE NETWORK POLICY",
        ssh::Error::HostKey => "NOT THE HOST KEY THIS MACHINE KNOWS",
        ssh::Error::NoKey => "NO SIGNATURE FROM THE KEY SERVICE (NO DEVICE KEY, OR ITS LOGINS USED)",
        ssh::Error::Protocol => "THE SERVER BROKE THE PROTOCOL",
        ssh::Error::NoEntropy => "NO RANDOM SOURCE: THE SSH SERVICE CONNECTS NOWHERE",
        ssh::Error::Invalid => "THE SSH SERVICE CALLED THE REQUEST INVALID",
        ssh::Error::NotFound | ssh::Error::Permission => "THE SSH SERVICE HOLDS NO SUCH SESSION FOR SSHC",
        ssh::Error::Failed => "THE SSH SERVICE FAILED",
    }
}

/// A call to the service, its transport failure as a service error.
fn call<T>(result: mind::sys::Result<Result<T, ssh::Error>>) -> Result<T, ssh::Error> { result.unwrap_or(Err(ssh::Error::Failed)) }

struct Link { session: u32, address: u32, peer: String }

impl Link {
    /// `ask` through the service; a host the grant does not name is asked of the user once, then `ask` again.
    fn granted<T>(&mut self, ui: &mut Ui, args: &Args, mut ask: impl FnMut(u32) -> Result<T, ssh::Error>) -> Result<T, String> {
        match ask(self.address) {
            Err(ssh::Error::Denied) => {
                self.address = ask_grant(ui, &args.host, args.port)?;
                ask(self.address).map_err(|e| String::from(words(e)))
            }
            other => other.map_err(|e| String::from(words(e))),
        }
    }

    /// The server's host key as the service saw it: its pin.
    fn host_key(&mut self, ui: &mut Ui, args: &Args) -> Result<[u8; 32], String> {
        let session = self.session;
        self.granted(ui, args, |address| {
            let mut pin = [0u8; 32];
            match call(ssh::host_key(SSH, session, address, args.port, CONNECT_MS, &mut pin)) {
                Ok(32) => Ok(pin),
                Ok(_) => Err(ssh::Error::Protocol),
                Err(error) => Err(error),
            }
        })
    }
}

/// The pin to log in with: a listed one the server holds, or a new one the user trusts. Err: why not, logged.
fn known(ui: &mut Ui, link: &mut Link, args: &Args, size: (u16, u16)) -> Result<[u8; 32], String> {
    let text = mind::fs::File::open(hosts::PATH).ok().and_then(|mut f| {
        let mut bytes = alloc::vec![0u8; f.size().min(256 * 1024)];
        f.read(&mut bytes).ok().map(|n| { bytes.truncate(n); bytes })
    }).unwrap_or_default();
    let listed = hosts::lookup(core::str::from_utf8(&text).unwrap_or(""), &args.host, args.port, mind::sha256::digest);
    for pin in &listed {
        // A terminal pinned to it: the key exchange alone tells whether the server holds it.
        match open(ui, link, args, pin, size) {
            Ok(()) => { mind::println!("[SSHC] {} HOST KEY {} KNOWN", link.peer, hosts::fingerprint(pin)); return Ok(*pin); }
            Err(Some(ssh::Error::HostKey)) => continue,
            Err(Some(error)) => return Err(String::from(words(error))),
            Err(None) => return Err(String::from("REFUSED BY THE USER")),
        }
    }
    let server = link.host_key(ui, args)?;
    let seen = hosts::fingerprint(&server);
    if !listed.is_empty() {
        let listed: Vec<String> = listed.iter().map(hosts::fingerprint).collect();
        mind::println!("[SSHC] {} HOST KEY CHANGED: LISTED {}, THE SERVER'S {}: REFUSED", link.peer, listed.join(" "), seen);
        ui.say(&format!("THE HOST KEY OF {} HAS CHANGED, OR ANOTHER MACHINE ANSWERS IN ITS PLACE.", hosts::name(&args.host, args.port)));
        ui.say(&format!("Listed in {}: {}", hosts::PATH, listed.join(", ")));
        ui.say(&format!("The server's now: {}", seen));
        ui.say(&format!("Nothing was signed for it. If the change is expected, edit its line in {}.", hosts::PATH));
        return Err(String::from("HOST KEY CHANGED: REFUSED"));
    }
    ui.say(&format!("{} is not known. Its host key's fingerprint is", hosts::name(&args.host, args.port)));
    ui.say(&format!("  ED25519 {}", seen));
    ui.say(&format!("Trust it? O once, A always (written in {}), N no", hosts::PATH));
    let trusted = match ui.choose("oan") {
        Some('a') => match remember(&args.host, args.port, &server) {
            Ok(()) => { ui.say(&format!("Written in {}.", hosts::PATH)); "WRITTEN IN data/ssh/known_hosts" }
            Err(why) => { ui.say(&format!("Not written in {} ({}): trusted once.", hosts::PATH, why)); "TRUSTED ONCE (NOT WRITTEN)" }
        },
        Some('o') => "TRUSTED ONCE",
        _ => {
            mind::println!("[SSHC] {} HOST KEY {} NEW: REFUSED BY THE USER", link.peer, seen);
            return Err(String::from("ITS HOST KEY NOT TRUSTED"));
        }
    };
    mind::println!("[SSHC] {} HOST KEY {} NEW: {}", link.peer, seen, trusted);
    match open(ui, link, args, &server, size) {
        Ok(()) => Ok(server),
        Err(Some(error)) => Err(String::from(words(error))),
        Err(None) => Err(String::from("REFUSED BY THE USER")),
    }
}

/// The terminal (or the command's channel) pinned to `pin`; Err(None) when the user refused the grant's question.
fn open(ui: &mut Ui, link: &mut Link, args: &Args, pin: &[u8; 32], (cols, rows): (u16, u16)) -> Result<(), Option<ssh::Error>> {
    let (term, session) = (if ui.screen.is_some() { "xterm" } else { "" }, link.session);
    let ask = |address: u32| call(ssh::terminal(SSH, session, address, args.port, &args.user, pin, term, cols, rows, &args.command, CONNECT_MS));
    match ask(link.address) {
        Err(ssh::Error::Denied) => match ask_grant(ui, &args.host, args.port) {
            Ok(address) => { link.address = address; ask(address).map_err(Some) }
            Err(why) => { ui.say(&why); Err(None) }
        },
        other => other.map_err(Some),
    }
}

/// The line for `host`:`port` added to data/ssh/known_hosts (made with its directory where missing).
fn remember(host: &str, port: u16, pin: &[u8; 32]) -> Result<(), String> {
    let _ = mind::fs::mkdir(hosts::DIR);
    let mut file = mind::fs::File::open_mode(hosts::PATH, mind::fs::MODE_WRITE | mind::fs::MODE_CREATE).map_err(|e| format!("{:?}", e))?;
    let size = file.size();
    let mut line = hosts::line(host, port, pin);
    // A file whose last line has no end yet gets one first.
    if size > 0 {
        let mut last = [0u8; 1];
        if file.read_at(size - 1, &mut last).ok() == Some(1) && last[0] != b'\n' { line.insert(0, '\n'); }
    }
    file.write_at(size, line.as_bytes()).map_err(|e| format!("{:?}", e))?;
    file.flush().map_err(|e| format!("{:?}", e))
}

/// How a session ended: in its own words, and sshc's exit status.
struct End { why: String, status: u32 }

/// The terminal's traffic: what waits to be sent, the bytes each way, and the remote program's status.
struct Session { session: u32, out: Vec<u8>, sent: u64, received: u64, status: Option<u32> }

impl Session {
    /// As much of what waits as the service takes now.
    fn flush(&mut self) -> Result<(), End> {
        while !self.out.is_empty() {
            let end = self.out.len().min(SEND_MAX);
            match call(ssh::send(SSH, self.session, &self.out[..end])) {
                Ok(0) => return Ok(()), // the server's window is shut: the rest after a receive
                Ok(n) => { let n = (n as usize).min(end); self.out.drain(..n); self.sent += n as u64; }
                Err(error) => return Err(self.lost(error)),
            }
        }
        Ok(())
    }

    /// What came, given to `take`; Ok(None) while the channel is open, Ok(Some(end)) once the server closed it.
    fn receive(&mut self, wait: u32, mut take: impl FnMut(&[u8])) -> Result<Option<End>, End> {
        let output = call(ssh::receive(SSH, self.session, wait)).map_err(|e| self.lost(e))?;
        let data = output.data.as_slice();
        if !data.is_empty() { self.received += data.len() as u64; take(data); }
        if output.ended { self.status = Some(output.exit_status); }
        if !output.closed { return Ok(None); }
        Ok(Some(match self.status {
            Some(status) => End { why: format!("ENDED, EXIT STATUS {}", status), status },
            None => End { why: String::from("CLOSED BY THE SERVER, NO EXIT STATUS"), status: STATUS_UNKNOWN },
        }))
    }

    fn lost(&self, error: ssh::Error) -> End {
        match (error, self.status) {
            (ssh::Error::Closed, Some(status)) => End { why: format!("ENDED, EXIT STATUS {}", status), status },
            (ssh::Error::Closed, None) => End { why: String::from("CLOSED BY THE SERVER, NO EXIT STATUS"), status: STATUS_UNKNOWN },
            _ => End { why: format!("THE CONNECTION WAS LOST: {}", words(error)), status: STATUS_UNKNOWN },
        }
    }
}

fn dump(path: &str, vt: &Vt) {
    let mut text = String::new();
    for y in 0..vt.rows() { text.push_str(vt.text(y).trim_end()); text.push('\n'); }
    match mind::fs::File::create(path).and_then(|mut f| f.write(text.as_bytes())) {
        Ok(_) => mind::println!("[SSHC] SCREEN WRITTEN TO {}", path),
        Err(error) => mind::println!("[SSHC] SCREEN NOT WRITTEN TO {}: {:?}", path, error),
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!(ABOUT);
    let text = mind::process::args_str();
    if text.trim() == "--key" {
        mind::println!("SSH: THE DEVICE'S PUBLIC KEY IS PRINTED BY THE SHELL'S `ssh --key`, WHICH HOLDS KEYSTORE'S CLIENT");
        mind::process::exit_with(2)
    }
    let args = match parse(text) {
        Ok(args) => args,
        Err(why) => { mind::println!("SSH: {}\n{}", why, ABOUT); mind::process::exit_with(2) }
    };
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    if mind::dev::cap_info(SLOT_SSH).0 != CAP_KIND_ENDPOINT || mind::dev::cap_info(SLOT_NETWORK).0 != CAP_KIND_ENDPOINT {
        mind::println!("SSH: NO SSH CLIENT OR NETWORK GRANT WAS LENT: START IT FROM THE SHELL (ssh USER@HOST), WITH A LINE FOR sshc IN THE NETWORK POLICY");
        mind::process::exit_with(STATUS_UNKNOWN)
    }
    let peer = format!("{}@{}:{}", args.user, args.host, args.port);
    let terminal = args.command.is_empty() || args.tty;
    let title = format!("ssh {}@{}{}", args.user, args.host, if args.port == 22 { String::new() } else { format!(":{}", args.port) });
    let mut ui = Ui { screen: None };
    if terminal {
        let Some(term) = Terminal::open(info, &title) else { mind::println!("SSH: NO SCREEN"); mind::process::exit_with(STATUS_UNKNOWN) };
        let (cols, rows) = Screen::size(&term);
        ui.screen = Some(Screen { term, vt: Vt::new(cols, rows), title, shown_title: String::new(), back: 0, note: Vec::new() });
    }
    ui.say(&format!("Connecting to {}…", peer));
    // With no pty the size is unused, but the service refuses a zero one: 80 × 24 then.
    let size = ui.screen.as_ref().map(|s| (s.vt.cols().min(u16::MAX as usize) as u16, s.vt.rows().min(u16::MAX as usize) as u16)).unwrap_or((80, 24));
    // In the proxy-only mode the grant reaches the proxy alone, and the SSH service does not go through one (104000-APP-0183).
    if ipv4(&args.host).is_none_or(|address| address >> 24 != 127) {
        if let Some(proxy) = socket::grant_proxy(STACK).ok().and_then(Result::ok).filter(|proxy| proxy.port != 0) {
            failed(&mut ui, &args, &peer, &format!("THE LINE proxy-only OF netpolicy.txt LEAVES sshc THE PROXY ON PORT {} ALONE, AND SSH DOES NOT GO THROUGH IT", proxy.port));
        }
    }
    let address = match resolve(&args.host) {
        Ok(address) => address,
        Err(Some(why)) => failed(&mut ui, &args, &peer, &why),
        Err(None) => match ask_grant(&mut ui, &args.host, args.port) { Ok(address) => address, Err(why) => failed(&mut ui, &args, &peer, &why) },
    };
    let session = match call(ssh::attach(SSH, SLOT_NETWORK)) { Ok(session) => session, Err(error) => failed(&mut ui, &args, &peer, words(error)) };
    let mut link = Link { session, address, peer: peer.clone() };
    if let Err(why) = known(&mut ui, &mut link, &args, size) {
        let _ = ssh::close(SSH, session);
        failed(&mut ui, &args, &peer, &why);
    }
    let mut traffic = Session { session, out: Vec::new(), sent: 0, received: 0, status: None };
    let end = match ui.screen.as_mut() {
        Some(screen) => {
            mind::println!("[SSHC] {} CONNECTED {}x{}", peer, screen.vt.cols(), screen.vt.rows());
            screen.say(&format!("Connected to {}. ~? lists the escapes.", peer));
            run(screen, &mut traffic, &peer)
        }
        None => { mind::println!("[SSHC] {} CONNECTED, A COMMAND", peer); command(&mut traffic) }
    };
    let _ = ssh::close(SSH, session);
    mind::println!("[SSHC] {} {}, {} BYTES IN, {} OUT", peer, end.why, traffic.received, traffic.sent);
    if ui.screen.is_none() || end.why.starts_with("CLOSED BY THE USER") {
        if let (Some(path), Some(screen)) = (&args.dump, ui.screen.as_ref()) { dump(path, &screen.vt); }
        mind::process::exit_with(end.status)
    }
    finish(&mut ui, &args, &format!("{}: {}", peer, end.why), end.status);
}

/// No session: why, logged and told.
fn failed(ui: &mut Ui, args: &Args, peer: &str, why: &str) -> ! {
    mind::println!("[SSHC] {} NOT CONNECTED: {}", peer, why);
    finish(ui, args, &format!("{}: {}", peer, why), STATUS_UNKNOWN)
}

/// The session's end told below the last screen, which stays until a key; on the console, told and gone.
fn finish(ui: &mut Ui, args: &Args, why: &str, status: u32) -> ! {
    let Some(screen) = ui.screen.as_mut() else { mind::println!("SSH: {}", why); mind::process::exit_with(status) };
    if let Some(path) = &args.dump { dump(path, &screen.vt); }
    screen.back = 0;
    screen.note.clear();
    // The plain character set and colours first: the server may have left line drawing on.
    screen.vt.feed(format!("\x1b(B\x1b[m\r\n\x1b[7m {} \x1b[m\r\n\x1b[7m Any key closes the window. \x1b[m", why).as_bytes());
    screen.draw(false);
    loop {
        if mind::input::wait_key(1000).is_some() { break; }
        if screen.refit().is_some() { screen.draw(false); }
    }
    mind::process::exit_with(status)
}

/// A command without a terminal: its output on the console as it comes, Ctrl+C sent to it as SIGINT.
fn command(traffic: &mut Session) -> End {
    loop {
        match traffic.receive(500, mind::process::log) {
            Ok(None) => {}
            Ok(Some(end)) | Err(end) => return end,
        }
        while let Some(key) = mind::input::read_key() {
            if key.ctrl() && key.letter() == Some('c') { let _ = ssh::signal(SSH, traffic.session, "INT"); }
        }
    }
}

fn run(screen: &mut Screen, traffic: &mut Session, peer: &str) -> End {
    let mut escape = Escape::new();
    let mut resize: Option<(usize, usize)> = None;
    let mut dirty = true;
    loop {
        if let Err(end) = traffic.flush() { return end; }
        let wait = if traffic.out.is_empty() && resize.is_none() { POLL_MS } else { 0 };
        let mut came = false;
        let closed = traffic.receive(wait, |data| { screen.vt.feed(data); came = true; });
        traffic.out.extend_from_slice(&screen.vt.take_replies());
        if came { dirty = true; screen.back = 0; }
        match closed {
            Ok(None) => {}
            Ok(Some(end)) | Err(end) => { screen.draw(false); return end; }
        }
        while let Some(key) = mind::input::read_key() {
            dirty = true;
            if key.shift() && matches!(key.code(), Code::PageUp | Code::PageDown) {
                let page = screen.vt.rows().saturating_sub(1).max(1);
                screen.back = if key.code() == Code::PageUp { (screen.back + page).min(screen.vt.history_len()) } else { screen.back.saturating_sub(page) };
                continue;
            }
            screen.back = 0;
            screen.note.clear();
            match escape.key(screen.vt.key(key).as_slice()) {
                Act::Send(bytes) => traffic.out.extend_from_slice(&bytes),
                Act::Help => screen.note = escape::HELP.iter().map(|s| String::from(*s)).collect(),
                Act::Close => return End { why: String::from("CLOSED BY THE USER (~.)"), status: STATUS_UNKNOWN },
            }
        }
        if let Some(size) = screen.refit() { resize = Some(size); dirty = true; }
        if let Some((cols, rows)) = resize {
            match call(ssh::resize(SSH, traffic.session, cols.min(u16::MAX as usize) as u16, rows.min(u16::MAX as usize) as u16)) {
                Ok(()) => { mind::println!("[SSHC] {} SIZE {}x{}", peer, cols, rows); resize = None; }
                Err(ssh::Error::Timeout) => {} // 64 KiB wait for new keys: again after a receive
                Err(error) => return traffic.lost(error),
            }
        }
        if dirty { screen.draw(escape.waiting()); dirty = false; }
    }
}
