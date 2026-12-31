// OHCI host controllers (100004-DRV-0067): each Allwinner SoC's EHCI has one as its companion, 0x400 bytes after its
// registers in the page init lends whole, for the full- and low-speed devices EHCI hands over; one on its own is driven
// the same way. Polled like ehci.rs: control and bulk transfers through endpoint descriptors on their lists, interrupt
// IN endpoints through queues of transfer descriptors on the periodic list, which every frame visits; root hub ports,
// and full-speed hubs behind them. Written from the OpenHCI specification 1.0a; tests/usb_ohci_host.rs runs this file
// against a model of the controller.
use alloc::vec::Vec;
use crate::classes::{barrier, PortTries, GONE};
use crate::revive;
use crate::xhci::{control_attempts, wait_for};
use crate::{speed_name, Iface, CLASS_HUB, MAX_INTERFACES};
use mind::dev::{Dma, Mmio};
use mind::usb::{EndpointInfo, Interface, CONTROL_MAX, MAX_ENDPOINTS};

// The operational registers (7.1-7.4), from the controller's base.
const REVISION: usize = 0x00; const CONTROL: usize = 0x04; const COMMAND: usize = 0x08; const STATUS: usize = 0x0C;
const DISABLE: usize = 0x14; const HCCA_AT: usize = 0x18; const CONTROL_HEAD: usize = 0x20; const CONTROL_CURRENT: usize = 0x24;
const BULK_HEAD: usize = 0x28; const BULK_CURRENT: usize = 0x2C; const FM_INTERVAL: usize = 0x34; const FM_NUMBER: usize = 0x3C;
const PERIODIC_START: usize = 0x40; const LS_THRESHOLD: usize = 0x44; const RH_A: usize = 0x48; const RH_B: usize = 0x4C;
const RH_STATUS: usize = 0x50; const RH_PORT: usize = 0x54;
// HcControl: control/bulk ratio 4:1, the periodic, control and bulk lists on, the functional state, the SMM routing.
const RATIO: u32 = 3; const PLE: u32 = 1 << 2; const CLE: u32 = 1 << 4; const BLE: u32 = 1 << 5; const OPERATIONAL: u32 = 2 << 6; const HCFS: u32 = 3 << 6; const IR: u32 = 1 << 8;
// HcCommandStatus: reset, the control and bulk lists filled, the ownership change request.
const HCR: u32 = 1; const CLF: u32 = 2; const BLF: u32 = 4; const OCR: u32 = 8;
// HcInterruptStatus: a frame started, an unrecoverable error; every status bit, and with the master enable.
const SF: u32 = 4; const UE: u32 = 0x10; const ALL: u32 = 0x4000_007F; const EVERY_INTERRUPT: u32 = 0xC000_007F;
// HcRhStatus written: power on every port of a hub without port switches.
const SET_GLOBAL_POWER: u32 = 1 << 16;
// HcRhPortStatus as read: connected, enabled, low speed, the connection and reset changes, every change; as written,
// the actions (7.4.4): writing a read value back would clear the enable (bit 0) and suspend a port (bit 2).
const CCS: u32 = 1; const PES: u32 = 2; const LSDA: u32 = 0x200; const CSC: u32 = 1 << 16; const PRSC: u32 = 1 << 20; const CHANGES: u32 = 0x1F << 16;
const SET_RESET: u32 = 0x10; const SET_POWER: u32 = 0x100;

// Endpoint descriptor (4.2), 16 bytes: address, endpoint number, direction from the TDs (0), low speed, skip and packet
// size; the tail, the head with its toggle carry and halt, the next.
const ED: usize = 16; const LOW: u32 = 1 << 13; const SKIP: u32 = 1 << 14; const HALTED: u32 = 1; const CARRY: u32 = 2;
// General transfer descriptor (4.3.1), 16 bytes: rounding (a short packet ends it, no error), the PID, no interrupt, the
// toggle (from the ED's carry, or DATA0 or DATA1 here), the condition code not accessed yet; buffer, next, buffer end.
const TD: usize = 16;
const ROUNDING: u32 = 1 << 18; const PID_SETUP: u32 = 0; const PID_OUT: u32 = 1 << 19; const PID_IN: u32 = 2 << 19; const NO_INTERRUPT: u32 = 7 << 21;
const DATA0: u32 = 2 << 24; const DATA1: u32 = 3 << 24; const TOGGLE_HERE: u32 = 2 << 24; const NOT_ACCESSED: u32 = 0xF << 28;

// The controller's area of a DMA region, from its offset there (page aligned): the HCCA, EDs, TDs and buffers.
const HCCA: usize = 0x0000; // 256 bytes: the 32 interrupt lists, the frame number and the done head
const EDS: usize = 0x0400; const MAX_EDS: usize = 64;
const TDS: usize = 0x1000; const MAX_TDS: usize = 256;
pub const SMALL: usize = 0x2000; // control data, up to CONTROL_MAX
const SETUP: usize = 0x3000; // the setup packet
const REPORTS: usize = 0x4000; const REPORT: usize = 64; // interrupt report buffers, RING per armed endpoint
// Reports of several packets that end with a short one: up to LONG bytes, for LONG_SLOTS endpoints, as on EHCI.
const LONG: usize = 512; const LONG_SLOTS: usize = 2; const LONG_AREA: usize = REPORTS + MAX_INTERRUPTS * RING * REPORT;
pub const DATA: usize = 0x8000; // bulk data
/// The bytes of a DMA region one controller takes: what init grants an OHCI on its own.
pub const DMA_BYTES: usize = DATA + mind::usb::BULK_MAX;
const _: () = assert!(DMA_BYTES <= mind::usb::OHCI_DMA_BYTES);
const CHUNK: usize = 8192; // bulk bytes per TD: from a page's start, two pages (4.3.1.3.1)

const RING: usize = 8; const QUEUE: usize = 8; const MAX_INTERRUPTS: usize = 16;
pub const MAX_DEVICES: usize = 16; const MAX_PIPES: usize = 6; const MAX_DEPTH: u8 = 5;
const SCAN_TRIES: u8 = 3;
const SWEEP_MS: u64 = 5_000; // every hub port is looked at this often; between, only those its status endpoint names
const DEBOUNCE_MS: usize = 100; // after a connection, before the reset (USB 2.0, 7.1.7.3)
// A freed TD is not handed out again for this many frames: the controller links a TD into its done queue after it
// moved the ED's head past it (4.3.1.3.5), so it may still write one just seen retired.
const QUARANTINE: u16 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Control, Bulk, Interrupt }

// An armed interrupt IN endpoint, or a bulk IN one polled the same way (usb.wit 1.3, a USB-serial converter's): RING TDs
// queued on its ED, the oldest at `next`, slot k always with buffer k; the queue holds QUEUE reports of `stride` bytes,
// on the heap, as on EHCI. `lossless` (bulk): a full queue leaves retired TDs uncollected, so the device is NAKed.
struct Interrupt { ed: usize, tds: [usize; RING], next: usize, length: u32, buffer: usize, stride: usize, queue: Vec<u8>, lengths: [u16; QUEUE], head: usize, count: usize, failed: bool, code: u32, revivals: u32, reported: bool, lossless: bool }

