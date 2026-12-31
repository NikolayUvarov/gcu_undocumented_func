#![no_std]
#![no_main]
// telnet (265-APP-0168): a Telnet client (RFC 854) on libmind's VT100/xterm emulator, in a wm window or on a screen of
// its own; `--raw` sends and shows bytes with no negotiation, to check a port. It reaches what its flow grant names (a
// line of the network policy for `telnet`), and a host the grant does not name is asked of the user at run time
// (socket.wit 2.8). Nothing is encrypted: the status line says PLAIN TEXT, and the log never holds what is typed or shown.
extern crate alloc;

#[allow(dead_code)] // the host tests read the states and the commands the program does not
mod proto;
#[path = "../../tls/src/tunnel.rs"]
mod tunnel;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK};
use mind::idl::socket;
use mind::input::{Code, Key};
use mind::ipc::Endpoint;
use mind::tui::{Style, Terminal, DARK};
use mind::vt::Vt;
use proto::{Command, Telnet};

mind::request!(REQUEST_NETWORK | REQUEST_FILES);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const READ_MAX: usize = 64 * 1024; // read before the screen is drawn again
const CHUNK: usize = 4096;
const POLL_MS: usize = 10;
const CONNECT_MS: u32 = 10_000;
const ANSWER_MS: usize = 90_000; // the broker refuses an unanswered question at 60 s
const PLAIN: Style = Style::new(0x000000, 0xFFD060);

const ABOUT: &str = "telnet — a Telnet client on a VT100/xterm screen, or a TCP port's bytes as they are (265-APP-0168).
Usage: telnet [--dump FILE] HOST [PORT]   (PORT 23 by default)
       telnet --raw [--dump FILE] HOST PORT
HOST is an IPv4 address or a name. Options taken: ECHO from the server, SGA and BINARY both ways, NAWS and
TERMINAL-TYPE (XTERM, VT100); any other is refused. A line is typed and sent whole unless the server echoes.
Ctrl+]: the local prompt: close, send brk|ip|ao|ayt|ec, status, resume, help. Shift+PgUp/PgDn: the scrollback.
--dump FILE writes the screen's text to FILE (the user's files) when the session ends.
Nothing is encrypted (PLAIN TEXT): a password typed crosses the network as it is. It reaches what the network policy
gives `telnet` (`telnet 192.168.1.1 tcp 23`; a name also needs `telnet dns`); for another host it asks you
at the shell (N, O, S or A). In the proxy-only mode it goes through the proxy, which must allow the host.";

struct Args { raw: bool, dump: Option<String>, host: String, port: u16 }

fn parse(text: &str) -> Result<Args, String> {
    let (mut raw, mut dump, mut rest) = (false, None, Vec::new());
    let mut words = text.split_whitespace();
    while let Some(word) = words.next() {
        match word {
            "--raw" => raw = true,
            "--dump" => dump = Some(String::from(words.next().ok_or("--dump NEEDS A FILE")?)),
            _ if word.starts_with('-') => return Err(format!("UNKNOWN OPTION {}", word)),
            _ => rest.push(word),
        }
    }
    let port = match (rest.get(1), raw) {
        (Some(port), _) => port.parse::<u16>().ok().filter(|&p| p != 0).ok_or_else(|| format!("{}: NOT A PORT", port))?,
        (None, true) => return Err(String::from("--raw NEEDS A PORT")),
        (None, false) => 23,
    };
    match rest.len() {
        1 | 2 => Ok(Args { raw, dump, host: String::from(rest[0]), port }),
        _ => Err(String::from("USAGE: TELNET [--RAW] [--DUMP FILE] HOST [PORT]")),
    }
}

fn now() -> usize { mind::time::uptime_ms() }

