//! usb_serial's USB device line (usb_serial/src/gadget.rs; 100005-DRV-0152) against a model of the Synopsys HS OTG core
//! in device mode, buffer DMA, written from its registers as Linux's and U-Boot's dwc2 drivers name them: the global
//! registers (identity, the endpoints' directions, the soft reset, the forced device mode, the FIFOs), the soft
//! disconnect, bus resets and enumeration, and endpoints that move packets to and from the region's memory as a host's
//! tokens come: SETUP packets taken back to back with their phase's end at the next token, NAKs while an endpoint is not
//! enabled or NAKs, stalls, short packets ending a transfer, the global OUT NAK. In front of it a host that enumerates
//! the function as Linux does, opens the port and moves bytes both ways. The model notes every rule the driver breaks
//! (a transfer's size or DMA address written while it runs, a DMA address outside the region, an OUT size that is not
//! whole packets, a packet count that does not fit the size, an endpoint used in a direction the core does not give it,
//! a transmit FIFO not sized, a setup packet with endpoint 0 OUT not armed, the pull-up on before endpoint 0 is ready)
//! and the tests require none. The model is ours, not the core: the POCO C40 is the other evidence (MC-12.1).
#![allow(dead_code)]
extern crate self as mind;

#[path = "../usb_serial/src/gadget.rs"] mod gadget;
#[path = "../libmind/src/usb.rs"] pub mod usb;

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

// What libmind/src/usb.rs needs of the rest of libmind: its client half is never called here.
pub mod sys {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Error { NoMemory, Peer, Invalid, NotFound, Rights }
    pub type Result<T> = core::result::Result<T, Error>;
}
pub mod ipc {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Endpoint(pub usize);
    pub fn revoke(_: usize) -> crate::sys::Result<usize> { unreachable!() }
    pub fn drop_cap(_: usize) -> crate::sys::Result<()> { unreachable!() }
}
pub mod mem {
    pub struct Pages;
    impl Pages {
        pub fn new(_: usize) -> Option<Self> { unreachable!() }
        pub fn share(&self) -> crate::sys::Result<usize> { unreachable!() }
        pub fn as_slice(&self) -> &[u8] { unreachable!() }
        pub fn as_mut_slice(&mut self) -> &mut [u8] { unreachable!() }
    }
}
pub mod idl {
    pub mod usb {
        use crate::ipc::Endpoint;
        use crate::sys::Result;
        pub fn attach(_: Endpoint, _: usize) -> Result<()> { unreachable!() }
        pub fn claim(_: Endpoint) -> Result<u32> { unreachable!() }
        pub fn release(_: Endpoint, _: u32) -> Result<()> { unreachable!() }
        pub fn control(_: Endpoint, _: u32, _: u8, _: u8, _: u16, _: u16, _: u16) -> Result<u16> { unreachable!() }
        pub fn bulk(_: Endpoint, _: u32, _: u8, _: u32, _: u32) -> Result<u32> { unreachable!() }
        pub fn reports(_: Endpoint, _: u32, _: u8) -> Result<u16> { unreachable!() }
        pub fn reports_up_to(_: Endpoint, _: u32, _: u8, _: u16) -> Result<u16> { unreachable!() }
        pub fn select(_: Endpoint, _: u32, _: u8) -> Result<()> { unreachable!() }
        pub fn isochronous(_: Endpoint, _: u32, _: u8, _: u32, _: u32) -> Result<u32> { unreachable!() }
        pub fn isochronous_out(_: Endpoint, _: u32, _: u8, _: u32, _: u32) -> Result<u32> { unreachable!() }
        pub fn bulk_stream(_: Endpoint, _: u32, _: u8, _: bool) -> Result<()> { unreachable!() }
    }
}

// The driver's lines, kept for the tests to look at.
#[macro_export]
macro_rules! println { ($($t:tt)*) => { $crate::log(format!($($t)*)) } }
pub fn log(line: String) { ::std::println!("{}", line); LOG.with(|l| l.borrow_mut().push(line)); }
fn logged() -> Vec<String> { LOG.with(|l| l.borrow().clone()) }
fn said(text: &str) -> bool { logged().iter().any(|l| l.contains(text)) }

// Time is the model's: each register access takes a microsecond, a sleep its milliseconds; the host acts as time passes.
pub mod time {
    pub fn sleep(ms: usize) -> usize { crate::with(|m| m.pass(ms as u64 * 1_000_000)); 0 }
    pub fn uptime_ms() -> usize { crate::with(|m| m.ns / 1_000_000) as usize }
    pub fn monotonic_ns() -> u64 { crate::with(|m| m.ns) }
}

// The window of registers and the DMA region the driver holds.
pub mod dev {
    pub struct Mmio;
    impl Mmio {
        pub fn read32(&self, offset: usize) -> u32 { crate::with(|m| { m.pass(1_000); m.read(offset) }) }
        pub fn write32(&self, offset: usize, value: u32) { crate::with(|m| { m.pass(1_000); m.write(offset, value) }) }
        pub fn len(&self) -> usize { crate::with(|m| m.window) }
    }
    pub struct Dma { pub at: *mut u8, pub len: usize, pub physical: u64 }
    impl Dma {
        pub fn len(&self) -> usize { self.len }
        pub fn physical(&self, offset: usize) -> u64 { self.physical + offset as u64 }
        pub fn bytes(&mut self, offset: usize, len: usize) -> &mut [u8] { assert!(offset + len <= self.len); unsafe { core::slice::from_raw_parts_mut(self.at.add(offset), len) } }
        pub fn zero(&mut self, offset: usize, len: usize) { self.bytes(offset, len).fill(0) }
    }
}

thread_local! {
    static MODEL: RefCell<Option<Model>> = const { RefCell::new(None) };
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}
fn with<R>(f: impl FnOnce(&mut Model) -> R) -> R { MODEL.with(|m| f(m.borrow_mut().as_mut().expect("no model"))) }