// A condition code (4.3.3) as xHCI names the error (main.rs's codes): stall 6, babble 3, a buffer's over- or underrun
// 2, a short packet without rounding 13, any other transmission error 4.
const STALL: u32 = 6; // as xHCI names a stall
const NO_TD: usize = usize::MAX; // a ring's place without a TD
fn code_of(cc: u32) -> u32 { match cc { 4 => STALL, 8 => 3, 0xC | 0xD => 2, 9 => 13, _ => 4 } }

fn ed_at(i: usize) -> usize { EDS + i * ED }
fn td_at(i: usize) -> usize { TDS + i * TD }

// `mmio` and `at`: the registers' window and the controller's offset in it (0x400 in an Allwinner EHCI's page); `dma`
// and `from`: the region and the controller's area in it. `tails`: each ED's dummy TD, the tail of its queue (4.2.2).
pub struct Ohci {
    mmio: Mmio, at: usize, dma: Dma, from: usize, pub ports: usize, pub revision: u32,
    eds: u64, kinds: [Kind; MAX_EDS], tails: [usize; MAX_EDS], tds: [u64; MAX_TDS / 64], freed: [u16; MAX_TDS],
    control: usize, bulk: usize, chain: usize,
    interrupts: [Option<Interrupt>; MAX_INTERRUPTS], pub last: u32, pub brief: bool, pub stopped: bool,
    // The root port of the device whose transfer is waited for (0: not looked at), so that the wait ends with it.
    root: usize,
}

