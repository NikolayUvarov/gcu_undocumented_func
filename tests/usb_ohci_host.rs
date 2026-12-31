//! usb_host's OHCI driver (usb_host/src/ohci.rs; 100004-DRV-0067) against a model of the controller written from the
//! OpenHCI specification 1.0a: its registers 0x400 into a window, as in an Allwinner EHCI's page; the root hub's ports;
//! the HCCA and the lists it walks every frame in the region's memory, endpoint and general transfer descriptors as the
//! driver lays them out, retired TDs linked into the done queue a frame late (the controller writes that link after it
//! moved the ED's head); behind them model devices with their descriptors, data toggles, NAKs, stalls and lost packets.
//! The model notes every rule the driver breaks (a TD past two pages, a toggle out of step, a port's enable cleared by a
//! written-back status, a list's current ED that is no longer on it, the controller run late after its reset) and the
//! tests require none. The model is ours, not a controller: QEMU's OHCI and the boards are the other evidence (MC-12.1).
#![allow(dead_code)]
extern crate self as mind;
extern crate alloc;

#[path = "../usb_host/src/classes.rs"] mod classes;
#[path = "../usb_host/src/ohci.rs"] mod ohci;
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

// Time is the model's: a sleep runs its frames.
pub mod time {
    pub fn sleep(ms: usize) -> usize { crate::run(ms as u64); 0 }
    pub fn uptime_ms() -> usize { crate::with(|m| m.now) as usize }
}

// usb_host's waits (xhci.rs): 20 ms of polling, then a look every 10 ms.
mod xhci {
    pub fn control_attempts(brief: bool) -> usize { if brief { 1_100 } else { 1_500 } }
    pub fn wait_for(attempts: usize, mut done: impl FnMut() -> bool) -> bool {
        for _ in 0..20 { if done() { return true; } crate::run(1); }
        for _ in 0..attempts.saturating_sub(1_000) { if done() { return true; } crate::run(10); }
        done()
    }
}

