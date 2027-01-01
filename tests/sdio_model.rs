//! A model of the Allwinner SD/MMC controller with an SDIO card behind it (100004-MOB-0015), for the host tests of
//! sunxi_mmc's sdio.rs (tests/sunxi_sdio_host.rs) and of bcm_fmac (tests/bcm_fmac_host.rs). The controller's part is
//! tests/sunxi_mmc_host.rs's, its registers as host.rs knows them; the card's is the SDIO Simplified Specification's
//! (CMD5, CMD3, CMD7, CMD52, CMD53, the CCCR, the FBRs, a CIS) as the driver was written from, and its functions are the
//! test's. It says nothing of a board (MC-12.1).
use crate::host::*;
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

/// The card clock undivided where U-Boot's probe of the controller set the module clock last (its mmc_set_mod_clk to 24 MHz).
pub const BASE_HZ: u64 = 24_000_000;
/// The card clock undivided on the Orange Pi Zero Plus 2's mmc1 as U-Boot leaves it, timed on the board (100004-MOB-0015).
pub const MMC1_HZ: u64 = 200_000;
const DEPTH: usize = 32; // the FIFO, in words
const DRAIN: usize = 8; // words moved between the FIFO and the card at each register read
pub const RCA: u16 = 0x0001;
pub const CIS_AT: u32 = 0x1000;