impl Ohci {
    /// The controller `at` bytes into `mmio`, its HCCA, descriptors and buffers in DMA_BYTES of `dma` from `from`: taken
    /// from the firmware, reset, run, and its root hub's ports powered (5.1.1).
    pub fn init(mmio: Mmio, at: usize, dma: Dma, from: usize) -> Result<Self, &'static str> {
        if from % 4096 != 0 || dma.len() < from + DMA_BYTES { return Err("DMA AREA TOO SMALL"); }
        // OHCI addresses 32 bits of memory.
        if dma.physical(from + DMA_BYTES - 1) >> 32 != 0 { return Err("DMA AREA ABOVE 4 GIB"); }
        let revision = mmio.read32(at + REVISION);
        let mut hc = Self { mmio, at, dma, from, ports: 0, revision, eds: 0, kinds: [Kind::Control; MAX_EDS], tails: [0; MAX_EDS], tds: [0; MAX_TDS / 64],
            freed: [0; MAX_TDS], control: 0, bulk: 0, chain: 0, interrupts: [const { None }; MAX_INTERRUPTS], last: 0, brief: false, stopped: false, root: 0 };
        if revision & 0xFF != 0x10 { return Err("NO OHCI 1.0 THERE (ITS REVISION REGISTER)"); }
        // An SMM driver gives the controller up when asked (5.1.1.3.3); a firmware driver's state goes with the reset.
        if hc.reg(CONTROL) & IR != 0 {
            hc.set(COMMAND, OCR);
            if !wait_for(1_100, || hc.reg(CONTROL) & IR == 0) { return Err("ITS SMM DRIVER DID NOT GIVE IT UP"); }
        }
        let interval = match hc.reg(FM_INTERVAL) & 0x3FFF { 0 => 11_999, fi => fi };
        // USB reset on the root ports while the schedules are laid out.
        hc.set(DISABLE, EVERY_INTERRUPT); // polled: no interrupts
        hc.set(CONTROL, 0);
        hc.dma.zero(hc.from, DATA);
        // Three heads that stay, skipped: the control list's, the bulk list's and the periodic list's, which all 32
        // interrupt lists in the HCCA name (every frame visits every interrupt ED).
        for kind in [Kind::Control, Kind::Bulk, Kind::Interrupt] {
            let ed = hc.ed_alloc(kind).ok_or("NO ENDPOINT DESCRIPTOR")?;
            hc.wr(ed_at(ed), SKIP);
            match kind { Kind::Control => hc.control = ed, Kind::Bulk => hc.bulk = ed, Kind::Interrupt => hc.chain = ed }
        }
        let chain = hc.phys(ed_at(hc.chain));
        for list in 0..32 { hc.wr(HCCA + list * 4, chain); }
        barrier();
        mind::time::sleep(50);
        hc.set(COMMAND, HCR);
        if !wait_for(1_010, || hc.reg(COMMAND) & HCR == 0) { return Err("DID NOT RESET"); }
        // Within 2 ms of the reset, as it waits in UsbSuspend (5.1.1.4): the HCCA, the lists, the frame, then running.
        hc.set(HCCA_AT, hc.phys(HCCA));
        hc.set(CONTROL_HEAD, hc.phys(ed_at(hc.control))); hc.set(CONTROL_CURRENT, 0);
        hc.set(BULK_HEAD, hc.phys(ed_at(hc.bulk))); hc.set(BULK_CURRENT, 0);
        hc.set(STATUS, ALL);
        let toggle = !hc.reg(FM_INTERVAL) & 1 << 31; // FIT flips with each new interval
        hc.set(FM_INTERVAL, toggle | ((interval - 210) * 6 / 7) << 16 | interval);
        hc.set(PERIODIC_START, interval * 9 / 10);
        hc.set(LS_THRESHOLD, 0x628);
        hc.set(CONTROL, RATIO | PLE | CLE | BLE | OPERATIONAL);
        if hc.reg(CONTROL) & HCFS != OPERATIONAL { return Err("DID NOT RUN"); }
        // Every port powered, by the hub's one switch and each port's own (7.4.1), then the time power takes to be good.
        let a = hc.reg(RH_A);
        hc.ports = (a & 0xFF).min(15) as usize;
        hc.set(RH_STATUS, SET_GLOBAL_POWER);
        for port in 1..=hc.ports { hc.set(hc.port_reg(port), SET_POWER); }
        mind::time::sleep(((a >> 24) as usize * 2).clamp(20, 510));
        Ok(hc)
    }

    fn reg(&self, r: usize) -> u32 { self.mmio.read32(self.at + r) }
    fn set(&self, r: usize, value: u32) { self.mmio.write32(self.at + r, value) }
    fn rd(&self, offset: usize) -> u32 { self.dma.read32(self.from + offset) }
    fn wr(&mut self, offset: usize, value: u32) { self.dma.write32(self.from + offset, value) }
    fn phys(&self, offset: usize) -> u32 { self.dma.physical(self.from + offset) as u32 }
    /// The hub's descriptor registers A and B and its status, for the start line.
    pub fn hub_registers(&self) -> (u32, u32, u32) { (self.reg(RH_A), self.reg(RH_B), self.reg(RH_STATUS)) }
    /// The frame number the controller counts.
    pub fn frame(&self) -> u16 { self.reg(FM_NUMBER) as u16 }

    fn ed_alloc(&mut self, kind: Kind) -> Option<usize> {
        let i = (0..MAX_EDS).find(|&i| self.eds & 1 << i == 0)?;
        self.eds |= 1 << i; self.kinds[i] = kind;
        for word in 0..4 { self.wr(ed_at(i) + word * 4, 0); }
        Some(i)
    }
    // A free TD, not one freed within the last QUARANTINE frames while there are others.
    fn td_alloc(&mut self) -> Option<usize> {
        let frame = self.frame();
        let free = |i: usize| self.tds[i / 64] & 1 << (i % 64) == 0;
        let i = (0..MAX_TDS).find(|&i| free(i) && frame.wrapping_sub(self.freed[i]) >= QUARANTINE).or_else(|| (0..MAX_TDS).find(|&i| free(i)))?;
        self.tds[i / 64] |= 1 << (i % 64);
        for word in 0..4 { self.wr(td_at(i) + word * 4, 0); }
        Some(i)
    }
    fn td_free(&mut self, i: usize) { self.tds[i / 64] &= !(1 << (i % 64)); self.freed[i] = self.frame(); }

    // Until a frame has begun after this: the controller holds nothing it read in the one before (5.2.7.1.2).
    fn next_frame(&self) { self.set(STATUS, SF); wait_for(1_010, || self.reg(STATUS) & SF != 0); }

    // TD `td`: word 0 (its PID and toggle), `bytes` from `buffer` in the area (none: a zero-length packet), then `next`.
    fn write_td(&mut self, td: usize, word: u32, buffer: usize, bytes: usize, next: usize) {
        let at = td_at(td);
        let (start, end) = if bytes == 0 { (0, 0) } else { (self.phys(buffer), self.phys(buffer + bytes - 1)) };
        let next = self.phys(td_at(next));
        self.wr(at, word | NO_INTERRUPT | NOT_ACCESSED); self.wr(at + 4, start); self.wr(at + 8, next); self.wr(at + 12, end);
    }

    // Puts up to three TDs (word 0, buffer, bytes) on `ed` behind what it holds: its dummy becomes the first, a new dummy
    // the tail (4.6.1.1); the TDs, or None when there are not enough.
    fn queue(&mut self, ed: usize, parts: &[(u32, usize, usize)]) -> Option<[usize; 3]> {
        let mut tds = [self.tails[ed]; 3];
        for k in 1..parts.len() {
            match self.td_alloc() { Some(td) => tds[k] = td, None => { for &td in &tds[1..k] { self.td_free(td); } return None } }
        }
        let Some(dummy) = self.td_alloc() else { for &td in &tds[1..parts.len()] { self.td_free(td); } return None };
        for (k, &(word, buffer, bytes)) in parts.iter().enumerate().rev() {
            let next = if k + 1 < parts.len() { tds[k + 1] } else { dummy };
            self.write_td(tds[k], word, buffer, bytes, next);
        }
        barrier();
        let tail = self.phys(td_at(dummy));
        self.wr(ed_at(ed) + 4, tail);
        self.tails[ed] = dummy;
        Some(tds)
    }

    /// An ED for endpoint `endpoint` of device `address` at `speed` (1 full, 2 low), its dummy TD, linked into its list.
    pub fn pipe(&mut self, address: u8, endpoint: u8, speed: u8, packet: u16, kind: Kind) -> Option<usize> {
        let ed = self.ed_alloc(kind)?;
        let Some(dummy) = self.td_alloc() else { self.eds &= !(1 << ed); return None };
        let list = match kind { Kind::Control => self.control, Kind::Bulk => self.bulk, Kind::Interrupt => self.chain };
        let at = ed_at(ed);
        let dummy_at = self.phys(td_at(dummy));
        self.wr(at, address as u32 & 0x7F | (endpoint as u32 & 0xF) << 7 | if speed == 2 { LOW } else { 0 } | (packet as u32 & 0x7FF) << 16);
        self.wr(at + 4, dummy_at); self.wr(at + 8, dummy_at);
        let next = self.rd(ed_at(list) + 12);
        self.wr(at + 12, next);
        self.tails[ed] = dummy;
        barrier();
        let me = self.phys(at);
        self.wr(ed_at(list) + 12, me);
        barrier();
        Some(ed)
    }

    /// Takes an ED off its list once the controller no longer holds it (5.2.7.1.2), and frees it with its TDs.
    pub fn drop_pipe(&mut self, ed: usize) {
        let kind = self.kinds[ed];
        let at = ed_at(ed);
        let word = self.rd(at); self.wr(at, word | SKIP);
        let list = match kind { Kind::Control => self.control, Kind::Bulk => self.bulk, Kind::Interrupt => self.chain };
        let (me, next) = (self.phys(at), self.rd(at + 12));
        let mut prev = list;
        for _ in 0..MAX_EDS {
            let link = self.rd(ed_at(prev) + 12);
            if link == me { self.wr(ed_at(prev) + 12, next); break; }
            if link == 0 { break; }
            prev = (link.wrapping_sub(self.phys(EDS)) as usize) / ED;
            if prev >= MAX_EDS { break; }
        }
        barrier();
        if kind == Kind::Interrupt { self.next_frame(); } else {
            // The control and bulk lists stopped for a frame, and the controller's place in them moved off this ED.
            let control = self.reg(CONTROL);
            self.set(CONTROL, control & !(CLE | BLE));
            self.next_frame();
            for current in [CONTROL_CURRENT, BULK_CURRENT] { if self.reg(current) == me { self.set(current, 0); } }
            self.set(CONTROL, control);
        }
        if let Some(i) = self.armed(ed) {
            let tds = self.interrupts[i].as_ref().map_or([0; RING], |e| e.tds);
            self.interrupts[i] = None;
            for td in tds { self.td_free(td); }
        }
        let tail = self.tails[ed];
        self.td_free(tail);
        self.eds &= !(1 << ed);
    }

    // Whether nothing is connected any more to the root port of the device waited for. A controller retires a TD to a
    // device that is gone by itself after three tries (OHCI 1.0a, 4.3.3: no response); QEMU's leaves it.
    fn unplugged(&self) -> bool { self.root != 0 && !self.connected(self.root) }

    // Where the ED's head is among `tds`: how many of them the controller has retired.
    fn retired(&self, ed: usize, tds: &[usize]) -> usize {
        let head = self.rd(ed_at(ed) + 8) & !0xF;
        tds.iter().position(|&td| self.phys(td_at(td)) == head).unwrap_or(tds.len())
    }

    // Puts `parts` on `ed`, tells the controller its list (CLF or BLF) has them, and waits until it retired them all or
    // halted the ED at one; Ok(bytes the TDs `data` flags did not move), Err(code as xHCI names it; 0: no answer; GONE).
    fn run(&mut self, ed: usize, parts: &[(u32, usize, usize)], data: &[bool], filled: u32, attempts: usize) -> Result<u32, u32> {
        let Some(tds) = self.queue(ed, parts) else { return Err(0) };
        let tds = &tds[..parts.len()];
        self.set(COMMAND, filled);
        let (at, tail) = (ed_at(ed), self.phys(td_at(self.tails[ed])));
        let done = wait_for(attempts, || { let head = self.rd(at + 8); head & HALTED != 0 || head & !0xF == tail || self.unplugged() });
        barrier();
        let head = self.rd(at + 8);
        let retired = self.retired(ed, tds);
        let code = if !done { Some(0) } else if head & HALTED != 0 {
            // The TD that halted it is the last retired: its condition code says why.
            Some(retired.checked_sub(1).map_or(4, |k| code_of(self.rd(td_at(tds[k])) >> 28)))
        } else if head & !0xF != tail { Some(GONE) } else { None };
        self.last = code.unwrap_or(1);
        let mut residue = 0;
        for (&td, _) in tds.iter().zip(data).filter(|(_, &d)| d) {
            let (cbp, end) = (self.rd(td_at(td) + 4), self.rd(td_at(td) + 12));
            if cbp != 0 { residue += end + 1 - cbp; }
        }
        match code {
            // No answer, in time or ever: the ED skipped for a frame and emptied; its toggle is the one the TD it was at holds.
            Some(0 | GONE) => {
                let word = self.rd(at); self.wr(at, word | SKIP);
                self.next_frame();
                let head = self.rd(at + 8);
                let carry = match tds.get(self.retired(ed, tds)).map(|&td| self.rd(td_at(td))) {
                    Some(w) if w & TOGGLE_HERE != 0 => (w >> 24 & 1) << 1,
                    _ => head & CARRY,
                };
                self.wr(at + 8, tail | carry);
                barrier();
                self.wr(at, word);
            }
            // Stalled: what is left goes, and the toggle starts again from DATA0, as the device's does after its halt is cleared.
            Some(STALL) => self.wr(at + 8, tail),
            // Halted by another error: the device was told of nothing and keeps its toggle, and so does the ED (000-DRV-0175).
            Some(_) => self.wr(at + 8, tail | head & CARRY),
            None => {}
        }
        barrier();
        for &td in tds { self.td_free(td); }
        match code { None => Ok(residue), Some(code) => Err(code) }
    }

    /// A control transfer on ED `ed` with up to CONTROL_MAX bytes of data in SMALL; the bytes moved. At most 5 s.
    pub fn control(&mut self, ed: usize, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<usize, u32> {
        if length as usize > CONTROL_MAX { return Err(2); }
        let setup = [request_type, request, value as u8, (value >> 8) as u8, index as u8, (index >> 8) as u8, length as u8, (length >> 8) as u8];
        self.dma.bytes(self.from + SETUP, 8).copy_from_slice(&setup);
        let input = request_type & 0x80 != 0;
        let status = if input && length > 0 { PID_OUT } else { PID_IN };
        let setup = (PID_SETUP | DATA0, SETUP, 8);
        let residue = if length > 0 {
            let data = (if input { PID_IN | ROUNDING } else { PID_OUT } | DATA1, SMALL, length as usize);
            self.run(ed, &[setup, data, (status | DATA1, 0, 0)], &[false, true, false], CLF, control_attempts(self.brief))?
        } else { self.run(ed, &[setup, (status | DATA1, 0, 0)], &[false, false], CLF, control_attempts(self.brief))? };
        Ok((length as u32).saturating_sub(residue) as usize)
    }

    /// A bulk transfer of `length` bytes in DATA on ED `ed`, a TD at a time, the toggle carried by the ED; the bytes
    /// moved (fewer: a short packet).
    pub fn bulk(&mut self, ed: usize, input: bool, length: usize) -> Result<usize, u32> {
        let mut moved = 0;
        while moved < length {
            let chunk = (length - moved).min(CHUNK);
            let pid = if input { PID_IN | ROUNDING } else { PID_OUT };
            let residue = self.run(ed, &[(pid, DATA + moved, chunk)], &[true], BLF, 4_000)? as usize;
            moved += chunk - residue;
            if residue > 0 { break; }
        }
        Ok(moved)
    }

    // Tells the controller a bulk ED has new TDs (CLF's counterpart for the bulk list); the periodic list needs nothing.
    fn filled(&self, ed: usize) { if self.kinds[ed] == Kind::Bulk { self.set(COMMAND, BLF); } }

    /// Starts polling interrupt IN ED `ed`, or a bulk IN one: RING TDs of up to `packet` bytes each, or of `longest`
    /// bytes for reports of several packets that end with a short one.
    pub fn arm(&mut self, ed: usize, packet: u16, longest: Option<u16>) -> bool {
        let Some(slot) = self.interrupts.iter().position(Option::is_none) else { return false };
        let long = longest.filter(|&l| l > packet);
        let (length, buffer, stride) = match long {
            Some(longest) => {
                let used = |area: usize| self.interrupts.iter().flatten().any(|e| e.buffer == area);
                let Some(area) = (0..LONG_SLOTS).map(|i| LONG_AREA + i * RING * LONG).find(|&a| !used(a)) else { return false };
                ((longest as u32).clamp(1, LONG as u32), area, LONG)
            }
            None => ((packet as u32).clamp(1, REPORT as u32), REPORTS + slot * RING * REPORT, REPORT),
        };
        let Some(tds) = self.fill(ed, length, buffer, stride) else { return false };
        let lossless = self.kinds[ed] == Kind::Bulk;
        self.interrupts[slot] = Some(Interrupt { ed, tds, next: 0, length, buffer, stride, queue: alloc::vec![0; QUEUE * stride], lengths: [0; QUEUE], head: 0, count: 0, failed: false, code: 0, revivals: 0, reported: false, lossless });
        self.filled(ed);
        true
    }
    // The ring of a polled endpoint's TDs behind what `ed` holds; None, the ED emptied again, with too few.
    fn fill(&mut self, ed: usize, length: u32, buffer: usize, stride: usize) -> Option<[usize; RING]> {
        let mut tds = [0usize; RING];
        for k in 0..RING {
            match self.queue(ed, &[(PID_IN | ROUNDING, buffer + k * stride, length as usize)]) {
                Some(queued) => tds[k] = queued[0],
                None => { self.empty(ed, false); for &td in &tds[..k] { self.td_free(td); } return None; }
            }
        }
        Some(tds)
    }
    // Takes every TD off `ed` while the controller skips it, the toggle it carries kept, or DATA0 after a stall.
    fn empty(&mut self, ed: usize, stalled: bool) {
        let at = ed_at(ed);
        let word = self.rd(at);
        self.wr(at, word | SKIP);
        self.next_frame();
        let (head, tail) = (self.rd(at + 8), self.phys(td_at(self.tails[ed])));
        self.wr(at + 8, tail | if stalled { 0 } else { head & CARRY });
        barrier();
        self.wr(at, word);
    }
    /// The toggle ED `ed` carries back at DATA0, as its device's is after CLEAR_FEATURE; a polled endpoint's, whose TDs are
    /// queued, is left alone.
    pub fn rewind(&mut self, ed: usize) { if self.armed(ed).is_none() { self.empty(ed, true); } }
    /// The code (as xHCI names it) armed endpoint `ed` failed with; None: it did not.
    pub fn failure(&self, ed: usize) -> Option<u32> { self.interrupts.iter().flatten().find(|e| e.ed == ed && e.failed).map(|e| e.code) }

    /// Polls armed endpoint `ed` again after a failure, its TDs queued afresh and its toggle as `empty` keeps it; how often so far.
    pub fn revive(&mut self, ed: usize) -> Option<u32> {
        let slot = self.armed(ed)?;
        let e = self.interrupts[slot].as_mut().filter(|e| e.failed)?;
        e.revivals += 1;
        let (code, revivals, old, length, buffer, stride) = (e.code, e.revivals, core::mem::replace(&mut e.tds, [NO_TD; RING]), e.length, e.buffer, e.stride);
        self.empty(ed, code == STALL);
        for td in old { if td != NO_TD { self.td_free(td); } }
        let tds = self.fill(ed, length, buffer, stride)?;
        let e = self.interrupts[slot].as_mut()?;
        e.tds = tds; e.next = 0; e.failed = false;
        self.filled(ed);
        Some(revivals)
    }
    pub fn armed(&self, ed: usize) -> Option<usize> { self.interrupts.iter().position(|e| e.as_ref().is_some_and(|e| e.ed == ed)) }
    /// Armed endpoint `index` loses no report to a client that comes late (700-DRV-0178).
    pub fn keep_all(&mut self, index: usize) { if let Some(e) = self.interrupts[index].as_mut() { e.lossless = true; } }
    /// The report length an armed endpoint polls with.
    pub fn armed_length(&self, index: usize) -> u32 { self.interrupts[index].as_ref().map_or(0, |e| e.length) }

    /// Collects the reports of the TDs the controller retired, oldest first, and queues each TD's buffer again behind
    /// the others; notes an unrecoverable error once.
    pub fn pump(&mut self) {
        if !self.stopped && self.reg(STATUS) & UE != 0 {
            self.stopped = true;
            mind::println!("[USB] OHCI: AN UNRECOVERABLE ERROR (HCINTERRUPTSTATUS {:08X}, HCCONTROL {:08X})", self.reg(STATUS), self.reg(CONTROL));
        }
        for slot in 0..MAX_INTERRUPTS {
            loop {
                let Some(e) = self.interrupts[slot].as_ref() else { break };
                if e.failed || e.lossless && e.count == QUEUE { break; }
                let (ed, td, length, buffer) = (e.ed, e.tds[e.next], e.length, e.buffer + e.next * e.stride);
                if self.retired(ed, &[td]) == 0 { break; }
                barrier();
                let cc = self.rd(td_at(td)) >> 28;
                if cc != 0 {
                    if revive::said(e.revivals) { mind::println!("[USB] OHCI ENDPOINT DESCRIPTOR {}: INTERRUPT TRANSFER FAILED (CONDITION CODE {})", ed, cc); }
                    if let Some(e) = self.interrupts[slot].as_mut() { e.failed = true; e.code = code_of(cc); }
                    break;
                }
                let cbp = self.rd(td_at(td) + 4);
                let got = (if cbp == 0 { length } else { cbp.wrapping_sub(self.phys(buffer)).min(length) }) as usize;
                let mut report = [0u8; LONG];
                report[..got].copy_from_slice(self.dma.bytes(self.from + buffer, got));
                self.td_free(td);
                let again = self.queue(ed, &[(PID_IN | ROUNDING, buffer, length as usize)]);
                self.filled(ed);
                let e = self.interrupts[slot].as_mut().unwrap();
                if !e.reported { e.reported = true; mind::println!("[USB] OHCI ENDPOINT DESCRIPTOR {}: FIRST REPORT ({} BYTES)", e.ed, got); }
                let at = (e.head + e.count) % QUEUE;
                if e.count == QUEUE { e.head = (e.head + 1) % QUEUE; } else { e.count += 1; }
                e.queue[at * e.stride..at * e.stride + got].copy_from_slice(&report[..got]); e.lengths[at] = got as u16;
                match again {
                    Some(queued) => { e.tds[e.next] = queued[0]; e.next = (e.next + 1) % RING; }
                    None => { e.tds[e.next] = NO_TD; e.failed = true; e.code = 0; mind::println!("[USB] OHCI ENDPOINT DESCRIPTOR {}: NO TD TO POLL WITH", ed); break }
                }
                if revive::lost(e.revivals) { (e.failed, e.code) = (true, revive::TRANSACTION_ERROR); }
            }
        }
    }

    /// The queued reports of armed endpoint `index`, oldest first; Err if it failed.
    pub fn take_reports(&mut self, index: usize, mut each: impl FnMut(&[u8])) -> Result<usize, ()> {
        let Some(e) = self.interrupts[index].as_mut() else { return Err(()) };
        let count = e.count;
        for n in 0..count { let at = (e.head + n) % QUEUE; each(&e.queue[at * e.stride..at * e.stride + e.lengths[at] as usize]); }
        e.head = (e.head + count) % QUEUE; e.count = 0;
        if e.failed && count == 0 { return Err(()); }
        Ok(count)
    }
    pub fn forget(&mut self, ed: usize) { if let Some(i) = self.armed(ed) { if let Some(e) = self.interrupts[i].as_mut() { e.count = 0; } } }

    // Root ports: HcRhPortStatus from 0x54.
    fn port_reg(&self, port: usize) -> usize { RH_PORT + 4 * (port - 1) }
    pub fn port_status(&self, port: usize) -> u32 { self.reg(self.port_reg(port)) }
    pub fn connected(&self, port: usize) -> bool { self.port_status(port) & CCS != 0 }
    /// Clears a root port's change bits (written as ones, nothing else); true if its connection changed.
    pub fn acknowledge(&self, port: usize) -> bool {
        let value = self.port_status(port);
        if value & CHANGES != 0 { self.set(self.port_reg(port), value & CHANGES); }
        value & CSC != 0
    }
    /// Resets a root port, the controller timing it (7.4.4), and says the speed of the device it enabled there: 1 full,
    /// 2 low; None without one.
    pub fn enable_port(&mut self, port: usize) -> Option<u8> {
        let at = self.port_reg(port);
        if self.reg(at) & CCS == 0 { return None; }
        self.set(at, SET_RESET);
        let done = wait_for(1_010, || self.reg(at) & PRSC != 0);
        self.set(at, PRSC);
        let value = self.reg(at);
        if !done || value & (CCS | PES) != CCS | PES { return None; }
        mind::time::sleep(10); // reset recovery
        Some(if value & LSDA != 0 { 2 } else { 1 })
    }

    pub fn small(&mut self, length: usize) -> &mut [u8] { self.dma.bytes(self.from + SMALL, length) }
    pub fn data(&mut self, length: usize) -> &mut [u8] { self.dma.bytes(self.from + DATA, length) }
}

