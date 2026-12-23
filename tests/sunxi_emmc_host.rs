//! sunxi_mmc's eMMC path (100004-MOB-0005, the H5's mmc2) against a model of the Allwinner controller with an eMMC behind
//! it, left as U-Boot leaves it (its module clock, eight data lines): the identification on one line at 400 kHz or
//! less (CMD0, CMD1, CMD2, CMD3, CMD9, CMD7, CMD8's EXT_CSD, CMD16), its decoding, reads at the default speed, the
//! deadlines, the first sectors' tables, what U-Boot left deciding whether the controller is driven, and above all that
//! no command that writes, switches, erases or locks ever reaches the device. The model is written from the standard and
//! the drivers read for the task, not from the hardware: it says nothing of the board (MC-12.1).
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/card.rs"]
mod card;
#[path = "../sunxi_mmc/src/emmc.rs"]
mod emmc;
#[path = "../sunxi_mmc/src/host.rs"]
mod host;

use card::Slot;
use host::*;
use std::collections::VecDeque;

const DEPTH: usize = 32; // the model's FIFO, in words
const HWRST: usize = 0x78; // the device's reset line, which the driver never drives
const NTSR_UBOOT: u32 = 0x8171_0000; // what the H5's mmc1 read after U-Boot (100004-MOB-0015's log)
const SAMP_DL_UBOOT: u32 = 1 << 7;
const SECTORS: u32 = 15_269_888; // an 8 GB eMMC's SEC_COUNT
// A CID: manufacturer 0x15, BGA, OEM 0x01, "8GTF4R", revision 1.0, serial 0x0BADCAFE, month 5 of year code 3.
const CID: u128 = 0x1501_0138_4754_4634_5210_0bad_cafe_5300;
// A CSD whose C_SIZE is 0xFFF, as a device past 2 GiB gives it (its size is the EXT_CSD's).
const CSD_SECTOR: u128 = 0xd02f_0132_0f59_03ff_ffff_ffef_8a40_4000;

// Commands that write or change the device persistently, or reset it out of the standard sequence; none may be sent.
const FORBIDDEN: [u8; 21] = [6, 14, 19, 20, 23, 24, 25, 26, 27, 28, 29, 30, 35, 36, 38, 39, 40, 42, 49, 56, 62];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
enum State { Idle, Ready, Ident, Stby, Tran, Data, Inactive }

#[derive(Default, Clone, Copy)]
struct Faults { absent: bool, never_ready: bool, locked: bool, crc_at: Option<u64>, stuck: Option<u8>, reset_stuck: bool }

#[derive(Clone, Copy, Debug)]
struct Seen { index: u8, arg: u32, flags: u32, hz: u64, width: u32 }

struct Device { state: State, sector_mode: bool, tries: u32, ready_after: u32, rca: u16, cid: u128, csd: u128, ext: [u8; 512], storage: Vec<u8>, sectors: u64 }

struct Model {
    base_hz: u64,
    gctrl: u32, reset_reads: u32, clkcr: u32, latched: u32, update_reads: u32,
    tmout: u32, width: u32, blksz: u32, bytcnt: u32, arg: u32, cmd: u32, resp: [u32; 4], rint: u32,
    ntsr: u32, thldc: u32, samp_dl: u32, imask: u32, dmac: u32, idie: u32,
    fifo: VecDeque<u32>, outgoing: VecDeque<u32>, reading: bool, auto_stop: bool, busy: u32,
    device: Device, faults: Faults, seen: Vec<Seen>,
    // What must never happen: a forbidden command or one carrying data to the device, a FIFO write, the reset line driven.
    forbidden: Vec<(u8, u32)>, fifo_writes: u32, hwrst_writes: u32,
}

// The EXT_CSD by the standard's byte numbers, not the driver's names for them.
fn ext_csd(sector_mode: bool) -> [u8; 512] {
    let mut ext = [0u8; 512];
    ext[192] = 7; // EXT_CSD_REV: 5.0
    ext[194] = 2; // CSD_STRUCTURE
    ext[196] = 0x57; // DEVICE_TYPE
    ext[226] = 32; // BOOT_SIZE_MULT: 4 MiB each
    ext[168] = 4; // RPMB_SIZE_MULT: 512 KiB
    ext[179] = 0x48; // PARTITION_CONFIG: boot from boot 1, the user area accessed
    ext[155] = 0; // PARTITION_SETTING_COMPLETED
    ext[160] = 7; // PARTITION_SUPPORT, not read
    if sector_mode { ext[212..216].copy_from_slice(&SECTORS.to_le_bytes()); } // SEC_COUNT
    ext
}