/// An I/O function of the card, 1 to 7.
pub trait Function {
    /// A register's byte (CMD52), and CMD53's bytes one by one unless overridden.
    fn read(&mut self, address: u32) -> u8;
    fn write(&mut self, address: u32, value: u8);
    fn read_bytes(&mut self, address: u32, incrementing: bool, out: &mut [u8]) {
        for (k, byte) in out.iter_mut().enumerate() { *byte = self.read(if incrementing { address + k as u32 } else { address }); }
    }
    fn write_bytes(&mut self, address: u32, incrementing: bool, data: &[u8]) {
        for (k, &byte) in data.iter().enumerate() { self.write(if incrementing { address + k as u32 } else { address }, byte); }
    }
    /// Whether it is ready once enabled, asked at each read of IO_READY.
    fn ready(&mut self) -> bool { true }
    /// Its transfer aborted (IO_ABORT).
    fn abort(&mut self) {}
    /// The card's I/O reset (IO_ABORT's RES).
    fn reset(&mut self) { self.abort() }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
pub enum State { Init, Ready, Standby, Command }

#[derive(Default, Clone, Copy)]
pub struct Faults {
    pub no_card: bool,
    pub never_ready: bool,
    /// The OCR offered instead of 3.2 to 3.4 V.
    pub ocr: Option<u32>,
    /// A command never answered.
    pub stuck: Option<u8>,
    /// CMD53s of this function answered with a data CRC error.
    pub crc_on: Option<u8>,
    /// Flags added to every CMD53's R5.
    pub r5_extra: u32,
    pub zero_rca_first: bool,
    /// A low-speed card without four lines.
    pub low_speed: bool,
    /// The card clock undivided where it is not BASE_HZ.
    pub base_hz: Option<u64>,
    /// Bus accesses after the FIFO reset's bit reads clear while the FIFO, still in reset inside, drops what is written.
    pub fifo_lag: u32,
    /// Above 25 MHz every answer comes with a wrong checksum, whatever the card's mode and the phases.
    pub slow_only: bool,
    /// The card does not take high speed: its mode field stays 0.
    pub no_high_speed: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Seen { pub index: u8, pub arg: u32, pub flags: u32, pub hz: u64, pub width: u32, pub blksz: u32, pub bytcnt: u32 }

enum Reply { Silent, Short(u32), Read(u32, Vec<u8>), Write(u32, usize, (u8, u32, bool)), Timeout, Crc(u32) }

pub struct Card {
    pub state: State,
    pub tries: u32,
    pub ready_after: u32,
    pub cccr: [u8; 0x100],
    pub fbr: [[u8; 0x100]; 8],
    pub cis: Vec<u8>,
    pub functions: Vec<Option<Box<dyn Function>>>,
    pub aborts: Vec<u8>,
    pub resets: u32,
    /// CMD5s left unanswered after each RES (the AP6212 at 200 kHz: the first), and those still to come.
    pub deaf_after_reset: u32,
    deaf: u32,
    asked_rca: u32,
    fixed_speed: bool,
}

impl Card {
    /// A card of `count` functions (each the test's), vendor and device in its MANFID, F0's largest block 512.
    pub fn new(vendor: u16, device: u16, functions: Vec<Box<dyn Function>>) -> Self {
        let count = functions.len();
        let mut cccr = [0u8; 0x100];
        cccr[0x00] = 0x43; // CCCR 3.0, SDIO 4.0
        cccr[0x01] = 0x03;
        cccr[0x08] = 0x13; // SDC, SMB, S4MI
        cccr[0x09..0x0C].copy_from_slice(&CIS_AT.to_le_bytes()[..3]);
        cccr[0x13] = 0x01; // SHS
        let [v0, v1] = vendor.to_le_bytes();
        let [d0, d1] = device.to_le_bytes();
        // A null tuple, a vendor's, MANFID, FUNCE for function 0 (512, 25 Mb/s coded 0x32), then the end.
        let cis = vec![0x00, 0x80, 0x02, 0xAA, 0xBB, 0x20, 0x04, v0, v1, d0, d1, 0x22, 0x04, 0x00, 0x00, 0x02, 0x32, 0xFF];
        let mut list: Vec<Option<Box<dyn Function>>> = vec![None];
        list.extend(functions.into_iter().map(Some));
        while list.len() < 8 { list.push(None); }
        let _ = count;
        Card { state: State::Init, tries: 0, ready_after: 3, cccr, fbr: [[0; 0x100]; 8], cis, functions: list, aborts: Vec::new(), resets: 0, deaf_after_reset: 0, deaf: 0, asked_rca: 0, fixed_speed: false }
    }
    pub fn count(&self) -> u8 { self.functions.iter().filter(|f| f.is_some()).count() as u8 }
    pub fn four(&self) -> bool { self.cccr[0x07] & 3 == 2 }
    pub fn block_size(&self, function: u8) -> u32 {
        let (low, high) = if function == 0 { (self.cccr[0x10], self.cccr[0x11]) } else { (self.fbr[function as usize][0x10], self.fbr[function as usize][0x11]) };
        u16::from_le_bytes([low, high]) as u32
    }
    fn reset(&mut self) {
        self.resets += 1;
        self.deaf = self.deaf_after_reset;
        self.state = State::Init;
        self.tries = 0;
        self.cccr[0x02] = 0;
        self.cccr[0x07] = 0;
        for function in self.functions.iter_mut().flatten() { function.reset(); }
    }
    // Function 0's space: the CCCR, the FBRs, the CIS.
    fn f0_read(&mut self, address: u32) -> u8 {
        match address {
            0x03 => {
                let enabled = self.cccr[0x02];
                let mut ready = 0;
                for n in 1..8 { if enabled & 1 << n != 0 && self.functions[n].as_mut().is_some_and(|f| f.ready()) { ready |= 1 << n; } }
                ready
            }
            a if a < 0x100 => self.cccr[a as usize],
            a if a < 0x800 => self.fbr[(a >> 8) as usize][(a & 0xFF) as usize],
            a if a >= CIS_AT && ((a - CIS_AT) as usize) < self.cis.len() => self.cis[(a - CIS_AT) as usize],
            _ => 0,
        }
    }
    fn f0_write(&mut self, address: u32, value: u8) {
        match address {
            0x06 => {
                if value & 0x08 != 0 { self.reset(); return; }
                let n = value & 7;
                self.aborts.push(n);
                if let Some(f) = self.functions[n as usize].as_mut() { f.abort(); }
            }
            0x03 | 0x05 | 0x08..=0x0B => {}
            0x13 if self.fixed_speed => {}
            a if a < 0x100 => self.cccr[a as usize] = value,
            a if a < 0x800 => self.fbr[(a >> 8) as usize][(a & 0xFF) as usize] = value,
            _ => {}
        }
    }
    fn r5(&self, data: u8) -> u32 { let state = if self.state == State::Command { 1 } else { 0 }; state << 12 | data as u32 }
}

pub struct Model {
    gctrl: u32, resetting: u32, reset_reads: u32,
    pub clkcr: u32, pub latched: u32, update_reads: u32,
    pub tmout: u32, pub width: u32, blksz: u32, bytcnt: u32, arg: u32, cmd: u32, resp: [u32; 4], rint: u32, pub imask: u32,
    pub ntsr: u32, pub drv_dl: u32, thldc: u32, samp_dl: u32, pub dmac: u32, idie: u32,
    fifo: VecDeque<u32>, outgoing: VecDeque<u32>, incoming: Vec<u32>, expected: usize, target: (u8, u32, bool), reading: bool,
    busy: u32,
    pub card: Card, pub faults: Faults, pub seen: Vec<Seen>, pub fifo_writes_while_full: u32,
    /// The FIFO's reset still ending inside, in bus accesses; the words it dropped.
    fifo_hold: u32, pub fifo_dropped: u32,
    /// The card clocks' time of the commands sent, in ns, taken by TestClock at its next reading.
    pub elapsed: Rc<Cell<u64>>,
}

impl Model {
    pub fn new(mut card: Card, faults: Faults) -> Self {
        if faults.low_speed { card.cccr[0x08] = card.cccr[0x08] & !0x80 | 0x40; }
        card.fixed_speed = faults.no_high_speed;
        // What U-Boot's probe of the controller leaves: its module clock, its reset, the card clock off.
        Model {
            gctrl: BY_CPU, resetting: 0, reset_reads: 0, clkcr: 0, latched: 0, update_reads: 0,
            tmout: 0xFFFF_FF40, width: 0, blksz: 0x200, bytcnt: 0x200, arg: 0, cmd: 0, resp: [0; 4], rint: 0, imask: 0,
            ntsr: 1 << 31, drv_dl: 0, thldc: 0, samp_dl: 0, dmac: 0, idie: 0,
            fifo: VecDeque::new(), outgoing: VecDeque::new(), incoming: Vec::new(), expected: 0, target: (0, 0, false), reading: false,
            busy: 0, card, faults, seen: Vec::new(), fifo_writes_while_full: 0, fifo_hold: 0, fifo_dropped: 0, elapsed: Rc::default(),
        }
    }
    pub fn hz(&self) -> u64 {
        let base = self.faults.base_hz.unwrap_or(BASE_HZ);
        let d = (self.latched & DIVIDER) as u64;
        if d == 0 { base } else { base / (2 * d) }
    }