// The JR510's core as U-Boot reports it (100005-MOB-0031): 4.00a, internal DMA, 14 endpoints of which 7 may be IN,
// dedicated transmit FIFOs, dynamic FIFOs; its tree's FIFOs need 3551 words. Its endpoints 1-7 are taken as IN only and
// 8-14 as OUT only, as its stock fastboot's bulk OUT on 8 says.
const SNPSID: u32 = 0x4F54_400A; const HW2: u32 = 0x228F_F872; const HW4: u32 = 0xDE10_BA20; const HW3: u32 = 0x0DDF << 16 | 0xE8;
fn jr510_hw1() -> u32 { (1..=7).map(|n| 1u32 << (2 * n)).sum::<u32>() | (8..=14).map(|n| 2u32 << (2 * n)).sum::<u32>() }
const BASE: u64 = 0x8C00_0000;

// Register offsets the model names.
const GUSBCFG: usize = 0x00C; const GRSTCTL: usize = 0x010; const GINTSTS: usize = 0x014; const GRXFSIZ: usize = 0x024; const GNPTXFSIZ: usize = 0x028;
const DCFG: usize = 0x800; const DCTL: usize = 0x804; const DSTS: usize = 0x808;
const EPENA: u32 = 1 << 31; const EPDIS: u32 = 1 << 30; const SETD0PID: u32 = 1 << 28; const SNAK: u32 = 1 << 27; const CNAK: u32 = 1 << 26;
const STALL: u32 = 1 << 21; const USBACTEP: u32 = 1 << 15;

#[derive(Clone, Copy, Default, Debug)]
struct Ep { ctl: u32, int: u32, tsiz: u32, dma: u32, nak: bool, data1: bool }

#[derive(Debug, PartialEq, Eq)]
enum Token { Data(Vec<u8>), Nak, Stall, Ack }

struct Model {
    mem: *mut u8, len: usize, base: u64, window: usize, ns: u64,
    snpsid: u32, hw1: u32, hw2: u32, hw3: u32, hw4: u32,
    usbcfg: u32, ahbcfg: u32, intsts: u32, intmsk: u32, rx: u32, nptx: u32, txf: [u32; 16], dcfg: u32, dctl: u32, dsts: u32, other: HashMap<usize, u32>,
    ins: [Ep; 16], outs: [Ep; 16], resets: u32, flushed_tx: Vec<u32>, writes: u32, wrong: Vec<String>,
    // The host: whether the pull-up was ever on, the setup whose phase ends at the next token, whether it reads bulk
    // IN (its port open) and what it got, the bytes it has for bulk OUT and how many of its packets were NAKed.
    connected: bool, ready_when_connected: bool, setup_pending: bool, queued: Option<[u8; 8]>, reading: bool, read_from: u64, got: Vec<u8>, packets_in: Vec<usize>, to_send: VecDeque<u8>, sent_packets: Vec<usize>, out_naks: u32,
}

impl Model {
    fn new(base: u64, len: usize) -> (Self, dev::Dma) {
        let memory: &'static mut [u32] = Box::leak(vec![0u32; len / 4].into_boxed_slice());
        let at = memory.as_mut_ptr() as *mut u8;
        // As U-Boot's `mind_usb phy gadget` leaves it: just out of reset, no mode forced, the device disconnected.
        let model = Self { mem: at, len, base, window: 0x4_0000, ns: 0, snpsid: SNPSID, hw1: jr510_hw1(), hw2: HW2, hw3: HW3, hw4: HW4,
            usbcfg: 0x1400, ahbcfg: 0, intsts: 0x0400_0020, intmsk: 0, rx: 0, nptx: 0, txf: [0; 16], dcfg: 0x0820_0000, dctl: 0, dsts: 0, other: HashMap::new(),
            ins: [Ep::default(); 16], outs: [Ep::default(); 16], resets: 0, flushed_tx: Vec::new(), writes: 0, wrong: Vec::new(),
            connected: false, ready_when_connected: false, setup_pending: false, queued: None, reading: false, read_from: 0, got: Vec::new(), packets_in: Vec::new(), to_send: VecDeque::new(), sent_packets: Vec::new(), out_naks: 0 };
        (model, dev::Dma { at, len, physical: base })
    }

    fn pass(&mut self, ns: u64) {
        self.ns += ns;
        // A host with its port open reads bulk IN at once; it sends what it has on bulk OUT, a packet a microsecond.
        if self.reading || (self.read_from != 0 && self.ns >= self.read_from) { self.read_in(); }
        if !self.to_send.is_empty() { self.send_out(); }
    }

    fn device_mode(&self) -> bool { self.usbcfg & 1 << 29 == 0 }
    fn dir(&self, n: usize) -> u32 { (self.hw1 >> (2 * n)) & 3 }
    fn mps(&self, n: usize, ep: &Ep) -> usize { if n == 0 { [64, 32, 16, 8][(self.ins[0].ctl & 3) as usize] } else { (ep.ctl & 0x7FF) as usize } }
    fn in_count(&self) -> usize { ((self.hw4 >> 26) & 0xF) as usize }

    fn read(&mut self, r: usize) -> u32 {
        match r {
            0x040 => self.snpsid, 0x044 => self.hw1, 0x048 => self.hw2, 0x04C => self.hw3, 0x050 => self.hw4,
            0x008 => self.ahbcfg, GUSBCFG => self.usbcfg, GRSTCTL => 1 << 31, GINTSTS => self.intsts | !self.device_mode() as u32, 0x018 => self.intmsk,
            GRXFSIZ => self.rx, GNPTXFSIZ => self.nptx, 0x104..=0x13C => self.txf[(r - 0x100) / 4],
            DCFG => self.dcfg, DCTL => self.dctl, DSTS => self.dsts,
            0x900..=0xAFC | 0xB00..=0xCFC => {
                let out = r >= 0xB00;
                let (n, field) = ((r - if out { 0xB00 } else { 0x900 }) / 0x20, r & 0x1F);
                let ep = if out { &self.outs[n] } else { &self.ins[n] };
                match field {
                    0x00 => ep.ctl | (ep.nak as u32) << 17 | if ep.data1 { 1 << 16 } else { 0 },
                    0x08 => ep.int, 0x10 => ep.tsiz, 0x14 => ep.dma,
                    _ => 0,
                }
            }
            _ => *self.other.get(&r).unwrap_or(&0),
        }
    }