// `value` at bits `high` down to `low` of a 128-bit register.
fn place(register: u128, value: u128, high: u32, low: u32) -> u128 {
    let mask = ((1u128 << (high - low + 1)) - 1) << low;
    register & !mask | (value << low) & mask
}

// A byte-mode device of 2 GiB: C_SIZE 4095, C_SIZE_MULT 7, READ_BL_LEN 10.
fn csd_byte() -> u128 { place(place(place(CSD_SECTOR, 4095, 73, 62), 7, 49, 47), 10, 83, 80) }

impl Model {
    // As U-Boot leaves the eMMC's controller after its own identification: `base_hz` its module clock, divider 0, eight lines.
    fn new(base_hz: u64, sector_mode: bool, faults: Faults) -> Self {
        let csd = if sector_mode { CSD_SECTOR } else { csd_byte() };
        let sectors = if sector_mode { SECTORS as u64 } else { emmc::csd_sectors(csd).unwrap() };
        let device = Device { state: State::Tran, sector_mode, tries: 0, ready_after: 3, rca: 0, cid: CID, csd, ext: ext_csd(sector_mode), storage: vec![0; 2 << 20], sectors };
        Model {
            base_hz, gctrl: BY_CPU, reset_reads: 0, clkcr: CARD_CLOCK, latched: CARD_CLOCK, update_reads: 0,
            tmout: 0xFFFF_FF40, width: 2, blksz: 512, bytcnt: 512, arg: 0, cmd: 0, resp: [0; 4], rint: 0,
            ntsr: NTSR_UBOOT, thldc: 0, samp_dl: SAMP_DL_UBOOT, imask: 0, dmac: 0, idie: 0,
            fifo: VecDeque::new(), outgoing: VecDeque::new(), reading: false, auto_stop: false, busy: 0,
            device, faults, seen: Vec::new(), forbidden: Vec::new(), fifo_writes: 0, hwrst_writes: 0,
        }
    }
    fn hz(&self) -> u64 { let d = (self.latched & DIVIDER) as u64; if d == 0 { self.base_hz } else { self.base_hz / (2 * d) } }
    fn r1(&self) -> u32 { (self.device.state as u32) << 9 | 1 << 8 }
    // Where sector `lba` is kept: the first MiB, or the last.
    fn at(&self, lba: u64) -> usize {
        let last = self.device.sectors - 2048;
        if lba < 2048 { lba as usize * 512 } else { assert!(lba >= last, "sector {lba} is not kept by the model"); (1 << 20) + (lba - last) as usize * 512 }
    }
    fn tick(&mut self) {
        if self.gctrl & RESETS != 0 && !self.faults.reset_stuck {
            if self.reset_reads == 0 {
                let soft = self.gctrl & SOFT_RESET != 0;
                self.gctrl &= !RESETS;
                self.fifo.clear(); self.outgoing.clear(); self.reading = false;
                // The worse case: a soft reset clears what U-Boot set.
                if soft { self.rint = 0; self.clkcr = 0; self.latched = 0; self.ntsr = 0; self.samp_dl = 0; self.width = 0; }
            } else { self.reset_reads -= 1; }
        }
        if self.reading {
            while self.fifo.len() < DEPTH { match self.outgoing.pop_front() { Some(w) => self.fifo.push_back(w), None => break } }
        }
    }
    fn execute(&mut self, flags: u32) {
        let (index, arg) = ((flags & 0x3F) as u8, self.arg);
        if FORBIDDEN.contains(&index) || flags & WRITE != 0 || (index == 0 && arg != 0) { self.forbidden.push((index, arg)); }
        if self.latched & CARD_CLOCK == 0 || self.faults.absent {
            self.rint |= if flags & RESPONSE == 0 { COMMAND_DONE } else { RESPONSE_TIMEOUT | COMMAND_DONE };
            return;
        }
        self.seen.push(Seen { index, arg, flags, hz: self.hz(), width: self.width });
        if self.faults.stuck == Some(index) { return; }
        let state = self.device.state;
        // Identification is at 400 kHz or less; the legacy timing's data at 26 MHz or less, on the one line CMD0 left.
        if state <= State::Ident && index != 0 && self.hz() > 400_000 { self.rint |= RESPONSE_TIMEOUT | COMMAND_DONE; return; }
        let data_ok = self.hz() <= 26_000_000 && self.width == 0;
        let addressed = (arg >> 16) as u16 == self.device.rca && self.device.rca != 0;
        let short = |m: &mut Model, r: u32| { assert_eq!(flags & (RESPONSE | LONG), RESPONSE, "CMD{index}: a short response"); m.resp = [r, 0, 0, 0]; m.rint |= COMMAND_DONE; };
        match index {
            0 => {
                assert_ne!(flags & INIT_SEQUENCE, 0, "CMD0 sends the 80 clocks first");
                assert_eq!(flags & RESPONSE, 0);
                (self.device.state, self.device.tries, self.device.rca) = (State::Idle, 0, 0);
                self.rint |= COMMAND_DONE;
            }
            1 if matches!(state, State::Idle | State::Ready) => {
                assert_eq!(flags & CHECK_CRC, 0, "R3 has no CRC");
                if arg & 0x00FF_8000 == 0 { self.device.state = State::Inactive; self.rint |= RESPONSE_TIMEOUT | COMMAND_DONE; return; }
                self.device.tries += 1;
                let mode = if self.device.sector_mode { emmc::OCR_SECTOR } else { 0 };
                if self.faults.never_ready || self.device.tries < self.device.ready_after { short(self, 0x00FF_8080); return; }
                self.device.state = State::Ready;
                short(self, 0x80FF_8080 | mode);
            }
            2 if state == State::Ready => {
                assert_eq!(flags & (RESPONSE | LONG | CHECK_CRC), RESPONSE | LONG | CHECK_CRC);
                let v = self.device.cid;
                self.resp = [v as u32, (v >> 32) as u32, (v >> 64) as u32, (v >> 96) as u32];
                self.device.state = State::Ident;
                self.rint |= COMMAND_DONE;
            }
            3 if state == State::Ident => {
                assert_ne!(arg >> 16, 0, "an RCA of 0 is no address");
                let r = self.r1();
                self.device.rca = (arg >> 16) as u16;
                self.device.state = State::Stby;
                short(self, r);
            }
            9 if state == State::Stby && addressed => {
                let v = self.device.csd;
                self.resp = [v as u32, (v >> 32) as u32, (v >> 64) as u32, (v >> 96) as u32];
                self.rint |= COMMAND_DONE;
            }
            7 if state == State::Stby && addressed => {
                let r = self.r1() | if self.faults.locked { card::R1_LOCKED } else { 0 };
                self.device.state = State::Tran;
                self.busy = 2;
                short(self, r);
            }
            8 if state == State::Tran => {
                assert_eq!(flags & (DATA | WRITE | WAIT_DATA), DATA | WAIT_DATA, "the EXT_CSD is read");
                assert_eq!((self.blksz, self.bytcnt), (512, 512));
                let r = self.r1();
                short(self, r);
                let ext = self.device.ext.to_vec();
                self.send(ext, flags, data_ok);
            }
            16 if state == State::Tran => { assert_eq!(arg, 512); let r = self.r1(); short(self, r); }
            17 | 18 if state == State::Tran => {
                assert_eq!(self.blksz, 512);
                let lba = if self.device.sector_mode { arg as u64 } else { assert_eq!(arg % 512, 0, "a byte address of a sector"); arg as u64 / 512 };
                let blocks = (self.bytcnt / 512) as u64;
                assert_eq!(flags & AUTO_STOP != 0, index == 18, "the controller's CMD12 after several blocks only");
                let r = self.r1();
                short(self, r);
                if lba + blocks > self.device.sectors { self.resp[0] |= 1 << 31; self.rint |= DATA_TIMEOUT; return; }
                if self.faults.crc_at.is_some_and(|bad| (lba..lba + blocks).contains(&bad)) { self.rint |= DATA_CRC; self.device.state = State::Data; return; }
                let at = self.at(lba);
                let bytes = self.device.storage[at..at + blocks as usize * 512].to_vec();
                self.send(bytes, flags, data_ok);
            }
            12 => { assert_ne!(flags & STOP_ABORT, 0); self.device.state = State::Tran; self.busy = 2; let r = self.r1(); short(self, r); }
            13 if addressed => { let r = self.r1(); short(self, r); }
            _ => self.rint |= RESPONSE_TIMEOUT | COMMAND_DONE,
        }
    }
    fn send(&mut self, bytes: Vec<u8>, flags: u32, data_ok: bool) {
        if !data_ok { self.rint |= DATA_CRC; return; }
        self.outgoing = bytes.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        self.auto_stop = flags & AUTO_STOP != 0;
        self.reading = true;
        self.device.state = State::Data;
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
            o if (RESP0..RESP0 + 16).contains(&o) => self.resp[(o - RESP0) / 4],
            RINT => self.rint,
            STATUS => {
                let busy = if self.busy > 0 { self.busy -= 1; true } else { false };
                (self.fifo.len() as u32) << 17 | if self.fifo.is_empty() { FIFO_EMPTY } else { 0 } | if self.fifo.len() == DEPTH { FIFO_FULL } else { 0 } | if busy { CARD_BUSY } else { 0 }
            }
            NTSR => self.ntsr,
            THLDC => self.thldc,
            SAMP_DL => self.samp_dl,
            FIFO => {
                let word = self.fifo.pop_front().expect("a FIFO read while it is empty");
                if self.reading && self.fifo.is_empty() && self.outgoing.is_empty() {
                    self.reading = false;
                    self.rint |= DATA_OVER | if self.auto_stop { AUTO_DONE } else { 0 };
                    self.device.state = State::Tran;
                }
                word
            }
            _ => 0,
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        match offset {
            GCTRL => { if value & RESETS != 0 { self.reset_reads = 2; } self.gctrl = value; }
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
            HWRST => self.hwrst_writes += 1,
            FIFO => { self.fifo_writes += 1; if self.fifo.len() < DEPTH { self.fifo.push_back(value); } }
            _ => {}
        }
    }
}

