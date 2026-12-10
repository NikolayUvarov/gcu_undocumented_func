//! The client's side in steps (265-NET-0111): it does no I/O and never waits. The caller gives it the server's bytes
//! (`input`), sends what it queued (`output`, then `sent`) and calls `step` after each: the connection goes as far as
//! those bytes allow. After the transport, a public-key login (RFC 4252) and one session channel (RFC 4254): the SFTP
//! subsystem, version 3 (draft-ietf-secsh-filexfer-02, 351-NET-0026), or a terminal: a pty if asked, then a shell or a
//! command. Or none, when the server's host key alone is asked: then nothing is signed.
use crate::login::{self, USERAUTH_REQUEST};
use crate::transport::{Kex, Kexed, Transport, PACKET_MAX};
use crate::wire::{Reader, Writer};
use crate::{Error, Io, Keys};
use alloc::vec::Vec;

const SERVICE_REQUEST: u8 = 5;
const SERVICE_ACCEPT: u8 = 6;
const USERAUTH_FAILURE: u8 = 51;
const USERAUTH_SUCCESS: u8 = 52;
const USERAUTH_BANNER: u8 = 53;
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

const FXP_INIT: u8 = 1;
const FXP_VERSION: u8 = 2;
const FXP_OPEN: u8 = 3;
const FXP_CLOSE: u8 = 4;
const FXP_READ: u8 = 5;
const FXP_FSTAT: u8 = 8;
const FXP_STATUS: u8 = 101;
const FXP_HANDLE: u8 = 102;
const FXP_DATA: u8 = 103;
const FXP_ATTRS: u8 = 105;
const FX_OK: u32 = 0;
const FX_EOF: u32 = 1;
const FXF_READ: u32 = 1;
const ATTR_SIZE: u32 = 1;

/// The window SFTP gives the server, and when it gives more.
const SFTP_WINDOW: u32 = 2 * 1024 * 1024;
/// A terminal's bytes held each way: what came and was not taken, and what is to go and is not within the server's
/// window (MC-5.2). Its window is what is left of it.
pub const BUFFER: usize = 64 * 1024;
const PACKET: u32 = 32 * 1024;
/// The most a READ asks for: OpenSSH's server answers at most this much.
pub const READ_MAX: usize = 32 * 1024;
/// The longest SFTP message taken.
const SFTP_MAX: usize = READ_MAX + 1024;
/// The server's bytes held before they are taken as packets: two of the largest.
const INPUT_MAX: usize = 2 * (PACKET_MAX + 64);
/// The bytes to send held at most before more channel data is queued for them.
const OUTPUT_MAX: usize = 64 * 1024;

/// The connection's bytes, moved by the caller: what came and the transport did not take yet, and what it is to send.
#[derive(Default)]
pub struct Pipe { incoming: Vec<u8>, outgoing: Vec<u8>, ended: bool }

impl Io for Pipe {
    fn send(&mut self, data: &[u8]) -> Result<(), Error> { self.outgoing.extend_from_slice(data); Ok(()) }
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        if self.incoming.is_empty() { return if self.ended { Ok(0) } else { Err(Error::Again) }; }
        let n = buffer.len().min(self.incoming.len());
        buffer[..n].copy_from_slice(&self.incoming[..n]);
        self.incoming.drain(..n);
        Ok(n)
    }
}

/// A terminal: `term` for the pty (none when empty), its size in characters, and `command` (the login shell when empty).
pub struct Terminal { pub term: Vec<u8>, pub cols: u32, pub rows: u32, pub command: Vec<u8> }

/// What the connection is for.
pub enum Purpose {
    /// The server's host key alone: the key exchange, its signature of the exchange checked, and no login.
    HostKey,
    /// SFTP, version 3.
    Sftp,
    /// A terminal.
    Terminal(Terminal),
}

/// Where the connection stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The key exchange.
    Exchange,
    /// The login service asked for.
    Service,
    /// The login sent.
    Login,
    /// The channel asked for.
    Open,
    /// The channel's requests (pty, shell or command, subsystem) waiting for their answers.
    Requests,
    /// SFTP's version awaited.
    Version,
    /// SFTP's requests, or the terminal's bytes.
    Ready,
    /// The server's host key (the SHA-256 of its blob): nothing more is done.
    HostKey([u8; 32]),
}

