//! Telnet's protocol for `telnet` (265-APP-0168): RFC 854's commands and RFC 855's options, negotiated by RFC 1143's
//! Q method so that no answer loops. It takes ECHO from the server, SUPPRESS-GO-AHEAD and BINARY both ways, and NAWS
//! and TERMINAL-TYPE from the client; any other option is refused once, logged once, and never answered again. In raw
//! mode (`--raw`) bytes pass unchanged both ways. No system calls: tests/telnet_host.rs runs it on the host.
use alloc::vec::Vec;

pub const IAC: u8 = 255;
pub const DONT: u8 = 254;
pub const DO: u8 = 253;
pub const WONT: u8 = 252;
pub const WILL: u8 = 251;
pub const SB: u8 = 250;
pub const GA: u8 = 249;
pub const EC: u8 = 247;
pub const AYT: u8 = 246;
pub const AO: u8 = 245;
pub const IP: u8 = 244;
pub const BRK: u8 = 243;
pub const SE: u8 = 240;

pub const BINARY: u8 = 0;
pub const ECHO: u8 = 1;
pub const SGA: u8 = 3;
pub const TTYPE: u8 = 24;
pub const NAWS: u8 = 31;

/// The terminal types sent in turn (RFC 1091); the last is sent again to mark the list's end.
pub const TYPES: [&str; 2] = ["XTERM", "VT100"];
/// The longest subnegotiation kept; the rest of a longer one is dropped.
const SB_MAX: usize = 64;

/// An option's state on one side (RFC 1143): agreed off, agreed on, or asked by us and not yet answered. This client
/// never asks to turn an option off, so the Q method's WANTNO states do not arise.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Q { No, Yes, WantYes }

#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Data, Cr, Iac, Verb(u8), SbOption, Sb, SbIac }

/// The commands sent from the local prompt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command { Brk, Ip, Ao, Ayt, Ec }

impl Command {
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word { "brk" => Self::Brk, "ip" => Self::Ip, "ao" => Self::Ao, "ayt" => Self::Ayt, "ec" => Self::Ec, _ => return None })
    }
    fn code(self) -> u8 { match self { Self::Brk => BRK, Self::Ip => IP, Self::Ao => AO, Self::Ayt => AYT, Self::Ec => EC } }
}

/// One session's protocol: bytes from the server in, data for the screen and answers to send out.
pub struct Telnet {
    raw: bool,
    state: State,
    /// Our side of each option (WILL/WONT), and the server's (DO/DONT).
    us: [Q; 256],
    him: [Q; 256],
    /// Options refused once on each side (DONT for the server's, WONT for ours, a bit each), so a second request is not answered.
    refused: [[u64; 4]; 2],
    sb: [u8; SB_MAX],
    sb_len: usize,
    sb_option: u8,
    types_sent: usize,
    size: (u16, u16),
    sent_size: Option<(u16, u16)>,
    out: Vec<u8>,
    newly_refused: Vec<u8>,
}

/// Whether the server may take an option on its side (WILL), and we on ours (DO asked of us).
fn his_ok(option: u8) -> bool { matches!(option, BINARY | ECHO | SGA) }
fn ours_ok(option: u8) -> bool { matches!(option, BINARY | SGA | TTYPE | NAWS) }

pub fn name(option: u8) -> &'static str {
    match option { BINARY => "BINARY", ECHO => "ECHO", SGA => "SGA", TTYPE => "TTYPE", NAWS => "NAWS", _ => "?" }
}

impl Telnet {
    pub fn new(raw: bool, cols: usize, rows: usize) -> Self {
        Self { raw, state: State::Data, us: [Q::No; 256], him: [Q::No; 256], refused: [[0; 4]; 2], sb: [0; SB_MAX], sb_len: 0, sb_option: 0,
               types_sent: 0, size: clamp(cols, rows), sent_size: None, out: Vec::new(), newly_refused: Vec::new() }
    }