/// 1 µs at each reading of the clock, 10 ms at each sleep.
#[derive(Default)]
struct TestClock { now: u64 }
impl Clock for TestClock {
    fn now_ns(&mut self) -> u64 { self.now += 1_000; self.now }
    fn sleep(&mut self) { self.now += 10_000_000; }
}

type Guarded = emmc::Guard<Host<Model, TestClock>>;

// The eMMC controller masks no DAT0 while its clock changes (Linux's sun50i_a64_emmc_cfg), as main.rs builds it.
fn guarded(model: Model) -> Guarded { emmc::Guard::new(Host::new(model, TestClock::default(), false)) }

fn ready(base_hz: u64, sector_mode: bool, faults: Faults) -> (Guarded, emmc::Emmc) {
    let mut host = guarded(Model::new(base_hz, sector_mode, faults));
    let found = emmc::init(&mut host).expect("the eMMC identified");
    (host, found)
}

fn model(host: &Guarded) -> &Model { &host.slot.bus }

fn indices(seen: &[Seen]) -> Vec<u8> { seen.iter().map(|s| s.index).collect() }

// Nothing that writes reached the device, and the controller never drove its reset line nor took a word for it.
fn nothing_written(m: &Model) {
    assert!(m.forbidden.is_empty(), "{:?}", m.forbidden);
    assert!(m.seen.iter().all(|s| s.flags & WRITE == 0 && !FORBIDDEN.contains(&s.index)));
    assert_eq!((m.fifo_writes, m.hwrst_writes), (0, 0));
}