// The bus behind one OHCI controller: its devices, full-speed hubs and the interfaces class drivers claim, as on EHCI.
#[derive(Clone, Copy)]
pub struct Device {
    address: u8, root: u8, depth: u8, speed: u8, parent: Option<(usize, u8)>,
    hub_ports: u8, failed: u16, tries: PortTries, status: Option<usize>, pending: u16,
    pub generation: u16, ep0: usize, pipes: [(u8, usize); MAX_PIPES], pipe_count: usize,
    pub interfaces: [Iface; MAX_INTERFACES], pub count: usize,
}

pub struct Bus { pub hc: Ohci, pub devices: [Option<Device>; MAX_DEVICES], generation: u16, addresses: u128, root_tries: [u8; 16], root_failed: u16, pub name: u8, swept: u64 }

impl Bus {
    pub fn new(hc: Ohci, name: u8) -> Self {
        let (a, b, status) = hc.hub_registers();
        mind::println!("[USB] OHCI {}: REVISION {:02X}, {} PORTS (HCRHDESCRIPTORA {:08X}, B {:08X}, HCRHSTATUS {:08X})", name, hc.revision & 0xFF, hc.ports, a, b, status);
        for port in 1..=hc.ports { mind::println!("[USB] OHCI {} PORT {} HCRHPORTSTATUS {:08X}", name, port, hc.port_status(port)); }
        Self { hc, devices: [None; MAX_DEVICES], generation: 0, addresses: 1, root_tries: [0; 16], root_failed: 0, name, swept: 0 }
    }

