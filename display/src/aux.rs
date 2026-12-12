//! 213-DRV-0127: the AUX channel of a USB-C output's DisplayPort, through DCN 2.1's AUX engine, in Display Core's order
//! (dce_aux.c, hw_ddc.c, dcn21_resource.c; Linux v7.0): the line's pads put in AUX mode, the engine enabled if it is not
//! and taken from the arbiter; each request written into the engine's buffer and sent, its reply read back, a DEFER, a
//! timeout and an invalid reply tried again as Display Core does; then the engine given back and every register written put
//! back as it was, after a transfer and after any failure. Native transfers read and write the sink's DPCD; I2C over AUX
//! reads its EDID (address 0x50). Only the line's engine, its pads and their I2C-mode bit are written, nothing of any
//! output's pipe. `tests/display_aux_host.rs` checks it on a model of the engine and of a sink.

use crate::batches::{Bus, Out, Store};
use crate::dcn::{field::*, Field, Reg, R};
use crate::edid::BLOCK;
use crate::light::{writable_at, Clock, Name, Poke, Writable};
use core::fmt;

/// An AUX line: its engine (DP_AUXn), its pads' register, their bit in DC_GPIO_AUX_CTRL_5, the HPD pin the engine
/// watches (AUX_HPD_SEL), the PHY whose alternate mode carries it, and its names in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line { pub engine: u8, pub pads: R, pub i2cmode: Field, pub hpd: u8, pub phy: u8, pub name: &'static str, pub output: &'static str }
/// DP-2's (VBIOS path 4, AUX/DDC id 0x93): DDC line 3, so the DDC4 pads and engine 3; HPD pin 4; PHY E.
pub const AUX3: Line = Line { engine: 3, pads: R::DcGpioDdc4Mask, i2cmode: DDC_PAD4_I2CMODE, hpd: 3, phy: 4, name: "AUX3", output: "DP-2" };
/// DP-1's (path 3, id 0x92): DDC line 2, the DDC3 pads, engine 2; HPD pin 3; PHY D.
pub const AUX2: Line = Line { engine: 2, pads: R::DcGpioDdc3Mask, i2cmode: DDC_PAD3_I2CMODE, hpd: 2, phy: 3, name: "AUX2", output: "DP-1" };
/// The board's USB-C lines, DP-2's first (the maintainer's monitor).
pub const LINES: [Line; 2] = [AUX3, AUX2];

impl Line {
    /// What a transfer may write: the engine's control, request, arbitration, acknowledge and buffer; the line's pads and
    /// the pads' I2C mode.
    pub fn writes(&self) -> [(R, u8); 7] {
        let e = self.engine;
        [(R::AuxControl, e), (R::AuxSwControl, e), (R::AuxArbControl, e), (R::AuxInterruptControl, e), (R::AuxSwData, e), (self.pads, 0), (R::DcGpioAuxCtrl5, 0)]
    }
    /// Put back after a transfer and checked against step 1's read: all it writes but the arbitration (given back by its
    /// own bits), the acknowledge (a pulse) and the buffer.
    pub fn restored(&self) -> [(R, u8); 4] { [(R::AuxControl, self.engine), (R::AuxSwControl, self.engine), (self.pads, 0), (R::DcGpioAuxCtrl5, 0)] }
}