// The window of registers (the controller AT bytes into it) and the DMA region the driver holds.
pub mod dev {
    pub struct Mmio;
    impl Mmio {
        pub fn read32(&self, offset: usize) -> u32 { crate::with(|m| m.read(offset)) }
        pub fn write32(&self, offset: usize, value: u32) { crate::with(|m| m.write(offset, value)) }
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
fn run(ms: u64) { with(|m| for _ in 0..ms { m.frame() }) }

// The controller's place in the window, as in an Allwinner EHCI's page; its area in the region, as main.rs lends it.
const AT: usize = 0x400;
const BASE: u64 = 0x4800_0000;
const REGION: usize = mind::usb::EHCI_DMA_BYTES;
const FROM: usize = (REGION - ohci::DMA_BYTES) & !0xFFF;

// Registers (7.1-7.4) and descriptor bits (4.2, 4.3.1).
const REVISION: usize = 0x00; const CONTROL: usize = 0x04; const COMMAND: usize = 0x08; const STATUS: usize = 0x0C; const ENABLE: usize = 0x10;
const DISABLE: usize = 0x14; const HCCA: usize = 0x18; const PERIOD_CURRENT: usize = 0x1C; const CONTROL_HEAD: usize = 0x20; const CONTROL_CURRENT: usize = 0x24;
const BULK_HEAD: usize = 0x28; const BULK_CURRENT: usize = 0x2C; const DONE_HEAD: usize = 0x30; const FM_INTERVAL: usize = 0x34; const FM_REMAINING: usize = 0x38;
const FM_NUMBER: usize = 0x3C; const PERIODIC_START: usize = 0x40; const LS_THRESHOLD: usize = 0x44; const RH_A: usize = 0x48; const RH_B: usize = 0x4C;
const RH_STATUS: usize = 0x50; const RH_PORT: usize = 0x54;
const PLE: u32 = 1 << 2; const IE: u32 = 1 << 3; const CLE: u32 = 1 << 4; const BLE: u32 = 1 << 5; const HCFS: u32 = 3 << 6;
const RESET: u32 = 0; const RESUME: u32 = 1 << 6; const OPERATIONAL: u32 = 2 << 6; const SUSPEND: u32 = 3 << 6; const IR: u32 = 1 << 8;
const HCR: u32 = 1; const CLF: u32 = 2; const BLF: u32 = 4; const OCR: u32 = 8;
const SF: u32 = 4; const UE: u32 = 0x10;
const SKIP: u32 = 1 << 14; const LOW: u32 = 1 << 13; const FORMAT: u32 = 1 << 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speed { Full, Low }

enum In { Data(Vec<u8>, bool), Nak, Stall }
enum Out { Ack, Nak, Stall }

// A request on endpoint 0: its setup packet, what an IN request answers (None: a stall), what an OUT one brought.
struct Control { setup: [u8; 8], answer: Option<Vec<u8>>, sent: usize, received: Vec<u8> }

/// A device: descriptors, address and configuration, each endpoint's data toggle (true: DATA1), what its interrupt
/// endpoint reports, what its bulk IN endpoint has and its bulk OUT one got, and the endpoints it stalls.
struct Device {
    speed: Speed, descriptor: Vec<u8>, config: Vec<u8>, packets: HashMap<u8, usize>,
    address: u8, configured: u8, control: Option<Control>, toggles: HashMap<u8, bool>,
    reports: VecDeque<Vec<u8>>, report_sent: usize, bulk_in: VecDeque<u8>, bulk_out: Vec<u8>, stalled: HashSet<u8>, nak_all: bool, nak_control: bool,
    requests: Vec<[u8; 8]>, resets: u32, wrong: Vec<String>,
}

impl Device {
    fn new(speed: Speed, ep0: u8, vendor: u16, product: u16, interface: [u8; 3], endpoints: &[(u8, u8, u16, u8)]) -> Self {
        let descriptor = vec![18, 1, 0x10, 0x01, 0, 0, 0, ep0, vendor as u8, (vendor >> 8) as u8, product as u8, (product >> 8) as u8, 0, 1, 0, 0, 0, 1];
        let mut config = vec![9, 2, 0, 0, 1, 1, 0, 0x80, 50, 9, 4, 0, 0, endpoints.len() as u8, interface[0], interface[1], interface[2], 0];
        let mut packets = HashMap::from([(0u8, ep0 as usize), (0x80u8, ep0 as usize)]);
        for &(address, attributes, packet, interval) in endpoints {
            config.extend_from_slice(&[7, 5, address, attributes, packet as u8, (packet >> 8) as u8, interval]);
            packets.insert(address, packet as usize);
        }
        let total = config.len() as u16;
        config[2..4].copy_from_slice(&total.to_le_bytes());
        Self { speed, descriptor, config, packets, address: 0, configured: 0, control: None, toggles: HashMap::new(), reports: VecDeque::new(),
            report_sent: 0, bulk_in: VecDeque::new(), bulk_out: Vec::new(), stalled: HashSet::new(), nak_all: false, nak_control: false, requests: Vec::new(), resets: 0, wrong: Vec::new() }
    }
    // A HID boot keyboard; a mouse whose reports are shorter than its packets; a full-speed stick of 64-byte packets.
    fn keyboard(speed: Speed) -> Self { Self::new(speed, 8, 0x046D, 0xC534, [3, 1, 1], &[(0x81, 3, 8, 8)]) }
    fn mouse() -> Self { Self::new(Speed::Low, 8, 0x046D, 0xC077, [3, 1, 2], &[(0x81, 3, 8, 10)]) }
    fn stick() -> Self { Self::new(Speed::Full, 64, 0x0781, 0x5567, [8, 6, 0x50], &[(0x81, 2, 64, 0), (0x02, 2, 64, 0)]) }
    // A WCH CH340 USB-serial converter, as usb_serial claims it: bulk IN and OUT of 32 bytes, an interrupt IN.
    fn converter() -> Self { Self::new(Speed::Full, 8, 0x1A86, 0x7523, [0xFF, 1, 2], &[(0x82, 2, 32, 0), (0x02, 2, 32, 0), (0x81, 3, 8, 1)]) }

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
            _ => {}
        }
    }
    // An IN token: up to the device's own packet size, whatever the host's ED says (more is the host's babble).
    fn input(&mut self, endpoint: u8) -> In {
        let address = endpoint | 0x80;
        let packet = self.packets.get(&address).copied().unwrap_or(0);
        if endpoint == 0 {
            let toggle = self.toggle(0x80);
            let Some(input) = self.control.as_ref().map(|c| c.setup[0] & 0x80 != 0) else { return In::Stall };
            if input {
                if self.nak_control { return In::Nak; }
                let c = self.control.as_mut().unwrap();
                let Some(answer) = c.answer.as_ref() else { return In::Stall };
                let n = (answer.len() - c.sent).min(packet);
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
        if self.nak_all { return In::Nak; }
        let toggle = self.toggle(address);
        // A report longer than a packet goes a packet at a time; its last packet is short.
        let data = if self.config_has(address, 3) {
            let Some(report) = self.reports.front() else { return In::Nak };
            let n = (report.len() - self.report_sent).min(packet);
            let data = report[self.report_sent..self.report_sent + n].to_vec();
            self.report_sent += n;
            if self.report_sent == report.len() { self.reports.pop_front(); self.report_sent = 0; }
            data
        } else {
            if self.bulk_in.is_empty() { return In::Nak; }
            let n = self.bulk_in.len().min(packet);
            self.bulk_in.drain(..n).collect()
        };
        self.flip(address);
        In::Data(data, toggle)
    }
    fn output(&mut self, endpoint: u8, data: &[u8], toggle: bool) -> Out {
        if endpoint == 0 && self.control.is_none() { return Out::Stall; }
        if toggle != self.toggle(endpoint) { self.wrong.push(format!("endpoint {:02X}: an OUT packet with DATA{}, DATA{} expected", endpoint, toggle as u8, !toggle as u8)); return Out::Ack; }
        if endpoint == 0 {
            let input = self.control.as_ref().unwrap().setup[0] & 0x80 != 0;
            self.flip(0);
            if input { if !data.is_empty() { self.wrong.push("data in an IN request's status stage".into()); } self.complete(); return Out::Ack; }
            self.control.as_mut().unwrap().received.extend_from_slice(data);
            return Out::Ack;
        }
        if self.stalled.contains(&endpoint) { return Out::Stall; }
        if self.nak_all { return Out::Nak; }
        if data.len() > self.packets.get(&endpoint).copied().unwrap_or(0) { self.wrong.push(format!("endpoint {:02X}: a packet of {} bytes", endpoint, data.len())); }
        self.bulk_out.extend_from_slice(data);
        self.flip(endpoint);
        Out::Ack
    }
    fn config_has(&self, address: u8, kind: u8) -> bool { self.config.windows(4).any(|w| w[0] == 7 && w[1] == 5 && w[2] == address && w[3] & 3 == kind) }
}

#[derive(Default)]
struct Port { device: Option<Device>, powered: bool, enabled: bool, resetting: u32, csc: bool, pesc: bool, prsc: bool, resets: u32 }
impl Port { fn connected(&self, always_powered: bool) -> bool { self.device.is_some() && (self.powered || always_powered) } }

// What one transaction did with a TD.
enum Step { Retired, Again, Wait }

/// The controller: its registers, its root hub's ports (each powered on its own, or always, NPS), the region it reaches,
/// the done queue's links it still owes, the time, transient errors to inject, and what the driver did wrong.
struct Model {
    mem: *mut u8, len: usize, base: u64, ports: Vec<Port>, nps: bool, ppcm: u32, reset_since_firmware: bool, on_lists: [(bool, Vec<u32>); 3],
    control: u32, command: u32, status: u32, enable: u32, hcca: u32, control_head: u32, control_current: u32, bulk_head: u32, bulk_current: u32,
    fm_interval: u32, fm_number: u32, periodic_start: u32, ls_threshold: u32, smm: bool,
    now: u64, reset_at: Option<u64>, done: u32, links: Vec<(u32, u32)>, started: HashSet<u32>, lose: u32, lists_off: u32, wrong: Vec<String>,
    // A device pulled out at this time, from this port; and a controller that never ends a TD to a device that is gone, as
    // QEMU's (211-DRV-0021).
    pull: Option<(u64, usize)>, silent: bool,
}

impl Model {
    fn new(ports: usize, nps: bool, base: u64, len: usize) -> (Self, dev::Dma) {
        let memory: &'static mut [u32] = Box::leak(vec![0u32; len / 4].into_boxed_slice());
        let at = memory.as_mut_ptr() as *mut u8;
        // As the boards' U-Boot left it: running, its own HCCA, the periodic and isochronous lists on.
        // Port 1 powered by the hub's one switch, the others each by its own (PortPowerControlMask).
        let model = Self { mem: at, len, base, ports: (0..ports).map(|_| Port::default()).collect(), nps, ppcm: ((2u32 << ports) - 1) & !3, reset_since_firmware: false, on_lists: Default::default(),
            control: OPERATIONAL | PLE | IE | 3, command: 0, status: 0, enable: 0, hcca: 0, control_head: 0, control_current: 0, bulk_head: 0, bulk_current: 0,
            fm_interval: 0x2778_2EDF, fm_number: 0, periodic_start: 0x2A2F, ls_threshold: 0x628, smm: false,
            now: 0, reset_at: None, done: 0, links: Vec::new(), started: HashSet::new(), lose: 0, lists_off: 0, wrong: Vec::new(), pull: None, silent: false };
        (model, dev::Dma { at, len, physical: base })
    }
    fn running(&self) -> bool { self.control & HCFS == OPERATIONAL }

    // The region by physical address, as the controller reaches it; outside it, an unrecoverable error.
    fn offset(&mut self, physical: u32) -> Option<usize> {
        match (physical as u64).checked_sub(self.base).map(|o| o as usize).filter(|&o| o + 4 <= self.len) {
            Some(o) => Some(o),
            None => { self.wrong.push(format!("the controller reached {:#X}, outside the DMA region", physical)); self.status |= UE; None }
        }
    }
    fn rd(&mut self, physical: u32) -> u32 { self.offset(physical).map_or(0, |o| unsafe { (self.mem.add(o) as *const u32).read_volatile() }) }
    fn wr(&mut self, physical: u32, value: u32) { if let Some(o) = self.offset(physical) { unsafe { (self.mem.add(o) as *mut u32).write_volatile(value) } } }
    fn byte(&mut self, physical: u32) -> &mut u8 { let o = self.offset(physical & !3).unwrap_or(0) + (physical & 3) as usize; unsafe { &mut *self.mem.add(o) } }

    fn hard_reset(&mut self) {
        self.control = SUSPEND; self.command = 0; self.status = 0; self.enable = 0; self.hcca = 0; self.control_head = 0; self.control_current = 0;
        self.bulk_head = 0; self.bulk_current = 0; self.fm_interval = 0x2EDF; self.fm_number = 0; self.periodic_start = 0; self.ls_threshold = 0x628;
        self.reset_at = Some(self.now); self.reset_since_firmware = true;
    }

    fn read(&mut self, offset: usize) -> u32 {
        let Some(r) = offset.checked_sub(AT) else { return 0 };
        match r {
            REVISION => 0x10,
            CONTROL => self.control | (self.smm as u32) << 8,
            COMMAND => self.command,
            STATUS => self.status,
            ENABLE | DISABLE => self.enable,
            HCCA => self.hcca,
            CONTROL_HEAD => self.control_head, CONTROL_CURRENT => self.control_current,
            BULK_HEAD => self.bulk_head, BULK_CURRENT => self.bulk_current,
            FM_INTERVAL => self.fm_interval, FM_NUMBER => self.fm_number,
            PERIODIC_START => self.periodic_start, LS_THRESHOLD => self.ls_threshold,
            // NDP, power switched per port (PSM) unless always powered (NPS), POTPGT 2 ms.
            RH_A => self.ports.len() as u32 | (if self.nps { 1 << 9 } else { 1 << 8 }) | 1 << 24,
            RH_B => self.ppcm << 16,
            RH_STATUS => 0,
            p if (RH_PORT..RH_PORT + 4 * self.ports.len()).contains(&p) => self.port_status((p - RH_PORT) / 4),
            _ => 0,
        }
    }
    fn port_status(&self, i: usize) -> u32 {
        let p = &self.ports[i];
        let connected = p.connected(self.nps);
        let low = connected && p.device.as_ref().is_some_and(|d| d.speed == Speed::Low);
        connected as u32 | (p.enabled as u32) << 1 | ((p.resetting > 0) as u32) << 4 | ((p.powered || self.nps) as u32) << 8 | (low as u32) << 9
            | (p.csc as u32) << 16 | (p.pesc as u32) << 17 | (p.prsc as u32) << 20
    }
    fn write(&mut self, offset: usize, value: u32) {
        let Some(r) = offset.checked_sub(AT) else { self.wrong.push(format!("a write at {:#X}, before the controller", offset)); return };
        match r {
            CONTROL => {
                if value & HCFS == OPERATIONAL && !self.running() {
                    if let Some(at) = self.reset_at.take() { if self.now - at > 2 { self.wrong.push(format!("operational {} ms after the reset, not within 2", self.now - at)); } }
                    // Taken from the firmware, the controller is reset by the HCD before it runs (5.1.1.4).
                    if !self.reset_since_firmware { self.wrong.push("operational without a software reset after the firmware".into()); }
                    if self.hcca == 0 || self.hcca & 0xFF != 0 { self.wrong.push(format!("operational with HcHCCA {:#X}", self.hcca)); }
                    if self.fm_interval >> 16 & 0x7FFF == 0 { self.wrong.push("operational with no FSLargestDataPacket".into()); }
                }
                self.control = value & !IR;
            }
            COMMAND => {
                if value & HCR != 0 { self.hard_reset(); return; }
                if value & OCR != 0 && self.smm { self.smm = false; self.control = RESET; }
                self.command |= value & (CLF | BLF);
            }
            STATUS => self.status &= !value,
            ENABLE => self.enable |= value,
            DISABLE => self.enable &= !value,
            HCCA => { if value & 0xFF != 0 { self.wrong.push(format!("HcHCCA {:#X} not 256-byte aligned", value)); } self.hcca = value; }
            CONTROL_HEAD => self.control_head = value,
            BULK_HEAD => self.bulk_head = value,
            CONTROL_CURRENT => { if self.control & CLE != 0 && self.running() { self.wrong.push("HcControlCurrentED written with the control list on".into()); } self.control_current = value; }
            BULK_CURRENT => { if self.control & BLE != 0 && self.running() { self.wrong.push("HcBulkCurrentED written with the bulk list on".into()); } self.bulk_current = value; }
            FM_INTERVAL => {
                if value & 0x3FFF != self.fm_interval & 0x3FFF && value >> 31 == self.fm_interval >> 31 { self.wrong.push("FrameInterval loaded without FIT toggled".into()); }
                self.fm_interval = value;
            }
            PERIODIC_START => self.periodic_start = value & 0x3FFF,
            LS_THRESHOLD => self.ls_threshold = value & 0xFFF,
            RH_STATUS => { if value & 1 << 16 != 0 { let ppcm = self.ppcm; for i in (0..self.ports.len()).filter(|&i| ppcm & 2 << i == 0) { self.power(i); } } if value & 1 != 0 { self.wrong.push("ClearGlobalPower".into()); } }
            p if (RH_PORT..RH_PORT + 4 * self.ports.len()).contains(&p) => self.write_port((p - RH_PORT) / 4, value),
            o => self.wrong.push(format!("a write to register {:#X}", o)),
        }
    }
    fn power(&mut self, i: usize) {
        let p = &mut self.ports[i];
        if !p.powered && p.device.is_some() { p.csc = true; }
        p.powered = true;
    }
    // A port's write is actions (7.4.4): a read status written back would clear its enable (bit 0) or suspend it (bit 2).
    fn write_port(&mut self, i: usize, value: u32) {
        let nps = self.nps;
        if value & 1 != 0 { self.wrong.push(format!("port {}: ClearPortEnable written (a status written back?)", i + 1)); self.ports[i].enabled = false; }
        if value & 4 != 0 { self.wrong.push(format!("port {}: SetPortSuspend written", i + 1)); }
        if value & 0x200 != 0 { self.wrong.push(format!("port {}: ClearPortPower written", i + 1)); self.ports[i].powered = false; }
        if value & 0x100 != 0 && self.ppcm & 2 << i != 0 { self.power(i); }
        let p = &mut self.ports[i];
        if value & 2 != 0 && p.connected(nps) { p.enabled = true; }
        if value & 0x10 != 0 {
            if p.connected(nps) { p.resetting = 10; p.enabled = false; p.resets += 1; if let Some(d) = p.device.as_mut() { d.bus_reset(); } } else { p.csc = true; }
        }
        if value & 1 << 16 != 0 { p.csc = false; }
        if value & 1 << 17 != 0 { p.pesc = false; }
        if value & 1 << 20 != 0 { p.prsc = false; }
    }

    fn plug(&mut self, port: usize, device: Device) { let p = &mut self.ports[port - 1]; p.device = Some(device); p.csc = true; }
    fn unplug(&mut self, port: usize) -> Option<Device> { let p = &mut self.ports[port - 1]; p.csc = true; if p.enabled { p.pesc = true; } p.enabled = false; p.device.take() }

    // One frame (6.3): the done queue's owed links, the frame number into the HCCA, then the periodic list for it and
    // the control and bulk lists while they are filled.
    fn frame(&mut self) {
        self.now += 1;
        if let Some((_, port)) = self.pull.filter(|p| p.0 <= self.now) { self.pull = None; self.unplug(port); }
        for p in &mut self.ports {
            if p.resetting > 0 { p.resetting -= 1; if p.resetting == 0 { p.prsc = true; p.enabled = p.device.is_some(); } }
        }
        if !self.running() { return; }
        for (td, next) in std::mem::take(&mut self.links) { self.wr(td + 8, next); }
        self.fm_number = (self.fm_number + 1) & 0xFFFF;
        let hcca = self.hcca;
        self.wr(hcca + 0x80, self.fm_number);
        self.status |= SF;
        if self.control & (CLE | BLE) == 0 { self.lists_off += 1; }
        // A list's current ED must be on that list while it runs.
        for (on, head, current, name) in [(CLE, self.control_head, self.control_current, "control"), (BLE, self.bulk_head, self.bulk_current, "bulk")] {
            if self.control & on != 0 && current != 0 && !self.list(head).contains(&current) { self.wrong.push(format!("Hc{}CurrentED {:#X} is no longer on the {} list", if on == CLE { "Control" } else { "Bulk" }, current, name)); }
        }
        // An ED gone from a list that ran in the frame before must have been skipped first (5.2.7.1.2).
        let heads = [(CLE, self.control_head), (BLE, self.bulk_head), (PLE, self.rd(hcca))];
        for (k, &(on, head)) in heads.iter().enumerate() {
            let now = self.walk(head);
            let (ran, before) = std::mem::replace(&mut self.on_lists[k], (self.control & on != 0, now.clone()));
            for ed in before.into_iter().filter(|ed| ran && !now.contains(ed)) { if self.rd(ed) & SKIP == 0 { self.wrong.push(format!("ED {:#X} taken off a running list without its sKip bit", ed)); } }
        }
        if self.control & PLE != 0 {
            let start = self.rd(hcca + (self.fm_number % 32) * 4);
            for ed in self.walk(start) { self.endpoint(ed, true); }
        }
        for (on, filled) in [(CLE, CLF), (BLE, BLF)] {
            if self.control & on == 0 || self.command & filled == 0 { continue; }
            self.command &= !filled;
            let head = if on == CLE { self.control_head } else { self.bulk_head };
            let mut busy = 0;
            for ed in self.walk(head) { if self.endpoint(ed, false) { busy = ed; } }
            if busy != 0 { self.command |= filled; }
            // Where the controller stopped: it takes up there in the next frame.
            if on == CLE { self.control_current = busy; } else { self.bulk_current = busy; }
        }
    }
    // The EDs of a list from `head`, by their NextED, until 0; a loop is the driver's fault.
    fn walk(&mut self, head: u32) -> Vec<u32> {
        let (mut at, mut out) = (head & !0xF, Vec::new());
        while at != 0 {
            if out.contains(&at) { self.wrong.push(format!("a list loops at ED {:#X}", at)); break; }
            out.push(at);
            at = self.rd(at + 12) & !0xF;
        }
        out
    }
    fn list(&mut self, head: u32) -> Vec<u32> { self.walk(head) }
    // The EDs each list reaches: (address, endpoint, word 0) of each; the periodic one in frame `frame`.
    fn eds(&mut self, head: u32) -> Vec<(u32, u32, u32)> {
        let mut out = Vec::new();
        for ed in self.walk(head) { let w = self.rd(ed); if w & SKIP == 0 { out.push((ed, w & 0x7F, w >> 7 & 0xF)); } }
        out
    }
    fn periodic(&mut self, frame: u32) -> Vec<(u32, u32, u32)> { let start = self.rd(self.hcca + frame * 4); self.eds(start) }

    // An ED's turn: nothing when skipped, halted or empty; else its TDs, one transaction on the periodic list, on the
    // others until a NAK, the queue's end or the frame's share (19 full-speed packets). True: it had a TD.
    fn endpoint(&mut self, ed: u32, periodic: bool) -> bool {
        let word = self.rd(ed);
        if word & SKIP != 0 { return false; }
        if word & FORMAT != 0 { self.wrong.push(format!("ED {:#X}: the isochronous format", ed)); return false; }
        let mut had = false;
        for _ in 0..if periodic { 1 } else { 19 } {
            let head = self.rd(ed + 8);
            if head & 1 != 0 || head & !0xF == self.rd(ed + 4) & !0xF { break; }
            had = true;
            match self.transaction(ed, head & !0xF) { Step::Again | Step::Retired => {} Step::Wait => break }
            if periodic { break; }
        }
        had
    }
    // The device at `address` on an enabled root port.
    fn device_at(&mut self, address: u8) -> Option<&mut Device> {
        let nps = self.nps;
        self.ports.iter_mut().filter(|p| p.enabled && p.connected(nps)).filter_map(|p| p.device.as_mut()).find(|d| d.address == address)
    }
    // The physical address `n` bytes into a TD's buffer: past the first page's end, BufferEnd's page (4.3.1.3.1).
    fn at(cbp: u32, be: u32, n: u32) -> u32 { let a = cbp + n; if (cbp & !0xFFF) != (a & !0xFFF) { (be & !0xFFF) | (a & 0xFFF) } else { a } }

    // One packet of TD `td` on ED `ed` (4.3.1.3): the token, the data and the handshake, then the TD written back, or
    // retired into the done queue with the ED's head moved past it (halted on an error).
    fn transaction(&mut self, ed: u32, td: u32) -> Step {
        let (word, info) = (self.rd(td), self.rd(ed));
        let (cbp, be) = (self.rd(td + 4), self.rd(td + 12));
        let (address, endpoint, direction, low, packet) = ((info & 0x7F) as u8, (info >> 7 & 0xF) as u8, info >> 11 & 3, info & LOW != 0, (info >> 16 & 0x7FF) as usize);
        let pid = if direction == 0 || direction == 3 { word >> 19 & 3 } else { direction };
        let head = self.rd(ed + 8);
        let toggle = if word & 1 << 25 != 0 { word >> 24 & 1 != 0 } else { head & 2 != 0 };
        let remaining = if cbp == 0 { 0 } else { (be.wrapping_sub(cbp) as usize).wrapping_add(1) };
        if cbp != 0 && ((be & !0xFFF).wrapping_sub(cbp & !0xFFF) > 0x1000 || be < cbp) { self.wrong.push(format!("TD {:#X}: a buffer {:#X}..{:#X} past two pages", td, cbp, be)); }
        // A TD the driver queued is NotAccessed until the controller begins it.
        if self.started.insert(td) && word >> 28 < 0xE { self.wrong.push(format!("TD {:#X} queued with condition code {} (not NotAccessed)", td, word >> 28)); }
        let Some(speed) = self.device_at(address).map(|d| d.speed) else { return if self.silent { Step::Wait } else { self.error(ed, td, word, 5) } };
        if (speed == Speed::Low) != low { self.wrong.push(format!("ED {:#X}: speed bit {} for a {:?}-speed device", ed, low as u8, speed)); }
        if self.lose > 0 { self.lose -= 1; return self.error(ed, td, word, 1); }
        match pid {
            0 => {
                let mut setup = [0u8; 8];
                for (k, b) in setup.iter_mut().enumerate() { *b = *self.byte(Self::at(cbp, be, k as u32)); }
                if remaining != 8 { self.wrong.push(format!("a setup TD of {} bytes", remaining)); }
                if toggle { self.wrong.push("a setup packet with DATA1".into()); }
                self.device_at(address).unwrap().setup(setup);
                self.retire(ed, td, word, 0, 0, true, false)
            }
            2 => match self.device_at(address).unwrap().input(endpoint) {
                In::Nak => Step::Wait,
                In::Stall => self.retire(ed, td, word, 4, cbp, toggle, true),
                In::Data(data, sent) => {
                    if data.len() > packet || data.len() > remaining { return self.retire(ed, td, word, 8, cbp, toggle, true); }
                    if sent != toggle { self.wrong.push(format!("ED {:#X}: an IN packet with DATA{} where DATA{} was expected", ed, sent as u8, toggle as u8)); }
                    for (k, &b) in data.iter().enumerate() { let a = Self::at(cbp, be, k as u32); *self.byte(a) = b; }
                    let left = remaining - data.len();
                    let next = if left == 0 { 0 } else { Self::at(cbp, be, data.len() as u32) };
                    if left == 0 { return self.retire(ed, td, word, 0, 0, !toggle, false); }
                    if data.len() < packet {
                        // A short packet: the TD ends, an error unless rounding allows it.
                        return if word & 1 << 18 != 0 { self.retire(ed, td, word, 0, next, !toggle, false) } else { self.retire(ed, td, word, 9, next, !toggle, true) };
                    }
                    self.write_back(td, word, next, !toggle);
                    Step::Again
                }
            },
            1 => {
                let n = remaining.min(packet);
                let data: Vec<u8> = (0..n).map(|k| *self.byte(Self::at(cbp, be, k as u32))).collect();
                match self.device_at(address).unwrap().output(endpoint, &data, toggle) {
                    Out::Nak => Step::Wait,
                    Out::Stall => self.retire(ed, td, word, 4, cbp, toggle, true),
                    Out::Ack => {
                        if n == remaining { return self.retire(ed, td, word, 0, 0, !toggle, false); }
                        let next = Self::at(cbp, be, n as u32);
                        self.write_back(td, word, next, !toggle);
                        Step::Again
                    }
                }
            }
            _ => { self.wrong.push(format!("TD {:#X}: PID code 3", td)); self.retire(ed, td, word, 6, cbp, toggle, true) }
        }
    }
    // The TD's progress: its buffer pointer and toggle, its error count and code cleared (not retired: no code says so).
    fn write_back(&mut self, td: u32, word: u32, cbp: u32, toggle: bool) {
        self.wr(td, word & !(0xF << 28 | 3 << 26 | 3 << 24) | (2 | toggle as u32) << 24);
        self.wr(td + 4, cbp);
    }
    // A transmission error (4.3.1.3.3): counted in the TD, which stays queued with the code written, until the third.
    fn error(&mut self, ed: u32, td: u32, word: u32, cc: u32) -> Step {
        let count = (word >> 26 & 3) + 1;
        let toggle = if word & 1 << 25 != 0 { word >> 24 & 1 != 0 } else { self.rd(ed + 8) & 2 != 0 };
        if count >= 3 { let cbp = self.rd(td + 4); return self.retire(ed, td, word, cc, cbp, toggle, true); }
        self.wr(td, word & !(0xF << 28 | 3 << 26) | cc << 28 | count << 26);
        Step::Wait
    }
    // The TD retired: its code, buffer pointer and toggle written, the ED's head moved to its NextTD with the toggle
    // carried (and halted on an error), and the TD owed a link into the done queue in the next frame.
    fn retire(&mut self, ed: u32, td: u32, word: u32, cc: u32, cbp: u32, toggle: bool, halt: bool) -> Step {
        self.wr(td, word & !(0xF << 28 | 3 << 26 | 3 << 24) | cc << 28 | (2 | toggle as u32) << 24);
        self.wr(td + 4, cbp);
        let next = self.rd(td + 8) & !0xF;
        self.wr(ed + 8, next | (toggle as u32) << 1 | halt as u32);
        self.links.push((td, self.done));
        self.done = td;
        self.started.remove(&td);
        Step::Retired
    }
}

// A controller of `ports` root ports, its window and region as main.rs hands them over for an Allwinner EHCI's OHCI.
fn controller(ports: usize, nps: bool, base: u64, smm: bool) -> Result<ohci::Ohci, &'static str> {
    LOG.with(|l| l.borrow_mut().clear());
    let (mut model, dma) = Model::new(ports, nps, base, REGION);
    model.smm = smm;
    MODEL.with(|m| *m.borrow_mut() = Some(model));
    ohci::Ohci::init(dev::Mmio, AT, dma, FROM)
}
fn bus(ports: usize) -> ohci::Bus { ohci::Bus::new(controller(ports, false, BASE, false).expect("the controller starts"), 0) }
// A bus with `device` on port 1, set up.
fn bus_with(ports: usize, device: Device) -> ohci::Bus { let mut bus = bus(ports); plug(1, device); bus.scan(); bus }
fn plug(port: usize, device: Device) { with(|m| m.plug(port, device)) }
fn unplug(port: usize) -> Option<Device> { with(|m| m.unplug(port)) }
fn on_port<R>(port: usize, f: impl FnOnce(&mut Device) -> R) -> R { with(|m| f(m.ports[port - 1].device.as_mut().expect("a device on the port"))) }
// Nothing done against the specification, by the driver or to a device.
fn nothing_wrong() {
    let wrong = with(|m| { let mut w = m.wrong.clone(); for p in &m.ports { if let Some(d) = &p.device { w.extend(d.wrong.iter().cloned()); } } w });
    assert!(wrong.is_empty(), "{:#?}", wrong);
}
fn index_of(bus: &ohci::Bus, address: u8) -> usize { (0..16).find(|&i| bus.devices[i].is_some() && bus.address_of(i) == address).expect("the device is set up") }
fn requests(port: usize) -> Vec<(u8, u8, u16, u16)> { on_port(port, |d| d.requests.iter().map(|s| (s[0], s[1], u16::from_le_bytes([s[2], s[3]]), u16::from_le_bytes([s[6], s[7]]))).collect()) }
// The EDs (address, endpoint) the control, bulk and periodic lists hold, skipped heads left out.
fn lists() -> (Vec<(u32, u32)>, Vec<(u32, u32)>, Vec<(u32, u32)>) {
    with(|m| {
        let (c, b) = (m.control_head, m.bulk_head);
        let pick = |v: Vec<(u32, u32, u32)>| v.into_iter().map(|e| (e.1, e.2)).collect::<Vec<_>>();
        (pick(m.eds(c)), pick(m.eds(b)), pick(m.periodic(0)))
    })
}

#[test]
fn the_controller_is_taken_from_the_firmware_and_runs() {
    let bus = bus(1);
    let (control, hcca, fm, start, table, frame_before) = with(|m| {
        let table: Vec<u32> = (0..32).map(|i| m.rd(m.hcca + i * 4)).collect();
        (m.control, m.hcca, m.fm_interval, m.periodic_start, table, m.fm_number)
    });
    // Operational with the periodic, control and bulk lists on and the 4:1 ratio; the isochronous list U-Boot left on, off.
    assert_eq!(control, OPERATIONAL | PLE | CLE | BLE | 3);
    // The HCCA in the area main.rs lent, page aligned; every interrupt list names one skipped head that ends the list.
    assert_eq!(hcca as u64, BASE + FROM as u64);
    assert!(table.iter().all(|&e| e == table[0] && e != 0), "{:X?}", table);
    assert_eq!(with(|m| (m.rd(table[0]) & SKIP, m.rd(table[0] + 12))), (SKIP, 0));
    // The frame: FI 11999 as the firmware had it, the largest data packet 10104 bit times, FIT toggled; the periodic
    // start at 90 %.
    assert_eq!((fm & 0x3FFF, fm >> 16 & 0x7FFF, fm >> 31), (11_999, 10_104, 1));
    assert_eq!(start, 10_799);
    // The port powered, interrupts off (polled), the frame number counting into the HCCA.
    assert!(with(|m| m.ports[0].powered && m.enable == 0));
    run(5);
    assert_eq!(with(|m| (m.fm_number - frame_before, m.rd(m.hcca + 0x80))), (5, frame_before + 5));
    assert!(said("[USB] OHCI 0: REVISION 10, 1 PORTS"), "{:#?}", logged());
    assert_eq!(bus.hc.ports, 1);
    nothing_wrong();
}

#[test]
fn an_smm_driver_gives_the_controller_up() {
    let hc = controller(2, true, BASE, true).expect("taken over by the ownership change request");
    assert_eq!(hc.ports, 2);
    assert!(with(|m| !m.smm && m.running()));
    nothing_wrong();
}

#[test]
fn a_keyboard_is_set_up_and_its_reports_come_in_order() {
    let mut bus = bus(1);
    plug(1, Device::keyboard(Speed::Full));
    bus.scan();
    assert!(said("[USB] OHCI 0 PORT 1: CONNECTED") && said("[USB] OHCI 0 046D:C534 ADDRESS 1 (FULL SPEED), 1 INTERFACES"), "{:#?}", logged());
    assert_eq!(on_port(1, |d| (d.address, d.configured, d.resets)), (1, 1, 1));
    assert_eq!(requests(1), vec![(0x80, 6, 0x0100, 8), (0x00, 5, 1, 0), (0x80, 6, 0x0100, 18), (0x80, 6, 0x0200, 9), (0x80, 6, 0x0200, 25), (0x00, 9, 1, 0)]);
    // Endpoint 0 at address 1 on the control list (address 0's gone), the interrupt endpoint in every frame's list.
    let (control, bulk, periodic) = lists();
    assert_eq!((control, bulk, periodic), (vec![(1, 0)], vec![], vec![(1, 1)]));
    assert!(with(|m| (0..32).all(|f| m.periodic(f).len() == 1)));
    // Twelve reports while nothing collects them: eight TDs take eight, the device keeps the rest (NAK), and all
    // twelve come in order, none twice, across TDs freed and queued again.
    let index = index_of(&bus, 1);
    let ed = bus.pipe_of(index, 0x81).expect("an ED for the interrupt endpoint");
    assert!(bus.hc.arm(ed, 8, None));
    let armed = bus.hc.armed(ed).unwrap();
    on_port(1, |d| for k in 0..12u8 { d.reports.push_back(vec![0, 0, 4 + k, 0, 0, 0, 0, 0]); });
    run(30);
    bus.hc.pump();
    let mut got = Vec::new();
    assert_eq!(bus.hc.take_reports(armed, |r| got.push(r[2])), Ok(8));
    assert_eq!(on_port(1, |d| d.reports.len()), 4);
    run(30);
    bus.hc.pump();
    assert_eq!(bus.hc.take_reports(armed, |r| got.push(r[2])), Ok(4));
    assert_eq!(got, (4..16).collect::<Vec<u8>>());
    assert!(said("FIRST REPORT (8 BYTES)"));
    // Many more, a few at a time, as the loop collects them: a hundred rounds of TDs through the ring.
    for round in 0..100u8 {
        on_port(1, |d| for k in 0..3u8 { d.reports.push_back(vec![round, k, 0, 0, 0, 0, 0, 0]); });
        run(4); bus.hc.pump();
        let mut these = Vec::new();
        assert_eq!(bus.hc.take_reports(armed, |r| these.push((r[0], r[1]))), Ok(3), "round {}", round);
        assert_eq!(these, vec![(round, 0), (round, 1), (round, 2)]);
    }
    run(30); bus.hc.pump();
    assert_eq!(bus.hc.take_reports(armed, |_| ()), Ok(0));
    // A class request with a data stage OUT (the lights' SET_REPORT): the byte reaches the device.
    bus.hc.small(1)[0] = 2;
    assert_eq!(bus.control(index, 0x21, 0x09, 0x0200, 0, 1), Ok(1));
    assert_eq!(on_port(1, |d| (d.requests.last().copied(), d.control.is_none())), (Some([0x21, 0x09, 0, 2, 0, 0, 1, 0]), true));
    nothing_wrong();
    // Unplugged: the device goes, both its EDs off their lists, the control list stopped for a frame meanwhile.
    let off = with(|m| m.lists_off);
    unplug(1);
    bus.scan();
    assert!(said("[USB] OHCI 0 PORT 1: DISCONNECTED") && said("[USB] OHCI 0 DEVICE 1 GONE"), "{:#?}", logged());
    assert_eq!(lists(), (vec![], vec![], vec![]));
    assert!(with(|m| m.lists_off) > off);
    run(20);
    nothing_wrong();
    // Plugged in again, it is set up again at the address it left.
    plug(1, Device::keyboard(Speed::Full));
    bus.scan();
    assert_eq!(on_port(1, |d| (d.address, d.configured)), (1, 1));
    nothing_wrong();
}

// 000-DRV-0177: a polled endpoint that failed is polled again once its interface is claimed anew, as on xHCI (213-DRV-0131).
#[test]
fn a_polled_endpoint_that_failed_is_polled_again_for_its_next_owner() {
    for before in 0..3u8 {
        for stall in [false, true] {
            let mut bus = bus(1);
            plug_one(Device::keyboard(Speed::Full));
            bus.scan();
            let index = index_of(&bus, 1);
            let pipe = bus.pipe_of(index, 0x81).unwrap();
            assert!(bus.hc.arm(pipe, 8, None));
            let armed = bus.hc.armed(pipe).unwrap();
            let press = |keys: std::ops::Range<u8>| on_first(|d| for k in keys { d.reports.push_back(vec![0, 0, k, 0, 0, 0, 0, 0]); });
            let collect = |bus: &mut ohci::Bus| { let mut got = Vec::new(); for _ in 0..8 { run(4); bus.hc.pump(); if bus.hc.take_reports(armed, |r| got.push(r[2])).is_err() { return (got, false); } } (got, true) };
            // Nothing failed: nothing is done and nothing said, though a claim asks.
            bus.revive(index, 0x81);
            press(0..before);
            assert_eq!(collect(&mut bus), ((0..before).collect(), true));
            assert!(!said("POLLED AGAIN"));
            if stall { on_first(|d| { d.stalled.insert(0x81); }); } else { with(|m| m.lose = 3); }
            press(10..11);
            assert_eq!(collect(&mut bus), (vec![], false), "the polls end with the failure");
            press(11..14);
            assert_eq!(collect(&mut bus), (vec![], false), "and nothing but the next claim starts them again");
            let asked = on_first(|d| d.requests.len());
            bus.hc.forget(pipe);
            bus.revive(index, 0x81);
            assert_eq!(on_first(|d| d.requests[asked..].to_vec()), if stall { vec![[0x02, 1, 0, 0, 0x81, 0, 0, 0]] } else { vec![] }, "the device's halt is cleared after a stall alone");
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
            with(|m| m.lose = 0); unplug(1);
            bus.scan();
            assert!(bus.hc.armed(pipe).is_none());
            bus.revive(index, 0x81);
            plug_one(Device::keyboard(Speed::Full));
            bus.scan();
            assert_eq!(index_of(&bus, 1), index);
            nothing_wrong();
        }
    }
}
fn plug_one(device: Device) { plug(1, device); }
fn on_first<R>(f: impl FnOnce(&mut Device) -> R) -> R { on_port(1, f) }

#[test]
fn a_low_speed_mouse_with_short_reports() {
    let mut bus = bus(1);
    plug(1, Device::mouse());
    bus.scan();
    assert!(said("[USB] OHCI 0 046D:C077 ADDRESS 1 (LOW SPEED)"), "{:#?}", logged());
    // Its EDs carry the low-speed bit (the model checks it on every transaction).
    let index = index_of(&bus, 1);
    let ed = bus.pipe_of(index, 0x81).unwrap();
    assert!(bus.hc.arm(ed, 8, None));
    let armed = bus.hc.armed(ed).unwrap();
    // Reports of 4 bytes in packets of 8: each a short packet that ends its TD, its length from the buffer pointer.
    on_port(1, |d| for k in 0..5u8 { d.reports.push_back(vec![k, 1, 0xFF, 0]); });
    run(20); bus.hc.pump();
    let mut got = Vec::new();
    assert_eq!(bus.hc.take_reports(armed, |r| got.push(r.to_vec())), Ok(5));
    assert_eq!(got, (0..5u8).map(|k| vec![k, 1, 0xFF, 0]).collect::<Vec<_>>());
    nothing_wrong();
}

#[test]
fn a_transfer_ends_with_its_device() {
    // 211-DRV-0021, as the EHCI's test: a stick pulled out while a transfer waits for it.
    for silent in [false, true] {
        for control in [false, true] {
            let mut bus = bus_with(1, Device::stick());
            let index = index_of(&bus, 1);
            let bulk_in = bus.pipe_of(index, 0x81).unwrap();
            with(|m| { m.silent = silent; m.pull = Some((m.now + 700, 1)); });
            let from = with(|m| m.now);
            if control { on_port(1, |d| d.nak_control = true); }
            let end = if control { bus.control(index, 0x80, 6, 0x0100, 0, 18).unwrap_err() } else { bus.bulk(index, bulk_in, true, 2048).unwrap_err() };
            let took = with(|m| m.now) - from;
            assert!((700..760).contains(&took), "{took} ms, silent {silent}, control {control}");
            assert!(end == classes::GONE || !silent && end == 4, "{end}"); // whichever is seen first
            if control { bus.scan(); } // a bulk transfer's end has the port asked at once
            assert!(said("DEVICE 1 GONE") && bus.pipe_of(index, 0x81).is_none());
            with(|m| m.silent = false);
            plug(1, Device::stick());
            bus.scan();
            let index = index_of(&bus, 1);
            let pipe = bus.pipe_of(index, 0x81).unwrap();
            on_port(1, |d| d.bulk_in.extend(std::iter::repeat(9u8).take(640)));
            assert_eq!(bus.bulk(index, pipe, true, 640), Ok(640));
            nothing_wrong();
        }
    }
}

#[test]
fn a_stick_moves_bulk_data_with_its_toggles_in_step() {
    let mut bus = bus(2);
    plug(2, Device::stick());
    bus.scan();
    assert!(said("[USB] OHCI 0 0781:5567 ADDRESS 1 (FULL SPEED)"), "{:#?}", logged());
    let index = index_of(&bus, 1);
    let (bulk_in, bulk_out) = (bus.pipe_of(index, 0x81).unwrap(), bus.pipe_of(index, 0x02).unwrap());
    // Endpoint 0 with its packets of 64 after the first 8 bytes; both bulk endpoints on the bulk list.
    let (control, bulk, _) = lists();
    assert_eq!(control, vec![(1, 0)]);
    assert_eq!({ let mut b = bulk.clone(); b.sort(); b }, vec![(1, 1), (1, 2)]);
    // 40 000 bytes out: five TDs (8 KiB each at most, from a page's start), 625 packets, the toggle carried from one to
    // the next by the ED; then 512 more, which must begin with the toggle the last left.
    let pattern: Vec<u8> = (0..40_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
    bus.hc.data(pattern.len()).copy_from_slice(&pattern);
    assert_eq!(bus.hc.bulk(bulk_out, false, pattern.len()), Ok(40_000));
    bus.hc.data(512).fill(0xA5);
    assert_eq!(bus.hc.bulk(bulk_out, false, 512), Ok(512));
    let out = on_port(2, |d| core::mem::take(&mut d.bulk_out));
    assert_eq!(&out[..40_000], &pattern[..]);
    assert!(out[40_000..].iter().all(|&b| b == 0xA5) && out.len() == 40_512);
    nothing_wrong();
    // 20 000 bytes in, the last packet short; then a transfer the device ends early with a short packet.
    on_port(2, |d| d.bulk_in.extend(pattern[..20_000].iter().copied()));
    assert_eq!(bus.hc.bulk(bulk_in, true, 20_000), Ok(20_000));
    assert_eq!(bus.hc.data(20_000), &pattern[..20_000]);
    on_port(2, |d| d.bulk_in.extend(0..100u8));
    assert_eq!(bus.hc.bulk(bulk_in, true, 4096), Ok(100));
    assert_eq!(bus.hc.data(100), &(0..100u8).collect::<Vec<_>>()[..]);
    nothing_wrong();
    // A stall: the transfer fails as xHCI names a stall (6) and the ED starts again from DATA0, unhalted; once the
    // halt is cleared on the device, data move again with the toggles in step.
    on_port(2, |d| { d.stalled.insert(0x81); });
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Err(6));
    assert_eq!(with(|m| m.rd((BASE + FROM as u64) as u32 + 0x400 + bulk_in as u32 * 16 + 8) & 3), 0);
    assert_eq!(bus.control(index, 0x02, 1, 0, 0x81, 0), Ok(0));
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(9u8).take(600)));
    assert_eq!(bus.hc.bulk(bulk_in, true, 1024), Ok(600));
    nothing_wrong();
    // A device that sends some packets, then only NAKs: no answer in the wait's time (code 0), the TDs taken off, and
    // the next transfer begins with the toggle the device expects.
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(3u8).take(192)));
    let before = with(|m| m.now);
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Err(0));
    assert!(with(|m| m.now) - before >= 4_000);
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(4u8).take(64)));
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Ok(64));
    assert!(bus.hc.data(64).iter().all(|&b| b == 4));
    nothing_wrong();
}