#[test]
fn an_emmc_is_identified_on_one_line_and_never_written() {
    let (host, found) = ready(52_000_000, true, Faults::default());
    let m = model(&host);
    // CMD0, CMD1 until ready (three tries), CMD2, CMD3, CMD9, CMD7, CMD8 (the EXT_CSD), CMD16.
    assert_eq!(indices(&m.seen), [0, 1, 1, 1, 2, 3, 9, 7, 8, 16]);
    assert!(m.seen[1..4].iter().all(|s| s.arg == emmc::OCR_REQUEST && s.arg == 0x40FF_8000));
    assert_eq!((m.seen[5].arg, m.seen[6].arg, m.seen[7].arg, m.seen[8].arg, m.seen[9].arg), (1 << 16, 1 << 16, 1 << 16, 0, 512));
    // Identified at 400 kHz or less, every command on one data line, though U-Boot left eight.
    assert!(m.seen.iter().all(|s| s.hz <= 400_000 && s.hz >= 100_000 && s.width == 0), "{:?}", m.seen);
    // Then the default speed: half U-Boot's 52 MHz module clock, on one line.
    assert_eq!((m.latched & (DIVIDER | CARD_CLOCK), m.hz(), m.width), (CARD_CLOCK | 1, 26_000_000, 0));
    let card = found.card;
    assert_eq!((card.rca, card.blocks, card.sectors, card.four_bit, card.high_speed, card.protected), (1, true, SECTORS as u64, false, false, false));
    assert_eq!((card.cid, card.csd), (CID, CSD_SECTOR));
    assert_eq!(found.ocr & emmc::OCR_ACCESS, emmc::OCR_SECTOR);
    // What U-Boot left, written back after the reset cleared it; no DMA, no interrupt.
    assert_eq!((m.ntsr, m.samp_dl, m.dmac, m.idie, m.imask), (NTSR_UBOOT, SAMP_DL_UBOOT, 0, 0, 0));
    assert_eq!(host.refused, 0);
    nothing_written(m);
}