/// An open file on the server (its handle, at most 256 bytes).
pub struct Handle(Vec<u8>);

/// The answer to an SFTP request.
pub enum Answer {
    /// `open`'s file.
    Handle(Handle),
    /// `size`'s, if the server tells it.
    Size(Option<u64>),
    /// `read`'s bytes: none at the end of the file.
    Data(Vec<u8>),
    /// `close` done.
    Done,
}

pub struct Client {
    t: Transport<Pipe>,
    kex: Kex,
    random: fn(&mut [u8]) -> bool,
    purpose: Purpose,
    user: Vec<u8>,
    pin: [u8; 32],
    phase: Phase,
    remote: u32,
    remote_window: u64,
    remote_packet: u32,
    window: u32,
    replies: u8,
    data: Vec<u8>,
    queued: Vec<u8>,
    closed: bool,
    close_sent: bool,
    exit: Option<u32>,
    next_id: u32,
    asked: Option<(u32, u8, u32)>,
    answer: Option<Result<Answer, Error>>,
    counts: (u64, u64),
}

impl Client {
    /// A connection for `purpose`, logging in as `user` on the server known by `pin` (the SHA-256 of its host key
    /// blob; not checked for `HostKey`). The version line and KEXINIT are queued at once.
    pub fn new(purpose: Purpose, user: &[u8], pin: [u8; 32], random: fn(&mut [u8]) -> bool) -> Result<Self, Error> {
        let mut t = Transport::new(Pipe::default());
        let kex = t.start(&mut |b| random(b))?;
        let window = match purpose { Purpose::Terminal(_) => BUFFER as u32, _ => SFTP_WINDOW };
        Ok(Client {
            t, kex, random, purpose, user: user.to_vec(), pin, phase: Phase::Exchange, remote: 0, remote_window: 0, remote_packet: 0,
            window, replies: 0, data: Vec::new(), queued: Vec::new(), closed: false, close_sent: false, exit: None, next_id: 1,
            asked: None, answer: None, counts: (0, 0),
        })
    }

    pub fn phase(&self) -> Phase { self.phase }

    /// The SHA-256 of the server's host key blob, once the server sent it.
    pub fn host_key(&self) -> [u8; 32] { self.t.host_key }

    /// How many of the server's bytes `input` takes now.
    pub fn room(&mut self) -> usize { INPUT_MAX.saturating_sub(self.t.held() + self.t.io().incoming.len()) }

    /// The server's bytes, as they came (at most `room`).
    pub fn input(&mut self, data: &[u8]) -> Result<(), Error> {
        if data.len() > self.room() { return Err(Error::Protocol); }
        self.t.io().incoming.extend_from_slice(data);
        Ok(())
    }

    /// The server closed the connection: once its bytes are taken, the next step ends with `Closed`.
    pub fn input_ended(&mut self) { self.t.io().ended = true; }

    /// The bytes to send now.
    pub fn output(&mut self) -> &[u8] { &self.t.io().outgoing }

    /// `n` of them sent.
    pub fn sent(&mut self, n: usize) { let out = &mut self.t.io().outgoing; out.drain(..n.min(out.len())); }

    /// The channel's bytes received and sent, for the log.
    pub fn counts(&self) -> (u64, u64) { self.counts }

    /// Milliseconds from any fixed point: the keys are exchanged again an hour after the last (265-NET-0112).
    pub fn clock(&mut self, now: fn() -> u64) { self.t.clock(now); }

    /// The bytes either way after which the keys are exchanged again (1 GiB; lower for a test).
    pub fn rekey_limit(&mut self, bytes: u64) { self.t.rekey_limit(bytes); }

    /// Key exchanges done after the first.
    pub fn exchanges(&self) -> u32 { self.t.exchanges }

