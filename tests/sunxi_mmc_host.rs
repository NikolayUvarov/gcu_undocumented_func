//! sunxi_mmc (100004-MOB-0005) against a model of the Allwinner SD/MMC controller with an SD card behind it, left as
//! U-Boot leaves them (a module clock for 50 MHz, four data lines, high speed): the card's set-up again, its command
//! sequence and the clocks each step runs at; reads and writes through the FIFO; the deadlines of a card or controller
//! that does not answer; the CSD's capacity and the CID's name; and which nodes of the boards' trees the driver serves.
//! The model is written from the SD specification and the drivers read for the task, not from the hardware: it says
//! nothing of a board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../sunxi_mmc/src/card.rs"]
mod card;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../sunxi_mmc/src/host.rs"]
mod host;
#[path = "../common/nodes.rs"]
mod nodes;
#[path = "../sunxi_mmc/src/read_check.rs"]
mod read_check;
#[path = "../libmind/src/partition.rs"]
mod partition;
#[path = "../sunxi_mmc/src/qualification.rs"]
mod qualification;

use host::*;
use std::cell::Cell;
use std::collections::VecDeque;

// The test's clock, which the card's own times follow too (each test runs in a thread of its own).
thread_local!(static NOW: Cell<u64> = const { Cell::new(0) });

const BASE_HZ: u64 = 50_000_000; // the module clock U-Boot left for high speed
const DEPTH: usize = 32; // the model's FIFO, in words
const DRAIN: usize = 8; // words the model moves between the FIFO and the card at each register read
const RCA: u16 = 0x1234;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Sdhc, SdscV1, SdscV2 }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
enum State { Idle, Ready, Ident, Stby, Tran, Data, Rcv, Prg }

#[derive(Default, Clone, Copy)]
struct Faults {
    no_card: bool,
    never_ready: bool,
    crc_at: Option<u64>,
    stuck: Option<u8>,
    busy_forever: bool,
    reset_stuck: bool,
    no_switch: bool,
    // CMD6 queries answered with group 1's function busy.
    switch_busy: u32,
    // Bits added to the R1 of every read and write.
    r1_extra: u32,
    // Error bits the next CMD13 reports once, and how many CMD13s find the card still programming.
    after_status: u32,
    programming: u32,
    // The card holds DAT0 low once in a write, after this many of its blocks, for this many ns (100005-DRV-0176).
    stall: Option<(usize, u64)>,
    zero_rca_first: bool,
    locked: bool,
    // A soft reset keeps CLKCR, NTSR, THLDC, SAMP_DL and WIDTH (else it clears them, the worse case).
    keeps_config: bool,
}

#[derive(Clone, Copy, Debug)]
struct Seen { index: u8, arg: u32, flags: u32, hz: u64, width: u32 }

enum Reply { Silent, Short(u32), Long(u128), Read(u32, Vec<u8>), Write(u32, usize, usize), Timeout, Crc, Range }

struct SdCard { kind: Kind, state: State, app: bool, tries: u32, ready_after: u32, hs_supported: bool, hs: bool, four: bool, storage: Vec<u8>, csd: u128, cid: u128, asked_rca: u32, busy_until: u64, written: usize }

struct Model {
    gctrl: u32, resetting: u32, reset_reads: u32,
    clkcr: u32, latched: u32, update_reads: u32,
    tmout: u32, width: u32, blksz: u32, bytcnt: u32, arg: u32, cmd: u32, resp: [u32; 4], rint: u32, imask: u32,
    ntsr: u32, thldc: u32, samp_dl: u32, dmac: u32, idie: u32, revision: u32, drive: u32,
    fifo: VecDeque<u32>, outgoing: VecDeque<u32>, incoming: Vec<u32>, expected: usize, write_at: usize, auto_stop: bool, reading: bool,
    busy: u32,
    card: SdCard, faults: Faults, seen: Vec<Seen>, fifo_writes_while_full: u32,
}

const NTSR_UBOOT: u32 = 1 << 31;
const THLDC_UBOOT: u32 = 512 << 16 | 4 | 1;
const SAMP_DL_UBOOT: u32 = 1 << 7;

// A CSD 2.0 of a 32 GB SDHC card: C_SIZE 0xEE7F (61056 × 512 KiB), command classes 0x5B5 (class 10 among them).
const CSD_SDHC: u128 = 0x400e_0032_5b59_0000_ee7f_7f80_0a40_4055;
// A CID: manufacturer 0x03, OEM "SD", product "SN64G", revision 8.0, serial 0x12345678, made 2022-10.
const CID: u128 = 0x0353_4453_4e36_3447_8012_3456_7801_6a01;

// `value` at bits `high` down to `low` of a 128-bit register, as the specification numbers them.
fn place(register: u128, value: u128, high: u32, low: u32) -> u128 {
    let mask = ((1u128 << (high - low + 1)) - 1) << low;
    register & !mask | (value << low) & mask
}

// A CSD 1.0: READ_BL_LEN, C_SIZE, C_SIZE_MULT, the command classes 0x5B5 (class 10 with `switch`) and write protection.
fn csd_v1(length: u128, size: u128, multiplier: u128, switch: bool) -> u128 {
    let mut csd = place(0, 0, 127, 126);
    csd = place(csd, if switch { 0x5B5 } else { 0x1B5 }, 95, 84);
    csd = place(csd, length, 83, 80);
    csd = place(csd, size, 73, 62);
    csd = place(csd, multiplier, 49, 47);
    place(csd, 1, 0, 0)
}

impl Model {
    fn new(kind: Kind, faults: Faults) -> Self {
        let csd = match kind { Kind::Sdhc => CSD_SDHC, _ => csd_v1(9, 3887, 5, kind == Kind::SdscV2) }; // the SDSC: 497664 sectors
        let sectors = card::sectors(csd).unwrap() as usize;
        // Only the first and last MiB are kept; the rest reads as zeros (see `at`).
        let card = SdCard { kind, state: State::Tran, app: false, tries: 0, ready_after: 3, hs_supported: true, hs: true, four: true, storage: vec![0; 2 * 1024 * 1024], csd, cid: CID, asked_rca: 0, busy_until: 0, written: 0 };
        let _ = sectors;
        Model {
            gctrl: BY_CPU, resetting: 0, reset_reads: 0, clkcr: CARD_CLOCK, latched: CARD_CLOCK, update_reads: 0,
            tmout: 0xFFFF_FF40, width: 1, blksz: 0x200, bytcnt: 0x200, arg: 0, cmd: 0, resp: [0; 4], rint: 0, imask: 0,
            ntsr: NTSR_UBOOT, thldc: THLDC_UBOOT, samp_dl: SAMP_DL_UBOOT, dmac: 0, idie: 0, revision: 0, drive: 0,
            fifo: VecDeque::new(), outgoing: VecDeque::new(), incoming: Vec::new(), expected: 0, write_at: 0, auto_stop: false, reading: false,
            busy: 0, card, faults, seen: Vec::new(), fifo_writes_while_full: 0,
        }
    }
    fn sectors(&self) -> u64 { card::sectors(self.card.csd).unwrap() }
    // Where sector `lba` is kept: the first MiB, or the last.
    fn at(&self, lba: u64) -> usize {
        let last = self.sectors() - 2048;
        if lba < 2048 { lba as usize * 512 } else { assert!(lba >= last, "sector {lba} is not kept by the model"); (1 << 20) + (lba - last) as usize * 512 }
    }
    fn hz(&self) -> u64 { let d = (self.latched & DIVIDER) as u64; if self.revision == V5P3X_VERSION { 24_000_000 / (2 * (d + 1)) } else if d == 0 { BASE_HZ } else { BASE_HZ / (2 * d) } }
    fn r1(&self) -> u32 { (self.card.state as u32) << 9 | 1 << 8 | if self.card.app { 1 << 5 } else { 0 } }