    fn write(&mut self, r: usize, v: u32) {
        self.writes += 1;
        match r {
            0x008 => self.ahbcfg = v,
            GUSBCFG => self.usbcfg = v,
            GRSTCTL => {
                if v & 1 != 0 {
                    self.resets += 1;
                    // The soft reset ends every transfer and every interrupt; registers stay.
                    for ep in self.ins.iter_mut().chain(self.outs.iter_mut()) { ep.ctl &= !EPENA; ep.int = 0; }
                    self.intsts = 0x0400_0020;
                }
                if v & 1 << 5 != 0 {
                    let fifo = (v >> 6) & 0x1F;
                    if fifo != 0x10 && (fifo as usize > self.in_count() || (fifo > 0 && self.txf[fifo as usize] == 0)) { self.note(format!("transmit FIFO {} flushed, which is not sized", fifo)); }
                    self.flushed_tx.push(fifo);
                }
            }
            GINTSTS => {
                self.intsts &= !(v & !1);
            }
            0x018 => self.intmsk = v,
            GRXFSIZ => { if self.connected { self.note("GRXFSIZ written on the bus".into()); } self.rx = v }
            GNPTXFSIZ => self.nptx = v,
            0x104..=0x13C => self.txf[(r - 0x100) / 4] = v,
            DCFG => self.dcfg = v,
            DCTL => {
                self.dctl = v & !(1 << 9 | 1 << 10);
                if v & 1 << 9 != 0 { self.intsts |= 1 << 7; }
                if v & 1 << 10 != 0 { self.intsts &= !(1 << 7); }
                if v & 2 == 0 && !self.connected {
                    // On the bus: endpoint 0 must be armed for a setup packet, DMA on, the FIFOs sized.
                    let o = self.outs[0];
                    self.ready_when_connected = o.ctl & EPENA != 0 && !o.nak && self.ahbcfg & 1 << 5 != 0 && self.rx != 0 && self.txf[1] != 0;
                    if !self.ready_when_connected { self.note("the pull-up on before endpoint 0, DMA and the FIFOs were ready".into()); }
                    self.connected = true;
                }
            }
            0x900..=0xAFC | 0xB00..=0xCFC => {
                let out = r >= 0xB00;
                let (n, field) = ((r - if out { 0xB00 } else { 0x900 }) / 0x20, r & 0x1F);
                match field {
                    0x00 => self.control(out, n, v),
                    0x08 => { let ep = if out { &mut self.outs[n] } else { &mut self.ins[n] }; ep.int &= !v; }
                    0x10 | 0x14 => {
                        let ep = if out { self.outs[n] } else { self.ins[n] };
                        if ep.ctl & EPENA != 0 { self.note(format!("{} {} {} written while its transfer runs", if out { "OUT" } else { "IN" }, n, if field == 0x10 { "size" } else { "DMA address" })); }
                        let ep = if out { &mut self.outs[n] } else { &mut self.ins[n] };
                        if field == 0x10 { ep.tsiz = v } else { ep.dma = v }
                    }
                    _ => {}
                }
            }
            _ => { self.other.insert(r, v); }
        }
    }

    // DxEPCTL: its actions (NAK set and cleared, DATA0, disable, enable) taken, its fields kept.
    fn control(&mut self, out: bool, n: usize, v: u32) {
        let in_count = self.in_count();
        let dir = self.dir(n);
        let ep = if out { &mut self.outs[n] } else { &mut self.ins[n] };
        let was = ep.ctl;
        let keep = 0x7FF | USBACTEP | 3 << 18 | STALL | 0xF << 22;
        ep.ctl = (ep.ctl & !keep) | (v & keep) | (was & EPENA);
        // Endpoint 0's stall set by software only; its packet size lives in DIEPCTL0.
        if v & SNAK != 0 { ep.nak = true; if !out { ep.int |= 1 << 6; } }
        if v & CNAK != 0 { ep.nak = false; }
        if v & SETD0PID != 0 { ep.data1 = false; }
        let mut wrong = Vec::new();
        if v & EPDIS != 0 {
            if was & EPENA == 0 { wrong.push(format!("{} {} disabled while not enabled", if out { "OUT" } else { "IN" }, n)); }
            ep.ctl &= !EPENA;
            ep.int |= 1 << 1;
        }
        if v & EPENA != 0 && v & EPDIS == 0 {
            if was & EPENA != 0 { wrong.push(format!("{} {} enabled while its transfer runs", if out { "OUT" } else { "IN" }, n)); }
            ep.ctl |= EPENA;
            let (size, packets) = ((ep.tsiz & if n == 0 { 0x7F } else { 0x7_FFFF }) as usize, ((ep.tsiz >> 19) & if n == 0 { if out { 1 } else { 3 } } else { 0x3FF }) as usize);
            let at = ep.dma as u64;
            if at < self.base || at + size as u64 > self.base + self.len as u64 || at % 4 != 0 { wrong.push(format!("{} {}: DMA address {:#X} outside the region or unaligned", if out { "OUT" } else { "IN" }, n, at)); }
            let mps = if n == 0 { 64 } else { (ep.ctl & 0x7FF) as usize };
            if n > 0 && ep.ctl & USBACTEP == 0 { wrong.push(format!("endpoint {} enabled while not active", n)); }
            if out && n > 0 && (size == 0 || size % mps != 0 || packets != size / mps) { wrong.push(format!("OUT {}: {} bytes in {} packets of {}", n, size, packets, mps)); }
            if !out && packets != size.div_ceil(mps).max(1) { wrong.push(format!("IN {}: {} bytes in {} packets of {}", n, size, packets, mps)); }
            if !out && n > 0 && { let f = ((ep.ctl >> 22) & 0xF) as usize; f == 0 || f > in_count } { wrong.push(format!("IN {}: transmit FIFO {}", n, (ep.ctl >> 22) & 0xF)); }
            if n > 0 && (out && dir == 1 || !out && dir == 2) { wrong.push(format!("endpoint {} used as {}, which the core does not give it", n, if out { "OUT" } else { "IN" })); }
        }
        for w in wrong { self.note(w); }
        // A setup packet waiting in the receive FIFO goes to memory once endpoint 0 OUT is armed.
        if out && n == 0 && v & EPENA != 0 { if let Some(packet) = self.queued.take() { self.setup(packet); } }
    }