    fn tick(&mut self) {
        self.fifo_hold = self.fifo_hold.saturating_sub(1);
        if self.gctrl & RESETS != 0 { if self.reset_reads == 0 { self.finish_reset(); } else { self.reset_reads -= 1; } }
        if self.reading { while self.fifo.len() < DEPTH { match self.outgoing.pop_front() { Some(w) => self.fifo.push_back(w), None => break } } }
        if self.expected > 0 {
            for _ in 0..DRAIN { match self.fifo.pop_front() { Some(w) => self.incoming.push(w), None => break } }
            if self.incoming.len() == self.expected { self.commit(); }
        }
    }
    fn finish_reset(&mut self) {
        let soft = self.resetting & SOFT_RESET != 0;
        if self.resetting & FIFO_RESET != 0 { self.fifo_hold = self.faults.fifo_lag; }
        self.gctrl &= !RESETS;
        self.fifo.clear(); self.outgoing.clear(); self.incoming.clear(); self.expected = 0; self.reading = false;
        if soft { self.rint = 0; self.clkcr = 0; self.latched = 0; self.ntsr = 0; self.width = 0; }
    }
    fn commit(&mut self) {
        let bytes: Vec<u8> = self.incoming.iter().flat_map(|w| w.to_le_bytes()).collect();
        let (function, address, incrementing) = self.target;
        if let Some(f) = self.card.functions[function as usize].as_mut() { f.write_bytes(address, incrementing, &bytes); }
        self.expected = 0; self.incoming.clear();
        self.rint |= DATA_OVER;
        self.busy = 3;
    }
    fn execute(&mut self, flags: u32) {
        let index = (flags & 0x3F) as u8;
        let arg = self.arg;
        if self.latched & CARD_CLOCK == 0 || self.faults.no_card {
            self.rint |= if flags & RESPONSE == 0 { COMMAND_DONE } else { RESPONSE_TIMEOUT | COMMAND_DONE };
            return;
        }
        self.seen.push(Seen { index, arg, flags, hz: self.hz(), width: self.width, blksz: self.blksz, bytcnt: self.bytcnt });
        // Its clocks: the 48 bits, CMD0's 80 before them, the response's bits (a response's timeout as long).
        let clocks = 48 + if flags & INIT_SEQUENCE != 0 { 80 } else { 0 } + if flags & RESPONSE == 0 { 0 } else if flags & LONG != 0 { 136 } else { 48 };
        self.elapsed.set(self.elapsed.get() + clocks * 1_000_000_000 / self.hz());
        if self.faults.stuck == Some(index) { return; }
        // Before its address the card answers at 400 kHz or less only.
        if self.card.state < State::Standby && index != 0 && self.hz() > 400_000 { self.rint |= RESPONSE_TIMEOUT | COMMAND_DONE; return; }
        // Over 25 MHz the card answers in high speed alone, and the controller hears it with the phases of a fast clock alone.
        if self.hz() > 25_000_000 && flags & RESPONSE != 0 && (self.faults.slow_only || self.card.cccr[0x13] & 0x0E != 2 || (self.drv_dl, self.ntsr & 0x330) != (0x3_0000, 0x110)) {
            self.rint |= RESPONSE_CRC | COMMAND_DONE; return;
        }
        let reply = self.reply(index, arg, flags);
        let data_ok = |m: &Model| m.width == m.card.four() as u32;
        match reply {
            Reply::Silent => { assert_eq!(flags & RESPONSE, 0, "CMD{index} has no response"); self.rint |= COMMAND_DONE; }
            Reply::Timeout => self.rint |= RESPONSE_TIMEOUT | COMMAND_DONE,
            Reply::Short(r) => { assert_eq!(flags & (RESPONSE | LONG), RESPONSE, "CMD{index}: a short response"); self.resp = [r, 0, 0, 0]; self.rint |= COMMAND_DONE; }
            Reply::Crc(r) => { self.resp = [r, 0, 0, 0]; self.rint |= COMMAND_DONE | DATA_CRC; }
            Reply::Read(r, bytes) => {
                assert_eq!(flags & (DATA | WRITE | WAIT_DATA | AUTO_STOP), DATA | WAIT_DATA, "CMD{index}: a read, no auto stop");
                assert_eq!(self.bytcnt as usize, bytes.len());
                self.resp = [r, 0, 0, 0];
                self.rint |= COMMAND_DONE;
                if !data_ok(self) { self.rint |= DATA_CRC; return; }
                self.outgoing = bytes.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
                self.reading = true;
            }
            Reply::Write(r, bytes, target) => {
                assert_eq!(flags & (DATA | WRITE | WAIT_DATA | AUTO_STOP), DATA | WRITE | WAIT_DATA, "CMD{index}: a write, no auto stop");
                assert_eq!(self.bytcnt as usize, bytes);
                self.resp = [r, 0, 0, 0];
                self.rint |= COMMAND_DONE;
                if !data_ok(self) { self.rint |= DATA_CRC; return; }
                self.expected = bytes / 4; self.target = target; self.incoming.clear();
            }
        }
    }
    fn reply(&mut self, index: u8, arg: u32, flags: u32) -> Reply {
        let card = &mut self.card;
        match index {
            0 => Reply::Silent,
            5 if card.state <= State::Ready && card.deaf > 0 => { card.deaf -= 1; Reply::Timeout }
            5 if card.state <= State::Ready => {
                assert_eq!(flags & CHECK_CRC, 0, "R4 has no CRC");
                let offered = self.faults.ocr.unwrap_or(0x00FF_8000);
                let ocr = (card.count() as u32) << 28 | offered;
                if arg & 0x00FF_FFFF == 0 { return Reply::Short(ocr); }
                assert_eq!(arg & !offered, 0, "CMD5 asks only voltages the card offered");
                card.tries += 1;
                if self.faults.never_ready || card.tries < card.ready_after { return Reply::Short(ocr); }
                card.state = State::Ready;
                Reply::Short(1 << 31 | ocr)
            }
            3 if matches!(card.state, State::Ready | State::Standby) => {
                card.state = State::Standby;
                card.asked_rca += 1;
                let rca = if self.faults.zero_rca_first && card.asked_rca == 1 { 0 } else { RCA };
                Reply::Short((rca as u32) << 16)
            }
            7 if card.state == State::Standby && (arg >> 16) as u16 == RCA => { card.state = State::Command; self.busy = 2; Reply::Short(0x1E00) }
            52 if card.state == State::Command => {
                assert_ne!(flags & CHECK_CRC, 0, "R5 has a CRC");
                let (write, function, raw, address, data) = (arg >> 31 != 0, (arg >> 28 & 7) as u8, arg >> 27 & 1 != 0, arg >> 9 & 0x1_FFFF, arg as u8);
                if function != 0 && card.functions[function as usize].is_none() { return Reply::Short(card.r5(0) | 0x0200); }
                if write {
                    if function == 0 { card.f0_write(address, data) } else { card.functions[function as usize].as_mut().unwrap().write(address, data) }
                    if !raw { return Reply::Short(card.r5(0)); }
                }
                let value = if function == 0 { card.f0_read(address) } else { card.functions[function as usize].as_mut().unwrap().read(address) };
                Reply::Short(card.r5(value))
            }
            53 if card.state == State::Command => {
                let (write, function, blocks, incrementing, address, count) = (arg >> 31 != 0, (arg >> 28 & 7) as u8, arg >> 27 & 1 != 0, arg >> 26 & 1 != 0, arg >> 9 & 0x1_FFFF, arg & 0x1FF);
                if function == 0 || card.functions[function as usize].is_none() { return Reply::Short(card.r5(0) | 0x0200); }
                let bytes = if blocks {
                    assert_ne!(count, 0, "no transfer without end");
                    assert_eq!(self.blksz, card.block_size(function), "CMD53's blocks are the function's block size");
                    (count * self.blksz) as usize
                } else {
                    let n = if count == 0 { 512 } else { count };
                    assert_eq!(self.blksz, n, "byte mode: BLKSZ is the count");
                    n as usize
                };
                let r5 = card.r5(0) | self.faults.r5_extra;
                if self.faults.crc_on == Some(function) { return Reply::Crc(r5); }
                if write { return Reply::Write(r5, bytes, (function, address, incrementing)); }
                let mut out = vec![0u8; bytes];
                card.functions[function as usize].as_mut().unwrap().read_bytes(address, incrementing, &mut out);
                Reply::Read(r5, out)
            }
            _ => Reply::Timeout,
        }
    }
}

impl Bus for Model {
    fn read(&mut self, offset: usize) -> u32 {
        self.tick();
        match offset {
            GCTRL => self.gctrl,
            CLKCR => self.clkcr,
            TMOUT => self.tmout,
            WIDTH => self.width,
            BLKSZ => self.blksz,
            BYTCNT => self.bytcnt,
            CMD => {
                if self.cmd & START != 0 && self.cmd & CLOCK_ONLY != 0 {
                    if self.update_reads == 0 { self.cmd &= !START; self.latched = self.clkcr; self.rint |= COMMAND_DONE; } else { self.update_reads -= 1; }
                }
                self.cmd
            }
            CARG => self.arg,
            o if (RESP0..RESP0 + 16).contains(&o) => self.resp[(o - RESP0) / 4],
            IMASK => self.imask,
            RINT => self.rint,
            STATUS => {
                let busy = if self.busy > 0 { self.busy -= 1; true } else { false };
                (self.fifo.len() as u32) << 17 | if self.fifo.is_empty() { FIFO_EMPTY } else { 0 } | if self.fifo.len() == DEPTH { FIFO_FULL } else { 0 } | if busy { CARD_BUSY } else { 0 }
            }
            NTSR => self.ntsr,
            DMAC => self.dmac,
            IDIE => self.idie,
            THLDC => self.thldc,
            SAMP_DL => self.samp_dl,
            DRV_DL => self.drv_dl,
            FIFO => {
                let word = self.fifo.pop_front().expect("a FIFO read while it is empty");
                if self.reading && self.fifo.is_empty() && self.outgoing.is_empty() { self.reading = false; self.rint |= DATA_OVER; }
                word
            }
            _ => 0,
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        let held = self.fifo_hold > 0;
        self.fifo_hold = self.fifo_hold.saturating_sub(1);
        match offset {
            GCTRL => { if value & RESETS != 0 { self.resetting = value & RESETS; self.reset_reads = 2; } self.gctrl = value; }
            CLKCR => self.clkcr = value,
            TMOUT => self.tmout = value,
            WIDTH => self.width = value,
            BLKSZ => self.blksz = value,
            BYTCNT => self.bytcnt = value,
            CARG => self.arg = value,
            CMD => {
                self.cmd = value;
                if value & START != 0 { if value & CLOCK_ONLY != 0 { self.update_reads = 2; } else { self.execute(value); self.cmd &= !START; } }
            }
            IMASK => self.imask = value,
            RINT => self.rint &= !value,
            NTSR => self.ntsr = value,
            DMAC => self.dmac = value,
            IDIE => self.idie = value,
            THLDC => self.thldc = value,
            SAMP_DL => self.samp_dl = value,
            DRV_DL => self.drv_dl = value,
            FIFO if held => self.fifo_dropped += 1,
            FIFO => { if self.fifo.len() >= DEPTH { self.fifo_writes_while_full += 1; self.rint |= FIFO_RUN; } else { self.fifo.push_back(value); } }
            _ => {}
        }
    }
}

/// 1 µs at each reading of the clock, and the card clocks' time of the commands sent since; 10 ms at each sleep (a tick
/// on aarch64).
#[derive(Default)]
pub struct TestClock { pub now: u64, pub sleeps: u32, pub card: Rc<Cell<u64>> }
impl Clock for TestClock {
    fn now_ns(&mut self) -> u64 { self.now += 1_000 + self.card.take(); self.now }
    fn sleep(&mut self) { self.now += 10_000_000; self.sleeps += 1; }
}

pub type TestHost = Host<Model, TestClock>;

pub fn host(card: Card, faults: Faults) -> TestHost {
    let model = Model::new(card, faults);
    let clock = TestClock { card: model.elapsed.clone(), ..TestClock::default() };
    Host::new(model, clock, true)
}
