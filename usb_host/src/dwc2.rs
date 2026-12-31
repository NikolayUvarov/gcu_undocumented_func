// DWC2 host controllers (100005-DRV-0151): the Synopsys DesignWare HS OTG core, the POCO C40's one USB controller
// (JLQ JR510, `jlq,dwc2-usb` at 0x30740000, behind JLQ's UTMI PHY). The firmware powers the PHY and the charger's 5 V
// boost (U-Boot's `mind_usb phy host` and `vbus on`); this file forces host mode, resets the core and runs every
// transfer on one host channel in buffer DMA mode, polled and one at a time: control, bulk and interrupt transfers,
// split transactions for full- and low-speed devices behind a high-speed hub, and full- and low-speed devices on the
// root port itself. A single-point core (GHWCFG2's SingPnt, the JR510's) has no split transactions: its port is held to
// full and low speed, so that a hub runs at full speed and its devices are reached without them. Interrupt IN endpoints, and full-speed bulk IN ones, are polled from `pump` at their interval. The
// bus (devices, hubs, interfaces) follows ehci.rs's. Written from the core's registers as Linux's drivers/usb/dwc2 and
// U-Boot's drivers/usb/host/dwc2.c name them; tests/usb_dwc2_host.rs runs this file against a model of the core.
use alloc::vec::Vec;
use crate::classes::{barrier, PortTries};
use crate::revive;
use crate::{speed_name, Iface, CLASS_HUB, MAX_INTERFACES};
use mind::dev::{Dma, Mmio};
use mind::usb::{EndpointInfo, Interface, CONTROL_MAX, MAX_ENDPOINTS};

// Core global registers.
const GOTGCTL: usize = 0x000; const GAHBCFG: usize = 0x008; const GUSBCFG: usize = 0x00C; const GRSTCTL: usize = 0x010;
const GINTSTS: usize = 0x014; const GINTMSK: usize = 0x018; const GRXFSIZ: usize = 0x024; const GNPTXFSIZ: usize = 0x028;
const GSNPSID: usize = 0x040; const GHWCFG2: usize = 0x048; const GHWCFG3: usize = 0x04C; const GHWCFG4: usize = 0x050;
const GDFIFOCFG: usize = 0x05C; const HPTXFSIZ: usize = 0x100;
// Host registers: configuration, frame interval, frame number, the root port; the power and clock gating word.
const HCFG: usize = 0x400; const HFIR: usize = 0x404; const HFNUM: usize = 0x408; const HPRT0: usize = 0x440; const PCGCCTL: usize = 0xE00;
/// The window must hold every register used here.
pub const WINDOW_LEAST: usize = PCGCCTL + 4;
// Host channel n's registers.
const fn hcchar(n: usize) -> usize { 0x500 + 0x20 * n }
const fn hcsplt(n: usize) -> usize { 0x504 + 0x20 * n }
const fn hcint(n: usize) -> usize { 0x508 + 0x20 * n }
const fn hcintmsk(n: usize) -> usize { 0x50C + 0x20 * n }
const fn hctsiz(n: usize) -> usize { 0x510 + 0x20 * n }
const fn hcdma(n: usize) -> usize { 0x514 + 0x20 * n }
const MAX_CHANNELS: usize = 16;
// Every transfer runs on channel 0, one at a time.
const CH: usize = 0;

// GAHBCFG: DMA on, INCR4 bursts, the global interrupt left off (polled).
const DMA_EN: u32 = 1 << 5; const INCR4: u32 = 3 << 1;
// GUSBCFG: the timeout calibration, the PHY's width, ULPI and full-speed serial selects (kept as the firmware set them),
// the forced modes. The calibration is 7 PHY clocks, the most, as Linux's host sets it.
const TOUTCAL: u32 = 7; const PHYIF16: u32 = 1 << 3; const ULPI_UTMI_SEL: u32 = 1 << 4; const PHYSEL: u32 = 1 << 6;
const FORCE_HOST: u32 = 1 << 29; const FORCE_DEVICE: u32 = 1 << 30;
// GHWCFG2: a single-point core (no hub or split support); GHWCFG4: dedicated transmit FIFOs (GDFIFOCFG's EPInfoBase).
const SINGLE_POINT: u32 = 1 << 5; const DED_FIFO: u32 = 1 << 25;
// HCFG: full and low speed only (the port never enumerates at high speed); HFIR: the interval reloaded as it is written.
const FSLSSUPP: u32 = 1 << 2; const RLDCTRL: u32 = 1 << 16;
// GRSTCTL: core soft reset, its end on cores from 4.20a, the FIFO flushes, all transmit FIFOs, the AHB master idle.
const CSFTRST: u32 = 1; const CSFTRST_DONE: u32 = 1 << 29; const RXFFLSH: u32 = 1 << 4; const TXFFLSH: u32 = 1 << 5; const TXF_ALL: u32 = 0x10 << 6; const AHB_IDLE: u32 = 1 << 31;
// GINTSTS: the current mode (1 host).
const CURMOD_HOST: u32 = 1;
// HPRT0: connected, its change, enabled, the enable's change, over-current's change, reset, power, speed (0 high, 1 full,
// 2 low). The four changes and the enable are cleared by writing one: a status written back must have them zero.
const CONNSTS: u32 = 1; const CONNDET: u32 = 1 << 1; const PRTENA: u32 = 1 << 2; const ENCHNG: u32 = 1 << 3; const OVRCURRCHNG: u32 = 1 << 5;
const PRTRST: u32 = 1 << 8; const PRTPWR: u32 = 1 << 12;
const WRITE_ONE_CLEARS: u32 = CONNDET | PRTENA | ENCHNG | OVRCURRCHNG;
// HCCHAR: low-speed device, odd frame, disable, enable.
const LSPDDEV: u32 = 1 << 17; const ODDFRM: u32 = 1 << 29; const CHDIS: u32 = 1 << 30; const CHENA: u32 = 1 << 31;
// HCSPLT: all of the payload, the complete split, split enabled.
const XACT_ALL: u32 = 3 << 14; const COMPSPLT: u32 = 1 << 16; const SPLTENA: u32 = 1 << 31;
// HCINT: transfer complete, halted, AHB error, stall, NAK, ACK, NYET, transaction error, babble, frame overrun, toggle
// error; TIMED_OUT is ours: the channel was halted by software when its time ran out.
const XFERCOMPL: u32 = 1; const CHHLTD: u32 = 1 << 1; const AHBERR: u32 = 1 << 2; const STALLED: u32 = 1 << 3; const NAK: u32 = 1 << 4;
const ACK: u32 = 1 << 5; const NYET: u32 = 1 << 6; const XACTERR: u32 = 1 << 7; const BBLERR: u32 = 1 << 8; const FRMOVRUN: u32 = 1 << 9;
const DATATGLERR: u32 = 1 << 10; const ALL_INT: u32 = 0x7FF; const TIMED_OUT: u32 = 1 << 31;
// HCTSIZ's PID: DATA0, DATA1, SETUP.
const DATA0: u32 = 0; const DATA1: u32 = 2; const PID_SETUP: u32 = 3;
// Completion codes as xHCI names them (main.rs): 0 no answer, babble 3, a transaction error 4, a stall 6.
const NO_ANSWER: u32 = 0; const BABBLE: u32 = 3; const TRANSACTION: u32 = 4; pub const STALL: u32 = 6;
const RETRIES: u8 = 3; // transaction errors in a row before a transfer fails
const RECOVERIES: u32 = 50; // the core set up again after a channel that did not halt, at most this often