#[test]
fn the_ext_csd_and_the_cid_are_decoded() {
    let (_, found) = ready(52_000_000, true, Faults::default());
    let ext = found.ext;
    assert_eq!(ext, emmc::ExtCsd { rev: 7, csd_structure: 2, sec_count: SECTORS, card_type: 0x57, boot_size_mult: 32, rpmb_size_mult: 4, partition_config: 0x48, partition_setting_completed: 0 });
    assert_eq!((ext.boot_kib(), ext.rpmb_kib(), ext.boot_from(), ext.access(), emmc::version(ext.rev)), (4096, 512, "BOOT1", "USER", "5.0"));
    let cid = emmc::cid(found.card.cid, ext.rev);
    assert_eq!(cid, emmc::Cid { mid: 0x15, cbx: 1, oid: 0x01, name: *b"8GTF4R", prv: 0x10, serial: 0x0BAD_CAFE, month: 5, year: 2016 });
    assert_eq!((cid.kind(), cid.trimmed()), ("BGA", &b"8GTF4R"[..]));
    // Before EXT_CSD revision 5 the year's code counts from 1997 only.
    assert_eq!(emmc::cid(CID, 4).year, 2000);
    assert_eq!(emmc::cid(place(CID, 13, 11, 8), 7).year, 2010);
    let mut short = emmc::cid(CID, 7);
    short.name = *b"MMC\0\0\0";
    assert_eq!(short.trimmed(), b"MMC");
    for (rev, name) in [(0, "4.0"), (5, "4.41"), (6, "4.5"), (8, "5.1"), (9, "PAST 5.1")] { assert_eq!(emmc::version(rev), name); }
    for (config, from, access) in [(0x00, "NONE", "USER"), (0x08, "BOOT1", "USER"), (0x10, "BOOT2", "USER"), (0x38, "USER", "USER"), (0x01, "NONE", "BOOT1"), (0x03, "NONE", "RPMB")] {
        let ext = emmc::ExtCsd { partition_config: config, ..ext };
        assert_eq!((ext.boot_from(), ext.access()), (from, access), "{config:#x}");
    }
}

