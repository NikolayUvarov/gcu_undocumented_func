//! sunxi_mmc's SDHCI host and its JLQ part (100005-DRV-0146) against a model of the JLQ JR510's microSD host (a Synopsys
//! DWC MSHC, SDHCI 4.20) with top_crg's card clock divider and an SD card behind it: the card's set-up as the POCO C40's
//! U-Boot showed it (CMD0, CMD8 0x1aa, CMD55/ACMD41 0x40300000 with the OCR busy at 0x00ff8000, …) and the clocks each
//! step runs at; reads and writes through the buffer port; the controller's errors and the deadlines; the PHY's
//! registers; the hosts the driver refuses; and a standard SDHCI whose own divider makes the clock (QEMU's sdhci-pci's
//! case). The model is written from the SDHCI and SD specifications, U-Boot's glue and the stock driver's offsets, not
//! from the phone: it says nothing of the phone (MC-12.1).
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/card.rs"]
mod card;
#[path = "../sunxi_mmc/src/host.rs"]
mod host;
#[path = "../sunxi_mmc/src/jlq.rs"]
mod jlq;
#[path = "../sunxi_mmc/src/sdhci.rs"]
mod sdhci;

use card::{Failure, Step};
use host::{Fault, Stage, What};
use sdhci::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

// The test's clock, which the card's own times follow too (each test runs in a thread of its own).
thread_local!(static NOW: Cell<u64> = const { Cell::new(0) });
fn now() -> u64 { NOW.with(Cell::get) }

const RCA: u16 = 0x5A5A;
// The phone's capabilities and versions, as U-Boot read them (100005-MOB-0027, run 2).
const CAPS: u32 = 0x3D69_D093;
const CAPS1: u32 = 0x0800_8077;
const VENDOR: usize = 0x140;
const MSHC_ID: u32 = 0x3138_302A;
// What U-Boot leaves in top_crg's register: divider 31 (25 MHz), gate on.
const CRG_LEFT: u32 = 31 << 1 | 1;
// A CSD 2.0 of a 16 GB SDHC card (C_SIZE 29875), command classes 0x5B5; a CID "APPSD".
const CSD_SDHC: u128 = 0x400e_0032_5b59_0000_74b3_7f80_0a40_4001;
const CID: u128 = 0x2754_5341_5050_5344_1012_3456_7801_6a01;
// A CSD 1.0 of a 256 MB SDSC card.
const CSD_SDSC: u128 = 0x007f_0032_5f59_00ff_c003_8000_0000_4001;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Sdhc, SdscV1 }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
enum State { Idle, Ready, Ident, Stby, Tran, Data, Rcv, Prg }

#[derive(Default, Clone, Copy)]
struct Faults {
    no_card: bool,
    never_ready: bool,
    // A data CRC error on this block.
    crc_at: Option<u64>,
    hold_dat_until_stop: bool,
    hold_command: bool,
    busy_forever: bool,
    reset_stuck: bool,
    clock_unstable: bool,
    // The card answers no identification command (CMD0 to CMD3, ACMD41) at more than 400 kHz.
    strict_ident: bool,
    // The controller's own divider divides (else it is not wired, as JLQ's driver says of its hardware).
    divider_wired: bool,
    no_switch: bool,
    // Error bits the next CMD12, and the next CMD13, report once.
    stop_status: u32,
    after_status: u32,
    // CMD13s after a write that find the card still programming; `never`: all of them.
    programming: u32,
    never_done: bool,
    // The card holds DAT0 low once in a write, after this many of its blocks, for this many ns (100005-DRV-0176): the
    // controller has taken the later blocks into its buffer and sends them once DAT0 is free.
    stall: Option<(u16, u64)>,
}

#[derive(Clone, Copy, Debug)]
struct Seen { index: u8, arg: u32, hz: u64, four: bool, high: bool, flags: u16, mode: u16, blocks: u16, size: u16 }

// `busy_until`: DAT0 is low until then; `written`: blocks of the last write in the card (ACMD22).
struct SdCard { kind: Kind, state: State, app: bool, tries: u32, ready_after: u32, hs: bool, four: bool, storage: Storage, csd: u128, busy_until: u64, written: u32 }

// The card's sectors, zero until written.
#[derive(Default)]
struct Storage(HashMap<u64, Vec<u8>>);
impl Storage {
    fn get(&self, lba: u64) -> Vec<u8> { self.0.get(&lba).cloned().unwrap_or(vec![0; 512]) }
    fn put(&mut self, lba: u64, data: &[u8]) { self.0.insert(lba, data.to_vec()); }
}

// top_crg's card clock register: bits 15:0 with a write enable each in 31:16.
struct CrgModel { value: Rc<RefCell<u32>>, writes: Vec<u32> }
impl jlq::Crg for CrgModel {
    fn read(&mut self) -> u32 { *self.value.borrow() & 0xFFFF }
    fn write(&mut self, value: u32) {
        self.writes.push(value);
        let enables = value >> 16;
        let mut v = self.value.borrow_mut();
        *v = *v & !enables | value & enables & 0xFFFF;
    }
}

enum Transfer { None, Read { blocks: VecDeque<Vec<u8>>, current: VecDeque<u32>, auto: bool, lba: u64 }, Write { left: u16, size: usize, words: Vec<u32>, lba: u64, auto: bool, held: Vec<(u64, Vec<u8>)> } }

struct Model {
    regs: Vec<u8>,
    int: u32,
    present_busy: u32,
    awaiting_stop: bool,
    resetting: u8, reset_reads: u32,
    stable_reads: u32,
    command_reads: u32, pending_complete: u32,
    crg: Option<Rc<RefCell<u32>>>,
    // The clock the controller's divider divides where top_crg is not modelled.
    base: u64,
    card: SdCard, faults: Faults, seen: Vec<Seen>, transfer: Transfer, busy_reads: u32, done_after_busy: bool,
    writes: Vec<(usize, u8, u32)>,
}

fn place(register: u128, value: u128, high: u32, low: u32) -> u128 {
    let mask = ((1u128 << (high - low + 1)) - 1) << low;
    register & !mask | (value << low) & mask
}