// 000-DRV-0181: a new owner of a stick clears both endpoints before its first command, with no stall before it. The
// device's toggles begin again at that request, wherever they stood, and the controller's have to as well.
#[test]
fn clearing_an_endpoint_that_did_not_stall_starts_both_toggles_again() {
    let mut bus = bus(1);
    plug(1, Device::stick());
    bus.scan();
    let index = index_of(&bus, 1);
    let (bulk_in, bulk_out) = (bus.pipe_of(index, 0x81).unwrap(), bus.pipe_of(index, 0x02).unwrap());
    // A command left in the middle: one packet each way, so the next of both is DATA1.
    bus.hc.data(31).fill(1);
    assert_eq!(bus.hc.bulk(bulk_out, false, 31), Ok(31));
    on_port(1, |d| d.bulk_in.extend([2u8; 64]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 64), Ok(64));
    assert!(on_port(1, |d| d.toggle(0x81) && d.toggle(0x02)));
    for address in [0x81, 0x02] { assert_eq!(bus.control(index, 0x02, 1, 0, address, 0), Ok(0)); }
    assert!(on_port(1, |d| { d.bulk_out.clear(); !d.toggle(0x81) && !d.toggle(0x02) }));
    bus.hc.data(31).fill(3);
    assert_eq!(bus.hc.bulk(bulk_out, false, 31), Ok(31));
    assert_eq!(on_port(1, |d| d.bulk_out.clone()), [3; 31], "the command reached the device, not taken for a repeat");
    on_port(1, |d| d.bulk_in.extend([4u8; 13]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 13), Ok(13));
    assert_eq!(bus.hc.data(13), [4; 13]);
    nothing_wrong();
}