    // The card and the controller move on at each read of a register.
    fn tick(&mut self) {
        if self.gctrl & RESETS != 0 && !self.faults.reset_stuck {
            if self.reset_reads == 0 { self.finish_reset(); } else { self.reset_reads -= 1; }
        }
        if self.reading {
            while self.fifo.len() < DEPTH { match self.outgoing.pop_front() { Some(w) => self.fifo.push_back(w), None => break } }
        }
        if self.expected > 0 {
            for _ in 0..DRAIN {
                if let Some((blocks, ns)) = self.faults.stall { if self.incoming.len() == blocks * 128 { self.faults.stall = None; self.card.busy_until = NOW.with(Cell::get) + ns; } }
                if self.stalled() { return; }
                match self.fifo.pop_front() { Some(w) => self.incoming.push(w), None => break }
                self.store();
            }
            if self.incoming.len() == self.expected { self.commit(); }
        }
    }
    fn finish_reset(&mut self) {
        let soft = self.resetting & SOFT_RESET != 0;
        self.gctrl &= !RESETS;
        self.fifo.clear(); self.outgoing.clear(); self.incoming.clear(); self.expected = 0; self.reading = false;
        if soft {
            self.rint = 0;
            if !self.faults.keeps_config { self.clkcr = 0; self.ntsr = 0; self.thldc = 0; self.samp_dl = 0; self.drive = 0; self.width = 0; self.latched = 0; }
        }
    }
    fn stalled(&self) -> bool { NOW.with(Cell::get) < self.card.busy_until }
    // Each whole block goes into the card as it comes.
    fn store(&mut self) {
        if self.incoming.len() % 128 != 0 { return; }
        let from = self.incoming.len() - 128;
        let bytes: Vec<u8> = self.incoming[from..].iter().flat_map(|w| w.to_le_bytes()).collect();
        let at = self.write_at + from * 4;
        self.card.storage[at..at + 512].copy_from_slice(&bytes);
        self.card.written += 1;
    }
    fn commit(&mut self) {
        self.expected = 0; self.incoming.clear();
        self.rint |= DATA_OVER | if self.auto_stop { AUTO_DONE } else { 0 };
        self.card.state = State::Prg; self.busy = 5;
    }
    fn execute(&mut self, flags: u32) {
        let index = (flags & 0x3F) as u8;
        let arg = self.arg;
        if self.latched & CARD_CLOCK == 0 || self.faults.no_card {
            self.rint |= if flags & RESPONSE == 0 { COMMAND_DONE } else { RESPONSE_TIMEOUT | COMMAND_DONE };
            return;
        }
        self.seen.push(Seen { index, arg, flags, hz: self.hz(), width: self.width });
        if self.faults.stuck == Some(index) { return; }
        let app = std::mem::take(&mut self.card.app);
        // Identification is at 400 kHz or less: a card asked faster does not answer.
        if self.card.state <= State::Ident && index != 0 && self.hz() > 400_000 { self.rint |= RESPONSE_TIMEOUT | COMMAND_DONE; return; }
        let reply = self.reply(app, index, arg, flags);
        let data_ok = |m: &Model| m.width == m.card.four as u32 && (m.card.hs || m.hz() <= 25_000_000);
        match reply {
            Reply::Silent => { assert_eq!(flags & RESPONSE, 0, "CMD{index} has no response"); self.rint |= COMMAND_DONE; }
            Reply::Timeout => self.rint |= RESPONSE_TIMEOUT | COMMAND_DONE,
            Reply::Short(r) => { assert_eq!(flags & (RESPONSE | LONG), RESPONSE, "CMD{index}: a short response"); self.resp = [r, 0, 0, 0]; self.rint |= COMMAND_DONE; }
            Reply::Long(v) => {
                assert_eq!(flags & (RESPONSE | LONG | CHECK_CRC), RESPONSE | LONG | CHECK_CRC, "CMD{index}: a long response");
                self.resp = [v as u32, (v >> 32) as u32, (v >> 64) as u32, (v >> 96) as u32];
                self.rint |= COMMAND_DONE;
            }
            Reply::Read(r, bytes) => {
                assert_eq!(flags & (DATA | WRITE | WAIT_DATA), DATA | WAIT_DATA, "CMD{index}: a read");
                assert_eq!(self.bytcnt as usize, bytes.len());
                assert_eq!(self.gctrl & BY_CPU, BY_CPU, "the FIFO is the CPU's");
                self.resp = [r, 0, 0, 0];
                self.rint |= COMMAND_DONE;
                if !data_ok(self) { self.rint |= DATA_CRC; return; }
                self.outgoing = bytes.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
                self.auto_stop = flags & AUTO_STOP != 0;
                self.reading = true;
                self.card.state = State::Data;
            }
            Reply::Write(r, at, bytes) => {
                assert_eq!(flags & (DATA | WRITE | WAIT_DATA), DATA | WRITE | WAIT_DATA, "CMD{index}: a write");
                assert_eq!(self.bytcnt as usize, bytes);
                self.resp = [r, 0, 0, 0];
                self.rint |= COMMAND_DONE;
                if !data_ok(self) { self.rint |= DATA_CRC; return; }
                self.expected = bytes / 4; self.write_at = at; self.incoming.clear();
                self.auto_stop = flags & AUTO_STOP != 0;
                self.card.state = State::Rcv; self.card.written = 0;
            }
            Reply::Crc => { self.resp = [self.r1(), 0, 0, 0]; self.rint |= COMMAND_DONE | DATA_CRC; self.card.state = State::Data; }
            Reply::Range => { self.resp = [self.r1() | 1 << 31, 0, 0, 0]; self.rint |= COMMAND_DONE | DATA_TIMEOUT; }
        }
    }
    fn reply(&mut self, app: bool, index: u8, arg: u32, flags: u32) -> Reply {
        let addressed = (arg >> 16) as u16 == RCA;
        let state = self.card.state;
        match (app, index) {
            (_, 0) => {
                assert_ne!(flags & INIT_SEQUENCE, 0, "CMD0 sends the 80 clocks first");
                let card = &mut self.card;
                (card.state, card.four, card.hs, card.tries) = (State::Idle, false, false, 0);
                Reply::Silent
            }
            (false, 8) if self.card.kind != Kind::SdscV1 && state == State::Idle => { assert_ne!(flags & CHECK_CRC, 0); Reply::Short(arg & 0xFFF) }
            (false, 55) if state < State::Stby || addressed => { self.card.app = true; Reply::Short(self.r1()) }
            (true, 41) if matches!(state, State::Idle | State::Ready) => {
                assert_eq!(flags & CHECK_CRC, 0, "R3 has no CRC");
                let hcs = arg & 1 << 30 != 0;
                if self.card.kind == Kind::SdscV1 { assert!(!hcs, "no HCS to an SD 1.x card"); }
                assert_eq!(arg & 0x00FF_8000, card::OCR_VOLTAGES);
                self.card.tries += 1;
                let never = self.faults.never_ready || (self.card.kind == Kind::Sdhc && !hcs);
                if never || self.card.tries < self.card.ready_after { return Reply::Short(0x00FF_8000); }
                self.card.state = State::Ready;
                Reply::Short(0x80FF_8000 | if self.card.kind == Kind::Sdhc { 1 << 30 } else { 0 })
            }
            (false, 2) if state == State::Ready => { self.card.state = State::Ident; Reply::Long(self.card.cid) }
            (false, 3) if matches!(state, State::Ident | State::Stby) => {
                self.card.state = State::Stby;
                self.card.asked_rca += 1;
                let rca = if self.faults.zero_rca_first && self.card.asked_rca == 1 { 0 } else { RCA };
                Reply::Short((rca as u32) << 16 | (State::Stby as u32) << 9)
            }
            (false, 9) if state == State::Stby && addressed => Reply::Long(self.card.csd),
            (false, 7) if state == State::Stby && addressed => {
                let r = self.r1() | if self.faults.locked { 1 << 25 } else { 0 };
                self.card.state = State::Tran; self.busy = 2;
                Reply::Short(r)
            }
            (true, 6) if state == State::Tran => { self.card.four = arg & 3 == 2; Reply::Short(self.r1()) }
            (false, 16) if state == State::Tran => { assert_eq!(arg, 512); Reply::Short(self.r1()) }
            (false, 6) if state == State::Tran && !self.faults.no_switch => {
                assert_eq!((self.blksz, self.bytcnt), (64, 64), "CMD6's status is 64 bytes");
                let mut status = vec![0u8; 64];
                status[13] = if self.card.hs_supported { 0x03 } else { 0x01 };
                let picked = if self.card.hs_supported { 1 } else { 0 };
                status[16] = picked;
                if arg >> 31 == 0 && self.faults.switch_busy > 0 { self.faults.switch_busy -= 1; status[29] = 0x02; }
                if arg >> 31 == 1 && self.card.hs_supported { self.card.hs = true; }
                Reply::Read(self.r1(), status)
            }
            (false, 17 | 18 | 24 | 25) if state == State::Tran => {
                assert_eq!(self.blksz, 512);
                let lba = if self.card.kind == Kind::Sdhc { arg as u64 } else { assert_eq!(arg % 512, 0, "SDSC by bytes"); arg as u64 / 512 };
                let blocks = (self.bytcnt / 512) as u64;
                let several = matches!(index, 18 | 25);
                assert_eq!(flags & AUTO_STOP != 0, several, "CMD{index}: the controller's CMD12 after several blocks only");
                if !several { assert_eq!(blocks, 1); }
                if lba + blocks > self.sectors() { return Reply::Range; }
                if index <= 18 {
                    if self.faults.crc_at.is_some_and(|bad| (lba..lba + blocks).contains(&bad)) { return Reply::Crc; }
                    let at = self.at(lba);
                    return Reply::Read(self.r1() | self.faults.r1_extra, self.card.storage[at..at + blocks as usize * 512].to_vec());
                }
                Reply::Write(self.r1() | self.faults.r1_extra, self.at(lba), blocks as usize * 512)
            }
            (false, 12) => {
                assert_ne!(flags & STOP_ABORT, 0, "CMD12 by hand is a stop");
                self.card.state = if self.stalled() { State::Prg } else { State::Tran }; self.busy = 2;
                Reply::Short(self.r1())
            }
            (true, 22) if state == State::Tran => { assert_eq!((self.blksz, self.bytcnt), (4, 4)); Reply::Read(self.r1(), (self.card.written as u32).to_be_bytes().to_vec()) }
            (false, 13) if addressed => {
                if !self.stalled() && self.card.state == State::Prg { self.card.state = State::Tran; }
                let programming = self.faults.programming > 0 || self.stalled();
                self.faults.programming = self.faults.programming.saturating_sub(1);
                Reply::Short(if programming { (State::Prg as u32) << 9 } else { self.r1() } | std::mem::take(&mut self.faults.after_status))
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
                let busy = match self.card.state {
                    State::Prg if self.faults.busy_forever => true,
                    _ if self.stalled() => true,
                    _ if self.busy > 0 => { self.busy -= 1; if self.busy == 0 && self.card.state == State::Prg { self.card.state = State::Tran; } true }
                    _ => false,
                };
                (self.fifo.len() as u32) << 17 | if self.fifo.is_empty() { FIFO_EMPTY } else { 0 } | if self.fifo.len() == DEPTH { FIFO_FULL } else { 0 } | if busy { CARD_BUSY } else { 0 }
            }
            NTSR => self.ntsr,
            DMAC => self.dmac,
            IDIE => self.idie,
            THLDC => self.thldc,
            SAMP_DL => self.samp_dl,
            DRV_DL => self.drive,
            VERSION => self.revision,
            FIFO => {
                let word = self.fifo.pop_front().expect("a FIFO read while it is empty");
                if self.reading && self.fifo.is_empty() && self.outgoing.is_empty() {
                    self.reading = false;
                    self.rint |= DATA_OVER | if self.auto_stop { AUTO_DONE } else { 0 };
                    self.card.state = State::Tran;
                }
                word
            }
            _ => 0,
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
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
                if value & START != 0 {
                    if value & CLOCK_ONLY != 0 { self.update_reads = 2; } else { self.execute(value); self.cmd &= !START; }
                }
            }
            IMASK => self.imask = value,
            RINT => self.rint &= !value,
            NTSR => self.ntsr = value,
            DMAC => self.dmac = value,
            IDIE => self.idie = value,
            THLDC => self.thldc = value,
            SAMP_DL => self.samp_dl = value,
            DRV_DL => self.drive = value,
            FIFO => { if self.fifo.len() >= DEPTH { self.fifo_writes_while_full += 1; self.rint |= FIFO_RUN; } else { self.fifo.push_back(value); } }
            _ => {}
        }
    }
}

