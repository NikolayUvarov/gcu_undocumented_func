//! usb_host's EHCI driver (usb_host/src/ehci.rs; 211-DRV-0004, 100004-DRV-0067, 205-DRV-0138) against a model of the
//! controller written from the EHCI specification 1.0: its registers, root ports with their companion hand-over, and the
//! asynchronous and periodic schedules it walks in the region's memory, queue heads and qTDs as the driver lays them
//! out; behind them model devices with their descriptors, data toggles, NAKs and stalls, and a high-speed hub whose
//! transaction translator reaches full- and low-speed devices by split transactions. The model notes every rule the
//! driver breaks (a schedule that is not a ring, a queue head on the wrong schedule, a toggle out of step, a port reset
//! it should not get, a hand-over without a companion, a split that names the wrong hub or port or masks) and the tests
//! require none. The model is ours, not a controller: QEMU's usb-ehci (which has no translator) and the boards are the
//! other evidence (MC-12.1).
#![allow(dead_code)]
extern crate self as mind;
extern crate alloc;

#[path = "../usb_host/src/classes.rs"] mod classes;
#[path = "../usb_host/src/ehci.rs"] mod ehci;
#[path = "../usb_host/src/revive.rs"] mod revive;
#[path = "../usb_host/src/iso_ring.rs"] mod iso_ring;
#[path = "../usb_host/src/spill.rs"] mod spill;
#[path = "../usb_host/src/words.rs"] mod words;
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
    pub fn wait(done: impl FnMut() -> bool) -> bool { wait_for(4_000, done) }
    pub fn control_attempts(brief: bool) -> usize { if brief { 1_100 } else { 1_500 } }
    pub fn wait_for(attempts: usize, mut done: impl FnMut() -> bool) -> bool {
        for _ in 0..20 { if done() { return true; } crate::run(1); }
        for _ in 0..attempts.saturating_sub(1_000) { if done() { return true; } crate::run(10); }
        done()
    }
}

// The registers and the DMA region the driver holds.
pub mod dev {
    pub struct Mmio;
    impl Mmio {
        pub fn read8(&self, offset: usize) -> u8 { (crate::with(|m| m.read(offset & !3)) >> (8 * (offset & 3))) as u8 }
        pub fn read32(&self, offset: usize) -> u32 { crate::with(|m| m.read(offset)) }
        pub fn write32(&self, offset: usize, value: u32) { crate::with(|m| m.write(offset, value)) }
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
fn run(ms: u64) { with(|m| for _ in 0..ms { m.frame() }) }

// Descriptor words (EHCI 1.0, 3.5 and 3.6) and the operational registers' offsets from CAPLENGTH.
const T: u32 = 1;
const ACTIVE: u32 = 0x80; const HALTED: u32 = 0x40; const BABBLE: u32 = 0x10; const XACT: u32 = 0x08; const TOGGLE: u32 = 1 << 31; const CERR: u32 = 3 << 10;
const CAPLENGTH: usize = 0x20;
const USBCMD: usize = 0x00; const USBSTS: usize = 0x04; const USBINTR: usize = 0x08; const FRINDEX: usize = 0x0C;
const SEGMENT: usize = 0x10; const PERIODIC: usize = 0x14; const ASYNC: usize = 0x18; const CONFIGFLAG: usize = 0x40; const PORTSC: usize = 0x44;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speed { Full, Low, High }

enum In { Data(Vec<u8>, bool), Nak, Stall }
enum Out { Ack, Nak, Stall }

// A request on endpoint 0: its setup packet, what an IN request answers (None: a stall), what an OUT one brought.
struct Control { setup: [u8; 8], answer: Option<Vec<u8>>, sent: usize, received: Vec<u8> }

/// A device: descriptors, address and configuration, each endpoint's data toggle (true: DATA1), what its interrupt
/// endpoint reports, what its bulk IN endpoint has (`bulk_in`, or a camera's payloads, each ended by a short packet) and
/// its bulk OUT one got, what its isochronous ones give an interval, and the endpoints it stalls.
struct Device {
    speed: Speed, descriptor: Vec<u8>, config: Vec<u8>, packets: HashMap<u8, usize>,
    address: u8, configured: u8, control: Option<Control>, toggles: HashMap<u8, bool>,
    reports: VecDeque<Vec<u8>>, bulk_in: VecDeque<u8>, payloads: VecDeque<Vec<u8>>, samples: HashMap<u8, VecDeque<Vec<u8>>>, bulk_out: Vec<u8>, stalled: HashSet<u8>, nak_out: Option<usize>, deaf: bool, // after so many bulk OUT packets, NAKs; an endpoint 0 that only NAKs its answers
    requests: Vec<[u8; 8]>, resets: u32, wrong: Vec<String>,
    hub: Vec<HubPort>, // a hub's downstream ports; none for any other device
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
            bulk_in: VecDeque::new(), payloads: VecDeque::new(), samples: HashMap::new(), bulk_out: Vec::new(), stalled: HashSet::new(), nak_out: None, deaf: false, requests: Vec::new(), resets: 0, wrong: Vec::new(), hub: Vec::new() }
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
            if self.deaf { return In::Nak; }
            let toggle = self.toggle(0x80);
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
        } else if let Some(payload) = self.payloads.front_mut() {
            let data: Vec<u8> = payload.drain(..payload.len().min(packet)).collect();
            if data.len() < packet { self.payloads.pop_front(); }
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
        if toggle != self.toggle(endpoint) { self.wrong.push(format!("endpoint {:02X}: an OUT packet with DATA{}, DATA{} expected", endpoint, toggle as u8, !toggle as u8)); return Out::Ack; }
        if endpoint == 0 {
            let Some(input) = self.control.as_ref().map(|c| c.setup[0] & 0x80 != 0) else { return Out::Stall };
            self.flip(0);
            if input { if !data.is_empty() { self.wrong.push("data in an IN request's status stage".into()); } self.complete(); return Out::Ack; }
            self.control.as_mut().unwrap().received.extend_from_slice(data);
            return Out::Ack;
        }
        if self.stalled.contains(&endpoint) { return Out::Stall; }
        match self.nak_out.as_mut() { Some(0) => return Out::Nak, Some(left) => *left -= 1, None => {} }
        if data.len() > self.packets.get(&endpoint).copied().unwrap_or(0) { self.wrong.push(format!("endpoint {:02X}: a packet of {} bytes", endpoint, data.len())); }
        self.bulk_out.extend_from_slice(data);
        self.flip(endpoint);
        Out::Ack
    }
    fn config_has(&self, address: u8, kind: u8) -> bool { self.config.windows(4).any(|w| w[0] == 7 && w[1] == 5 && w[2] == address && w[3] & 3 == kind) }
}

#[derive(Default)]
struct Port { device: Option<Device>, change: bool, enabled: bool, resetting: bool, powered: bool, companion: bool, resets: u32, handed: u32 }

impl Port {
    // What the controller sees of the device: none while unpowered or while the companion holds the port.
    fn connected(&self, ppc: bool) -> bool { self.device.is_some() && !self.companion && (self.powered || !ppc) }
}

/// The controller: its parameters (ports, companions, port power control, 64-bit addressing), registers, ports, the
/// DMA region it reaches, the time, and what the driver did wrong.
struct Model {
    mem: *mut u8, len: usize, base: u64,
    ports: Vec<Port>, companions: u32, ppc: bool, wide: bool,
    cmd: u32, sts: u32, intr: u32, frindex: u32, segment: u32, periodic: u32, async_list: u32, configured: bool,
    now: u64, doorbells: u32, wrong: Vec<String>,
    // CAPLENGTH and HCIVERSION, HCCPARAMS, what all reads with clocks off, the window; register writes, split transactions.
    first: u32, hcc: u32, absent: Option<u32>, window: usize, writes: u32, splits: u32,
    // After so many packets, a qTD's three tries are lost on the wire, once; the next halt comes after one lost try.
    lose: Option<u32>, noise: bool,
    // A device pulled out at this time, from this root port or (not 0) this port of the hub on it; and a controller that never ends a transfer to a device that is gone,
    // as QEMU's (211-DRV-0021).
    pull: Option<(u64, usize, usize)>, silent: bool,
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

impl Model {
    fn new(ports: usize, companions: u32, ppc: bool, wide: bool, base: u64, len: usize) -> (Self, dev::Dma) {
        let memory: &'static mut [u32] = Box::leak(vec![0u32; len / 4].into_boxed_slice());
        let at = memory.as_mut_ptr() as *mut u8;
        // Until CONFIGFLAG is set every port is the companions' (2.3.9).
        let model = Self { mem: at, len, base, ports: (0..ports).map(|_| Port { companion: true, ..Port::default() }).collect(), companions, ppc, wide,
            cmd: 0x0008_0000, sts: 1 << 12, intr: 0, frindex: 0, segment: 0, periodic: 0, async_list: 0, configured: false, now: 0, doorbells: 0, wrong: Vec::new(),
            first: 0x0100_0000 | CAPLENGTH as u32, hcc: wide as u32, absent: None, window: 4096, writes: 0, splits: 0, lose: None, noise: false, pull: None, silent: false };
        (model, dev::Dma { at, len, physical: base })
    }
    fn running(&self) -> bool { self.cmd & 1 != 0 }
    fn caplength(&self) -> usize { (self.first & 0xFF) as usize }

    // The region by physical address, as the controller reaches it.
    fn offset(&mut self, physical: u32) -> Option<usize> {
        let full = (self.segment as u64) << 32 | physical as u64;
        match full.checked_sub(self.base).map(|o| o as usize).filter(|&o| o + 4 <= self.len) {
            Some(o) => Some(o),
            None => { self.wrong.push(format!("the controller sent to {:#X}, outside the DMA region", full)); None }
        }
    }
    fn rd(&mut self, physical: u32) -> u32 { self.offset(physical).map_or(0, |o| unsafe { (self.mem.add(o) as *const u32).read_volatile() }) }
    fn wr(&mut self, physical: u32, value: u32) { if let Some(o) = self.offset(physical) { unsafe { (self.mem.add(o) as *mut u32).write_volatile(value) } } }
    fn byte(&mut self, physical: u32) -> &mut u8 { let o = self.offset(physical & !3).unwrap_or(0) + (physical & 3) as usize; unsafe { &mut *self.mem.add(o) } }