// The DMA region: the setup packet, a status stage's scratch, control data (CONTROL_MAX and a packet), report buffers,
// bulk data (BULK_MAX and a packet).
const SETUP: usize = 0x0000; const SCRATCH: usize = 0x0800;
pub const SMALL: usize = 0x1000;
const REPORTS: usize = 0x3000; const REPORT_AREA: usize = 1024; const MAX_INTERRUPTS: usize = 16;
pub const DATA: usize = REPORTS + MAX_INTERRUPTS * REPORT_AREA;
pub const DMA_BYTES: usize = DATA + mind::usb::BULK_MAX + 1024;
const _: () = assert!(SMALL + CONTROL_MAX + 512 <= REPORTS && DMA_BYTES <= mind::usb::DWC2_DMA_BYTES);
// FIFO sizes in words, as U-Boot's host has them: receive, non-periodic and periodic transmit.
const RX_FIFO: u32 = 516 + MAX_CHANNELS as u32; const NP_TX_FIFO: u32 = 0x100; const P_TX_FIFO: u32 = 0x200;

const QUEUE: usize = 8; const LONG: usize = 512;
pub const MAX_DEVICES: usize = 16; const MAX_PIPES: usize = 6; const MAX_DEPTH: u8 = 5; const MAX_HC_PIPES: usize = 64;
const SCAN_TRIES: u8 = 3;
const SWEEP_MS: u64 = 5_000; // every hub port is looked at this often; between, only those its status endpoint names
const CONTROL_US: u64 = 5_000_000; const BRIEF_US: u64 = 1_000_000; /* xhci.rs's `control_attempts` */ const BULK_US: u64 = 5_000_000;
const POLL_US: u64 = 20_000; // an interrupt poll's time, a NAK ending it in its (micro)frame
const BULK_POLL_US: u64 = 2_000; // a polled bulk IN, which the core NAKs on by itself, is halted after this

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Control, Bulk, Interrupt }

/// A root port after its reset: the speed of the device it enabled, or no device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Root { High, Full, Low, Nothing }

// One endpoint of a device: its numbers, speed (1 full, 2 low, 3 high), packet size, the translator of the high-speed
// hub that reaches it by split transactions, and the data toggle its next packet carries (HCTSIZ's PID).
#[derive(Clone, Copy)]
struct Pipe { address: u8, endpoint: u8, speed: u8, packet: u16, tt: Option<(u8, u8)>, kind: Kind, toggle: u32 }

// A polled endpoint: its pipe, report length and buffer, poll period and next poll (uptime ms), and the reports kept for
// the client, QUEUE of `stride` bytes on the heap. `lossless` (bulk, and what `keep_all` names): a full queue stops the polls.
struct Interrupt { pipe: usize, length: usize, buffer: usize, stride: usize, period: u64, due: u64, queue: Vec<u8>, lengths: [u16; QUEUE], head: usize, count: usize, failed: bool, code: u32, revivals: u32, reported: bool, lossless: bool }

// What a transfer did: the bytes it moved, the device's NAK (for a poll), or a completion code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Got { Done(usize), Nak, Fail(u32) }

// What the channel said when it halted: HCINT, the bytes and packets HCTSIZ had left, and its next PID.
#[derive(Clone, Copy)]
struct Halt { int: u32, bytes: usize, packets: usize, pid: u32 }

fn now_us() -> u64 { mind::time::monotonic_ns() / 1_000 }
// Waits until `done` or `us` passed: spun for 2 ms, then a look every millisecond.
fn wait_us(us: u64, mut done: impl FnMut() -> bool) -> bool {
    let start = now_us();
    loop {
        if done() { return true; }
        let spent = now_us().saturating_sub(start);
        if spent >= us { return done(); }
        if spent >= 2_000 { mind::time::sleep(1); } else { core::hint::spin_loop(); }
    }
}

/// What init's arguments say: `jlq,dwc2-usb` or `snps,dwc2` names a DWC2 in SLOT_DEV0.
pub fn named(args: &str) -> bool { args.split_ascii_whitespace().any(|w| w == "jlq,dwc2-usb" || w == "snps,dwc2") }

pub struct Dwc2 {
    mmio: Mmio, dma: Dma, pub channels: usize, xfer_max: usize, packets_max: usize, high_phy: bool,
    id: u32, hw2: u32, hw3: u32, hw4: u32, pub full_only: bool,
    pipes: [Option<Pipe>; MAX_HC_PIPES], interrupts: [Option<Interrupt>; MAX_INTERRUPTS],
    pub last: u32, pub brief: bool, pub last_int: u32, pub stuck: bool, said_ahb: bool, recoveries: u32, recovered: bool,
}