/// 1 µs at each reading of the clock, 10 ms at each sleep (a tick on aarch64).
#[derive(Default)]
struct TestClock { now: u64, sleeps: u32 }
impl Clock for TestClock {
    fn now_ns(&mut self) -> u64 { self.now += 1_000; NOW.with(|now| now.set(self.now)); self.now }
    fn sleep(&mut self) { self.now += 10_000_000; NOW.with(|now| now.set(self.now)); self.sleeps += 1; }
}

type TestHost = Host<Model, TestClock>;

fn host(kind: Kind, faults: Faults) -> TestHost { Host::new(Model::new(kind, faults), TestClock::default(), true) }

fn ready(kind: Kind, faults: Faults) -> (TestHost, card::Card) {
    let mut host = host(kind, faults);
    let card = card::init(&mut host).expect("the card set up");
    (host, card)
}

fn indices(seen: &[Seen]) -> Vec<u8> { seen.iter().map(|s| s.index).collect() }

#[test]
fn an_sdhc_card_is_set_up_again_as_u_boot_left_the_slot() {
    let (host, card) = ready(Kind::Sdhc, Faults::default());
    let model = &host.bus;
    // CMD0, CMD8, ACMD41 until ready (three tries), CMD2, CMD3, CMD9, CMD7, ACMD6, CMD16, CMD6 twice.
    assert_eq!(indices(&model.seen), [0, 8, 55, 41, 55, 41, 55, 41, 2, 3, 9, 7, 55, 6, 16, 6, 6]);
    assert_eq!(model.seen[1].arg, card::IF_COND);
    assert_eq!(model.seen[3].arg, card::OCR_VOLTAGES | card::OCR_CCS);
    assert_eq!(model.seen[12].arg, (RCA as u32) << 16);
    assert_eq!((model.seen[13].arg, model.seen[15].arg, model.seen[16].arg), (2, card::SWITCH_QUERY, card::SWITCH_SET));
    // Identified at 400 kHz or less; CMD6 at default speed, on four lines; then U-Boot's clock, undivided.
    assert!(model.seen[..=11].iter().all(|s| s.hz <= 400_000 && s.hz >= 100_000), "{:?}", &model.seen[..12]);
    assert!(model.seen[15..].iter().all(|s| s.hz <= 25_000_000 && s.width == 1));
    assert_eq!((model.latched & (DIVIDER | CARD_CLOCK), model.width), (CARD_CLOCK, 1));
    assert_eq!(card, card::Card { rca: RCA, blocks: true, version2: true, sectors: 61056 * 1024, cid: CID, csd: CSD_SDHC, four_bit: true, high_speed: true, protected: false });
    assert_eq!(host.bus.clkcr & DIVIDER, 0, "U-Boot's divider at high speed");
    assert_eq!(card::family(&card), "SDHC");
    // What U-Boot left, written back after the controller's reset cleared it; no DMA, no interrupt.
    assert_eq!((model.ntsr, model.thldc, model.samp_dl), (NTSR_UBOOT, THLDC_UBOOT, SAMP_DL_UBOOT));
    assert_eq!((model.dmac, model.idie, model.imask, model.tmout), (0, 0, 0, 0xFFFF_FFFF));
    assert_eq!(model.gctrl & (BY_CPU | DMA_ENABLE | INT_ENABLE), BY_CPU);
    assert_eq!(host.kept(), Kept { clkcr: CARD_CLOCK, width: 1, ntsr: NTSR_UBOOT, thldc: THLDC_UBOOT, samp_dl: SAMP_DL_UBOOT });
}