impl Model {
    fn new(kind: Kind, faults: Faults, crg: Option<Rc<RefCell<u32>>>) -> Self {
        let mut regs = vec![0u8; 0x1000];
        let mut put = |at: usize, v: u32, n: usize| for k in 0..n { regs[at + k] = (v >> (8 * k)) as u8; };
        put(CAPABILITIES, CAPS, 4);
        put(CAPABILITIES1, CAPS1, 4);
        put(HOST_VERSION, 0x0005, 2);
        put(jlq::VENDOR_POINTER, VENDOR as u32, 2);
        put(VENDOR, MSHC_ID, 4);
        put(VENDOR + 4, 0x6761_2a2a, 4);
        // As U-Boot leaves it: four lines, high speed, the card clock on, power on.
        put(HOST_CONTROL, (FOUR_BIT | HIGH_SPEED) as u32, 1);
        put(POWER_CONTROL, POWER_330 as u32, 1);
        put(CLOCK_CONTROL, (INTERNAL_ENABLE | INTERNAL_STABLE | CARD_ENABLE) as u32, 2);
        let csd = if kind == Kind::Sdhc { CSD_SDHC } else { CSD_SDSC };
        let card = SdCard { kind, state: State::Tran, app: false, tries: 0, ready_after: 3, hs: true, four: true, storage: Storage::default(), csd, busy_until: 0, written: 0 };
        Model { regs, int: 0, present_busy: 0, awaiting_stop: false, resetting: 0, reset_reads: 0, stable_reads: 0, command_reads: 0, pending_complete: 0, crg, base: 25_000_000, card, faults, seen: vec![],
                transfer: Transfer::None, busy_reads: 0, done_after_busy: false, writes: vec![] }
    }
    fn get(&self, at: usize, n: usize) -> u32 { (0..n).fold(0, |v, k| v | (self.regs[at + k] as u32) << (8 * k)) }
    fn set(&mut self, at: usize, v: u32, n: usize) { for k in 0..n { self.regs[at + k] = (v >> (8 * k)) as u8; } }
    fn sectors(&self) -> u64 { card::sectors(self.card.csd).unwrap() }

    // The card clock now, in Hz: top_crg's (JLQ) or the base divided by the controller's own divider.
    fn hz(&self) -> u64 {
        let clock = self.get(CLOCK_CONTROL, 2) as u16;
        if clock & CARD_ENABLE == 0 { return 0; }
        let n = (clock >> 8 & 0xFF | (clock >> 6 & 3) << 8) as u64;
        let base = match &self.crg {
            Some(crg) => { let v = *crg.borrow(); if v & 1 == 0 { return 0; } 800_000_000 / ((v >> 1 & 0xFFF) as u64 + 1) }
            None => self.base,
        };
        if n == 0 || !self.faults.divider_wired { base } else { base / (2 * n) }
    }

    // R1: the card's state, ready for data, and the application command bit.
    fn r1(&self) -> u32 { (self.card.state as u32) << 9 | 1 << 8 | if self.card.app { 1 << 5 } else { 0 } }

    fn error(&mut self, bits: u32) { self.int |= bits; }

    fn stalled(&self) -> bool { now() < self.card.busy_until }

    // A block the controller sends the card, whose count goes down.
    fn sent(&mut self, lba: u64, bytes: &[u8]) {
        self.card.storage.put(lba, bytes);
        self.card.written += 1;
        let left = self.get(BLOCK_COUNT, 2).saturating_sub(1);
        self.set(BLOCK_COUNT, left, 2);
    }

    // Once DAT0 is free: the blocks held go to the card, and a write whose blocks were all handed over ends.
    fn tick(&mut self) {
        if self.stalled() { return; }
        if self.card.state == State::Prg && self.busy_reads == 0 { self.card.state = State::Tran; }
        let Transfer::Write { left, held, .. } = &mut self.transfer else { return };
        let (left, held) = (*left, std::mem::take(held));
        for (lba, bytes) in held { self.sent(lba, &bytes); }
        if left == 0 { self.transfer = Transfer::None; self.card.state = State::Prg; self.busy_reads = 4; self.done_after_busy = true; }
    }

    // A command as the card answers it.
    fn command(&mut self, flags: u16) {
        let index = (flags >> 8 & 0x3F) as u8;
        let arg = self.get(ARGUMENT, 4);
        let mode = self.get(TRANSFER_MODE, 2) as u16;
        let hz = self.hz();
        let control = self.get(HOST_CONTROL, 1) as u8;
        let (blocks, size) = (self.get(BLOCK_COUNT, 2) as u16, self.get(BLOCK_SIZE, 2) as u16 & 0xFFF);
        self.seen.push(Seen { index, arg, hz, four: control & FOUR_BIT != 0, high: control & HIGH_SPEED != 0, flags, mode, blocks, size });
        assert_eq!(mode & 1, 0, "no DMA");
        assert!(hz > 0, "CMD{} with the card clock off", index);
        self.command_reads = 2;
        let app = std::mem::replace(&mut self.card.app, false);
        let identifying = matches!(index, 0 | 2 | 3 | 8) || (app && index == 41);
        let deaf = self.faults.no_card || (self.faults.strict_ident && identifying && hz > 400_000);
        // A command without a response ends without one, card or not.
        if index == 0 { if !deaf { self.card.state = State::Idle; self.card.tries = 0; self.card.four = false; self.card.hs = false; } self.pending_complete = COMMAND_COMPLETE; return; }
        if deaf { self.pending_complete = COMMAND_TIMEOUT; return; }
        let respond = |m: &mut Model, words: [u32; 4]| { for (k, w) in words.iter().enumerate() { m.set(RESPONSE + 4 * k, *w, 4); } m.pending_complete = COMMAND_COMPLETE; };
        let short = |m: &mut Model, w: u32| respond(m, [w, 0, 0, 0]);
        // A long response as the controller keeps it: bits 127:8 in RESPONSE, shifted down by the CRC's byte.
        let long = |m: &mut Model, r: u128| { let v = r >> 8; respond(m, [v as u32, (v >> 32) as u32, (v >> 64) as u32, (v >> 96) as u32]); };
        let card_rca = (arg >> 16) as u16;
        // A card that still takes a write or programs answers no transfer's command.
        if matches!(index, 17 | 18 | 24 | 25) && matches!(self.card.state, State::Rcv | State::Prg) { self.pending_complete = COMMAND_TIMEOUT; return; }
        // A host line reset after a CRC fault does not send a stop to the card.
        if self.faults.hold_dat_until_stop && matches!(index, 18 | 25) { self.awaiting_stop = true; }
        if index == 12 { self.awaiting_stop = false; }
        match (index, app) {
            (8, _) if self.card.kind == Kind::SdscV1 => self.pending_complete = COMMAND_TIMEOUT,
            (8, _) => short(self, arg & 0xFFF),
            (55, _) => { self.card.app = true; let r = self.r1() | 1 << 5; short(self, r); }
            (41, true) => {
                assert_eq!(arg & 0x00FF_8000, card::OCR_VOLTAGES);
                self.card.tries += 1;
                let ready = !self.faults.never_ready && self.card.tries >= self.card.ready_after;
                let ccs = if self.card.kind == Kind::Sdhc && arg & card::OCR_CCS != 0 { card::OCR_CCS } else { 0 };
                if ready { self.card.state = State::Ready; }
                short(self, 0x00FF_8000 | if ready { card::OCR_READY | ccs } else { 0 });
            }
            (2, _) if self.card.state == State::Ready => { self.card.state = State::Ident; long(self, CID); }
            (3, _) => { self.card.state = State::Stby; short(self, (RCA as u32) << 16 | 0x0500); }
            (9, _) if card_rca == RCA => { let csd = self.card.csd; long(self, csd); }
            (7, _) if card_rca == RCA => { let r = self.r1(); self.card.state = State::Tran; short(self, r); self.busy_reads = 3; self.done_after_busy = true; }
            (6, true) => { self.card.four = arg == 2; let r = self.r1(); short(self, r); }
            (16, _) => { let r = self.r1(); short(self, r); }
            (22, true) => {
                let r = self.r1(); short(self, r);
                let written = self.card.written.to_be_bytes().to_vec();
                self.start_read(vec![written], false, 0);
            }
            (6, false) => {
                let mut status = vec![0u8; 64];
                if !self.faults.no_switch {
                    status[13] = 0x03; // group 1: functions 0 and 1
                    status[16] = if arg & 0x8000_0000 != 0 { self.card.hs = true; 1 } else { 1 };
                    let r = self.r1(); short(self, r);
                    self.start_read(vec![status], false, 0);
                } else { self.pending_complete = COMMAND_TIMEOUT; }
            }
            (17 | 18, _) => {
                let r = self.r1(); short(self, r);
                let lba = if self.card.kind == Kind::Sdhc { arg as u64 } else { arg as u64 / 512 };
                let data: Vec<Vec<u8>> = (0..blocks as u64).map(|k| self.card.storage.get(lba + k)).collect();
                self.card.state = State::Data;
                self.start_read(data, mode & 1 << 2 != 0, lba);
            }
            (24 | 25, _) => {
                let r = self.r1(); short(self, r);
                let lba = if self.card.kind == Kind::Sdhc { arg as u64 } else { arg as u64 / 512 };
                self.card.state = State::Rcv;
                self.card.written = 0;
                self.transfer = Transfer::Write { left: blocks, size: size as usize, words: vec![], lba, auto: mode & 1 << 2 != 0, held: vec![] };
                self.int |= WRITE_READY;
                self.present_busy |= WRITE_ENABLE;
            }
            (12, _) => { self.card.state = if self.stalled() { State::Prg } else { State::Tran }; let r = self.r1() | std::mem::take(&mut self.faults.stop_status); short(self, r); self.busy_reads = 2; self.done_after_busy = true; self.transfer = Transfer::None; }
            (13, _) if card_rca == RCA => {
                let programming = self.faults.never_done || self.faults.programming > 0;
                self.faults.programming = self.faults.programming.saturating_sub(1);
                let r = if programming || self.stalled() { (if programming { State::Prg } else { self.card.state } as u32) << 9 } else { self.r1() } | std::mem::take(&mut self.faults.after_status);
                short(self, r);
            }
            _ => self.pending_complete = COMMAND_TIMEOUT,
        }
        if flags & DATA_PRESENT != 0 { assert_eq!(self.card.four, control & FOUR_BIT != 0, "CMD{} on a bus the card is not on", index); }
    }