/// The request's command, as the header's high nibble (dce_aux.c's `i2caux_transaction_action`): DPCD write and read,
/// I2C write and read, and I2C's middle-of-transaction bit.
pub const NATIVE_WRITE: u8 = 0x80;
pub const NATIVE_READ: u8 = 0x90;
pub const I2C_WRITE: u8 = 0x00;
pub const I2C_READ: u8 = 0x10;
pub const MOT: u8 = 0x40;
/// The reply's code (the first byte's high nibble): native ACK 0, NACK 1, DEFER 2; I2C's NACK 4, DEFER 8.
pub const REPLY_NACK: u8 = 1;
pub const REPLY_DEFER: u8 = 2;
pub const REPLY_I2C_NACK: u8 = 4;
pub const REPLY_I2C_DEFER: u8 = 8;
/// The most data bytes one request carries (DisplayPort's AUX limit).
pub const MAX_PAYLOAD: usize = 16;
/// The arbiter's holders (AUX_REG_RW_CNTL_STATUS): software, the DMCU.
const SW_CAN_ACCESS: u32 = 1;
const DMCU_CAN_ACCESS: u32 = 2;
/// How long the reply is awaited: Display Core's polling period is 2400 us (`SW_AUX_TIMEOUT_PERIOD_MULTIPLIER` x 400);
/// the engine's own receive timeout ends a transfer to a sink that does not answer before that.
pub const REPLY_LIMIT_US: u64 = 5000;
const POLL_US: u32 = 10;
/// Display Core's retries (`dce_aux_transfer_with_retries`): DEFER, a timeout, an invalid reply; and the wait after a DEFER.
pub const MAX_DEFERS: u32 = 7;
pub const MAX_TIMEOUTS: u32 = 3;
pub const MAX_INVALID: u32 = 2;
pub const DEFER_WAIT_US: u32 = 1000;
/// AUX_RESET_DONE's waits when the engine is enabled (Display Core: 11 polls of 1 us).
const RESET_LIMIT_US: u64 = 100;
const MAX_WRITES: usize = 8;
/// The EDID blocks read over I2C: the base block and one extension.
pub const EDID_BLOCKS: usize = 2;
/// The EDID's I2C address (VESA E-DDC).
pub const EDID_ADDRESS: u32 = 0x50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Step 1's USB-C batch was not read: the engine as found is not known, so nothing is written.
    NotRead,
    /// The line's HPD shows no sink.
    NoSink,
    /// The DMCU holds the engine.
    Held { arbitration: u32 },
    /// The engine was asked for and not granted.
    NotGranted { status: u32 },
    /// The engine did not come out of reset when enabled.
    NoReset { control: u32 },
    /// A transfer still ran before a request.
    Busy { status: u32 },
    /// The sink went away (AUX_SW_HPD_DISCON).
    HpdGone { status: u32 },
    /// No end of the transfer within `REPLY_LIMIT_US`.
    NoAnswer { status: u32 },
    /// The receiver timed out, more than `MAX_TIMEOUTS` times.
    Timeout { status: u32 },
    /// An invalid reply, more than `MAX_INVALID` times.
    Invalid { status: u32 },
    /// The sink answered NACK (native or I2C) to the request at `address`.
    Nack { address: u32, code: u8 },
    /// It answered DEFER more than `MAX_DEFERS` times.
    Deferred { address: u32 },
    /// More bytes in a reply than were asked for.
    Overflow { address: u32, bytes: usize },
    /// A read that gave no byte where some were asked for.
    Short { address: u32 },
    Unreadable(u32),
    Refused(u32),
    JournalFull,
    /// The EDID's base block has no header, or a block's checksum is wrong.
    Header,
    Checksum { block: u8 },
}

/// A failure on a line, as the log names it.
pub struct On(pub Line, pub Failure);
impl fmt::Display for On {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let l = self.0;
        match self.1 {
            Failure::NotRead => f.write_str("STEP 1'S USB-C BATCH WAS NOT READ: THE ENGINE AS FOUND IS NOT KNOWN"),
            Failure::NoSink => write!(f, "HPD {} SHOWS NO SINK", l.hpd + 1),
            Failure::Held { arbitration } => write!(f, "THE DMCU HOLDS {} (ARBITRATION {:08X})", l.name, arbitration),
            Failure::NotGranted { status } => write!(f, "{} WAS NOT GRANTED (STATUS {})", l.name, status),
            Failure::NoReset { control } => write!(f, "{} DID NOT COME OUT OF RESET (AUX_CONTROL {:08X})", l.name, control),
            Failure::Busy { status } => write!(f, "A TRANSFER STILL RUNS (AUX_SW_STATUS {:08X})", status),
            Failure::HpdGone { status } => write!(f, "THE SINK WENT AWAY (AUX_SW_STATUS {:08X})", status),
            Failure::NoAnswer { status } => write!(f, "NO END WITHIN {} US (AUX_SW_STATUS {:08X})", REPLY_LIMIT_US, status),
            Failure::Timeout { status } => write!(f, "THE RECEIVER TIMED OUT {} TIMES (AUX_SW_STATUS {:08X})", MAX_TIMEOUTS + 1, status),
            Failure::Invalid { status } => write!(f, "AN INVALID REPLY {} TIMES (AUX_SW_STATUS {:08X})", MAX_INVALID + 1, status),
            Failure::Nack { address, code } => write!(f, "{} AT {:05X} (REPLY {:X})", if code & REPLY_I2C_NACK != 0 { "I2C NACK" } else { "NACK" }, address, code),
            Failure::Deferred { address } => write!(f, "DEFERRED {} TIMES AT {:05X}", MAX_DEFERS + 1, address),
            Failure::Overflow { address, bytes } => write!(f, "{} BYTES IN THE REPLY AT {:05X}, MORE THAN ASKED", bytes, address),
            Failure::Short { address } => write!(f, "NO BYTE IN THE REPLY AT {:05X}", address),
            Failure::Unreadable(o) => write!(f, "{:05X} COULD NOT BE READ", o),
            Failure::Refused(o) => write!(f, "A WRITE TO {:05X}, OUTSIDE {}'S REGISTERS, WAS REFUSED", o, l.name),
            Failure::JournalFull => f.write_str("MORE WRITES THAN A TRANSFER KEEPS"),
            Failure::Header => f.write_str("THE EDID'S BASE BLOCK HAS NO HEADER"),
            Failure::Checksum { block } => write!(f, "EDID BLOCK {}'S CHECKSUM IS WRONG", block),
        }
    }
}