    fn note(&mut self, what: String) { self.wrong.push(what); }
    fn at(&self, dma: u32) -> usize { (dma as u64 - self.base) as usize }
    fn bytes(&self, dma: u32, n: usize) -> Vec<u8> { let at = self.at(dma); assert!(at + n <= self.len); unsafe { std::slice::from_raw_parts(self.mem.add(at), n).to_vec() } }
    fn put(&mut self, dma: u32, data: &[u8]) { let at = self.at(dma); assert!(at + data.len() <= self.len); unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.mem.add(at), data.len()) } }
    fn address(&self) -> u8 { ((self.dcfg >> 4) & 0x7F) as u8 }

    // The host resets the bus and enumerates at `high` speed or full.
    fn bus_reset(&mut self, high: bool) {
        assert!(self.connected && self.dctl & 2 == 0, "no device on the bus");
        // The core ends every endpoint but 0's activity at a reset.
        for ep in self.ins.iter_mut().chain(self.outs.iter_mut()) { ep.ctl &= !USBACTEP; }
        self.ins[0].ctl |= USBACTEP; self.outs[0].ctl |= USBACTEP;
        self.setup_pending = false;
        self.intsts |= 1 << 12 | 1 << 13;
        self.dsts = if high { 0 } else { 1 << 1 };
    }

    // A SETUP packet: taken whether endpoint 0 NAKs or stalls; into memory while it is armed for one, else kept in the
    // receive FIFO until it is.
    fn setup(&mut self, packet: [u8; 8]) {
        let o = self.outs[0];
        if o.ctl & EPENA == 0 || (o.tsiz >> 29) & 3 == 0 { self.queued = Some(packet); return; }
        self.put(o.dma, &packet);
        let ep = &mut self.outs[0];
        ep.dma += 8;
        ep.tsiz = (ep.tsiz & !(3 << 29)) | ((((ep.tsiz >> 29) & 3) - 1) << 29);
        ep.int |= 1 << 15;
        ep.data1 = true;
        self.ins[0].data1 = true;
        self.ins[0].ctl &= !STALL; self.outs[0].ctl &= !STALL;
        self.setup_pending = true;
    }

    // The token after a SETUP ends its phase: the core says SETUP and disables endpoint 0 OUT; this token is NAKed.
    fn setup_phase(&mut self) -> bool {
        if !self.setup_pending { return false; }
        self.setup_pending = false;
        self.outs[0].int |= 1 << 3;
        self.outs[0].ctl &= !EPENA;
        true
    }

    // An IN token on endpoint n: a packet of the running transfer, or a NAK or a stall.
    fn token_in(&mut self, n: usize) -> Token {
        if n == 0 && self.setup_phase() { return Token::Nak; }
        let ep = self.ins[n];
        if ep.ctl & STALL != 0 { return Token::Stall; }
        if ep.ctl & EPENA == 0 || ep.nak { return Token::Nak; }
        let mps = self.mps(n, &ep);
        let size = (ep.tsiz & if n == 0 { 0x7F } else { 0x7_FFFF }) as usize;
        let take = size.min(mps);
        let data = self.bytes(ep.dma, take);
        let packets = ((ep.tsiz >> 19) & 0x3FF) - 1;
        let ep = &mut self.ins[n];
        ep.tsiz = packets << 19 | (size - take) as u32;
        ep.dma += take as u32;
        ep.data1 = !ep.data1;
        if packets == 0 { ep.ctl &= !EPENA; ep.int |= 1; }
        Token::Data(data)
    }

    // An OUT packet on endpoint n.
    fn token_out(&mut self, n: usize, data: &[u8]) -> Token {
        if n == 0 && self.setup_phase() { return Token::Nak; }
        let ep = self.outs[n];
        if ep.ctl & STALL != 0 { return Token::Stall; }
        if ep.ctl & EPENA == 0 || ep.nak || self.intsts & 1 << 7 != 0 { return Token::Nak; }
        let mps = self.mps(n, &ep);
        assert!(data.len() <= mps, "the host's packet is larger than the endpoint's");
        let size = (ep.tsiz & if n == 0 { 0x7F } else { 0x7_FFFF }) as usize;
        if data.len() > size { self.note(format!("OUT {}: a packet of {} with {} bytes left: babble", n, data.len(), size)); return Token::Nak; }
        self.put(ep.dma, data);
        let packets = ((ep.tsiz >> 19) & 0x3FF).saturating_sub(1);
        let ep = &mut self.outs[n];
        ep.tsiz = (ep.tsiz & (3 << 29)) | packets << 19 | (size - data.len()) as u32;
        ep.dma += data.len() as u32;
        ep.data1 = !ep.data1;
        if packets == 0 || data.len() < mps { ep.ctl &= !EPENA; ep.int |= 1; }
        Token::Ack
    }

    // The host reading bulk IN: every packet of a running transfer.
    fn read_in(&mut self) {
        let Some(n) = (1..16).find(|&n| self.ins[n].ctl & (2 << 18) != 0 && self.ins[n].ctl & 3 << 18 == 2 << 18) else { return };
        while let Token::Data(d) = self.token_in(n) { self.packets_in.push(d.len()); self.got.extend_from_slice(&d); }
    }

    // The host sending its bytes on bulk OUT, a packet at a time.
    fn send_out(&mut self) {
        let Some(n) = (1..16).find(|&n| self.outs[n].ctl & 3 << 18 == 2 << 18 && self.outs[n].ctl & USBACTEP != 0) else { return };
        let mps = (self.outs[n].ctl & 0x7FF) as usize;
        let packet: Vec<u8> = self.to_send.iter().take(mps).copied().collect();
        match self.token_out(n, &packet) {
            Token::Ack => { self.to_send.drain(..packet.len()); self.sent_packets.push(packet.len()); }
            _ => self.out_naks += 1,
        }
    }
}