fn ipv4(text: &str) -> Option<u32> {
    let mut address = [0u8; 4];
    let mut parts = text.split('.');
    for byte in address.iter_mut() { *byte = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

/// Why no connection was made: the grant does not name the host (the user may allow it), or anything else.
enum Refused { Grant, Fail(String) }

/// The screen, the emulator over all but its last line, and that status line.
struct Screen { term: Terminal, vt: Vt, title: String, shown_title: String, back: usize, note: Vec<String>, prompt: Option<String> }

impl Screen {
    fn size(term: &Terminal) -> (usize, usize) { (term.cols().max(1), term.rows().saturating_sub(1).max(1)) }

    fn draw(&mut self) {
        let theme = DARK;
        let mut grid = self.term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        self.vt.draw(&mut grid, self.back);
        // What the local prompt says, above the status line.
        let first = rows.saturating_sub(1 + self.note.len());
        for (i, line) in self.note.iter().enumerate() { grid.text_padded(0, first + i, line, cols, theme.dialog); }
        let status = rows.saturating_sub(1);
        let plain = " PLAIN TEXT ";
        match &self.prompt {
            Some(line) => { grid.text_padded(0, status, &format!("telnet> {}", line), cols, theme.input); }
            None => {
                let mut left = format!(" {}", self.title);
                if !self.vt.title().is_empty() { left = format!("{} — {}", left, self.vt.title()); }
                if self.back > 0 { left = format!("{}  [{} LINES BACK]", left, self.back); }
                let right = "Ctrl+] commands ";
                grid.text_padded(0, status, &left, cols, theme.status);
                let at = cols.saturating_sub(plain.chars().count() + right.chars().count());
                grid.text(at, status, plain, PLAIN);
                grid.text(at + plain.chars().count(), status, right, theme.status);
            }
        }
        drop(grid);
        // The window's title: telnet's, and the remote program's (OSC 0 or 2).
        if self.vt.title() != self.shown_title {
            self.shown_title = String::from(self.vt.title());
            self.term.set_title(&format!("{} — {}", self.title, self.shown_title));
        }
        let cursor = match &self.prompt {
            Some(line) => Some((("telnet> ".len() + line.chars().count()).min(cols.saturating_sub(1)), status)),
            None if self.back == 0 && self.note.is_empty() => self.vt.cursor(),
            None => None,
        };
        self.term.set_cursor(cursor);
        self.term.present();
    }

    /// A line on the emulator's screen from telnet itself (not the server's).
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

/// The host's address: as written, or the stack's DNS answer (the grant must allow DNS).
fn resolve(host: &str) -> Result<u32, Refused> {
    if let Some(address) = ipv4(host) { return Ok(address); }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(address)) => Ok(address),
        Ok(Err(socket::Error::Denied)) => Err(Refused::Grant),
        Ok(Err(error)) => Err(Refused::Fail(format!("{}: NOT RESOLVED ({:?})", host, error))),
        Err(_) => Err(Refused::Fail(String::from("NO NETWORK GRANT (START TELNET FROM THE SHELL)"))),
    }
}

fn connect_to(address: u32, port: u16) -> Result<u32, Refused> {
    match socket::tcp_connect(STACK, address, port, CONNECT_MS) {
        Ok(Ok(socket)) => Ok(socket),
        Ok(Err(socket::Error::Denied)) => Err(Refused::Grant),
        Ok(Err(socket::Error::Timeout)) => Err(Refused::Fail(String::from("NO ANSWER"))),
        Ok(Err(socket::Error::Refused)) => Err(Refused::Fail(String::from("CONNECTION REFUSED"))),
        Ok(Err(error)) => Err(Refused::Fail(format!("{:?}", error))),
        Err(_) => Err(Refused::Fail(String::from("NO NETWORK GRANT (START TELNET FROM THE SHELL)"))),
    }
}

/// Asks the user, through the shell, to let the grant reach the host; the address the answer's rule names.
fn ask(screen: &mut Screen, host: &str, port: u16) -> Result<u32, String> {
    let id = match socket::ask(STACK, host, port, "the host on its command line") {
        Ok(Ok(id)) => id,
        Ok(Err(error)) => return Err(format!("NOT IN ITS GRANT, AND NOT ASKED ({:?})", error)),
        Err(_) => return Err(String::from("NO NETWORK GRANT")),
    };
    mind::println!("[TELNET] {}:{} NOT IN ITS GRANT: THE USER IS ASKED", host, port);
    screen.say(&format!("{}:{} is not in telnet's grant. The shell asks you: N no, O once, S this session, A always.", host, port));
    screen.draw();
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

/// In the proxy-only mode the grant reaches its proxy alone (104000-APP-0183): a tunnel through it to the host, and what
/// the server sent by the time it was open. The proxy looks the name up.
fn through(proxy: socket::Proxy, host: &str, port: u16) -> Result<(u32, Vec<u8>), String> {
    if !host.bytes().all(|b| b.is_ascii_graphic()) { return Err(String::from("NOT A HOST'S NAME")); }
    let socket = connect_to(proxy.address, proxy.port).map_err(|refused| match refused { Refused::Fail(why) => format!("THE PROXY: {}", why), Refused::Grant => String::from("THE PROXY: DENIED BY THE POLICY") })?;
    mind::println!("[TELNET] {}:{} ASKED OF THE PROXY", host, port);
    opened(socket, host, port).map(|first| (socket, first)).inspect_err(|_| { let _ = socket::close(STACK, socket); })
}

fn opened(socket: u32, host: &str, port: u16) -> Result<Vec<u8>, String> {
    let request = tunnel::request(host, port);
    let (mut sent, mut answer, mut buffer, until) = (0, tunnel::Tunnel::default(), [0u8; CHUNK], now() + CONNECT_MS as usize);
    loop {
        if sent < request.len() {
            match socket::tcp_send(STACK, socket, &request.as_bytes()[sent..]) {
                Ok(Ok(n)) => sent += n as usize,
                Ok(Err(socket::Error::Again)) => {}
                _ => return Err(String::from("THE PROXY ENDED THE CONNECTION")),
            }
        }
        match socket::tcp_receive(STACK, socket, CHUNK as u32, &mut buffer) {
            Ok(Ok(0)) | Ok(Err(socket::Error::Again)) => {}
            Ok(Ok(n)) => match answer.take(&buffer[..n]) {
                tunnel::Answer::More => continue,
                tunnel::Answer::Open(first) => return Ok(first),
                tunnel::Answer::Refused(line) => return Err(format!("THE PROXY REFUSED IT: {}", line)),
                tunnel::Answer::Bad(why) => return Err(format!("THE PROXY'S ANSWER: {}", why)),
            },
            _ => return Err(String::from("THE PROXY ENDED THE CONNECTION")),
        }
        if now() >= until { return Err(String::from("THE PROXY: NO ANSWER")); }
        mind::time::sleep(POLL_MS);
    }
}

/// A connection through the grant, and what of the server's came with it; a host the grant does not name is asked of the
/// user once.
fn connect(screen: &mut Screen, host: &str, port: u16) -> Result<(u32, Vec<u8>), String> {
    // This machine itself is reached as ever in the proxy-only mode.
    if ipv4(host).is_none_or(|address| address >> 24 != 127) {
        if let Ok(Ok(proxy)) = socket::grant_proxy(STACK) { if proxy.port != 0 { return through(proxy, host, port); } }
    }
    reached(screen, host, port).map(|socket| (socket, Vec::new()))
}

fn reached(screen: &mut Screen, host: &str, port: u16) -> Result<u32, String> {
    match resolve(host).and_then(|address| connect_to(address, port)) {
        Ok(socket) => Ok(socket),
        Err(Refused::Fail(why)) => Err(why),
        Err(Refused::Grant) => match connect_to(ask(screen, host, port)?, port) {
            Ok(socket) => Ok(socket),
            Err(Refused::Fail(why)) => Err(why),
            Err(Refused::Grant) => Err(String::from("DENIED BY THE POLICY")),
        },
    }
}

/// How a session ended: in its own words, with whether it is a failure.
struct End { why: String, failed: bool }

/// `first`: what came with the connection, taken before anything else.
struct Session { socket: u32, first: Vec<u8>, telnet: Telnet, line: String, sent: u64, received: u64, peer: String }

impl Session {
    fn flush(&mut self) -> Result<(), End> {
        let out = self.telnet.take_out();
        let mut at = 0;
        let until = now() + 10_000;
        while at < out.len() {
            let end = out.len().min(at + CHUNK);
            match socket::tcp_send(STACK, self.socket, &out[at..end]) {
                Ok(Ok(n)) if n > 0 => { at += n as usize; self.sent += n as u64; }
                Ok(Ok(_)) | Ok(Err(socket::Error::Again)) => { if now() >= until { return Err(fail("THE SERVER TAKES NOTHING FOR 10 S")); } mind::time::sleep(POLL_MS); }
                Ok(Err(error)) => return Err(lost(error)),
                Err(_) => return Err(fail("THE NETWORK STACK DOES NOT ANSWER")),
            }
        }
        Ok(())
    }

    /// What the server sent since the last call, up to READ_MAX, through the protocol into the emulator.
    fn receive(&mut self, vt: &mut Vt) -> Result<bool, End> {
        let mut buffer = [0u8; CHUNK];
        let (mut got, mut data) = (0, Vec::new());
        let first = core::mem::take(&mut self.first);
        if !first.is_empty() { got += first.len(); self.received += first.len() as u64; self.telnet.receive(&first, &mut data); vt.feed(&data); }
        while got < READ_MAX {
            match socket::tcp_receive(STACK, self.socket, CHUNK as u32, &mut buffer) {
                Ok(Ok(0)) | Ok(Err(socket::Error::Again)) => break,
                Ok(Ok(n)) => { got += n; self.received += n as u64; data.clear(); self.telnet.receive(&buffer[..n], &mut data); vt.feed(&data); }
                Ok(Err(socket::Error::Closed)) => { if got > 0 { break; } return Err(End { why: String::from("CLOSED BY THE SERVER"), failed: false }); }
                Ok(Err(error)) => return Err(lost(error)),
                Err(_) => return Err(fail("THE NETWORK STACK DOES NOT ANSWER")),
            }
        }
        let refused = self.telnet.take_refused();
        if !refused.is_empty() {
            let numbers: Vec<String> = refused.iter().map(|o| format!("{}", o)).collect();
            mind::println!("[TELNET] {} OPTIONS REFUSED: {}", self.peer, numbers.join(" "));
        }
        for reply in vt.take_replies().chunks(CHUNK) { self.telnet.send_data(reply); }
        Ok(got > 0)
    }

    /// A key typed in the session: sent at once to a server that echoes, else kept in a line shown here and sent whole.
    fn key(&mut self, vt: &mut Vt, key: Key) {
        if self.telnet.echoes() {
            if key.code() == Code::Enter { let enter = self.telnet.enter(); self.telnet.send_data(enter); } else { self.telnet.send_data(vt.key(key).as_slice()); }
            return;
        }
        match key.code() {
            Code::Enter => {
                let mut line = core::mem::take(&mut self.line).into_bytes();
                line.extend_from_slice(self.telnet.enter());
                self.telnet.send_data(&line);
                vt.feed(b"\r\n");
            }
            Code::Backspace => if let Some(c) = self.line.pop() {
                for _ in 0..mind::vt::width(c).max(1) { vt.feed(b"\x08 \x08"); }
            },
            Code::Char if !key.ctrl() && !key.alt() => if let Some(c) = key.char().filter(|c| !c.is_control()) {
                self.line.push(c);
                let mut utf8 = [0u8; 4];
                vt.feed(c.encode_utf8(&mut utf8).as_bytes());
            },
            // Control keys and the rest go at once: Ctrl+C, Ctrl+D, the arrows.
            _ => self.telnet.send_data(vt.key(key).as_slice()),
        }
    }

    fn status(&self, host: &str, port: u16) -> Vec<String> {
        let names = |options: &[u8]| -> String {
            if options.is_empty() { return String::from("none"); }
            options.iter().map(|&o| String::from(proto::name(o))).collect::<Vec<_>>().join(" ")
        };
        let (his, ours) = self.telnet.in_force();
        let mut lines = Vec::new();
        lines.push(format!(" {}:{}, {} BYTES IN, {} OUT, PLAIN TEXT", host, port, self.received, self.sent));
        if self.telnet.raw() { lines.push(String::from(" RAW: no options, bytes as they are")); }
        else { lines.push(format!(" THE SERVER: {}; THIS CLIENT: {}", names(&his), names(&ours))); }
        lines.push(format!(" {}", if self.telnet.echoes() { "THE SERVER ECHOES: EACH KEY GOES AT ONCE" } else { "A LINE IS TYPED HERE AND SENT WHOLE" }));
        lines
    }
}

fn fail(why: &str) -> End { End { why: String::from(why), failed: true } }

fn lost(error: socket::Error) -> End {
    match error {
        socket::Error::Closed => End { why: String::from("CLOSED BY THE SERVER"), failed: false },
        socket::Error::Refused => fail("RESET BY THE SERVER"),
        socket::Error::NoSocket | socket::Error::Denied | socket::Error::Limit => fail("THE GRANT ENDED: ITS TERM OR VOLUME RAN OUT, OR IT WAS REVOKED"),
        other => End { why: format!("THE CONNECTION FAILED ({:?})", other), failed: true },
    }
}

fn is_prompt_key(key: Key) -> bool {
    key.code() == Code::Char && (key.char() == Some('\u{1d}') || (key.ctrl() && (key.char() == Some(']') || key.letter() == Some(']'))))
}

const HELP: [&str; 3] = [
    " close: end the session   resume (Esc, Enter): back to it   status: the connection and its options",
    " send brk | ip | ao | ayt | ec: a Telnet command (break, interrupt, abort output, are you there, erase a character)",
    " Shift+PgUp, Shift+PgDn: the scrollback   help: this",
];

/// A command typed at the local prompt; false ends the session.
fn command(line: &str, screen: &mut Screen, session: &mut Session, host: &str, port: u16) -> bool {
    let mut words = line.split_whitespace();
    screen.note.clear();
    match (words.next(), words.next()) {
        (None, _) | (Some("resume"), _) => {}
        (Some("close" | "quit"), _) => return false,
        (Some("status"), _) => screen.note = session.status(host, port),
        (Some("help" | "?"), _) => screen.note = HELP.iter().map(|s| String::from(*s)).collect(),
        (Some("send"), Some(word)) => match Command::parse(word) {
            Some(c) if !session.telnet.raw() => { session.telnet.command(c); screen.note.push(format!(" SENT {}", word.to_ascii_uppercase())); }
            Some(_) => screen.note.push(String::from(" RAW MODE: NO TELNET COMMANDS")),
            None => screen.note.push(format!(" send {}: brk, ip, ao, ayt or ec", word)),
        },
        _ => screen.note.push(format!(" {}: close, send, status, resume or help", line.trim())),
    }
    true
}

fn dump(path: &str, vt: &Vt) {
    let mut text = String::new();
    for y in 0..vt.rows() { text.push_str(vt.text(y).trim_end()); text.push('\n'); }
    let written = mind::fs::File::create(path).and_then(|mut f| f.write(text.as_bytes()));
    match written {
        Ok(_) => mind::println!("[TELNET] SCREEN WRITTEN TO {}", path),
        Err(error) => mind::println!("[TELNET] SCREEN NOT WRITTEN TO {}: {:?}", path, error),
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!(ABOUT);
    let args = match parse(mind::process::args_str()) {
        Ok(args) => args,
        Err(why) => { mind::println!("TELNET: {}\n{}", why, ABOUT); mind::process::exit_with(2) }
    };
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    let peer = format!("{}:{}", args.host, args.port);
    let title = format!("telnet {}{}", peer, if args.raw { " (raw)" } else { "" });
    let Some(term) = Terminal::open(info, &title) else { mind::println!("TELNET: NO SCREEN"); mind::process::exit_with(1) };
    let (cols, rows) = Screen::size(&term);
    let mut screen = Screen { term, vt: Vt::new(cols, rows), title, shown_title: String::new(), back: 0, note: Vec::new(), prompt: None };
    screen.say(&format!("Connecting to {}…", peer));
    screen.draw();
    let (socket, first) = match connect(&mut screen, &args.host, args.port) {
        Ok(connected) => connected,
        Err(why) => {
            mind::println!("[TELNET] {} NOT CONNECTED: {}", peer, why);
            finish(&mut screen, &args, &format!("{}: {}", peer, why), true);
        }
    };
    let (cols, rows) = (screen.vt.cols(), screen.vt.rows());
    let mut session = Session { socket, first, telnet: Telnet::new(args.raw, cols, rows), line: String::new(), sent: 0, received: 0, peer: peer.clone() };
    mind::println!("[TELNET] {} CONNECTED{} {}x{}", peer, if args.raw { " (RAW)" } else { "" }, cols, rows);
    screen.say(&format!("Connected to {}. Ctrl+] for commands. Nothing is encrypted.", peer));
    session.telnet.start();
    let end = run(&mut screen, &mut session, &args);
    let _ = socket::close(STACK, session.socket);
    mind::println!("[TELNET] {} {}, {} BYTES IN, {} OUT", peer, end.why, session.received, session.sent);
    if end.why == "CLOSED BY THE USER" {
        if let Some(path) = &args.dump { dump(path, &screen.vt); }
        mind::process::exit_with(0)
    }
    finish(&mut screen, &args, &format!("{}: {}", peer, end.why), end.failed);
}

/// The session's end told below the last screen, which stays until a key.
fn finish(screen: &mut Screen, args: &Args, why: &str, failed: bool) -> ! {
    if let Some(path) = &args.dump { dump(path, &screen.vt); }
    screen.back = 0;
    screen.prompt = None;
    screen.note.clear();
    // The plain character set and colours first: the server may have left line drawing on.
    screen.vt.feed(format!("\x1b(B\x1b[m\r\n\x1b[7m {} \x1b[m\r\n\x1b[7m Any key closes the window. \x1b[m", why).as_bytes());
    screen.draw();
    loop {
        if mind::input::wait_key(1000).is_some() { break; }
        if screen.refit().is_some() { screen.draw(); }
    }
    mind::process::exit_with(failed as u32)
}

fn run(screen: &mut Screen, session: &mut Session, args: &Args) -> End {
    let mut dirty = true;
    loop {
        if let Err(end) = session.flush() { return end; }
        match session.receive(&mut screen.vt) {
            Ok(true) => { dirty = true; if screen.back > 0 { screen.back = 0; } }
            Ok(false) => {}
            Err(end) => { screen.draw(); return end; }
        }
        while let Some(key) = mind::input::read_key() {
            dirty = true;
            if let Some(line) = screen.prompt.as_mut() {
                match key.code() {
                    Code::Esc => { screen.prompt = None; screen.note.clear(); }
                    Code::Enter => {
                        let typed = core::mem::take(line);
                        screen.prompt = None;
                        if !command(&typed, screen, session, &args.host, args.port) { return End { why: String::from("CLOSED BY THE USER"), failed: false }; }
                    }
                    Code::Backspace => { line.pop(); }
                    Code::Char => if let Some(c) = key.char().filter(|c| !c.is_control()) { line.push(c); },
                    _ => {}
                }
                continue;
            }
            if is_prompt_key(key) { screen.prompt = Some(String::new()); screen.note.clear(); continue; }
            if key.shift() && matches!(key.code(), Code::PageUp | Code::PageDown) {
                let page = screen.vt.rows().saturating_sub(1).max(1);
                screen.back = if key.code() == Code::PageUp { (screen.back + page).min(screen.vt.history_len()) } else { screen.back.saturating_sub(page) };
                continue;
            }
            screen.back = 0;
            screen.note.clear();
            session.key(&mut screen.vt, key);
        }
        if let Some((cols, rows)) = screen.refit() {
            session.telnet.resize(cols, rows);
            mind::println!("[TELNET] {} SIZE {}x{}", session.peer, cols, rows);
            dirty = true;
        }
        if dirty { screen.draw(); dirty = false; }
        mind::time::sleep(POLL_MS);
    }
}
