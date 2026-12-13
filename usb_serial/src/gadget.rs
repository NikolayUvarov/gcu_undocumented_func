// The link's line as a USB device (100005-DRV-0152): a Synopsys DWC2 (HS OTG) core in device mode as a CDC-ACM serial
// function, the POCO C40's one USB controller (JLQ JR510, `jlq,dwc2-usb` at 0x30740000) on the phone's cable to the PC.
// U-Boot's `mind_usb phy gadget` powers the PHY and forces its VBUS-valid on; this file forces device mode, resets the
// core and serves endpoint 0, a bulk IN, a bulk OUT and an interrupt IN in buffer DMA mode, polled. The endpoints are
// chosen from the core's own configuration: on the JR510 its OUT endpoints start at 8 (100005-MOB-0031). Written from
// the core's registers as Linux's drivers/usb/dwc2 and U-Boot's dwc2_udc_otg name them, and from the CDC 1.2 and PSTN
// specifications; tests/usb_dwc2_gadget_host.rs runs this file against a model of the core. No system calls but time.
use mind::dev::{Dma, Mmio};

// Core global registers.
const GAHBCFG: usize = 0x008; const GUSBCFG: usize = 0x00C; const GRSTCTL: usize = 0x010; const GINTSTS: usize = 0x014;
const GINTMSK: usize = 0x018; const GRXFSIZ: usize = 0x024; const GNPTXFSIZ: usize = 0x028; const GSNPSID: usize = 0x040;
const GHWCFG1: usize = 0x044; const GHWCFG2: usize = 0x048; const GHWCFG3: usize = 0x04C; const GHWCFG4: usize = 0x050;
// IN endpoint n's transmit FIFO (n from 1).
const fn dieptxf(n: usize) -> usize { 0x100 + 4 * n }
// Device registers: configuration, control, status, the endpoints' interrupt masks; the power and clock gating word.
const DCFG: usize = 0x800; const DCTL: usize = 0x804; const DSTS: usize = 0x808; const DIEPMSK: usize = 0x810;
const DOEPMSK: usize = 0x814; const DAINTMSK: usize = 0x81C; const PCGCCTL: usize = 0xE00;
const fn diepctl(n: usize) -> usize { 0x900 + 0x20 * n }
const fn diepint(n: usize) -> usize { 0x908 + 0x20 * n }
const fn dieptsiz(n: usize) -> usize { 0x910 + 0x20 * n }
const fn diepdma(n: usize) -> usize { 0x914 + 0x20 * n }
const fn doepctl(n: usize) -> usize { 0xB00 + 0x20 * n }
const fn doepint(n: usize) -> usize { 0xB08 + 0x20 * n }
const fn doeptsiz(n: usize) -> usize { 0xB10 + 0x20 * n }
const fn doepdma(n: usize) -> usize { 0xB14 + 0x20 * n }
/// The window must hold every register used here.
pub const WINDOW_LEAST: usize = PCGCCTL + 4;
const MAX_ENDPOINTS: usize = 16;

// GAHBCFG: DMA on, INCR4 bursts, the global interrupt left off (polled).
const DMA_EN: u32 = 1 << 5; const INCR4: u32 = 3 << 1;
// GUSBCFG as U-Boot's fastboot sets it on the JR510 (a 16-bit UTMI+ PHY, turnaround 5, timeout 7), device mode forced.
const FORCE_HOST: u32 = 1 << 29; const FORCE_DEVICE: u32 = 1 << 30;
const USBCFG: u32 = FORCE_DEVICE | 5 << 10 | 1 << 3 | 7;
// GRSTCTL: core soft reset, its end on cores from 4.20a, the FIFO flushes, the AHB master idle.
const CSFTRST: u32 = 1; const CSFTRST_DONE: u32 = 1 << 29; const RXFFLSH: u32 = 1 << 4; const TXFFLSH: u32 = 1 << 5; const AHB_IDLE: u32 = 1 << 31;
const TXF_ALL: u32 = 0x10;
// GINTSTS: the current mode (1 host), the global OUT NAK in effect, early suspend, suspend, bus reset, enumeration done.
const CURMOD_HOST: u32 = 1; const GOUTNAKEFF: u32 = 1 << 7; const ERLYSUSP: u32 = 1 << 10; const USBSUSP: u32 = 1 << 11;
const USBRST: u32 = 1 << 12; const ENUMDONE: u32 = 1 << 13; const IEPINT: u32 = 1 << 18; const OEPINT: u32 = 1 << 19;
// DCFG: one missed IN token counted, high speed asked; the address. DCTL: the soft disconnect, the global OUT NAK.
const EPMISCNT_1: u32 = 1 << 18; const DEVADDR_SHIFT: u32 = 4; const DEVADDR: u32 = 0x7F << DEVADDR_SHIFT;
const SFTDISCON: u32 = 1 << 1; const SGOUTNAK: u32 = 1 << 9; const CGOUTNAK: u32 = 1 << 10;
// DxEPCTL: packet size, active, type, stall, transmit FIFO, clear and set NAK, DATA0, disable, enable.
const USBACTEP: u32 = 1 << 15; const TYPE_SHIFT: u32 = 18; const STALL: u32 = 1 << 21; const TXFNUM_SHIFT: u32 = 22;
const CNAK: u32 = 1 << 26; const SNAK: u32 = 1 << 27; const SETD0PID: u32 = 1 << 28; const EPDIS: u32 = 1 << 30; const EPENA: u32 = 1 << 31;
const BULK: u32 = 2; const INTERRUPT: u32 = 3;
// DxEPINT: transfer complete, disabled, AHB error, a timeout (endpoint 0 IN) or the setup phase done (OUT), IN NAK in
// effect, a setup packet received (OUT, cores from 3.00a).
const XFERCOMPL: u32 = 1; const EPDISBLD: u32 = 1 << 1; const AHBERR: u32 = 1 << 2; const TIMEOUT: u32 = 1 << 3; const SETUP: u32 = 1 << 3;
const INEPNAKEFF: u32 = 1 << 6; const STUPPKTRCVD: u32 = 1 << 15;
// DxEPTSIZ: the packet count and, for endpoint 0 OUT, the setup packets it may take back to back.
const PKTCNT_SHIFT: u32 = 19; const SUPCNT_3: u32 = 3 << 29; const XFERSIZE: u32 = 0x7_FFFF;