fn line_with(base: u64, set: impl FnOnce(&mut Model), serial: &str) -> Result<gadget::Gadget, &'static str> {
    LOG.with(|l| l.borrow_mut().clear());
    let (mut model, dma) = Model::new(base, mind::usb::DWC2_DMA_BYTES);
    set(&mut model);
    MODEL.with(|m| *m.borrow_mut() = Some(model));
    gadget::Gadget::init(dev::Mmio, dma, serial)
}
fn line() -> gadget::Gadget { line_with(BASE, |_| (), "431396a4").expect("the core starts") }
fn nothing_wrong() { let wrong = with(|m| m.wrong.clone()); assert!(wrong.is_empty(), "{:#?}", wrong); }

// The bytes the queue would take, and what it took.
struct Sink { got: Vec<u8>, room: usize }
impl Sink {
    fn new() -> Self { Self { got: Vec::new(), room: 64 * 1024 } }
    fn serve(&mut self, g: &mut gadget::Gadget) { let room = self.room.saturating_sub(self.got.len()); let got = &mut self.got; g.serve(room, &mut |d| got.extend_from_slice(d)); }
}

// One control transfer as a host makes it, the driver served between the host's tokens; Err on a stall.
fn control(g: &mut gadget::Gadget, sink: &mut Sink, setup: [u8; 8], out: Option<&[u8]>) -> Result<Vec<u8>, &'static str> {
    with(|m| m.setup(setup));
    let length = u16::from_le_bytes([setup[6], setup[7]]) as usize;
    let mut tries = 0;
    let mut step = |token: &mut dyn FnMut(&mut Model) -> Token, g: &mut gadget::Gadget, sink: &mut Sink| -> Result<Token, &'static str> {
        loop {
            match with(|m| token(m)) {
                Token::Nak => { tries += 1; if tries > 200 { return Err("no answer"); } sink.serve(g); }
                Token::Stall => return Err("stall"),
                t => return Ok(t),
            }
        }
    };
    if setup[0] & 0x80 != 0 {
        let mut data = Vec::new();
        loop {
            let Token::Data(packet) = step(&mut |m| m.token_in(0), g, sink)? else { unreachable!() };
            data.extend_from_slice(&packet);
            if packet.len() < 64 || data.len() >= length { break; }
        }
        step(&mut |m| m.token_out(0, &[]), g, sink)?;
        Ok(data)
    } else {
        if let Some(out) = out { step(&mut |m| m.token_out(0, out), g, sink)?; }
        match step(&mut |m| m.token_in(0), g, sink)? { Token::Data(d) if d.is_empty() => Ok(d), other => panic!("a status stage answered {:?}", other) }
    }
}
fn get(kind: u8, request: u8, value: u16, index: u16, length: u16) -> [u8; 8] {
    let (v, i, l) = (value.to_le_bytes(), index.to_le_bytes(), length.to_le_bytes());
    [kind, request, v[0], v[1], i[0], i[1], l[0], l[1]]
}

// What Linux does with a new device: a reset, the device descriptor, an address, the descriptors, configuration 1, the
// port opened (cdc_acm's line coding and DTR).
fn enumerate(g: &mut gadget::Gadget, sink: &mut Sink, high: bool) -> (Vec<u8>, Vec<u8>) {
    with(|m| m.bus_reset(high));
    sink.serve(g);
    let device = control(g, sink, get(0x80, 6, 0x0100, 0, 64), None).expect("the device descriptor");
    control(g, sink, get(0x00, 5, 9, 0, 0), None).expect("an address");
    assert_eq!(with(|m| m.address()), 9);
    let head = control(g, sink, get(0x80, 6, 0x0200, 0, 9), None).expect("the configuration's head");
    let total = u16::from_le_bytes([head[2], head[3]]);
    let config = control(g, sink, get(0x80, 6, 0x0200, 0, total), None).expect("the configuration");
    control(g, sink, get(0x00, 9, 1, 0, 0), None).expect("configuration 1");
    control(g, sink, get(0x21, 0x20, 0, 0, 7), Some(&[0x00, 0xC2, 0x01, 0x00, 0, 0, 8])).expect("SET_LINE_CODING");
    control(g, sink, get(0x21, 0x22, 3, 0, 0), None).expect("DTR and RTS");
    (device, config)
}
fn open() -> (gadget::Gadget, Sink) {
    let mut g = line();
    let mut sink = Sink::new();
    enumerate(&mut g, &mut sink, true);
    (g, sink)
}

// The endpoints a configuration descriptor names: (address, type, packet size).
fn endpoints_of(config: &[u8]) -> Vec<(u8, u8, u16)> {
    let mut at = 0;
    let mut found = Vec::new();
    while at + 2 <= config.len() && config[at] > 0 {
        if config[at + 1] == 5 { found.push((config[at + 2], config[at + 3] & 3, u16::from_le_bytes([config[at + 4], config[at + 5]]))); }
        at += config[at] as usize;
    }
    found
}