    fn read(&mut self, offset: usize) -> u32 {
        let hcs = self.ports.len() as u32 | (self.ppc as u32) << 4 | (if self.companions > 0 { (self.ports.len() as u32).div_ceil(self.companions) } else { 0 }) << 8 | self.companions << 12;
        if offset + 4 > self.window { self.wrong.push(format!("a read at {:#X}, outside the registers' window", offset)); return 0; }
        if let Some(value) = self.absent { return value; }
        let caplength = self.caplength();
        match offset {
            0x00 => self.first,
            0x04 => hcs,
            0x08 => self.hcc,
            o if o < caplength => 0,
            o => match o - caplength {
                USBCMD => self.cmd,
                USBSTS => self.sts | (!self.running() as u32) << 12 | ((self.running() && self.cmd & 1 << 4 != 0) as u32) << 14 | ((self.running() && self.cmd & 1 << 5 != 0) as u32) << 15,
                USBINTR => self.intr,
                FRINDEX => self.frindex,
                SEGMENT => self.segment,
                PERIODIC => self.periodic,
                ASYNC => self.async_list,
                CONFIGFLAG => self.configured as u32,
                p if (PORTSC..PORTSC + 4 * self.ports.len()).contains(&p) => self.portsc((p - PORTSC) / 4),
                _ => 0,
            },
        }
    }
    fn portsc(&self, i: usize) -> u32 {
        let p = &self.ports[i];
        let connected = p.connected(self.ppc);
        // Line state while connected and not enabled: K for a low-speed device, J otherwise (EHCI 1.0, 2.3.9).
        let line = match (&p.device, connected && !p.enabled) { (Some(d), true) if d.speed == Speed::Low => 1, (Some(_), true) => 2, _ => 0 };
        connected as u32 | (p.change as u32) << 1 | (p.enabled as u32) << 2 | (p.resetting as u32) << 8 | line << 10
            | ((p.powered || !self.ppc) as u32) << 12 | (p.companion as u32) << 13
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.writes += 1;
        let caplength = self.caplength();
        if offset + 4 > self.window { self.wrong.push(format!("a write at {:#X}, outside the registers' window", offset)); return; }
        if offset < caplength { self.wrong.push(format!("a write to capability register {:#X}", offset)); return; }
        match offset - caplength {
            USBCMD => {
                if value & 2 != 0 {
                    if self.running() { self.wrong.push("HCRESET while running".into()); }
                    self.cmd = 0x0008_0000; self.sts = 0; self.intr = 0; self.frindex = 0; self.periodic = 0; self.async_list = 0; self.configured = false;
                    for p in &mut self.ports { p.enabled = false; p.resetting = false; p.companion = true; p.powered = false; }
                    return;
                }
                if value & 1 << 4 != 0 && self.periodic & 0xFFF != 0 { self.wrong.push("a periodic frame list not 4 KiB aligned".into()); }
                if value & 1 << 6 != 0 {
                    if value & 1 << 5 == 0 { self.wrong.push("the doorbell rung with the asynchronous schedule off".into()); }
                    self.doorbells += 1; self.sts |= 1 << 5;
                }
                self.cmd = value & !(1 << 6);
            }
            USBSTS => self.sts &= !(value & 0x3F),
            USBINTR => self.intr = value,
            FRINDEX => self.frindex = value & 0x3FFF,
            SEGMENT => { if !self.wide { self.wrong.push("CTRLDSSEGMENT written on a 32-bit controller".into()); } self.segment = value; }
            PERIODIC => self.periodic = value,
            ASYNC => { if value & 0x1F != 0 { self.wrong.push("ASYNCLISTADDR not 32-byte aligned".into()); } self.async_list = value & !0x1F; }
            CONFIGFLAG => {
                let on = value & 1 != 0;
                if on && !self.configured { for p in &mut self.ports { p.companion = false; p.change |= p.device.is_some(); } }
                self.configured = on;
            }
            p if (PORTSC..PORTSC + 4 * self.ports.len()).contains(&p) => self.write_port((p - PORTSC) / 4, value),
            o => self.wrong.push(format!("a write to operational register {:#X}", o)),
        }
    }
    fn write_port(&mut self, i: usize, value: u32) {
        let (ppc, companions) = (self.ppc, self.companions);
        let line = (self.portsc(i) >> 10) & 3;
        let p = &mut self.ports[i];
        if value & 2 != 0 { p.change = false; }
        if value & 4 == 0 { p.enabled = false; }
        if ppc {
            let power = value & 1 << 12 != 0;
            if power && !p.powered && p.device.is_some() && !p.companion { p.change = true; }
            p.powered = power;
        }
        let reset = value & 1 << 8 != 0;
        if reset && !p.resetting {
            if value & 4 != 0 { self.wrong.push(format!("port {}: reset with its enable bit written as one", i + 1)); }
            if line == 1 && companions > 0 { self.wrong.push(format!("port {}: a low-speed device reset by EHCI, not handed to the companion", i + 1)); }
            p.resetting = true; p.enabled = false; p.resets += 1;
            if let Some(d) = p.device.as_mut() { d.bus_reset(); }
        } else if !reset && p.resetting {
            // The reset ends: a high-speed device's port is enabled, a full- or low-speed one's is not (4.2.2).
            p.resetting = false;
            p.enabled = p.device.as_ref().is_some_and(|d| d.speed == Speed::High) && !p.companion;
        }
        let owner = value & 1 << 13 != 0;
        if owner != p.companion {
            if owner {
                if companions == 0 { self.wrong.push(format!("port {}: handed to a companion controller that does not exist", i + 1)); }
                // The companion takes the device: here it reads as gone (QEMU's EHCI does the same).
                p.companion = true; p.enabled = false; p.handed += 1; p.change |= p.device.is_some();
            } else { p.companion = false; p.change |= p.device.is_some(); }
        }
    }

    fn plug(&mut self, port: usize, device: Device) {
        let p = &mut self.ports[port - 1];
        p.device = Some(device);
        if !p.companion { p.change = true; }
    }
    // An unplugged device: a port the companion held comes back to EHCI by itself, with no change bit here (4.2.2).
    fn unplug(&mut self, port: usize) -> Option<Device> {
        let p = &mut self.ports[port - 1];
        let device = p.device.take();
        if p.companion { p.companion = false; } else { p.change = true; p.enabled = false; }
        device
    }

    // One frame: the periodic schedule's list for it, then the asynchronous schedule once round.
    fn frame(&mut self) {
        self.now += 1;
        if let Some((_, port, behind)) = self.pull.filter(|p| p.0 <= self.now) {
            self.pull = None;
            if behind == 0 { self.unplug(port); }
            else if let Some(p) = self.ports[port - 1].device.as_mut().and_then(|hub| hub.hub.get_mut(behind - 1)) { p.enabled = false; p.connect_change = true; p.device = None; }
        }
        if !self.running() { return; }
        if self.cmd & 1 << 4 != 0 { self.periodic_frame(); }
        if self.cmd & 1 << 5 != 0 { self.async_round(); }
        self.frindex = (self.frindex + 8) & 0x3FFF;
    }
    fn periodic_frame(&mut self) {
        let frame = (self.frindex >> 3) & 0x3FF;
        let mut link = self.rd(self.periodic + frame * 4);
        let mut seen = Vec::new();
        while link & T == 0 {
            let at = link & !0x1F;
            if seen.contains(&at) { self.wrong.push(format!("frame {}: its periodic list loops at {:#X}", frame, at)); return; }
            seen.push(at);
            match (link >> 1) & 3 {
                0 => self.isochronous(at),
                1 => {
                    if self.rd(at + 8) & 0xFF == 0 { self.wrong.push(format!("queue head {:#X} on the periodic schedule with no S-mask", at)); }
                    if self.rd(at + 4) >> 28 != 0 { self.wrong.push(format!("queue head {:#X} on the periodic schedule with a NAK reload", at)); }
                    self.queue_head(at, true);
                }
                kind => { self.wrong.push(format!("frame {}: a link of type {} (siTD or FSTN)", frame, kind)); return; }
            }
            link = self.rd(at);
        }
    }
    fn async_round(&mut self) {
        let start = self.async_list;
        let (mut at, mut heads) = (start, 0);
        for _ in 0..256 {
            let (link, characteristics, capabilities) = (self.rd(at), self.rd(at + 4), self.rd(at + 8));
            if characteristics & 1 << 15 != 0 { heads += 1; }
            if capabilities & 0xFF != 0 { self.wrong.push(format!("queue head {:#X} on the asynchronous schedule with an S-mask", at)); }
            self.queue_head(at, false);
            if link & T != 0 || (link >> 1) & 3 != 1 { self.wrong.push(format!("queue head {:#X}: the asynchronous list ends there ({:#X})", at, link)); return; }
            at = link & !0x1F;
            if at == start { break; }
        }
        if at != start { self.wrong.push("the asynchronous list does not come back to its head".into()); }
        if heads != 1 { self.wrong.push(format!("{} queue heads with the H bit on the asynchronous list", heads)); }
    }
    // The queue heads each schedule reaches: (address, endpoint) of each; the periodic one in frame `frame`.
    fn async_heads(&mut self) -> Vec<(u32, u32, u32)> {
        let (start, mut at, mut out) = (self.async_list, self.async_list, Vec::new());
        for _ in 0..256 { let c = self.rd(at + 4); out.push((at, c & 0x7F, c >> 8 & 0xF)); at = self.rd(at) & !0x1F; if at == start { break; } }
        out
    }
    fn periodic_heads(&mut self, frame: u32) -> Vec<(u32, u32, u32)> {
        let (mut link, mut out) = (self.rd(self.periodic + frame * 4), Vec::new());
        while link & T == 0 && out.len() < 256 { let at = link & !0x1F; let c = self.rd(at + 4); if (link >> 1) & 3 == 1 { out.push((at, c & 0x7F, c >> 8 & 0xF)); } link = self.rd(at); }
        out
    }