// 000-DRV-0181: a device its client asks to be set up anew: its port reset once, every handle of the old one ended.
#[test]
fn a_device_set_up_anew_is_reset_on_its_port() {
    let mut bus = bus(1);
    plug(1, Device::stick());
    bus.scan();
    let index = index_of(&bus, 1);
    let (generation, resets) = (bus.devices[index].unwrap().generation, on_port(1, |d| d.resets));
    bus.reset(index);
    assert!(bus.devices.iter().all(Option::is_none));
    bus.scan();
    let index = index_of(&bus, 1);
    assert_eq!(on_port(1, |d| (d.resets, d.configured)), (resets + 1, 1));
    assert_ne!(bus.devices[index].unwrap().generation, generation);
    let bulk_in = bus.pipe_of(index, 0x81).unwrap();
    on_port(1, |d| d.bulk_in.extend([2u8; 13]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 13), Ok(13));
    bus.scan();
    assert_eq!(on_port(1, |d| d.resets), resets + 1);
    nothing_wrong();
}

#[test]
fn lost_packets_are_tried_again() {
    let mut bus = bus(1);
    plug(1, Device::stick());
    bus.scan();
    let index = index_of(&bus, 1);
    let bulk_out = bus.pipe_of(index, 0x02).unwrap();
    // Two lost packets: the TD stays queued with its error count and code written, then goes through.
    with(|m| m.lose = 2);
    bus.hc.data(100).fill(7);
    assert_eq!(bus.hc.bulk(bulk_out, false, 100), Ok(100));
    assert_eq!(on_port(1, |d| d.bulk_out.len()), 100);
    bus.hc.data(64).fill(7);
    assert_eq!(bus.hc.bulk(bulk_out, false, 64), Ok(64)); // one packet, so that the next is DATA1
    // Three: the controller retires the TD with the CRC error and halts the ED, and the driver says a transaction error.
    with(|m| m.lose = 3);
    assert_eq!(bus.hc.bulk(bulk_out, false, 100), Err(4));
    nothing_wrong();
    // The device was told of nothing and keeps its toggle (DATA1 here): the next transfer begins with it (000-DRV-0175).
    assert!(on_port(1, |d| { d.bulk_out.clear(); d.toggle(0x02) }));
    bus.hc.data(100).fill(8);
    assert_eq!(bus.hc.bulk(bulk_out, false, 100), Ok(100));
    assert!(on_port(1, |d| d.bulk_out.clone()) == [8; 100], "a packet taken for a repeat");
    nothing_wrong();
    // A lost report on an interrupt endpoint: its TD stays queued with an error count, and the report still comes.
    let mut keyboard = bus_with(1, Device::keyboard(Speed::Full));
    let index = index_of(&keyboard, 1);
    let ed = keyboard.pipe_of(index, 0x81).unwrap();
    assert!(keyboard.hc.arm(ed, 8, None));
    let armed = keyboard.hc.armed(ed).unwrap();
    on_port(1, |d| d.reports.push_back(vec![1, 2, 3, 4, 5, 6, 7, 8]));
    with(|m| m.lose = 2);
    run(1); keyboard.hc.pump(); run(1); keyboard.hc.pump(); run(3); keyboard.hc.pump();
    let mut got = Vec::new();
    assert_eq!(keyboard.hc.take_reports(armed, |r| got.push(r.to_vec())), Ok(1));
    assert_eq!(got, vec![vec![1, 2, 3, 4, 5, 6, 7, 8]]);
    nothing_wrong();
    let _ = (bus, index);
}