#[test]
fn a_reset_that_keeps_the_registers_changes_nothing() {
    let (host, card) = ready(Kind::Sdhc, Faults { keeps_config: true, ..Faults::default() });
    assert!(card.high_speed && card.four_bit);
    assert_eq!((host.bus.ntsr, host.bus.thldc, host.bus.samp_dl), (NTSR_UBOOT, THLDC_UBOOT, SAMP_DL_UBOOT));
}

#[test]
fn sectors_are_written_and_read_back() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    let data: Vec<u8> = (0..128 * 512).map(|i| (i * 7 + i / 512) as u8).collect();
    card::write(&mut host, &card, 100, 128, &data).expect("128 sectors written");
    card::write(&mut host, &card, 99, 1, &data[..512]).expect("one sector written");
    let seen = &host.bus.seen;
    assert_eq!(indices(&seen[seen.len() - 4..]), [25, 13, 24, 13], "each write ends with the card's status (100005-DRV-0162)");
    let (several, one) = (&seen[seen.len() - 4], &seen[seen.len() - 2]);
    assert_eq!((several.index, several.arg, several.flags & AUTO_STOP != 0), (25, 100, true));
    assert_eq!((one.index, one.arg, one.flags & AUTO_STOP), (24, 99, 0));
    assert_eq!(host.bus.fifo_writes_while_full, 0, "never written while the FIFO is full");
    assert_eq!(&host.bus.card.storage[100 * 512..228 * 512], &data[..]);
    let mut out = vec![0u8; 128 * 512];
    card::read(&mut host, &card, 100, 128, &mut out).expect("128 sectors read");
    assert_eq!(out, data);
    let mut one = [0u8; 512];
    card::read(&mut host, &card, 99, 1, &mut one).expect("one sector read");
    assert_eq!(&one[..], &data[..512]);
    let last = host.bus.seen.iter().rev().take(2).map(|s| (s.index, s.arg)).collect::<Vec<_>>();
    assert_eq!(last, [(17, 99), (18, 100)]);
    // The card's last sector, and none past it.
    let end = card.sectors - 1;
    card::write(&mut host, &card, end, 1, &data[..512]).unwrap();
    card::read(&mut host, &card, end, 1, &mut one).unwrap();
    assert_eq!(&one[..], &data[..512]);
    let before = host.bus.seen.len();
    assert_eq!(card::read(&mut host, &card, end, 2, &mut out), Err(card::Error::Range));
    assert_eq!(card::write(&mut host, &card, card.sectors, 1, &data), Err(card::Error::Range));
    assert_eq!(host.bus.seen.len(), before, "nothing past the card reaches it");
}

#[test]
fn an_sd_1_card_is_addressed_by_bytes_and_stays_at_default_speed() {
    let (mut host, card) = ready(Kind::SdscV1, Faults::default());
    assert_eq!(indices(&host.bus.seen), [0, 8, 55, 41, 55, 41, 55, 41, 2, 3, 9, 7, 55, 6, 16]);
    assert_eq!(host.bus.seen[3].arg, card::OCR_VOLTAGES, "no HCS after no answer to CMD8");
    assert!(!card.version2 && !card.blocks && !card.high_speed);
    // Half U-Boot's clock: 25 MHz, the default speed's highest.
    assert_eq!((host.bus.clkcr & DIVIDER, host.bus.hz()), (1, 25_000_000));
    assert_eq!(card.sectors, 497_664);
    assert_eq!(card::family(&card), "SDSC");
    let data = vec![0x5Au8; 1024];
    card::write(&mut host, &card, 3, 2, &data).unwrap();
    let mut out = vec![0u8; 1024];
    card::read(&mut host, &card, 3, 2, &mut out).unwrap();
    assert_eq!(out, data);
    assert_eq!(host.bus.seen.iter().rev().filter(|s| s.index != 13).take(2).map(|s| (s.index, s.arg)).collect::<Vec<_>>(), [(18, 1536), (25, 1536)]);
}