impl Dwc2 {
    /// The core in `mmio`, its buffers in `dma`: checked before any write, host mode forced, reset, set up and its port
    /// powered. Err names why nothing (or nothing more) was written.
    pub fn init(mmio: Mmio, mut dma: Dma) -> Result<Self, &'static str> {
        if mmio.len() < WINDOW_LEAST { return Err("THE WINDOW IS TOO SMALL FOR THE CORE'S REGISTERS: NOTHING WRITTEN"); }
        if dma.len() < DMA_BYTES { return Err("DMA REGION TOO SMALL: NOTHING WRITTEN"); }
        // The core's DMA addresses are 32 bits.
        if dma.physical(DMA_BYTES - 1) >> 32 != 0 { return Err("DMA REGION ABOVE 4 GIB: NOTHING WRITTEN"); }
        let id = mmio.read32(GSNPSID);
        if !matches!(id & 0xFFFF_F000, 0x4F54_2000 | 0x4F54_3000 | 0x4F54_4000) { return Err("NO DWC2 ID IN GSNPSID (ITS CLOCK, RESET OR POWER MAY BE OFF): NOTHING WRITTEN"); }
        let (hw2, hw3) = (mmio.read32(GHWCFG2), mmio.read32(GHWCFG3));
        if (hw2 >> 3) & 3 != 2 { return Err("NO INTERNAL DMA (GHWCFG2'S ARCHITECTURE): NOTHING WRITTEN"); }
        if matches!(hw2 & 7, 3 | 4) { return Err("A DEVICE-ONLY CORE (GHWCFG2'S MODE): NOTHING WRITTEN"); }
        let channels = ((((hw2 >> 14) & 0xF) + 1) as usize).min(MAX_CHANNELS);
        let xfer_max = (1usize << (11 + (hw3 & 0xF))) - 1;
        let packets_max = (1usize << (4 + ((hw3 >> 4) & 7))) - 1;
        let (usbcfg, hw4) = (mmio.read32(GUSBCFG), mmio.read32(GHWCFG4));
        // A high-speed PHY (GHWCFG2's type, not the full-speed one selected) clocks full and low speed at 30 or 60 MHz.
        let high_phy = (hw2 >> 6) & 3 != 0 && usbcfg & PHYSEL == 0;
        dma.zero(0, DATA);
        let hc = Self { mmio, dma, channels, xfer_max, packets_max, high_phy, id, hw2, hw3, hw4, full_only: hw2 & SINGLE_POINT != 0,
            pipes: [None; MAX_HC_PIPES], interrupts: [const { None }; MAX_INTERRUPTS], last: 0, brief: false, last_int: 0, stuck: false, said_ahb: false, recoveries: 0, recovered: false };
        hc.setup()?;
        Ok(hc)
    }

    // Host mode forced, the core reset and set up, every channel halted, the port powered: at the start, and again after
    // a channel that did not halt. Err names the step that failed.
    fn setup(&self) -> Result<(), &'static str> {
        self.set(GAHBCFG, 0); self.set(GINTMSK, 0);
        self.set(PCGCCTL, 0);
        // Host mode forced first: it lasts through the soft reset, after which the core comes back to it.
        let usbcfg = self.reg(GUSBCFG);
        self.set(GUSBCFG, (usbcfg & !FORCE_DEVICE & !7) | FORCE_HOST | TOUTCAL);
        if !wait_us(110_000, || self.reg(GINTSTS) & CURMOD_HOST != 0) { return Err("NOT IN HOST MODE 110 MS AFTER FORCEHSTMODE"); }
        self.soft_reset(self.id)?;
        if !wait_us(110_000, || self.reg(GINTSTS) & CURMOD_HOST != 0) { return Err("NOT IN HOST MODE AGAIN AFTER THE SOFT RESET"); }
        self.set(GAHBCFG, DMA_EN | INCR4);
        self.set(HCFG, (self.reg(HCFG) & !7) | if self.high_phy { 0 } else { 1 } | if self.full_only { FSLSSUPP } else { 0 });
        // From 2.92a the frame interval may be written while the port runs (Linux's reload_ctl), once, before it does.
        if self.id & 0xFFFF >= 0x292A { self.set(HFIR, self.reg(HFIR) | RLDCTRL); }
        // The FIFOs, where the core lets them be sized, within its depth; with dedicated FIFOs (from 2.91a) the channels'
        // DMA state goes after them (GDFIFOCFG's EPInfoBase), as Linux's host puts it.
        if self.hw2 & 1 << 19 != 0 {
            let depth = self.hw3 >> 16;
            let (rx, np, p) = if RX_FIFO + NP_TX_FIFO + P_TX_FIFO <= depth { (RX_FIFO, NP_TX_FIFO, P_TX_FIFO) } else { (depth / 2, depth / 4, depth - depth / 2 - depth / 4) };
            self.set(GRXFSIZ, rx); self.set(GNPTXFSIZ, np << 16 | rx); self.set(HPTXFSIZ, p << 16 | (rx + np));
            if self.hw4 & DED_FIFO != 0 && self.id & 0xFFFF >= 0x291A { self.set(GDFIFOCFG, (self.reg(GDFIFOCFG) & 0xFFFF) | (rx + np + p) << 16); }
        }
        self.set(GOTGCTL, self.reg(GOTGCTL) & !(1 << 10)); // HstSetHNPEn off
        self.set(GRSTCTL, TXFFLSH | TXF_ALL);
        if !wait_us(10_000, || self.reg(GRSTCTL) & TXFFLSH == 0) { return Err("THE TRANSMIT FIFOS WERE NOT FLUSHED"); }
        self.set(GRSTCTL, RXFFLSH);
        if !wait_us(10_000, || self.reg(GRSTCTL) & RXFFLSH == 0) { return Err("THE RECEIVE FIFO WAS NOT FLUSHED"); }
        // Every channel halted, its interrupts masked and cleared.
        for n in 0..self.channels {
            let c = self.reg(hcchar(n));
            if c & CHENA != 0 {
                self.set(hcchar(n), (c & !(1 << 15)) | CHENA | CHDIS);
                if !wait_us(10_000, || self.reg(hcchar(n)) & CHENA == 0) { return Err("A CHANNEL THE FIRMWARE LEFT ON DID NOT HALT"); }
            }
            self.set(hcintmsk(n), 0); self.set(hcint(n), ALL_INT);
        }
        // The port powered and out of any reset the firmware left (U-Boot's remove leaves PrtRst set).
        let port = self.reg(HPRT0) & !WRITE_ONE_CLEARS;
        self.set(HPRT0, (port & !PRTRST) | PRTPWR);
        mind::time::sleep(20);
        Ok(())
    }

    // A channel that did not halt (its port gone while it ran): the core reset and set up again, and the bus told to
    // forget its devices. Past RECOVERIES, or if the set-up fails, no more transfers.
    fn recover(&mut self) {
        self.recoveries += 1;
        if self.recoveries > RECOVERIES { self.stuck = true; mind::println!("[USB] DWC2: SET UP AGAIN {} TIMES: NO MORE TRANSFERS", RECOVERIES); return; }
        for slot in self.interrupts.iter_mut().flatten() { slot.count = 0; }
        match self.setup() {
            Ok(()) => { self.recovered = true; mind::println!("[USB] DWC2: THE CORE IS SET UP AGAIN (TIME {}); ITS DEVICES ARE SET UP AFRESH", self.recoveries); }
            Err(why) => { self.stuck = true; mind::println!("[USB] DWC2: THE CORE COULD NOT BE SET UP AGAIN: {}: NO MORE TRANSFERS", why); }
        }
    }
    /// Whether the core was set up again since the last look: every device it had is gone.
    pub fn take_recovered(&mut self) -> bool { core::mem::take(&mut self.recovered) }

    // The core soft reset: the AHB master idle first, the reset's end by its bit (or by CSFTRST_DONE from 4.20a), idle again.
    fn soft_reset(&self, id: u32) -> Result<(), &'static str> {
        if !wait_us(100_000, || self.reg(GRSTCTL) & AHB_IDLE != 0) { return Err("THE AHB MASTER NOT IDLE BEFORE THE SOFT RESET"); }
        self.set(GRSTCTL, CSFTRST);
        if id & 0xFFFF >= 0x420A {
            if !wait_us(10_000, || self.reg(GRSTCTL) & CSFTRST_DONE != 0) { return Err("THE SOFT RESET DID NOT END (CSFTRST_DONE)"); }
            self.set(GRSTCTL, (self.reg(GRSTCTL) & !CSFTRST) | CSFTRST_DONE);
        } else if !wait_us(10_000, || self.reg(GRSTCTL) & CSFTRST == 0) { return Err("THE SOFT RESET DID NOT END"); }
        if !wait_us(100_000, || self.reg(GRSTCTL) & AHB_IDLE != 0) { return Err("THE AHB MASTER NOT IDLE AFTER THE SOFT RESET"); }
        Ok(())
    }

    fn reg(&self, r: usize) -> u32 { self.mmio.read32(r) }
    fn set(&self, r: usize, value: u32) { self.mmio.write32(r, value) }
    /// The registers a run's log names: GSNPSID, GHWCFG2-4, GUSBCFG, GAHBCFG, GINTSTS, HCFG, HPRT0.
    pub fn registers(mmio: &Mmio) -> [u32; 9] {
        [GSNPSID, GHWCFG2, GHWCFG3, GHWCFG4, GUSBCFG, GAHBCFG, GINTSTS, HCFG, HPRT0].map(|r| mmio.read32(r))
    }
    pub fn frame(&self) -> u32 { self.reg(HFNUM) & 0xFFFF }

    // Root port: one, HPRT0.
    pub fn port_status(&self) -> u32 { self.reg(HPRT0) }
    pub fn connected(&self) -> bool { self.port_status() & CONNSTS != 0 }
    /// Clears the port's changes (written as ones, the enable never); true if its connection changed.
    pub fn acknowledge(&self) -> bool {
        let value = self.port_status();
        let changes = value & (CONNDET | ENCHNG | OVRCURRCHNG);
        if changes != 0 { self.set(HPRT0, (value & !WRITE_ONE_CLEARS) | changes); }
        value & CONNDET != 0
    }
    /// Resets the port for 50 ms (USB 2.0, 7.1.7.5) and says the speed of the device it enabled.
    pub fn enable_port(&mut self) -> Root {
        if !self.connected() { return Root::Nothing; }
        let value = self.port_status() & !WRITE_ONE_CLEARS;
        self.set(HPRT0, value | PRTRST);
        mind::time::sleep(50);
        self.set(HPRT0, self.port_status() & !WRITE_ONE_CLEARS & !PRTRST);
        if !wait_us(100_000, || self.port_status() & PRTENA != 0) { return Root::Nothing; }
        let speed = (self.port_status() >> 17) & 3;
        self.set(HFIR, (self.reg(HFIR) & !0xFFFF) | self.frame_interval(speed));
        mind::time::sleep(20); // reset recovery
        self.acknowledge();
        match speed { 0 => Root::High, 1 => Root::Full, 2 => Root::Low, _ => Root::Nothing }
    }

    // HFIR's interval for a port at `speed` (0 high): PHY clocks in a microframe or a frame, the clock by GUSBCFG's PHY
    // selects (48 MHz full-speed serial, 60 MHz ULPI or 8-bit UTMI+, 30 MHz 16-bit UTMI+), as Linux's host writes it.
    fn frame_interval(&self, speed: u32) -> u32 {
        let usbcfg = self.reg(GUSBCFG);
        let mhz = if usbcfg & PHYSEL != 0 { 48 } else if usbcfg & ULPI_UTMI_SEL == 0 && usbcfg & PHYIF16 != 0 { 30 } else { 60 };
        if speed == 0 { 125 * mhz - 1 } else { 1000 * mhz - 1 }
    }

    /// A pipe for endpoint `endpoint` of device `address` at `speed` (1 full, 2 low, 3 high), reached through the
    /// translator `tt` of a high-speed hub by split transactions when it has one.
    pub fn pipe(&mut self, address: u8, endpoint: u8, speed: u8, packet: u16, tt: Option<(u8, u8)>, kind: Kind) -> Option<usize> {
        let free = self.pipes.iter().position(Option::is_none)?;
        self.pipes[free] = Some(Pipe { address, endpoint, speed, packet: packet.clamp(1, 1024), tt, kind, toggle: DATA0 });
        Some(free)
    }
    pub fn drop_pipe(&mut self, p: usize) {
        if let Some(i) = self.armed(p) { self.interrupts[i] = None; }
        if let Some(slot) = self.pipes.get_mut(p) { *slot = None; }
    }

    // Starts a transaction on the channel: `bytes` in `packets` to or from `buffer`, with `pid`; a split's start or
    // completion when the pipe has a translator.
    fn start(&mut self, pipe: &Pipe, input: bool, pid: u32, buffer: usize, bytes: usize, packets: usize, complete: bool) {
        let kind = match pipe.kind { Kind::Control => 0, Kind::Bulk => 2, Kind::Interrupt => 3 };
        let mut c = pipe.packet as u32 & 0x7FF | (pipe.endpoint as u32 & 0xF) << 11 | (input as u32) << 15 | kind << 18 | 1 << 20 | (pipe.address as u32 & 0x7F) << 22;
        if pipe.speed == 2 { c |= LSPDDEV; }
        let split = pipe.tt.map_or(0, |(hub, port)| SPLTENA | XACT_ALL | (hub as u32 & 0x7F) << 7 | port as u32 & 0x7F | if complete { COMPSPLT } else { 0 });
        self.set(hcsplt(CH), split);
        self.set(hctsiz(CH), bytes as u32 | (packets as u32) << 19 | pid << 29);
        self.set(hcdma(CH), self.dma.physical(buffer) as u32);
        self.set(hcintmsk(CH), 0);
        self.set(hcint(CH), ALL_INT);
        barrier();
        // A periodic transaction goes in the next (micro)frame: its parity.
        if pipe.kind == Kind::Interrupt && self.frame() & 1 == 0 { c |= ODDFRM; }
        self.set(hcchar(CH), c | CHENA);
    }

    // Waits for the channel to halt within `us`; past it, halts it (TIMED_OUT). None: it never halted.
    fn halt(&mut self, us: u64) -> Option<Halt> {
        let mut int = 0;
        let halted = wait_us(us, || { int = self.reg(hcint(CH)); int & CHHLTD != 0 });
        if !halted {
            let c = self.reg(hcchar(CH));
            self.set(hcchar(CH), c | CHENA | CHDIS);
            if !wait_us(20_000, || { int = self.reg(hcint(CH)); int & CHHLTD != 0 }) {
                mind::println!("[USB] DWC2: THE CHANNEL DID NOT HALT WHEN TOLD (HCCHAR {:08X}, HCINT {:08X}, HPRT0 {:08X})", self.reg(hcchar(CH)), int, self.port_status());
                self.last_int = int;
                self.recover();
                return None;
            }
            int |= TIMED_OUT;
        }
        barrier();
        self.last_int = int;
        let t = self.reg(hctsiz(CH));
        if int & AHBERR != 0 && !self.said_ahb { self.said_ahb = true; mind::println!("[USB] DWC2: AN AHB ERROR (HCDMA {:08X}): THE DMA REGION?", self.reg(hcdma(CH))); }
        Some(Halt { int, bytes: (t & 0x7_FFFF) as usize, packets: ((t >> 19) & 0x3FF) as usize, pid: (t >> 29) & 3 })
    }

    // `length` bytes to or from `buffer` on pipe `p`, from its toggle on; NAKs retried until `us` passed, or the first
    // ends it when `once` (a poll). Split transactions a packet at a time when the pipe has a translator.
    fn transfer(&mut self, p: usize, input: bool, buffer: usize, length: usize, us: u64, once: bool) -> Got {
        if self.stuck { return Got::Fail(NO_ANSWER); }
        let Some(pipe) = self.pipes.get(p).copied().flatten() else { return Got::Fail(NO_ANSWER) };
        // A disabled port runs no channel, and one started then might never halt: the transfer fails at once.
        if self.port_status() & PRTENA == 0 { self.last = NO_ANSWER; self.last_int = 0; return Got::Fail(NO_ANSWER); }
        let got = if pipe.tt.is_some() { self.split(p, input, buffer, length, us, once) } else { self.plain(p, input, buffer, length, us, once) };
        self.last = match got { Got::Fail(code) => code, _ => 1 };
        got
    }

    fn plain(&mut self, p: usize, input: bool, buffer: usize, length: usize, us: u64, once: bool) -> Got {
        let until = now_us() + us;
        let (mut moved, mut errors) = (0usize, 0u8);
        loop {
            let Some(pipe) = self.pipes[p] else { return Got::Fail(NO_ANSWER) };
            let mps = pipe.packet as usize;
            let left = length - moved;
            // Whole packets for IN; within the core's transfer size and packet count.
            let most = (self.packets_max.min(self.xfer_max / mps)).max(1);
            let packets = left.div_ceil(mps).clamp(1, most);
            let bytes = if input { packets * mps } else { left.min(packets * mps) };
            let remaining = until.saturating_sub(now_us()).max(1);
            self.start(&pipe, input, pipe.toggle, buffer + moved, bytes, packets, false);
            let Some(h) = self.halt(remaining) else { return Got::Fail(NO_ANSWER) };
            // What moved: IN by the bytes left, OUT by the packets sent.
            let done = if input { bytes - h.bytes.min(bytes) } else if h.int & XFERCOMPL != 0 { bytes } else { ((packets - h.packets.min(packets)) * mps).min(bytes) };
            moved += done.min(length - moved);
            if let Some(q) = self.pipes[p].as_mut() { q.toggle = h.pid; }
            if h.int & XFERCOMPL != 0 && h.int & TIMED_OUT == 0 {
                errors = 0;
                if moved >= length || (input && done < bytes) { return Got::Done(moved); }
                continue;
            }
            if h.int & STALLED != 0 { if let Some(q) = self.pipes[p].as_mut() { q.toggle = DATA0; } return Got::Fail(STALL); }
            if h.int & BBLERR != 0 { return Got::Fail(BABBLE); }
            if h.int & AHBERR != 0 { return Got::Fail(TRANSACTION); }
            if h.int & TIMED_OUT != 0 { return if once && moved > 0 { Got::Done(moved) } else if once { Got::Nak } else { Got::Fail(NO_ANSWER) }; }
            // A NAK (the core halts on it for a periodic or OUT transfer), a high-speed OUT packet taken with NYET, an overrun.
            if h.int & (NAK | NYET | FRMOVRUN) != 0 && h.int & (XACTERR | DATATGLERR) == 0 {
                errors = 0;
                if input && done > 0 && done % mps != 0 { return Got::Done(moved); }
                if once { return if moved > 0 { Got::Done(moved) } else { Got::Nak }; }
                if now_us() >= until { return Got::Fail(NO_ANSWER); }
                continue;
            }
            errors += 1;
            if errors >= RETRIES || now_us() >= until { return Got::Fail(TRANSACTION); }
        }
    }

    // Split transactions through the pipe's translator (USB 2.0, 11.17-11.20): a start, then completions until the
    // translator has the device's answer, a packet at a time. A periodic one's start goes in microframes 0-3, so that
    // its completions fit in the frame; one not complete 4 microframes after its start is a miss.
    fn split(&mut self, p: usize, input: bool, buffer: usize, length: usize, us: u64, once: bool) -> Got {
        let until = now_us() + us;
        let (mut moved, mut errors) = (0usize, 0u8);
        loop {
            let Some(pipe) = self.pipes[p] else { return Got::Fail(NO_ANSWER) };
            let mps = pipe.packet as usize;
            let bytes = if input { mps } else { (length - moved).min(mps) };
            let periodic = pipe.kind == Kind::Interrupt;
            if periodic { wait_us(1_000, || (self.frame() + 1) & 7 <= 3); }
            self.start(&pipe, input, pipe.toggle, buffer + moved, bytes, 1, false);
            let Some(h) = self.halt(until.saturating_sub(now_us()).max(1)) else { return Got::Fail(NO_ANSWER) };
            let outcome = if h.int & ACK != 0 && h.int & TIMED_OUT == 0 {
                let started = self.frame();
                loop {
                    self.start(&pipe, input, pipe.toggle, buffer + moved, bytes, 1, true);
                    let Some(c) = self.halt(until.saturating_sub(now_us()).max(1)) else { return Got::Fail(NO_ANSWER) };
                    if c.int & NYET != 0 && c.int & TIMED_OUT == 0 {
                        if periodic && (self.frame().wrapping_sub(started) & 0x3FFF) > 4 { break c; }
                        if now_us() >= until { break c; }
                        continue;
                    }
                    break c;
                }
            } else { h };
            let int = outcome.int;
            if int & XFERCOMPL != 0 && int & TIMED_OUT == 0 {
                errors = 0;
                let done = if input { bytes - outcome.bytes.min(bytes) } else { bytes };
                moved += done.min(length - moved);
                if let Some(q) = self.pipes[p].as_mut() { q.toggle = outcome.pid; }
                if moved >= length || (input && done < mps) { return Got::Done(moved); }
                continue;
            }
            if int & STALLED != 0 { if let Some(q) = self.pipes[p].as_mut() { q.toggle = DATA0; } return Got::Fail(STALL); }
            if int & BBLERR != 0 { return Got::Fail(BABBLE); }
            if int & AHBERR != 0 { return Got::Fail(TRANSACTION); }
            if int & TIMED_OUT != 0 || now_us() >= until { return if once && moved > 0 { Got::Done(moved) } else if once { Got::Nak } else { Got::Fail(NO_ANSWER) }; }
            // The device's NAK, the translator's busy NAK, a periodic miss (NYET past its window) or an overrun: again.
            if int & (NAK | NYET | FRMOVRUN) != 0 && int & (XACTERR | DATATGLERR) == 0 {
                errors = 0;
                if once { return if moved > 0 { Got::Done(moved) } else { Got::Nak }; }
                continue;
            }
            errors += 1;
            if errors >= RETRIES { return Got::Fail(TRANSACTION); }
        }
    }

    /// A control transfer on pipe `p` with up to CONTROL_MAX bytes of data in SMALL; the bytes moved.
    pub fn control(&mut self, p: usize, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<usize, u32> {
        if length as usize > CONTROL_MAX { return Err(2); }
        let setup = [request_type, request, value as u8, (value >> 8) as u8, index as u8, (index >> 8) as u8, length as u8, (length >> 8) as u8];
        self.dma.bytes(SETUP, 8).copy_from_slice(&setup);
        let until = now_us() + if self.brief { BRIEF_US } else { CONTROL_US };
        let toggle = |hc: &mut Self, pid: u32| if let Some(q) = hc.pipes[p].as_mut() { q.toggle = pid; };
        toggle(self, PID_SETUP);
        let left = |until: u64| until.saturating_sub(now_us()).max(1);
        match self.transfer(p, false, SETUP, 8, left(until), false) { Got::Done(_) => {}, Got::Fail(code) => return Err(code), Got::Nak => return Err(NO_ANSWER) }
        let input = request_type & 0x80 != 0;
        let mut got = 0;
        if length > 0 {
            toggle(self, DATA1);
            got = match self.transfer(p, input, SMALL, length as usize, left(until), false) { Got::Done(n) => n, Got::Fail(code) => return Err(code), Got::Nak => return Err(NO_ANSWER) };
        }
        // The status stage: a zero-length packet the other way, DATA1.
        toggle(self, DATA1);
        match self.transfer(p, !(input && length > 0), SCRATCH, 0, left(until), false) { Got::Done(_) => Ok(got), Got::Fail(code) => Err(code), Got::Nak => Err(NO_ANSWER) }
    }

    /// A bulk transfer of `length` bytes in DATA on pipe `p`; the bytes moved (fewer: a short packet).
    pub fn bulk(&mut self, p: usize, input: bool, length: usize) -> Result<usize, u32> {
        match self.transfer(p, input, DATA, length, BULK_US, false) { Got::Done(n) => Ok(n), Got::Fail(code) => Err(code), Got::Nak => Err(NO_ANSWER) }
    }

    /// Starts polling interrupt IN pipe `p`, or a bulk IN one, at `interval` (the endpoint descriptor's): reports of up
    /// to `packet` bytes, or of `longest` bytes for reports of several packets that end with a short one.
    pub fn arm(&mut self, p: usize, packet: u16, interval: u8, longest: Option<u16>) -> bool {
        let Some(pipe) = self.pipes.get(p).copied().flatten() else { return false };
        let Some(slot) = self.interrupts.iter().position(Option::is_none) else { return false };
        if pipe.packet as usize > REPORT_AREA - LONG { return false; }
        let length = longest.filter(|&l| l > packet).map_or(packet as usize, |l| l as usize).clamp(1, LONG);
        // bInterval: 2^(n-1) microframes at high speed, n ms at full and low speed.
        let period = if pipe.kind == Kind::Bulk { 1 } else if pipe.speed == 3 { ((1u64 << interval.clamp(1, 16).saturating_sub(1)) / 8).max(1) } else { (interval as u64).max(1) };
        let lossless = pipe.kind == Kind::Bulk;
        self.interrupts[slot] = Some(Interrupt { pipe: p, length, buffer: REPORTS + slot * REPORT_AREA, stride: length, period, due: 0, queue: alloc::vec![0; QUEUE * length],
            lengths: [0; QUEUE], head: 0, count: 0, failed: false, code: 0, revivals: 0, reported: false, lossless });
        true
    }
    /// The code (as xHCI names it) armed endpoint `p` failed with; None: it did not.
    pub fn failure(&self, p: usize) -> Option<u32> { self.interrupts.iter().flatten().find(|e| e.pipe == p && e.failed).map(|e| e.code) }

    /// Polls armed endpoint `p` again after a failure, from the toggle `transfer` left in its pipe; how often so far.
    pub fn revive(&mut self, p: usize) -> Option<u32> {
        let e = self.interrupts.iter_mut().flatten().find(|e| e.pipe == p && e.failed)?;
        e.failed = false; e.due = 0; e.revivals += 1;
        Some(e.revivals)
    }
    /// The data toggle of pipe `p` back at DATA0.
    pub fn rewind(&mut self, p: usize) { if let Some(q) = self.pipes[p].as_mut() { q.toggle = DATA0; } }
    pub fn armed(&self, p: usize) -> Option<usize> { self.interrupts.iter().position(|e| e.as_ref().is_some_and(|e| e.pipe == p)) }
    /// Armed endpoint `index` loses no report to a client that comes late (700-DRV-0178).
    pub fn keep_all(&mut self, index: usize) { if let Some(e) = self.interrupts[index].as_mut() { e.lossless = true; } }
    /// The report length an armed endpoint polls with.
    pub fn armed_length(&self, index: usize) -> u32 { self.interrupts[index].as_ref().map_or(0, |e| e.length as u32) }

    /// Polls each armed endpoint whose period has passed, once: a report is queued, a NAK leaves nothing, a failure
    /// stops its polls.
    pub fn pump(&mut self) {
        let now = mind::time::uptime_ms() as u64;
        for slot in 0..MAX_INTERRUPTS {
            let Some(e) = self.interrupts[slot].as_mut() else { continue };
            if e.failed || (e.lossless && e.count == QUEUE) || now < e.due { continue; }
            e.due = now + e.period;
            let (p, length, buffer) = (e.pipe, e.length, e.buffer);
            let us = if self.pipes[p].is_some_and(|q| q.kind == Kind::Bulk && q.tt.is_none()) { BULK_POLL_US } else { POLL_US };
            let got = self.transfer(p, true, buffer, length, us, true);
            let address = self.pipes[p].map_or(0, |q| q.address);
            let Some(e) = self.interrupts[slot].as_mut() else { continue };
            match got {
                Got::Nak => {}
                Got::Fail(code) => {
                    e.failed = true; e.code = code;
                    if revive::said(e.revivals) { mind::println!("[USB] DWC2 DEVICE {} PIPE {}: POLL FAILED (COMPLETION {})", address, p, code); }
                }
                Got::Done(n) => {
                    if !e.reported { e.reported = true; mind::println!("[USB] DWC2 DEVICE {} PIPE {}: FIRST REPORT ({} BYTES)", address, p, n); }
                    let at = (e.head + e.count) % QUEUE;
                    if e.count == QUEUE { e.head = (e.head + 1) % QUEUE; } else { e.count += 1; }
                    let n = n.min(e.stride);
                    e.queue[at * e.stride..at * e.stride + n].copy_from_slice(self.dma.bytes(buffer, n));
                    e.lengths[at] = n as u16;
                }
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
    pub fn forget(&mut self, p: usize) { if let Some(i) = self.armed(p) { if let Some(e) = self.interrupts[i].as_mut() { e.count = 0; } } }

    pub fn small(&mut self, length: usize) -> &mut [u8] { self.dma.bytes(SMALL, length) }
    pub fn data(&mut self, length: usize) -> &mut [u8] { self.dma.bytes(DATA, length) }
}

// The bus behind the root port: its devices, hubs and the interfaces class drivers claim, as in ehci.rs.
#[derive(Clone, Copy)]
pub struct Device {
    address: u8, depth: u8, speed: u8,
    parent: Option<(usize, u8)>, tt: Option<(u8, u8)>,
    hub_ports: u8, failed: u16, tries: PortTries, status: Option<usize>, pending: u16,
    pub generation: u16, ep0: usize, pipes: [(u8, usize); MAX_PIPES], pipe_count: usize,
    pub interfaces: [Iface; MAX_INTERFACES], pub count: usize,
}

pub struct Bus { pub hc: Dwc2, pub devices: [Option<Device>; MAX_DEVICES], generation: u16, addresses: u128, root_tries: u8, root_failed: bool, swept: u64 }

impl Bus {
    pub fn new(hc: Dwc2) -> Self {
        mind::println!("[USB] DWC2: {} CHANNELS, TRANSFERS UP TO {} BYTES AND {} PACKETS, {} PHY; PORT HPRT0 {:08X}", hc.channels, hc.xfer_max, hc.packets_max,
            if hc.high_phy { "A HIGH-SPEED" } else { "A FULL-SPEED" }, hc.port_status());
        if hc.full_only {
            mind::println!("[USB] DWC2: A SINGLE-POINT CORE (GHWCFG2 {:08X}), WITHOUT SPLIT TRANSACTIONS: THE PORT RUNS AT FULL AND LOW SPEED ONLY, A HUB AT FULL SPEED", hc.hw2);
        }
        Self { hc, devices: [None; MAX_DEVICES], generation: 0, addresses: 1, root_tries: 0, root_failed: false, swept: 0 }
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
        let result = self.hc.control(device.ep0, request_type, request, value, windex, length);
        if let Err(code) = result { mind::println!("[USB] DWC2 DEVICE {} REQUEST {:02X} {:02X} {:04X}: COMPLETION {} (HCINT {:03X})", device.address, request_type, request, value, code, self.hc.last_int & ALL_INT); return result; }
        // The device's data toggle begins again with this one (USB 2.0, 9.4.5): the pipe's with it (000-DRV-0181).
        if (request_type, request, value) == (0x02, 1, 0) { if let Some(p) = self.pipe_of(index, windex as u8) { self.hc.rewind(p); } }
        result
    }

    /// Looks at the root port and every hub port: new devices are set up, gone ones removed.
    pub fn scan(&mut self) {
        // The core set up again: what it had is gone, and the port is looked at afresh.
        if self.hc.take_recovered() {
            for index in 0..MAX_DEVICES { if self.devices[index].is_some_and(|d| d.parent.is_none()) { self.remove(index); } }
            self.root_failed = false; self.root_tries = 0;
        }
        let changed = self.hc.acknowledge();
        let connected = self.hc.connected();
        let present = (0..MAX_DEVICES).find(|&i| self.devices[i].is_some_and(|d| d.parent.is_none()));
        if changed { self.root_failed = false; self.root_tries = 0; mind::println!("[USB] DWC2 PORT: {} (HPRT0 {:08X})", if connected { "CONNECTED" } else { "DISCONNECTED" }, self.hc.port_status()); }
        let mut root_done = false;
        if let Some(index) = present { if !connected || changed { self.remove(index); } else { root_done = true; } }
        if !root_done && connected && !self.root_failed {
            let root = self.hc.enable_port();
            let speed = match root { Root::High => 3, Root::Full => 1, Root::Low => 2, Root::Nothing => 0 };
            let set_up = if speed == 0 { None } else {
                mind::println!("[USB] DWC2 PORT: A {}-SPEED DEVICE (HPRT0 {:08X})", speed_name(speed), self.hc.port_status());
                self.hc.brief = self.root_tries + 1 < SCAN_TRIES; // as on xHCI: all but the last try wait a second
                let index = self.enumerate(0, speed, None);
                self.hc.brief = false;
                index
            };
            if set_up.is_none() {
                self.root_tries += 1;
                if self.root_tries >= SCAN_TRIES { self.root_failed = true; }
                mind::println!("[USB] DWC2 PORT: DEVICE NOT SET UP (COMPLETION {}, HPRT0 {:08X}, TRY {} OF {})", self.hc.last, self.hc.port_status(), self.root_tries, SCAN_TRIES);
            }
        }
        // Hub ports: those the hub's status endpoint names, and all of them every SWEEP_MS or without one.
        let now = mind::time::uptime_ms() as u64;
        let sweep = now >= self.swept + SWEEP_MS;
        if sweep { self.swept = now; }
        for hub in 0..MAX_DEVICES {
            let Some(device) = self.devices[hub] else { continue };
            if device.hub_ports == 0 { continue; }
            let mut pending = device.pending;
            match device.status.and_then(|p| self.hc.armed(p)) {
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
                let set_up = self.reset_hub_port(hub, port).and_then(|speed| self.enumerate(device.depth + 1, speed, Some((hub, port))));
                self.hc.brief = false;
                let again = self.devices[hub].as_mut().is_some_and(|d| match set_up {
                    Some(_) => { d.tries.settled(bit); false }
                    None if d.tries.failed(bit) => { d.pending |= bit; true }
                    None => { d.failed |= bit; false }
                });
                if set_up.is_none() {
                    mind::println!("[USB] DWC2 HUB {} PORT {}: DEVICE NOT SET UP (COMPLETION {}, TRY {} OF 2)", device.address, port, self.hc.last, 2 - again as u8);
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
        Some(if status & 0x200 != 0 { 2 } else if status & 0x400 != 0 { 3 } else { 1 })
    }

    // A device on the root port or a hub port: address, descriptors, configuration, its endpoints or its hub ports.
    fn enumerate(&mut self, depth: u8, speed: u8, parent: Option<(usize, u8)>) -> Option<usize> {
        let index = self.devices.iter().position(Option::is_none)?;
        let address = (1..128u8).find(|&a| self.addresses & 1 << a == 0)?;
        let tt = parent.and_then(|(p, port)| { let hub = self.devices[p]?; if hub.speed == 3 && speed < 3 { Some((hub.address, port)) } else { hub.tt } });
        // Address 0 with the smallest packet size, for the first 8 bytes of the device descriptor and SET_ADDRESS.
        let zero = self.hc.pipe(0, 0, speed, if speed == 3 { 64 } else { 8 }, tt, Kind::Control)?;
        let mut device = Device { address: 0, depth, speed, parent, tt, hub_ports: 0, failed: 0, tries: PortTries::default(), status: None, pending: 0, generation: 0, ep0: zero, pipes: [(0, 0); MAX_PIPES], pipe_count: 0, interfaces: [Iface::default(); MAX_INTERFACES], count: 0 };
        self.devices[index] = Some(device);
        let first = self.control(index, 0x80, 6, 0x0100, 0, 8).ok().map(|_| self.hc.small(8)[7] as u16);
        let addressed = first.is_some() && self.control(index, 0x00, 5, address as u16, 0, 0).is_ok();
        self.hc.drop_pipe(zero);
        self.devices[index] = None;
        let packet = first.filter(|_| addressed)?;
        mind::time::sleep(10); // SET_ADDRESS recovery, as xHCI waits (211-DRV-0119)
        let ep0 = self.hc.pipe(address, 0, speed, if matches!(packet, 8 | 16 | 32 | 64) { packet } else { 8 }, tt, Kind::Control)?;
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
        let (config, total) = self.config(index)?;
        let config = &config[..total];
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
        mind::println!("[USB] DWC2 {:04X}:{:04X} ADDRESS {} ({} SPEED){}", vendor, product, device.address, speed_name(device.speed), if hub { " HUB" } else { "" });
        if let Some((hub, port)) = device.tt {
            mind::println!("[USB] DWC2 DEVICE {}: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB {} PORT {}", device.address, hub, port);
        }
        // Pipes for the endpoints of the interfaces a class driver serves; a hub's are polled.
        let mut pipes = [(0u8, 0usize); MAX_PIPES]; let mut pipe_count = 0;
        for iface in interfaces[..count].iter().filter(|i| mind::usb::served(&i.info)) {
            for endpoint in iface.info.endpoints() {
                if !(endpoint.is_bulk() || endpoint.is_interrupt()) || pipe_count == MAX_PIPES { continue; }
                let kind = if endpoint.is_bulk() { Kind::Bulk } else { Kind::Interrupt };
                let Some(p) = self.hc.pipe(device.address, endpoint.address & 0xF, device.speed, endpoint.packet, device.tt, kind) else { break };
                pipes[pipe_count] = (endpoint.address, p); pipe_count += 1;
            }
        }
        if let Some(d) = self.devices[index].as_mut() { d.pipes = pipes; d.pipe_count = pipe_count; d.interfaces = interfaces; d.count = count; }
        if hub && device.depth < MAX_DEPTH {
            self.control(index, 0xA0, 6, 0x2900, 0, 9).ok()?;
            let descriptor: [u8; 9] = self.hc.small(9).try_into().ok()?;
            let (ports, power) = (descriptor[2].min(15), descriptor[5] as u64 * 2);
            for port in 1..=ports { let _ = self.control(index, 0x23, 3, 8, port as u16, 0); } // SET_FEATURE PORT_POWER
            mind::time::sleep(power.clamp(20, 500) as usize);
            // The status endpoint: a bit for each port whose status changed, polled at its interval.
            let endpoint = interfaces[..count].iter().filter(|i| i.info.class == CLASS_HUB).flat_map(|i| i.info.endpoints().iter().copied()).find(|e| e.is_interrupt() && e.is_in());
            let status = endpoint.and_then(|e| {
                let p = self.hc.pipe(device.address, e.address & 0xF, device.speed, e.packet, device.tt, Kind::Interrupt)?;
                if self.hc.arm(p, e.packet, e.interval, None) { Some(p) } else { self.hc.drop_pipe(p); None }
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
            None => { self.root_failed = false; self.root_tries = 1; }
        }
    }

    /// Removes a device that went away, and everything behind it if it is a hub.
    pub fn remove(&mut self, index: usize) {
        for child in 0..MAX_DEVICES { if self.devices[child].is_some_and(|d| d.parent.is_some_and(|p| p.0 == index)) { self.remove(child); } }
        let Some(device) = self.devices[index].take() else { return };
        for &(_, p) in &device.pipes[..device.pipe_count] { self.hc.drop_pipe(p); }
        if let Some(p) = device.status { self.hc.drop_pipe(p); }
        self.hc.drop_pipe(device.ep0);
        if device.address != 0 { self.addresses &= !(1 << device.address); }
        mind::println!("[USB] DWC2 DEVICE {} GONE", device.address);
    }

    /// A polled endpoint of device `index` that failed is polled again for its next owner, the device's halt cleared first
    /// after a stall (000-DRV-0177): three packets lost to a neighbour's plug no longer end it until a replug.
    pub fn revive(&mut self, index: usize, address: u8) {
        let Some(p) = self.pipe_of(index, address) else { return };
        let Some(code) = self.hc.failure(p) else { return };
        if code == STALL { let _ = self.control(index, 0x02, 1, 0, address as u16, 0); } // CLEAR_FEATURE ENDPOINT_HALT
        let Some(revivals) = self.hc.revive(p) else { return };
        if !revive::said(revivals - 1) { return; }
        mind::println!("[USB] DWC2 DEVICE {} ENDPOINT {:02X}: POLLED AGAIN FOR ITS NEXT OWNER AFTER COMPLETION {} ({}), {} TIMES SO FAR", self.address_of(index), address, code,
            if code == STALL { "ITS HALT CLEARED ON THE DEVICE" } else { "ITS TOGGLE KEPT" }, revivals);
    }
    /// The pipe of a device's endpoint.
    pub fn pipe_of(&self, index: usize, address: u8) -> Option<usize> {
        let device = self.devices[index]?;
        device.pipes[..device.pipe_count].iter().find(|p| p.0 == address).map(|p| p.1)
    }
    pub fn address_of(&self, index: usize) -> u8 { self.devices[index].map_or(0, |d| d.address) }
}