#[test]
fn sectors_are_read_by_sector_address() {
    let (mut host, found) = ready(52_000_000, true, Faults::default());
    let data: Vec<u8> = (0..16 * 512).map(|i| (i * 7 + i / 512) as u8).collect();
    host.slot.bus.device.storage[100 * 512..116 * 512].copy_from_slice(&data);
    let mut out = vec![0u8; 16 * 512];
    emmc::read(&mut host, &found, 100, 16, &mut out).expect("16 sectors");
    assert_eq!(out, data);
    let mut one = [0u8; 512];
    emmc::read(&mut host, &found, 107, 1, &mut one).expect("one sector");
    assert_eq!(&one[..], &data[7 * 512..8 * 512]);
    let last: Vec<_> = model(&host).seen.iter().rev().take(2).map(|s| (s.index, s.arg, s.hz <= 26_000_000, s.width)).collect();
    assert_eq!(last, [(17, 107, true, 0), (18, 100, true, 0)]);
    // The last sector, and nothing past it sent.
    emmc::read(&mut host, &found, SECTORS as u64 - 1, 1, &mut one).expect("the last sector");
    let before = model(&host).seen.len();
    assert_eq!(emmc::read(&mut host, &found, SECTORS as u64 - 1, 2, &mut out), Err(card::Error::Range));
    assert_eq!(model(&host).seen.len(), before);
    nothing_written(model(&host));
}

#[test]
fn a_byte_mode_device_is_sized_by_its_csd_and_addressed_by_bytes() {
    let (mut host, found) = ready(24_000_000, false, Faults::default());
    assert_eq!((found.card.blocks, found.card.sectors, found.ext.sec_count), (false, 4096 * 512 * 2, 0));
    // U-Boot's 24 MHz module clock (its probe, no identification): 184 kHz, then 12 MHz.
    assert!(model(&host).seen.iter().all(|s| s.hz == 24_000_000 / 130));
    assert_eq!(model(&host).hz(), 12_000_000);
    let mut out = vec![0u8; 1024];
    emmc::read(&mut host, &found, 3, 2, &mut out).unwrap();
    assert_eq!(model(&host).seen.last().map(|s| (s.index, s.arg)), Some((18, 1536)));
    nothing_written(model(&host));
}

#[test]
fn the_guard_lets_nothing_through_that_writes() {
    let (mut host, found) = ready(52_000_000, true, Faults::default());
    let before = model(&host).seen.len();
    // A write through the card's own path is refused before the controller.
    match card::write(&mut host, &found.card, 0, 1, &[0u8; 512]) {
        Err(card::Error::Fault(fault)) => assert_eq!((fault.what, fault.index), (What::Refused, 24)),
        other => panic!("{other:?}"),
    }
    assert!(matches!(card::write(&mut host, &found.card, 0, 4, &[0u8; 2048]), Err(card::Error::Fault(Fault { what: What::Refused, index: 25, .. }))));
    // Every command but the identification's and the reads', with no data or with some, is refused.
    let mut bytes = [0u8; 512];
    for index in 0..64u8 {
        let command = Command::new(index, 0, Response::Short);
        let none = emmc::ALLOWED.contains(&index) && !matches!(index, 8 | 17 | 18);
        assert_eq!(emmc::allowed(&command, &Data::None), none, "CMD{index} without data");
        let read = matches!(index, 8 | 17 | 18);
        assert_eq!(emmc::allowed(&command, &Data::Read { block: 512, out: &mut bytes }), read, "CMD{index} reading");
        assert!(!emmc::allowed(&command, &Data::Write { block: 512, data: &bytes }), "CMD{index} writing");
    }
    // CMD6 (SWITCH, the bus width or a partition), ERASE, LOCK, the boot mode's CMD0 and the EXT_CSD with a wrong length.
    for (index, arg) in [(6, 0x03B7_0200u32), (6, 0x03B3_0100), (35, 0), (36, 8), (38, 0), (42, 0), (0, 0xFFFF_FFFA), (0, 0xF0F0_F0F0)] {
        assert!(matches!(host.command(&Command::new(index, arg, Response::Busy), Data::None), Err(Fault { what: What::Refused, .. })), "CMD{index} {arg:#x}");
    }
    assert!(host.command(&Command::new(8, 0, Response::Short), Data::Read { block: 64, out: &mut bytes[..64] }).is_err());
    assert_eq!(host.refused, 11);
    assert_eq!(model(&host).seen.len(), before, "none reached the controller");
    // Four lines and high speed asked for give one line and the default speed.
    host.width(true);
    assert_eq!(model(&host).width, 0);
    host.speed(card::Speed::High).unwrap();
    assert_eq!(model(&host).hz(), 26_000_000);
    assert!(!host.wide() && !card::Slot::high_speed_allowed(&host));
    nothing_written(model(&host));
}