#[test]
fn a_card_without_high_speed_or_a_failed_switch_runs_at_half_u_boots_clock() {
    let mut model = Model::new(Kind::SdscV2, Faults::default());
    model.card.hs_supported = false;
    let mut host = Host::new(model, TestClock::default(), true);
    let card = card::init(&mut host).unwrap();
    assert_eq!(indices(&host.bus.seen)[14..], [16, 6], "the query only");
    assert!(!card.high_speed && card.version2 && !card.blocks);
    assert_eq!(host.bus.clkcr & DIVIDER, 1);
    // A card whose CMD6 never answers: the controller recovers, the card is read at default speed.
    let (mut host, card) = ready(Kind::Sdhc, Faults { no_switch: true, ..Faults::default() });
    assert_eq!((card.high_speed, host.bus.clkcr & DIVIDER), (false, 1));
    let mut out = vec![0u8; 4096];
    card::read(&mut host, &card, 0, 8, &mut out).expect("read after the failed switch");
}

#[test]
fn a_busy_switch_is_asked_again() {
    let (host, card) = ready(Kind::Sdhc, Faults { switch_busy: 2, ..Faults::default() });
    assert!(card.high_speed);
    let seen = &host.bus.seen;
    assert_eq!(seen[seen.len() - 4..].iter().map(|s| (s.index, s.arg)).collect::<Vec<_>>(), [(6, card::SWITCH_QUERY), (6, card::SWITCH_QUERY), (6, card::SWITCH_QUERY), (6, card::SWITCH_SET)]);
}

#[test]
fn u_boots_single_data_line_is_kept() {
    let mut model = Model::new(Kind::Sdhc, Faults::default());
    model.width = 0;
    let mut host = Host::new(model, TestClock::default(), true);
    let card = card::init(&mut host).unwrap();
    assert!(!card.four_bit);
    assert!(!indices(&host.bus.seen).windows(2).any(|w| w == [55, 6]), "no ACMD6");
    assert_eq!(host.bus.width, 0);
    let mut out = vec![0u8; 512];
    card::read(&mut host, &card, 0, 1, &mut out).unwrap();
}

#[test]
fn an_rca_of_zero_is_asked_again() {
    let (host, card) = ready(Kind::Sdhc, Faults { zero_rca_first: true, ..Faults::default() });
    assert_eq!(card.rca, RCA);
    assert_eq!(indices(&host.bus.seen)[8..11], [2, 3, 3]);
}

#[test]
fn an_empty_slot_fails_at_once() {
    let mut host = host(Kind::Sdhc, Faults { no_card: true, ..Faults::default() });
    match card::init(&mut host) {
        Err(card::Failure::Fault(card::Step::Ready, fault)) => assert!(fault.no_answer() && fault.index == 55, "{fault:?}"),
        other => panic!("{other:?}"),
    }
    assert!(host.clock.now < 100_000_000, "{} ns", host.clock.now);
}

#[test]
fn a_card_never_ready_fails_at_the_deadline() {
    let mut host = host(Kind::Sdhc, Faults { never_ready: true, ..Faults::default() });
    let start = host.clock.now;
    assert_eq!(card::init(&mut host), Err(card::Failure::NotReady(0x00FF_8000)));
    let took = host.clock.now - start;
    assert!(took >= card::READY_NS && took < card::READY_NS + 100_000_000, "{took} ns");
}

#[test]
fn a_locked_card_is_refused() {
    let mut host = host(Kind::Sdhc, Faults { locked: true, ..Faults::default() });
    assert!(matches!(card::init(&mut host), Err(card::Failure::Locked(status)) if status & card::R1_LOCKED != 0));
}

#[test]
fn a_controller_whose_reset_never_ends_fails_the_start() {
    let mut host = host(Kind::Sdhc, Faults { reset_stuck: true, ..Faults::default() });
    match card::init(&mut host) {
        Err(card::Failure::Fault(card::Step::Start, fault)) => assert_eq!(fault.what, What::Deadline(Stage::Reset)),
        other => panic!("{other:?}"),
    }
    assert!(host.clock.now >= RESET_NS && host.clock.now < RESET_NS + 20_000_000, "{} ns", host.clock.now);
}

#[test]
fn a_command_that_never_ends_fails_at_its_deadline_and_the_next_one_works() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    host.bus.faults.stuck = Some(17);
    let start = host.clock.now;
    let mut out = vec![0u8; 512];
    match card::read(&mut host, &card, 5, 1, &mut out) {
        Err(card::Error::Fault(fault)) => assert_eq!((fault.what, fault.index, fault.arg), (What::Deadline(Stage::Data), 17, 5)),
        other => panic!("{other:?}"),
    }
    let took = host.clock.now - start;
    let limit = DATA_NS + BLOCK_NS;
    assert!(took >= limit && took < limit + 20_000_000 + CLOCK_NS, "{took} ns");
    // It slept while it waited, rather than spinning the whole time.
    assert!(host.clock.sleeps as u64 >= (limit - SPIN_NS) / 10_000_000 / 2, "{} sleeps", host.clock.sleeps);
    // The controller was reset with its clock as before; a read of two sectors (CMD18) goes through.
    let mut two = vec![0u8; 1024];
    card::read(&mut host, &card, 5, 2, &mut two).expect("the next read");
    assert_eq!(host.bus.latched & (DIVIDER | CARD_CLOCK), CARD_CLOCK);
}

#[test]
fn a_data_crc_error_is_a_failure_and_the_card_is_stopped() {
    let (mut host, card) = ready(Kind::Sdhc, Faults { crc_at: Some(40), ..Faults::default() });
    let mut out = vec![0u8; 16 * 512];
    match card::read(&mut host, &card, 32, 16, &mut out) {
        Err(card::Error::Fault(fault)) => { assert_eq!((fault.what, fault.index), (What::Errors, 18)); assert_ne!(fault.rint & DATA_CRC, 0); }
        other => panic!("{other:?}"),
    }
    assert_eq!(indices(&host.bus.seen).last(), Some(&12), "CMD12 after the failed CMD18");
    assert_eq!(host.bus.card.state, State::Tran);
    card::read(&mut host, &card, 0, 16, &mut out).expect("sectors without the error");
    let one = card::read(&mut host, &card, 40, 1, &mut out[..512]);
    assert!(matches!(one, Err(card::Error::Fault(f)) if f.index == 17));
    assert_ne!(indices(&host.bus.seen).last(), Some(&12), "no CMD12 after a single block");
}

#[test]
fn a_write_that_stays_busy_fails_at_the_busy_deadline() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    host.bus.faults.busy_forever = true;
    let start = host.clock.now;
    match card::write(&mut host, &card, 7, 1, &[1u8; 512]) {
        Err(card::Error::Fault(fault)) => assert_eq!((fault.what, fault.index), (What::Deadline(Stage::Busy), 24)),
        other => panic!("{other:?}"),
    }
    let took = host.clock.now - start;
    assert!(took >= WRITE_NS && took < WRITE_NS + 20_000_000 + CLOCK_NS, "{took} ns");
}

// 100005-DRV-0176: DAT0 low for seconds between two blocks of a write.
#[test]
fn a_card_busy_for_seconds_inside_a_write_finishes_it() {
    let data: Vec<u8> = (0..32 * 512).map(|k| (k * 7 + k / 512) as u8).collect();
    for (seconds, after) in [(1, 16), (3, 1), (3, 16), (9, 31)] {
        let (mut host, card) = ready(Kind::Sdhc, Faults { stall: Some((after, seconds * 1_000_000_000)), ..Faults::default() });
        let (from, start) = (host.bus.seen.len(), host.clock.now);
        card::write(&mut host, &card, 64, 32, &data).unwrap_or_else(|e| panic!("{seconds} s after {after} blocks: {e:?}"));
        assert!(host.clock.now - start >= seconds * 1_000_000_000);
        assert!(host.bus.card.storage[64 * 512..96 * 512] == data);
        assert_eq!(indices(&host.bus.seen[from..]), [25, 13]);
    }
}