    /// Takes the connection as far as the bytes given allow, signing the login with `keys` when it comes to it.
    pub fn step(&mut self, keys: &mut dyn Keys) -> Result<Phase, Error> {
        let random = self.random;
        let mut rnd = |b: &mut [u8]| random(b);
        if self.phase == Phase::Exchange {
            let pin = match self.purpose { Purpose::HostKey => None, _ => Some(self.pin) };
            match self.t.exchange(&mut self.kex, pin.as_ref(), &mut rnd)? {
                Kexed::Pending => return Ok(self.phase),
                Kexed::HostKey(key) => { self.phase = Phase::HostKey(key); return Ok(self.phase); }
                Kexed::Done => {
                    let mut request = Writer::new(SERVICE_REQUEST);
                    request.string(b"ssh-userauth");
                    self.t.send(&request.data, &mut rnd)?;
                    self.phase = Phase::Service;
                }
            }
        }
        if let Phase::HostKey(_) = self.phase { return Ok(self.phase); }
        loop {
            self.flush()?;
            self.sftp_answer()?;
            let packet = match self.t.next(&mut rnd) { Ok(p) => p, Err(Error::Again) => break, Err(e) => return Err(e) };
            self.packet(&packet, keys)?;
        }
        self.flush()?;
        self.sftp_answer()?;
        Ok(self.phase)
    }

    // What the server's messages ask sent: past what a key exchange holds, the server is at fault.
    fn send(&mut self, payload: &[u8]) -> Result<(), Error> {
        let random = self.random;
        self.t.send(payload, &mut |b| random(b)).map_err(|e| if e == Error::Again { Error::Protocol } else { e })
    }

    fn packet(&mut self, p: &[u8], keys: &mut dyn Keys) -> Result<(), Error> {
        match self.phase {
            Phase::Service if p[0] == SERVICE_ACCEPT => self.login(keys),
            Phase::Login => match p[0] {
                USERAUTH_SUCCESS => {
                    let mut open = Writer::new(CHANNEL_OPEN);
                    open.string(b"session").u32(0).u32(self.window).u32(PACKET);
                    self.send(&open.data)?;
                    self.phase = Phase::Open;
                    Ok(())
                }
                USERAUTH_BANNER => Ok(()),
                USERAUTH_FAILURE => Err(Error::Refused),
                _ => Err(Error::Protocol),
            },
            Phase::Open => match p[0] {
                CHANNEL_OPEN_CONFIRMATION => {
                    let mut r = Reader::new(&p[1..]);
                    if r.u32()? != 0 { return Err(Error::Protocol); }
                    (self.remote, self.remote_window, self.remote_packet) = (r.u32()?, r.u32()? as u64, r.u32()?.max(1024));
                    self.requests()
                }
                CHANNEL_OPEN_FAILURE => Err(Error::Refused),
                _ => Err(Error::Protocol),
            },
            Phase::Requests | Phase::Version | Phase::Ready => self.channel(p),
            _ => Err(Error::Protocol),
        }
    }

    // What a public-key login signs (RFC 4252 section 7), then the request carrying the signature.
    fn login(&mut self, keys: &mut dyn Keys) -> Result<(), Error> {
        let signed = login::signed_data(&self.t.session_id, &self.user, &keys.public());
        let signature = keys.sign(&signed).ok_or(Error::NoKey)?;
        let mut blob = Writer::default();
        blob.string(b"ssh-ed25519").string(&signature);
        let mut auth = Writer::new(USERAUTH_REQUEST);
        auth.raw(&signed[4 + self.t.session_id.len() + 1..]).string(&blob.data);
        self.send(&auth.data)?;
        self.phase = Phase::Login;
        Ok(())
    }

    // The channel's requests, each answered in order: the subsystem, or the pty and the shell or command.
    fn requests(&mut self) -> Result<(), Error> {
        let remote = self.remote;
        let mut asks = Vec::new();
        match &self.purpose {
            Purpose::Sftp => { let mut w = Writer::new(CHANNEL_REQUEST); w.u32(remote).string(b"subsystem").bool(true).string(b"sftp"); asks.push(w.data); }
            Purpose::Terminal(t) => {
                if !t.term.is_empty() {
                    // No terminal modes: the server's defaults, TTY_OP_END alone.
                    let mut w = Writer::new(CHANNEL_REQUEST);
                    w.u32(remote).string(b"pty-req").bool(true).string(&t.term).u32(t.cols).u32(t.rows).u32(0).u32(0).string(&[0]);
                    asks.push(w.data);
                }
                let mut w = Writer::new(CHANNEL_REQUEST);
                if t.command.is_empty() { w.u32(remote).string(b"shell").bool(true); } else { w.u32(remote).string(b"exec").bool(true).string(&t.command); }
                asks.push(w.data);
            }
            Purpose::HostKey => return Err(Error::Protocol),
        }
        for ask in &asks { self.send(ask)?; }
        self.replies = asks.len() as u8;
        self.phase = Phase::Requests;
        Ok(())
    }