    // A queue head's turn (4.10): its overlay's transaction, or the next active qTD loaded into the overlay first. On
    // the periodic schedule one transaction a frame; on the asynchronous one its queue until a NAK or its end.
    fn queue_head(&mut self, qh: u32, periodic: bool) {
        let characteristics = self.rd(qh + 4);
        for _ in 0..16 {
            let token = self.rd(qh + 24);
            if token & HALTED != 0 { return; }
            if token & ACTIVE == 0 {
                let next = self.rd(qh + 16);
                if next & T != 0 { return; }
                let td = next & !0x1F;
                if self.rd(td + 8) & ACTIVE == 0 { return; }
                for word in 0..8 { let v = self.rd(td + word * 4); self.wr(qh + 16 + word * 4, v); }
                for word in 0..5 { let v = self.rd(td + 32 + word * 4); self.wr(qh + 48 + word * 4, v); }
                // Data toggle control clear: the queue head keeps its own toggle across qTDs (3.6.3).
                if characteristics & 1 << 14 == 0 { let t = self.rd(qh + 24) & !TOGGLE | token & TOGGLE; self.wr(qh + 24, t); }
                self.wr(qh + 12, td);
            }
            if !self.transaction(qh, characteristics, periodic) || periodic { return; }
        }
    }
    // An iTD's turn in a frame (4.7): each active transaction's bytes from the device into its page and offset, their
    // count in the transaction's length, the active bit clear.
    fn isochronous(&mut self, at: u32) {
        let pages: Vec<u32> = (0..7).map(|p| self.rd(at + 0x24 + p * 4)).collect();
        let (address, endpoint, input, most) = ((pages[0] & 0x7F) as u8, (pages[0] >> 8 & 0xF) as u8, pages[1] & 1 << 11 != 0, ((pages[1] & 0x7FF) * (pages[2] & 3)) as usize);
        for t in 0..8 {
            let word = self.rd(at + 4 + t * 4);
            if word & 1 << 31 == 0 { continue; }
            if !input { self.wrong.push(format!("iTD {:#X}: an OUT transaction", at)); }
            let (length, mut page, mut offset) = ((word >> 16 & 0xFFF) as usize, (word >> 12 & 7) as usize, (word & 0xFFF) as usize);
            if length > most { self.wrong.push(format!("iTD {:#X}: {} bytes asked where {} fit", at, length, most)); }
            let data = self.device_at(address).and_then(|d| d.samples.get_mut(&(endpoint | 0x80)).and_then(VecDeque::pop_front)).unwrap_or_default();
            for &b in &data {
                if pages[page] & !0xFFF == 0 { self.wrong.push(format!("iTD {:#X}: page {} is not there", at, page)); break; }
                *self.byte((pages[page] & !0xFFF) + offset as u32) = b;
                advance(&mut page, &mut offset, 1);
            }
            self.wr(at + 4 + t * 4, word & 0x0000_7FFF | (data.len() as u32) << 16);
        }
    }
    // The device at `address` on an enabled root port EHCI holds or behind a hub there, and the translator reaching it.
    fn located(&mut self, address: u8) -> Option<(&mut Device, Option<(u8, u8)>)> {
        let ppc = self.ppc;
        for p in self.ports.iter_mut() {
            if !(p.enabled && p.connected(ppc)) { continue; }
            let Some(device) = p.device.as_mut() else { continue };
            if let Some(found) = find(device, address, None) { return Some(found); }
        }
        None
    }
    fn device_at(&mut self, address: u8) -> Option<&mut Device> { self.located(address).map(|(d, _)| d) }
    // A split's queue head (EHCI 1.0, 3.6.2, 4.12): its translator's hub and port, no NAK reload, completions 2-4 after the start.
    fn split(&mut self, qh: u32, characteristics: u32, periodic: bool, hub: u8, port: u8) {
        let capabilities = self.rd(qh + 8);
        let named = ((capabilities >> 16 & 0x7F) as u8, (capabilities >> 23 & 0x7F) as u8);
        if named != (hub, port) { self.wrong.push(format!("queue head {:#X}: hub {} port {} named, the device is behind hub {} port {}", qh, named.0, named.1, hub, port)); }
        if characteristics >> 28 != 0 { self.wrong.push(format!("queue head {:#X}: a split transaction with a NAK reload", qh)); }
        if periodic {
            let (start, complete) = (capabilities & 0xFF, capabilities >> 8 & 0xFF);
            let y = start.trailing_zeros();
            if start.count_ones() != 1 || y > 3 || complete & 7 << (y + 2) != 7 << (y + 2) || complete & ((1 << (y + 2)) - 1) != 0 {
                self.wrong.push(format!("queue head {:#X}: S-mask {:02X} and C-mask {:02X} for an interrupt split", qh, start, complete));
            }
        }
        self.splits += 1;
    }
    // The overlay's qTD run: true when it ended (done or halted), false on a NAK (tried again on a later visit).
    fn transaction(&mut self, qh: u32, characteristics: u32, periodic: bool) -> bool {
        let td = self.rd(qh + 12);
        let mut token = self.rd(qh + 24);
        let (address, endpoint, speed, packet) = ((characteristics & 0x7F) as u8, (characteristics >> 8 & 0xF) as u8, characteristics >> 12 & 3, (characteristics >> 16 & 0x7FF) as usize);
        let pid = token >> 8 & 3;
        let mut total = (token >> 16 & 0x7FFF) as usize;
        let mut toggle = token & TOGGLE != 0;
        let (mut page, mut offset) = ((token >> 12 & 7) as usize, (self.rd(qh + 28) & 0xFFF) as usize);
        let pages: Vec<u32> = (0..5).map(|k| self.rd(qh + 28 + k * 4) & !0xFFF).collect();
        let mut halt = 0;
        let mut finished = true;
        let Some((device_speed, tt)) = self.located(address).map(|(d, tt)| (d.speed, tt)) else {
            if self.silent { return false; }
            // No device answers: three transaction errors, then the halt (CERR).
            self.finish(qh, td, token & !(ACTIVE | CERR) | HALTED | XACT);
            return true;
        };
        let eps = match device_speed { Speed::Full => 0, Speed::Low => 1, Speed::High => 2 };
        if speed != eps { self.wrong.push(format!("queue head {:#X}: speed {} for a {:?}-speed device", qh, speed, device_speed)); }
        // The control endpoint flag: set for a full- or low-speed device's endpoint 0 only (3.6.2).
        if (characteristics & 1 << 27 != 0) != (endpoint == 0 && device_speed != Speed::High) { self.wrong.push(format!("queue head {:#X}: control endpoint flag {} for endpoint {} of a {:?}-speed device", qh, characteristics >> 27 & 1, endpoint, device_speed)); }
        match tt {
            Some((hub, port)) => self.split(qh, characteristics, periodic, hub, port),
            None if device_speed != Speed::High => self.wrong.push(format!("queue head {:#X}: a {:?}-speed device with no translator", qh, device_speed)),
            None => {}
        }
        let position = advance;
        match pid {
            2 => {
                let mut setup = [0u8; 8];
                for (k, b) in setup.iter_mut().enumerate() { *b = *self.byte(pages[page] + (offset + k) as u32); }
                if total != 8 { self.wrong.push(format!("a setup qTD of {} bytes", total)); }
                if toggle { self.wrong.push("a setup packet with DATA1".into()); }
                self.device_at(address).unwrap().setup(setup);
                total = 0; toggle = true;
            }
            1 => loop {
                if self.lost(endpoint) { halt = HALTED | XACT; break; }
                let answer = self.device_at(address).unwrap().input(endpoint, packet);
                match answer {
                    In::Nak => { finished = false; break; }
                    In::Stall => { halt = HALTED; break; }
                    In::Data(data, sent) => {
                        if data.len() > packet || data.len() > total { halt = HALTED | BABBLE; break; }
                        if sent != toggle { self.wrong.push(format!("queue head {:#X}: an IN packet with DATA{} where DATA{} was expected", qh, sent as u8, toggle as u8)); }
                        for &b in &data { let at = pages[page] + offset as u32; *self.byte(at) = b; position(&mut page, &mut offset, 1); }
                        total -= data.len(); toggle = !toggle;
                        if data.len() < packet || total == 0 || periodic { break; }
                    }
                }
            },
            0 => loop {
                if self.lost(endpoint) { halt = HALTED | XACT; break; }
                let n = total.min(packet);
                let data: Vec<u8> = (0..n).map(|k| { let mut p = page; let mut o = offset; position(&mut p, &mut o, k); *self.byte(pages[p] + o as u32) }).collect();
                match self.device_at(address).unwrap().output(endpoint, &data, toggle) {
                    Out::Nak => { finished = false; break; }
                    Out::Stall => { halt = HALTED; break; }
                    Out::Ack => { position(&mut page, &mut offset, n); total -= n; toggle = !toggle; if total == 0 || periodic { break; } }
                }
            },
            _ => { self.wrong.push(format!("queue head {:#X}: PID code 3", qh)); halt = HALTED; }
        }
        token = token & !(0x7FFF << 16 | TOGGLE | 7 << 12) | (total as u32) << 16 | (toggle as u32) << 31 | (page as u32) << 12;
        let pointer = self.rd(qh + 28) & !0xFFF | offset as u32;
        self.wr(qh + 28, pointer);
        if !finished && halt == 0 { self.wr(qh + 24, token); return false; }
        if halt != 0 && core::mem::take(&mut self.noise) { token = token & !CERR | 2 << 10 | XACT; }
        // The tries used up by errors: CERR 0. A stall leaves them (table 3-16).
        self.finish(qh, td, token & !(ACTIVE | if halt & XACT != 0 { CERR } else { 0 }) | halt);
        true
    }
    // Whether this packet's three tries are all lost (4.15.1.1): the qTD halts, its toggle and length as they were.
    fn lost(&mut self, endpoint: u8) -> bool {
        if endpoint == 0 { return false; }
        match self.lose { Some(0) => { self.lose = None; true } Some(n) => { self.lose = Some(n - 1); false } None => false }
    }
    // The qTD's end written back to the overlay and to the qTD; its IOC raises USBINT.
    fn finish(&mut self, qh: u32, td: u32, token: u32) {
        self.wr(qh + 24, token); self.wr(td + 8, token);
        if token & 1 << 15 != 0 { self.sts |= 1; }
    }
}

// The place `n` bytes on in a qTD's buffer: its page (C_Page) and the offset in it.
fn advance(page: &mut usize, offset: &mut usize, n: usize) { *offset += n; while *offset >= 4096 { *offset -= 4096; *page += 1; } }

const BASE: u64 = 0x4800_0000;

// A controller of `ports` root ports and `companions` companion controllers, its region at `base`, as init grants it.
fn controller(ports: usize, companions: u32, ppc: bool, base: u64) -> Result<ehci::Ehci, &'static str> { controller_with(ports, companions, ppc, base, |_| ()) }
// The same, the model first changed by `set` (its capability registers, its window).
fn controller_with(ports: usize, companions: u32, ppc: bool, base: u64, set: impl FnOnce(&mut Model)) -> Result<ehci::Ehci, &'static str> {
    LOG.with(|l| l.borrow_mut().clear());
    let (mut model, dma) = Model::new(ports, companions, ppc, false, base, mind::usb::EHCI_DMA_BYTES);
    set(&mut model);
    MODEL.with(|m| *m.borrow_mut() = Some(model));
    ehci::Ehci::init(dev::Mmio, dma)
}
// The A733's EHCI as MOB read it under Ubuntu (2026-12-11): HCCAPBASE 01000010, HCSPARAMS 00001101, HCCPARAMS 0000A026.
fn a733(m: &mut Model) { m.first = 0x0100_0010; m.hcc = 0xA026; }
fn bus(ports: usize, companions: u32) -> ehci::Bus { ehci::Bus::new(controller(ports, companions, true, BASE).expect("the controller starts"), 0) }
fn plug(port: usize, device: Device) { with(|m| m.plug(port, device)) }
fn unplug(port: usize) -> Option<Device> { with(|m| m.unplug(port)) }
fn on_port<R>(port: usize, f: impl FnOnce(&mut Device) -> R) -> R { with(|m| f(m.ports[port - 1].device.as_mut().expect("a device on the port"))) }
// Port `port` of the hub on root port `root`: a device plugged in, taken out, looked at.
fn hub_port<R>(root: usize, port: usize, f: impl FnOnce(&mut HubPort) -> R) -> R { with(|m| f(&mut m.ports[root - 1].device.as_mut().expect("a hub on the port").hub[port - 1])) }
fn plug_behind(root: usize, port: usize, device: Device) { hub_port(root, port, |p| { p.device = Some(device); p.enabled = false; p.connect_change |= p.powered; }) }
fn unplug_behind(root: usize, port: usize) -> Option<Device> { hub_port(root, port, |p| { p.enabled = false; p.connect_change = true; p.device.take() }) }
fn behind<R>(root: usize, port: usize, f: impl FnOnce(&mut Device) -> R) -> R { hub_port(root, port, |p| f(p.device.as_mut().expect("a device on the hub's port"))) }
// The characteristics and capabilities of `address`'s `endpoint` queue head, asynchronous or in frame 0; None if neither.
fn words(address: u32, endpoint: u32, periodic: bool) -> Option<(u32, u32)> {
    with(|m| { let heads = if periodic { m.periodic_heads(0) } else { m.async_heads() }; heads.iter().find(|h| (h.1, h.2) == (address, endpoint)).map(|h| (m.rd(h.0 + 4), m.rd(h.0 + 8))) })
}
// Nothing done against the specification, by the driver or to a device.
fn nothing_wrong() {
    let wrong = with(|m| { let mut w = m.wrong.clone(); for p in &m.ports { if let Some(d) = &p.device { noted(d, &mut w); } } w });
    assert!(wrong.is_empty(), "{:#?}", wrong);
}
fn index_of(bus: &ehci::Bus, address: u8) -> usize { (0..16).find(|&i| bus.devices[i].is_some() && bus.address_of(i) == address).expect("the device is set up") }

#[test]
fn the_schedules_as_the_controller_starts() {
    let bus = bus(2, 0);
    let (cmd, sts, configured, frames, heads, chain) = with(|m| {
        let frames: Vec<u32> = (0..1024).map(|f| m.rd(m.periodic + f * 4)).collect();
        let heads = m.async_heads();
        let chain = frames[0] & !0x1F;
        (m.cmd, m.read(CAPLENGTH + USBSTS), m.configured, frames, heads, (m.rd(chain), m.rd(chain + 8)))
    });
    assert_eq!(cmd & 0x31, 0x31, "running, both schedules on");
    assert_eq!(cmd >> 16 & 0xFF, 8, "an interrupt threshold of a frame");
    assert_eq!(sts & 1 << 12, 0, "not halted");
    assert!(configured, "every port routed to EHCI");
    // Every frame names the one interrupt chain, a queue head with an S-mask that ends the list.
    assert!(frames.iter().all(|&f| f == frames[0] && (f >> 1) & 3 == 1 && f & T == 0), "frames: {:X?}", &frames[..4]);
    assert_eq!(chain.0, T); assert_ne!(chain.1 & 0xFF, 0);
    // The asynchronous list: its head alone, halted, linked to itself.
    assert_eq!(heads.len(), 1);
    run(10);
    assert_eq!(bus.hc.ports, 2);
    assert!(said("[USB] EHCI 0: 2 PORTS") && !said("COMPANION"));
    nothing_wrong();
}

#[test]
fn a_keyboard_is_set_up_and_its_reports_come_in_order() {
    let mut bus = bus(2, 0);
    plug(1, Device::keyboard(Speed::High));
    bus.scan();
    assert!(said("[USB] EHCI 0 0627:0001 ADDRESS 1 (HIGH SPEED)"), "{:#?}", logged());
    let requests = on_port(1, |d| { assert_eq!((d.address, d.configured), (1, 1)); d.requests.iter().map(|s| (s[0], s[1], u16::from_le_bytes([s[2], s[3]]), u16::from_le_bytes([s[6], s[7]]))).collect::<Vec<_>>() });
    assert_eq!(requests, vec![(0x80, 6, 0x0100, 8), (0x00, 5, 1, 0), (0x80, 6, 0x0100, 18), (0x80, 6, 0x0200, 9), (0x80, 6, 0x0200, 25), (0x00, 9, 1, 0)]);
    let index = index_of(&bus, 1);
    // Endpoint 0 at address 1 on the asynchronous list (address 0's is gone, after the doorbell), the interrupt
    // endpoint on the periodic one in every frame.
    let (asynchronous, periodic, doorbells) = with(|m| (m.async_heads(), (0..1024).map(|f| m.periodic_heads(f)).collect::<Vec<_>>(), m.doorbells));
    assert_eq!(asynchronous.iter().map(|h| (h.1, h.2)).collect::<Vec<_>>(), vec![(0, 0), (1, 0)], "{:X?}", asynchronous);
    assert!(doorbells >= 1);
    assert!(periodic.iter().all(|f| f.iter().map(|h| (h.1, h.2)).collect::<Vec<_>>() == vec![(0, 0), (1, 1)]), "{:X?}", periodic[0]);
    // Twelve reports while nothing collects them: the ring of eight qTDs takes eight, the device keeps the rest (NAK),
    // and all twelve come in order, none twice.
    let qh = bus.pipe_of(index, 0x81).expect("a queue head for the interrupt endpoint");
    assert!(bus.hc.arm(qh, 8, None));
    let armed = bus.hc.armed(qh).unwrap();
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
    // Nothing more: no report, the device NAKs.
    run(30); bus.hc.pump();
    assert_eq!(bus.hc.take_reports(armed, |_| ()), Ok(0));
    // A class request with a data stage OUT (the lights' SET_REPORT): the byte reaches the device.
    bus.hc.small(1)[0] = 2;
    assert_eq!(bus.control(index, 0x21, 0x09, 0x0200, 0, 1), Ok(1));
    assert_eq!(on_port(1, |d| (d.requests.last().copied(), d.control.is_none())), (Some([0x21, 0x09, 0, 2, 0, 0, 1, 0]), true));
    nothing_wrong();
    // Unplugged: the device goes, with both its queue heads off the schedules; a doorbell for the asynchronous one.
    unplug(1);
    bus.scan();
    assert!(said("[USB] EHCI 0 PORT 1: DISCONNECTED") && said("[USB] EHCI 0 DEVICE 1 GONE"), "{:#?}", logged());
    let (asynchronous, periodic, after) = with(|m| (m.async_heads(), m.periodic_heads(0), m.doorbells));
    assert_eq!(asynchronous.len(), 1);
    assert_eq!(periodic.len(), 1);
    assert!(after > doorbells);
    run(20);
    nothing_wrong();
    // Plugged into the other port, it is set up again at the address it left.
    plug(2, Device::keyboard(Speed::High));
    bus.scan();
    assert!(said("[USB] EHCI 0 0627:0001 ADDRESS 1 (HIGH SPEED)"));
    nothing_wrong();
}