#[test]
fn a_device_never_ready_fails_at_the_deadline() {
    let mut host = guarded(Model::new(52_000_000, true, Faults { never_ready: true, ..Faults::default() }));
    let start = host.slot.clock.now;
    assert_eq!(emmc::init(&mut host), Err(emmc::Failure::NotReady(0x00FF_8080)));
    let took = host.slot.clock.now - start;
    assert!(took >= emmc::READY_NS && took < emmc::READY_NS + 100_000_000, "{took} ns");
    nothing_written(model(&host));
}

#[test]
fn no_device_fails_at_once() {
    let mut host = guarded(Model::new(52_000_000, true, Faults { absent: true, ..Faults::default() }));
    match emmc::init(&mut host) {
        Err(emmc::Failure::Fault(emmc::Step::OpCond, fault)) => assert!(fault.no_answer() && fault.index == 1, "{fault:?}"),
        other => panic!("{other:?}"),
    }
    assert!(host.slot.clock.now < 100_000_000);
}

#[test]
fn a_locked_device_or_one_without_a_size_is_refused() {
    let mut host = guarded(Model::new(52_000_000, true, Faults { locked: true, ..Faults::default() }));
    assert!(matches!(emmc::init(&mut host), Err(emmc::Failure::Locked(status)) if status & card::R1_LOCKED != 0));
    let mut m = Model::new(52_000_000, true, Faults::default());
    m.device.ext[212..216].fill(0);
    let mut host = guarded(m);
    assert!(matches!(emmc::init(&mut host), Err(emmc::Failure::Capacity { sec_count: 0, .. })));
    nothing_written(model(&host));
}

#[test]
fn a_controller_whose_reset_never_ends_fails_the_start() {
    let mut host = guarded(Model::new(52_000_000, true, Faults { reset_stuck: true, ..Faults::default() }));
    match emmc::init(&mut host) {
        Err(emmc::Failure::Fault(emmc::Step::Start, fault)) => assert_eq!(fault.what, What::Deadline(Stage::Reset)),
        other => panic!("{other:?}"),
    }
    assert!(model(&host).seen.is_empty());
}

#[test]
fn a_failed_read_stops_the_device_and_writes_nothing() {
    let (mut host, found) = ready(52_000_000, true, Faults { crc_at: Some(40), ..Faults::default() });
    let mut out = vec![0u8; 16 * 512];
    match emmc::read(&mut host, &found, 32, 16, &mut out) {
        Err(card::Error::Fault(fault)) => { assert_eq!((fault.what, fault.index), (What::Errors, 18)); assert_ne!(fault.rint & DATA_CRC, 0); }
        other => panic!("{other:?}"),
    }
    assert_eq!(indices(&model(&host).seen).last(), Some(&12), "CMD12 after the failed CMD18");
    emmc::read(&mut host, &found, 0, 16, &mut out).expect("the next read");
    // A command that never ends: the controller is reset and the next read works.
    host.slot.bus.faults.stuck = Some(17);
    assert!(matches!(emmc::read(&mut host, &found, 5, 1, &mut out[..512]), Err(card::Error::Fault(Fault { what: What::Deadline(Stage::Data), index: 17, .. }))));
    host.slot.bus.faults.stuck = None;
    emmc::read(&mut host, &found, 5, 1, &mut out[..512]).expect("the read after");
    assert_eq!(model(&host).hz(), 26_000_000, "the card clock as it was");
    nothing_written(model(&host));
}

#[test]
fn what_u_boot_left_decides_whether_the_controller_is_driven() {
    // As the H5's mmc1 read after U-Boot's probe; a controller whose registers read zeros; the old timing mode.
    assert_eq!(emmc::left_clocked(0xFFFF_FF40, NTSR_UBOOT), Ok(emmc::Timing::New));
    assert_eq!(emmc::left_clocked(0xFFFF_FFFF, 1 << 31), Ok(emmc::Timing::New));
    assert_eq!(emmc::left_clocked(0, 0), Err(emmc::Unclocked::Dead));
    assert_eq!(emmc::left_clocked(0, NTSR_UBOOT), Err(emmc::Unclocked::Dead));
    assert_eq!(emmc::left_clocked(0xFFFF_FF40, 0x0171_0000), Ok(emmc::Timing::Old));
    // What the H5's mmc2 held on the board (2026-12-13): NTSR 0, TMOUT at its reset value.
    assert_eq!(emmc::left_clocked(0xFFFF_FF40, 0), Ok(emmc::Timing::Old));
    assert_eq!(controller("allwinner,sun50i-h5-emmc"), Some(Controller::Emmc));
}