// Every register and instance here is the map's.
fn at(r: R, i: u8) -> Reg { match r.at(i) { Some(x) => x, None => unreachable!() } }

/// The engine taken for a session of transfers (`session`): its line, the device, the log, each write with its value before.
pub struct Aux<'a, E: Bus + Poke + Clock> {
    line: Line,
    e: &'a mut E,
    out: &'a mut dyn Out,
    journal: [Option<(Writable, u32, bool)>; MAX_WRITES],
    len: usize,
    granted: bool,
    /// Requests sent, DEFERs, timeouts and invalid replies met, for the session's line.
    pub requests: u32,
    pub defers: u32,
    pub retries: u32,
}

impl<E: Bus + Poke + Clock> Aux<'_, E> {
    pub fn line(&self) -> Line { self.line }
    /// The device and the log while the engine is held: a link's training writes its source between transfers (213-DRV-0127).
    pub fn parts(&mut self) -> (&mut E, &mut dyn Out) { (&mut *self.e, &mut *self.out) }
    fn read(&mut self, r: R, i: u8) -> Result<u32, Failure> {
        let x = at(r, i);
        self.e.read(x).ok_or(Failure::Unreadable(x.offset()))
    }
    fn writable(&self, r: R, i: u8) -> Result<Writable, Failure> {
        let x = at(r, i);
        writable_at(&self.line.writes(), x).map_err(|_| Failure::Refused(x.offset()))
    }
    // A read-modify-write, its value before kept; `back`: the give-back writes that value back.
    fn update(&mut self, r: R, i: u8, fields: &[(Field, u32)], back: bool) -> Result<u32, Failure> {
        let w = self.writable(r, i)?;
        let old = self.read(r, i)?;
        let v = fields.iter().fold(old, |v, (f, val)| (v & !f.mask()) | f.put(*val));
        self.set(w, old, v, back)?;
        Ok(v)
    }
    // Each register's value before its first write of the session is kept: the give-back returns it to that.
    fn set(&mut self, w: Writable, old: u32, v: u32, back: bool) -> Result<(), Failure> {
        if !self.journal[..self.len].iter().flatten().any(|(k, _, _)| *k == w) {
            if self.len == MAX_WRITES { return Err(Failure::JournalFull); }
            self.journal[self.len] = Some((w, old, back));
            self.len += 1;
        }
        self.e.write(w, v);
        Ok(())
    }
    // AUX_SW_DATA written as Display Core's REG_SET: no read first (a read moves the buffer's index), nothing kept.
    fn buffer(&mut self, v: u32) -> Result<(), Failure> {
        let w = self.writable(R::AuxSwData, self.line.engine)?;
        self.e.write(w, v);
        Ok(())
    }
    // Until (register & field) == value, polled every `POLL_US`, for at most `limit_us`: the last value read, and whether it came.
    fn wait(&mut self, r: R, field: Field, value: u32, limit_us: u64) -> Result<(u32, bool), Failure> {
        let start = self.e.now_us();
        loop {
            let v = self.read(r, self.line.engine)?;
            if field.get(v) == value { return Ok((v, true)); }
            if self.e.now_us().saturating_sub(start) > limit_us { return Ok((v, false)); }
            self.e.delay_us(POLL_US);
        }
    }

    // `acquire`: the pads in AUX mode (hw_ddc's GPIO_DDC_CONFIG_TYPE_MODE_AUX), then `acquire_engine`: refused while the
    // DMCU holds it, enabled with a reset when off, watching the line's HPD, then asked for and granted to software.
    fn take(&mut self) -> Result<(), Failure> {
        let (e, pads, i2cmode, hpd) = (self.line.engine, self.line.pads, self.line.i2cmode, self.line.hpd as u32);
        let arbitration = self.read(R::AuxArbControl, e)?;
        if AUX_REG_RW_CNTL_STATUS.get(arbitration) == DMCU_CAN_ACCESS { return Err(Failure::Held { arbitration }); }
        if AUX_PAD_MODE.get(self.read(pads, 0)?) == 0 { self.update(pads, 0, &[(AUX_PAD_MODE, 1)], true)?; }
        if i2cmode.get(self.read(R::DcGpioAuxCtrl5, 0)?) == 1 { self.update(R::DcGpioAuxCtrl5, 0, &[(i2cmode, 0)], true)?; }
        let control = self.read(R::AuxControl, e)?;
        if AUX_EN.get(control) == 0 {
            self.update(R::AuxControl, e, &[(AUX_EN, 1), (AUX_RESET, 1)], true)?;
            let (c, done) = self.wait(R::AuxControl, AUX_RESET_DONE, 1, RESET_LIMIT_US)?;
            if !done { return Err(Failure::NoReset { control: c }); }
            self.update(R::AuxControl, e, &[(AUX_RESET, 0)], false)?;
            let (c, done) = self.wait(R::AuxControl, AUX_RESET_DONE, 0, RESET_LIMIT_US)?;
            if !done { return Err(Failure::NoReset { control: c }); }
        }
        if AUX_HPD_SEL.get(self.read(R::AuxControl, e)?) != hpd { self.update(R::AuxControl, e, &[(AUX_HPD_SEL, hpd)], true)?; }
        self.update(R::AuxArbControl, e, &[(AUX_SW_USE_AUX_REG_REQ, 1)], false)?;
        let status = AUX_REG_RW_CNTL_STATUS.get(self.read(R::AuxArbControl, e)?);
        self.granted = true;
        if status != SW_CAN_ACCESS { return Err(Failure::NotGranted { status }); }
        Ok(())
    }

    // One request (`submit_channel_request`, `get_channel_status`, `read_channel_reply`): the reply's code and its data's
    // length, the data in `reply`.
    fn transact(&mut self, command: u8, address: u32, data: &[u8], asked: usize, reply: &mut [u8]) -> Result<(u8, usize), Failure> {
        let e = self.line.engine;
        let write = command & 0xB0 == NATIVE_WRITE || command & 0xB0 == I2C_WRITE;
        let length = if write { data.len() } else { asked };
        self.update(R::AuxInterruptControl, e, &[(AUX_SW_DONE_ACK, 1)], false)?;
        let (status, idle) = self.wait(R::AuxSwStatus, AUX_SW_DONE, 0, REPLY_LIMIT_US)?;
        if !idle { return Err(Failure::Busy { status }); }
        let bytes = if length > 0 { 4 } else { 3 } + if write { length as u32 } else { 0 };
        self.update(R::AuxSwControl, e, &[(AUX_SW_START_DELAY, 0), (AUX_SW_WR_BYTES, bytes)], true)?;
        // The header: the command over address bits 19-16, then 15-8 and 7-0, the length less one, then a write's data.
        let header = [command as u32 | (address >> 16 & 0xF), address >> 8 & 0xFF, address & 0xFF];
        self.buffer(AUX_SW_AUTOINCREMENT_DISABLE.put(1) | AUX_SW_INDEX.put(0) | AUX_SW_DATA.put(header[0]))?;
        for b in &header[1..] { self.buffer(AUX_SW_DATA.put(*b))?; }
        if length > 0 { self.buffer(AUX_SW_DATA.put(length as u32 - 1))?; }
        if write { for b in data { self.buffer(AUX_SW_DATA.put(*b as u32))?; } }
        self.update(R::AuxSwControl, e, &[(AUX_SW_GO, 1)], true)?;
        self.requests += 1;
        let (status, done) = self.wait(R::AuxSwStatus, AUX_SW_DONE, 1, REPLY_LIMIT_US)?;
        if status & AUX_SW_HPD_DISCON != 0 { return Err(Failure::HpdGone { status }); }
        if !done { return Err(Failure::NoAnswer { status }); }
        if status & (AUX_SW_RX_TIMEOUT_STATE | AUX_SW_RX_TIMEOUT) != 0 { return Err(Failure::Timeout { status }); }
        if status & AUX_SW_RX_INVALID != 0 { return Err(Failure::Invalid { status }); }
        let count = AUX_SW_REPLY_BYTE_COUNT.get(status) as usize;
        if count == 0 { return Err(Failure::Invalid { status }); }
        // The reply from the buffer's start, read mode.
        self.buffer(AUX_SW_AUTOINCREMENT_DISABLE.put(1) | AUX_SW_INDEX.put(0) | AUX_SW_DATA_RW.put(1))?;
        let code = (AUX_SW_DATA.get(self.read(R::AuxSwData, e)?) >> 4) as u8;
        if code != 0 { return Ok((code, 0)); }
        let n = count - 1;
        if n > reply.len() { return Err(Failure::Overflow { address, bytes: n }); }
        for b in reply[..n].iter_mut() { *b = AUX_SW_DATA.get(self.read(R::AuxSwData, e)?) as u8; }
        Ok((0, n))
    }

    // A request tried again as Display Core does: a DEFER after a wait, a timeout and an invalid reply a few times; a NACK
    // or the sink gone at once. The data's length on an ACK.
    fn request(&mut self, command: u8, address: u32, data: &[u8], asked: usize, reply: &mut [u8]) -> Result<usize, Failure> {
        let (mut defers, mut timeouts, mut invalid) = (0, 0, 0);
        loop {
            match self.transact(command, address, data, asked, reply) {
                Ok((0, n)) => return Ok(n),
                Ok((code, _)) if code & (REPLY_DEFER | REPLY_I2C_DEFER) != 0 && code & (REPLY_NACK | REPLY_I2C_NACK) == 0 => {
                    defers += 1;
                    self.defers += 1;
                    if defers > MAX_DEFERS { return Err(Failure::Deferred { address }); }
                    self.e.delay_us(DEFER_WAIT_US);
                }
                Ok((code, _)) => return Err(Failure::Nack { address, code }),
                Err(Failure::Timeout { status }) | Err(Failure::NoAnswer { status }) => {
                    timeouts += 1;
                    self.retries += 1;
                    if timeouts > MAX_TIMEOUTS { return Err(Failure::Timeout { status }); }
                }
                Err(Failure::Invalid { status }) => {
                    invalid += 1;
                    self.retries += 1;
                    if invalid > MAX_INVALID { return Err(Failure::Invalid { status }); }
                }
                Err(why) => return Err(why),
            }
        }
    }

    /// The sink's DPCD from `address` into `buf`, 16 bytes a request.
    pub fn dpcd_read(&mut self, address: u32, buf: &mut [u8]) -> Result<(), Failure> {
        let mut done = 0;
        while done < buf.len() {
            let ask = (buf.len() - done).min(MAX_PAYLOAD);
            let at = address + done as u32;
            let n = self.request(NATIVE_READ, at, &[], ask, &mut buf[done..done + ask])?;
            if n == 0 { return Err(Failure::Short { address: at }); }
            done += n;
        }
        Ok(())
    }

    /// `data` into the sink's DPCD from `address`, 16 bytes a request.
    pub fn dpcd_write(&mut self, address: u32, data: &[u8]) -> Result<(), Failure> {
        for (k, chunk) in data.chunks(MAX_PAYLOAD).enumerate() {
            self.request(NATIVE_WRITE, address + (k * MAX_PAYLOAD) as u32, chunk, 0, &mut [])?;
        }
        Ok(())
    }

    /// Bytes from I2C device `device` at `offset` over AUX: the offset written in the middle of a transaction, the bytes read
    /// 16 at a time in it, then a read with no data and no MOT, which ends it (a stop on the sink's I2C).
    pub fn i2c_read(&mut self, device: u32, offset: u8, buf: &mut [u8]) -> Result<(), Failure> {
        self.request(I2C_WRITE | MOT, device, &[offset], 0, &mut [])?;
        let mut done = 0;
        while done < buf.len() {
            let ask = (buf.len() - done).min(MAX_PAYLOAD);
            let n = self.request(I2C_READ | MOT, device, &[], ask, &mut buf[done..done + ask])?;
            if n == 0 { return Err(Failure::Short { address: device }); }
            done += n;
        }
        self.request(I2C_READ, device, &[], 0, &mut [])?;
        Ok(())
    }

    /// The EDID's blocks (the base block and one extension at most), each checked: how many were read.
    pub fn edid(&mut self, bytes: &mut [u8; EDID_BLOCKS * BLOCK]) -> Result<usize, Failure> {
        let mut blocks = 1;
        let mut block = 0;
        while block < blocks {
            let chunk = &mut bytes[block * BLOCK..][..BLOCK];
            self.i2c_read(EDID_ADDRESS, (block * BLOCK) as u8, chunk)?;
            if chunk.iter().fold(0u8, |s, b| s.wrapping_add(*b)) != 0 { return Err(Failure::Checksum { block: block as u8 }); }
            if block == 0 {
                if chunk[..8] != [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] { return Err(Failure::Header); }
                blocks = 1 + (chunk[126] as usize).min(EDID_BLOCKS - 1);
            }
            block += 1;
        }
        Ok(blocks)
    }

    // `release_engine`, then every register written put back, last first; then each checked against step 1: how many were
    // put back, and how many of the line's `restored` read as step 1 read them.
    fn give_back(&mut self, store: &Store) -> (usize, usize) {
        let e = self.line.engine;
        if self.granted { let _ = self.update(R::AuxArbControl, e, &[(AUX_SW_DONE_USING_AUX_REG, 1), (AUX_SW_USE_AUX_REG_REQ, 0)], false); }
        let mut restored = 0;
        for i in (0..self.len).rev() {
            let Some((w, old, true)) = self.journal[i] else { continue };
            self.e.write(w, old);
            restored += 1;
        }
        let mut same = 0;
        for (r, n) in self.line.restored() {
            match (self.read(r, n), store.get(r, n)) {
                (Ok(now), Some(found)) if now == found => same += 1,
                (Ok(now), Some(found)) => self.out.note(format_args!("A NOT AS FOUND: {} = {:08X}, STEP 1 READ {:08X}", Name(at(r, n)), now, found)),
                _ => self.out.note(format_args!("A NOT CHECKED: {}", Name(at(r, n)))),
            }
        }
        (restored, same)
    }
}