#[test]
fn a_stick_moves_bulk_data_with_its_toggles_in_step() {
    let mut bus = bus(2, 0);
    plug(2, Device::stick(Speed::High));
    bus.scan();
    assert!(said("[USB] EHCI 0 46F4:0001 ADDRESS 1 (HIGH SPEED)"), "{:#?}", logged());
    let index = index_of(&bus, 1);
    let (bulk_in, bulk_out) = (bus.pipe_of(index, 0x81).unwrap(), bus.pipe_of(index, 0x02).unwrap());
    // Both bulk endpoints on the asynchronous list: 512-byte packets, toggles from the queue head, a NAK reload.
    let heads = with(|m| m.async_heads().iter().map(|&(at, a, e)| (a, e, m.rd(at + 4))).collect::<Vec<_>>());
    for endpoint in [1, 2] {
        let c = heads.iter().find(|h| h.0 == 1 && h.1 == endpoint).expect("on the list").2;
        assert_eq!((c >> 16 & 0x7FF, c >> 14 & 1, c >> 28), (512, 0, 4), "endpoint {}: {:08X}", endpoint, c);
    }
    // 40 000 bytes out: three qTDs (16 KiB each at most), 79 packets, toggles carried from one to the next; then 512
    // more, which must begin with the toggle the last left.
    let pattern: Vec<u8> = (0..40_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
    bus.hc.data(pattern.len()).copy_from_slice(&pattern);
    assert_eq!(bus.hc.bulk(bulk_out, false, pattern.len()), Ok(40_000));
    bus.hc.data(512).fill(0xA5);
    assert_eq!(bus.hc.bulk(bulk_out, false, 512), Ok(512));
    let out = on_port(2, |d| core::mem::take(&mut d.bulk_out));
    assert_eq!(&out[..40_000], &pattern[..]);
    assert!(out[40_000..].iter().all(|&b| b == 0xA5) && out.len() == 40_512);
    nothing_wrong();
    // 20 000 bytes in, the last packet short; then a transfer that the device ends early with a short packet.
    on_port(2, |d| d.bulk_in.extend(pattern[..20_000].iter().copied()));
    assert_eq!(bus.hc.bulk(bulk_in, true, 20_000), Ok(20_000));
    assert_eq!(bus.hc.data(20_000), &pattern[..20_000]);
    on_port(2, |d| d.bulk_in.extend(0..100u8));
    assert_eq!(bus.hc.bulk(bulk_in, true, 4096), Ok(100));
    assert_eq!(bus.hc.data(100), &(0..100u8).collect::<Vec<_>>()[..]);
    nothing_wrong();
    // A stall: the transfer fails as xHCI names a stall (6) and the queue head starts again from DATA0; once the halt
    // is cleared on the device, data move again with the toggles in step.
    on_port(2, |d| { d.stalled.insert(0x81); });
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Err(6));
    assert_eq!(bus.control(index, 0x02, 1, 0, 0x81, 0), Ok(0));
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(9u8).take(600)));
    assert_eq!(bus.hc.bulk(bulk_in, true, 1024), Ok(600));
    nothing_wrong();
    // A stall after a try that was lost and repeated: the status still names the lost one, the tries left say a stall.
    on_port(2, |d| { d.stalled.insert(0x81); });
    with(|m| m.noise = true);
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Err(6));
    assert_eq!(bus.control(index, 0x02, 1, 0, 0x81, 0), Ok(0));
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(9u8).take(600)));
    assert_eq!(bus.hc.bulk(bulk_in, true, 1024), Ok(600));
    nothing_wrong();
    // A device that only NAKs: no answer in the wait's time (code 0), the queue head emptied and usable again.
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Err(0));
    assert_eq!(on_port(2, |d| d.toggle(0x81)), false);
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(3u8).take(512)));
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Ok(512));
    nothing_wrong();
}

/// A stick set up on a root port, and its bulk IN and OUT pipes.
fn a_stick() -> (ehci::Bus, usize, usize) {
    let mut bus = bus(2, 0);
    plug(2, Device::stick(Speed::High));
    bus.scan();
    let index = index_of(&bus, 1);
    let pipes = (bus.pipe_of(index, 0x81).unwrap(), bus.pipe_of(index, 0x02).unwrap());
    (bus, pipes.0, pipes.1)
}

#[test]
fn a_hid_interfaces_request_is_waited_for_a_second() {
    // 211-DRV-0008: usb_host serves nobody else meanwhile. Any other request has USB 2.0 9.2.6.1's 5 s.
    let (mut bus, ..) = a_stick();
    let index = index_of(&bus, 1);
    on_port(2, |d| d.deaf = true);
    for (brief, ms) in [(true, 1_000..1_100), (false, 5_000..5_100)] {
        bus.hc.brief = brief;
        let from = with(|m| m.now);
        assert_eq!(bus.control(index, 0x81, 6, 0x2200, 0, 52), Err(0));
        let took = with(|m| m.now) - from;
        assert!(ms.contains(&took), "{took} ms, brief {brief}");
    }
    on_port(2, |d| d.deaf = false);
    assert_eq!(bus.control(index, 0x80, 6, 0x0100, 0, 18), Ok(18));
    nothing_wrong();
}

#[test]
fn a_transfer_without_an_answer_leaves_the_toggles_in_step() {
    // 000-DRV-0175: `packets` go through, then the device only NAKs; the next transfer begins with the toggle the
    // device expects, whichever it is, IN and OUT.
    for packets in 0..4usize {
        let (mut bus, bulk_in, bulk_out) = a_stick();
        on_port(2, |d| d.bulk_in.extend(std::iter::repeat(3u8).take(packets * 512)));
        assert_eq!(bus.hc.bulk(bulk_in, true, 2048), Err(0));
        assert_eq!(on_port(2, |d| d.toggle(0x81)), packets % 2 == 1);
        on_port(2, |d| d.bulk_in.extend(std::iter::repeat(4u8).take(1024)));
        assert_eq!(bus.hc.bulk(bulk_in, true, 1024), Ok(1024));
        assert!(bus.hc.data(1024).iter().all(|&b| b == 4));
        nothing_wrong();
        on_port(2, |d| d.nak_out = Some(packets));
        bus.hc.data(2048).fill(5);
        assert_eq!(bus.hc.bulk(bulk_out, false, 2048), Err(0));
        on_port(2, |d| { d.nak_out = None; assert_eq!(d.bulk_out.len(), packets * 512); d.bulk_out.clear(); });
        bus.hc.data(1024).fill(6);
        assert_eq!(bus.hc.bulk(bulk_out, false, 1024), Ok(1024));
        assert!(on_port(2, |d| core::mem::take(&mut d.bulk_out)) == [6; 1024], "a packet taken for a repeat");
        nothing_wrong();
    }
}

#[test]
fn a_packet_lost_three_times_leaves_the_toggles_in_step() {
    // The queue head halts with a transaction error; the device keeps its toggle, for it was not told of anything.
    for packets in 0..4u32 {
        let (mut bus, bulk_in, bulk_out) = a_stick();
        on_port(2, |d| d.bulk_in.extend(std::iter::repeat(3u8).take(2048)));
        with(|m| m.lose = Some(packets));
        assert_eq!(bus.hc.bulk(bulk_in, true, 2048), Err(4));
        assert_eq!(bus.hc.bulk(bulk_in, true, 2048 - packets as usize * 512), Ok(2048 - packets as usize * 512));
        with(|m| m.lose = Some(packets));
        bus.hc.data(2048).fill(5);
        assert_eq!(bus.hc.bulk(bulk_out, false, 2048), Err(4));
        on_port(2, |d| d.bulk_out.clear());
        bus.hc.data(1024).fill(6);
        assert_eq!(bus.hc.bulk(bulk_out, false, 1024), Ok(1024));
        assert!(on_port(2, |d| core::mem::take(&mut d.bulk_out)) == [6; 1024], "a packet taken for a repeat");
        nothing_wrong();
    }
}

// 000-DRV-0181: a device its client asks to be set up anew, on a root port that stays enabled and behind a hub: reset once,
// a new generation (every handle of the old one ends), its data moving again from DATA0; its neighbour is not touched.
#[test]
fn a_device_set_up_anew_is_reset_on_its_port() {
    let (mut bus, bulk_in, _) = a_stick();
    on_port(2, |d| d.bulk_in.extend([1u8; 512]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Ok(512)); // the next would be DATA1
    let index = index_of(&bus, 1);
    let (generation, resets) = (bus.devices[index].unwrap().generation, on_port(2, |d| d.resets));
    bus.reset(index);
    assert!(bus.devices.iter().all(Option::is_none));
    bus.scan();
    let index = index_of(&bus, 1);
    assert_eq!(on_port(2, |d| (d.resets, d.configured)), (resets + 1, 1));
    assert_ne!(bus.devices[index].unwrap().generation, generation);
    let bulk_in = bus.pipe_of(index, 0x81).unwrap();
    on_port(2, |d| d.bulk_in.extend([2u8; 13]));
    assert_eq!(bus.hc.bulk(bulk_in, true, 13), Ok(13));
    bus.scan(); // nothing more is reset
    assert_eq!(on_port(2, |d| d.resets), resets + 1);
    nothing_wrong();
    let mut bus = self::bus(1, 0);
    plug(1, Device::hub(2));
    for port in [1, 2] { plug_behind(1, port, Device::stick(Speed::High)); }
    for _ in 0..3 { bus.scan(); }
    let before = [behind(1, 1, |d| d.resets), behind(1, 2, |d| d.resets)];
    let index = index_of(&bus, behind(1, 2, |d| d.address));
    bus.reset(index);
    bus.scan();
    assert_eq!([behind(1, 1, |d| d.resets), behind(1, 2, |d| d.resets)], [before[0], before[1] + 1]);
    assert_eq!(behind(1, 2, |d| d.configured), 1);
    nothing_wrong();
}

#[test]
fn a_transfer_ends_with_its_device() {
    // 211-DRV-0021: a stick pulled out while a transfer waits for it. The wait ends as the port says so, on a controller
    // that ends the transfer itself and on one that never does; behind a hub's port the controller's own end is what there is.
    for silent in [false, true] {
        for control in [false, true] {
            let (mut bus, bulk_in, _) = a_stick();
            let index = index_of(&bus, 1);
            with(|m| { m.silent = silent; m.pull = Some((m.now + 700, 2, 0)); });
            let from = with(|m| m.now);
            if control { on_port(2, |d| { d.deaf = true; }); }
            let end = if control { bus.control(index, 0x80, 6, 0x0100, 0, 18).unwrap_err() } else { bus.bulk(index, bulk_in, true, 2048).unwrap_err() };
            let took = with(|m| m.now) - from;
            assert!((700..760).contains(&took), "{took} ms, silent {silent}, control {control}");
            assert_eq!(end, if silent { classes::GONE } else { 4 });
            if control { bus.scan(); } // a bulk transfer's end has the port asked at once
            assert!(said("DEVICE 1 GONE") && bus.pipe_of(index, 0x81).is_none());
            // What was given up is free again: another stick there works, its toggles in step.
            plug(2, Device::stick(Speed::High));
            bus.scan();
            let index = index_of(&bus, 1);
            let pipe = bus.pipe_of(index, 0x81).unwrap();
            on_port(2, |d| d.bulk_in.extend(std::iter::repeat(9u8).take(1024)));
            assert_eq!(bus.bulk(index, pipe, true, 1024), Ok(1024));
            nothing_wrong();
        }
    }
    // Behind a hub, as every device of the MacBook Pro is: the controller ends the transfer, and the hub's port is asked at
    // once, the next look at all ports or not.
    let mut bus = bus(2, 0);
    plug(1, Device::hub(4));
    bus.scan();
    plug_behind(1, 3, Device::stick(Speed::High));
    for _ in 0..4 { run(300); bus.hc.pump(); bus.scan(); }
    let index = index_of(&bus, 2);
    let bulk_in = bus.pipe_of(index, 0x81).unwrap();
    with(|m| m.pull = Some((m.now + 300, 1, 3)));
    let from = with(|m| m.now);
    assert_eq!(bus.bulk(index, bulk_in, true, 2048), Err(4));
    let took = with(|m| m.now) - from;
    assert!((300..400).contains(&took), "{took} ms");
    assert!(said("DEVICE 2 GONE") && bus.pipe_of(index, 0x81).is_none(), "{:#?}", logged());
    assert!(!said("DEVICE 1 GONE"));
    nothing_wrong();
    // A packet lost with the device still there removes nothing; a device that only says NAK is waited for as long as before.
    let (mut bus, bulk_in, _) = a_stick();
    let index = index_of(&bus, 1);
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(9u8).take(512)));
    with(|m| m.lose = Some(0));
    assert_eq!(bus.bulk(index, bulk_in, true, 512), Err(4));
    assert_eq!((bus.pipe_of(index, 0x81), bus.bulk(index, bulk_in, true, 512)), (Some(bulk_in), Ok(512)));
    let from = with(|m| m.now);
    assert_eq!(bus.bulk(index, bulk_in, true, 512), Err(0));
    assert!(with(|m| m.now) - from >= 30_000);
}