    /// The configuration descriptor of device `index` (up to CONTROL_MAX bytes) and its length.
    pub fn config(&mut self, index: usize) -> Option<([u8; CONTROL_MAX], usize)> {
        self.control(index, 0x80, 6, 0x0200, 0, 9).ok()?;
        let total = u16::from_le_bytes([self.hc.small(4)[2], self.hc.small(4)[3]]).clamp(9, CONTROL_MAX as u16) as usize;
        let got = self.control(index, 0x80, 6, 0x0200, 0, total as u16).ok()?;
        let mut config = [0u8; CONTROL_MAX];
        config[..got].copy_from_slice(self.hc.small(got));
        Some((config, got))
    }

    pub fn control(&mut self, index: usize, request_type: u8, request: u8, value: u16, windex: u16, length: u16) -> Result<usize, u32> {
        let Some(device) = self.devices[index] else { return Err(0) };
        self.hc.root = device.root as usize;
        let result = self.hc.control(device.ep0, request_type, request, value, windex, length);
        self.hc.root = 0;
        if let Some(code) = result.err().filter(|&code| code != GONE) { mind::println!("[USB] OHCI {} DEVICE {} REQUEST {:02X} {:02X} {:04X}: COMPLETION {}", self.name, device.address, request_type, request, value, code); return result; }
        // The device's data toggle begins again with this one (USB 2.0, 9.4.5): the ED's with it (000-DRV-0181).
        if (request_type, request, value) == (0x02, 1, 0) { if let Some(ed) = self.pipe_of(index, windex as u8) { self.hc.rewind(ed); } }
        result
    }

