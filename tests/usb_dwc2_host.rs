//! usb_host's DWC2 driver (usb_host/src/dwc2.rs; 100005-DRV-0151) against a model of the Synopsys HS OTG core in host
//! mode, buffer DMA, written from its registers as Linux's and U-Boot's dwc2 drivers name them: the global registers
//! (identity, configuration, the soft reset and the forced host mode, the FIFOs), the root port's HPRT0 with its
//! write-one-to-clear bits, and host channels that run one transaction a (micro)frame in the region's memory, a periodic
//! one in the frame of its parity, NAKs retried by the core on non-periodic channels and halting periodic ones, split
//! starts and completions through a high-speed hub's transaction translator. Behind it model devices with their
//! descriptors, data toggles, NAKs and stalls. The model notes every rule the driver breaks (a channel enabled while it
//! runs, an IN transfer not in whole packets, a DMA address outside the region, a port's enable written back, a reset
//! shorter than 10 ms, a split naming the wrong hub or port, a periodic start-split late in its frame or a completion past
//! its window, a low-speed flag that is not the device's, a toggle out of step) and the tests require none. The model is
//! ours, not the core: the POCO C40 is the other evidence (MC-12.1).
#![allow(dead_code)]
extern crate self as mind;
extern crate alloc;

#[path = "../usb_host/src/classes.rs"] mod classes;
#[path = "../usb_host/src/dwc2.rs"] mod dwc2;
#[path = "../usb_host/src/revive.rs"] mod revive;
#[path = "../libmind/src/usb.rs"] pub mod usb;
use classes::{speed_name, Iface, CLASS_HUB, MAX_INTERFACES};

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};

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
        pub fn reset(_: Endpoint, _: u32) -> Result<()> { unreachable!() }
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

// Time is the model's: each register access takes a microsecond, a sleep its milliseconds; the core runs its
// (micro)frames as time passes.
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
        pub fn read32(&self, offset: usize) -> u32 { assert!(offset + 4 <= self.len); unsafe { (self.at.add(offset) as *const u32).read_volatile() } }
        pub fn write32(&mut self, offset: usize, value: u32) { assert!(offset + 4 <= self.len); unsafe { (self.at.add(offset) as *mut u32).write_volatile(value) } }
    }
}