#[test]
fn a_write_past_its_deadline_says_how_far_it_came_and_leaves_the_card_ready() {
    let data: Vec<u8> = (0..32 * 512).map(|k| (k * 5 + k / 512 + 1) as u8).collect();
    let limit = WRITE_NS + 32 * BLOCK_NS;
    let (mut host, card) = ready(Kind::Sdhc, Faults { stall: Some((16, limit + 1_000_000_000)), ..Faults::default() });
    let (from, start) = (host.bus.seen.len(), host.clock.now);
    let Err(card::Error::Fault(fault)) = card::write(&mut host, &card, 64, 32, &data) else { panic!("the write ends late") };
    assert_eq!((fault.what, fault.index, fault.limit_ns), (What::Deadline(Stage::Data), 25, limit));
    assert_eq!(fault.moved, Moved { asked: 32, handed: 16, left: None, stop: Some(Ok(0x0E00 | 1 << 8)) }, "the FIFO holds a quarter of a block");
    assert_eq!(card::after_failed_write(&mut host, &card), card::After::Ready(Some(16)));
    assert!(host.clock.now - start < limit + 2 * BUSY_NS + CLOCK_NS);
    assert_eq!(indices(&host.bus.seen[from..]), [25, 12, 13, 55, 22]);
    card::write(&mut host, &card, 64, 32, &data).expect("the next write");
    assert!(host.bus.card.storage[64 * 512..96 * 512] == data);
}

#[test]
fn an_error_in_the_cards_status_fails_the_request_but_not_out_of_range() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    let mut out = vec![0u8; 4 * 512];
    // OUT_OF_RANGE, which a card may say after several blocks to its last: the data came, the read is done.
    host.bus.faults.r1_extra = 1 << 31;
    card::read(&mut host, &card, card.sectors - 4, 4, &mut out).expect("the last four sectors");
    // An address error is a failure, named by its command.
    host.bus.faults.r1_extra = 1 << 30;
    match card::write(&mut host, &card, 8, 4, &out) {
        Err(card::Error::Fault(fault)) => assert_eq!((fault.what, fault.index, fault.arg, fault.response & 1 << 30 != 0), (What::Status, 25, 8, true)),
        other => panic!("{other:?}"),
    }
    host.bus.faults.r1_extra = 0;
}

// 100005-DRV-0162: the controller sends CMD12 itself and its status is not known, so CMD13 judges the write.
#[test]
fn an_error_the_card_reports_after_a_write_fails_it() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    let data = vec![0x44u8; 4 * 512];
    for (count, command) in [(4, 25), (1, 24)] {
        for bit in [1 << 19, 1 << 20, 1 << 21, 1 << 26] {
            host.bus.faults.after_status = bit;
            match card::write(&mut host, &card, 8, count, &data) {
                Err(card::Error::Fault(f)) => assert_eq!((f.what, f.index, f.arg, f.response & card::R1_ERRORS), (What::Status, 13, (RCA as u32) << 16, bit)),
                other => panic!("{other:?}"),
            }
            assert_eq!(indices(&host.bus.seen).into_iter().rev().take(2).collect::<Vec<_>>(), [13, command]);
            card::write(&mut host, &card, 8, count, &data).expect("the next write");
        }
    }
    host.bus.faults.after_status = 1 << 31;
    card::write(&mut host, &card, card.sectors - 4, 4, &data).expect("OUT_OF_RANGE at the card's end is none");
    // Still programming when DAT0 is free: asked again, and an error said meanwhile is kept.
    (host.bus.faults.programming, host.bus.faults.after_status) = (3, 1 << 21);
    let from = host.bus.seen.len();
    assert!(matches!(card::write(&mut host, &card, 8, 1, &data), Err(card::Error::Fault(f)) if f.index == 13 && f.response & 1 << 21 != 0));
    assert_eq!(indices(&host.bus.seen[from..]), [24, 13, 13, 13, 13]);
}

// RESP1 is handed on for the log after a write of several blocks alone, and fails nothing.
#[test]
fn the_word_after_the_controllers_own_stop_is_only_told() {
    use card::Slot;
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    let data = vec![0x55u8; 4 * 512];
    card::write(&mut host, &card, 8, 1, &data).unwrap();
    assert_eq!(Slot::stop_word(&mut host), None);
    card::write(&mut host, &card, 8, 4, &data).unwrap();
    assert_eq!((Slot::stop_word(&mut host), Slot::stop_word(&mut host)), (Some(0), None), "the model keeps 0 there");
}