// 000-DRV-0177: a polled endpoint that failed is polled again once its interface is claimed anew, as on xHCI (213-DRV-0131).
#[test]
fn a_polled_endpoint_that_failed_is_polled_again_for_its_next_owner() {
    for before in 0..3u8 {
        for stall in [false, true] {
            let mut bus = bus(2, 0);
            plug_one(Device::keyboard(Speed::High));
            bus.scan();
            let index = index_of(&bus, 1);
            let pipe = bus.pipe_of(index, 0x81).unwrap();
            assert!(bus.hc.arm(pipe, 8, None));
            let armed = bus.hc.armed(pipe).unwrap();
            let press = |keys: std::ops::Range<u8>| on_first(|d| for k in keys { d.reports.push_back(vec![0, 0, k, 0, 0, 0, 0, 0]); });
            let collect = |bus: &mut ehci::Bus| { let mut got = Vec::new(); for _ in 0..8 { run(4); bus.hc.pump(); if bus.hc.take_reports(armed, |r| got.push(r[2])).is_err() { return (got, false); } } (got, true) };
            // Nothing failed: nothing is done and nothing said, though a claim asks.
            bus.revive(index, 0x81);
            press(0..before);
            assert_eq!(collect(&mut bus), ((0..before).collect(), true));
            assert!(!said("POLLED AGAIN"));
            if stall { on_first(|d| { d.stalled.insert(0x81); }); } else { with(|m| m.lose = Some(0)); }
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
                with(|m| m.lose = Some(0));
                press(k..k + 1);
                assert_eq!(collect(&mut bus), (vec![], false));
                bus.revive(index, 0x81);
                assert_eq!(collect(&mut bus), (vec![k], true));
            }
            assert!(logged().iter().filter(|l| l.contains("POLLED AGAIN")).count() < 12 && logged().iter().filter(|l| l.contains("FAILED")).count() < 12, "{:#?}", logged());
            nothing_wrong();
            // Taken out while failed: gone as ever, and the next device is set up.
            with(|m| m.lose = Some(0));
            press(1..2);
            assert_eq!(collect(&mut bus), (vec![], false));
            with(|m| { m.lose = None; }); unplug(1);
            bus.scan();
            assert!(bus.hc.armed(pipe).is_none());
            bus.revive(index, 0x81);
            plug_one(Device::keyboard(Speed::High));
            bus.scan();
            assert_eq!(index_of(&bus, 1), index);
            nothing_wrong();
        }
    }
}
fn plug_one(device: Device) { plug(1, device); }
fn on_first<R>(f: impl FnOnce(&mut Device) -> R) -> R { on_port(1, f) }

// 205-DRV-0169: a bulk camera's endpoint kept polled. What the driver holds of it, as `isochronous` gives it: each
// transfer's bytes and whether it is an error.
fn taken(bus: &mut ehci::Bus, qh: usize) -> Vec<(Vec<u8>, bool)> {
    let mut out = vec![0; 60 * 1024];
    let mut transfers = Vec::new();
    loop {
        let n = bus.hc.take_polled(qh, &mut out).expect("the endpoint is polled");
        if n == 0 { return transfers; }
        let mut at = 0;
        while at < n {
            let head = u16::from_le_bytes([out[at], out[at + 1]]);
            let len = (head & 0x7FFF) as usize;
            transfers.push((out[at + 2..at + 2 + len].to_vec(), head & 0x8000 != 0));
            at += 2 + len;
        }
    }
}
// Payloads put together again from the transfers: a short one ends each.
fn joined(transfers: &[(Vec<u8>, bool)]) -> Vec<Vec<u8>> {
    let mut payloads = vec![Vec::new()];
    for (bytes, error) in transfers {
        assert!(!error, "a transfer in error");
        payloads.last_mut().unwrap().extend_from_slice(bytes);
        if bytes.len() < usb::BULK_STREAM_BYTES { payloads.push(Vec::new()); }
    }
    assert_eq!(payloads.pop(), Some(Vec::new()), "a payload without its end");
    payloads
}
fn payload(seed: usize, length: usize) -> Vec<u8> { (0..length).map(|i| (i * 13 + i / 509 + seed * 31) as u8).collect() }
fn camera(bus: &mut ehci::Bus) -> (usize, usize, usize) {
    plug(2, Device::stick(Speed::High));
    bus.scan();
    let index = index_of(bus, 1);
    (index, bus.pipe_of(index, 0x81).unwrap(), bus.pipe_of(index, 0x02).unwrap())
}

#[test]
fn a_bulk_camera_is_kept_polled_and_its_payloads_come_whole_and_in_order() {
    let mut bus = bus(2, 0);
    let (index, input, output) = camera(&mut bus);
    // Data moved before leave the toggle at DATA1: the ring goes on from it.
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(1u8).take(512)));
    assert_eq!(bus.hc.bulk(input, true, 512), Ok(512));
    assert!(on_port(2, |d| d.toggle(0x81)));
    assert_eq!(bus.hc.start_polled(input), Ok(64));
    assert_eq!(bus.hc.start_polled(input), Ok(64), "started again, it runs on");
    assert!(bus.hc.polled(input) && bus.hc.polling() && !bus.hc.polled(output));
    // Payloads shorter than a page, of whole pages (an empty transfer ends them), and of 65536 bytes as the GDZS cameras
    // commit to: three times the ring's 64 pages in all, looked at every 2 ms.
    let lengths = [12, 5000, 4096, 512, 8192, 65536, 4095, 65536, 4097, 0, 65536, 65536, 300_000, 65536, 100_000];
    let sent: Vec<Vec<u8>> = lengths.iter().enumerate().map(|(k, &n)| payload(k, n)).collect();
    on_port(2, |d| d.payloads.extend(sent.iter().cloned()));
    let mut got = Vec::new();
    for _ in 0..200 { run(2); got.extend(taken(&mut bus, input)); }
    assert!(joined(&got) == sent, "the payloads differ");
    nothing_wrong();
    // While another endpoint's transfer is waited for (a NAKed one waits its whole time), the spill takes the camera's.
    on_port(2, |d| d.payloads.extend((0..10).map(|k| payload(k, 65536))));
    bus.hc.data(1024).fill(0x5A);
    assert_eq!(bus.hc.bulk(output, false, 1024), Ok(1024));
    assert_eq!(bus.control(index, 0x80, 0, 0, 0, 2), Ok(2));
    let mut got = Vec::new();
    for _ in 0..100 { run(2); got.extend(taken(&mut bus, input)); }
    assert!(joined(&got) == (0..10).map(|k| payload(k, 65536)).collect::<Vec<_>>());
    // Its end: the numbers, the descriptors free, and the endpoint read by waiting transfers with its toggle in step.
    let s = bus.hc.stop_polled(input).expect("it was polled");
    assert_eq!((s.bytes, s.errors, s.full, s.left), (sent.iter().map(Vec::len).sum::<usize>() as u64 + 655_360, 0, 0, 0));
    assert!(bus.hc.stop_polled(input).is_none() && bus.hc.take_polled(input, &mut [0; 8]).is_none());
    for _ in 0..3 {
        on_port(2, |d| d.bulk_in.extend(std::iter::repeat(7u8).take(700)));
        assert_eq!(bus.hc.bulk(input, true, 4096), Ok(700));
    }
    nothing_wrong();
}

#[test]
fn a_client_that_does_not_read_a_polled_camera_loses_nothing() {
    // The spill's bound (1 MiB) and then the ring fill, the device waits, and all of it comes once the client reads.
    let mut bus = bus(2, 0);
    let (_, input, _) = camera(&mut bus);
    assert_eq!(bus.hc.start_polled(input), Ok(64));
    let sent: Vec<Vec<u8>> = (0..30).map(|k| payload(k, 65536)).collect();
    on_port(2, |d| d.payloads.extend(sent.iter().cloned()));
    for _ in 0..200 { run(2); bus.hc.pump(); }
    assert!(on_port(2, |d| !d.payloads.is_empty()), "the device waits");
    let mut got = Vec::new();
    for _ in 0..200 { run(2); got.extend(taken(&mut bus, input)); }
    assert!(joined(&got) == sent, "the payloads differ");
    let s = bus.hc.stop_polled(input).unwrap();
    assert!(s.full > 0 && s.spilled <= 1 << 20 && s.spilled > (1 << 20) - 4098, "{:?}", s);
    nothing_wrong();
}

#[test]
fn a_polled_camera_that_stalls_runs_again_once_its_halt_is_cleared() {
    let mut bus = bus(2, 0);
    let (index, input, _) = camera(&mut bus);
    assert_eq!(bus.hc.start_polled(input), Ok(64));
    // One packet first, so the toggle the halt resets is DATA1.
    on_port(2, |d| d.payloads.push_back(payload(1, 100)));
    run(4);
    on_port(2, |d| { d.stalled.insert(0x81); d.payloads.push_back(payload(2, 9000)); });
    run(4);
    assert_eq!(taken(&mut bus, input), vec![(payload(1, 100), false), (Vec::new(), true)]);
    assert_eq!(bus.hc.polled_halted(input), Some(6), "a stall as xHCI names it");
    run(20);
    assert_eq!(taken(&mut bus, input), vec![], "one error for one halt");
    // What usb_host's `isochronous` does then: the halt cleared, and the ring armed anew from DATA0 with it.
    assert_eq!(bus.control(index, 0x02, 1, 0, 0x81, 0), Ok(0));
    assert_eq!(bus.hc.polled_halted(input), None);
    run(10);
    assert_eq!(joined(&taken(&mut bus, input)), vec![payload(2, 9000)]);
    // A client's own CLEAR_FEATURE, and a SET_INTERFACE, in a running stream: both sides at DATA0 again.
    for _ in 0..2 {
        on_port(2, |d| d.payloads.push_back(payload(3, 100)));
        run(4);
        assert_eq!(joined(&taken(&mut bus, input)), vec![payload(3, 100)]);
        assert_eq!(bus.control(index, 0x02, 1, 0, 0x81, 0), Ok(0));
    }
    on_port(2, |d| d.payloads.push_back(payload(4, 70_000)));
    run(20);
    assert_eq!(joined(&taken(&mut bus, input)), vec![payload(4, 70_000)]);
    assert_eq!(bus.hc.stop_polled(input).unwrap().errors, 1);
    nothing_wrong();
    // A camera unplugged while polled: the ring goes with its queue head, and the next device finds everything free.
    assert_eq!(bus.hc.start_polled(input), Ok(64));
    unplug(2);
    for _ in 0..4 { run(10); bus.hc.pump(); bus.scan(); }
    assert!(!bus.hc.polling() && bus.pipe_of(index, 0x81).is_none());
    let (_, input, _) = camera(&mut bus);
    assert_eq!(bus.hc.start_polled(input), Ok(64));
    on_port(2, |d| d.payloads.push_back(payload(5, 5000)));
    run(10);
    assert_eq!(joined(&taken(&mut bus, input)), vec![payload(5, 5000)]);
}

// 205-DRV-0170: the packets a stream has, as `isochronous` gives them, none in error.
fn packets(bus: &mut ehci::Bus, address: u8, endpoint: u8) -> Vec<Vec<u8>> {
    let mut out = vec![0; 60 * 1024];
    let mut got = Vec::new();
    loop {
        let n = bus.hc.take_iso(address, endpoint, &mut out).expect("the stream runs");
        if n == 0 { return got; }
        let mut at = 0;
        while at < n {
            let head = u16::from_le_bytes([out[at], out[at + 1]]) as usize;
            assert!(head & 0x8000 == 0, "a packet in error");
            got.push(out[at + 2..at + 2 + head].to_vec());
            at += 2 + head;
        }
    }
}