    fn start_read(&mut self, blocks: Vec<Vec<u8>>, auto: bool, lba: u64) {
        self.transfer = Transfer::Read { blocks: blocks.into(), current: VecDeque::new(), auto, lba };
        self.next_block();
    }

    // The next block into the buffer, or the transfer's end.
    fn next_block(&mut self) {
        let crc_at = self.faults.crc_at;
        let Transfer::Read { blocks, current, auto, lba } = &mut self.transfer else { return };
        if let Some(block) = blocks.pop_front() {
            if crc_at == Some(*lba) { self.int |= DATA_CRC; self.present_busy &= !READ_ENABLE; return; }
            *lba += 1;
            current.extend(block.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])));
            self.int |= READ_READY;
            self.present_busy |= READ_ENABLE;
        } else {
            let auto = *auto;
            self.transfer = Transfer::None;
            self.present_busy &= !READ_ENABLE;
            if auto { self.auto_stop(); }
            self.card.state = State::Tran;
            self.int |= TRANSFER_COMPLETE;
        }
    }

    fn auto_stop(&mut self) {
        self.seen.push(Seen { index: 12, arg: 0, hz: self.hz(), four: true, high: false, flags: 0, mode: 0, blocks: 0, size: 0 });
    }

    fn present(&mut self) -> u32 {
        self.tick();
        self.settle();
        let mut p = self.present_busy & (READ_ENABLE | WRITE_ENABLE);
        if self.faults.hold_command || self.command_reads > 0 { p |= COMMAND_INHIBIT; }
        if self.awaiting_stop || !matches!(self.transfer, Transfer::None) || self.busy_reads > 0 { p |= DATA_INHIBIT; }
        if self.busy_reads == 0 && !self.stalled() { p |= DAT0; }
        p | 1 << 16 | 0xE << 20
    }

    // The card's busy goes on with each look at the controller.
    fn settle(&mut self) {
        if self.busy_reads > 0 && !self.faults.busy_forever && !self.stalled() {
            self.busy_reads -= 1;
            if self.busy_reads == 0 && self.done_after_busy { self.int |= TRANSFER_COMPLETE; self.done_after_busy = false; if self.card.state == State::Prg { self.card.state = State::Tran; } }
        }
    }

    fn int_read(&mut self) -> u32 {
        self.tick();
        if self.command_reads > 0 { self.command_reads -= 1; if self.command_reads == 0 { self.int |= self.pending_complete; self.pending_complete = 0; } }
        self.settle();
        let enabled = self.get(INT_ENABLE, 4);
        let shown = self.int & enabled;
        shown | if shown & ERRORS != 0 { 1 << 15 } else { 0 }
    }
}