#[test]
fn the_endpoints_come_from_the_cores_configuration() {
    let jr510 = gadget::endpoints(jr510_hw1(), HW2, HW4).unwrap();
    assert_eq!(jr510, gadget::Ends { bulk_in: 1, notify: 2, bulk_out: 8 }, "the JR510's OUT endpoints start at 8 (100005-MOB-0031)");
    // A core whose endpoints all go both ways, with as many IN as there are endpoints: bulk OUT on 1.
    assert_eq!(gadget::endpoints(0, 5 << 10, 5 << 26), Some(gadget::Ends { bulk_in: 1, notify: 2, bulk_out: 1 }));
    // Fewer IN than endpoints, both ways: OUT above the IN ones.
    assert_eq!(gadget::endpoints(0, 8 << 10, 4 << 26), Some(gadget::Ends { bulk_in: 1, notify: 2, bulk_out: 5 }));
    assert_eq!(gadget::endpoints(0, 1 << 10, 1 << 26), None, "one endpoint is not enough");
    assert_eq!(gadget::endpoints(0x5554, 7 << 10, 7 << 26), None, "no OUT endpoint");
}

#[test]
fn init_takes_the_core_into_device_mode_and_onto_the_bus_last() {
    let g = line();
    let (usbcfg, ahbcfg, dcfg, dctl, rx, nptx, txf1, txf7, resets, ready) = with(|m| (m.usbcfg, m.ahbcfg, m.dcfg, m.dctl, m.rx, m.nptx, m.txf[1], m.txf[7], m.resets, m.ready_when_connected));
    assert_eq!(usbcfg, 1 << 30 | 5 << 10 | 1 << 3 | 7, "device mode forced, U-Boot's PHY bits");
    assert_eq!(ahbcfg, 1 << 5 | 3 << 1, "DMA on, INCR4, no interrupt");
    assert_eq!(dcfg & (3 | 0x7F << 4), 0, "high speed asked, address 0");
    assert_eq!(dctl & 2, 0, "on the bus");
    assert!(ready, "endpoint 0 armed before the pull-up");
    assert_eq!((rx, nptx, txf1, txf7), (801, 48 << 16 | 801, 386 << 16 | 849, 386 << 16 | (849 + 6 * 386)), "the tree's FIFOs");
    assert_eq!(resets, 1);
    assert_eq!(g.ends, gadget::Ends { bulk_in: 1, notify: 2, bulk_out: 8 });
    assert!(!g.configured && g.speed.is_none());
    nothing_wrong();
}

#[test]
fn a_core_that_is_not_there_or_cannot_reach_its_region_is_never_written() {
    for (why, set, base) in [
        ("NO DWC2 ID", (|m: &mut Model| m.snpsid = 0) as fn(&mut Model), BASE),
        ("NO DWC2 ID", |m: &mut Model| m.snpsid = 0xFFFF_FFFF, BASE),
        ("NO INTERNAL DMA", |m: &mut Model| m.hw2 &= !(3 << 3), BASE),
        ("A HOST-ONLY CORE", |m: &mut Model| m.hw2 = (m.hw2 & !7) | 5, BASE),
        ("NO DEDICATED TRANSMIT FIFOS", |m: &mut Model| m.hw4 &= !(1 << 25), BASE),
        ("NOT TWO IN ENDPOINTS", |m: &mut Model| m.hw1 = 0xAAAA_AAA8, BASE),
        ("THE WINDOW IS TOO SMALL", |m: &mut Model| m.window = 0x800, BASE),
        ("ABOVE 4 GIB", |_: &mut Model| {}, 0x1_0000_0000),
    ] {
        let refused = line_with(base, set, "1").err().expect("refused");
        assert!(refused.contains(why) && refused.contains("NOTHING WRITTEN"), "{}: {}", why, refused);
        assert_eq!(with(|m| m.writes), 0, "{}", why);
    }
}

#[test]
fn a_core_whose_fifos_do_not_fit_keeps_its_own() {
    let _ = line_with(BASE, |m| m.hw3 = 0x0400 << 16, "1").expect("the core starts");
    assert_eq!(with(|m| (m.rx, m.txf[1])), (0, 0), "nothing sized beyond the core's depth");
}

#[test]
fn linux_enumerates_the_function_as_a_cdc_acm_serial_port() {
    let mut g = line();
    let mut sink = Sink::new();
    let (device, config) = enumerate(&mut g, &mut sink, true);
    assert_eq!(device.len(), 18);
    assert_eq!((u16::from_le_bytes([device[8], device[9]]), u16::from_le_bytes([device[10], device[11]])), (0x31EF, 0x4EE0), "the stock fastboot's IDs");
    assert_eq!((device[4], device[7], device[17]), (0x02, 64, 1), "a CDC device, endpoint 0 of 64, one configuration");
    assert_eq!(config.len(), 67);
    // The communications interface (CDC, ACM, no protocol), then the data interface.
    assert_eq!(&config[9..18], &[9, 4, 0, 0, 1, 0x02, 0x02, 0x00, 0]);
    assert_eq!(&config[44..53], &[9, 4, 1, 0, 2, 0x0A, 0x00, 0x00, 0]);
    assert_eq!(&config[32..37], &[5, 0x24, 0x06, 0, 1], "the union: control 0, data 1");
    assert_eq!(endpoints_of(&config), vec![(0x82, 3, 16), (0x08, 2, 512), (0x81, 2, 512)]);
    let serial = control(&mut g, &mut sink, get(0x80, 6, 0x0303, 0x0409, 255), None).unwrap();
    let text: String = serial[2..].chunks(2).map(|c| c[0] as char).collect();
    assert_eq!(text, "431396a4", "the phone's serial number, as its fastboot gives it");
    let product = control(&mut g, &mut sink, get(0x80, 6, 0x0302, 0x0409, 255), None).unwrap();
    assert_eq!(product.len(), 2 + 2 * "MIND Core link".len());
    assert_eq!(control(&mut g, &mut sink, get(0x80, 6, 0x0300, 0, 255), None).unwrap(), vec![4, 3, 0x09, 0x04]);
    assert_eq!(control(&mut g, &mut sink, get(0x80, 6, 0x0600, 0, 10), None).unwrap().len(), 10, "the device qualifier");
    assert!(g.configured && g.dtr && g.speed == Some(gadget::Speed::High));
    assert_eq!(control(&mut g, &mut sink, get(0x80, 8, 0, 0, 1), None).unwrap(), vec![1]);
    // The endpoints active as the descriptors say, each from DATA0, IN on its own FIFO.
    let (i1, i2, o8) = with(|m| (m.ins[1].ctl, m.ins[2].ctl, m.outs[8].ctl));
    assert_eq!((i1 & 0x7FF, (i1 >> 18) & 3, (i1 >> 22) & 0xF, i1 & USBACTEP != 0), (512, 2, 1, true));
    assert_eq!((i2 & 0x7FF, (i2 >> 18) & 3, (i2 >> 22) & 0xF, i2 & USBACTEP != 0), (16, 3, 2, true));
    assert_eq!((o8 & 0x7FF, (o8 >> 18) & 3, o8 & USBACTEP != 0), (512, 2, true));
    assert_eq!(control(&mut g, &mut sink, get(0xA1, 0x21, 0, 0, 7), None).unwrap(), vec![0x00, 0xC2, 0x01, 0x00, 0, 0, 8], "the line coding kept");
    assert!(said("CONFIGURED BY THE HOST: BULK IN 1, BULK OUT 8, NOTIFICATIONS 2, PACKETS OF 512") && said("THE HOST OPENED THE PORT"), "{:#?}", logged());
    nothing_wrong();
}