    pub fn raw(&self) -> bool { self.raw }

    /// What the client offers when the connection opens: its size and type, and binary data both ways without go-aheads.
    pub fn start(&mut self) {
        if self.raw { return; }
        for option in [BINARY, SGA, NAWS, TTYPE] { self.ask_us(option); }
        for option in [BINARY, SGA] { self.ask_him(option); }
    }

    /// The server's bytes: data for the screen is appended to `data`; answers wait in `take_out`.
    pub fn receive(&mut self, bytes: &[u8], data: &mut Vec<u8>) {
        if self.raw { data.extend_from_slice(bytes); return; }
        for &b in bytes { self.byte(b, data); }
    }

    fn byte(&mut self, b: u8, data: &mut Vec<u8>) {
        self.state = match self.state {
            State::Data | State::Cr if b == IAC => State::Iac,
            // CR NUL is a carriage return alone in NVT ASCII; outside BINARY the NUL is not data.
            State::Cr if b == 0 && self.him[BINARY as usize] != Q::Yes => State::Data,
            State::Data | State::Cr => { data.push(b); if b == b'\r' { State::Cr } else { State::Data } }
            State::Iac => match b {
                IAC => { data.push(IAC); State::Data }
                WILL | WONT | DO | DONT => State::Verb(b),
                SB => State::SbOption,
                _ => State::Data, // GA, NOP, DM and the rest carry nothing for the screen
            },
            State::Verb(verb) => { self.verb(verb, b); State::Data }
            State::SbOption => { self.sb_option = b; self.sb_len = 0; State::Sb }
            State::Sb if b == IAC => State::SbIac,
            State::Sb => { self.sb_push(b); State::Sb }
            State::SbIac => match b {
                SE => { self.subnegotiation(); State::Data }
                IAC => { self.sb_push(IAC); State::Sb }
                // An unterminated subnegotiation: it is dropped, and the byte read as a command.
                _ => { self.state = State::Iac; return self.byte(b, data); }
            },
        };
    }

    fn sb_push(&mut self, b: u8) { if self.sb_len < SB_MAX { self.sb[self.sb_len] = b; self.sb_len += 1; } }

    fn verb(&mut self, verb: u8, option: u8) {
        let i = option as usize;
        match verb {
            WILL => match self.him[i] {
                Q::No if his_ok(option) => { self.him[i] = Q::Yes; self.send(DO, option); }
                Q::No => self.refuse(DONT, option),
                Q::Yes => {}
                Q::WantYes => self.him[i] = Q::Yes,
            },
            WONT => match self.him[i] {
                Q::Yes => { self.him[i] = Q::No; self.send(DONT, option); }
                _ => self.him[i] = Q::No,
            },
            DO => match self.us[i] {
                Q::No if ours_ok(option) => { self.us[i] = Q::Yes; self.send(WILL, option); self.enabled(option); }
                Q::No => self.refuse(WONT, option),
                Q::Yes => {}
                Q::WantYes => { self.us[i] = Q::Yes; self.enabled(option); }
            },
            _ => match self.us[i] { // DONT
                Q::Yes => { self.us[i] = Q::No; self.send(WONT, option); }
                _ => self.us[i] = Q::No,
            },
        }
    }

    // A refusal is sent once an option: asked again, the server gets no answer, so a server that insists cannot loop.
    fn refuse(&mut self, verb: u8, option: u8) {
        let (side, word, bit) = ((verb == WONT) as usize, (option / 64) as usize, 1u64 << (option % 64));
        if self.refused[side][word] & bit != 0 { return; }
        self.refused[side][word] |= bit;
        self.newly_refused.push(option);
        self.send(verb, option);
    }

    fn enabled(&mut self, option: u8) {
        if option == NAWS { self.sent_size = None; self.naws(); }
    }