impl Bus for Model {
    fn read8(&mut self, at: usize) -> u8 {
        assert!(at < 0x1000);
        if at == SOFTWARE_RESET {
            if self.resetting != 0 && !self.faults.reset_stuck { self.reset_reads += 1; if self.reset_reads >= 2 { self.resetting = 0; } }
            return self.resetting;
        }
        self.get(at, 1) as u8
    }
    fn read16(&mut self, at: usize) -> u16 {
        assert!(at < 0x1000 && at % 2 == 0);
        if at == CLOCK_CONTROL {
            let mut v = self.get(at, 2) as u16;
            if v & INTERNAL_ENABLE != 0 && !self.faults.clock_unstable { self.stable_reads += 1; if self.stable_reads >= 2 { v |= INTERNAL_STABLE; self.set(at, v as u32, 2); } }
            return v;
        }
        self.get(at, 2) as u16
    }
    fn read32(&mut self, at: usize) -> u32 {
        assert!(at < 0x1000 && at % 4 == 0);
        match at {
            INT_STATUS => self.int_read(),
            PRESENT_STATE => self.present(),
            BUFFER => {
                let Transfer::Read { current, .. } = &mut self.transfer else { panic!("a buffer read with no read") };
                let word = current.pop_front().expect("a word the buffer holds");
                if current.is_empty() { self.present_busy &= !READ_ENABLE; self.next_block(); }
                word
            }
            _ => self.get(at, 4),
        }
    }
    fn write8(&mut self, at: usize, v: u8) {
        assert!(at < 0x1000);
        self.writes.push((at, 1, v as u32));
        if at == SOFTWARE_RESET {
            self.resetting = v; self.reset_reads = 0;
            if v & RESET_ALL != 0 {
                for k in 0x04..0x40 { self.regs[k] = 0; }
                self.set(HOST_CONTROL2, 0, 2);
                self.int = 0; self.transfer = Transfer::None; self.present_busy = 0; self.busy_reads = 0;
            }
            if v & (RESET_COMMAND | RESET_DATA) != 0 { self.int = 0; self.transfer = Transfer::None; self.present_busy = 0; self.command_reads = 0; self.pending_complete = 0; }
            return;
        }
        self.set(at, v as u32, 1);
    }
    fn write16(&mut self, at: usize, v: u16) {
        assert!(at < 0x1000 && at % 2 == 0);
        self.writes.push((at, 2, v as u32));
        if at == CLOCK_CONTROL {
            // Stable stays while the internal clock stays enabled; it comes back after two reads once enabled again.
            self.stable_reads = 0;
            let old = self.get(at, 2) as u16;
            let keep = if v & old & INTERNAL_ENABLE != 0 { old & INTERNAL_STABLE } else { 0 };
            self.set(at, (v & !INTERNAL_STABLE | keep) as u32, 2);
            return;
        }
        self.set(at, v as u32, 2);
        if at == COMMAND { self.command(v); }
    }
    fn write32(&mut self, at: usize, v: u32) {
        assert!(at < 0x1000 && at % 4 == 0);
        self.writes.push((at, 4, v));
        match at {
            INT_STATUS => self.int &= !v,
            BUFFER => {
                let stalled = now() < self.card.busy_until;
                let Transfer::Write { left, size, words, lba, auto, held } = &mut self.transfer else { panic!("a buffer write with no write") };
                words.push(v);
                if words.len() * 4 == *size {
                    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                    let (at, more, auto) = (*lba, *left > 1, *auto);
                    words.clear(); *lba += 1; *left -= 1;
                    let kept = stalled || !held.is_empty();
                    if kept { held.push((at, bytes)); } else { self.sent(at, &bytes); }
                    if let Some((after, ns)) = self.faults.stall { if self.card.written == after as u32 { self.faults.stall = None; self.card.busy_until = now() + ns; } }
                    if more { self.int |= WRITE_READY; } else {
                        self.present_busy &= !WRITE_ENABLE;
                        if auto { self.auto_stop(); }
                        self.tick();
                    }
                } else if words.len() * 4 > *size { panic!("past the block") }
            }
            _ => self.set(at, v, 4),
        }
    }
}

#[derive(Default)]
struct TestClock { ns: u64, sleeps: u64 }
impl host::Clock for TestClock {
    fn now_ns(&mut self) -> u64 { self.ns += 1_000; NOW.with(|now| now.set(self.ns)); self.ns }
    fn sleep(&mut self) { self.sleeps += 1; self.ns += 1_000_000; NOW.with(|now| now.set(self.ns)); }
}

type JlqHost = Sdhci<Model, TestClock, jlq::Jlq<CrgModel>>;

fn jlq_host(kind: Kind, faults: Faults, with_crg: bool) -> (JlqHost, Rc<RefCell<u32>>) {
    let value = Rc::new(RefCell::new(CRG_LEFT));
    let mut model = Model::new(kind, faults, with_crg.then(|| value.clone()));
    let crg = with_crg.then(|| CrgModel { value: value.clone(), writes: vec![] });
    let platform = jlq::Jlq::new(&mut model, 0x1000, crg, jlq::LEFT_HZ);
    (Sdhci::new(model, TestClock::default(), platform), value)
}

fn ready(kind: Kind, faults: Faults) -> (JlqHost, card::Card) {
    let (mut host, _) = jlq_host(kind, faults, true);
    let card = card::init(&mut host).expect("the card set up");
    (host, card)
}

fn indices(seen: &[Seen]) -> Vec<u8> { seen.iter().map(|s| s.index).collect() }

#[test]
fn the_card_is_set_up_as_the_phone_showed_it() {
    let (host, card) = ready(Kind::Sdhc, Faults::default());
    let m = &host.bus;
    // CMD0, CMD8, CMD55/ACMD41 until ready, CMD2, CMD3, CMD9, CMD7, ACMD6, CMD16, CMD6's query and switch.
    assert_eq!(indices(&m.seen), [0, 8, 55, 41, 55, 41, 55, 41, 2, 3, 9, 7, 55, 6, 16, 6, 6]);
    assert_eq!((m.seen[1].arg, m.seen[3].arg), (0x1AA, 0x4030_0000), "CMD8 0x1aa and ACMD41 0x40300000, as on the phone");
    // Identified and selected at 400 kHz exactly (top_crg divider 1999), on one line until ACMD6; CMD6 at 25 MHz
    // (divider 31) on four.
    assert!(m.seen[..=14].iter().all(|s| s.hz == 400_000), "{:?}", &m.seen[..15]);
    assert!(m.seen[..=13].iter().all(|s| !s.four) && m.seen[14..].iter().all(|s| s.four));
    assert!(m.seen[15..].iter().all(|s| s.hz == 25_000_000 && !s.high));
    assert_ne!(m.get(HOST_CONTROL, 1) as u8 & HIGH_SPEED, 0, "HIGH_SPEED once the card switched, as U-Boot sets it");
    assert_eq!(*host.platform.crg.as_ref().unwrap().value.borrow(), 31 << 1 | 1, "top_crg's divider 31, gate open");
    assert_eq!(host.hz, 25_000_000, "the board's fastest: high speed stays at 25 MHz");
    assert_eq!(card, card::Card { rca: RCA, blocks: true, version2: true, sectors: 29876 * 1024, cid: CID & !0xFF, csd: CSD_SDHC & !0xFF, four_bit: true, high_speed: true, protected: false });
    assert_eq!(card::product(card.cid).0, *b"APPSD");
    // The controller strips the CRC byte of a long response: it reads back as 0.
    // Powered at 3.3 V, every status enabled and none signalled, no DMA, the controller's own divider at 0.
    assert_eq!((m.get(POWER_CONTROL, 1), m.get(INT_ENABLE, 4), m.get(SIGNAL_ENABLE, 4)), (0x0F, ENABLED, 0));
    assert_eq!(m.get(HOST_CONTROL, 1) as u8 & DMA_SELECT, 0);
    assert_eq!(m.get(CLOCK_CONTROL, 2) as u16 & 0xFFC0, 0, "no divider of the controller's own");
    assert!(m.seen.iter().all(|s| s.mode & 1 == 0));
}