// A sector of `table` with the MBR's signature, disk signature `disk` and entries (type, active, first, count).
fn mbr(disk: u32, entries: &[(u8, bool, u32, u32)]) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[440..444].copy_from_slice(&disk.to_le_bytes());
    for (k, &(kind, active, first, count)) in entries.iter().enumerate() {
        let at = 446 + 16 * k;
        s[at] = if active { 0x80 } else { 0 };
        s[at + 4] = kind;
        s[at + 8..at + 12].copy_from_slice(&first.to_le_bytes());
        s[at + 12..at + 16].copy_from_slice(&count.to_le_bytes());
    }
    s[510] = 0x55; s[511] = 0xAA;
    s
}

#[test]
fn the_first_sectors_say_what_the_emmc_holds() {
    let sector = mbr(0xBE1A_FDFA, &[(0x0C, true, 8192, 1_048_576), (0, false, 0, 0), (0x83, false, 1_056_768, 4_000_000)]);
    match emmc::table(&sector) {
        emmc::Table::Mbr { signature, entries } => {
            assert_eq!(signature, 0xBE1A_FDFA);
            assert_eq!(entries, [Some(emmc::Entry { number: 1, kind: 0x0C, boot: true, first: 8192, count: 1_048_576 }), None,
                                 Some(emmc::Entry { number: 3, kind: 0x83, boot: false, first: 1_056_768, count: 4_000_000 }), None]);
        }
        other => panic!("{other:?}"),
    }
    assert!(!emmc::table(&sector).protective());
    let protective = mbr(0, &[(0xEE, false, 1, SECTORS - 1)]);
    assert!(emmc::table(&protective).protective());
    let mut header = [0u8; 512];
    header[..8].copy_from_slice(b"EFI PART");
    header[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    header[40..48].copy_from_slice(&34u64.to_le_bytes());
    header[48..56].copy_from_slice(&(SECTORS as u64 - 34).to_le_bytes());
    header[72..80].copy_from_slice(&2u64.to_le_bytes());
    header[80..84].copy_from_slice(&128u32.to_le_bytes());
    header[84..88].copy_from_slice(&128u32.to_le_bytes());
    assert_eq!(emmc::gpt(&header), Some(emmc::Gpt { revision: 0x0001_0000, first_usable: 34, last_usable: SECTORS as u64 - 34, entries_at: 2, entries: 128, entry_size: 128 }));
    assert_eq!(emmc::gpt(&[0u8; 512]), None);
    assert_eq!(emmc::table(&[0u8; 512]), emmc::Table::Blank);
    let mut other = [0u8; 512];
    other[0] = 0xEB;
    assert_eq!(emmc::table(&other), emmc::Table::Unknown);
    let mut boot = [0u8; 512];
    boot[4..12].copy_from_slice(b"eGON.BT0");
    assert!(emmc::boot0(&boot) && !emmc::boot0(&other));
}

#[test]
fn the_survey_reads_the_first_sectors_through_the_guard() {
    let (mut host, found) = ready(52_000_000, true, Faults::default());
    let table = mbr(0x1234_5678, &[(0x0C, false, 49152, 2048)]);
    host.slot.bus.device.storage[..512].copy_from_slice(&table);
    host.slot.bus.device.storage[16 * 512 + 4..16 * 512 + 12].copy_from_slice(b"eGON.BT0");
    let mut sector = [0u8; 512];
    emmc::read(&mut host, &found, 0, 1, &mut sector).unwrap();
    assert!(matches!(emmc::table(&sector), emmc::Table::Mbr { signature: 0x1234_5678, .. }));
    emmc::read(&mut host, &found, emmc::BOOT0_SECTOR, 1, &mut sector).unwrap();
    assert!(emmc::boot0(&sector));
    nothing_written(model(&host));
}