// 000-DRV-0181: behind a hub, a device whose port was reset for its next owner gets a second try, and a hub that did not
// answer once is asked again: with one try the stick was gone until it was plugged in anew.
#[test]
fn behind_a_hub_a_device_gets_a_second_try_and_a_silent_hub_is_asked_again() {
    let mut bus = bus(1, 0);
    plug(1, Device::hub(2));
    for port in [1, 2] { plug_behind(1, port, Device::stick(Speed::High)); }
    for _ in 0..3 { bus.scan(); }
    let stick = |bus: &ehci::Bus| { let address = behind(1, 2, |d| d.address); (0..16).find(|&i| address != 0 && bus.devices[i].is_some() && bus.address_of(i) == address) };
    let scan = |bus: &mut ehci::Bus| { let from = with(|m| m.now); run(1); bus.hc.pump(); bus.scan(); with(|m| m.now) - from };
    // Silent for one try, of a second: the next scan sets it up.
    bus.reset(stick(&bus).unwrap());
    behind(1, 2, |d| d.deaf = true);
    let took = scan(&mut bus);
    assert!(said("PORT 2: DEVICE NOT SET UP (COMPLETION 0, TRY 1 OF 2)") && (1_000..1_500).contains(&took), "{took}: {:#?}", logged());
    behind(1, 2, |d| d.deaf = false);
    scan(&mut bus);
    assert!(stick(&bus).is_some(), "{:#?}", logged());
    // The hub silent for one question after a reset: the port is asked for again, its neighbour stays.
    bus.reset(stick(&bus).unwrap());
    on_port(1, |d| d.deaf = true);
    assert!((1_000..1_500).contains(&scan(&mut bus)) && stick(&bus).is_none());
    on_port(1, |d| d.deaf = false);
    scan(&mut bus);
    assert!(stick(&bus).is_some(), "{:#?}", logged());
    assert_eq!((0..16).filter(|&i| bus.devices[i].is_some()).count(), 3);
    // Silent in both tries: left alone from then on, at the sweeps too, until it is plugged in anew.
    bus.reset(stick(&bus).unwrap());
    behind(1, 2, |d| d.deaf = true);
    scan(&mut bus);
    assert!((5_000..5_500).contains(&scan(&mut bus)) && said("PORT 2: DEVICE NOT SET UP (COMPLETION 0, TRY 2 OF 2)"), "{:#?}", logged());
    for _ in 0..4 { run(2_000); assert!(scan(&mut bus) < 100); }
    unplug_behind(1, 2);
    for _ in 0..2 { run(300); bus.hc.pump(); bus.scan(); }
    plug_behind(1, 2, Device::stick(Speed::High));
    for _ in 0..2 { run(300); bus.hc.pump(); bus.scan(); }
    assert!(stick(&bus).is_some(), "{:#?}", logged());
    nothing_wrong();
}

#[test]
fn an_endpoint_whose_reports_are_read_is_not_kept_polled_as_well() {
    // Both at once left the queue head to the first one freed and 64 descriptors to nobody (the review of 000-DRV-0181).
    let (mut bus, input, _) = a_stick();
    assert!(bus.hc.arm(input, 64, None));
    assert_eq!(bus.hc.start_polled(input), Err("ITS REPORTS ARE READ ALREADY"));
    assert!(!bus.hc.polling());
}

#[test]
fn a_halted_descriptor_is_named_by_its_status() {
    // EHCI 1.0, tables 3-16 and 4-13: a missed complete-split of an IN halts with tries left, and is no stall.
    let (halted, tries, input) = (0x40, 3 << 10, 1 << 8);
    for (token, code) in [(halted | tries | input, 6), (halted | tries, 6), (halted | tries | input | 0x08, 6), (halted | tries | input | 0x04, 4), (halted | tries | 0x04, 6), (halted | input | 0x08, 4),
        (halted | input | 0x04, 4), (halted | input | 0x20, 2), (halted | tries | input | 0x10, 3)] {
        assert_eq!(ehci::code_of(token), code, "{token:#X}");
    }
}

#[test]
fn the_packet_after_lost_ones_carries_the_mark() {
    let mut bus = bus(1, 0);
    plug(1, Device::stick(Speed::High));
    bus.scan();
    assert_eq!(bus.hc.start_iso(1, 2, 256, 4), Ok(64));
    let give = |from: usize, count: usize| on_port(1, |d| for f in from..from + count { d.samples.entry(0x82).or_default().push_back(payload(f, 190)); });
    // The packets of a take, each with its mark.
    let take = |bus: &mut ehci::Bus| {
        let (mut out, mut got) = (vec![0u8; 1 << 16], Vec::new());
        let n = bus.hc.take_iso(1, 2, &mut out).expect("the stream runs");
        let mut at = 0;
        while at < n { let head = u16::from_le_bytes([out[at], out[at + 1]]); let length = (head & 0x7FFF) as usize; got.push((out[at + 2..at + 2 + length].to_vec(), head & 0x8000 != 0)); at += 2 + length; }
        got
    };
    // Looked at in time: no mark.
    give(0, 40);
    let mut got = Vec::new();
    for _ in 0..12 { run(5); got.extend(take(&mut bus)); }
    assert!(got.len() == 40 && got.iter().enumerate().all(|(n, (p, mark))| *p == payload(n, 190) && !mark), "{:?}", got.iter().map(|g| g.1).collect::<Vec<_>>());
    // Not looked at for longer than the ring: the first packet after the gap is marked, and none after it.
    run(100); let before = take(&mut bus);
    assert!(before.is_empty());
    give(40, 20);
    let mut got = Vec::new();
    for _ in 0..12 { run(5); got.extend(take(&mut bus)); }
    assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), (0..20).map(|n| n == 0).collect::<Vec<_>>());
    assert!(bus.hc.stop_iso(1, 2).unwrap().late > 0);
}

#[test]
fn a_microphone_streams_beside_a_camera_whichever_starts_first() {
    // The A733's capture stick: a camera's 3x1024 bytes every microframe and a microphone's 192 bytes a millisecond.
    for microphone_first in [false, true] {
        let mut bus = bus(1, 1);
        assert!(bus.hc.lend_tail(160 * 1024).is_some());
        plug(1, Device::stick(Speed::High));
        bus.scan();
        let (camera, microphone) = ((3, 0x0400 | (2 << 11), 1), (2, 256, 4));
        let start = |bus: &mut ehci::Bus, s: (u8, u16, u8)| assert_eq!(bus.hc.start_iso(1, s.0, s.1, s.2), Ok(64));
        let give = |from: usize, frames: usize| on_port(1, |d| for f in from..from + frames {
            for t in 0..8 { d.samples.entry(0x83).or_default().push_back(payload(f * 8 + t, if t == 7 { 700 } else { 3072 })); }
            d.samples.entry(0x82).or_default().push_back(payload(f, 192));
        });
        start(&mut bus, if microphone_first { microphone } else { camera });
        run(7);
        start(&mut bus, if microphone_first { camera } else { microphone });
        assert_eq!(bus.hc.start_iso(1, 4, 1024, 1), Err("TWO STREAMS RUN ON THIS CONTROLLER, OR A CAMERA'S"));
        // A hub's or a keyboard's queue heads stay on every frame behind both.
        assert!(with(|m| (0..1024).all(|f| m.periodic_heads(f).is_empty() == m.periodic_heads(0).is_empty())));
        run(4); packets(&mut bus, 1, 3); packets(&mut bus, 1, 2);
        give(0, 300);
        let (mut video, mut sound) = (Vec::new(), Vec::new());
        for _ in 0..80 { run(5); video.extend(packets(&mut bus, 1, 3)); sound.extend(packets(&mut bus, 1, 2)); }
        assert_eq!((video.len(), sound.len()), (2400, 300), "microphone first: {}", microphone_first);
        assert!(video.iter().enumerate().all(|(n, p)| *p == payload(n, if n % 8 == 7 { 700 } else { 3072 })), "the camera's packets");
        assert!(sound.iter().enumerate().all(|(n, p)| *p == payload(n, 192)), "the microphone's packets");
        // Either ends without the other: the one left goes on whole.
        let (ends, left) = if microphone_first { (3, 2) } else { (2, 3) };
        let s = bus.hc.stop_iso(1, ends).unwrap();
        assert_eq!((s.errors, s.dropped, s.late), (0, 0, 0));
        assert!(bus.hc.take_iso(1, ends, &mut [0; 8]).is_none() && bus.hc.stop_iso(1, ends).is_none());
        on_port(1, |d| d.samples.clear());
        give(1000, 100);
        let mut got = Vec::new();
        for _ in 0..30 { run(5); got.extend(packets(&mut bus, 1, left)); }
        assert_eq!(got.len(), if left == 3 { 800 } else { 100 });
        let s = bus.hc.stop_iso(1, left).unwrap();
        assert_eq!((s.errors, s.dropped, s.late), (0, 0, 0));
        nothing_wrong();
    }
}

#[test]
fn two_polled_cameras_and_a_wide_stream_share_the_region() {
    // As on the A733's second EHCI, the companion's loan taken: a stream of 3x1024 bytes a microframe keeps its 64 frames
    // beside two polled endpoints, in either order; a third is refused; what ended leaves nothing behind.
    let mut bus = bus(2, 0);
    assert!(bus.hc.lend_tail(160 * 1024).is_some());
    let (_, first, second) = camera(&mut bus);
    let wide = 0x0400 | (2 << 11);
    for round in 0..40 {
        if round % 2 == 0 { assert_eq!(bus.hc.start_iso(2, 3, wide, 1), Ok(64), "round {}", round); }
        assert_eq!((bus.hc.start_polled(first), bus.hc.start_polled(second)), (Ok(64), Ok(64)), "round {}", round);
        if round % 2 == 1 { assert_eq!(bus.hc.start_iso(2, 3, wide, 1), Ok(64), "round {}", round); }
        assert_eq!(bus.hc.start_polled(63), Err("TWO ENDPOINTS ARE POLLED ALREADY"));
        assert_eq!(bus.hc.start_iso(2, 4, 256, 4), Ok(64), "a microphone beside them, round {}", round);
        assert_eq!(bus.hc.lend_tail(4096), None);
        assert!(bus.hc.stop_iso(2, 3).is_some() && bus.hc.stop_iso(2, 4).is_some());
        bus.hc.forget(first); // its client gone
        assert!(bus.hc.stop_polled(second).is_some() && !bus.hc.polling());
    }
}

#[test]
fn full_and_low_speed_devices_go_to_the_companion() {
    // An Allwinner SoC's EHCI: one root port, an OHCI companion behind it.
    let mut bus = bus(1, 1);
    assert!(said("[USB] EHCI 0: 1 COMPANION CONTROLLERS OF 1 PORTS EACH"), "{:#?}", logged());
    plug(1, Device::keyboard(Speed::Full));
    bus.scan();
    assert!(said("[USB] EHCI 0 PORT 1: A FULL-SPEED DEVICE, HANDED TO THE COMPANION CONTROLLER"), "{:#?}", logged());
    let (owned, resets, handed) = with(|m| (m.ports[0].companion, m.ports[0].resets, m.ports[0].handed));
    assert_eq!((owned, resets, handed), (true, 1, 1));
    // Left to the companion: later scans neither reset the port nor count a failure.
    for _ in 0..4 { bus.scan(); }
    assert_eq!(with(|m| (m.ports[0].resets, m.ports[0].handed)), (1, 1));
    assert!(!said("DEVICE NOT SET UP"));
    // Unplugged, the port is EHCI's again: a high-speed stick there is EHCI's own.
    unplug(1);
    plug(1, Device::stick(Speed::High));
    bus.scan();
    assert!(said("[USB] EHCI 0 46F4:0001 ADDRESS 1 (HIGH SPEED)"), "{:#?}", logged());
    unplug(1);
    bus.scan();
    // A low-speed device is known by its line state and handed over unreset.
    plug(1, Device::keyboard(Speed::Low));
    let before = with(|m| m.ports[0].resets);
    bus.scan();
    assert!(said("[USB] EHCI 0 PORT 1: A LOW-SPEED DEVICE, HANDED TO THE COMPANION CONTROLLER"), "{:#?}", logged());
    assert_eq!(with(|m| (m.ports[0].resets, m.ports[0].companion)), (before, true));
    nothing_wrong();
}

#[test]
fn without_a_companion_a_full_speed_device_is_tried_and_left() {
    // An Intel chipset's EHCI: no companion; such a device is tried three times, then left until it is plugged again.
    let mut bus = bus(2, 0);
    plug(1, Device::keyboard(Speed::Full));
    for _ in 0..5 { bus.scan(); }
    assert!(said("[USB] EHCI 0 PORT 1: A FULL-SPEED DEVICE, NO COMPANION CONTROLLER"));
    assert!(said("TRY 3 OF 3") && !said("TRY 4 OF 3"));
    assert_eq!(with(|m| (m.ports[0].resets, m.ports[0].handed)), (3, 0));
    nothing_wrong();
}

#[test]
fn a_device_silent_from_the_start_is_waited_for_twice_a_second_then_five() {
    // 000-DRV-0185: usb_host serves nobody else in a try, so only the last has USB 2.0 9.2.6.1's 5 s. Then it is left alone.
    let mut bus = bus(2, 0);
    plug(1, Device::stick(Speed::High)); on_port(1, |d| d.deaf = true);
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
    plug(1, Device::stick(Speed::High));
    bus.scan();
    index_of(&bus, 1);
    nothing_wrong();
}