#[test]
fn the_phy_and_the_vendor_area_are_set_as_u_boot_sets_them() {
    let (host, _) = ready(Kind::Sdhc, Faults::default());
    let m = &host.bus;
    assert_eq!(host.platform.vendor, Some(VENDOR));
    // Half a 25 MHz period in 55 ps elements is past the line: 255, EXTDLY, DC 126; the update bit cleared after.
    assert_eq!((host.platform.drive, m.get(jlq::CLKDL_CNFG, 4), m.get(jlq::CLKDL_DC, 4)), (255, jlq::CLKDL_EXTDLY, 126));
    let cnfg: Vec<u32> = m.writes.iter().filter(|w| w.0 == jlq::CLKDL_CNFG).map(|w| w.2).collect();
    assert_eq!(cnfg[..2], [jlq::CLKDL_EXTDLY | jlq::CLKDL_UPDATE_DC, jlq::CLKDL_EXTDLY]);
    assert_eq!(m.get(jlq::SMPLDL_CNFG, 4), jlq::SMPLDL_BYPASS);
    assert_ne!(m.get(VENDOR + jlq::AT_CTRL, 4) & jlq::SW_TUNE_EN, 0);
    assert_ne!(m.get(VENDOR + jlq::MSHC_CTRL, 1) as u8 & jlq::CMD_CONFLICT_CHECK, 0);
    assert_eq!(m.get(HOST_CONTROL2, 2) as u16 & (TUNED_CLOCK | EXECUTE_TUNING), 0);
    // Each clock is set with the card clock stopped: CLOCK_CONTROL 0 before top_crg is written.
    let stops = m.writes.iter().filter(|w| w.0 == CLOCK_CONTROL && w.2 == 0).count();
    assert_eq!(stops, 3, "identification, default speed, high speed");
    // top_crg: only its card clock register, with the write enables of the divider; the gate already open.
    let writes = &host.platform.crg.as_ref().unwrap().writes;
    assert!(writes.iter().all(|w| w >> 17 & 0xFFF == 0xFFF && w & (1 << 16) == 0), "{:x?}", writes);
}

#[test]
fn sectors_move_through_the_buffer_port() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    let data: Vec<u8> = (0..128 * 512).map(|k| (k * 7 + k / 512) as u8).collect();
    card::write(&mut host, &card, 100, 128, &data).expect("128 sectors written");
    card::write(&mut host, &card, 99, 1, &data[..512]).expect("one sector written");
    assert_eq!((100..228).flat_map(|lba| host.bus.card.storage.get(lba)).collect::<Vec<u8>>(), data);
    let mut out = vec![0u8; 128 * 512];
    card::read(&mut host, &card, 100, 128, &mut out).expect("128 sectors read");
    assert_eq!(out, data);
    let mut one = vec![0u8; 512];
    card::read(&mut host, &card, 99, 1, &mut one).expect("one sector read");
    assert_eq!(one, data[..512]);
    // CMD25 and CMD18 with the controller's CMD12, block count and size set; CMD24 and CMD17 alone.
    let s: Vec<&Seen> = host.bus.seen.iter().filter(|s| matches!(s.index, 17 | 18 | 24 | 25)).collect();
    assert_eq!(s.iter().map(|s| (s.index, s.arg, s.blocks, s.size)).collect::<Vec<_>>(), [(25, 100, 128, 512), (24, 99, 1, 512), (18, 100, 128, 512), (17, 99, 1, 512)]);
    assert_eq!(s[0].mode, BLOCK_COUNT_ENABLE | MULTI);
    assert_eq!(s[2].mode, BLOCK_COUNT_ENABLE | MULTI | READ);
    assert_eq!((s[1].mode, s[3].mode), (BLOCK_COUNT_ENABLE, BLOCK_COUNT_ENABLE | READ));
    assert_eq!(s[3].flags, 17 << 8 | RESPONSE_48 | CHECK_CRC | CHECK_INDEX | DATA_PRESENT);
    // After several blocks the driver's own CMD12 (R1b), as U-Boot's: no Auto CMD12.
    let stops: Vec<&Seen> = host.bus.seen.iter().filter(|s| s.index == 12).collect();
    assert_eq!(stops.len(), 2);
    assert!(stops.iter().all(|s| s.flags == 12 << 8 | RESPONSE_48_BUSY | CHECK_CRC | CHECK_INDEX));
    assert!(host.bus.seen.iter().all(|s| s.mode & 1 << 2 == 0));
    // The last sector, and none past it.
    let end = card.sectors - 1;
    card::write(&mut host, &card, end, 1, &data[..512]).unwrap();
    card::read(&mut host, &card, end, 1, &mut one).unwrap();
    assert_eq!(card::read(&mut host, &card, end, 2, &mut out), Err(card::Error::Range));
    assert_eq!(card::write(&mut host, &card, card.sectors, 1, &data), Err(card::Error::Range));
}

// 100005-DRV-0162: a write is done once the card's status after it says so.
#[test]
fn a_write_asks_the_cards_status_after_it() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    let data = vec![0x11u8; 4 * 512];
    let from = host.bus.seen.len();
    card::write(&mut host, &card, 40, 4, &data).unwrap();
    card::write(&mut host, &card, 50, 1, &data).unwrap();
    assert_eq!(indices(&host.bus.seen[from..]), [25, 12, 13, 24, 13]);
    assert!(host.bus.seen[from..].iter().filter(|s| s.index == 13).all(|s| s.arg == (RCA as u32) << 16 && s.flags == 13 << 8 | RESPONSE_48 | CHECK_CRC | CHECK_INDEX));
    let from = host.bus.seen.len();
    let mut out = vec![0u8; 4 * 512];
    card::read(&mut host, &card, 40, 4, &mut out).unwrap();
    assert_eq!(indices(&host.bus.seen[from..]), [18, 12], "a read asks nothing after its CMD12");
}

#[test]
fn an_error_in_cmd12s_status_or_cmd13s_only_fails_the_write() {
    let data = vec![0x22u8; 4 * 512];
    for bit in [1 << 19, 1 << 20, 1 << 21, 1 << 26] {
        let (mut host, card) = ready(Kind::Sdhc, Faults::default());
        host.bus.faults.stop_status = bit;
        match card::write(&mut host, &card, 40, 4, &data) {
            Err(card::Error::Fault(f)) => assert_eq!((f.what, f.index, f.response & card::R1_ERRORS), (What::Status, 12, bit)),
            other => panic!("{:?}", other),
        }
        assert_eq!(indices(&host.bus.seen).last(), Some(&13), "the card is asked after an error too");
        for (count, before) in [(4, 12), (1, 24)] {
            host.bus.faults.after_status = bit;
            match card::write(&mut host, &card, 40, count, &data) {
                Err(card::Error::Fault(f)) => assert_eq!((f.what, f.index, f.arg, f.response & card::R1_ERRORS), (What::Status, 13, (RCA as u32) << 16, bit)),
                other => panic!("{:?}", other),
            }
            assert_eq!(indices(&host.bus.seen).into_iter().rev().take(2).collect::<Vec<_>>(), [13, before]);
        }
        card::write(&mut host, &card, 40, 4, &data).expect("the next write, with nothing reported");
    }
    // OUT_OF_RANGE after several blocks to the card's last is no error, as for the commands' own statuses.
    let (mut host, card) = ready(Kind::Sdhc, Faults { stop_status: 1 << 31, after_status: 1 << 31, ..Faults::default() });
    card::write(&mut host, &card, card.sectors - 4, 4, &data).unwrap();
}