    // A message for the channel.
    fn channel(&mut self, p: &[u8]) -> Result<(), Error> {
        let mut r = Reader::new(&p[1..]);
        if p[0] < CHANNEL_WINDOW_ADJUST || p[0] > CHANNEL_FAILURE || r.u32()? != 0 { return Err(Error::Protocol); }
        match p[0] {
            CHANNEL_WINDOW_ADJUST => { self.remote_window = self.remote_window.saturating_add(r.u32()? as u64); Ok(()) }
            CHANNEL_DATA => { let data = r.string()?; self.take_data(data, true) }
            // Standard error: a terminal's, with its output; SFTP's is not its protocol, and only its window is given back.
            CHANNEL_EXTENDED_DATA => { let _kind = r.u32()?; let data = r.string()?; let keep = matches!(self.purpose, Purpose::Terminal(_)); self.take_data(data, keep) }
            CHANNEL_EOF => Ok(()),
            CHANNEL_CLOSE => {
                self.closed = true;
                if !self.close_sent { self.close_sent = true; let mut w = Writer::new(CHANNEL_CLOSE); w.u32(self.remote); self.send(&w.data)?; }
                Ok(())
            }
            CHANNEL_REQUEST => {
                let name = r.string()?;
                let want_reply = r.bool()?;
                match name {
                    b"exit-status" => self.exit = Some(r.u32()?),
                    // As a shell tells it: 128 and the signal's number (RFC 4254 section 6.10's names).
                    b"exit-signal" => self.exit = Some(128 + signal_number(r.string()?)),
                    _ => {}
                }
                if want_reply { let mut f = Writer::new(CHANNEL_FAILURE); f.u32(self.remote); self.send(&f.data)?; }
                Ok(())
            }
            CHANNEL_SUCCESS | CHANNEL_FAILURE if self.phase == Phase::Requests => {
                if p[0] == CHANNEL_FAILURE { return Err(Error::Refused); }
                self.replies -= 1;
                if self.replies == 0 {
                    if let Purpose::Sftp = self.purpose {
                        let mut init = Writer::default();
                        init.u32(5).u8(FXP_INIT).u32(3);
                        self.queued.extend_from_slice(&init.data);
                        self.phase = Phase::Version;
                    } else {
                        self.phase = Phase::Ready;
                    }
                }
                Ok(())
            }
            _ => Err(Error::Protocol),
        }
    }

    // Channel data within the window given; SFTP's window given back whole once half is used, a terminal's as taken.
    fn take_data(&mut self, data: &[u8], keep: bool) -> Result<(), Error> {
        if data.len() as u32 > self.window { return Err(Error::Protocol); }
        self.window -= data.len() as u32;
        self.counts.0 += data.len() as u64;
        if keep { self.data.extend_from_slice(data); }
        if let Purpose::Sftp = self.purpose {
            if self.data.len() > 2 * SFTP_MAX { return Err(Error::Protocol); }
            if self.window < SFTP_WINDOW / 2 { self.adjust(SFTP_WINDOW - self.window)?; }
        } else if !keep {
            self.give_window()?;
        }
        Ok(())
    }

    fn adjust(&mut self, more: u32) -> Result<(), Error> {
        let mut adjust = Writer::new(CHANNEL_WINDOW_ADJUST);
        adjust.u32(self.remote).u32(more);
        self.send(&adjust.data)?;
        self.window += more;
        Ok(())
    }

    // A terminal's window: what its buffer has room for, given once half of it is free.
    fn give_window(&mut self) -> Result<(), Error> {
        let room = (BUFFER - self.data.len().min(BUFFER)).saturating_sub(self.window as usize);
        if room >= BUFFER / 2 && !self.closed { self.adjust(room as u32)?; }
        Ok(())
    }