#[test]
fn a_read_the_card_refuses_fails() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    // The model answers a read past its end with OUT_OF_RANGE and a data timeout, as a card that refuses the address.
    let mut model_card = card;
    model_card.sectors += 16;
    let mut out = vec![0u8; 512];
    match card::read(&mut host, &model_card, card.sectors, 1, &mut out) {
        Err(card::Error::Fault(fault)) => assert_ne!(fault.rint & DATA_TIMEOUT, 0),
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_kind_of_failure_is_said_once() {
    let fault = |what, rint| Fault { rint, raw: rint, ..Fault::told(what, 17, 0, 0) };
    let mut said = Said::default();
    assert!(said.first(&fault(What::Errors, DATA_CRC | COMMAND_DONE)));
    assert!(!said.first(&fault(What::Errors, DATA_CRC)));
    assert!(said.first(&fault(What::Errors, DATA_CRC | RESPONSE_TIMEOUT)), "a new bit is a new kind");
    assert!(said.first(&fault(What::Deadline(Stage::Busy), 0)));
    assert!(!said.first(&fault(What::Deadline(Stage::Busy), 0)));
    assert!(said.first(&fault(What::Deadline(Stage::Data), 0)));
    assert!(said.first(&fault(What::Status, 0)));
    assert!(!said.first(&fault(What::Status, 0)));
    // The status after a transfer is told apart: CMD12's, CMD13's.
    for index in [12, 13] { assert!(said.first(&Fault { index, ..fault(What::Status, 0) })); assert!(!said.first(&Fault { index, ..fault(What::Status, 0) })); }
}

#[test]
fn a_wait_spins_then_sleeps_and_ends_at_its_limit() {
    let mut clock = TestClock::default();
    let mut wait = Wait::new(&mut clock, 50_000_000);
    let mut polls = 0u64;
    while !wait.over(&mut clock) { polls += 1; }
    assert!(clock.now >= 50_000_000 && clock.now < 61_000_000, "{}", clock.now);
    // About 2 ms of readings (2000 of 64 polls), then sleeps of 10 ms.
    assert!(polls > 64 * 1900 && clock.sleeps >= 4 && clock.sleeps <= 5, "{polls} polls, {} sleeps", clock.sleeps);
    // Progress starts the spin again.
    let mut clock = TestClock::default();
    let mut wait = Wait::new(&mut clock, 1_000_000_000);
    for _ in 0..20 { for _ in 0..64 * 1500 { assert!(!wait.over(&mut clock)); } wait.moved(); }
    assert_eq!(clock.sleeps, 0);
}

#[test]
fn the_csd_gives_the_capacity() {
    assert_eq!(card::sectors(CSD_SDHC), Some(61056 * 1024));
    assert!(card::switches(CSD_SDHC) && !card::write_protected(CSD_SDHC));
    // CSD 1.0: (C_SIZE + 1) × 2^(C_SIZE_MULT + 2) blocks of 2^READ_BL_LEN bytes; 2 GB and 4 GB cards use 1024 and 2048.
    assert_eq!(card::sectors(csd_v1(9, 3887, 5, false)), Some(3888 * 128));
    assert_eq!(card::sectors(csd_v1(10, 4095, 7, false)), Some(4096 * 512 * 2));
    assert_eq!(card::sectors(csd_v1(11, 4095, 7, false)), Some(4096 * 512 * 4));
    assert_eq!(card::sectors(csd_v1(12, 4095, 7, false)), None, "no READ_BL_LEN past 11");
    assert!(!card::switches(csd_v1(9, 1, 1, false)) && card::switches(csd_v1(9, 1, 1, true)));
    // CSD 2.0's largest, 2 TiB less 512 KiB; SDUC's CSD 3.0 is not sized.
    assert_eq!(card::sectors(place(1u128 << 126, 0x3F_FFFF, 69, 48)), Some(0x40_0000 * 1024));
    assert_eq!(card::sectors(2u128 << 126), None);
    assert!(card::write_protected(place(CSD_SDHC, 1, 13, 13)) && card::write_protected(place(CSD_SDHC, 1, 12, 12)));
}

#[test]
fn an_sduc_card_is_refused() {
    let mut model = Model::new(Kind::Sdhc, Faults::default());
    model.card.csd = place(CSD_SDHC, 2, 127, 126);
    let mut host = Host::new(model, TestClock::default(), true);
    assert!(matches!(card::init(&mut host), Err(card::Failure::Capacity(_))));
}

#[test]
fn the_cid_names_the_card() {
    let (name, maker, oem) = card::product(CID);
    assert_eq!((&name, maker, &oem), (b"SN64G", 0x03, b"SD"));
    let words = [CID as u32, (CID >> 32) as u32, (CID >> 64) as u32, (CID >> 96) as u32];
    assert_eq!(card::long(words), CID);
}

#[test]
fn the_controllers_by_their_compatible_strings() {
    for sd in ["allwinner,sun50i-h616-mmc", "allwinner,sun50i-h5-mmc", "allwinner,sun50i-a64-mmc"] { assert_eq!(controller(sd), Some(Controller::Sd)); }
    for emmc in ["allwinner,sun50i-h5-emmc", "allwinner,sun50i-a64-emmc"] { assert_eq!(controller(emmc), Some(Controller::Emmc)); }
    assert_eq!(controller("allwinner,sun50i-h616-emmc"), None);
    assert_eq!(controller("allwinner,sun7i-a20-mmc"), None, "the A10 generation's FIFO is at 0x100");
}

// The nodes the kernel lends from `blob` (as tests/nodes_host.rs builds them).
fn table(blob: &[u8]) -> nodes::Nodes {
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut list = nodes::Nodes::new();
    fdt::devices(&tree, |d| { list.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    list
}

#[test]
fn the_boards_card_slots_are_nodes_of_their_own_pages() {
    // Linux v6.12's trees (tests/data/fdt): the H618's SMHC0 at 0x4020000, line SPI 35; the H5's mmc0, mmc1 (the Wi-Fi's
    // SDIO) and the eMMC's mmc2. Each is a page of its own, lent whole; their lines are past SPI 15, the last the kernel
    // lends (100000-KRN-0171), so the driver polls.
    for (blob, expected) in [
        (&include_bytes!("data/fdt/orangepi-zero3-h618.dtb")[..], &[("allwinner,sun50i-h616-mmc", 0x0402_0000u64, 35u32, Controller::Sd)][..]),
        (&include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb")[..], &[("allwinner,sun50i-h5-mmc", 0x01C0_F000, 60, Controller::Sd), ("allwinner,sun50i-h5-mmc", 0x01C1_0000, 61, Controller::Sd), ("allwinner,sun50i-h5-emmc", 0x01C1_1000, 62, Controller::Emmc)][..]),
    ] {
        let list = table(blob);
        let found: Vec<(usize, &abi::PlatformNode)> = list.iter().enumerate().filter(|(_, n)| std::str::from_utf8(n.compatible()).ok().and_then(controller).is_some()).collect();
        assert_eq!(found.len(), expected.len());
        for ((index, node), &(compatible, base, line, kind)) in found.into_iter().zip(expected) {
            assert_eq!((node.compatible(), node.regs[0], &node.lines[..node.line_count as usize]), (compatible.as_bytes(), [base, 0x1000], &[line][..]));
            assert_eq!(controller(compatible), Some(kind));
            assert_eq!((list.pages(index, 0), list.sharer(index, 0)), (Some((base, 0x1000)), None));
            assert!(0x1000 >= SPAN && line > 15);
        }
    }
}

fn a733_model() -> Model {
    let mut m = Model::new(Kind::Sdhc, Faults::default());
    m.revision = V5P3X_VERSION; m.ntsr = 0x81710000; m.drive = 0x10000; m.samp_dl = 0x2000;
    m
}

fn scratch() -> (TestHost, card::Card, qualification::Target) {
    let mut host = Host::v5p3x(a733_model(), TestClock::default()).unwrap();
    let card = card::init(&mut host).unwrap();
    let start = card.sectors - qualification::COUNT;
    let t = qualification::Target { cid: card.cid, sectors: card.sectors, signature: 0x1a2b3c4d, start, nonce: [0x29; 16] };
    let at = host.bus.at(start);
    let disk = &mut host.bus.card.storage;
    disk[440..444].copy_from_slice(&t.signature.to_le_bytes());
    disk[510..512].copy_from_slice(&[0x55, 0xaa]);
    disk[450] = 0x83;
    disk[454..458].copy_from_slice(&65536u32.to_le_bytes());
    disk[458..462].copy_from_slice(&((start - 65536) as u32).to_le_bytes());
    disk[466] = 0xda;
    disk[470..474].copy_from_slice(&(start as u32).to_le_bytes());
    disk[474..478].copy_from_slice(&4u32.to_le_bytes());
    for i in [0, 3] { disk[at + 512*i..at + 512*(i+1)].copy_from_slice(&t.marker(i as u8)); }
    host.bus.seen.clear();
    (host, card, t)
}

#[test]
fn a733_scratch_refuses_ubuntu_only_and_changed_layout_before_any_write() {
    use qualification::Error;
    let (mut h, card, target) = scratch();
    let start = h.bus.at(target.start);
    for field in [440, 446, 450, 454, 458, 462, 466, 470, 474, 478, 509, 510, 511] {
        h.bus.card.storage[field] ^= 1;
        assert_eq!(target.run(&mut h, &card), Err(Error::Layout), "offset {field}");
        h.bus.card.storage[field] ^= 1;
    }
    for i in 0..4 {
        let offset = start + i*512 + 511;
        h.bus.card.storage[offset] ^= 1;
        let error = if i == 0 || i == 3 { Error::Marker } else { Error::Contents };
        assert_eq!(target.run(&mut h, &card), Err(error));
        h.bus.card.storage[offset] ^= 1;
    }
    h.bus.card.storage[462..478].fill(0);
    h.bus.card.storage[458..462].copy_from_slice(&((card.sectors - 65536) as u32).to_le_bytes());
    assert_eq!(target.run(&mut h, &card), Err(Error::Layout));
    assert!(h.bus.seen.iter().all(|x| matches!(x.index, 17 | 18)));
}

#[test]
fn a733_scratch_rejects_a_different_card_protection_and_wrap_before_io() {
    use qualification::{Error, Target};
    let (mut h, card, t) = scratch();
    for target in [Target { start: u64::MAX - 1, ..t }, Target { start: 16, ..t },
                   Target { cid: t.cid ^ 1, ..t }, Target { sectors: t.sectors - 1, ..t },
                   Target { nonce: [0;16], ..t }, Target { signature: 0, ..t }] {
        assert_eq!(target.run(&mut h, &card), Err(Error::Card));
    }
    assert_eq!(t.run(&mut h, &card::Card { protected: true, ..card }), Err(Error::Card));
    assert_eq!(t.run(&mut h, &card::Card { csd: card.csd | (1 << 12), ..card }), Err(Error::Card));
    assert!(h.bus.seen.is_empty());
}

#[test]
fn a733_scratch_only_writes_the_middle_pair_and_rechecks_after_restart() {
    let (mut h, card, t) = scratch();
    let at = h.bus.at(t.start);
    let before = h.bus.card.storage.clone();
    t.run(&mut h, &card).unwrap();
    let writes: Vec<_> = h.bus.seen.iter().filter(|x| matches!(x.index,24|25)).map(|x| (x.index,x.arg)).collect();
    assert_eq!(writes, [(25, (t.start+1) as u32)]);
    assert_eq!(h.bus.busy, 0);
    assert_eq!(h.bus.card.storage[..at+512], before[..at+512]);
    assert_eq!(h.bus.card.storage[at+1536..], before[at+1536..]);
    let mut fresh = a733_model();
    fresh.card.storage = h.bus.card.storage;
    let mut next = Host::v5p3x(fresh, TestClock::default()).unwrap();
    let card = card::init(&mut next).unwrap();
    next.bus.seen.clear();
    t.check(&mut next, &card).unwrap();
    assert_eq!(t.run(&mut next, &card), Err(qualification::Error::Contents));
    next.bus.card.storage[at+1024..at+1536].fill(0);
    assert_eq!(t.check(&mut next, &card), Err(qualification::Error::Contents));
    assert_eq!(t.run(&mut next, &card), Err(qualification::Error::Contents));
    assert!(next.bus.seen.iter().all(|x| matches!(x.index,17|18)));
}

#[test]
fn a733_scratch_does_not_retry_a_failed_read_or_ambiguous_write() {
    use qualification::Error;
    let (mut h, card, t) = scratch();
    h.bus.faults.crc_at = Some(t.start + 2);
    assert!(matches!(t.run(&mut h, &card), Err(Error::Io(_))));
    assert!(!h.bus.seen.iter().any(|x| matches!(x.index,24|25)));
    let (mut h, card, t) = scratch();
    h.bus.faults.busy_forever = true;
    assert!(matches!(t.run(&mut h, &card), Err(Error::Io(card::Error::Fault(f))) if f.index == 25 && f.what == What::Deadline(Stage::Busy)));
    assert_eq!(h.bus.seen.iter().filter(|x| matches!(x.index,24|25)).count(), 1);
}

#[test]
fn a733_identifies_at_conservative_speed_and_restores_all_delays_after_faults() {
    let mut host = Host::v5p3x(a733_model(), TestClock::default()).unwrap();
    let card = card::init(&mut host).unwrap();
    assert!(!card.high_speed); assert!(card.four_bit); assert_eq!(host.bus.clkcr & DIVIDER, 0);
    assert_eq!(host.bus.hz(), 12_000_000);
    assert!(host.bus.seen.iter().take_while(|s| s.index != 7).all(|s| s.hz <= 400_000));
    assert!(!host.bus.seen.iter().any(|s| s.index == 6 && s.arg == card::SWITCH_SET));
    assert_eq!((host.bus.drive, host.bus.ntsr, host.bus.samp_dl), (0x10000, 0x81710000, 0x2000));
    let mut bytes = [0; 1024];
    card::read(&mut host, &card, 0, 2, &mut bytes).unwrap();
    host.bus.faults.stuck = Some(17);
    assert!(card::read(&mut host, &card, 0, 1, &mut bytes[..512]).is_err());
    assert_eq!((host.bus.drive, host.bus.ntsr, host.bus.samp_dl), (0x10000, 0x81710000, 0x2000));
    host.bus.faults.stuck = None;
    card::read(&mut host, &card, 0, 2, &mut bytes).unwrap();
    assert_eq!(host.bus.hz(), 12_000_000);
}

#[test]
fn a733_rejects_unknown_revisions_timing_dma_and_bus_width() {
    let changes: &[(usize,u32)] = &[(VERSION,0x02050300),(VERSION,u32::MAX),(NTSR,1<<31),
        (SAMP_DL,0),(DRV_DL,0),(WIDTH,2),(CLKCR,0),(GCTRL,DMA_ENABLE),(GCTRL,DDR),(DMAC,1<<7)];
    for &(register,value) in changes {
        let mut m = a733_model();
        if register == VERSION { m.revision = value; } else { m.write(register,value); }
        assert!(Host::v5p3x(m,TestClock::default()).is_err(), "register {register:x}");
    }
    assert_eq!(controller("allwinner,sunxi-mmc-v5p3x"),Some(Controller::V5p3x));
    assert_eq!(controller("allwinner,sunxi-mmc-v4p6x"),None);
}

#[test]
fn native_read_check_is_bounded_read_only_and_stops_on_a_fault() {
    let mut host = Host::v5p3x(a733_model(), TestClock::default()).unwrap();
    let card = card::init(&mut host).unwrap();
    host.bus.seen.clear();
    let mut reports = Vec::new();
    assert_eq!(read_check::run(&mut host, &card, |lba, data| { reports.push((lba, data.len())); }), Ok(()));
    assert_eq!(reports, read_check::SECTORS.map(|lba| (lba, 512)));
    assert_eq!(host.bus.seen.len(), 12);
    assert!(host.bus.seen.iter().all(|c| c.index == 17));
    host.bus.faults.crc_at = Some(32);
    reports.clear();
    assert!(matches!(read_check::run(&mut host, &card, |lba, data| { reports.push((lba, data.len())); }), Err(read_check::Error::Read(32, _))));
    assert_eq!(reports, [(16, 512)]);
    assert!(!host.bus.seen.iter().any(|c| matches!(c.index, 24 | 25)));
}