#[test]
fn an_error_in_cmd12s_status_fails_a_read() {
    let (mut host, card) = ready(Kind::Sdhc, Faults { stop_status: 1 << 21, ..Faults::default() });
    let mut out = vec![0u8; 4 * 512];
    assert!(matches!(card::read(&mut host, &card, 40, 4, &mut out), Err(card::Error::Fault(f)) if f.what == What::Status && f.index == 12));
    card::read(&mut host, &card, 40, 4, &mut out).unwrap();
}

#[test]
fn a_card_that_programs_on_is_asked_until_it_is_done_and_its_errors_are_kept() {
    let data = vec![0x33u8; 512];
    let (mut host, card) = ready(Kind::Sdhc, Faults { programming: 5, ..Faults::default() });
    card::write(&mut host, &card, 9, 1, &data).unwrap();
    assert_eq!(host.bus.seen.iter().filter(|s| s.index == 13).count(), 6);
    // The error is said once, while the card still programs: it fails the write once the card is done.
    host.bus.faults.programming = 3;
    host.bus.faults.after_status = 1 << 19;
    assert!(matches!(card::write(&mut host, &card, 9, 1, &data), Err(card::Error::Fault(f)) if f.what == What::Status && f.index == 13 && f.response & 1 << 19 != 0));
    assert_eq!(host.bus.seen.iter().filter(|s| s.index == 13).count(), 6 + 4);
    // Never done: a deadline, and the wait sleeps past its spin.
    host.bus.faults.never_done = true;
    let (start, sleeps) = (host.clock.ns, host.clock.sleeps);
    assert!(matches!(card::write(&mut host, &card, 9, 1, &data), Err(card::Error::Fault(f)) if f.what == What::Deadline(Stage::Busy) && f.index == 13));
    let took = host.clock.ns - start;
    assert!(took >= host::WRITE_NS && took < host::WRITE_NS + 100_000_000 && host.clock.sleeps > sleeps + 100, "{took} ns");
}

fn pattern(sectors: usize, seed: usize) -> Vec<u8> { (0..sectors * 512).map(|k| (k * 7 + k / 512 + seed) as u8).collect() }
fn stored(host: &JlqHost, from: u64, count: u64) -> Vec<u8> { (from..from + count).flat_map(|lba| host.bus.card.storage.get(lba)).collect() }

// 100005-DRV-0176: 32 sectors, the card's DAT0 low after the first 16 while the controller holds the rest, as a POCO
// C40's card was seen (100005-MOB-0091's run 206).
#[test]
fn a_card_busy_for_seconds_inside_a_write_finishes_it() {
    for seconds in [1, 3, 9] {
        for after in [1, 16, 32] {
            let (mut host, card) = ready(Kind::Sdhc, Faults { stall: Some((after, seconds * 1_000_000_000)), ..Faults::default() });
            let (from, start, data) = (host.bus.seen.len(), host.clock.ns, pattern(32, 1));
            card::write(&mut host, &card, 210_328, 32, &data).unwrap_or_else(|e| panic!("{seconds} s after {after} blocks: {e:?}"));
            assert!(host.clock.ns - start >= seconds * 1_000_000_000);
            assert!(stored(&host, 210_328, 32) == data);
            assert_eq!(indices(&host.bus.seen[from..]), [25, 12, 13]);
        }
        // One sector: the card programs it that long.
        let (mut host, card) = ready(Kind::Sdhc, Faults { stall: Some((1, seconds * 1_000_000_000)), ..Faults::default() });
        card::write(&mut host, &card, 5, 1, &pattern(1, 2)).unwrap();
        assert!(stored(&host, 5, 1) == pattern(1, 2));
    }
}

fn write_fault(host: &mut JlqHost, card: &card::Card, lba: u64, count: usize, data: &[u8]) -> Fault {
    match card::write(host, card, lba, count, data) { Err(card::Error::Fault(f)) => f, other => panic!("{other:?}") }
}

// Past the write's deadline: the failure says how far the blocks came, and the next request finds the card ready.
#[test]
fn a_write_past_its_deadline_says_how_far_it_came_and_leaves_the_card_ready() {
    let limit = host::WRITE_NS + 32 * host::BLOCK_NS;
    let (mut host, card) = ready(Kind::Sdhc, Faults { stall: Some((16, limit + 1_000_000_000)), ..Faults::default() });
    let (from, start, data) = (host.bus.seen.len(), host.clock.ns, pattern(32, 3));
    let fault = write_fault(&mut host, &card, 210_328, 32, &data);
    assert_eq!((fault.what, fault.index, fault.raw, fault.limit_ns), (What::Deadline(Stage::Done), 25, 0, limit));
    assert_eq!(fault.moved, host::Moved { asked: 32, handed: 32, left: Some(16), stop: Some(Ok(0x0E00 | 1 << 8)) }, "all in the controller, half of them on the card, which programs on");
    assert_eq!(fault.status & (DATA_INHIBIT | DAT0), DATA_INHIBIT, "DAT0 is the card's");
    assert_eq!(card::after_failed_write(&mut host, &card), card::After::Ready(Some(16)));
    assert!(host.clock.ns - start < limit + 2 * host::BUSY_NS);
    assert_eq!(indices(&host.bus.seen[from..]), [25, 12, 13, 55, 22]);
    assert!(stored(&host, 210_328, 16) == data[..16 * 512] && stored(&host, 210_344, 16).iter().all(|&b| b == 0));
    card::write(&mut host, &card, 210_328, 32, &data).expect("the next write");
    assert!(stored(&host, 210_328, 32) == data);
}

// A card that never comes back costs the client its write's deadline and two short waits, no more.
#[test]
fn a_card_that_stays_busy_is_told_within_fifteen_seconds() {
    let (mut host, card) = ready(Kind::Sdhc, Faults { stall: Some((4, 60_000_000_000)), ..Faults::default() });
    let (start, data) = (host.clock.ns, pattern(32, 4));
    let fault = write_fault(&mut host, &card, 100, 32, &data);
    assert_eq!((fault.what, fault.moved.stop), (What::Deadline(Stage::Done), Some(Err(()))), "CMD12 finds the card busy too, and the first failure stays");
    assert!(matches!(card::after_failed_write(&mut host, &card), card::After::Busy(status) if status >> 9 & 15 == State::Prg as u32));
    assert!(host.clock.ns - start < 15_000_000_000, "{} ns", host.clock.ns - start);
    // A request while the card programs fails soon; one after it is served.
    let (start, mut out) = (host.clock.ns, vec![0u8; 512]);
    assert!(card::read(&mut host, &card, 100, 1, &mut out).is_err());
    assert!(host.clock.ns - start < 3_000_000_000);
    host.clock.ns += 60_000_000_000;
    host::Clock::sleep(&mut host.clock);
    card::read(&mut host, &card, 100, 1, &mut out).expect("the card is done");
    assert!(out == data[..512]);
}