// The DMA region: setup packets (three back to back), endpoint 0's OUT data and IN data, the bulk OUT packet, bulk IN data.
const SETUPS: usize = 0x000; const EP0_OUT: usize = 0x040; const EP0_IN: usize = 0x100; const BULK_OUT: usize = 0x400;
const BULK_IN: usize = 0x1000;
/// The most one bulk IN transfer carries.
pub const IN_MAX: usize = 4096;
pub const DMA_BYTES: usize = BULK_IN + IN_MAX;
// Endpoint 0's packet, and the most one of its IN transfers carries (its size field has 7 bits).
const EP0_MPS: usize = 64; const EP0_IN_MAX: usize = 127;
// FIFO sizes in words, as the phone's tree gives them (jr510-frost.dts): receive, endpoint 0's transmit, each IN endpoint's.
const RX_FIFO: u32 = 801; const EP0_TX_FIFO: u32 = 48; const TX_FIFO: u32 = 386;
// The interrupt endpoint's packet; bulk packets are 512 at high speed, 64 at full speed.
const NOTIFY_MPS: u32 = 16;
// The bytes of bulk OUT data taken in one call of `serve` at most, and how long the host is given for its next packet.
const OUT_BURST: usize = 4096; const OUT_GAP_US: u64 = 50;
/// How long a bulk IN transfer may wait for the host to read it.
pub const WRITE_MS: u64 = 1000;

/// The function's USB IDs: the phone's stock fastboot's, so the PC shares it with WSL as it does that (100005-MOB-0031).
pub const VENDOR: u16 = 0x31EF; pub const PRODUCT: u16 = 0x4EE0;
const MANUFACTURER: &str = "MIND Core"; const PRODUCT_NAME: &str = "MIND Core link";
pub const SERIAL_MAX: usize = 32;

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
fn barrier() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}