    /// A bulk transfer on pipe `ed` of device `index` (the controller's `bulk`), given up once its root port is empty. After
    /// any end but a stall the device's port is asked at once: claimed again before the next look at the ports, a device
    /// that is gone would pass for one that only missed a transfer (211-DRV-0021).
    pub fn bulk(&mut self, index: usize, ed: usize, input: bool, length: usize) -> Result<usize, u32> {
        self.hc.root = self.devices[index].map_or(0, |d| d.root as usize);
        let result = self.hc.bulk(ed, input, length);
        self.hc.root = 0;
        if result.is_err_and(|code| code != STALL) {
            let mut at = index;
            while let Some((hub, port)) = self.devices[at].and_then(|d| d.parent) {
                if let Some(d) = self.devices[hub].as_mut() { d.pending |= 1 << port; }
                at = hub;
            }
            self.scan();
        }
        result
    }

    /// Looks at every root and hub port: new devices are set up, gone ones removed.
    pub fn scan(&mut self) {
        for port in 1..=self.hc.ports.min(15) {
            let changed = self.hc.acknowledge(port);
            let mut connected = self.hc.connected(port);
            let present = (0..MAX_DEVICES).find(|&i| self.devices[i].is_some_and(|d| d.parent.is_none() && d.root as usize == port));
            if changed { self.root_failed &= !(1 << port); self.root_tries[port] = 0; mind::println!("[USB] OHCI {} PORT {}: {} (HCRHPORTSTATUS {:08X})", self.name, port, if connected { "CONNECTED" } else { "DISCONNECTED" }, self.hc.port_status(port)); }
            if let Some(index) = present { if !connected || changed { self.remove(index); } else { continue; } }
            if !connected || self.root_failed & 1 << port != 0 { continue; }
            // A new connection settles before its reset.
            if changed { mind::time::sleep(DEBOUNCE_MS); self.hc.acknowledge(port); connected = self.hc.connected(port); if !connected { continue; } }
            let speed = self.hc.enable_port(port);
            self.hc.brief = self.root_tries[port] + 1 < SCAN_TRIES; // as on xHCI: all but the last try wait a second
            let set_up = speed.and_then(|speed| self.enumerate(port as u8, 0, speed, None));
            self.hc.brief = false;
            self.hc.acknowledge(port);
            if set_up.is_none() {
                self.root_tries[port] += 1;
                if self.root_tries[port] >= SCAN_TRIES { self.root_failed |= 1 << port; }
                mind::println!("[USB] OHCI {} PORT {}: DEVICE NOT SET UP (COMPLETION {}, HCRHPORTSTATUS {:08X}, TRY {} OF {})", self.name, port, self.hc.last, self.hc.port_status(port), self.root_tries[port], SCAN_TRIES);
            }
        }
        // Hub ports: those the hub's status endpoint names, and all of them every SWEEP_MS or without one (211-DRV-0017).
        let now = mind::time::uptime_ms() as u64;
        let sweep = now >= self.swept + SWEEP_MS;
        if sweep { self.swept = now; }
        for hub in 0..MAX_DEVICES {
            let Some(device) = self.devices[hub] else { continue };
            if device.hub_ports == 0 { continue; }
            let mut pending = device.pending;
            match device.status.and_then(|ed| self.hc.armed(ed)) {
                Some(armed) if !sweep => {
                    if self.hc.take_reports(armed, |report| { for (i, &byte) in report.iter().take(2).enumerate() { pending |= (byte as u16) << (8 * i); } }).is_err() { pending = 0xFFFE; }
                }
                _ => pending = 0xFFFE,
            }
            if let Some(d) = self.devices[hub].as_mut() { d.pending = 0; }
            for port in (1..=device.hub_ports).filter(|&p| pending & 1 << p != 0) {
                let Some((status, change)) = self.hub_port(hub, port) else {
                    // The hub did not answer: this port and those after it are asked for again, three times in a row at most.
                    if let Some(d) = self.devices[hub].as_mut() { if d.tries.unanswered() { d.pending |= pending & u16::MAX << port; } }
                    break
                };
                if let Some(d) = self.devices[hub].as_mut() { d.tries.answered(); }
                if change & 1 != 0 { let _ = self.control(hub, 0x23, 1, 16, port as u16, 0); } // CLEAR_FEATURE C_PORT_CONNECTION
                if change & 2 != 0 { let _ = self.control(hub, 0x23, 1, 17, port as u16, 0); }
                if change & 8 != 0 { let _ = self.control(hub, 0x23, 1, 19, port as u16, 0); }
                let bit = 1u16 << port;
                if change & 1 != 0 { if let Some(d) = self.devices[hub].as_mut() { d.failed &= !bit; d.tries.settled(bit); } }
                let child = (0..MAX_DEVICES).find(|&i| self.devices[i].is_some_and(|d| d.parent == Some((hub, port))));
                let connected = status & 1 != 0;
                if let Some(index) = child { if !connected || change & 1 != 0 { self.remove(index); } else { continue; } }
                if !connected || self.devices[hub].is_none_or(|d| d.failed & bit != 0) { continue; }
                self.hc.brief = device.tries.first(bit);
                let set_up = self.reset_hub_port(hub, port).and_then(|speed| self.enumerate(device.root, device.depth + 1, speed, Some((hub, port))));
                self.hc.brief = false;
                let again = self.devices[hub].as_mut().is_some_and(|d| match set_up {
                    Some(_) => { d.tries.settled(bit); false }
                    None if d.tries.failed(bit) => { d.pending |= bit; true }
                    None => { d.failed |= bit; false }
                });
                if set_up.is_none() {
                    mind::println!("[USB] OHCI {} HUB {} PORT {}: DEVICE NOT SET UP (COMPLETION {}, TRY {} OF 2)", self.name, device.address, port, self.hc.last, 2 - again as u8);
                }
            }
        }
    }