    fn ask_us(&mut self, option: u8) { if self.us[option as usize] == Q::No { self.us[option as usize] = Q::WantYes; self.send(WILL, option); } }
    fn ask_him(&mut self, option: u8) { if self.him[option as usize] == Q::No { self.him[option as usize] = Q::WantYes; self.send(DO, option); } }

    fn send(&mut self, verb: u8, option: u8) { self.out.extend_from_slice(&[IAC, verb, option]); }

    fn subnegotiation(&mut self) {
        // TERMINAL-TYPE SEND (1): IS (0) and the next type.
        if self.sb_option == TTYPE && self.sb_len >= 1 && self.sb[0] == 1 && self.us[TTYPE as usize] == Q::Yes {
            let kind = TYPES[self.types_sent.min(TYPES.len() - 1)];
            self.types_sent += 1;
            self.out.extend_from_slice(&[IAC, SB, TTYPE, 0]);
            self.out.extend_from_slice(kind.as_bytes());
            self.out.extend_from_slice(&[IAC, SE]);
        }
    }

    /// The screen's size changed: NAWS sends it again when the server took the option.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.size = clamp(cols, rows);
        self.naws();
    }

    fn naws(&mut self) {
        if self.us[NAWS as usize] != Q::Yes || self.sent_size == Some(self.size) { return; }
        self.sent_size = Some(self.size);
        self.out.extend_from_slice(&[IAC, SB, NAWS]);
        for half in [self.size.0, self.size.1] {
            for b in half.to_be_bytes() { self.out.push(b); if b == IAC { self.out.push(IAC); } }
        }
        self.out.extend_from_slice(&[IAC, SE]);
    }

    /// The user's bytes as they go on the wire: IAC doubled, and outside BINARY a CR not before LF followed by NUL.
    pub fn send_data(&mut self, bytes: &[u8]) {
        if self.raw { self.out.extend_from_slice(bytes); return; }
        let binary = self.us[BINARY as usize] == Q::Yes;
        for (i, &b) in bytes.iter().enumerate() {
            self.out.push(b);
            if b == IAC { self.out.push(IAC); }
            if b == b'\r' && !binary && bytes.get(i + 1) != Some(&b'\n') { self.out.push(0); }
        }
    }

    /// What Enter sends: CR LF on a line (the client echoes) and in raw mode, CR NUL to a server that echoes, CR in BINARY.
    pub fn enter(&self) -> &'static [u8] {
        if self.raw || !self.echoes() { b"\r\n" } else if self.us[BINARY as usize] == Q::Yes { b"\r" } else { b"\r\0" }
    }

    /// A command from the local prompt.
    pub fn command(&mut self, command: Command) { self.out.extend_from_slice(&[IAC, command.code()]); }

    /// Whether the server echoes what is typed (character at a time); otherwise the client shows a line and sends it whole.
    pub fn echoes(&self) -> bool { !self.raw && self.him[ECHO as usize] == Q::Yes }

    /// The options in force: the server's (`ECHO`…) and ours, as `status` names them.
    pub fn in_force(&self) -> (Vec<u8>, Vec<u8>) {
        let on = |side: &[Q; 256]| (0..=255u8).filter(|&o| side[o as usize] == Q::Yes).collect();
        (on(&self.him), on(&self.us))
    }

    pub fn us(&self, option: u8) -> Q { self.us[option as usize] }
    pub fn him(&self, option: u8) -> Q { self.him[option as usize] }

    /// The bytes waiting to be sent: answers, offers and the user's data.
    pub fn take_out(&mut self) -> Vec<u8> { core::mem::take(&mut self.out) }
    /// The options refused since the last call, for the log.
    pub fn take_refused(&mut self) -> Vec<u8> { core::mem::take(&mut self.newly_refused) }
}

fn clamp(cols: usize, rows: usize) -> (u16, u16) { (cols.min(u16::MAX as usize) as u16, rows.min(u16::MAX as usize) as u16) }