/// What a session did: its requests, the DEFERs and retries met, the writes put back and the registers found as step 1
/// read them, and its time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Session { pub requests: u32, pub defers: u32, pub retries: u32, pub restored: usize, pub same: usize, pub us: u64 }

/// A session of AUX transfers on `line`: the engine taken, `work` run on it, the engine given back as found whatever
/// happened. Nothing is written when step 1's USB-C batch was not read or the line's HPD shows no sink.
pub fn session<E: Bus + Poke + Clock, T>(line: Line, store: &Store, e: &mut E, out: &mut dyn Out,
                                          work: impl FnOnce(&mut Aux<E>) -> Result<T, Failure>) -> (Result<T, Failure>, Session) {
    let start = e.now_us();
    let mut s = Session::default();
    let result = if store.get(R::AuxArbControl, line.engine).is_none() || store.get(line.pads, 0).is_none() || store.get(R::DcGpioAuxCtrl5, 0).is_none() {
        Err(Failure::NotRead)
    } else if store.field(R::HpdIntStatus, line.hpd, DC_HPD_SENSE) != Some(1) {
        Err(Failure::NoSink)
    } else {
        let mut a = Aux { line, e: &mut *e, out: &mut *out, journal: [None; MAX_WRITES], len: 0, granted: false, requests: 0, defers: 0, retries: 0 };
        let r = a.take().and_then(|_| work(&mut a));
        if let Err(why) = r { a.out.failed(); a.out.line(format_args!("A {} STOPPED: {}; THE ENGINE IS GIVEN BACK", line.name, On(line, why))); }
        let (restored, same) = a.give_back(store);
        s = Session { requests: a.requests, defers: a.defers, retries: a.retries, restored, same, us: 0 };
        r
    };
    s.us = e.now_us().saturating_sub(start);
    (result, s)
}