    fn hub_port(&mut self, hub: usize, port: u8) -> Option<(u16, u16)> {
        // Asked of a hub that was set up: a second is enough for its answer (USB 2.0, 9.2.6.5; 000-DRV-0185).
        let brief = core::mem::replace(&mut self.hc.brief, true);
        let got = self.control(hub, 0xA3, 0, 0, port as u16, 4); // GET_STATUS of the port
        self.hc.brief = brief;
        let got = got.ok()?;
        if got < 4 { return None; }
        let bytes = self.hc.small(4);
        Some((u16::from_le_bytes([bytes[0], bytes[1]]), u16::from_le_bytes([bytes[2], bytes[3]])))
    }

    // A full-speed hub's port reset: the speed of the device it enabled (1 full, 2 low).
    fn reset_hub_port(&mut self, hub: usize, port: u8) -> Option<u8> {
        self.control(hub, 0x23, 3, 4, port as u16, 0).ok()?; // SET_FEATURE PORT_RESET
        let mut status = 0;
        for _ in 0..50 {
            mind::time::sleep(10);
            let (s, change) = self.hub_port(hub, port)?;
            if change & 0x10 != 0 { status = s; break; }
        }
        let _ = self.control(hub, 0x23, 1, 20, port as u16, 0); // CLEAR_FEATURE C_PORT_RESET
        if status & 2 == 0 { return None; }
        mind::time::sleep(10);
        Some(if status & 0x200 != 0 { 2 } else { 1 })
    }

    // A device on a root port or a hub port: address, descriptors, configuration, its endpoints or its hub ports.
    fn enumerate(&mut self, root: u8, depth: u8, speed: u8, parent: Option<(usize, u8)>) -> Option<usize> {
        let index = self.devices.iter().position(Option::is_none)?;
        let address = (1..128u8).find(|&a| self.addresses & 1 << a == 0)?;
        // Address 0 with 8-byte packets, for the first 8 bytes of the device descriptor and SET_ADDRESS.
        let zero = self.hc.pipe(0, 0, speed, 8, Kind::Control)?;
        let mut device = Device { address: 0, root, depth, speed, parent, hub_ports: 0, failed: 0, tries: PortTries::default(), status: None, pending: 0, generation: 0, ep0: zero, pipes: [(0, 0); MAX_PIPES], pipe_count: 0, interfaces: [Iface::default(); MAX_INTERFACES], count: 0 };
        self.devices[index] = Some(device);
        let first = self.control(index, 0x80, 6, 0x0100, 0, 8).ok().map(|_| self.hc.small(8)[7] as u16);
        let addressed = first.is_some() && self.control(index, 0x00, 5, address as u16, 0, 0).is_ok();
        self.hc.drop_pipe(zero);
        self.devices[index] = None;
        let packet = first.filter(|_| addressed)?;
        mind::time::sleep(2); // SET_ADDRESS recovery
        let ep0 = self.hc.pipe(address, 0, speed, if matches!(packet, 8 | 16 | 32 | 64) { packet } else { 8 }, Kind::Control)?;
        self.addresses |= 1 << address;
        self.generation = self.generation.wrapping_add(1).max(1);
        device.address = address; device.ep0 = ep0; device.generation = self.generation;
        self.devices[index] = Some(device);
        if self.configure(index).is_none() { self.remove(index); return None; }
        Some(index)
    }