#[test]
fn a_device_silent_from_the_start_is_waited_for_twice_a_second_then_five() {
    // 000-DRV-0185: usb_host serves nobody else in a try, so only the last has USB 2.0 9.2.6.1's 5 s. Then it is left alone.
    let mut bus = bus(1);
    plug(1, Device::stick()); on_port(1, |d| d.nak_control = true);
    let mut took = Vec::new();
    for _ in 0..5 {
        let from = with(|m| m.now);
        bus.scan();
        took.push((with(|m| m.now) - from));
    }
    assert!(took[..2].iter().all(|ms| (1_000..1_500).contains(ms)) && (5_000..5_500).contains(&took[2]) && took[3..].iter().all(|&ms| ms < 100), "{took:?}");
    assert!(said("TRY 3 OF 3") && !said("TRY 4 OF 3") && !bus.hc.brief);
    // Plugged in again, it answers and is set up.
    unplug(1);
    bus.scan();
    plug(1, Device::stick());
    bus.scan();
    index_of(&bus, 1);
    nothing_wrong();
}

#[test]
fn a_gone_device_fails_and_a_control_request_without_an_answer_ends() {
    let mut bus = bus_with(1, Device::stick());
    let index = index_of(&bus, 1);
    // A request whose data stage only NAKs: no answer in 5 s (code 0), its TDs taken off; the next request's setup
    // packet is DATA0 again, whatever toggle the abandoned data stage held.
    on_port(1, |d| d.nak_control = true);
    assert_eq!(bus.control(index, 0x80, 6, 0x0100, 0, 18), Err(0));
    on_port(1, |d| d.nak_control = false);
    assert_eq!(bus.control(index, 0x80, 6, 0x0100, 0, 18), Ok(18));
    assert_eq!(bus.hc.small(2), &[18, 1]);
    nothing_wrong();
    // A HID interface's request is waited for a second, not five (211-DRV-0008).
    on_port(1, |d| d.nak_control = true);
    for (brief, ms) in [(true, 1_000..1_100), (false, 5_000..5_100)] {
        bus.hc.brief = brief;
        let from = with(|m| m.now);
        assert_eq!(bus.control(index, 0x81, 6, 0x2200, 0, 52), Err(0));
        let took = with(|m| m.now) - from;
        assert!(ms.contains(&took), "{took} ms, brief {brief}");
    }
    on_port(1, |d| d.nak_control = false);
    assert_eq!(bus.control(index, 0x80, 6, 0x0100, 0, 18), Ok(18));
    nothing_wrong();
    // A device gone while asked: no answer three times, and its control request fails the same way.
    let device = unplug(1).unwrap();
    with(|m| { m.ports[0].device = Some(device); m.ports[0].csc = false; m.ports[0].enabled = false; });
    assert_eq!(bus.control(index, 0x80, 6, 0x0100, 0, 18), Err(4));
    nothing_wrong();
}