// The card still takes blocks (a lost CMD12, or one sector): CMD12 ends it before the next request.
#[test]
fn a_card_left_in_a_transfer_is_stopped() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    host.bus.card.state = State::Rcv;
    let from = host.bus.seen.len();
    assert!(matches!(card::after_failed_write(&mut host, &card), card::After::Ready(_)));
    assert_eq!(indices(&host.bus.seen[from..])[..3], [13, 12, 13]);
    // No card: said at once.
    host.bus.faults.no_card = true;
    let start = host.clock.ns;
    assert_eq!(card::after_failed_write(&mut host, &card), card::After::Silent);
    assert!(host.clock.ns - start < 10_000_000);
}

#[test]
fn a_slow_write_is_said_at_a_second_and_at_twice_the_last() {
    let mut slow = card::Slow::default();
    assert_eq!([999, 1000, 1999, 2000, 3999, 9000, 9000].map(|ms| slow.first(ms)), [false, true, false, true, false, true, false]);
}

#[test]
fn an_sd_1_card_is_addressed_by_bytes() {
    let (mut host, card) = ready(Kind::SdscV1, Faults::default());
    assert_eq!(indices(&host.bus.seen)[..8], [0, 8, 55, 41, 55, 41, 55, 41]);
    assert_eq!(host.bus.seen[3].arg, card::OCR_VOLTAGES, "no HCS after no answer to CMD8");
    assert!(!card.version2 && !card.blocks && !card.high_speed);
    assert_eq!(host.hz, 25_000_000);
    let data = vec![0xA5u8; 1024];
    card::write(&mut host, &card, 3, 2, &data).unwrap();
    let mut out = vec![0u8; 1024];
    card::read(&mut host, &card, 3, 2, &mut out).unwrap();
    assert_eq!(out, data);
    assert_eq!(host.bus.seen.iter().rev().filter(|s| !matches!(s.index, 12 | 13)).take(2).map(|s| (s.index, s.arg)).collect::<Vec<_>>(), [(18, 1536), (25, 1536)]);
}

#[test]
fn an_empty_slot_is_said_as_no_answer() {
    let (mut host, _) = jlq_host(Kind::Sdhc, Faults { no_card: true, ..Faults::default() }, true);
    match card::init(&mut host) {
        Err(Failure::Fault(Step::Ready, fault)) => {
            assert!(fault.no_answer(), "{:?}", fault);
            assert_ne!(fault.raw & COMMAND_TIMEOUT, 0, "the raw status keeps the controller's own bit");
            assert_eq!(fault.index, 55);
        }
        other => panic!("{:?}", other),
    }
    // Each failed command reset the command and data lines.
    assert!(host.bus.writes.iter().filter(|w| w.0 == SOFTWARE_RESET && w.2 == (RESET_COMMAND | RESET_DATA) as u32).count() >= 2);
}

#[test]
fn a_data_crc_error_is_answered_and_the_next_read_works() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    host.bus.faults.crc_at = Some(203);
    let mut out = vec![0u8; 8 * 512];
    match card::read(&mut host, &card, 200, 8, &mut out) {
        Err(card::Error::Fault(fault)) => {
            assert_eq!((fault.what, fault.index, fault.arg), (What::Errors, 18, 200));
            assert_eq!(fault.rint, host::DATA_CRC);
            assert_ne!(fault.raw & DATA_CRC, 0);
        }
        other => panic!("{:?}", other),
    }
    // The lines reset, then CMD12 stops the card; the next read finds both ready.
    let tail: Vec<u8> = indices(&host.bus.seen).into_iter().rev().take(2).collect();
    assert_eq!(tail, [12, 18]);
    host.bus.faults.crc_at = None;
    card::read(&mut host, &card, 200, 8, &mut out).expect("a read after the error");
}

#[test]
fn cmd12_stops_multi_block_writes_and_reads_while_dat_is_inhibited() {
    let (mut host, card) = ready(Kind::Sdhc, Faults { hold_dat_until_stop: true, ..Faults::default() });
    let start = host.bus.seen.len();
    let data = [0x35; 1024];
    let mut out = [0; 1024];
    card::write(&mut host, &card, 120, 2, &data).unwrap();
    card::read(&mut host, &card, 120, 2, &mut out).unwrap();
    assert_eq!(out, data);
    assert_eq!(indices(&host.bus.seen[start..]), [25, 12, 13, 18, 12], "CMD13 after the write (100005-DRV-0162)");
    assert_eq!(host.bus.present() & DATA_INHIBIT, 0);
}

#[test]
fn cmd12_after_crc_releases_dat_and_preserves_the_first_fault() {
    let (mut host, card) = ready(Kind::Sdhc, Faults { hold_dat_until_stop: true, ..Faults::default() });
    let start = host.bus.seen.len();
    host.bus.faults.crc_at = Some(121);
    let mut out = [0; 1024];
    let Err(card::Error::Fault(fault)) = card::read(&mut host, &card, 120, 2, &mut out) else { panic!("expected data CRC"); };
    assert_eq!((fault.index, fault.what, fault.rint), (18, What::Errors, host::DATA_CRC));
    assert_eq!(indices(&host.bus.seen[start..]), [18, 12]);
    host.bus.faults.crc_at = None;
    card::read(&mut host, &card, 120, 2, &mut out).unwrap();
    assert_eq!(indices(&host.bus.seen[start..]), [18, 12, 18, 12]);
}

#[test]
fn cmd12_respects_command_inhibit_and_select_still_requires_free_dat() {
    for (index, inhibit) in [(12, COMMAND_INHIBIT), (7, DATA_INHIBIT)] {
        let (mut host, _) = ready(Kind::Sdhc, Faults::default());
        let start = host.bus.seen.len();
        host.bus.faults.hold_command = inhibit == COMMAND_INHIBIT;
        host.bus.awaiting_stop = inhibit == DATA_INHIBIT;
        let command = host::Command::new(index, 0, host::Response::Busy);
        let fault = host.send(&command, host::Data::None).unwrap_err();
        assert_eq!((fault.index, fault.what), (index, What::Deadline(Stage::Command)));
        assert_ne!(fault.status & inhibit, 0);
        assert_eq!(host.bus.seen.len(), start);
    }
}

#[test]
fn cmd12_still_times_out_if_the_card_never_finishes_the_stop() {
    let (mut host, _) = ready(Kind::Sdhc, Faults::default());
    let start = host.bus.seen.len();
    host.bus.awaiting_stop = true;
    host.bus.faults.busy_forever = true;
    let command = host::Command::new(12, 0, host::Response::Busy);
    let fault = host.send(&command, host::Data::None).unwrap_err();
    assert_eq!((fault.index, fault.what), (12, What::Deadline(Stage::Busy)));
    assert_eq!(indices(&host.bus.seen[start..]), [12]);
}

#[test]
fn a_card_busy_forever_is_a_deadline() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    host.bus.faults.busy_forever = true;
    let data = vec![1u8; 512];
    match card::write(&mut host, &card, 5, 1, &data) {
        Err(card::Error::Fault(fault)) => assert_eq!((fault.what, fault.index, fault.limit_ns), (What::Deadline(Stage::Done), 24, host::WRITE_NS + host::BLOCK_NS)),
        other => panic!("{:?}", other),
    }
    assert!(host.clock.sleeps > 0, "the wait slept past its spin");
}