#[test]
fn at_full_speed_the_bulk_packets_are_64_bytes() {
    let mut g = line();
    let mut sink = Sink::new();
    let (_, config) = enumerate(&mut g, &mut sink, false);
    assert_eq!(endpoints_of(&config), vec![(0x82, 3, 16), (0x08, 2, 64), (0x81, 2, 64)]);
    assert_eq!(config[43], 32, "the notifications' interval in frames");
    assert_eq!(with(|m| m.ins[1].ctl & 0x7FF), 64);
    with(|m| { m.reading = true; m.to_send.extend((0..200u8).collect::<Vec<_>>()); });
    for _ in 0..20 { sink.serve(&mut g); }
    assert_eq!(sink.got, (0..200u8).collect::<Vec<_>>());
    g.write(&[7; 128], 1 << 16, &mut |_| {}).unwrap();
    assert_eq!(with(|m| m.packets_in.clone()), vec![64, 64, 0], "whole packets end with an empty one");
    nothing_wrong();
}

#[test]
fn a_request_it_does_not_know_stalls_and_the_next_one_is_answered() {
    let (mut g, mut sink) = open();
    assert_eq!(control(&mut g, &mut sink, get(0xC0, 0x51, 0, 0, 2), None), Err("stall"), "a vendor request");
    assert_eq!(control(&mut g, &mut sink, get(0x80, 6, 0x0F00, 0, 5), None), Err("stall"), "no BOS: a USB 2.0 device");
    assert_eq!(control(&mut g, &mut sink, get(0x80, 6, 0x0304, 0, 255), None), Err("stall"), "no fourth string");
    assert_eq!(control(&mut g, &mut sink, get(0x80, 0, 0, 0, 2), None).unwrap(), vec![1, 0], "after a stall, the next request");
    nothing_wrong();
}

#[test]
fn bytes_from_the_host_arrive_in_order_whatever_their_packets() {
    let (mut g, mut sink) = open();
    // 512 exactly, which Linux's cdc_acm ends with no empty packet; then 1000 and 3.
    let data: Vec<u8> = (0..1515u32).map(|i| (i * 7 + i / 256) as u8).collect();
    with(|m| m.to_send.extend(&data[..512]));
    for _ in 0..5 { sink.serve(&mut g); }
    assert_eq!(sink.got.len(), 512, "a whole packet ends its transfer");
    with(|m| m.to_send.extend(&data[512..]));
    for _ in 0..10 { sink.serve(&mut g); }
    assert_eq!(sink.got, data);
    assert_eq!(with(|m| m.sent_packets.clone()), vec![512, 512, 491]);
    nothing_wrong();
}

#[test]
fn a_full_queue_naks_the_host_and_loses_nothing() {
    let (mut g, mut sink) = open();
    sink.room = 1000;
    let data: Vec<u8> = (0..3000u32).map(|i| i as u8).collect();
    with(|m| m.to_send.extend(&data));
    for _ in 0..10 { sink.serve(&mut g); }
    assert!(sink.got.len() <= 1000 && sink.got.len() >= 512, "{}", sink.got.len());
    assert!(with(|m| m.out_naks) > 0, "the host was NAKed");
    sink.room = 1 << 16;
    for _ in 0..20 { sink.serve(&mut g); }
    assert_eq!(sink.got, data);
    nothing_wrong();
}

#[test]
fn bytes_to_the_host_go_in_transfers_and_whole_packets_end_with_an_empty_one() {
    let (mut g, _) = open();
    with(|m| m.reading = true);
    g.write(b"hello", 1 << 16, &mut |_| {}).unwrap();
    let long: Vec<u8> = (0..5000u32).map(|i| i as u8).collect();
    g.write(&long, 1 << 16, &mut |_| {}).unwrap();
    g.write(&[1; 1024], 1 << 16, &mut |_| {}).unwrap();
    let got = with(|m| m.got.clone());
    assert_eq!(&got[..5], b"hello");
    assert_eq!(&got[5..5005], &long[..]);
    assert_eq!(got.len(), 5 + 5000 + 1024);
    let packets = with(|m| m.packets_in.clone());
    assert_eq!(packets.last(), Some(&0), "1024 bytes end with an empty packet");
    assert_eq!(packets.iter().filter(|&&p| p == 0).count(), 1, "only there");
    nothing_wrong();
}

#[test]
fn bytes_from_the_host_are_taken_while_a_write_waits() {
    let (mut g, _) = open();
    // The host reads 5 ms later; meanwhile it sends.
    with(|m| { m.read_from = m.ns + 5_000_000; m.to_send.extend(b"ping".iter()); });
    let mut got = Vec::new();
    g.write(&[9; 3000], 1 << 16, &mut |d| got.extend_from_slice(d)).unwrap();
    assert_eq!(got, b"ping");
    nothing_wrong();
}