#[test]
fn reports_of_several_packets_end_with_a_short_one() {
    // A trackpad's finger data: 20-byte reports in packets of 8 (8, 8, then 4), each into one TD of 20 bytes, which
    // the controller fills over three frames; only the short packet retires it.
    let mut bus = bus_with(1, Device::keyboard(Speed::Full));
    let index = index_of(&bus, 1);
    let ed = bus.pipe_of(index, 0x81).unwrap();
    assert!(bus.hc.arm(ed, 8, Some(20)));
    let armed = bus.hc.armed(ed).unwrap();
    assert_eq!(bus.hc.armed_length(armed), 20);
    on_port(1, |d| for k in 0..4u8 { d.reports.push_back((0..20).map(|i| k * 32 + i).collect()); });
    for _ in 0..16 { run(1); bus.hc.pump(); }
    let mut got = Vec::new();
    assert_eq!(bus.hc.take_reports(armed, |r| got.push(r.to_vec())), Ok(4));
    assert_eq!(got, (0..4u8).map(|k| (0..20).map(|i| k * 32 + i).collect::<Vec<u8>>()).collect::<Vec<_>>());
    nothing_wrong();
}

#[test]
fn a_controller_it_cannot_drive_is_refused() {
    // OHCI addresses 32 bits: an area above 4 GiB is refused before anything is written.
    assert_eq!(controller(1, false, 0x1_2000_0000, false).err(), Some("DMA AREA ABOVE 4 GIB"));
    // A region too small for the area.
    LOG.with(|l| l.borrow_mut().clear());
    let (model, dma) = Model::new(1, false, BASE, 64 * 1024);
    MODEL.with(|m| *m.borrow_mut() = Some(model));
    assert_eq!(ohci::Ohci::init(dev::Mmio, AT, dma, 0).err(), Some("DMA AREA TOO SMALL"));
    // Registers that are no OHCI's (a clock gate off reads zero): refused by the revision.
    let (model, dma) = Model::new(1, false, BASE, REGION);
    MODEL.with(|m| *m.borrow_mut() = Some(model));
    assert_eq!(ohci::Ohci::init(dev::Mmio, AT + 0x100, dma, FROM).err(), Some("NO OHCI 1.0 THERE (ITS REVISION REGISTER)"));
}