    // Queued channel data sent within the server's window and packet size, while the bytes to send are few and no key
    // exchange of ours holds them.
    fn flush(&mut self) -> Result<(), Error> {
        if !matches!(self.phase, Phase::Version | Phase::Ready) || self.close_sent || self.t.paused() { return Ok(()); }
        while !self.queued.is_empty() && self.remote_window > 0 && self.t.io().outgoing.len() < OUTPUT_MAX {
            let n = self.queued.len().min(self.remote_window.min(u32::MAX as u64) as usize).min(self.remote_packet as usize);
            let mut msg = Writer::new(CHANNEL_DATA);
            msg.u32(self.remote).string(&self.queued[..n]);
            self.send(&msg.data)?;
            self.remote_window -= n as u64;
            self.counts.1 += n as u64;
            self.queued.drain(..n);
        }
        Ok(())
    }

    // ---- The terminal.

    /// Bytes the terminal received and not yet taken.
    pub fn available(&self) -> usize { self.data.len() }

    /// Takes up to `out.len()` received bytes; the server's window grows as the buffer empties.
    pub fn take(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        let n = out.len().min(self.data.len());
        out[..n].copy_from_slice(&self.data[..n]);
        self.data.drain(..n);
        if let Purpose::Terminal(_) = self.purpose { if self.phase == Phase::Ready { self.give_window()?; } }
        Ok(n)
    }