#[test]
fn a_host_that_does_not_read_fails_the_write_which_stops_cleanly() {
    let (mut g, mut sink) = open();
    let start = with(|m| m.ns);
    assert_eq!(g.write(b"nobody listens", 1 << 16, &mut |_| {}), Err(gadget::Fault::Timeout));
    let spent_ms = (with(|m| m.ns) - start) / 1_000_000;
    assert!((gadget::WRITE_MS..gadget::WRITE_MS + 50).contains(&spent_ms), "{} ms", spent_ms);
    assert_eq!(with(|m| m.ins[1].ctl & EPENA), 0, "the transfer disabled");
    assert!(with(|m| m.flushed_tx.contains(&1)), "its FIFO flushed");
    // The port opened again: the next write goes.
    with(|m| { m.reading = true; m.got.clear(); });
    g.write(b"back", 1 << 16, &mut |_| {}).unwrap();
    assert_eq!(with(|m| m.got.clone()), b"back");
    sink.serve(&mut g);
    nothing_wrong();
}

#[test]
fn a_bus_reset_unconfigures_and_the_function_enumerates_again() {
    let (mut g, mut sink) = open();
    with(|m| m.bus_reset(true));
    sink.serve(&mut g);
    assert!(!g.configured && !g.dtr);
    assert_eq!(with(|m| m.address()), 0, "address 0 after a reset");
    assert_eq!(g.write(b"x", 1 << 16, &mut |_| {}), Err(gadget::Fault::NoHost));
    enumerate(&mut g, &mut sink, true);
    with(|m| m.reading = true);
    g.write(b"again", 1 << 16, &mut |_| {}).unwrap();
    assert_eq!(with(|m| m.got.clone()), b"again");
    assert_eq!(g.resets, 3, "open's, this one and enumerate's");
    nothing_wrong();
}

#[test]
fn a_reset_in_the_middle_of_an_out_transfer_stops_it_under_the_global_out_nak() {
    let (mut g, mut sink) = open();
    sink.serve(&mut g);
    assert_ne!(with(|m| m.outs[8].ctl & EPENA), 0, "bulk OUT armed");
    with(|m| m.bus_reset(true));
    sink.serve(&mut g);
    let (ctl, nak) = with(|m| (m.outs[8].ctl, m.intsts & 1 << 7));
    assert_eq!(ctl & (EPENA | USBACTEP), 0);
    assert_eq!(nak, 0, "the global OUT NAK cleared again");
    nothing_wrong();
}

#[test]
fn a_halted_endpoint_stalls_until_cleared_and_starts_again_from_data0() {
    let (mut g, mut sink) = open();
    control(&mut g, &mut sink, get(0x02, 3, 0, 0x81, 0), None).unwrap();
    assert_eq!(control(&mut g, &mut sink, get(0x82, 0, 0, 0x81, 2), None).unwrap(), vec![1, 0]);
    assert_eq!(with(|m| m.token_in(1)), Token::Stall);
    assert_eq!(g.write(b"x", 1 << 16, &mut |_| {}), Err(gadget::Fault::NoHost));
    control(&mut g, &mut sink, get(0x02, 1, 0, 0x81, 0), None).unwrap();
    assert_eq!(control(&mut g, &mut sink, get(0x82, 0, 0, 0x81, 2), None).unwrap(), vec![0, 0]);
    assert!(!with(|m| m.ins[1].data1), "DATA0 again");
    with(|m| m.reading = true);
    g.write(b"ok", 1 << 16, &mut |_| {}).unwrap();
    assert_eq!(control(&mut g, &mut sink, get(0x82, 0, 0, 0x85, 2), None), Err("stall"), "an endpoint it has not");
    nothing_wrong();
}

#[test]
fn back_to_back_setup_packets_are_read_from_where_the_core_left_its_address() {
    let (mut g, mut sink) = open();
    // A setup the host gave up on, then another before the first's phase ended: the second is the one answered.
    with(|m| m.setup(get(0x80, 6, 0x0100, 0, 18)));
    let answer = control(&mut g, &mut sink, get(0x80, 8, 0, 0, 1), None).unwrap();
    assert_eq!(answer, vec![1]);
    nothing_wrong();
}

#[test]
fn the_serial_number_init_passes_is_checked() {
    assert_eq!(gadget::serial("jlq,dwc2-usb serial=431396a4"), Some("431396a4"));
    assert_eq!(gadget::serial("jlq,dwc2-usb serial="), None);
    assert_eq!(gadget::serial("jlq,dwc2-usb serial=a/b"), None);
    assert_eq!(gadget::serial(&format!("serial={}", "1".repeat(33))), None);
    assert!(gadget::named("jlq,dwc2-usb serial=1") && !gadget::named("serial=1"));
    // A serial of 31 letters is a string of 64 bytes, one whole packet: an empty packet ends it.
    let mut g = line_with(BASE, |_| (), &"a".repeat(31)).unwrap();
    let mut sink = Sink::new();
    enumerate(&mut g, &mut sink, true);
    assert_eq!(control(&mut g, &mut sink, get(0x80, 6, 0x0303, 0x0409, 255), None).unwrap().len(), 64);
    nothing_wrong();
}

#[test]
fn a_request_whose_data_never_came_gives_way_to_the_next() {
    let (mut g, mut sink) = open();
    // SET_LINE_CODING's setup, then the host gives it up: a new setup lands where the data would have.
    with(|m| m.setup(get(0x21, 0x20, 0, 0, 7)));
    assert_eq!(with(|m| m.token_out(0, &[])), Token::Nak, "its setup phase ends");
    sink.serve(&mut g);
    assert_eq!(control(&mut g, &mut sink, get(0x80, 8, 0, 0, 1), None).unwrap(), vec![1]);
    assert_eq!(control(&mut g, &mut sink, get(0xA1, 0x21, 0, 0, 7), None).unwrap(), vec![0x00, 0xC2, 0x01, 0x00, 0, 0, 8], "the coding unchanged");
    nothing_wrong();
}