thread_local! {
    static MODEL: RefCell<Option<Model>> = const { RefCell::new(None) };
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}
fn with<R>(f: impl FnOnce(&mut Model) -> R) -> R { MODEL.with(|m| f(m.borrow_mut().as_mut().expect("no model"))) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speed { Full, Low, High }

enum In { Data(Vec<u8>, bool), Nak, Stall }
enum Out { Ack, Nak, Stall }

// A request on endpoint 0: its setup packet, what an IN request answers (None: a stall), what an OUT one brought.
struct Control { setup: [u8; 8], answer: Option<Vec<u8>>, sent: usize, received: Vec<u8> }

/// A device: descriptors, address and configuration, each endpoint's data toggle (true: DATA1), what its interrupt
/// endpoint reports, what its bulk IN endpoint has and its bulk OUT one got, and the endpoints it stalls.
struct Device {
    speed: Speed, descriptor: Vec<u8>, config: Vec<u8>, packets: HashMap<u8, usize>,
    address: u8, configured: u8, control: Option<Control>, toggles: HashMap<u8, bool>,
    reports: VecDeque<Vec<u8>>, bulk_in: VecDeque<u8>, bulk_out: Vec<u8>, stalled: HashSet<u8>,
    requests: Vec<[u8; 8]>, resets: u32, wrong: Vec<String>,
    hub: Vec<HubPort>, // a hub's downstream ports; none for any other device
    deaf: bool, // NAKs every IN of a request
}

/// A hub's downstream port (USB 2.0, 11.24.2.7): its device, power, enable, and the connection and reset changes.
#[derive(Default)]
struct HubPort { device: Option<Device>, powered: bool, enabled: bool, connect_change: bool, reset_change: bool }

impl HubPort {
    // GET_STATUS's wPortStatus (connection, enable, power, low or high speed) and wPortChange.
    fn status(&self) -> [u8; 4] {
        let connected = self.device.is_some() && self.powered;
        let speed = match self.device.as_ref().map(|d| d.speed) { Some(Speed::Low) if connected => 1 << 9, Some(Speed::High) if connected => 1 << 10, _ => 0 };
        let status = connected as u16 | (self.enabled as u16) << 1 | (self.powered as u16) << 8 | speed;
        let change = self.connect_change as u16 | (self.reset_change as u16) << 4;
        let (s, c) = (status.to_le_bytes(), change.to_le_bytes());
        [s[0], s[1], c[0], c[1]]
    }
}

impl Device {
    fn new(speed: Speed, vendor: u16, product: u16, interface: [u8; 3], endpoints: &[(u8, u8, u16, u8)]) -> Self {
        let ep0 = if speed == Speed::High { 64 } else { 8 };
        let descriptor = vec![18, 1, 0x00, 0x02, 0, 0, 0, ep0, vendor as u8, (vendor >> 8) as u8, product as u8, (product >> 8) as u8, 0, 1, 0, 0, 0, 1];
        let mut config = vec![9, 2, 0, 0, 1, 1, 0, 0x80, 50, 9, 4, 0, 0, endpoints.len() as u8, interface[0], interface[1], interface[2], 0];
        let mut packets = HashMap::from([(0u8, ep0 as usize), (0x80u8, ep0 as usize)]);
        for &(address, attributes, packet, interval) in endpoints {
            config.extend_from_slice(&[7, 5, address, attributes, packet as u8, (packet >> 8) as u8, interval]);
            packets.insert(address, packet as usize);
        }
        let total = config.len() as u16;
        config[2..4].copy_from_slice(&total.to_le_bytes());
        Self { speed, descriptor, config, packets, address: 0, configured: 0, control: None, toggles: HashMap::new(), reports: VecDeque::new(),
            bulk_in: VecDeque::new(), bulk_out: Vec::new(), stalled: HashSet::new(), requests: Vec::new(), resets: 0, wrong: Vec::new(), deaf: false, hub: Vec::new() }
    }
    // A HID boot keyboard as QEMU's usb-kbd describes itself; a mass storage stick as its usb-storage does.
    fn keyboard(speed: Speed) -> Self { Self::new(speed, 0x0627, 0x0001, [3, 1, 1], &[(0x81, 3, 8, 7)]) }
    fn stick(speed: Speed) -> Self { Self::new(speed, 0x46F4, 0x0001, [8, 6, 0x50], &[(0x81, 2, 512, 0), (0x02, 2, 512, 0)]) }
    // A high-speed hub with one transaction translator, as the A733 board's Terminus 1A40:0101 describes itself.
    fn hub(ports: usize) -> Self {
        let mut hub = Self::new(Speed::High, 0x1A40, 0x0101, [9, 0, 0], &[(0x81, 3, 1, 12)]);
        hub.descriptor[4] = 9; hub.descriptor[6] = 1;
        hub.hub = (0..ports).map(|_| HubPort::default()).collect();
        hub
    }

    fn bus_reset(&mut self) { self.address = 0; self.configured = 0; self.control = None; self.toggles.clear(); self.stalled.clear(); self.resets += 1; }
    fn toggle(&mut self, endpoint: u8) -> bool { *self.toggles.entry(endpoint).or_insert(false) }
    fn flip(&mut self, endpoint: u8) { let t = self.toggles.entry(endpoint).or_insert(false); *t = !*t; }

    fn setup(&mut self, setup: [u8; 8]) {
        self.requests.push(setup);
        let (request_type, request, value, length) = (setup[0], setup[1], u16::from_le_bytes([setup[2], setup[3]]), u16::from_le_bytes([setup[6], setup[7]]) as usize);
        // The data and status stages begin with DATA1.
        self.toggles.insert(0x00, true); self.toggles.insert(0x80, true);
        let answer = if request_type & 0x80 == 0 { None } else {
            match (request_type, request, value >> 8) {
                (0x80, 6, 1) => Some(self.descriptor[..length.min(18)].to_vec()),
                (0x80, 6, 2) => Some(self.config[..length.min(self.config.len())].to_vec()),
                (0x80, 0, _) => Some(vec![0, 0]),
                // A hub's own requests: its descriptor, a port's status.
                (0xA0, 6, 0x29) if !self.hub.is_empty() => Some(vec![9, 0x29, self.hub.len() as u8, 0x09, 0, 50, 100, 0, 0xFF][..length.min(9)].to_vec()),
                (0xA3, 0, _) => self.hub.get((u16::from_le_bytes([setup[4], setup[5]]) as usize).wrapping_sub(1)).map(|p| p.status()[..length.min(4)].to_vec()),
                _ => None,
            }
        };
        self.control = Some(Control { setup, answer, sent: 0, received: Vec::new() });
    }
    // A request's status stage is done: what it asked for takes effect.
    fn complete(&mut self) {
        let Some(c) = self.control.take() else { return };
        let (request_type, request, value, index) = (c.setup[0], c.setup[1], u16::from_le_bytes([c.setup[2], c.setup[3]]), u16::from_le_bytes([c.setup[4], c.setup[5]]));
        match (request_type, request) {
            (0x00, 5) => self.address = value as u8,
            (0x00, 9) => self.configured = value as u8,
            // CLEAR_FEATURE ENDPOINT_HALT: the endpoint runs again from DATA0.
            (0x02, 1) if value == 0 => { self.stalled.remove(&(index as u8)); self.toggles.insert(index as u8, false); }
            // A hub port's features: power and reset set (a reset enables the port), the changes cleared.
            (0x23, 3 | 1) if (1..=self.hub.len()).contains(&(index as usize)) => {
                let p = &mut self.hub[index as usize - 1];
                match (request, value) {
                    (3, 8) => { if !p.powered && p.device.is_some() { p.connect_change = true; } p.powered = true; }
                    (3, 4) => if let (Some(d), true) = (p.device.as_mut(), p.powered) { d.bus_reset(); p.enabled = true; p.reset_change = true; },
                    (1, 16) => p.connect_change = false,
                    (1, 20) => p.reset_change = false,
                    (1, 17 | 19) => {}
                    _ => self.wrong.push(format!("hub request {:02X} {:02X} {:04X} on port {}", request_type, request, value, index)),
                }
            }
            _ => {}
        }
    }
    fn input(&mut self, endpoint: u8, host_packet: usize) -> In {
        let address = endpoint | 0x80;
        let packet = self.packets.get(&address).copied().unwrap_or(0).max(if endpoint == 0 { 8 } else { 0 });
        if endpoint == 0 {
            let toggle = self.toggle(0x80);
            if self.deaf { return In::Nak; }
            let Some(input) = self.control.as_ref().map(|c| c.setup[0] & 0x80 != 0) else { return In::Stall };
            if input {
                let c = self.control.as_mut().unwrap();
                let Some(answer) = c.answer.as_ref() else { return In::Stall };
                let n = (answer.len() - c.sent).min(packet).min(host_packet.max(1));
                let data = answer[c.sent..c.sent + n].to_vec();
                c.sent += n;
                self.flip(0x80);
                return In::Data(data, toggle);
            }
            // An OUT request's status stage: a zero-length DATA1 packet.
            self.complete();
            return In::Data(Vec::new(), toggle);
        }
        if self.stalled.contains(&address) { return In::Stall; }
        let toggle = self.toggle(address);
        // A hub's status endpoint: a bit for each port with a change, or a NAK.
        let changed = self.hub.iter().enumerate().fold(0u16, |bits, (i, p)| bits | ((p.connect_change || p.reset_change) as u16) << (i + 1));
        let data = if !self.hub.is_empty() && endpoint == 1 {
            if changed == 0 { return In::Nak; }
            changed.to_le_bytes()[..packet.min(2)].to_vec()
        } else if self.config_has(address, 3) {
            let Some(report) = self.reports.pop_front() else { return In::Nak };
            report
        } else {
            if self.bulk_in.is_empty() { return In::Nak; }
            let n = self.bulk_in.len().min(packet);
            self.bulk_in.drain(..n).collect()
        };
        self.flip(address);
        In::Data(data, toggle)
    }
    fn output(&mut self, endpoint: u8, data: &[u8], toggle: bool) -> Out {
        if toggle != self.toggle(endpoint) { self.wrong.push(format!("endpoint {:02X}: an OUT packet with DATA{}, DATA{} expected", endpoint, toggle as u8, !toggle as u8)); return Out::Ack; }
        if endpoint == 0 {
            let Some(input) = self.control.as_ref().map(|c| c.setup[0] & 0x80 != 0) else { return Out::Stall };
            self.flip(0);
            if input { if !data.is_empty() { self.wrong.push("data in an IN request's status stage".into()); } self.complete(); return Out::Ack; }
            self.control.as_mut().unwrap().received.extend_from_slice(data);
            return Out::Ack;
        }
        if self.stalled.contains(&endpoint) { return Out::Stall; }
        if data.len() > self.packets.get(&endpoint).copied().unwrap_or(0) { self.wrong.push(format!("endpoint {:02X}: a packet of {} bytes", endpoint, data.len())); }
        self.bulk_out.extend_from_slice(data);
        self.flip(endpoint);
        Out::Ack
    }
    fn config_has(&self, address: u8, kind: u8) -> bool { self.config.windows(4).any(|w| w[0] == 7 && w[1] == 5 && w[2] == address && w[3] & 3 == kind) }
}

// The device at `address`, this one or one behind its enabled hub ports, with the translator that reaches it.
fn find(device: &mut Device, address: u8, tt: Option<(u8, u8)>) -> Option<(&mut Device, Option<(u8, u8)>)> {
    if device.address == address { return Some((device, tt)); }
    let (hub, high) = (device.address, device.speed == Speed::High);
    for (i, port) in device.hub.iter_mut().enumerate() {
        if !(port.enabled && port.powered) { continue; }
        let Some(child) = port.device.as_mut() else { continue };
        let tt = if high && child.speed != Speed::High { Some((hub, i as u8 + 1)) } else { tt };
        if let Some(found) = find(child, address, tt) { return Some(found); }
    }
    None
}
// What every device in a tree noted against the driver.
fn noted(device: &Device, out: &mut Vec<String>) {
    out.extend(device.wrong.iter().cloned());
    for p in &device.hub { if let Some(d) = &p.device { noted(d, out); } }
}

impl Device {
    // A low-speed boot mouse of 4-byte reports; a WCH CH340 as usb_serial claims it (bulk IN and OUT of 32 bytes).
    fn mouse() -> Self { Self::new(Speed::Low, 0x046D, 0xC077, [3, 1, 2], &[(0x81, 3, 4, 10)]) }
    fn converter() -> Self { Self::new(Speed::Full, 0x1A86, 0x7523, [0xFF, 1, 2], &[(0x82, 2, 32, 0), (0x02, 2, 32, 0), (0x81, 3, 8, 1)]) }
    fn full_stick() -> Self { Self::new(Speed::Full, 0x0781, 0x5567, [8, 6, 0x50], &[(0x81, 2, 64, 0), (0x02, 2, 64, 0)]) }
}

// Registers (offsets) and bits, as dwc2.rs uses them.
const GOTGCTL: usize = 0x000; const GAHBCFG: usize = 0x008; const GUSBCFG: usize = 0x00C; const GRSTCTL: usize = 0x010; const GINTSTS: usize = 0x014;
const GINTMSK: usize = 0x018; const GRXFSIZ: usize = 0x024; const GNPTXFSIZ: usize = 0x028; const GSNPSID: usize = 0x040; const GHWCFG2: usize = 0x048;
const GHWCFG3: usize = 0x04C; const GHWCFG4: usize = 0x050; const GDFIFOCFG: usize = 0x05C; const HPTXFSIZ: usize = 0x100; const HCFG: usize = 0x400;
const HFIR: usize = 0x404; const HFNUM: usize = 0x408;
const HPRT0: usize = 0x440; const PCGCCTL: usize = 0xE00;
const CHENA: u32 = 1 << 31; const CHDIS: u32 = 1 << 30; const ODDFRM: u32 = 1 << 29; const LSPDDEV: u32 = 1 << 17;
const XFERCOMPL: u32 = 1; const CHHLTD: u32 = 2; const STALL: u32 = 8; const NAK: u32 = 0x10; const ACK: u32 = 0x20; const NYET: u32 = 0x40; const XACTERR: u32 = 0x80; const BBLERR: u32 = 0x100;
const FORCE_HOST: u32 = 1 << 29;
const UTMI_PHY_BITS: u32 = 0x1417; // what U-Boot left in GUSBCFG: timeout calibration, turnaround time; UTMI+, 8 bits

// The result of a split's start, kept by the translator: what the device answered and the (micro)frames it is good for.
#[derive(Clone)]
enum Answer { In(Option<Vec<u8>>, bool, bool), Out(bool, bool) } // In(data or NAK, toggle, stall); Out(ack, stall)
struct Pending { answer: Answer, ready: u32, expires: u32, periodic: bool, address: u8, endpoint: u8, tt: (u8, u8) }

#[derive(Default, Clone, Copy)]
struct Channel { char: u32, splt: u32, int: u32, mask: u32, tsiz: u32, dma: u32, active: bool, moved: usize, disabling: bool }

/// The core: its identity and parameters, registers, the root port and its device, the channels, the region it reaches,
/// the time, and what the driver did wrong.
struct Model {
    mem: *mut u8, len: usize, base: u64, window: usize,
    snpsid: u32, hw2: u32, hw3: u32, hw4: u32, hfir: u32, gdfifocfg: u32, otgctl: u32, ahbcfg: u32, usbcfg: u32, intmsk: u32, rx: u32, nptx: u32, ptx: u32, hcfg: u32, pcgcctl: u32,
    host: bool, host_at: Option<u64>, reset_until: Option<u64>, reset_done: bool, resets: u32,
    device: Option<Device>, conndet: bool, enabled: bool, enchng: bool, port_reset: Option<u64>, power: bool, port_resets: u32,
    channels: [Channel; 16], pending: Option<Pending>,
    ns: u64, tick: u64, frnum: u32, writes: u32, splits: u32, periodic_starts: Vec<u32>, wrong: Vec<String>,
    // High-speed OUT packets the device takes with NYET (no room for the next): the core halts after each.
    nyets: u32,
    // Packets of endpoints other than 0 still to be lost: the core halts with a transaction error at each.
    lose: u32,
    // The root port's device taken out at this time, whatever the driver is doing.
    unplug_at: Option<u64>,
}

impl Model {
    fn new(base: u64, len: usize) -> (Self, dev::Dma) {
        let memory: &'static mut [u32] = Box::leak(vec![0u32; len / 4].into_boxed_slice());
        let at = memory.as_mut_ptr() as *mut u8;
        // As U-Boot's host left it at the boot: 3.30a, internal DMA, 8 channels, a UTMI+ PHY, dynamic FIFOs of 3551 words;
        // its port held in reset by the driver's removal, host mode forced.
        let model = Self { mem: at, len, base, window: 0x4_0000,
            snpsid: 0x4F54_330A, hw2: 2 << 3 | 1 << 6 | 7 << 14 | 1 << 19, hw3: 0x0DDF << 16 | 6 << 4 | 8, hw4: 0, hfir: 0xEA5F, gdfifocfg: 0x0D9F << 16 | 0x0DDF, otgctl: 0, ahbcfg: 0x27, usbcfg: UTMI_PHY_BITS | FORCE_HOST,
            intmsk: 0, rx: 0x321, nptx: 0x30 << 16 | 0x321, ptx: 0, hcfg: 0, pcgcctl: 0,
            host: true, host_at: None, reset_until: None, reset_done: false, resets: 0,
            device: None, conndet: false, enabled: false, enchng: false, port_reset: Some(0), power: true, port_resets: 0,
            channels: [Channel::default(); 16], pending: None, ns: 0, tick: 0, frnum: 0, writes: 0, splits: 0, periodic_starts: Vec::new(), wrong: Vec::new(), nyets: 0, lose: 0, unplug_at: None };
        (model, dev::Dma { at, len, physical: base })
    }
    fn high(&self) -> bool { self.enabled && self.device.as_ref().is_some_and(|d| d.speed == Speed::High) }
    fn count(&self) -> usize { (((self.hw2 >> 14) & 0xF) + 1) as usize }

    // Time passes: the soft reset ends, host mode comes, and each 125 us a microframe runs (a frame every eighth at
    // full and low speed).
    fn pass(&mut self, ns: u64) {
        let end = self.ns + ns;
        while self.ns < end {
            let next = (self.tick + 1) * 125_000;
            if next > end { self.ns = end; break; }
            self.ns = next; self.tick += 1;
            if self.reset_until.is_some_and(|t| self.ns >= t) { self.reset_until = None; self.reset_done = true; self.host = false; self.host_at = (self.usbcfg & FORCE_HOST != 0).then_some(self.ns + 25_000_000); }
            if self.host_at.is_some_and(|t| self.ns >= t) { self.host_at = None; self.host = true; }
            if self.unplug_at.is_some_and(|t| self.ns >= t) { self.unplug_at = None; self.unplug(); }
            if !self.enabled { continue; }
            if !self.high() && self.tick % 8 != 0 { continue; }
            self.frnum = (self.frnum + 1) & 0x3FFF;
            for n in 0..self.count() { if self.channels[n].active { self.run(n); } }
        }
    }

    fn offset(&mut self, physical: u32, bytes: usize) -> Option<usize> {
        match (physical as u64).checked_sub(self.base).map(|o| o as usize).filter(|&o| o + bytes <= self.len) {
            Some(o) => Some(o),
            None => { self.wrong.push(format!("the core reached {:#X} (+{} bytes), outside the DMA region", physical, bytes)); None }
        }
    }
    fn mem(&mut self, physical: u32, bytes: usize) -> &mut [u8] { let o = self.offset(physical, bytes).unwrap_or(0); unsafe { core::slice::from_raw_parts_mut(self.mem.add(o), bytes) } }

    fn hprt(&self) -> u32 {
        let connected = self.device.is_some() && self.power;
        let speed = match self.device.as_ref().map(|d| d.speed) { Some(Speed::High) => 0, Some(Speed::Full) => 1, Some(Speed::Low) => 2, None => 0 };
        connected as u32 | (self.conndet as u32) << 1 | (self.enabled as u32) << 2 | (self.enchng as u32) << 3 | (self.port_reset.is_some() as u32) << 8 | (self.power as u32) << 12 | speed << 17
    }
    fn read(&mut self, offset: usize) -> u32 {
        if offset + 4 > self.window { self.wrong.push(format!("a read at {:#X}, outside the window", offset)); return 0; }
        match offset {
            GOTGCTL => self.otgctl, GAHBCFG => self.ahbcfg, GUSBCFG => self.usbcfg,
            GRSTCTL => (self.reset_until.is_some() as u32) | ((self.reset_done && self.snpsid & 0xFFFF >= 0x420A) as u32) << 29 | ((self.reset_until.is_none()) as u32) << 31,
            GINTSTS => self.host as u32, GINTMSK => self.intmsk, GRXFSIZ => self.rx, GNPTXFSIZ => self.nptx, HPTXFSIZ => self.ptx,
            GSNPSID => self.snpsid, GHWCFG2 => self.hw2, GHWCFG3 => self.hw3, GHWCFG4 => self.hw4, HCFG => self.hcfg, PCGCCTL => self.pcgcctl,
            HFIR => self.hfir, GDFIFOCFG => self.gdfifocfg,
            HFNUM => self.frnum,
            HPRT0 => self.hprt(),
            o if (0x500..0x500 + 0x20 * 16).contains(&o) => {
                let c = &self.channels[(o - 0x500) / 0x20];
                match (o - 0x500) % 0x20 { 0 => c.char | (c.active as u32) << 31, 4 => c.splt, 8 => c.int, 0xC => c.mask, 0x10 => c.tsiz, 0x14 => c.dma, _ => 0 }
            }
            _ => 0,
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.writes += 1;
        match offset {
            GOTGCTL => self.otgctl = value,
            GAHBCFG => self.ahbcfg = value,
            GUSBCFG => {
                if value & 0x58 != self.usbcfg & 0x58 { self.wrong.push(format!("GUSBCFG's PHY selects changed: {:08X} to {:08X}", self.usbcfg, value)); }
                if value & FORCE_HOST != 0 && self.usbcfg & FORCE_HOST == 0 { self.host_at = Some(self.ns + 25_000_000); }
                self.usbcfg = value;
            }
            GRSTCTL => {
                if value & 1 != 0 {
                    if self.reset_until.is_some() { self.wrong.push("a soft reset during one".into()); }
                    self.reset_until = Some(self.ns + 50_000); self.reset_done = false; self.resets += 1;
                    for c in &mut self.channels { *c = Channel::default(); }
                    self.pending = None; self.hcfg = 0; self.ahbcfg = 0; self.enabled = false; self.hfir = 0xEA5F;
                } else if value & 1 << 29 != 0 { self.reset_done = false; }
                if value & 0x30 != 0 && self.channels.iter().any(|c| c.active) { self.wrong.push("a FIFO flushed with a channel running".into()); }
            }
            GINTSTS => {}
            GINTMSK => self.intmsk = value,
            GRXFSIZ => self.rx = value, GNPTXFSIZ => self.nptx = value, HPTXFSIZ => self.ptx = value,
            HCFG => self.hcfg = value,
            HFIR => {
                if value & 0xFFFF != self.hfir & 0xFFFF && !self.enabled { self.wrong.push(format!("HFIR's interval {} written with the port not enabled", value & 0xFFFF)); }
                if (value ^ self.hfir) & 1 << 16 != 0 && self.enabled { self.wrong.push("HFIR's RldCtrl changed while the port runs".into()); }
                self.hfir = value;
            }
            GDFIFOCFG => {
                if self.channels.iter().any(|c| c.active) { self.wrong.push("GDFIFOCFG written with a channel running".into()); }
                if (value >> 16) < (self.rx & 0xFFFF) + (self.nptx >> 16) + (self.ptx >> 16) { self.wrong.push(format!("EPInfoBase {} inside the FIFOs", value >> 16)); }
                self.gdfifocfg = value;
            }
            PCGCCTL => self.pcgcctl = value,
            HPRT0 => {
                if value & 4 != 0 { self.wrong.push("HPRT0 written with PrtEna set (a status written back disables the port)".into()); self.enabled = false; }
                if value & 2 != 0 { self.conndet = false; }
                if value & 8 != 0 { self.enchng = false; }
                self.power = value & 1 << 12 != 0;
                let reset = value & 1 << 8 != 0;
                match (reset, self.port_reset) {
                    (true, None) => { self.port_reset = Some(self.ns); self.enabled = false; self.port_resets += 1; if let Some(d) = self.device.as_mut() { d.bus_reset(); } }
                    (false, Some(from)) => {
                        self.port_reset = None;
                        if from > 0 && self.ns - from < 10_000_000 { self.wrong.push(format!("a port reset of {} us", (self.ns - from) / 1000)); }
                        if from > 0 && self.device.is_some() && self.power {
                            self.enabled = true; self.enchng = true;
                            // HCFG's FSLSSupp: no chirp, so a high-speed device (a hub with it) runs at full speed.
                            if self.hcfg & 1 << 2 != 0 { if let Some(d) = self.device.as_mut() { if d.speed == Speed::High { d.speed = Speed::Full; } } }
                        }
                    }
                    _ => {}
                }
            }
            o if (0x500..0x500 + 0x20 * 16).contains(&o) => {
                let n = (o - 0x500) / 0x20;
                match (o - 0x500) % 0x20 {
                    0 => self.write_char(n, value),
                    4 => self.channels[n].splt = value,
                    8 => self.channels[n].int &= !value,
                    0xC => self.channels[n].mask = value,
                    0x10 => self.channels[n].tsiz = value,
                    0x14 => { if value & 3 != 0 { self.wrong.push(format!("HCDMA {:#X} not word aligned", value)); } self.channels[n].dma = value; }
                    _ => {}
                }
            }
            o => self.wrong.push(format!("a write to {:#X}", o)),
        }
    }
    fn write_char(&mut self, n: usize, value: u32) {
        let c = self.channels[n];
        if value & CHENA != 0 && value & CHDIS != 0 {
            if c.active { self.channels[n].disabling = true; } else { self.channels[n].int |= CHHLTD; }
            return;
        }
        self.channels[n].char = value & !CHENA;
        if value & CHENA == 0 { return; }
        if c.active { self.wrong.push(format!("channel {} enabled while it runs", n)); return; }
        if !self.host || self.reset_until.is_some() { self.wrong.push(format!("channel {} enabled outside host mode", n)); }
        if self.ahbcfg & 1 << 5 == 0 { self.wrong.push(format!("channel {} enabled with DMA off", n)); }
        let (mps, input) = ((value & 0x7FF) as usize, value & 1 << 15 != 0);
        let (bytes, packets) = ((c.tsiz & 0x7_FFFF) as usize, ((c.tsiz >> 19) & 0x3FF) as usize);
        if input && bytes % mps != 0 { self.wrong.push(format!("an IN transfer of {} bytes in packets of {}", bytes, mps)); }
        if packets == 0 || (!input && bytes.div_ceil(mps).max(1) != packets) { self.wrong.push(format!("{} packets for {} bytes of {}", packets, bytes, mps)); }
        let max = (1usize << (11 + (self.hw3 & 0xF))) - 1;
        if bytes > max { self.wrong.push(format!("a transfer of {} bytes past the core's {}", bytes, max)); }
        self.offset(c.dma, bytes.max(1));
        self.channels[n].active = true; self.channels[n].moved = 0; self.channels[n].disabling = false;
    }
    fn halt(&mut self, n: usize, int: u32) { let c = &mut self.channels[n]; c.active = false; c.int |= int | CHHLTD; }

    // One transaction of channel `n`, in this (micro)frame if it may go in it.
    fn run(&mut self, n: usize) {
        if self.channels[n].disabling { self.halt(n, 0); return; }
        let c = self.channels[n];
        let (mps, endpoint, input, low, kind, address) = ((c.char & 0x7FF) as usize, ((c.char >> 11) & 0xF) as u8, c.char & 1 << 15 != 0, c.char & LSPDDEV != 0, (c.char >> 18) & 3, ((c.char >> 22) & 0x7F) as u8);
        let periodic = kind == 3 || kind == 1;
        if periodic && (self.frnum & 1) != (c.char >> 29 & 1) { return; }
        let (bytes, packets, pid) = ((c.tsiz & 0x7_FFFF) as usize, (c.tsiz >> 19) & 0x3FF, (c.tsiz >> 29) & 3);
        let frnum = self.frnum;
        // A complete-split is the translator's to answer, whatever the device's address is since its start.
        if c.splt & (1 << 31 | 1 << 16) == 1 << 31 | 1 << 16 { self.complete_split(n, frnum); return; }
        let Some(root) = self.device.as_mut() else { self.halt(n, XACTERR); return };
        let Some((device, tt)) = find(root, address, None) else { self.halt(n, XACTERR); return };
        let speed = device.speed;
        if low != (speed == Speed::Low) { self.wrong.push(format!("device {}: LSpdDev {} for a {:?}-speed device", address, low, speed)); }
        let split = c.splt & 1 << 31 != 0;
        if split != tt.is_some() { self.wrong.push(format!("device {}: split {} but its translator is {:?}", address, split, tt)); }
        let at = c.dma + c.moved as u32;
        if split {
            let named = (((c.splt >> 7) & 0x7F) as u8, (c.splt & 0x7F) as u8);
            if Some(named) != tt { self.wrong.push(format!("device {}: a split naming hub {} port {}, its translator is {:?}", address, named.0, named.1, tt)); }
            if c.splt & 1 << 16 == 0 {
                // The start: the translator takes it and does the transaction with the device itself.
                self.splits += 1;
                if periodic { self.periodic_starts.push(frnum & 7); if frnum & 7 >= 6 { self.wrong.push(format!("a periodic start-split in microframe {}", frnum & 7)); } }
                let toggle = pid == 2;
                let answer = if pid == 3 { let mut s = [0u8; 8]; s.copy_from_slice(&self.mem(at, 8)[..8]); let root = self.device.as_mut().unwrap(); let (d, _) = find(root, address, None).unwrap(); d.setup(s); Answer::Out(true, false) }
                    else if input { let root = self.device.as_mut().unwrap(); let (d, _) = find(root, address, None).unwrap(); match d.input(endpoint, mps) { In::Data(v, t) => Answer::In(Some(v), t, false), In::Nak => Answer::In(None, false, false), In::Stall => Answer::In(None, false, true) } }
                    else { let data = self.mem(at, bytes.min(mps)).to_vec(); let root = self.device.as_mut().unwrap(); let (d, _) = find(root, address, None).unwrap(); match d.output(endpoint, &data, toggle) { Out::Ack => Answer::Out(true, false), Out::Nak => Answer::Out(false, false), Out::Stall => Answer::Out(false, true) } };
                self.pending = Some(Pending { answer, ready: frnum.wrapping_add(2) & 0x3FFF, expires: frnum.wrapping_add(5) & 0x3FFF, periodic, address, endpoint, tt: named });
                self.halt(n, ACK);
            }
            return;
        }
        // Without a split: a packet this (micro)frame.
        let root = self.device.as_mut().unwrap();
        let (device, _) = find(root, address, None).unwrap();
        if pid == 3 {
            let mut s = [0u8; 8];
            let o = (at as u64 - self.base) as usize;
            unsafe { s.copy_from_slice(core::slice::from_raw_parts(self.mem.add(o), 8)); }
            device.setup(s);
            let c = &mut self.channels[n];
            c.tsiz = 2 << 29; c.moved = 8;
            self.halt(n, XFERCOMPL);
            return;
        }
        let toggle = pid == 2;
        if self.lose > 0 && endpoint != 0 { self.lose -= 1; self.halt(n, XACTERR); return; }
        if input {
            match device.input(endpoint, mps) {
                In::Data(data, t) => {
                    if t != toggle { self.wrong.push(format!("device {} endpoint {}: DATA{} from the device, DATA{} expected", address, endpoint, t as u8, toggle as u8)); }
                    if data.len() > mps || data.len() > bytes { self.halt(n, BBLERR); return; }
                    let len = data.len();
                    self.mem(at, len).copy_from_slice(&data);
                    let c = &mut self.channels[n];
                    let left = packets - 1;
                    c.tsiz = (bytes - len) as u32 | left << 19 | (pid ^ 2) << 29; c.moved += len;
                    if len < mps || left == 0 { self.halt(n, XFERCOMPL); }
                }
                In::Nak => { if periodic { self.halt(n, NAK); } else { self.channels[n].int |= NAK; } }
                In::Stall => self.halt(n, STALL),
            }
        } else {
            let len = bytes.min(mps);
            let data = { let o = (at as u64 - self.base) as usize; unsafe { core::slice::from_raw_parts(self.mem.add(o), len).to_vec() } };
            let root = self.device.as_mut().unwrap();
            let (device, _) = find(root, address, None).unwrap();
            match device.output(endpoint, &data, toggle) {
                Out::Ack => {
                    let c = &mut self.channels[n];
                    let left = packets - 1;
                    c.tsiz = (bytes - len) as u32 | left << 19 | (pid ^ 2) << 29; c.moved += len;
                    if left == 0 { self.halt(n, XFERCOMPL); } else if self.nyets > 0 && self.high() && !periodic { self.nyets -= 1; self.halt(n, NYET); }
                }
                Out::Nak => { if periodic { self.halt(n, NAK); } else { self.channels[n].int |= NAK; } }
                Out::Stall => self.halt(n, STALL),
            }
        }
    }


    // A complete-split: the translator's answer from the start, NYET before it has one.
    fn complete_split(&mut self, n: usize, frnum: u32) {
        let c = self.channels[n];
        let (endpoint, address) = (((c.char >> 11) & 0xF) as u8, ((c.char >> 22) & 0x7F) as u8);
        let (bytes, packets, pid) = ((c.tsiz & 0x7_FFFF) as usize, (c.tsiz >> 19) & 0x3FF, (c.tsiz >> 29) & 3);
        let at = c.dma + c.moved as u32;
        let named = (((c.splt >> 7) & 0x7F) as u8, (c.splt & 0x7F) as u8);
        if self.pending.as_ref().is_some_and(|p| p.tt != named) { self.wrong.push(format!("a complete-split naming hub {} port {}, its start named {:?}", named.0, named.1, self.pending.as_ref().unwrap().tt)); }
        let Some(p) = self.pending.take() else { self.wrong.push(format!("device {}: a complete-split with no start", address)); self.halt(n, XACTERR); return };
        if (p.address, p.endpoint) != (address, endpoint) { self.wrong.push(format!("a complete-split for device {} endpoint {}, the start was for {} {}", address, endpoint, p.address, p.endpoint)); }
        let since = |a: u32| frnum.wrapping_sub(a) & 0x3FFF;
        if since(p.ready) > 0x2000 { self.pending = Some(p); self.halt(n, NYET); return; }
        if p.periodic && since(p.expires) < 0x2000 && since(p.expires) > 0 { self.wrong.push(format!("device {}: a periodic complete-split {} microframes past its window", address, since(p.expires))); }
        let toggle = |v: bool| if v { 2 } else { 0 };
        match p.answer {
            Answer::In(_, _, true) | Answer::Out(_, true) => self.halt(n, STALL),
            Answer::In(None, _, _) | Answer::Out(false, _) => self.halt(n, NAK),
            Answer::In(Some(data), t, _) => {
                if toggle(t) != pid { self.wrong.push(format!("device {} endpoint {}: DATA{} from the device, DATA{} expected", address, endpoint, t as u8, pid / 2)); }
                if data.len() > bytes { self.halt(n, BBLERR); return; }
                self.mem(at, data.len()).copy_from_slice(&data);
                let c = &mut self.channels[n];
                c.tsiz = (c.tsiz & !0x7_FFFF & !(0x3FF << 19) & !(3 << 29)) | (bytes - data.len()) as u32 | (packets - 1) << 19 | (pid ^ 2) << 29;
                self.halt(n, XFERCOMPL | ACK);
            }
            Answer::Out(true, _) => {
                let c = &mut self.channels[n];
                let next = if pid == 3 { 2 } else { pid ^ 2 };
                c.tsiz = (c.tsiz & !0x7_FFFF & !(0x3FF << 19) & !(3 << 29)) | (packets - 1) << 19 | next << 29;
                self.halt(n, XFERCOMPL | ACK);
            }
        }
    }

    fn plug(&mut self, device: Device) { self.device = Some(device); self.conndet = true; }
    fn unplug(&mut self) -> Option<Device> { self.conndet = true; if self.enabled { self.enchng = true; } self.enabled = false; self.device.take() }
}

const BASE: u64 = 0x8000_0000;

// The core as init grants it, its region at `base`, the model first changed by `set`.
fn core_with(base: u64, set: impl FnOnce(&mut Model)) -> Result<dwc2::Dwc2, &'static str> {
    LOG.with(|l| l.borrow_mut().clear());
    let (mut model, dma) = Model::new(base, mind::usb::DWC2_DMA_BYTES);
    set(&mut model);
    MODEL.with(|m| *m.borrow_mut() = Some(model));
    dwc2::Dwc2::init(dev::Mmio, dma)
}
fn bus_with(set: impl FnOnce(&mut Model)) -> dwc2::Bus { dwc2::Bus::new(core_with(BASE, set).expect("the core starts")) }
fn bus() -> dwc2::Bus { bus_with(|_| ()) }
fn plug(device: Device) { with(|m| m.plug(device)) }
fn unplug() -> Option<Device> { with(|m| m.unplug()) }
fn on_root<R>(f: impl FnOnce(&mut Device) -> R) -> R { with(|m| f(m.device.as_mut().expect("a device on the port"))) }
fn hub_port<R>(port: usize, f: impl FnOnce(&mut HubPort) -> R) -> R { with(|m| f(&mut m.device.as_mut().expect("a hub on the port").hub[port - 1])) }
fn plug_behind(port: usize, device: Device) { hub_port(port, |p| { p.device = Some(device); p.enabled = false; p.connect_change |= p.powered; }) }
fn unplug_behind(port: usize) -> Option<Device> { hub_port(port, |p| { p.enabled = false; p.connect_change = true; p.device.take() }) }
fn behind<R>(port: usize, f: impl FnOnce(&mut Device) -> R) -> R { hub_port(port, |p| f(p.device.as_mut().expect("a device on the hub's port"))) }
fn sleep(ms: usize) { mind::time::sleep(ms); }
fn nothing_wrong() {
    let wrong = with(|m| { let mut w = m.wrong.clone(); if let Some(d) = &m.device { noted(d, &mut w); } w });
    assert!(wrong.is_empty(), "{:#?}", wrong);
}
fn index_of(bus: &dwc2::Bus, address: u8) -> usize { (0..16).find(|&i| bus.devices[i].is_some() && bus.address_of(i) == address).expect("the device is set up") }
// The reports an armed endpoint holds now, each report's first `at` bytes' byte.
fn reports(bus: &mut dwc2::Bus, armed: usize, at: usize) -> Vec<u8> { let mut got = Vec::new(); bus.hc.take_reports(armed, |r| got.push(r[at])).expect("not failed"); got }

#[test]
fn the_core_is_taken_into_host_mode_from_what_u_boot_left() {
    let bus = bus();
    let (usbcfg, ahbcfg, hcfg, fifo, port, resets, host) = with(|m| (m.usbcfg, m.ahbcfg, m.hcfg, (m.rx, m.nptx, m.ptx), m.hprt(), m.resets, m.host));
    assert_eq!(usbcfg, UTMI_PHY_BITS | FORCE_HOST, "the PHY's bits as U-Boot left them, host mode forced");
    assert_eq!(ahbcfg, 1 << 5 | 3 << 1, "DMA on, INCR4, no interrupt");
    assert_eq!(hcfg & 7, 0, "a UTMI+ PHY's 30/60 MHz, full and low speed allowed");
    assert_eq!(fifo, (532, 0x100 << 16 | 532, 0x200 << 16 | 788));
    assert_eq!((resets, host), (1, true));
    assert_eq!(port & (1 << 12 | 1 << 8), 1 << 12, "the port powered and out of the reset U-Boot left");
    assert_eq!(bus.hc.channels, 8);
    assert!(said("[USB] DWC2: 8 CHANNELS, TRANSFERS UP TO 524287 BYTES AND 1023 PACKETS, A HIGH-SPEED PHY"), "{:#?}", logged());
    nothing_wrong();
}

#[test]
fn a_core_that_is_not_there_or_cannot_reach_its_region_is_never_written() {
    for (why, set, base) in [
        ("NO DWC2 ID", (|m: &mut Model| m.snpsid = 0) as fn(&mut Model), BASE),
        ("NO DWC2 ID", |m: &mut Model| m.snpsid = 0xFFFF_FFFF, BASE),
        ("NO INTERNAL DMA", |m: &mut Model| m.hw2 &= !(3 << 3), BASE),
        ("A DEVICE-ONLY CORE", |m: &mut Model| m.hw2 |= 4, BASE),
        ("THE WINDOW IS TOO SMALL", |m: &mut Model| m.window = 0x800, BASE),
        ("ABOVE 4 GIB", |_: &mut Model| {}, 0x1_0000_0000),
    ] {
        let refused = core_with(base, set).err().expect("refused");
        assert!(refused.contains(why) && refused.contains("NOTHING WRITTEN"), "{}: {}", why, refused);
        assert_eq!(with(|m| m.writes), 0, "{}", why);
    }
}

#[test]
fn a_newer_core_ends_its_soft_reset_by_csftrst_done() {
    let _ = bus_with(|m| m.snpsid = 0x4F54_430A);
    assert_eq!(with(|m| (m.resets, m.reset_done)), (1, false), "the reset's end acknowledged");
    nothing_wrong();
}

#[test]
fn a_low_speed_keyboard_on_the_port_types() {
    let mut bus = bus();
    plug(Device::keyboard(Speed::Low));
    bus.scan();
    assert!(said("[USB] DWC2 PORT: A LOW-SPEED DEVICE") && said("[USB] DWC2 0627:0001 ADDRESS 1 (LOW SPEED)"), "{:#?}", logged());
    assert!(!said("SPLIT"));
    let requests = on_root(|d| { assert_eq!((d.address, d.configured), (1, 1)); d.requests.iter().map(|s| (s[0], s[1], u16::from_le_bytes([s[2], s[3]]), u16::from_le_bytes([s[6], s[7]]))).collect::<Vec<_>>() });
    assert_eq!(requests, vec![(0x80, 6, 0x0100, 8), (0x00, 5, 1, 0), (0x80, 6, 0x0100, 18), (0x80, 6, 0x0200, 9), (0x80, 6, 0x0200, 25), (0x00, 9, 1, 0)]);
    let index = index_of(&bus, 1);
    let p = bus.pipe_of(index, 0x81).expect("a pipe for the interrupt endpoint");
    assert!(bus.hc.arm(p, 8, 7, None));
    let armed = bus.hc.armed(p).unwrap();
    // Nothing pressed: a NAK, no report.
    bus.hc.pump();
    assert!(reports(&mut bus, armed, 2).is_empty());
    // Keys pressed: one report a poll, at the endpoint's interval, in order.
    on_root(|d| for k in 0..5u8 { d.reports.push_back(vec![0, 0, 4 + k, 0, 0, 0, 0, 0]); });
    let mut got = Vec::new();
    for _ in 0..12 { sleep(8); bus.hc.pump(); got.extend(reports(&mut bus, armed, 2)); }
    assert_eq!(got, (4..9).collect::<Vec<u8>>());
    assert!(said("FIRST REPORT (8 BYTES)"));
    // The lights' SET_REPORT: a control transfer with an OUT data stage.
    bus.hc.small(1)[0] = 2;
    assert_eq!(bus.control(index, 0x21, 0x09, 0x0200, 0, 1), Ok(1));
    assert_eq!(on_root(|d| (d.requests.last().copied(), d.control.is_none())), (Some([0x21, 0x09, 0, 2, 0, 0, 1, 0]), true));
    nothing_wrong();
    // Taken out: gone; put back, set up again.
    unplug();
    bus.scan();
    assert!(said("[USB] DWC2 PORT: DISCONNECTED") && said("[USB] DWC2 DEVICE 1 GONE"), "{:#?}", logged());
    assert!(bus.hc.armed(p).is_none());
    plug(Device::keyboard(Speed::Full));
    bus.scan();
    assert!(said("[USB] DWC2 0627:0001 ADDRESS 1 (FULL SPEED)"), "{:#?}", logged());
    nothing_wrong();
}

// 000-DRV-0177: a polled endpoint that failed is polled again once its interface is claimed anew, as on xHCI (213-DRV-0131).
#[test]
fn a_polled_endpoint_that_failed_is_polled_again_for_its_next_owner() {
    for before in 0..3u8 {
        for stall in [false, true] {
            let mut bus = bus();
            plug(Device::keyboard(Speed::Full));
            bus.scan();
            let index = index_of(&bus, 1);
            let pipe = bus.pipe_of(index, 0x81).unwrap();
            assert!(bus.hc.arm(pipe, 8, 7, None));
            let armed = bus.hc.armed(pipe).unwrap();
            let press = |keys: std::ops::Range<u8>| on_root(|d| for k in keys { d.reports.push_back(vec![0, 0, k, 0, 0, 0, 0, 0]); });
            let collect = |bus: &mut dwc2::Bus| { let mut got = Vec::new(); for _ in 0..8 { sleep(8); bus.hc.pump(); if bus.hc.take_reports(armed, |r| got.push(r[2])).is_err() { return (got, false); } } (got, true) };
            // Nothing failed: nothing is done and nothing said, though a claim asks.
            bus.revive(index, 0x81);
            press(0..before);
            assert_eq!(collect(&mut bus), ((0..before).collect(), true));
            assert!(!said("POLLED AGAIN"));
            if stall { on_root(|d| { d.stalled.insert(0x81); }); } else { with(|m| m.lose = 3); }
            press(10..11);
            assert_eq!(collect(&mut bus), (vec![], false), "the polls end with the failure");
            press(11..14);
            assert_eq!(collect(&mut bus), (vec![], false), "and nothing but the next claim starts them again");
            let asked = on_root(|d| d.requests.len());
            bus.hc.forget(pipe);
            bus.revive(index, 0x81);
            assert_eq!(on_root(|d| d.requests[asked..].to_vec()), if stall { vec![[0x02, 1, 0, 0, 0x81, 0, 0, 0]] } else { vec![] }, "the device's halt is cleared after a stall alone");
            assert_eq!(collect(&mut bus), ((10..14).collect(), true), "every report comes, in order, none twice");
            assert!(said(if stall { "AFTER COMPLETION 6 (ITS HALT CLEARED ON THE DEVICE), 1 TIMES" } else { "AFTER COMPLETION 4 (ITS TOGGLE KEPT), 1 TIMES" }), "{:#?}", logged());
            // A hundred more: no descriptor is lost to them, and the log does not fill.
            for k in 0..100u8 {
                with(|m| m.lose = 3);
                press(k..k + 1);
                assert_eq!(collect(&mut bus), (vec![], false));
                bus.revive(index, 0x81);
                assert_eq!(collect(&mut bus), (vec![k], true));
            }
            assert!(logged().iter().filter(|l| l.contains("POLLED AGAIN")).count() < 12 && logged().iter().filter(|l| l.contains("FAILED")).count() < 12, "{:#?}", logged());
            nothing_wrong();
            // Taken out while failed: gone as ever, and the next device is set up.
            with(|m| m.lose = 3);
            press(1..2);
            assert_eq!(collect(&mut bus), (vec![], false));
            with(|m| m.lose = 0); unplug();
            bus.scan();
            assert!(bus.hc.armed(pipe).is_none());
            bus.revive(index, 0x81);
            plug(Device::keyboard(Speed::Full));
            bus.scan();
            assert_eq!(index_of(&bus, 1), index);
            nothing_wrong();
        }
    }
}

#[test]
fn a_full_speed_stick_moves_bulk_data_with_its_toggles_in_step() {
    let mut bus = bus();
    plug(Device::full_stick());
    bus.scan();
    let index = index_of(&bus, 1);
    let (bulk_in, bulk_out) = (bus.pipe_of(index, 0x81).unwrap(), bus.pipe_of(index, 0x02).unwrap());
    // 31 bytes out (a command), 600 bytes in (a short last packet), then 4 KiB out and in: the toggles carried over.
    bus.hc.data(31).copy_from_slice(&[0x55; 31]);
    assert_eq!(bus.hc.bulk(bulk_out, false, 31), Ok(31));
    on_root(|d| d.bulk_in.extend((0..600u32).map(|i| i as u8)));
    assert_eq!(bus.hc.bulk(bulk_in, true, 1024), Ok(600));
    assert_eq!(bus.hc.data(600).to_vec(), (0..600u32).map(|i| i as u8).collect::<Vec<_>>());
    for round in 0..3u8 {
        bus.hc.data(4096).fill(round);
        assert_eq!(bus.hc.bulk(bulk_out, false, 4096), Ok(4096));
        on_root(|d| d.bulk_in.extend(std::iter::repeat(round).take(4096)));
        assert_eq!(bus.hc.bulk(bulk_in, true, 4096), Ok(4096));
    }
    assert_eq!(on_root(|d| d.bulk_out.len()), 31 + 3 * 4096);
    // A stall: the transfer fails as one, the endpoint's halt is cleared, and it runs again from DATA0.
    on_root(|d| { d.stalled.insert(0x81); });
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Err(dwc2::STALL));
    assert_eq!(bus.control(index, 0x02, 1, 0, 0x81, 0), Ok(0));
    on_root(|d| d.bulk_in.extend([1, 2, 3]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Ok(3));
    nothing_wrong();
    // A new owner clears both endpoints with no stall before it (000-DRV-0181): the toggles begin again on both sides.
    if !on_root(|d| d.toggle(0x02)) { bus.hc.data(31).fill(1); assert_eq!(bus.hc.bulk(bulk_out, false, 31), Ok(31)); }
    assert!(on_root(|d| d.toggle(0x81) && d.toggle(0x02)));
    for address in [0x81, 0x02] { assert_eq!(bus.control(index, 0x02, 1, 0, address, 0), Ok(0)); }
    on_root(|d| d.bulk_out.clear());
    bus.hc.data(31).fill(3);
    assert_eq!(bus.hc.bulk(bulk_out, false, 31), Ok(31));
    assert_eq!(on_root(|d| d.bulk_out.clone()), [3; 31], "the command reached the device, not taken for a repeat");
    on_root(|d| d.bulk_in.extend([4u8; 13]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 13), Ok(13));
    nothing_wrong();
}

// 000-DRV-0181: a device its client asks to be set up anew: its port reset once, every handle of the old one ended.
#[test]
fn a_device_set_up_anew_is_reset_on_its_port() {
    let mut bus = bus();
    plug(Device::full_stick());
    bus.scan();
    let index = index_of(&bus, 1);
    let (generation, resets) = (bus.devices[index].unwrap().generation, on_root(|d| d.resets));
    bus.reset(index);
    assert!(bus.devices.iter().all(Option::is_none));
    bus.scan();
    let index = index_of(&bus, 1);
    assert_eq!(on_root(|d| (d.resets, d.configured)), (resets + 1, 1));
    assert_ne!(bus.devices[index].unwrap().generation, generation);
    let bulk_in = bus.pipe_of(index, 0x81).unwrap();
    on_root(|d| d.bulk_in.extend([2u8; 13]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 13), Ok(13));
    bus.scan();
    assert_eq!(on_root(|d| d.resets), resets + 1);
    nothing_wrong();
}

#[test]
fn a_claim_says_once_that_its_last_owner_ended_without_a_release() {
    let mut iface = classes::Iface::default();
    assert!(!iface.claim(3).left && iface.owner == 3, "a device nobody had");
    iface.owner = 0; // released
    assert!(!iface.claim(3).left);
    iface.leave(); // its owner's instance ended
    assert_eq!(iface.owner, 0);
    assert!(iface.claim(3).left);
    iface.owner = 0;
    assert!(!iface.claim(3).left, "said once");
    // As it goes over the wire.
    for left in [false, true] {
        let (mut bytes, info) = ([0; usb::INTERFACE_BYTES], usb::Interface { left, vendor: 0xFFFF, count: 1, ..Default::default() });
        info.encode(&mut bytes);
        assert_eq!(usb::Interface::decode(&bytes), Some(info));
    }
}

#[test]
fn a_device_that_never_answers_times_out_and_the_channel_is_halted() {
    let mut bus = bus();
    plug(Device::full_stick());
    bus.scan();
    let index = index_of(&bus, 1);
    let bulk_in = bus.pipe_of(index, 0x81).unwrap();
    // Bulk IN with nothing to send: the core NAKs on by itself; the driver halts the channel at its time.
    let start = with(|m| m.ns);
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Err(0));
    let spent = with(|m| m.ns) - start;
    assert!((5_000_000_000..5_100_000_000).contains(&spent), "{} ns", spent);
    assert!(with(|m| !m.channels[0].active));
    // The next transfer runs.
    on_root(|d| d.bulk_in.extend([9; 10]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Ok(10));
    nothing_wrong();
}

#[test]
fn a_device_silent_from_the_start_is_waited_for_twice_a_second_then_five() {
    // 000-DRV-0185: usb_host serves nobody else in a try, so only the last has USB 2.0 9.2.6.1's 5 s. Then it is left alone.
    let mut bus = bus();
    plug(Device::full_stick()); on_root(|d| d.deaf = true);
    let mut took = Vec::new();
    for _ in 0..5 {
        let from = with(|m| m.ns);
        bus.scan();
        took.push((with(|m| m.ns) - from) / 1_000_000);
    }
    assert!(took[..2].iter().all(|ms| (1_000..1_500).contains(ms)) && (5_000..5_500).contains(&took[2]) && took[3..].iter().all(|&ms| ms < 100), "{took:?}");
    assert!(said("TRY 3 OF 3") && !said("TRY 4 OF 3") && !bus.hc.brief);
    // Plugged in again, it answers and is set up.
    unplug();
    bus.scan();
    plug(Device::full_stick());
    bus.scan();
    index_of(&bus, 1);
    nothing_wrong();
}

#[test]
fn a_bluetooth_controllers_events_wait_for_a_late_client() {
    // 700-DRV-0178: an event of many packets broken by one dropped is lost whole. Without `keep_all` the oldest goes.
    for kept in [false, true] {
        let mut bus = bus();
        plug(Device::keyboard(Speed::Full));
        bus.scan();
        let index = index_of(&bus, 1);
        let p = bus.pipe_of(index, 0x81).unwrap();
        assert!(bus.hc.arm(p, 8, 10, None));
        let armed = bus.hc.armed(p).unwrap();
        if kept { bus.hc.keep_all(armed); }
        on_root(|d| for n in 0..12u8 { d.reports.push_back(vec![n; 8]); });
        for _ in 0..40 { sleep(10); bus.hc.pump(); }
        let mut got = Vec::new();
        for _ in 0..12 { let _ = bus.hc.take_reports(armed, |r| got.push(r[0])); sleep(10); bus.hc.pump(); }
        assert_eq!(got, if kept { (0..12).collect::<Vec<_>>() } else { (4..12).collect() });
        nothing_wrong();
    }
}

#[test]
fn a_ch340_on_the_port_is_polled_for_its_bulk_data() {
    let mut bus = bus();
    plug(Device::converter());
    bus.scan();
    assert!(said("[USB] DWC2 1A86:7523 ADDRESS 1 (FULL SPEED)"), "{:#?}", logged());
    let index = index_of(&bus, 1);
    let p = bus.pipe_of(index, 0x82).expect("a pipe for the converter's bulk IN");
    assert!(bus.hc.arm(p, 32, 0, None));
    let armed = bus.hc.armed(p).unwrap();
    // Nothing: the poll is halted after its 2 ms; then the bytes come, a packet a poll.
    let start = with(|m| m.ns);
    bus.hc.pump();
    assert!(with(|m| m.ns) - start < 4_000_000, "a poll of {} ns", with(|m| m.ns) - start);
    assert!(reports(&mut bus, armed, 0).is_empty());
    on_root(|d| d.bulk_in.extend(b"MIND> ".iter().copied()));
    sleep(1); bus.hc.pump();
    let mut got = Vec::new();
    bus.hc.take_reports(armed, |r| got.extend_from_slice(r)).unwrap();
    assert_eq!(got, b"MIND> ");
    nothing_wrong();
}

#[test]
fn a_keyboard_and_a_mouse_behind_a_high_speed_hub_are_reached_by_split_transactions() {
    let mut bus = bus();
    plug(Device::hub(4));
    plug_behind(1, Device::keyboard(Speed::Low));
    plug_behind(3, Device::mouse());
    plug_behind(4, Device::stick(Speed::High));
    bus.scan();
    for line in ["[USB] DWC2 PORT: A HIGH-SPEED DEVICE", "[USB] DWC2 1A40:0101 ADDRESS 1 (HIGH SPEED) HUB",
                 "[USB] DWC2 0627:0001 ADDRESS 2 (LOW SPEED)", "[USB] DWC2 046D:C077 ADDRESS 3 (LOW SPEED)", "[USB] DWC2 46F4:0001 ADDRESS 4 (HIGH SPEED)",
                 "[USB] DWC2 DEVICE 2: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 1",
                 "[USB] DWC2 DEVICE 3: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 3"] {
        assert!(said(line), "{}: {:#?}", line, logged());
    }
    assert!(!said("DEVICE 4: SPLIT"));
    let (keyboard, mouse) = (index_of(&bus, 2), index_of(&bus, 3));
    let (kp, mp) = (bus.pipe_of(keyboard, 0x81).unwrap(), bus.pipe_of(mouse, 0x81).unwrap());
    assert!(bus.hc.arm(kp, 8, 7, None) && bus.hc.arm(mp, 4, 10, None));
    let (ka, ma) = (bus.hc.armed(kp).unwrap(), bus.hc.armed(mp).unwrap());
    behind(1, |d| for k in 0..4u8 { d.reports.push_back(vec![0, 0, 4 + k, 0, 0, 0, 0, 0]); });
    behind(3, |d| for k in 0..4u8 { d.reports.push_back(vec![0, 10 + k, 0, 0]); });
    let (mut keys, mut moves) = (Vec::new(), Vec::new());
    for _ in 0..20 { sleep(5); bus.hc.pump(); keys.extend(reports(&mut bus, ka, 2)); moves.extend(reports(&mut bus, ma, 1)); }
    assert_eq!((keys, moves), ((4..8).collect::<Vec<u8>>(), (10..14).collect::<Vec<u8>>()));
    // Every periodic start-split went in microframes 0-3.
    assert!(with(|m| m.periodic_starts.iter().all(|&y| y <= 3)), "{:?}", with(|m| m.periodic_starts.clone()));
    // A control transfer with an OUT data stage through the translator, and the stick's bulk data at high speed.
    bus.hc.small(1)[0] = 2;
    assert_eq!(bus.control(keyboard, 0x21, 0x09, 0x0200, 0, 1), Ok(1));
    behind(4, |d| d.bulk_in.extend(std::iter::repeat(7u8).take(600)));
    assert_eq!(bus.hc.bulk(bus.pipe_of(index_of(&bus, 4), 0x81).unwrap(), true, 1024), Ok(600));
    nothing_wrong();
    // The keyboard taken out: the hub's status endpoint names its port, and it goes; put back, it is set up again.
    unplug_behind(1);
    for _ in 0..3 { sleep(300); bus.hc.pump(); bus.scan(); }
    assert!(said("[USB] DWC2 DEVICE 2 GONE"), "{:#?}", logged());
    plug_behind(1, Device::keyboard(Speed::Low));
    for _ in 0..3 { sleep(300); bus.hc.pump(); bus.scan(); }
    assert_eq!(logged().iter().filter(|l| l.contains("SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 1")).count(), 2, "{:#?}", logged());
    nothing_wrong();
}

#[test]
fn a_core_of_narrow_transfers_moves_a_long_one_in_pieces() {
    // 11 bits of transfer size and 4 of packet count: a 64 KiB read of a high-speed stick in pieces of 3 packets.
    let mut bus = bus_with(|m| m.hw3 = 0x0DDF << 16);
    plug(Device::stick(Speed::High));
    bus.scan();
    assert!(said("TRANSFERS UP TO 2047 BYTES AND 15 PACKETS"), "{:#?}", logged());
    let index = index_of(&bus, 1);
    on_root(|d| d.bulk_in.extend((0..65536u32).map(|i| (i / 512) as u8)));
    assert_eq!(bus.hc.bulk(bus.pipe_of(index, 0x81).unwrap(), true, 65536), Ok(65536));
    assert_eq!(bus.hc.data(65536)[512 * 100], 100);
    bus.hc.data(65536).fill(3);
    // Five of its packets taken with NYET: each halts the channel, and the rest goes on from there.
    with(|m| m.nyets = 5);
    assert_eq!(bus.hc.bulk(bus.pipe_of(index, 0x02).unwrap(), false, 65536), Ok(65536));
    assert_eq!(with(|m| m.nyets), 0);
    assert_eq!(on_root(|d| d.bulk_out.len()), 65536);
    nothing_wrong();
}

// The POCO C40's core as its run of 2026-12-13 read it: 4.00a, single-point, 16 channels, a UTMI+ PHY of 8 or 16 bits,
// dedicated FIFOs of 3552 words; GUSBCFG as U-Boot's host left it (8 bits, turnaround 5, host mode forced).
fn jr510(m: &mut Model) { m.snpsid = 0x4F54_400A; m.hw2 = 0x228F_F872; m.hw3 = 0x0DE0_84E8; m.hw4 = 0xDE10_BA20; m.usbcfg = 0x1400 | FORCE_HOST; }

#[test]
fn the_phones_core_gets_the_stock_kernels_host_settings() {
    let mut bus = bus_with(jr510);
    let (usbcfg, hcfg, hfir, gdfifocfg) = with(|m| (m.usbcfg, m.hcfg, m.hfir, m.gdfifocfg));
    assert_eq!(usbcfg, 0x1400 | FORCE_HOST | 7, "the timeout calibration at 7 PHY clocks, the PHY's width as U-Boot left it");
    assert_eq!(hcfg & 7, 1 << 2, "30/60 MHz, full and low speed only");
    assert_eq!(hfir & 1 << 16, 1 << 16, "the interval reloaded as it is written, from 2.92a");
    assert_eq!(gdfifocfg >> 16, 532 + 0x100 + 0x200, "the channels' DMA state after the FIFOs");
    assert_eq!(bus.hc.channels, 16);
    assert!(said("A SINGLE-POINT CORE (GHWCFG2 228FF872), WITHOUT SPLIT TRANSACTIONS"), "{:#?}", logged());
    // A low-speed keyboard on the port: a frame of 60000 clocks of the 8-bit PHY's 60 MHz.
    plug(Device::keyboard(Speed::Low));
    bus.scan();
    assert!(said("[USB] DWC2 0627:0001 ADDRESS 1 (LOW SPEED)"), "{:#?}", logged());
    assert_eq!(with(|m| m.hfir & 0xFFFF), 59_999);
    nothing_wrong();
}

#[test]
fn a_16_bit_phy_has_frames_of_its_30_mhz() {
    let mut bus = bus_with(|m| { jr510(m); m.usbcfg = 0x1408 | FORCE_HOST; });
    plug(Device::keyboard(Speed::Full));
    bus.scan();
    assert_eq!(with(|m| m.hfir & 0xFFFF), 29_999);
    nothing_wrong();
}

#[test]
fn a_single_point_core_reaches_a_hubs_devices_at_full_speed_without_splits() {
    let mut bus = bus_with(jr510);
    plug(Device::hub(4));
    plug_behind(1, Device::keyboard(Speed::Low));
    plug_behind(2, Device::converter());
    plug_behind(3, Device::mouse());
    bus.scan();
    for line in ["[USB] DWC2 PORT: A FULL-SPEED DEVICE", "[USB] DWC2 1A40:0101 ADDRESS 1 (FULL SPEED) HUB", "[USB] DWC2 0627:0001 ADDRESS 2 (LOW SPEED)",
                 "[USB] DWC2 1A86:7523 ADDRESS 3 (FULL SPEED)", "[USB] DWC2 046D:C077 ADDRESS 4 (LOW SPEED)"] {
        assert!(said(line), "{}: {:#?}", line, logged());
    }
    assert!(!said("SPLIT TRANSACTIONS THROUGH") && with(|m| m.splits) == 0, "{:#?}", logged());
    let (keyboard, mouse) = (index_of(&bus, 2), index_of(&bus, 4));
    let (kp, mp) = (bus.pipe_of(keyboard, 0x81).unwrap(), bus.pipe_of(mouse, 0x81).unwrap());
    assert!(bus.hc.arm(kp, 8, 7, None) && bus.hc.arm(mp, 4, 10, None));
    let (ka, ma) = (bus.hc.armed(kp).unwrap(), bus.hc.armed(mp).unwrap());
    behind(1, |d| for k in 0..4u8 { d.reports.push_back(vec![0, 0, 4 + k, 0, 0, 0, 0, 0]); });
    behind(3, |d| for k in 0..4u8 { d.reports.push_back(vec![0, 10 + k, 0, 0]); });
    let (mut keys, mut moves) = (Vec::new(), Vec::new());
    for _ in 0..20 { sleep(10); bus.hc.pump(); keys.extend(reports(&mut bus, ka, 2)); moves.extend(reports(&mut bus, ma, 1)); }
    assert_eq!((keys, moves), ((4..8).collect::<Vec<u8>>(), (10..14).collect::<Vec<u8>>()));
    nothing_wrong();
}

#[test]
fn a_channel_that_never_halts_after_its_device_went_sets_the_core_up_again() {
    let mut bus = bus_with(jr510);
    plug(Device::full_stick());
    bus.scan();
    let bulk_in = bus.pipe_of(index_of(&bus, 1), 0x81).unwrap();
    // Taken out while the core NAKs a bulk IN on by itself: the port is disabled, and the channel neither ends nor halts.
    with(|m| m.unplug_at = Some(m.ns + 1_000_000));
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Err(0));
    assert!(said("THE CHANNEL DID NOT HALT WHEN TOLD") && said("THE CORE IS SET UP AGAIN (TIME 1)"), "{:#?}", logged());
    assert_eq!(with(|m| (m.resets, m.channels[0].active)), (2, false));
    // On a disabled port nothing is started: the transfer fails at once.
    let start = with(|m| m.ns);
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Err(0));
    assert!(with(|m| m.ns) - start < 1_000_000);
    // The scan forgets the device; put back, it is set up again.
    bus.scan();
    assert!(said("[USB] DWC2 DEVICE 1 GONE"), "{:#?}", logged());
    plug(Device::full_stick());
    bus.scan();
    assert_eq!(logged().iter().filter(|l| l.contains("0781:5567 ADDRESS 1 (FULL SPEED)")).count(), 2, "{:#?}", logged());
    assert!(!bus.hc.stuck);
    nothing_wrong();
}