#[test]
fn a_region_the_controller_cannot_reach_is_refused() {
    // A 32-bit controller (the Allwinner SoCs' and QEMU's) and a region above 4 GiB: refused, never programmed.
    assert_eq!(controller(1, 1, false, 0x1_2000_0000).err(), Some("DMA REGION ABOVE 4 GIB FOR A 32-BIT CONTROLLER"));
    assert_eq!(controller(1, 1, false, 0xFFFF_0000).err(), Some("DMA REGION CROSSES A 4 GIB LINE"));
    assert_eq!(with(|m| m.running()), false);
}

#[test]
fn the_regions_tail_is_lent_to_the_companion() {
    // An Allwinner SoC's EHCI lends its region's last bytes to its OHCI (usb_host/src/main.rs, 100004-DRV-0067), from a
    // page's start; the isochronous stream keeps the rest, and no second loan takes what the stream needs.
    let mut bus = bus(1, 1);
    let tail = 96 * 1024 + 100;
    assert_eq!(bus.hc.lend_tail(tail), Some((mind::usb::EHCI_DMA_BYTES - tail) & !0xFFF));
    assert_eq!(bus.hc.lend_tail(mind::usb::EHCI_DMA_BYTES - 0x20000), None);
    nothing_wrong();
}

// 205-DRV-0157: a high-bandwidth stream (3x1024 bytes a microframe, the 534D:2109 at its setting 3) keeps 64 frames of
// iTDs (64 ms) after the companion's loan; the 16 of the old region fell behind 850 times in 10 s on the A733.
#[test]
fn a_high_bandwidth_stream_keeps_64_frames_beside_the_companion() {
    let mut bus = bus(1, 1);
    // About what the A733's OHCI borrows (usb_host/src/ohci.rs, DMA_BYTES): its data and a bulk buffer.
    assert!(bus.hc.lend_tail(160 * 1024).is_some());
    let packet = 0x0400 | (2 << 11); // 1024 bytes, three transactions a microframe
    assert_eq!(bus.hc.start_iso(2, 3, packet, 1), Ok(64));
    assert!(bus.hc.stop_iso(2, 3).is_some());
}

#[test]
fn the_a733s_registers_as_mob_read_them_are_taken() {
    // Its operational registers 0x10 in, one root port, one companion of one port (its OHCI), 32-bit DMA.
    let hc = controller_with(1, 1, false, BASE, a733).expect("the A733's EHCI starts");
    assert_eq!(with(|m| (m.read(0), m.read(4), m.read(8))), (0x0100_0010, 0x0000_1101, 0x0000_A026));
    let mut bus = ehci::Bus::new(hc, 1);
    assert_eq!((bus.hc.ports, bus.hc.companions, bus.hc.per_companion), (1, 1, 1));
    assert!(said("[USB] EHCI 1: 1 PORTS") && said("[USB] EHCI 1: 1 COMPANION CONTROLLERS OF 1 PORTS EACH"), "{:#?}", logged());
    let (cmd, configured, writes) = with(|m| (m.cmd, m.configured, m.writes));
    assert_eq!(cmd & 0x31, 0x31, "running, both schedules on");
    assert!(configured && writes > 0);
    // A full-speed receiver straight in the root port goes to the companion OHCI.
    plug(1, Device::keyboard(Speed::Full));
    bus.scan();
    assert!(said("[USB] EHCI 1 PORT 1: A FULL-SPEED DEVICE, HANDED TO THE COMPANION CONTROLLER"), "{:#?}", logged());
    assert_eq!(with(|m| (m.ports[0].companion, m.ports[0].handed)), (true, 1));
    // No CTRLDSSEGMENT on a 32-bit controller (the model notes it), and a region above 4 GiB refused.
    nothing_wrong();
    assert_eq!(controller_with(1, 1, false, 0x1_2000_0000, a733).err(), Some("DMA REGION ABOVE 4 GIB FOR A 32-BIT CONTROLLER"));
}

#[test]
fn a_controller_that_reads_as_absent_is_never_written() {
    // Clocks or reset off: every register reads zeros or ones; refused, with no register written.
    const ABSENT: &str = "NO EHCI REGISTERS THERE (CAPLENGTH, HCIVERSION OR THE PORTS OUT OF RANGE)";
    for value in [0, u32::MAX] {
        assert_eq!(controller_with(1, 1, false, BASE, |m| m.absent = Some(value)).err(), Some(ABSENT), "{:08X}", value);
        assert_eq!(with(|m| m.writes), 0);
    }
    // No HCIVERSION, a CAPLENGTH off a register or inside the capability registers, a window short of the ports.
    for first in [0x0000_0010, 0xFFFF_0020, 0x0100_0012, 0x0100_0008] {
        assert_eq!(controller_with(1, 1, false, BASE, |m| m.first = first).err(), Some(ABSENT), "{:08X}", first);
        assert_eq!(with(|m| m.writes), 0);
    }
    assert_eq!(controller_with(1, 1, false, BASE, |m| { a733(m); m.window = 0x54; }).err(), Some(ABSENT));
    assert_eq!(with(|m| m.writes), 0);
    nothing_wrong();
    // The A733's in the vendor tree's 0xFFF bytes, and in just its registers' 0x58, starts.
    assert!(controller_with(1, 1, false, BASE, |m| { a733(m); m.window = 0xFFF; }).is_ok());
    assert!(controller_with(1, 1, false, BASE, |m| { a733(m); m.window = 0x58; }).is_ok());
    nothing_wrong();
}

#[test]
fn a_receiver_behind_a_high_speed_hub_is_reached_by_split_transactions() {
    // The A733 board's EHCI1 (MOB, 2026-12-11): a high-speed hub, the receiver, a low-speed keyboard and a stick behind it.
    let mut bus = ehci::Bus::new(controller_with(1, 1, false, BASE, a733).expect("the A733's EHCI starts"), 1);
    plug(1, Device::hub(4));
    plug_behind(1, 2, Device::keyboard(Speed::Full));
    plug_behind(1, 3, Device::keyboard(Speed::Low));
    plug_behind(1, 4, Device::stick(Speed::High));
    bus.scan();
    // The hub is EHCI's own, never the companion's; the devices behind it are set up through it.
    assert!(said("[USB] EHCI 1 1A40:0101 ADDRESS 1 (HIGH SPEED) HUB"), "{:#?}", logged());
    assert_eq!(with(|m| m.ports[0].handed), 0);
    for line in ["[USB] EHCI 1 0627:0001 ADDRESS 2 (FULL SPEED)", "[USB] EHCI 1 0627:0001 ADDRESS 3 (LOW SPEED)", "[USB] EHCI 1 46F4:0001 ADDRESS 4 (HIGH SPEED)",
                 "[USB] EHCI 1 DEVICE 2: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 2",
                 "[USB] EHCI 1 DEVICE 3: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 3"] {
        assert!(said(line), "{}: {:#?}", line, logged());
    }
    assert!(!said("DEVICE 1: SPLIT") && !said("DEVICE 4: SPLIT"));
    let field = |word: u32, shift: u32, bits: u32| word >> shift & ((1 << bits) - 1);
    // The receiver's interrupt endpoint: EPS 0, 8 bytes, no NAK reload; hub 1 port 2, start-split 0, complete-splits 2-4.
    let (c, k) = words(2, 1, true).expect("the receiver's interrupt queue head in frame 0");
    assert_eq!((field(c, 12, 2), field(c, 16, 11), field(c, 27, 1), field(c, 28, 4)), (0, 8, 0, 0), "{:08X}", c);
    assert_eq!((field(k, 0, 8), field(k, 8, 8), field(k, 16, 7), field(k, 23, 7), field(k, 30, 2)), (0x01, 0x1C, 1, 2, 1), "{:08X}", k);
    // Its endpoint 0: the control endpoint flag, the toggles from the qTDs, the same translator, no S-mask.
    let (c, k) = words(2, 0, false).expect("the receiver's control queue head");
    assert_eq!((field(c, 12, 2), field(c, 14, 1), field(c, 27, 1), field(c, 28, 4)), (0, 1, 1, 0), "{:08X}", c);
    assert_eq!((field(k, 0, 8), field(k, 16, 7), field(k, 23, 7)), (0, 1, 2), "{:08X}", k);
    // The low-speed keyboard: EPS 1, port 3.
    let (c, k) = words(3, 1, true).expect("the low-speed keyboard's queue head");
    assert_eq!((field(c, 12, 2), field(k, 16, 7), field(k, 23, 7), field(k, 8, 8)), (1, 1, 3, 0x1C), "{:08X} {:08X}", c, k);
    // The hub's status endpoint and the stick's bulk one: high speed, no translator, no complete-splits.
    let (c, k) = words(1, 1, true).expect("the hub's status queue head");
    assert_eq!((field(c, 12, 2), field(k, 0, 8), field(k, 8, 8), field(k, 16, 14)), (2, 0x01, 0, 0), "{:08X} {:08X}", c, k);
    let (c, k) = words(4, 1, false).expect("the stick's bulk IN queue head");
    assert_eq!((field(c, 12, 2), field(c, 28, 4), field(k, 16, 14)), (2, 4, 0), "{:08X} {:08X}", c, k);
    // The receiver's and the keyboard's reports come in through the translator, in order.
    let (receiver, keyboard) = (index_of(&bus, 2), index_of(&bus, 3));
    let (rq, kq) = (bus.pipe_of(receiver, 0x81).unwrap(), bus.pipe_of(keyboard, 0x81).unwrap());
    assert!(bus.hc.arm(rq, 8, None) && bus.hc.arm(kq, 8, None));
    let (ra, ka) = (bus.hc.armed(rq).unwrap(), bus.hc.armed(kq).unwrap());
    behind(1, 2, |d| for k in 0..6u8 { d.reports.push_back(vec![0, 0, 4 + k, 0, 0, 0, 0, 0]); });
    behind(1, 3, |d| d.reports.push_back(vec![0, 0, 0x28, 0, 0, 0, 0, 0]));
    let before = with(|m| m.splits);
    run(20);
    bus.hc.pump();
    let (mut got, mut other) = (Vec::new(), Vec::new());
    assert_eq!(bus.hc.take_reports(ra, |r| got.push(r[2])), Ok(6));
    assert_eq!(bus.hc.take_reports(ka, |r| other.push(r[2])), Ok(1));
    assert_eq!((got, other), ((4..10).collect::<Vec<u8>>(), vec![0x28]));
    assert!(with(|m| m.splits) > before);
    // The lights' SET_REPORT, a control transfer with an OUT data stage, through the translator.
    bus.hc.small(1)[0] = 2;
    assert_eq!(bus.control(receiver, 0x21, 0x09, 0x0200, 0, 1), Ok(1));
    assert_eq!(behind(1, 2, |d| (d.requests.last().copied(), d.control.is_none())), (Some([0x21, 0x09, 0, 2, 0, 0, 1, 0]), true));
    // The stick behind the same hub moves bulk data at high speed.
    behind(1, 4, |d| d.bulk_in.extend(std::iter::repeat(7u8).take(600)));
    assert_eq!(bus.hc.bulk(bus.pipe_of(index_of(&bus, 4), 0x81).unwrap(), true, 1024), Ok(600));
    nothing_wrong();
    // The receiver taken out: the hub's status endpoint names the port, and the device goes with its queue heads.
    unplug_behind(1, 2);
    run(10);
    bus.hc.pump();
    bus.scan();
    assert!(said("[USB] EHCI 1 DEVICE 2 GONE"), "{:#?}", logged());
    assert!(words(2, 1, true).is_none() && words(2, 0, false).is_none());
    // Put back, it is set up again through the translator.
    plug_behind(1, 2, Device::keyboard(Speed::Full));
    run(10);
    bus.hc.pump();
    bus.scan();
    assert_eq!(logged().iter().filter(|l| l.contains("DEVICE 2: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 2")).count(), 2, "{:#?}", logged());
    nothing_wrong();
}

