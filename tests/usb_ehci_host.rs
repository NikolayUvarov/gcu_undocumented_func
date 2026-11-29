//! usb_host's EHCI driver (usb_host/src/ehci.rs; 211-DRV-0004, 100004-DRV-0067) against a model of the controller
//! written from the EHCI specification 1.0: its registers, root ports with their companion hand-over, and the
//! asynchronous and periodic schedules it walks in the region's memory, queue heads and qTDs as the driver lays them
//! out; behind them model devices with their descriptors, data toggles, NAKs and stalls. The model notes every rule the
//! driver breaks (a schedule that is not a ring, a queue head on the wrong schedule, a toggle out of step, a port reset
//! it should not get, a hand-over without a companion) and the tests require none. The model is ours, not a
//! controller: QEMU's usb-ehci and the boards are the other evidence (MC-12.1).
#![allow(dead_code)]
extern crate self as mind;
extern crate alloc;

#[path = "../usb_host/src/classes.rs"] mod classes;
#[path = "../usb_host/src/ehci.rs"] mod ehci;
#[path = "../usb_host/src/iso_ring.rs"] mod iso_ring;
#[path = "../libmind/src/usb.rs"] pub mod usb;
use classes::{speed_name, Iface, CLASS_HUB, MAX_INTERFACES, SERVED};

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
const ACTIVE: u32 = 0x80; const HALTED: u32 = 0x40; const BABBLE: u32 = 0x10; const XACT: u32 = 0x08; const TOGGLE: u32 = 1 << 31;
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
/// endpoint reports, what its bulk IN endpoint has and its bulk OUT one got, and the endpoints it stalls.
struct Device {
    speed: Speed, descriptor: Vec<u8>, config: Vec<u8>, packets: HashMap<u8, usize>,
    address: u8, configured: u8, control: Option<Control>, toggles: HashMap<u8, bool>,
    reports: VecDeque<Vec<u8>>, bulk_in: VecDeque<u8>, bulk_out: Vec<u8>, stalled: HashSet<u8>,
    requests: Vec<[u8; 8]>, resets: u32, wrong: Vec<String>,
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
            bulk_in: VecDeque::new(), bulk_out: Vec::new(), stalled: HashSet::new(), requests: Vec::new(), resets: 0, wrong: Vec::new() }
    }
    // A HID boot keyboard as QEMU's usb-kbd describes itself; a mass storage stick as its usb-storage does.
    fn keyboard(speed: Speed) -> Self { Self::new(speed, 0x0627, 0x0001, [3, 1, 1], &[(0x81, 3, 8, 7)]) }
    fn stick(speed: Speed) -> Self { Self::new(speed, 0x46F4, 0x0001, [8, 6, 0x50], &[(0x81, 2, 512, 0), (0x02, 2, 512, 0)]) }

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
    fn input(&mut self, endpoint: u8, host_packet: usize) -> In {
        let address = endpoint | 0x80;
        let packet = self.packets.get(&address).copied().unwrap_or(0).max(if endpoint == 0 { 8 } else { 0 });
        if endpoint == 0 {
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
        let data = if self.config_has(address, 3) {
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
}

impl Model {
    fn new(ports: usize, companions: u32, ppc: bool, wide: bool, base: u64, len: usize) -> (Self, dev::Dma) {
        let memory: &'static mut [u32] = Box::leak(vec![0u32; len / 4].into_boxed_slice());
        let at = memory.as_mut_ptr() as *mut u8;
        // Until CONFIGFLAG is set every port is the companions' (2.3.9).
        let model = Self { mem: at, len, base, ports: (0..ports).map(|_| Port { companion: true, ..Port::default() }).collect(), companions, ppc, wide,
            cmd: 0x0008_0000, sts: 1 << 12, intr: 0, frindex: 0, segment: 0, periodic: 0, async_list: 0, configured: false, now: 0, doorbells: 0, wrong: Vec::new() };
        (model, dev::Dma { at, len, physical: base })
    }
    fn running(&self) -> bool { self.cmd & 1 != 0 }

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
        match offset {
            0x00 => 0x0100_0000 | CAPLENGTH as u32,
            0x04 => hcs,
            0x08 => self.wide as u32,
            o if o < CAPLENGTH => 0,
            o => match o - CAPLENGTH {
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
        if offset < CAPLENGTH { self.wrong.push(format!("a write to capability register {:#X}", offset)); return; }
        match offset - CAPLENGTH {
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
                0 => {} // an iTD: tests/iso_ring_host.rs runs those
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
    // The device on an enabled root port EHCI holds at `address`.
    fn device_at(&mut self, address: u8) -> Option<&mut Device> {
        let ppc = self.ppc;
        self.ports.iter_mut().filter(|p| p.enabled && p.connected(ppc)).filter_map(|p| p.device.as_mut()).find(|d| d.address == address)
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
        let Some(device_speed) = self.device_at(address).map(|d| d.speed) else {
            // No device answers: three transaction errors, then the halt (CERR).
            self.finish(qh, td, token & !ACTIVE | HALTED | XACT);
            return true;
        };
        if device_speed != Speed::High || speed != 2 { self.wrong.push(format!("queue head {:#X}: speed {} for a {:?}-speed device on a root port", qh, speed, device_speed)); }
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
        self.finish(qh, td, token & !ACTIVE | halt);
        true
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
fn controller(ports: usize, companions: u32, ppc: bool, base: u64) -> Result<ehci::Ehci, &'static str> {
    LOG.with(|l| l.borrow_mut().clear());
    let (model, dma) = Model::new(ports, companions, ppc, false, base, mind::usb::EHCI_DMA_BYTES);
    MODEL.with(|m| *m.borrow_mut() = Some(model));
    ehci::Ehci::init(dev::Mmio, dma)
}
fn bus(ports: usize, companions: u32) -> ehci::Bus { ehci::Bus::new(controller(ports, companions, true, BASE).expect("the controller starts"), 0) }
fn plug(port: usize, device: Device) { with(|m| m.plug(port, device)) }
fn unplug(port: usize) -> Option<Device> { with(|m| m.unplug(port)) }
fn on_port<R>(port: usize, f: impl FnOnce(&mut Device) -> R) -> R { with(|m| f(m.ports[port - 1].device.as_mut().expect("a device on the port"))) }
// Nothing done against the specification, by the driver or to a device.
fn nothing_wrong() {
    let wrong = with(|m| { let mut w = m.wrong.clone(); for p in &m.ports { if let Some(d) = &p.device { w.extend(d.wrong.iter().cloned()); } } w });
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
    // A device that only NAKs: no answer in the wait's time (code 0), the queue head emptied and usable again.
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Err(0));
    assert_eq!(on_port(2, |d| d.toggle(0x81)), false);
    on_port(2, |d| d.bulk_in.extend(std::iter::repeat(3u8).take(512)));
    assert_eq!(bus.hc.bulk(bulk_in, true, 512), Ok(512));
    nothing_wrong();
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