#[test]
fn a_reset_or_a_clock_that_never_ends_is_said() {
    let (mut host, _) = jlq_host(Kind::Sdhc, Faults { reset_stuck: true, ..Faults::default() }, true);
    assert!(matches!(card::init(&mut host), Err(Failure::Fault(Step::Start, Fault { what: What::Deadline(Stage::Reset), .. }))));
    let (mut host, _) = jlq_host(Kind::Sdhc, Faults { clock_unstable: true, ..Faults::default() }, true);
    assert!(matches!(card::init(&mut host), Err(Failure::Fault(Step::Clock, Fault { what: What::Deadline(Stage::Clock), .. }))));
    let (mut host, _) = jlq_host(Kind::Sdhc, Faults { never_ready: true, ..Faults::default() }, true);
    assert!(matches!(card::init(&mut host), Err(Failure::NotReady(0x00FF_8000))));
}

#[test]
fn a_failed_switch_leaves_default_speed() {
    let (mut host, card) = ready(Kind::Sdhc, Faults { no_switch: true, ..Faults::default() });
    assert!(!card.high_speed);
    assert!(!host.bus.seen.last().unwrap().high);
    let mut out = vec![0u8; 4096];
    card::read(&mut host, &card, 0, 8, &mut out).expect("read after the failed switch");
}

#[test]
fn without_top_crg_the_controllers_divider_divides_the_clock_left() {
    // Where the divider divides, the card is identified at 390 kHz (25 MHz / 64).
    let (mut host, _) = jlq_host(Kind::Sdhc, Faults { divider_wired: true, strict_ident: true, ..Faults::default() }, false);
    let card = card::init(&mut host).expect("identified by the controller's divider");
    assert!(host.bus.seen[..=11].iter().all(|s| s.hz == 390_625), "{:?}", &host.bus.seen[..12]);
    assert_eq!(host.bus.get(CLOCK_CONTROL, 2) as u16 & 0xFFC0, 0, "undivided at 25 MHz");
    assert!(card.high_speed);
    // Where it does not (JLQ's driver says so of its hardware), identification runs at the 25 MHz left: a card that
    // needs 400 kHz does not answer, which is why init lends top_crg's register.
    let (mut host, _) = jlq_host(Kind::Sdhc, Faults { divider_wired: false, strict_ident: true, ..Faults::default() }, false);
    assert!(matches!(card::init(&mut host), Err(Failure::Fault(Step::Ready, f)) if f.no_answer()));
    let (mut host, _) = jlq_host(Kind::Sdhc, Faults { divider_wired: false, ..Faults::default() }, false);
    card::init(&mut host).expect("a card that takes 25 MHz from the start");
}

#[test]
fn only_the_microsd_host_is_driven() {
    assert_eq!(jlq::refused(jlq::SD_HOST, CAPS), None);
    assert!(jlq::refused(jlq::EMMC_HOST, CAPS).unwrap().contains("eMMC"));
    assert!(jlq::refused(0x3445_7000, CAPS).is_some());
    assert!(jlq::refused(0, CAPS).is_some());
    // Even at the microSD's address: an embedded slot or an 8-bit bus is an eMMC's.
    assert!(jlq::refused(jlq::SD_HOST, CAPS | 1 << 30).is_some());
    assert!(jlq::refused(jlq::SD_HOST, CAPS | EIGHT_BIT_BUS).is_some());
    assert_eq!(slot_type(CAPS), 0, "the phone's microSD host says a removable slot");
}

#[test]
fn each_command_settles_a_millisecond_as_u_boots_glue_waits() {
    let (mut host, card) = ready(Kind::Sdhc, Faults::default());
    let before = (host.clock.ns, host.bus.seen.len());
    let mut one = vec![0u8; 512];
    card::read(&mut host, &card, 0, 1, &mut one).unwrap();
    assert_eq!(host.bus.seen.len(), before.1 + 1);
    assert!(host.clock.ns - before.0 >= jlq::SETTLE_NS);
}

#[test]
fn the_clocks_arithmetic() {
    assert_eq!(jlq::crg_divider(400_000), (1999, 400_000));
    assert_eq!(jlq::crg_divider(25_000_000), (31, 25_000_000));
    assert_eq!(jlq::crg_divider(50_000_000), (15, 50_000_000));
    assert_eq!(jlq::crg_divider(400_000_000), (3, 200_000_000), "never past 200 MHz");
    assert_eq!(jlq::crg_divider(100_000), (0xFFF, 195_312), "the slowest");
    assert_eq!(jlq::drive_delay(400_000), 255);
    assert_eq!(jlq::drive_delay(25_000_000), 255);
    assert_eq!(jlq::drive_delay(200_000_000), 45);
    // SDHCI 3.00 and later: base / 2N; 2.00: a power of two.
    assert_eq!(divider(200_000_000, 400_000, 2), (250 << 8, 400_000));
    assert_eq!(divider(200_000_000, 100_000, 5), ((1000 & 0xFF) << 8 | (1000 >> 8) << 6, 100_000));
    assert_eq!(divider(25_000_000, 25_000_000, 5), (0, 25_000_000));
    assert_eq!(divider(52_000_000, 400_000, 1), (0x80 << 8, 203_125));
    assert_eq!(divider(52_000_000, 25_000_000, 1), (2 << 8, 13_000_000), "26 MHz is past 25");
    // The SDHCI's error bits in host.rs's names.
    assert_eq!(errors(COMMAND_TIMEOUT), host::RESPONSE_TIMEOUT);
    assert_eq!(errors(COMMAND_CRC | DATA_END_BIT), host::RESPONSE_CRC | host::END_BIT);
    assert_eq!(errors(DATA_TIMEOUT | AUTO_CMD), host::DATA_TIMEOUT | host::RESPONSE_ERROR);
    assert_eq!(errors(1 << 27), host::RESPONSE_ERROR);
    assert_eq!(errors(COMMAND_COMPLETE), 0);
}

// A standard SDHCI 3.00 whose own divider makes the clock from the capabilities' 50 MHz base: QEMU's sdhci-pci's case.
#[test]
fn a_standard_host_divides_its_own_base_clock() {
    let mut model = Model::new(Kind::Sdhc, Faults { divider_wired: true, strict_ident: true, ..Faults::default() }, None);
    model.set(CAPABILITIES, 0x0000_3200 | 1 << 24, 4); // 50 MHz, 3.3 V
    model.set(HOST_VERSION, 0x0002, 2);
    model.base = 50_000_000;
    let platform = Standard { base_hz: Some(50_000_000), max_hz: HIGH_HZ };
    let mut host = Sdhci::new(model, TestClock::default(), platform);
    let card = card::init(&mut host).expect("set up");
    assert!(card.high_speed && card.four_bit);
    assert_eq!(host.hz, 50_000_000);
    let data = vec![0x3Cu8; 4096];
    card::write(&mut host, &card, 7, 8, &data).unwrap();
    let mut out = vec![0u8; 4096];
    card::read(&mut host, &card, 7, 8, &mut out).unwrap();
    assert_eq!(out, data);
}