// The MacBook Pro's Bluetooth controller, 05AC:8286, as it described itself on 2026-12-30 (700-DRV-0178): the HCI
// interface under the vendor's class, the synchronous channels' under Bluetooth's.
const APPLE_BLUETOOTH: [u8; 18] = [0x12, 0x01, 0x00, 0x02, 0xFF, 0x01, 0x01, 0x40, 0xAC, 0x05, 0x86, 0x82, 0x56, 0x01, 0x01, 0x02, 0x00, 0x01];
const APPLE_BLUETOOTH_CONFIG: [u8; 216] = [
    0x09, 0x02, 0xD8, 0x00, 0x04, 0x01, 0x00, 0xE0, 0x00, 0x09, 0x04, 0x00, 0x00, 0x03, 0xFF, 0x01, 0x01, 0x00, 0x07, 0x05, 0x81, 0x03, 0x10, 0x00, 0x01, 0x07, 0x05, 0x82, 0x02, 0x40, 0x00, 0x01,
    0x07, 0x05, 0x02, 0x02, 0x40, 0x00, 0x01, 0x09, 0x04, 0x01, 0x00, 0x02, 0xE0, 0x01, 0x01, 0x00, 0x07, 0x05, 0x83, 0x01, 0x00, 0x00, 0x01, 0x07, 0x05, 0x03, 0x01, 0x00, 0x00, 0x01, 0x09, 0x04,
    0x01, 0x01, 0x02, 0xE0, 0x01, 0x01, 0x00, 0x07, 0x05, 0x83, 0x01, 0x09, 0x00, 0x01, 0x07, 0x05, 0x03, 0x01, 0x09, 0x00, 0x01, 0x09, 0x04, 0x01, 0x02, 0x02, 0xE0, 0x01, 0x01, 0x00, 0x07, 0x05,
    0x83, 0x01, 0x11, 0x00, 0x01, 0x07, 0x05, 0x03, 0x01, 0x11, 0x00, 0x01, 0x09, 0x04, 0x01, 0x03, 0x02, 0xE0, 0x01, 0x01, 0x00, 0x07, 0x05, 0x83, 0x01, 0x19, 0x00, 0x01, 0x07, 0x05, 0x03, 0x01,
    0x19, 0x00, 0x01, 0x09, 0x04, 0x01, 0x04, 0x02, 0xE0, 0x01, 0x01, 0x00, 0x07, 0x05, 0x83, 0x01, 0x21, 0x00, 0x01, 0x07, 0x05, 0x03, 0x01, 0x21, 0x00, 0x01, 0x09, 0x04, 0x01, 0x05, 0x02, 0xE0,
    0x01, 0x01, 0x00, 0x07, 0x05, 0x83, 0x01, 0x31, 0x00, 0x01, 0x07, 0x05, 0x03, 0x01, 0x31, 0x00, 0x01, 0x09, 0x04, 0x02, 0x00, 0x02, 0xFF, 0xFF, 0xFF, 0x00, 0x07, 0x05, 0x84, 0x02, 0x20, 0x00,
    0x01, 0x07, 0x05, 0x04, 0x02, 0x20, 0x00, 0x01, 0x09, 0x04, 0x03, 0x00, 0x00, 0xFE, 0x01, 0x01, 0x00, 0x07, 0x21, 0x07, 0x88, 0x13, 0x40, 0x00];

#[test]
fn the_macbooks_bluetooth_controller_is_served_through_the_translator() {
    let mut bus = bus(1, 0);
    plug(1, Device::hub(4));
    let mut controller = Device::new(Speed::Full, 0x05AC, 0x8286, [0xFF, 1, 1], &[(0x81, 3, 16, 1), (0x82, 2, 64, 1), (0x02, 2, 64, 1)]);
    (controller.descriptor, controller.config) = (APPLE_BLUETOOTH.to_vec(), APPLE_BLUETOOTH_CONFIG.to_vec());
    controller.packets.insert(0x80, 64); controller.packets.insert(0, 64);
    plug_behind(1, 1, controller);
    bus.scan();
    assert!(said("[USB] EHCI 0 05AC:8286 ADDRESS 2 (FULL SPEED)"), "{:#?}", logged());
    assert!(said("DEVICE 2 INTERFACE 0: CLASS FF:01:01, 3 ENDPOINTS [(81, 03, 10, 01), (82, 02, 40, 01), (02, 02, 40, 01)]"), "{:#?}", logged());
    let index = index_of(&bus, 2);
    // The Bluetooth client gets interface 0 and nothing else; a serial converter's client none.
    let device = bus.devices[index].unwrap();
    let whose = |badge: u16| (0..device.count).filter(|&i| mind::usb::claims(badge, &device.interfaces[i].info)).map(|i| device.interfaces[i].info.number).collect::<Vec<_>>();
    assert_eq!((device.count, whose(mind::usb::BADGE_BLUETOOTH), whose(mind::usb::BADGE_SERIAL)), (4, vec![0], vec![]));
    let pipe = |address: u8| bus.pipe_of(index, address);
    let (events, data_in, data_out) = (pipe(0x81).expect("the events' pipe"), pipe(0x82).expect("the data's IN pipe"), pipe(0x02).expect("the data's OUT pipe"));
    assert!([0x83, 0x03, 0x84, 0x04].iter().all(|&a| pipe(a).is_none()));
    // Both polled ones name the hub's translator: the events' on the periodic schedule, the data's on the other.
    assert!(bus.hc.arm(events, 16, None) && bus.hc.arm(data_in, 64, None));
    let (events, data) = (bus.hc.armed(events).unwrap(), bus.hc.armed(data_in).unwrap());
    bus.hc.keep_all(events); bus.hc.keep_all(data);
    assert_eq!((words(2, 1, true).map(|w| w.1 >> 16 & 0x3FFF), words(2, 2, false).map(|w| w.1 >> 16 & 0x3FFF)), (Some(1 | 1 << 7), Some(1 | 1 << 7)));
    // An event of 257 bytes in 17 packets and 40 packets of data while the client is late, usb_host pumping all along:
    // what has no room stays with the device, and both come whole and in order.
    let event: Vec<u8> = (0..257u32).map(|i| (i * 5 + i / 256) as u8).collect();
    let packets: Vec<u8> = (0..40 * 64u32).map(|i| (i * 3 + i / 251) as u8).collect();
    behind(1, 1, |d| { for piece in event.chunks(16) { d.reports.push_back(piece.to_vec()); } d.bulk_in.extend(packets.iter().copied()); });
    for _ in 0..10 { run(20); bus.hc.pump(); }
    assert!(behind(1, 1, |d| !d.reports.is_empty() && !d.bulk_in.is_empty()));
    let (mut said_event, mut got) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        assert!(bus.hc.take_reports(events, |r| said_event.extend_from_slice(r)).is_ok() && bus.hc.take_reports(data, |r| got.extend_from_slice(r)).is_ok());
        bus.hc.pump(); run(20); bus.hc.pump();
    }
    assert!(said_event == event, "{} of 257 bytes of the event", said_event.len());
    assert!(got == packets, "{} of {} bytes of data", got.len(), packets.len());
    // Data out, and an HCI command as the class request to the device.
    bus.hc.data(100).copy_from_slice(&packets[..100]);
    assert_eq!(bus.hc.bulk(data_out, false, 100), Ok(100));
    assert_eq!(behind(1, 1, |d| core::mem::take(&mut d.bulk_out)), packets[..100]);
    bus.hc.small(3).copy_from_slice(&[0x03, 0x0C, 0x00]);
    assert_eq!(bus.control(index, 0x20, 0, 0, 0, 3), Ok(3));
    assert_eq!(behind(1, 1, |d| d.requests.last().copied()), Some([0x20, 0, 0, 0, 0, 0, 3, 0]));
    nothing_wrong();
}

fn modem_configuration() -> Vec<u8> {
    let mut c = vec![9, 2, 0, 0, 5, 1, 0, 0x80, 0];
    for i in 0..5 {
        c.extend([9, 4, i, 0, 3, 0xff, 0xff, i, 0]);
        c.extend([7, 5, 0x8b + i, 3, 16, 0, 8]);
        c.extend([7, 5, 0x81 + i, 2, 0, 2, 0]);
        c.extend([7, 5, 1 + i, 2, 0, 2, 0]);
        if i == 2 {
            c.extend([9, 4, i, 1, 1, 0xff, 0xff, 99, 0]);
            c.extend([7, 5, 0x8a, 2, 0, 2, 0]);
        }
    }
    c[2] = c.len() as u8;
    c
}

#[test]
fn modem_inventory_includes_fifth_interface_without_claiming_it() {
    let mut ports = Vec::new();
    ehci::quectel_ports(0x2c7c, 0x0125, &modem_configuration(), |p| ports.push(p));
    assert_eq!(ports.len(), 5);
    assert_eq!(ports[2], ehci::QuectelPort { number: 2, class: 255, subclass: 255, protocol: 2, bulk_in: 0x83, bulk_out: 3 });
    assert_eq!((ports[4].number, ports[4].bulk_in, ports[4].bulk_out), (4, 0x85, 5));
}

#[test]
fn modem_inventory_rejects_short_packets_and_inconsistent_layouts_as_a_unit() {
    let c = modem_configuration();
    let fail = |_| panic!("unexpected port");
    for len in 0..c.len() { ehci::quectel_ports(0x2c7c, 0x0125, &c[..len], fail); }
    for (i, v) in [(1, 1), (4, 9), (9, 0), (9, 8), (13, 2), (18, 6), (27, 0x80),
                   (34, 0x82), (41, 0), (c.len() - 7, 8)] {
        let mut bad = c.clone();
        bad[i] = v;
        ehci::quectel_ports(0x2c7c, 0x0125, &bad, fail);
    }
    ehci::quectel_ports(0x2c7c, 0x0126, &c, fail);
    ehci::quectel_ports(0x2c6c, 0x0125, &c, fail);
}

#[test]
fn a_modems_command_interface_is_the_one_its_number_names() {
    let bulk = |address| usb::EndpointInfo { address, attributes: 2, packet: 512, ..Default::default() };
    let events = usb::EndpointInfo { address: 0x85, attributes: 3, packet: 16, ..Default::default() };
    let with = |number, triple: (u8, u8, u8), product, endpoints: &[usb::EndpointInfo]| {
        let mut info = usb::Interface { vendor: 0x2C7C, product, number, class: triple.0, subclass: triple.1, protocol: triple.2, count: endpoints.len() as u8, ..Default::default() };
        info.endpoints[..endpoints.len()].copy_from_slice(endpoints);
        usb::is_modem(&info)
    };
    let (vendor, pair) = ((0xFF, 0, 0), [bulk(0x84), bulk(3)]);
    assert!(with(2, vendor, 0x0125, &pair) && with(2, vendor, 0x0125, &[bulk(0x84), bulk(3), events]));
    // Another function of the same modem, another triple, another product; a layout with none, one or two of a direction.
    assert!(!(0..=4).filter(|&n| n != 2).any(|n| with(n, vendor, 0x0125, &pair)));
    assert!(!with(2, (0xFF, 0xFF, 0xFF), 0x0125, &pair) && !with(2, (0x0A, 0, 0), 0x0125, &pair) && !with(2, vendor, 0x0126, &pair));
    for endpoints in [&[][..], &[bulk(0x84)], &[bulk(3)], &[events, bulk(3)], &[bulk(0x84), bulk(3), bulk(0x86)], &[bulk(0x84), bulk(3), bulk(4)]] {
        assert!(!with(2, vendor, 0x0125, endpoints), "{endpoints:?}");
    }
}

#[test]
fn h5_quectel_enumeration_is_passive_and_its_command_interface_alone_has_pipes() {
    let mut bus = bus(2, 0);
    let mut modem = Device::new(Speed::High, 0x2c7c, 0x0125, [255, 0, 0], &[]);
    // Bulk pairs observed on the H5. No string, interrupt or functional descriptors are needed here.
    let mut c = vec![9, 2, 0, 0, 5, 1, 0, 0x80, 0];
    for (number, input) in [0x81, 0x82, 0x84, 0x86, 0x88].into_iter().enumerate() {
        let code = if number == 0 || number == 4 { 0xff } else { 0 };
        let info = usb::Interface { vendor: 0x2c7c, product: 0x0125, number: number as u8,
            class: 255, subclass: code, protocol: code, ..Default::default() };
        assert!(!usb::served(&info)); // without its endpoints no layout is known
        c.extend([9, 4, info.number, 0, 2, info.class, code, code, 0]);
        c.extend([7, 5, input, 2, 0, 2, 0]);
        c.extend([7, 5, info.number + 1, 2, 0, 2, 0]);
    }
    c[2] = c.len() as u8;
    modem.config = c;
    plug(1, modem);
    bus.scan();
    assert!(said("QUECTEL IF 2 FF/00/00 BULK IN 84 OUT 03"));
    assert!(said("QUECTEL IF 4 FF/FF/FF BULK IN 88 OUT 05"));
    let index = index_of(&bus, 1);
    for ep in 1..=15 {
        assert_eq!((bus.pipe_of(index, ep).is_some(), bus.pipe_of(index, ep | 0x80).is_some()), (ep == 3, ep == 4), "endpoint {ep}");
    }
    // Interface 2 is the modem driver's, and nobody else's; the others are nobody's (100001-DRV-0184).
    let device = bus.devices[index].unwrap();
    for iface in &device.interfaces[..device.count] {
        let whose: Vec<u16> = usb::ALL_BADGES.into_iter().filter(|&badge| usb::claims(badge, &iface.info)).collect();
        assert_eq!(whose, if iface.info.number == 2 { vec![usb::BADGE_MODEM] } else { vec![] }, "interface {}", iface.info.number);
    }
    on_port(1, |d| {
        assert_eq!(d.configured, 1);
        assert_eq!(d.requests.iter().map(|s| (s[0], s[1], s[3])).collect::<Vec<_>>(),
            [(128, 6, 1), (0, 5, 0), (128, 6, 1), (128, 6, 2), (128, 6, 2), (0, 9, 0)]);
        assert!(d.bulk_out.is_empty());
    });
    nothing_wrong();
}