#[test]
fn a_converters_bulk_in_is_polled_and_loses_nothing() {
    // usb.wit 1.3: usb_serial polls a converter's bulk IN endpoint as reports, its bytes in order and none dropped: a
    // full queue leaves the retired TDs uncollected and the device NAKed until the client takes what came.
    let mut bus = bus_with(1, Device::converter());
    assert!(said("[USB] OHCI 0 1A86:7523 ADDRESS 1 (FULL SPEED)"), "{:#?}", logged());
    let index = index_of(&bus, 1);
    let ed = bus.pipe_of(index, 0x82).expect("an ED for the converter's bulk IN endpoint");
    assert!(bus.hc.arm(ed, 32, None));
    let armed = bus.hc.armed(ed).unwrap();
    let text: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    on_port(1, |d| d.bulk_in.extend(text.iter().copied()));
    run(50); bus.hc.pump(); run(50); bus.hc.pump();
    assert!(on_port(1, |d| d.bulk_in.len()) > 0, "the device was NAKed while nothing was collected");
    let mut got = Vec::new();
    for _ in 0..200 {
        let _ = bus.hc.take_reports(armed, |r| got.extend_from_slice(r));
        if got.len() == text.len() { break; }
        run(2); bus.hc.pump();
    }
    assert_eq!(got, text);
    // Its bulk OUT endpoint beside it.
    let out = bus.pipe_of(index, 0x02).unwrap();
    bus.hc.data(5).copy_from_slice(b"hello");
    assert_eq!(bus.hc.bulk(out, false, 5), Ok(5));
    assert_eq!(on_port(1, |d| d.bulk_out.clone()), b"hello".to_vec());
    nothing_wrong();
}