    fn configure(&mut self, index: usize) -> Option<()> {
        let device = self.devices[index]?;
        self.control(index, 0x80, 6, 0x0100, 0, 18).ok()?;
        let descriptor: [u8; 18] = self.hc.small(18).try_into().ok()?;
        let (class, vendor, product) = (descriptor[4], u16::from_le_bytes([descriptor[8], descriptor[9]]), u16::from_le_bytes([descriptor[10], descriptor[11]]));
        self.control(index, 0x80, 6, 0x0200, 0, 9).ok()?;
        let total = u16::from_le_bytes([self.hc.small(4)[2], self.hc.small(4)[3]]).clamp(9, CONTROL_MAX as u16);
        self.control(index, 0x80, 6, 0x0200, 0, total).ok()?;
        let mut config = [0u8; CONTROL_MAX];
        config[..total as usize].copy_from_slice(self.hc.small(total as usize));
        let config = &config[..total as usize];
        let (mut interfaces, mut count, mut current) = ([Iface::default(); MAX_INTERFACES], 0usize, None);
        let mut at = 0;
        while at + 2 <= config.len() && config[at] >= 2 {
            let (length, kind) = (config[at] as usize, config[at + 1]);
            if kind == 4 && at + 9 <= config.len() {
                current = None;
                if config[at + 3] == 0 && count < MAX_INTERFACES {
                    interfaces[count].info = Interface { number: config[at + 2], class: config[at + 5], subclass: config[at + 6], protocol: config[at + 7], speed: device.speed, vendor, product, ..Default::default() };
                    current = Some(count); count += 1;
                }
            }
            if let (5, Some(i)) = (kind, current) {
                let info = &mut interfaces[i].info;
                if at + 7 <= config.len() && (info.count as usize) < MAX_ENDPOINTS {
                    info.endpoints[info.count as usize] = EndpointInfo { address: config[at + 2], attributes: config[at + 3], packet: u16::from_le_bytes([config[at + 4], config[at + 5]]) & 0x7FF, interval: config[at + 6] };
                    info.count += 1;
                }
            }
            at += length;
        }
        self.control(index, 0x00, 9, config[5] as u16, 0, 0).ok()?; // SET_CONFIGURATION
        let hub = class == CLASS_HUB || interfaces[..count].iter().any(|i| i.info.class == CLASS_HUB);
        mind::println!("[USB] OHCI {} {:04X}:{:04X} ADDRESS {} ({} SPEED), {} INTERFACES{}", self.name, vendor, product, device.address, speed_name(device.speed), count, if hub { " HUB" } else { "" });
        for i in &interfaces[..count] {
            mind::println!("[USB] OHCI {} DEVICE {} INTERFACE {}: CLASS {:02X}:{:02X}:{:02X}, {} ENDPOINTS {:02X?}", self.name, device.address, i.info.number, i.info.class, i.info.subclass, i.info.protocol, i.info.count,
                i.info.endpoints().iter().map(|e| (e.address, e.attributes, e.packet, e.interval)).collect::<Vec<_>>());
        }
        // EDs for the endpoints of the interfaces a class driver serves, as on xHCI; a hub's ports are polled instead.
        let mut pipes = [(0u8, 0usize); MAX_PIPES]; let mut pipe_count = 0;
        for iface in interfaces[..count].iter().filter(|i| mind::usb::served(&i.info)) {
            for endpoint in iface.info.endpoints() {
                if !(endpoint.is_bulk() || endpoint.is_interrupt()) || pipe_count == MAX_PIPES { continue; }
                let kind = if endpoint.is_bulk() { Kind::Bulk } else { Kind::Interrupt };
                let Some(ed) = self.hc.pipe(device.address, endpoint.address & 0xF, device.speed, endpoint.packet, kind) else { break };
                pipes[pipe_count] = (endpoint.address, ed); pipe_count += 1;
            }
        }
        if let Some(d) = self.devices[index].as_mut() { d.pipes = pipes; d.pipe_count = pipe_count; d.interfaces = interfaces; d.count = count; }
        if hub && device.depth < MAX_DEPTH {
            self.control(index, 0xA0, 6, 0x2900, 0, 9).ok()?;
            let descriptor: [u8; 9] = self.hc.small(9).try_into().ok()?;
            let (ports, power) = (descriptor[2].min(15), descriptor[5] as u64 * 2);
            for port in 1..=ports { let _ = self.control(index, 0x23, 3, 8, port as u16, 0); } // SET_FEATURE PORT_POWER
            mind::time::sleep(power.clamp(20, 500) as usize);
            // The status endpoint: a bit for each port whose status changed, polled on the periodic list.
            let endpoint = interfaces[..count].iter().filter(|i| i.info.class == CLASS_HUB).flat_map(|i| i.info.endpoints().iter().copied()).find(|e| e.is_interrupt() && e.is_in());
            let status = endpoint.and_then(|e| {
                let ed = self.hc.pipe(device.address, e.address & 0xF, device.speed, e.packet, Kind::Interrupt)?;
                if self.hc.arm(ed, e.packet, None) { Some(ed) } else { self.hc.drop_pipe(ed); None }
            });
            if let Some(d) = self.devices[index].as_mut() { d.hub_ports = ports; d.status = status; d.pending = 0xFFFE; }
        }
        Some(())
    }

    /// Takes device `index` off its port, which the next scan resets and sets up again, as after a failed try
    /// (000-DRV-0181).
    pub fn reset(&mut self, index: usize) {
        let Some(d) = self.devices[index] else { return };
        self.remove(index);
        match d.parent {
            Some((hub, port)) => if let Some(h) = self.devices[hub].as_mut() { h.pending |= 1 << port; h.failed &= !(1 << port); h.tries.settled(1 << port); },
            None => { self.root_failed &= !(1 << d.root); self.root_tries[d.root as usize] = 1; }
        }
    }

    /// Removes a device that went away, and everything behind it if it is a hub.
    pub fn remove(&mut self, index: usize) {
        for child in 0..MAX_DEVICES { if self.devices[child].is_some_and(|d| d.parent.is_some_and(|p| p.0 == index)) { self.remove(child); } }
        let Some(device) = self.devices[index].take() else { return };
        for &(_, ed) in &device.pipes[..device.pipe_count] { self.hc.drop_pipe(ed); }
        if let Some(ed) = device.status { self.hc.drop_pipe(ed); }
        self.hc.drop_pipe(device.ep0);
        if device.address != 0 { self.addresses &= !(1 << device.address); }
        mind::println!("[USB] OHCI {} DEVICE {} GONE", self.name, device.address);
    }

    /// A polled endpoint of device `index` that failed is polled again for its next owner, the device's halt cleared first
    /// after a stall (000-DRV-0177): three packets lost to a neighbour's plug no longer end it until a replug.
    pub fn revive(&mut self, index: usize, address: u8) {
        let Some(ed) = self.pipe_of(index, address) else { return };
        let Some(code) = self.hc.failure(ed) else { return };
        if code == STALL { let _ = self.control(index, 0x02, 1, 0, address as u16, 0); } // CLEAR_FEATURE ENDPOINT_HALT
        let Some(revivals) = self.hc.revive(ed) else { return };
        if !revive::said(revivals - 1) { return; }
        mind::println!("[USB] OHCI {} DEVICE {} ENDPOINT {:02X}: POLLED AGAIN FOR ITS NEXT OWNER AFTER COMPLETION {} ({}), {} TIMES SO FAR", self.name, self.address_of(index), address, code,
            if code == STALL { "ITS HALT CLEARED ON THE DEVICE" } else { "ITS TOGGLE KEPT" }, revivals);
    }
    /// The ED of a device's endpoint.
    pub fn pipe_of(&self, index: usize, address: u8) -> Option<usize> {
        let device = self.devices[index]?;
        device.pipes[..device.pipe_count].iter().find(|p| p.0 == address).map(|p| p.1)
    }
    pub fn address_of(&self, index: usize) -> u8 { self.devices[index].map_or(0, |d| d.address) }
}