    /// Queues bytes for the terminal: how many it took (none while BUFFER are waiting for the server's window).
    pub fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        if !matches!(self.purpose, Purpose::Terminal(_)) || self.phase != Phase::Ready { return Err(Error::Protocol); }
        if self.closed { return Err(Error::Closed); }
        let n = data.len().min(BUFFER - self.queued.len().min(BUFFER));
        self.queued.extend_from_slice(&data[..n]);
        self.flush()?;
        Ok(n)
    }

    /// The terminal's new size in characters (`window-change`); `Again` while a key exchange holds too much.
    pub fn resize(&mut self, cols: u32, rows: u32) -> Result<(), Error> {
        if !matches!(self.purpose, Purpose::Terminal(_)) || self.phase != Phase::Ready { return Err(Error::Protocol); }
        if self.closed { return Err(Error::Closed); }
        let mut w = Writer::new(CHANNEL_REQUEST);
        w.u32(self.remote).string(b"window-change").bool(false).u32(cols).u32(rows).u32(0).u32(0);
        self.request(&w.data)
    }

    /// A signal for the remote program, by its name without `SIG` (`INT`, `TERM`); `Again` as `resize`.
    pub fn signal(&mut self, name: &[u8]) -> Result<(), Error> {
        if !matches!(self.purpose, Purpose::Terminal(_)) || self.phase != Phase::Ready { return Err(Error::Protocol); }
        if self.closed { return Err(Error::Closed); }
        let mut w = Writer::new(CHANNEL_REQUEST);
        w.u32(self.remote).string(b"signal").bool(false).string(name);
        self.request(&w.data)
    }

    // The caller's request: `Again` while a key exchange holds too much already.
    fn request(&mut self, payload: &[u8]) -> Result<(), Error> { let random = self.random; self.t.send(payload, &mut |b| random(b)) }

    /// Whether the server closed the channel.
    pub fn closed(&self) -> bool { self.closed }

    /// The remote program's exit status, or 128 and its signal's number, once the server told it.
    pub fn exit_status(&self) -> Option<u32> { self.exit }

    // ---- SFTP: one request at a time; `answer` gives its answer once it came.

    fn sftp(&mut self, kind: u8, body: &[u8], want: u32) -> Result<(), Error> {
        if !matches!(self.purpose, Purpose::Sftp) || self.phase != Phase::Ready || self.asked.is_some() || self.answer.is_some() { return Err(Error::Protocol); }
        if self.closed { return Err(Error::Closed); }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let mut msg = Writer::default();
        msg.u32(1 + 4 + body.len() as u32).u8(kind).u32(id).raw(body);
        self.queued.extend_from_slice(&msg.data);
        self.asked = Some((id, kind, want));
        self.flush()
    }

    /// Asks to open `path` for reading.
    pub fn open(&mut self, path: &[u8]) -> Result<(), Error> {
        let mut body = Writer::default();
        body.string(path).u32(FXF_READ).u32(0);
        self.sftp(FXP_OPEN, &body.data, 0)
    }

    /// Asks for the file's size.
    pub fn size(&mut self, file: &Handle) -> Result<(), Error> {
        let mut body = Writer::default();
        body.string(&file.0);
        self.sftp(FXP_FSTAT, &body.data, 0)
    }

    /// Asks for up to `length` bytes (at most READ_MAX) from `offset`.
    pub fn read(&mut self, file: &Handle, offset: u64, length: u32) -> Result<(), Error> {
        let want = length.min(READ_MAX as u32);
        let mut body = Writer::default();
        body.string(&file.0).u64(offset).u32(want);
        self.sftp(FXP_READ, &body.data, want)
    }

    /// Asks to close the file.
    pub fn close(&mut self, file: Handle) -> Result<(), Error> {
        let mut body = Writer::default();
        body.string(&file.0);
        self.sftp(FXP_CLOSE, &body.data, 0)
    }

    /// The answer to the request asked, once it came; an SFTP status other than OK is `Status`.
    pub fn answer(&mut self) -> Option<Result<Answer, Error>> { self.answer.take() }

    // The next whole SFTP message (its type first), if it came.
    fn sftp_message(&mut self) -> Result<Option<Vec<u8>>, Error> {
        if self.data.len() < 4 { return Ok(None); }
        let length = u32::from_be_bytes([self.data[0], self.data[1], self.data[2], self.data[3]]) as usize;
        if length == 0 || length > SFTP_MAX { return Err(Error::Protocol); }
        if self.data.len() < 4 + length { return Ok(None); }
        Ok(Some(self.data.drain(..4 + length).skip(4).collect()))
    }

    // SFTP's version, then the answer to the request asked, as they come whole.
    fn sftp_answer(&mut self) -> Result<(), Error> {
        if !matches!(self.purpose, Purpose::Sftp) { return Ok(()); }
        if self.phase == Phase::Version {
            let Some(version) = self.sftp_message()? else { return Ok(()) };
            if version.first() != Some(&FXP_VERSION) || Reader::new(&version[1..]).u32()? != 3 { return Err(Error::Protocol); }
            self.phase = Phase::Ready;
        }
        let Some((id, kind, want)) = self.asked else { return Ok(()) };
        let Some(answer) = self.sftp_message()? else { return Ok(()) };
        if answer.len() < 5 || u32::from_be_bytes([answer[1], answer[2], answer[3], answer[4]]) != id { return Err(Error::Protocol); }
        self.asked = None;
        let (tag, body) = (answer[0], &answer[5..]);
        let status = || -> Result<u32, Error> { if tag != FXP_STATUS { return Err(Error::Protocol); } Reader::new(body).u32() };
        self.answer = Some(match kind {
            FXP_OPEN if tag == FXP_HANDLE => {
                let handle = Reader::new(body).string()?;
                if handle.len() > 256 { return Err(Error::Protocol); }
                Ok(Answer::Handle(Handle(handle.to_vec())))
            }
            FXP_FSTAT if tag == FXP_ATTRS => {
                let mut r = Reader::new(body);
                let flags = r.u32()?;
                Ok(Answer::Size(if flags & ATTR_SIZE != 0 { Some(r.u64()?) } else { None }))
            }
            FXP_READ if tag == FXP_DATA => {
                let data = Reader::new(body).string()?;
                if data.len() > want as usize { return Err(Error::Protocol); }
                Ok(Answer::Data(data.to_vec()))
            }
            FXP_READ => match status()? { FX_EOF => Ok(Answer::Data(Vec::new())), code => Err(Error::Status(code)) },
            FXP_CLOSE => match status()? { FX_OK => Ok(Answer::Done), code => Err(Error::Status(code)) },
            _ => Err(Error::Status(status()?)),
        });
        Ok(())
    }
}

/// RFC 4254 section 6.10's signal names with their usual numbers; 0 for another.
fn signal_number(name: &[u8]) -> u32 {
    match name {
        b"HUP" => 1, b"INT" => 2, b"QUIT" => 3, b"ILL" => 4, b"ABRT" => 6, b"FPE" => 8, b"KILL" => 9, b"USR1" => 10,
        b"SEGV" => 11, b"USR2" => 12, b"PIPE" => 13, b"ALRM" => 14, b"TERM" => 15,
        _ => 0,
    }
}