/// What init's arguments say: `jlq,dwc2-usb` or `snps,dwc2` names a DWC2 in SLOT_DEV0, lent for the device role.
pub fn named(args: &str) -> bool { args.split_ascii_whitespace().any(|w| w == "jlq,dwc2-usb" || w == "snps,dwc2") }
/// The serial number init passes (`serial=…`, from U-Boot's mark): letters and digits, SERIAL_MAX at most.
pub fn serial(args: &str) -> Option<&str> {
    args.split_ascii_whitespace().find_map(|w| w.strip_prefix("serial="))
        .filter(|s| !s.is_empty() && s.len() <= SERIAL_MAX && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// The endpoints the function uses: bulk IN, the interrupt IN for notifications, bulk OUT.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ends { pub bulk_in: usize, pub notify: usize, pub bulk_out: usize }

/// The endpoints from GHWCFG1 (each endpoint's directions), GHWCFG2 (their count) and GHWCFG4 (how many may be IN): the
/// first two IN-capable ones within the IN count, and the first OUT-capable one above it, else the first at all.
pub fn endpoints(hw1: u32, hw2: u32, hw4: u32) -> Option<Ends> {
    let count = (((hw2 >> 10) & 0xF) as usize).min(MAX_ENDPOINTS - 1);
    let in_count = ((hw4 >> 26) & 0xF) as usize;
    // GHWCFG1: two bits each, 0 both directions, 1 IN only, 2 OUT only.
    let dir = |n: usize| (hw1 >> (2 * n)) & 3;
    let mut ins = (1..=count.min(in_count)).filter(|&n| matches!(dir(n), 0 | 1));
    let (bulk_in, notify) = (ins.next()?, ins.next()?);
    let out = |n: &usize| matches!(dir(*n), 0 | 2);
    let bulk_out = (in_count + 1..=count).find(out).or_else(|| (1..=count).find(out))?;
    Some(Ends { bulk_in, notify, bulk_out })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Speed { High, Full }

/// Why a write did not go: no host has configured the function (or it reset it meanwhile), or the host did not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault { NoHost, Timeout }

// What endpoint 0 waits for: a setup packet, or the OUT data of the request it names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ep0 { Setup, OutData(u8, usize) }

// Requests: the standard ones, then CDC's (PSTN 6.3).
const GET_STATUS: u8 = 0; const CLEAR_FEATURE: u8 = 1; const SET_FEATURE: u8 = 3; const SET_ADDRESS: u8 = 5; const GET_DESCRIPTOR: u8 = 6;
const GET_CONFIGURATION: u8 = 8; const SET_CONFIGURATION: u8 = 9; const GET_INTERFACE: u8 = 10; const SET_INTERFACE: u8 = 11;
const SET_LINE_CODING: u8 = 0x20; const GET_LINE_CODING: u8 = 0x21; const SET_CONTROL_LINE_STATE: u8 = 0x22; const SEND_BREAK: u8 = 0x23;

pub struct Gadget {
    mmio: Mmio, dma: Dma, pub ends: Ends, serial: [u8; SERIAL_MAX], serial_len: usize,
    pub speed: Option<Speed>, pub configured: bool, pub dtr: bool, pub suspended: bool, pub resets: u32,
    /// The host's line coding (rate, stop bits, parity, data bits), kept and answered back; it changes nothing here.
    pub line: [u8; 7],
    ep0: Ep0, ep0_zlp: bool, out_armed: bool, halted: [bool; 2],
}

impl Gadget {
    /// The core in `mmio`, its buffers in `dma`: checked before any write, device mode forced, reset, set up and connected.
    /// `serial` is the phone's serial number for the host. Err names why nothing (or nothing more) was written.
    pub fn init(mmio: Mmio, mut dma: Dma, serial: &str) -> Result<Self, &'static str> {
        if mmio.len() < WINDOW_LEAST { return Err("THE WINDOW IS TOO SMALL FOR THE CORE'S REGISTERS: NOTHING WRITTEN"); }
        if dma.len() < DMA_BYTES { return Err("DMA REGION TOO SMALL: NOTHING WRITTEN"); }
        // The core's DMA addresses are 32 bits.
        if dma.physical(DMA_BYTES - 1) >> 32 != 0 { return Err("DMA REGION ABOVE 4 GIB: NOTHING WRITTEN"); }
        let id = mmio.read32(GSNPSID);
        if !matches!(id & 0xFFFF_F000, 0x4F54_2000 | 0x4F54_3000 | 0x4F54_4000) { return Err("NO DWC2 ID IN GSNPSID (ITS CLOCK, RESET OR POWER MAY BE OFF): NOTHING WRITTEN"); }
        let (hw1, hw2, hw3, hw4) = (mmio.read32(GHWCFG1), mmio.read32(GHWCFG2), mmio.read32(GHWCFG3), mmio.read32(GHWCFG4));
        if (hw2 >> 3) & 3 != 2 { return Err("NO INTERNAL DMA (GHWCFG2'S ARCHITECTURE): NOTHING WRITTEN"); }
        if matches!(hw2 & 7, 5 | 6) { return Err("A HOST-ONLY CORE (GHWCFG2'S MODE): NOTHING WRITTEN"); }
        if hw4 & 1 << 25 == 0 { return Err("NO DEDICATED TRANSMIT FIFOS (GHWCFG4): NOTHING WRITTEN"); }
        let ends = endpoints(hw1, hw2, hw4).ok_or("NOT TWO IN ENDPOINTS AND AN OUT ONE (GHWCFG1, 2, 4): NOTHING WRITTEN")?;
        let in_count = ((hw4 >> 26) & 0xF) as usize;
        let mut kept = [b'0'; SERIAL_MAX];
        let serial_len = serial.len().min(SERIAL_MAX).max(1);
        kept[..serial.len().min(SERIAL_MAX)].copy_from_slice(&serial.as_bytes()[..serial.len().min(SERIAL_MAX)]);
        dma.zero(0, DMA_BYTES);
        let mut g = Self { mmio, dma, ends, serial: kept, serial_len, speed: None, configured: false, dtr: false, suspended: false, resets: 0,
                           line: [0x00, 0x08, 0x07, 0x00, 0, 0, 8], ep0: Ep0::Setup, ep0_zlp: false, out_armed: false, halted: [false; 2] };
        g.set(GAHBCFG, 0); g.set(GINTMSK, 0); g.set(PCGCCTL, 0);
        // Off the bus first: the pull-up stays off until endpoint 0 can answer.
        g.set(DCTL, g.reg(DCTL) | SFTDISCON);
        // Device mode forced first: it lasts through the soft reset, after which the core comes back to it.
        g.set(GUSBCFG, USBCFG);
        if !wait_us(110_000, || g.reg(GINTSTS) & CURMOD_HOST == 0) { return Err("NOT IN DEVICE MODE 110 MS AFTER FORCEDEVMODE"); }
        g.soft_reset(id)?;
        if !wait_us(110_000, || g.reg(GINTSTS) & CURMOD_HOST == 0) { return Err("NOT IN DEVICE MODE AGAIN AFTER THE SOFT RESET"); }
        g.set(DCTL, g.reg(DCTL) | SFTDISCON);
        g.set(DCFG, EPMISCNT_1);
        // The FIFOs as the tree sizes them, where the core lets them be sized and they fit in its depth.
        let depth = hw3 >> 16;
        if hw2 & 1 << 19 != 0 && RX_FIFO + EP0_TX_FIFO + TX_FIFO * in_count as u32 <= depth {
            g.set(GRXFSIZ, RX_FIFO);
            g.set(GNPTXFSIZ, EP0_TX_FIFO << 16 | RX_FIFO);
            for n in 1..=in_count { g.set(dieptxf(n), TX_FIFO << 16 | (RX_FIFO + EP0_TX_FIFO + TX_FIFO * (n as u32 - 1))); }
        }
        g.flush_tx(TXF_ALL)?;
        g.set(GRSTCTL, RXFFLSH);
        if !wait_us(10_000, || g.reg(GRSTCTL) & RXFFLSH == 0) { return Err("THE RECEIVE FIFO WAS NOT FLUSHED"); }
        // Every endpoint NAKing, disabled if the firmware left it on, its interrupts cleared.
        let count = (((hw2 >> 10) & 0xF) as usize).min(MAX_ENDPOINTS - 1);
        for n in 0..=count {
            for ctl in [diepctl(n), doepctl(n)] {
                let c = g.reg(ctl);
                g.set(ctl, SNAK | if c & EPENA != 0 { EPDIS } else { 0 });
            }
            g.set(diepint(n), 0xFFFF); g.set(doepint(n), 0xFFFF);
        }
        // The masks a driver taking interrupts would set; polled, they only name what is looked at.
        g.set(DIEPMSK, XFERCOMPL | TIMEOUT | AHBERR); g.set(DOEPMSK, XFERCOMPL | SETUP | AHBERR);
        g.set(DAINTMSK, 1 | 1 << 16 | 1 << ends.bulk_in | 1 << ends.notify | 1 << (16 + ends.bulk_out));
        g.set(GINTMSK, USBRST | ENUMDONE | USBSUSP | IEPINT | OEPINT);
        g.set(GAHBCFG, DMA_EN | INCR4);
        g.arm_setup();
        g.set(GINTSTS, USBRST | ENUMDONE | USBSUSP | ERLYSUSP);
        // On the bus: the host sees a device and resets it.
        g.set(DCTL, g.reg(DCTL) & !SFTDISCON);
        Ok(g)
    }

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

    // A transmit FIFO flushed (TXF_ALL: all of them).
    fn flush_tx(&self, fifo: u32) -> Result<(), &'static str> {
        self.set(GRSTCTL, TXFFLSH | fifo << 6);
        if wait_us(10_000, || self.reg(GRSTCTL) & TXFFLSH == 0) { Ok(()) } else { Err("A TRANSMIT FIFO WAS NOT FLUSHED") }
    }

    fn reg(&self, r: usize) -> u32 { self.mmio.read32(r) }
    fn set(&self, r: usize, value: u32) { self.mmio.write32(r, value) }

    /// The registers a run's log names: GSNPSID, GHWCFG1-4, GUSBCFG, GINTSTS, DCFG, DCTL, DSTS.
    pub fn registers(mmio: &Mmio) -> [u32; 10] {
        [GSNPSID, GHWCFG1, GHWCFG2, GHWCFG3, GHWCFG4, GUSBCFG, GINTSTS, DCFG, DCTL, DSTS].map(|r| mmio.read32(r))
    }

    /// The bulk endpoints' packet size at the speed the host enumerated.
    pub fn bulk_mps(&self) -> usize { if self.speed == Some(Speed::Full) { 64 } else { 512 } }

    /// Serves the core: bus resets, enumeration, endpoint 0's requests, and the bulk OUT endpoint's data, given to `sink`
    /// while `room` bytes are free for it (the host is NAKed otherwise, so nothing is lost). Answers the bytes given.
    pub fn serve(&mut self, room: usize, sink: &mut dyn FnMut(&[u8])) -> usize {
        let ints = self.reg(GINTSTS);
        if ints & USBRST != 0 { self.set(GINTSTS, USBRST); self.bus_reset(); }
        if ints & ENUMDONE != 0 { self.set(GINTSTS, ENUMDONE); self.enumerated(); }
        if ints & USBSUSP != 0 {
            self.set(GINTSTS, USBSUSP | ERLYSUSP);
            if !self.suspended && self.speed.is_some() { mind::println!("[SERIAL] GADGET: THE BUS IS SUSPENDED (THE CABLE OUT, OR THE PC ASLEEP)"); }
            self.suspended = true;
        }
        self.ep0();
        self.bulk_out(room, sink)
    }

    // A bus reset: the function unconfigured, address 0, endpoint 0 waiting for a setup packet.
    fn bus_reset(&mut self) {
        self.resets = self.resets.wrapping_add(1);
        if self.configured { mind::println!("[SERIAL] GADGET: RESET BY THE HOST WHILE CONFIGURED"); }
        self.deconfigure();
        self.stop_in(0);
        self.set(DCFG, self.reg(DCFG) & !DEVADDR);
        (self.speed, self.dtr, self.suspended, self.ep0, self.ep0_zlp) = (None, false, false, Ep0::Setup, false);
        let _ = self.flush_tx(TXF_ALL);
        self.set(diepint(0), 0xFFFF); self.set(doepint(0), 0xFFFF);
        self.arm_setup();
    }

    // Enumeration ended: the speed the host chose; endpoint 0's packet is 64 bytes at either speed.
    fn enumerated(&mut self) {
        let speed = if (self.reg(DSTS) >> 1) & 3 == 0 { Speed::High } else { Speed::Full };
        if self.speed != Some(speed) && self.resets <= 3 {
            mind::println!("[SERIAL] GADGET: ENUMERATED AT {} SPEED", if speed == Speed::High { "HIGH" } else { "FULL" });
        }
        self.speed = Some(speed);
        self.set(diepctl(0), self.reg(diepctl(0)) & !3);
    }

    // Endpoint 0: a setup packet, the OUT data of a request, a status stage's end, or an IN transfer's end.
    fn ep0(&mut self) {
        let done_in = self.reg(diepint(0));
        if done_in != 0 {
            self.set(diepint(0), done_in);
            // A reply shorter than asked and of whole packets ends with an empty one.
            if done_in & XFERCOMPL != 0 && self.ep0_zlp { self.ep0_zlp = false; self.ep0_in(0); }
        }
        let out = self.reg(doepint(0));
        if out == 0 { return; }
        self.set(doepint(0), out);
        if out & SETUP != 0 {
            let setup = self.setup_packet();
            self.request(setup);
        } else if out & STUPPKTRCVD != 0 {
            // The packet came; its phase ends with the next token, and SETUP says so.
        } else if out & XFERCOMPL != 0 {
            if let Ep0::OutData(request, length) = self.ep0 {
                let left = (self.reg(doeptsiz(0)) & 0x7F) as usize;
                let n = length.saturating_sub(left);
                barrier();
                if request == SET_LINE_CODING && n >= 7 { self.line.copy_from_slice(self.dma.bytes(EP0_OUT, 7)); }
                self.ep0 = Ep0::Setup;
                self.ep0_in(0);
            }
            self.arm_setup();
        }
    }

    // The last setup packet the core wrote: eight bytes before where its DMA address stands, in the setup area or, when
    // the host gave up a request's OUT data for a new request, in the data's.
    fn setup_packet(&mut self) -> [u8; 8] {
        barrier();
        let end = (self.reg(doepdma(0)) as u64).wrapping_sub(self.dma.physical(0)) as usize;
        let within = |area: usize, bytes: usize| end >= area + 8 && end <= area + bytes;
        let at = if within(SETUPS, 24) || within(EP0_OUT, EP0_MPS) { end - 8 } else { SETUPS };
        let mut packet = [0u8; 8];
        packet.copy_from_slice(self.dma.bytes(at, 8));
        packet
    }

    fn request(&mut self, s: [u8; 8]) {
        let (kind, request) = (s[0], s[1]);
        let (value, index, length) = (u16::from_le_bytes([s[2], s[3]]), u16::from_le_bytes([s[4], s[5]]), u16::from_le_bytes([s[6], s[7]]) as usize);
        self.ep0 = Ep0::Setup;
        self.ep0_zlp = false;
        let mut data = [0u8; EP0_IN_MAX + 1];
        match (kind, request) {
            (0x80, GET_STATUS) => self.reply(&[1, 0], length), // self-powered
            (0x81, GET_STATUS) if index < 2 => self.reply(&[0, 0], length),
            (0x82, GET_STATUS) => match self.halt_slot(index as u8) { Some(k) => self.reply(&[self.halted[k] as u8, 0], length), None => self.stall() },
            (0x00, SET_ADDRESS) if value < 128 => {
                self.set(DCFG, (self.reg(DCFG) & !DEVADDR) | (value as u32) << DEVADDR_SHIFT);
                self.status();
            }
            (0x80, GET_DESCRIPTOR) => match self.descriptor(value, &mut data) { Some(n) => self.reply(&data[..n], length), None => self.stall() },
            (0x80, GET_CONFIGURATION) => self.reply(&[self.configured as u8], length),
            (0x00, SET_CONFIGURATION) if value <= 1 => {
                if value == 1 { self.configure(); } else { self.deconfigure(); }
                self.status();
            }
            (0x81, GET_INTERFACE) if index < 2 && self.configured => self.reply(&[0], length),
            (0x01, SET_INTERFACE) if index < 2 && value == 0 && self.configured => self.status(),
            (0x02, CLEAR_FEATURE | SET_FEATURE) if value == 0 => match self.halt_slot(index as u8) {
                Some(k) => { self.halt(k, request == SET_FEATURE); self.status(); }
                None => self.stall(),
            },
            (0x21, SET_LINE_CODING) if length == 7 => {
                self.ep0 = Ep0::OutData(SET_LINE_CODING, length);
                self.arm_out0(length);
            }
            (0xA1, GET_LINE_CODING) => { let line = self.line; self.reply(&line, length) }
            (0x21, SET_CONTROL_LINE_STATE) => {
                let dtr = value & 1 != 0;
                if dtr != self.dtr { mind::println!("[SERIAL] GADGET: THE HOST {} THE PORT (DTR {})", if dtr { "OPENED" } else { "CLOSED" }, if dtr { "ON" } else { "OFF" }); }
                self.dtr = dtr;
                self.status();
            }
            (0x21, SEND_BREAK) => self.status(),
            _ => self.stall(),
        }
    }

    // An IN data stage of at most `asked` bytes, then the host's status stage on endpoint 0 OUT.
    fn reply(&mut self, data: &[u8], asked: usize) {
        let n = data.len().min(asked).min(EP0_IN_MAX);
        self.dma.bytes(EP0_IN, n).copy_from_slice(&data[..n]);
        self.ep0_zlp = n < asked && n > 0 && n % EP0_MPS == 0;
        self.ep0_in(n);
        self.arm_setup();
    }

    // A request without data: the empty IN packet of its status stage.
    fn status(&mut self) { self.ep0_in(0); self.arm_setup(); }

    // A request refused: both directions of endpoint 0 stall until the next setup packet, which the core still takes.
    fn stall(&mut self) {
        self.set(diepctl(0), self.reg(diepctl(0)) | STALL);
        self.set(doepctl(0), self.reg(doepctl(0)) | STALL);
        self.arm_setup();
    }

    // `n` bytes from EP0_IN on endpoint 0 IN (an empty packet when 0); one still running is stopped first.
    fn ep0_in(&mut self, n: usize) {
        if self.reg(diepctl(0)) & EPENA != 0 { self.stop_in(0); }
        let packets = n.div_ceil(EP0_MPS).max(1) as u32;
        self.set(dieptsiz(0), packets << PKTCNT_SHIFT | n as u32);
        self.set(diepdma(0), self.dma.physical(EP0_IN) as u32);
        barrier();
        self.set(diepctl(0), (self.reg(diepctl(0)) & !(STALL | 0xF << TXFNUM_SHIFT)) | EPENA | CNAK);
    }

    // Endpoint 0 OUT ready for up to three setup packets, or the empty packet of a status stage; left as it is while it
    // still is (the core ends it at each setup phase and each transfer).
    fn arm_setup(&mut self) {
        if self.reg(doepctl(0)) & EPENA != 0 { return; }
        self.set(doeptsiz(0), SUPCNT_3 | 1 << PKTCNT_SHIFT | 8);
        self.set(doepdma(0), self.dma.physical(SETUPS) as u32);
        barrier();
        self.set(doepctl(0), self.reg(doepctl(0)) | EPENA | CNAK);
    }

    // Endpoint 0 OUT ready for a request's data, one packet, or a new setup packet should the host give the request up.
    fn arm_out0(&mut self, length: usize) {
        self.set(doeptsiz(0), SUPCNT_3 | 1 << PKTCNT_SHIFT | length.min(EP0_MPS) as u32);
        self.set(doepdma(0), self.dma.physical(EP0_OUT) as u32);
        barrier();
        self.set(doepctl(0), self.reg(doepctl(0)) | EPENA | CNAK);
    }

    // The halt states this function keeps: bulk IN and bulk OUT, by endpoint address.
    fn halt_slot(&self, address: u8) -> Option<usize> {
        if address == 0x80 | self.ends.bulk_in as u8 { Some(0) } else if address == self.ends.bulk_out as u8 { Some(1) } else { None }
    }

    // A bulk endpoint halted or released; released, its toggle starts again at DATA0.
    fn halt(&mut self, k: usize, on: bool) {
        self.halted[k] = on;
        let ctl = if k == 0 { diepctl(self.ends.bulk_in) } else { doepctl(self.ends.bulk_out) };
        let c = self.reg(ctl) & !(EPENA | EPDIS);
        self.set(ctl, if on { c | STALL } else { (c & !STALL) | SETD0PID });
    }

    // SET_CONFIGURATION 1: the three endpoints active, each NAKing until a transfer is armed.
    fn configure(&mut self) {
        if self.configured { self.deconfigure(); }
        let mps = self.bulk_mps() as u32;
        let (i, n, o) = (self.ends.bulk_in, self.ends.notify, self.ends.bulk_out);
        self.set(diepctl(i), mps | BULK << TYPE_SHIFT | USBACTEP | SETD0PID | SNAK | (i as u32) << TXFNUM_SHIFT);
        self.set(diepctl(n), NOTIFY_MPS | INTERRUPT << TYPE_SHIFT | USBACTEP | SETD0PID | SNAK | (n as u32) << TXFNUM_SHIFT);
        self.set(doepctl(o), mps | BULK << TYPE_SHIFT | USBACTEP | SETD0PID | SNAK);
        for e in [i, n] { self.set(diepint(e), 0xFFFF); }
        self.set(doepint(o), 0xFFFF);
        (self.configured, self.out_armed, self.halted) = (true, false, [false; 2]);
        mind::println!("[SERIAL] GADGET: CONFIGURED BY THE HOST: BULK IN {}, BULK OUT {}, NOTIFICATIONS {}, PACKETS OF {}", i, o, n, mps);
    }

    // SET_CONFIGURATION 0 or a bus reset: the endpoints stopped and inactive.
    fn deconfigure(&mut self) {
        if !self.configured { return; }
        let (i, n, o) = (self.ends.bulk_in, self.ends.notify, self.ends.bulk_out);
        self.stop_in(i); self.stop_in(n); self.stop_out(o);
        for ctl in [diepctl(i), diepctl(n), doepctl(o)] { self.set(ctl, (self.reg(ctl) & !(USBACTEP | EPENA | EPDIS | STALL)) | SNAK); }
        (self.configured, self.out_armed, self.dtr) = (false, false, false);
    }

    // An IN endpoint's transfer stopped: NAK in effect, then disabled; its FIFO flushed.
    fn stop_in(&mut self, e: usize) {
        if self.reg(diepctl(e)) & EPENA != 0 {
            self.set(diepctl(e), (self.reg(diepctl(e)) & !(EPENA | EPDIS)) | SNAK);
            wait_us(2_000, || self.reg(diepint(e)) & INEPNAKEFF != 0);
            self.set(diepctl(e), (self.reg(diepctl(e)) & !EPENA) | SNAK | EPDIS);
            wait_us(2_000, || self.reg(diepint(e)) & EPDISBLD != 0);
            self.set(diepint(e), INEPNAKEFF | EPDISBLD);
        }
        let _ = self.flush_tx(e as u32);
    }

    // An OUT endpoint's transfer stopped under the global OUT NAK.
    fn stop_out(&mut self, e: usize) {
        if self.reg(doepctl(e)) & EPENA == 0 { return; }
        self.set(DCTL, self.reg(DCTL) | SGOUTNAK);
        wait_us(2_000, || self.reg(GINTSTS) & GOUTNAKEFF != 0);
        self.set(doepctl(e), (self.reg(doepctl(e)) & !EPENA) | SNAK | EPDIS);
        wait_us(2_000, || self.reg(doepint(e)) & EPDISBLD != 0);
        self.set(doepint(e), EPDISBLD);
        self.set(DCTL, self.reg(DCTL) | CGOUTNAK);
    }

    // Bulk OUT: one packet a transfer, so each packet the host sends ends one whatever its length (Linux's cdc_acm sends
    // no empty packet after a whole one); armed again at once while the host has more and there is room.
    fn bulk_out(&mut self, room: usize, sink: &mut dyn FnMut(&[u8])) -> usize {
        if !self.configured || self.halted[1] { return 0; }
        let (o, mps) = (self.ends.bulk_out, self.bulk_mps());
        let mut taken = 0;
        loop {
            if !self.out_armed {
                if room.saturating_sub(taken) < mps || taken >= OUT_BURST { break; }
                self.set(doeptsiz(o), 1 << PKTCNT_SHIFT | mps as u32);
                self.set(doepdma(o), self.dma.physical(BULK_OUT) as u32);
                barrier();
                self.set(doepctl(o), self.reg(doepctl(o)) | EPENA | CNAK);
                self.out_armed = true;
                if taken > 0 { wait_us(OUT_GAP_US, || self.reg(doepint(o)) & XFERCOMPL != 0); }
            }
            let ints = self.reg(doepint(o));
            if ints & XFERCOMPL == 0 { break; }
            self.set(doepint(o), ints);
            self.out_armed = false;
            let n = mps.saturating_sub((self.reg(doeptsiz(o)) & XFERSIZE) as usize);
            barrier();
            sink(self.dma.bytes(BULK_OUT, n));
            taken += n;
        }
        taken
    }

    /// `data` sent on bulk IN, IN_MAX bytes a transfer, an empty packet after a last one of whole packets; endpoint 0 and
    /// bulk OUT are served meanwhile as `serve` does. Err when no host has the function configured, or when a transfer
    /// was not read within WRITE_MS (stopped then: the host does not read while its port is closed).
    pub fn write(&mut self, data: &[u8], room: usize, sink: &mut dyn FnMut(&[u8])) -> Result<(), Fault> {
        let mut taken = 0;
        let mps = self.bulk_mps();
        let empty_after = !data.is_empty() && data.len() % mps == 0;
        let chunks = data.chunks(IN_MAX).map(Some).chain(empty_after.then_some(None));
        for chunk in chunks {
            if !self.configured || self.halted[0] { return Err(Fault::NoHost); }
            let i = self.ends.bulk_in;
            let n = chunk.map_or(0, |c| c.len());
            if let Some(c) = chunk { self.dma.bytes(BULK_IN, n).copy_from_slice(c); }
            self.set(diepint(i), 0xFFFF);
            self.set(dieptsiz(i), (n.div_ceil(mps).max(1) as u32) << PKTCNT_SHIFT | n as u32);
            self.set(diepdma(i), self.dma.physical(BULK_IN) as u32);
            barrier();
            self.set(diepctl(i), (self.reg(diepctl(i)) & !EPDIS) | EPENA | CNAK);
            let start = now_us();
            loop {
                if self.reg(diepint(i)) & XFERCOMPL != 0 { self.set(diepint(i), XFERCOMPL); break; }
                taken += self.serve(room.saturating_sub(taken), sink);
                if !self.configured { return Err(Fault::NoHost); }
                let spent = now_us().saturating_sub(start);
                if spent >= WRITE_MS * 1_000 { self.stop_in(i); return Err(Fault::Timeout); }
                if spent >= 2_000 { mind::time::sleep(1); }
            }
        }
        Ok(())
    }

    // A descriptor by GET_DESCRIPTOR's value (type and index) into `out`; None for one this function has not.
    fn descriptor(&self, value: u16, out: &mut [u8; EP0_IN_MAX + 1]) -> Option<usize> {
        let (kind, index) = ((value >> 8) as u8, value as u8);
        let put = |out: &mut [u8; EP0_IN_MAX + 1], bytes: &[u8]| { out[..bytes.len()].copy_from_slice(bytes); Some(bytes.len()) };
        match (kind, index) {
            (1, 0) => {
                let (v, p) = (VENDOR.to_le_bytes(), PRODUCT.to_le_bytes());
                put(out, &[18, 1, 0x00, 0x02, 0x02, 0x00, 0x00, EP0_MPS as u8, v[0], v[1], p[0], p[1], 0x00, 0x01, 1, 2, 3, 1])
            }
            (2, 0) => put(out, &self.configuration()),
            // The device qualifier: what the function would be at the other speed (the same, at its packet sizes).
            (6, 0) => put(out, &[10, 6, 0x00, 0x02, 0x02, 0x00, 0x00, EP0_MPS as u8, 1, 0]),
            (3, 0) => put(out, &[4, 3, 0x09, 0x04]),
            (3, 1..=3) => {
                let text = match index { 1 => MANUFACTURER.as_bytes(), 2 => PRODUCT_NAME.as_bytes(), _ => &self.serial[..self.serial_len] };
                out[0] = (2 + 2 * text.len()) as u8;
                out[1] = 3;
                for (k, &c) in text.iter().enumerate() { out[2 + 2 * k] = c; out[3 + 2 * k] = 0; }
                Some(out[0] as usize)
            }
            _ => None,
        }
    }

    // The configuration: the communications interface (ACM, no protocol) with its functional descriptors and the
    // notification endpoint, then the data interface with its two bulk endpoints (CDC 1.2 5.3, PSTN 5.3).
    fn configuration(&self) -> [u8; 67] {
        let mps = (self.bulk_mps() as u16).to_le_bytes();
        // The notification endpoint's interval: 2^(9-1) microframes at high speed, 32 frames at full speed: 32 ms.
        let interval = if self.speed == Some(Speed::Full) { 32 } else { 9 };
        let (i, n, o) = (self.ends.bulk_in as u8, self.ends.notify as u8, self.ends.bulk_out as u8);
        [9, 2, 67, 0, 2, 1, 0, 0xC0, 1,
         9, 4, 0, 0, 1, 0x02, 0x02, 0x00, 0,
         5, 0x24, 0x00, 0x20, 0x01,
         5, 0x24, 0x01, 0x00, 1,
         4, 0x24, 0x02, 0x02,
         5, 0x24, 0x06, 0, 1,
         7, 5, 0x80 | n, 3, NOTIFY_MPS as u8, 0, interval,
         9, 4, 1, 0, 2, 0x0A, 0x00, 0x00, 0,
         7, 5, o, 2, mps[0], mps[1], 0,
         7, 5, 0x80 | i, 2, mps[0], mps[1], 0]
    }
}

/// Forced host mode is not this file's: a core found forced to it is put back to device mode by `init`.
const _: () = assert!(USBCFG & FORCE_HOST == 0 && EP0_IN + EP0_IN_MAX + 1 <= BULK_OUT && BULK_OUT + 512 <= BULK_IN && DMA_BYTES <= mind::usb::DWC2_DMA_BYTES);
