#![no_std]
#![no_main]
extern crate alloc;
// Ring 3 USB host controller driver (issue 164): the xHCI controller through its MMIO capability and a DMA region. It
// enumerates the devices on the root ports and behind USB 2 hubs, configures the endpoints of the interfaces it has
// class drivers for (HID, mass storage, video), and serves idl/usb.wit: a class driver claims an interface of the one
// class its badge names and moves data through the buffer it lends. Ports are scanned every SCAN_MS, so devices may
// come and go. Events are polled (no interrupt line); while an isochronous stream runs, every STREAM_MS. EHCI
// controllers beside (ehci.rs), and the OHCI each Allwinner SoC's EHCI has as its companion (ohci.rs, 100004-DRV-0067).
// The first xHCI may be a board's DWC3, put in host mode first (dwc3.rs, 205-DRV-0136). A board's DWC2 (the POCO C40's)
// comes in SLOT_DEV0 instead when init names it (dwc2.rs, 100005-DRV-0151).
mod classes;
mod close;
mod dwc2;
mod dwc3;
mod ehci;
mod hub;
mod iso_ring;
mod isoch;
mod ohci;
mod pending;
mod pool;
mod revive;
mod spill;
mod words;
mod xhci;

use classes::{speed_name, Iface, PortTries, CLASS_HUB, GONE, MAX_INTERFACES};
use mind::abi::{BootInfo, SLOT_DEV0, SLOT_MEM, ERR_TIMEOUT};
use mind::dev::{Dma, Mmio};
use mind::idl::{usb, wire};
use mind::ipc::Endpoint;
use mind::mem::Mapping;
use mind::sys::{Error, Result};
use mind::usb::{claims, known, EndpointInfo, Interface, BULK_MAX, BULK_STREAM_BYTES, CONTROL_MAX, MAX_ENDPOINTS};
use xhci::{Ms, Ring, Tag, Xhci, DATA, EP_BULK_IN, EP_BULK_OUT, EP_CONTROL, EP_INTERRUPT_IN, EP_INTERRUPT_OUT, IOC, ISP, SMALL, STALL, TYPE_NORMAL};

const RECEIVED_CAP: usize = 9;
const SCAN_MS: u64 = 250;
const STREAM_MS: u32 = 2; // a stream's iTDs are collected this often (a tick, in practice), and at each request
const LATE_NS: u64 = 1_000_000; // since the last look: streams are looked at before the next wait as well
const MAX_DEVICES: usize = 16; const MAX_RINGS: usize = 6; const MAX_DEPTH: u8 = 5;
const ROOT_TRIES: u8 = 3; // set-up attempts for a device on a root port before it is left alone until reconnected

#[derive(Clone, Copy)]
struct Device {
    slot: u8, root: u8, route: u32, depth: u8, speed: u8,
    parent: Option<(usize, u8)>, // the hub it is on and the port
    tt: Option<(u8, u8)>,        // the transaction translator a full- or low-speed device behind a high-speed hub uses
    hub_ports: u8, failed: u16, tries: PortTries,  // a hub's ports, those whose device could not be set up, and those tried once
    status: u8, pending: u16,     // a hub's status change endpoint (DCI) and the ports it said changed
    generation: u16, output: usize, ep0: Ring, rings: [(u8, Ring); MAX_RINGS], ring_count: usize,
    interfaces: [Iface; MAX_INTERFACES], count: usize,
}

// One xHCI controller and the devices on its ports: the first init grants in SLOT_DEV0, further ones in mind::usb::XHCI's
// slots (213-DRV-0048).
// `no_isochronous`: the controller stopped with an error once while it streamed, and was set up again: it takes no stream
// any more (000-DRV-0073).
// `suspects`: devices the controller stopped answering at while they were set up, by root port and route (0: on the root
// port itself); they are left alone, across the controller's new set-up, until unplugged (000-DRV-0075). `restarts`: the
// times it was set up again, each within 10 minutes of the one before; `since`: the uptime it was set up at, in ms.
struct Controller {
    xhci: Xhci, devices: [Option<Device>; MAX_DEVICES], generation: u16, root_failed: u64, step: &'static str, root_tries: [u8; 64], no_isochronous: bool,
    suspects: [Option<(u8, u32)>; 4], restarts: u8, since: u64,
}

// A controller set up again this many times in a row, 10 minutes apart at most, is left off: something on it stops it
// whatever is left alone (000-DRV-0075).
const MAX_RESTARTS: u8 = 8;
const RESTARTS_APART_MS: u64 = 600_000;

struct Host { roots: &'static mut [Option<Controller>; XHCI_MAX], buffers: [Option<Mapping>; mind::usb::BADGES], scanned: u64, ehci: &'static mut [Option<ehci::Bus>; EHCI_MAX], ohci: &'static mut [Option<ohci::Bus>; OHCI_MAX], dwc2: &'static mut Option<dwc2::Bus>, pending: [Option<Pending>; MAX_PENDING], deferred: u64, said_deferred: bool, tally: Tally }

// The bulk transfers answered from the loop in the minute so far, said once a minute when there were any (000-DRV-0101):
// deferred, answered, answered not-found (device or controller gone), timed out, stopped for a client's new instance,
// waited on for want of room, and the longest from its request to its answer; `since`: the minute's start (uptime ms).
#[derive(Default)]
struct Tally { deferred: u32, answered: u32, gone: u32, timed_out: u32, forgotten: u32, waited: u32, longest_ms: u64, since: u64 }

// A client's bulk transfer on xHCI that did not end within BULK_SPIN_NS (000-DRV-0101): its answer deferred, so usb_host
// serves its other clients meanwhile and answers from its loop. Which controller (and its set-up's generation), device
// (and its generation), ring and endpoint; the client's buffer and the bytes; the DMA page it uses, or DATA (None);
// when it was asked (uptime ms); whether it is on the ring yet (not while another transfer holds DATA).
struct Pending {
    call: Option<wire::Call>, badge: u16, c: usize, generation: u16, index: usize, device: u16, at: usize, slot: u8, target: u8, address: u8, input: bool,
    offset: usize, length: usize, page: Option<usize>, since: u64, started: bool,
}
const MAX_PENDING: usize = 8;
// A transfer that ends within this is answered at once, as before; a longer one from the loop (000-DRV-0101). The test
// build `defer-every-bulk` answers every one from the loop, so QEMU, whose transfers end at once, runs that path.
const BULK_SPIN_NS: u64 = if cfg!(feature = "defer-every-bulk") { 0 } else { 2_000_000 };
// A transfer with no completion for this long is stopped and answered as timed out, as `transfer` waits.
const BULK_TIMEOUT_MS: u64 = 30_000;
const HID: u8 = 3; // the interface class whose control requests are `brief`: USB 2.0 9.2.6.4 gives them 50 ms, with data 500 ms

// What a client is answered for a transfer's completion code: no answer in time, its device gone (211-DRV-0021), an error.
fn refused(code: u32) -> Error { match code { 0 => Error::Other(ERR_TIMEOUT), GONE => Error::NotFound, _ => Error::Invalid } }

const XHCI_MAX: usize = 1 + mind::usb::XHCI.len();
const EHCI_MAX: usize = mind::usb::EHCI.len();
// An OHCI bus for each EHCI's companion (a board's node), and for each OHCI on its own (PCI).
const OHCI_MAX: usize = EHCI_MAX + mind::usb::OHCI.len();

// The controllers live in static memory: a service has no heap, and its stack is 64 KiB.
static mut XHCI_ROOTS: [Option<Controller>; XHCI_MAX] = [const { None }; XHCI_MAX];
static mut EHCI_BUSES: [Option<ehci::Bus>; EHCI_MAX] = [const { None }; EHCI_MAX];
static mut OHCI_BUSES: [Option<ohci::Bus>; OHCI_MAX] = [const { None }; OHCI_MAX];
static mut DWC2_BUS: Option<dwc2::Bus> = None;
// An Allwinner SoC's OHCI: this far into its EHCI's page (100004-DRV-0067).
const OHCI_AT: usize = 0x400;

// A handle's device byte: 0x20 times the xHCI controller plus a device's index there (213-DRV-0048), EHCI_BYTE and
// BUS_BYTES times the EHCI bus plus its index there (211-DRV-0004), or OHCI_BYTE and BUS_BYTES times the OHCI bus plus
// its index (100004-DRV-0067): four EHCI buses and five OHCI ones fit (100004-MOB-0019); DWC2_BYTE plus a device's index
// on the DWC2 bus (100005-DRV-0151).
const EHCI_BYTE: usize = 0x40; const OHCI_BYTE: usize = 0x80; const BUS_BYTES: usize = 0x10; const DWC2_BYTE: usize = 0xF0;
const _: () = assert!(XHCI_MAX * 0x20 <= EHCI_BYTE && EHCI_BYTE + EHCI_MAX * BUS_BYTES <= OHCI_BYTE && OHCI_BYTE + OHCI_MAX * BUS_BYTES <= DWC2_BYTE);
const _: () = assert!(MAX_DEVICES <= 0x20 && ehci::MAX_DEVICES <= BUS_BYTES && ohci::MAX_DEVICES <= BUS_BYTES && DWC2_BYTE + dwc2::MAX_DEVICES <= 0x100);
fn ehci_device(handle: u32) -> Option<(usize, usize)> { let byte = ((handle >> 8) & 0xFF) as usize; (EHCI_BYTE..OHCI_BYTE).contains(&byte).then(|| ((byte - EHCI_BYTE) / BUS_BYTES, byte % BUS_BYTES)) }
fn ohci_device(handle: u32) -> Option<(usize, usize)> { let byte = ((handle >> 8) & 0xFF) as usize; (OHCI_BYTE..DWC2_BYTE).contains(&byte).then(|| ((byte - OHCI_BYTE) / BUS_BYTES, byte % BUS_BYTES)) }
fn dwc2_device(handle: u32) -> Option<usize> { let byte = ((handle >> 8) & 0xFF) as usize; (byte >= DWC2_BYTE).then(|| byte - DWC2_BYTE) }
fn xhci_device(handle: u32) -> (usize, usize) { let byte = ((handle >> 8) & 0xFF) as usize; (byte >> 5, byte & 0x1F) }
fn handle(generation: u16, device_byte: usize, iface: usize) -> u32 { (generation as u32) << 16 | (device_byte as u32) << 8 | iface as u32 }

// The endpoints of alternate setting `alternate` of interface `number` in a configuration descriptor (an isochronous
// one's packet as wMaxPacketSize is), or None without that setting (158).
fn setting(config: &[u8], number: u8, alternate: u8) -> Option<([EndpointInfo; MAX_ENDPOINTS], u8)> {
    let (mut found, mut inside, mut endpoints, mut count) = (false, false, [EndpointInfo::default(); MAX_ENDPOINTS], 0usize);
    let mut at = 0;
    while at + 2 <= config.len() && config[at] >= 2 && at + config[at] as usize <= config.len() {
        let (length, kind) = (config[at] as usize, config[at + 1]);
        if kind == 4 && length >= 9 { inside = config[at + 2] == number && config[at + 3] == alternate; found |= inside; }
        if kind == 5 && inside && length >= 7 && count < MAX_ENDPOINTS {
            let (attributes, packet) = (config[at + 3], u16::from_le_bytes([config[at + 4], config[at + 5]]));
            endpoints[count] = EndpointInfo { address: config[at + 2], attributes, packet: if attributes & 3 == 1 { packet } else { packet & 0x7FF }, interval: config[at + 6] };
            count += 1;
        }
        at += length;
    }
    found.then_some((endpoints, count as u8))
}

fn dci(address: u8) -> u8 { (address & 0xF) * 2 + (address >> 7) }
// An isochronous endpoint's interval as 2^n units of 125 µs: bInterval counts frames at full speed, microframes above.
fn iso_interval(speed: u8, interval: u8) -> u8 { (interval.clamp(1, 16) - 1 + if speed >= 3 { 0 } else { 3 }).min(15) }

// Where a device is: its root port, then the hub port at each tier (5.1: port 1 of the hub on root port 5).
struct Path(u8, u32);
impl core::fmt::Display for Path {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{}", self.0)?;
        let mut route = self.1;
        while route != 0 { write!(f, ".{}", route & 0xF)?; route >>= 4; }
        Ok(())
    }
}

impl Controller {
    fn small(&mut self, length: usize) -> &mut [u8] { self.xhci.dma.bytes(SMALL, length) }

    // A polled endpoint of device `index` that failed is polled again for its next owner, the device's halt cleared
    // before that after a stall (213-DRV-0131): a transaction error from a neighbour's plug no longer ends it until a replug.
    fn revive(&mut self, index: usize, slot: u8, address: u8) {
        let Some(code) = self.xhci.failure(slot, dci(address)) else { return };
        let revival = revive::revival(code);
        if revival.clear_halt { let _ = self.control(index, 0x02, 1, 0, address as u16, 0); } // CLEAR_FEATURE ENDPOINT_HALT
        let Some((_, revivals)) = self.xhci.revive(slot, dci(address)) else { return };
        if !revive::said(revivals - 1) { return; }
        mind::println!("[USB] {}SLOT {} ENDPOINT {}: POLLED AGAIN FOR ITS NEXT OWNER AFTER COMPLETION {} ({}), {} TIMES SO FAR (213-DRV-0131)", Tag(self.xhci.number), slot, dci(address), code,
            if revival.keep_toggle { "ITS TOGGLE KEPT" } else if revival.clear_halt { "ITS HALT CLEARED ON THE DEVICE" } else { "ITS TOGGLE RESET" }, revivals);
    }

    // A control transfer on device `index`'s endpoint 0 (data in the SMALL area).
    fn control(&mut self, index: usize, request_type: u8, request: u8, value: u16, windex: u16, length: u16) -> core::result::Result<usize, u32> {
        let Some(device) = self.devices[index].as_mut() else { return Err(0) };
        let mut ring = device.ep0;
        let (slot, result) = (device.slot, self.xhci.control(device.slot, &mut ring, request_type, request, value, windex, length));
        if let Some(device) = self.devices[index].as_mut() { device.ep0 = ring; }
        if let Err(code) = result { mind::println!("[USB] {}SLOT {} REQUEST {:02X} {:02X} {:04X}: COMPLETION {}", Tag(self.xhci.number), slot, request_type, request, value, code); }
        result
    }

    // The controller's data toggle of a device's endpoint, after the device's began again at a client's CLEAR_FEATURE
    // (USB 2.0, 9.4.5). One that is polled or streams keeps its own: transfers are queued on it.
    fn rewind(&mut self, index: usize, address: u8) {
        let Some(device) = self.devices[index] else { return };
        let target = dci(address);
        let Some(ring) = device.rings[..device.ring_count].iter().find(|r| r.0 == target).map(|r| r.1) else { return };
        if self.xhci.armed(device.slot, target).is_some() || self.xhci.stream(device.slot, target).is_some() { return; }
        if !self.xhci.rewind(device.slot, device.output, target, &ring) {
            mind::println!("[USB] {}SLOT {} ENDPOINT {:02X}: ITS DATA TOGGLE NOT BEGUN AGAIN: COMPLETION {}", Tag(self.xhci.number), device.slot, address, self.xhci.last);
        }
    }

    // Gives back a slot and its pages.
    // The completion code of the step that failed stays for the report: Disable Slot's own would take its place.
    fn discard(&mut self, slot: u8, pages: &[usize]) {
        let last = self.xhci.last;
        self.xhci.disable_slot(slot);
        if !self.xhci.stuck { self.xhci.last = last; }
        for &page in pages { self.xhci.release(page); }
    }

    /// Sets up the device on a port: address, descriptors, configuration, its endpoints or, for a hub, its ports.
    fn enumerate(&mut self, root: u8, route: u32, depth: u8, speed: u8, parent: Option<(usize, u8)>, at_zero: bool) -> Option<usize> {
        self.step = "NO FREE DEVICE";
        let index = self.devices.iter().position(Option::is_none)?;
        self.step = "ENABLE SLOT";
        let slot = self.xhci.enable_slot()?;
        let Some(output) = self.xhci.alloc() else { self.discard(slot, &[]); return None };
        let Some(mut ep0) = self.xhci.ring(false) else { self.discard(slot, &[output]); return None };
        self.xhci.set_output(slot, output);
        let tt = parent.and_then(|(p, port)| { let hub = self.devices[p]?; if hub.speed == 3 && speed < 3 { Some((hub.slot, port)) } else { hub.tt } });
        self.xhci.input_reset(0b11);
        self.xhci.slot_context(route, speed, 1, root, None, tt);
        self.xhci.endpoint_context(1, EP_CONTROL, match speed { 4 => 512, 3 => 64, _ => 8 }, 0, ep0);
        // A further try below SuperSpeed: the descriptor at address 0 first, then the address, as Linux's new scheme (211-DRV-0119).
        if at_zero && speed < 4 {
            self.step = "DEVICE DESCRIPTOR AT ADDRESS 0";
            if self.xhci.address_default(slot).is_none() { self.discard(slot, &[output, ep0.page]); return None; }
            let mut ring = ep0;
            let read = match self.xhci.control(slot, &mut ring, 0x80, 6, 0x0100, 0, 64) {
                Ok(read) => read,
                Err(code) => {
                    mind::println!("[USB] {}SLOT {} REQUEST 80 06 0100 AT ADDRESS 0: COMPLETION {}", Tag(self.xhci.number), slot, code);
                    self.discard(slot, &[output, ep0.page]); return None;
                }
            };
            let head: [u8; 12] = self.small(12).try_into().unwrap_or([0; 12]);
            let packet = match (speed, head[7]) { (3, _) => 64, (_, p @ (8 | 16 | 32 | 64)) => p as u16, _ => 8 };
            // Then the port is reset once more before the address, as Windows does after this read.
            let again = parent.is_none() && self.xhci.enable_port(root as usize, true).is_some();
            mind::println!("[USB] {}PORT {}: DEVICE DESCRIPTOR AT ADDRESS 0 READ ({} BYTES, {:04X}:{:04X}, PACKET {}){}", Tag(self.xhci.number), root, read,
                u16::from_le_bytes([head[8], head[9]]), u16::from_le_bytes([head[10], head[11]]), head[7], if again { "; THE PORT RESET AGAIN BEFORE ITS ADDRESS" } else { "" });
            if parent.is_none() && !again { self.discard(slot, &[output, ep0.page]); return None; }
            let Some(fresh) = self.xhci.ring(false) else { self.discard(slot, &[output, ep0.page]); return None };
            self.xhci.release(ep0.page); ep0 = fresh;
            self.xhci.input_reset(0b11);
            self.xhci.slot_context(route, speed, 1, root, None, tt);
            self.xhci.endpoint_context(1, EP_CONTROL, packet, 0, ep0);
        }
        self.step = "ADDRESS DEVICE";
        if self.xhci.address(slot).is_none() { self.discard(slot, &[output, ep0.page]); return None; }
        self.generation = self.generation.wrapping_add(1).max(1);
        self.devices[index] = Some(Device { slot, root, route, depth, speed, parent, tt, hub_ports: 0, failed: 0, tries: PortTries::default(), status: 0, pending: 0, generation: self.generation, output, ep0,
            rings: [(0, Ring::default()); MAX_RINGS], ring_count: 0, interfaces: [Iface::default(); MAX_INTERFACES], count: 0 });
        if self.configure(index).is_none() { self.remove(index); return None; }
        Some(index)
    }

    fn configure(&mut self, index: usize) -> Option<()> {
        let device = self.devices[index]?;
        let slot = device.slot;
        // Endpoint 0's real packet size is in the first 8 bytes of the device descriptor (8 to 64 at full speed).
        self.step = "DEVICE DESCRIPTOR";
        // No answer at the new address (a transaction error) is asked again, all 18 bytes, after 50, 100 and 200 ms (211-DRV-0119).
        let mut first = self.control(index, 0x80, 6, 0x0100, 0, 8);
        for wait in [50, 100, 200] {
            if first != Err(4) { break; }
            mind::time::sleep(wait);
            first = self.control(index, 0x80, 6, 0x0100, 0, 18);
            if first.is_ok() { mind::println!("[USB] {}SLOT {}: THE DEVICE ANSWERED AT ITS ADDRESS {} MS LATER", Tag(self.xhci.number), slot, wait); }
        }
        first.ok()?;
        let packet = self.small(8)[7] as u16;
        if device.speed == 1 && packet != 8 && matches!(packet, 16 | 32 | 64) {
            self.xhci.input_reset(0b10);
            self.xhci.endpoint_context(1, EP_CONTROL, packet, 0, device.ep0);
            self.xhci.evaluate(slot)?;
        }
        self.control(index, 0x80, 6, 0x0100, 0, 18).ok()?;
        let descriptor: [u8; 18] = self.small(18).try_into().ok()?;
        let (class, vendor, product) = (descriptor[4], u16::from_le_bytes([descriptor[8], descriptor[9]]), u16::from_le_bytes([descriptor[10], descriptor[11]]));
        self.step = "CONFIGURATION DESCRIPTOR";
        self.control(index, 0x80, 6, 0x0200, 0, 9).ok()?;
        let total = u16::from_le_bytes([self.small(4)[2], self.small(4)[3]]).clamp(9, CONTROL_MAX as u16);
        self.control(index, 0x80, 6, 0x0200, 0, total).ok()?;
        let mut config = [0u8; CONTROL_MAX];
        config[..total as usize].copy_from_slice(self.small(total as usize));
        let config = &config[..total as usize];
        // Interfaces (alternate setting 0) and their endpoints.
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
        self.step = "SET CONFIGURATION";
        self.control(index, 0x00, 9, config[5] as u16, 0, 0).ok()?; // SET_CONFIGURATION
        let hub = class == CLASS_HUB || interfaces[..count].iter().any(|i| i.info.class == CLASS_HUB);
        mind::println!("[USB] {}{:04X}:{:04X} ON PORT {} ({} SPEED){}", Tag(self.xhci.number), vendor, product, Path(device.root, device.route), speed_name(device.speed), if hub { " HUB" } else { "" });
        // A hub: its ports, think time and power-on delay. A USB 3 hub is two: its USB 2 side on a USB 2 port, and its
        // SuperSpeed side, which is told its depth first and has a descriptor of its own (211-DRV-0035).
        if hub && device.depth >= MAX_DEPTH { mind::println!("[USB] {}HUB ON PORT {}: {} HUBS DEEP, ITS PORTS NOT WALKED", Tag(self.xhci.number), Path(device.root, device.route), device.depth + 1); }
        let hub = if !hub || device.depth >= MAX_DEPTH { None } else if device.speed == 4 {
            self.step = "SET HUB DEPTH";
            self.control(index, 0x20, hub::SET_HUB_DEPTH, device.depth as u16, 0, 0).ok()?;
            self.step = "SUPERSPEED HUB DESCRIPTOR";
            self.control(index, 0xA0, 6, hub::SUPERSPEED_HUB_DESCRIPTOR, 0, 12).ok()?;
            let h = hub::superspeed(self.small(12))?;
            Some((h.ports, h.think, h.power_ms))
        } else {
            self.step = "HUB DESCRIPTOR";
            self.control(index, 0xA0, 6, hub::HUB_DESCRIPTOR, 0, 9).ok()?;
            let h = hub::usb2(self.small(9))?;
            Some((h.ports, h.think, h.power_ms))
        };
        // The endpoints of the interfaces a class driver serves, and a hub's status endpoint, in one Configure Endpoint.
        let wanted = |info: &Interface| mind::usb::served(info) || info.class == CLASS_HUB && hub.is_some();
        let mut planned = [(0u8, 0u32, 0u16, 0u8); MAX_RINGS];
        let (mut add, mut entries, mut rings, mut ring_count, mut status) = (1u32, 1u32, [(0u8, Ring::default()); MAX_RINGS], 0, None);
        for iface in interfaces[..count].iter().filter(|i| wanted(&i.info)) {
            for endpoint in iface.info.endpoints() {
                if !(endpoint.is_bulk() || endpoint.is_interrupt()) || ring_count == MAX_RINGS { continue; }
                let (target, input) = (dci(endpoint.address), endpoint.is_in());
                // An interrupt IN ring keeps its report buffers in its own page; so does a converter's bulk IN ring, which
                // `reports` polls the same way (800-DRV-0034), and a Bluetooth controller's, its ACL data (700-DRV-0043).
                let polled = input && (endpoint.is_interrupt() || endpoint.is_bulk() && (claims(mind::usb::BADGE_SERIAL, &iface.info) || mind::usb::is_bluetooth(&iface.info)));
                let Some(ring) = self.xhci.ring(polled) else { break };
                let kind = match (endpoint.is_bulk(), input) { (true, false) => EP_BULK_OUT, (true, true) => EP_BULK_IN, (false, false) => EP_INTERRUPT_OUT, (false, true) => EP_INTERRUPT_IN };
                // The interval as 2^n units of 125 µs: frames (1 ms) at full and low speed, an exponent above.
                let interval = if !endpoint.is_interrupt() { 0 } else if device.speed >= 3 { endpoint.interval.clamp(1, 16) - 1 }
                               else { (31 - (endpoint.interval.max(1) as u32 * 8).leading_zeros()).clamp(3, 10) as u8 };
                if iface.info.class == CLASS_HUB && endpoint.is_interrupt() && input { status = Some((target, ring, endpoint.packet)); }
                rings[ring_count] = (target, ring); planned[ring_count] = (target, kind, endpoint.packet, interval); ring_count += 1;
                add |= 1 << target; entries = entries.max(target as u32);
            }
        }
        // The rings are the device's from here, so `remove` gives them back if configuring fails.
        if let Some(d) = self.devices[index].as_mut() { d.rings = rings; d.ring_count = ring_count; d.interfaces = interfaces; d.count = count; }
        if ring_count > 0 || hub.is_some() {
            self.xhci.input_reset(add);
            let hub_fields = hub.map(|(ports, think, _)| (ports, if device.speed == 3 { think } else { 0 }));
            self.xhci.slot_context(device.route, device.speed, entries, device.root, hub_fields, device.tt);
            for (&(target, kind, packet, interval), &(_, ring)) in planned[..ring_count].iter().zip(&rings[..ring_count]) {
                self.xhci.endpoint_context(target, kind, packet, interval, ring);
            }
            self.step = "CONFIGURE ENDPOINT";
            self.xhci.configure(slot)?;
        }
        if let Some((ports, _, power)) = hub {
            for port in 1..=ports { let _ = self.control(index, 0x23, 3, hub::PORT_POWER, port as u16, 0); } // SET_FEATURE
            mind::time::sleep(power.clamp(20, 500) as usize);
            // Every port is looked at once; after that only those the status endpoint reports (all, without one).
            let armed = status.is_some_and(|(target, ring, packet)| self.xhci.arm(slot, target, ring, packet, false));
            if let Some(d) = self.devices[index].as_mut() { d.hub_ports = ports; d.pending = 0xFFFE; d.status = if armed { status.map_or(0, |s| s.0) } else { 0 }; }
        }
        Some(())
    }

    /// Takes device `index` off its port, which the next scan resets and sets up again, as after a failed try
    /// (000-DRV-0181).
    fn reset(&mut self, index: usize) {
        let Some(d) = self.devices[index] else { return };
        self.remove(index);
        match d.parent {
            Some((hub, port)) => if let Some(h) = self.devices[hub].as_mut() { h.pending |= 1 << port; h.failed &= !(1 << port); h.tries.settled(1 << port); },
            None => { let at = d.root as usize - 1; self.root_failed &= !(1 << at); self.root_tries[at] = 1; }
        }
    }

    /// Removes a device that went away, and everything behind it if it is a hub.
    fn remove(&mut self, index: usize) {
        for child in 0..MAX_DEVICES { if self.devices[child].is_some_and(|d| d.parent.is_some_and(|p| p.0 == index)) { self.remove(child); } }
        let Some(device) = self.devices[index].take() else { return };
        let mut pages = [0usize; MAX_RINGS + 2];
        pages[0] = device.output; pages[1] = device.ep0.page;
        for (i, ring) in device.rings[..device.ring_count].iter().enumerate() { pages[2 + i] = ring.1.page; }
        self.discard(device.slot, &pages[..2 + device.ring_count]);
        mind::println!("[USB] {}DEVICE ON PORT {} GONE", Tag(self.xhci.number), Path(device.root, device.route));
    }

    // A hub port's status and change bits.
    fn hub_port(&mut self, hub: usize, port: u8) -> Option<(u16, u16)> {
        // Asked of a hub that was set up: a second is enough for its answer (USB 2.0, 9.2.6.5; 000-DRV-0185).
        let brief = core::mem::replace(&mut self.xhci.brief, true);
        let got = self.control(hub, 0xA3, 0, 0, port as u16, 4);
        self.xhci.brief = brief;
        got.ok()?;
        let s = self.small(4);
        Some((u16::from_le_bytes([s[0], s[1]]), u16::from_le_bytes([s[2], s[3]])))
    }

    fn suspect(&self, root: u8, route: u32) -> bool { self.suspects.contains(&Some((root, route))) }

    // A device the controller stopped answering at: left alone until unplugged (000-DRV-0075).
    fn add_suspect(&mut self, root: u8, route: u32, port: core::fmt::Arguments) {
        mind::println!("[USB] {}PORT {}: THE CONTROLLER STOPPED ANSWERING AT ITS DEVICE'S {}: THE DEVICE IS LEFT ALONE UNTIL IT IS UNPLUGGED", Tag(self.xhci.number), port, self.step);
        if self.suspect(root, route) { return; }
        let at = self.suspects.iter().position(Option::is_none).unwrap_or(0);
        self.suspects[at] = Some((root, route));
    }

    // Nothing on a port any more: the devices left alone there (any route, for a root port) may be tried again.
    fn forget_suspects(&mut self, root: u8, route: Option<u32>) {
        for s in self.suspects.iter_mut().filter(|s| s.is_some_and(|(r, t)| r == root && route.is_none_or(|x| x == t))) {
            mind::println!("[USB] {}A DEVICE LEFT ALONE ON PORT {} IS GONE", Tag(self.xhci.number), root);
            *s = None;
        }
    }

    /// Looks at every root and hub port: new devices are set up, gone ones removed.
    fn scan(&mut self) {
        if self.xhci.stuck { return; } // set up again first
        for port in 1..=self.xhci.ports().min(64) {
            let changed = self.xhci.acknowledge(port);
            let connected = self.xhci.connected(port);
            let present = (0..MAX_DEVICES).find(|&i| self.devices[i].is_some_and(|d| d.parent.is_none() && d.root as usize == port));
            if changed { self.root_failed &= !(1 << (port - 1)); self.root_tries[port - 1] = 0; mind::println!("[USB] {}PORT {}: {} (PORTSC {:08X})", Tag(self.xhci.number), port, if connected { "CONNECTED" } else { "DISCONNECTED" }, self.xhci.port_status(port)); }
            if let Some(index) = present { if !connected || changed { self.remove(index); } else { continue; } }
            if !connected { self.forget_suspects(port as u8, None); }
            if !connected || self.root_failed & 1 << (port - 1) != 0 || self.suspect(port as u8, 0) { continue; }
            // A new connection is reset only once it held for 100 ms (000-DRV-0077); its own flaps are not another one.
            if changed {
                if !self.xhci.debounced(port) { mind::println!("[USB] {}PORT {}: THE CONNECTION DID NOT HOLD FOR {} MS", Tag(self.xhci.number), port, xhci::DEBOUNCE_MS); continue; }
                self.xhci.acknowledge(port);
            }
            self.step = "PORT RESET"; self.xhci.last = 0;
            let (again, before) = (self.root_tries[port - 1] > 0, self.xhci.port_status(port));
            let enabled = self.xhci.enable_port(port, again);
            if again { mind::println!("[USB] {}PORT {}: RESET FOR ANOTHER TRY (PORTSC {:08X}, THEN {:08X})", Tag(self.xhci.number), port, before, self.xhci.port_status(port)); }
            // All but the last try wait a second for an answer: a silent device stops every other one (000-DRV-0185).
            self.xhci.brief = self.root_tries[port - 1] + 1 < ROOT_TRIES;
            let set_up = enabled.and_then(|speed| self.enumerate(port as u8, 0, 0, speed, None, again));
            self.xhci.brief = false;
            if self.xhci.stuck { self.add_suspect(port as u8, 0, format_args!("{}", port)); return; }
            self.xhci.acknowledge(port); // the reset's own change bits are not a new connection
            // The step that failed, the controller's completion code and the port's status (211-PRT-0004: a Mac's ports).
            // Three tries a connection, a scan apart: a device that is slow after the firmware let it go may answer later.
            if set_up.is_none() {
                self.root_tries[port - 1] += 1;
                if self.root_tries[port - 1] >= ROOT_TRIES { self.root_failed |= 1 << (port - 1); }
                mind::println!("[USB] {}PORT {}: DEVICE NOT SET UP AT {} (COMPLETION {}, PORTSC {:08X}, TRY {} OF {})", Tag(self.xhci.number), port, self.step, self.xhci.last, self.xhci.port_status(port), self.root_tries[port - 1], ROOT_TRIES);
            }
        }
        for hub in 0..MAX_DEVICES {
            let Some(device) = self.devices[hub] else { continue };
            if device.hub_ports == 0 { continue; }
            // The ports whose status changed: bit n of the status endpoint's report is port n.
            let mut pending = device.pending;
            if device.status == 0 { pending = 0xFFFE; }
            else if let Some(armed) = self.xhci.armed(device.slot, device.status) {
                let taken = self.xhci.take_reports(armed, |report| { for (i, &byte) in report.iter().take(2).enumerate() { pending |= (byte as u16) << (8 * i); } });
                // Its endpoint failed: polled again here, for a hub has no owner to claim it anew, and every port asked for
                // what was not told meanwhile. It was deaf to every plug from then on (000-DRV-0177).
                if taken.is_err() { self.revive(hub, device.slot, 0x80 | device.status >> 1); pending = 0xFFFE; }
            }
            if let Some(d) = self.devices[hub].as_mut() { d.pending = 0; }
            for port in (1..=device.hub_ports).filter(|&p| pending & 1 << p != 0) {
                if self.xhci.stuck { return; }
                let Some((status, change)) = self.hub_port(hub, port) else {
                    // The hub did not answer: this port and those after it are asked for again, three times in a row at most.
                    if let Some(d) = self.devices[hub].as_mut() { if d.tries.unanswered() { d.pending |= pending & u16::MAX << port; } }
                    break
                };
                if let Some(d) = self.devices[hub].as_mut() { d.tries.answered(); }
                if change & hub::CHANGED_CONNECTION != 0 { let _ = self.control(hub, 0x23, 1, hub::C_PORT_CONNECTION, port as u16, 0); } // CLEAR_FEATURE
                // The other changes (a SuperSpeed hub's link state among them) cleared, so the hub stops reporting them.
                for feature in hub::other_changes(device.speed == 4, change) { let _ = self.control(hub, 0x23, 1, feature, port as u16, 0); }
                let bit = 1u16 << port;
                if change & 1 != 0 { if let Some(d) = self.devices[hub].as_mut() { d.failed &= !bit; d.tries.settled(bit); } }
                let child = (0..MAX_DEVICES).find(|&i| self.devices[i].is_some_and(|d| d.parent == Some((hub, port))));
                let connected = status & hub::CONNECTED != 0;
                if let Some(index) = child { if !connected || change & 1 != 0 { self.remove(index); } else { continue; } }
                let route = device.route | (port as u32) << (4 * device.depth as u32);
                if !connected { self.forget_suspects(device.root, Some(route)); }
                if !connected || self.devices[hub].is_none_or(|d| d.failed & bit != 0) || self.suspect(device.root, route) { continue; }
                if change & 1 != 0 && !self.hub_debounced(hub, port) {
                    mind::println!("[USB] {}PORT {}.{}: THE CONNECTION DID NOT HOLD FOR {} MS", Tag(self.xhci.number), Path(device.root, device.route), port, xhci::DEBOUNCE_MS);
                    continue;
                }
                self.step = "HUB PORT RESET"; self.xhci.last = 0;
                self.xhci.brief = device.tries.first(bit);
                let set_up = self.reset_hub_port(hub, port).and_then(|speed| {
                    let hub_device = self.devices[hub]?;
                    let route = hub_device.route | (port as u32) << (4 * hub_device.depth as u32);
                    self.enumerate(hub_device.root, route, hub_device.depth + 1, speed, Some((hub, port)), false)
                });
                self.xhci.brief = false;
                if self.xhci.stuck { self.add_suspect(device.root, route, format_args!("{}.{}", Path(device.root, device.route), port)); return; }
                if self.hub_port(hub, port).is_some_and(|(_, change)| change & 1 != 0) { let _ = self.control(hub, 0x23, 1, 16, port as u16, 0); }
                let again = self.devices[hub].as_mut().is_some_and(|d| match set_up {
                    Some(_) => { d.tries.settled(bit); false }
                    None if d.tries.failed(bit) => { d.pending |= bit; true }
                    None => { d.failed |= bit; false }
                });
                if set_up.is_none() { mind::println!("[USB] {}PORT {}.{}: DEVICE NOT SET UP AT {} (COMPLETION {}, TRY {} OF 2)", Tag(self.xhci.number), Path(device.root, device.route), port, self.step, self.xhci.last, 2 - again as u8); }
            }
        }
    }

    // Whether a hub port's new connection holds for 100 ms on end (000-DRV-0077), as `Xhci::debounced` for a root port;
    // a connection change seen meanwhile is cleared, so it is not taken for another one.
    fn hub_debounced(&mut self, hub: usize, port: u8) -> bool {
        let (mut stable, mut waited) = (0, 0);
        while waited < xhci::DEBOUNCE_MAX_MS {
            mind::time::sleep(xhci::DEBOUNCE_STEP_MS as usize); waited += xhci::DEBOUNCE_STEP_MS;
            let Some((status, change)) = self.hub_port(hub, port) else { return false };
            if change & hub::CHANGED_CONNECTION != 0 { let _ = self.control(hub, 0x23, 1, hub::C_PORT_CONNECTION, port as u16, 0); stable = 0; continue; }
            if status & hub::CONNECTED != 0 { stable += xhci::DEBOUNCE_STEP_MS; if stable >= xhci::DEBOUNCE_MS { return true; } } else { stable = 0; }
        }
        false
    }

    // Resets a hub port; the speed of the device on it once enabled. A SuperSpeed hub's port that does not come up
    // from a hot reset gets a warm one (BH_PORT_RESET, 211-DRV-0035).
    fn reset_hub_port(&mut self, hub: usize, port: u8) -> Option<u8> {
        let superspeed = self.devices[hub]?.speed == 4;
        let mut status = self.hub_reset(hub, port, hub::PORT_RESET, hub::CHANGED_RESET)?;
        if status & hub::ENABLED == 0 && superspeed {
            mind::println!("[USB] {}HUB PORT {}: NOT ENABLED AFTER A RESET (STATUS {:04X}); A WARM RESET", Tag(self.xhci.number), port, status);
            status = self.hub_reset(hub, port, hub::BH_PORT_RESET, hub::CHANGED_WARM_RESET)?;
        }
        if status & hub::ENABLED == 0 { return None; }
        mind::time::sleep(10); // reset recovery
        Some(hub::speed_after_reset(superspeed, status))
    }

    // One reset of a hub port (`feature`), waited for by its change bit; the port's status after it.
    fn hub_reset(&mut self, hub: usize, port: u8, feature: u16, done: u16) -> Option<u16> {
        self.control(hub, 0x23, 3, feature, port as u16, 0).ok()?; // SET_FEATURE
        let mut status = 0;
        for _ in 0..50 {
            mind::time::sleep(10);
            let (s, change) = self.hub_port(hub, port)?;
            if change & done != 0 { status = s; break; }
        }
        let _ = self.control(hub, 0x23, 1, hub::C_PORT_RESET, port as u16, 0); // CLEAR_FEATURE
        if done == hub::CHANGED_WARM_RESET { let _ = self.control(hub, 0x23, 1, hub::C_BH_PORT_RESET, port as u16, 0); }
        Some(status)
    }

    // The bulk streams of device `index`'s interface `number` end (158-DRV-0082); each endpoint gets its ring back.
    fn end_bulk_streams(&mut self, index: usize, number: u8) {
        let Some(device) = self.devices[index] else { return };
        let mask = self.xhci.bulk_streams_of(device.slot, number);
        for at in (0..device.ring_count).filter(|&at| mask & 1 << device.rings[at].0 != 0) {
            if let Some(ring) = self.xhci.end_bulk_stream(device.slot, device.rings[at].0) { if let Some(d) = self.devices[index].as_mut() { d.rings[at].1 = ring; } }
        }
    }

    // The configuration descriptor of device `index` and its length.
    // The streams of device `index`'s interface `number` replaced by those of `endpoints`' isochronous ones (none: they
    // end), in one Configure Endpoint that drops the old endpoints and adds the new (000-DRV-0073).
    fn streams(&mut self, index: usize, number: u8, endpoints: &[EndpointInfo]) -> Result<()> {
        let device = self.devices[index].ok_or(Error::NotFound)?;
        let (slot, old) = (device.slot, self.xhci.streams_of(device.slot, Some(number)));
        self.xhci.end_streams(slot, Some(number));
        let mut add = 1u32;
        let mut planned = [(0u8, false, 0u16, 0u8, Ring::default()); MAX_ENDPOINTS];
        let mut count = 0;
        for e in endpoints.iter().filter(|e| e.is_isochronous()) {
            let Some(ring) = self.xhci.new_stream(slot, dci(e.address), number, e.is_in(), e.packet, iso_interval(device.speed, e.interval)) else {
                self.xhci.end_streams(slot, Some(number));
                mind::println!("[USB] {}SLOT {} ENDPOINT {:02X}: NO ROOM FOR A STREAM", Tag(self.xhci.number), slot, e.address);
                return Err(Error::NoMemory);
            };
            planned[count] = (dci(e.address), e.is_in(), e.packet, iso_interval(device.speed, e.interval), ring);
            add |= 1 << dci(e.address); count += 1;
        }
        // The slot's context entries: its highest endpoint still configured.
        let kept = device.rings[..device.ring_count].iter().fold(0u32, |m, r| m | 1 << r.0) | self.xhci.streams_of(slot, None) | add;
        let entries = 31 - (kept | 2).leading_zeros();
        self.xhci.input_reset(add);
        self.xhci.input_drop(old & !1);
        self.xhci.slot_context_from(device.output, entries);
        for &(target, input, packet, interval, ring) in &planned[..count] { self.xhci.endpoint_context_isochronous(target, input, packet, interval, ring); }
        if self.xhci.configure(slot).is_none() {
            self.xhci.end_streams(slot, Some(number));
            mind::println!("[USB] {}SLOT {} INTERFACE {}: CONFIGURE ENDPOINT FOR ITS STREAMS FAILED (COMPLETION {})", Tag(self.xhci.number), slot, number, self.xhci.last);
            return Err(Error::Invalid);
        }
        if count > 0 {
            let mut states = [0u32; MAX_ENDPOINTS];
            for (i, p) in planned[..count].iter().enumerate() { states[i] = self.xhci.endpoint_state(device.output, p.0); }
            mind::println!("[USB] {}SLOT {} INTERFACE {}: {} STREAMS CONFIGURED, ENTRIES {}; THEIR STATES {:?}; USBSTS {:08X}", Tag(self.xhci.number), slot, number, count, entries, &states[..count], self.xhci.status());
            // The hub whose transaction translator the device's packets go through: its output slot context.
            if let Some((hub_slot, _)) = device.tt {
                if let Some(hub) = self.devices.iter().flatten().find(|d| d.slot == hub_slot).copied() {
                    let at = hub.output;
                    let words = [self.xhci.dma.read32(at), self.xhci.dma.read32(at + 4), self.xhci.dma.read32(at + 8), self.xhci.dma.read32(at + 12)];
                    mind::println!("[USB] {}HUB SLOT {} OUTPUT SLOT CONTEXT {:08X} {:08X} {:08X} {:08X}", Tag(self.xhci.number), hub_slot, words[0], words[1], words[2], words[3]);
                }
            }
            for p in &planned[..count] {
                let w = self.xhci.context_words(device.output, p.0);
                mind::println!("[USB] {}SLOT {} DCI {}: CONTROL {:08X} {:08X}; SLOT {:08X} {:08X} {:08X} {:08X}; IN {:08X} {:08X} {:08X} {:08X} {:08X} {:08X}; OUT {:08X} {:08X} {:08X} {:08X} {:08X} {:08X}",
                    Tag(self.xhci.number), slot, p.0, w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7], w[8], w[9], w[10], w[11], w[12], w[13], w[14], w[15], w[16], w[17]);
            }
        }
        Ok(())
    }

    // The streams of device `index`'s interface `number` closed. One that plays: SET_INTERFACE to `alternate` first, while
    // its TDs still go out, then the endpoints dropped and their rings freed, whatever the request's end (000-DRV-0081).
    // Those that only bring: their endpoints dropped first, so the device is told on a quiet bus (205-DRV-0168). Its error.
    fn close_streams(&mut self, index: usize, number: u8, alternate: u8) -> core::result::Result<(), u32> {
        let slot = self.devices[index].ok_or(0u32)?.slot;
        let first = close::device_first(self.xhci.streams_of(slot, Some(number)));
        self.xhci.close_streams(slot, number);
        let start = mind::time::monotonic_ns();
        if !first {
            let dropped = self.streams(index, number, &[]);
            let end = mind::time::monotonic_ns();
            let told = self.control(index, 0x01, 11, alternate as u16, number as u16, 0);
            let set = mind::time::monotonic_ns();
            mind::println!("[USB] {}SLOT {} INTERFACE {} SETTING {}: STREAMS CLOSED: ENDPOINTS {} IN {} MS, THEN SET_INTERFACE {} IN {} MS (205-DRV-0168)",
                Tag(self.xhci.number), slot, number, alternate, if dropped.is_ok() { "DROPPED" } else { "NOT DROPPED" }, Ms(end - start), if told.is_ok() { "DONE" } else { "FAILED" }, Ms(set - end));
            return told.map(drop);
        }
        let told = self.control(index, 0x01, 11, alternate as u16, number as u16, 0);
        let set = mind::time::monotonic_ns();
        let dropped = self.streams(index, number, &[]);
        let end = mind::time::monotonic_ns();
        mind::println!("[USB] {}SLOT {} INTERFACE {} SETTING {}: STREAMS CLOSED, THE DEVICE TOLD FIRST: SET_INTERFACE {} IN {} MS, ENDPOINTS {} IN {} MS (000-DRV-0081)",
            Tag(self.xhci.number), slot, number, alternate, if told.is_ok() { "DONE" } else { "FAILED" }, Ms(set - start), if dropped.is_ok() { "DROPPED" } else { "NOT DROPPED" }, Ms(end - set));
        told.map(drop)
    }

    fn config_of(&mut self, index: usize) -> Option<([u8; CONTROL_MAX], usize)> {
        self.control(index, 0x80, 6, 0x0200, 0, 9).ok()?;
        let total = u16::from_le_bytes([self.small(4)[2], self.small(4)[3]]).clamp(9, CONTROL_MAX as u16);
        let got = self.control(index, 0x80, 6, 0x0200, 0, total).ok()?;
        let mut config = [0u8; CONTROL_MAX];
        config[..got].copy_from_slice(self.small(got));
        Some((config, got))
    }
}

impl Host {
    // The xHCI controller a handle names.
    fn root(&mut self, c: usize) -> Result<&mut Controller> { self.roots.get_mut(c).and_then(Option::as_mut).ok_or(Error::NotFound) }

    // The device and interface a handle names, if the client with `badge` holds it.
    fn interface(&self, handle: u32, badge: u16) -> Result<(usize, usize)> {
        let (generation, iface) = ((handle >> 16) as u16, (handle & 0xFF) as usize);
        if let Some((bus, index)) = ehci_device(handle) {
            let device = self.ehci.get(bus).and_then(Option::as_ref).and_then(|b| b.devices.get(index).copied().flatten()).ok_or(Error::NotFound)?;
            if device.generation != generation || iface >= device.count || device.interfaces[iface].owner != badge { return Err(Error::NotFound); }
            return Ok((index, iface));
        }
        if let Some((bus, index)) = ohci_device(handle) {
            let device = self.ohci.get(bus).and_then(Option::as_ref).and_then(|b| b.devices.get(index).copied().flatten()).ok_or(Error::NotFound)?;
            if device.generation != generation || iface >= device.count || device.interfaces[iface].owner != badge { return Err(Error::NotFound); }
            return Ok((index, iface));
        }
        if let Some(index) = dwc2_device(handle) {
            let device = self.dwc2.as_ref().and_then(|b| b.devices.get(index).copied().flatten()).ok_or(Error::NotFound)?;
            if device.generation != generation || iface >= device.count || device.interfaces[iface].owner != badge { return Err(Error::NotFound); }
            return Ok((index, iface));
        }
        let (c, index) = xhci_device(handle);
        let device = self.roots.get(c).and_then(Option::as_ref).and_then(|r| r.devices.get(index).copied().flatten()).ok_or(Error::NotFound)?;
        if device.generation != generation || iface >= device.count || device.interfaces[iface].owner != badge { return Err(Error::NotFound); }
        Ok((index, iface))
    }

    fn buffer(&mut self, badge: u16) -> Result<&mut [u8]> {
        Ok(self.buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice())
    }

    fn claim(&mut self, badge: u16) -> Result<u32> {
        if !known(badge) { return Err(Error::Rights); }
        self.buffer(badge).map_err(|_| Error::Invalid)?; // no buffer: this instance is new to the client
        for c in 0..XHCI_MAX {
            let Some(root) = self.roots[c].as_mut() else { continue };
            for index in 0..MAX_DEVICES {
                let Some(device) = root.devices[index].as_mut() else { continue };
                let Some(iface) = (0..device.count).find(|&i| claims(badge, &device.interfaces[i].info) && device.interfaces[i].owner == 0) else { continue };
                let (info, generation, slot) = (device.interfaces[iface].claim(badge), device.generation, device.slot);
                // A polled endpoint that failed under the last owner runs again for this one (213-DRV-0131).
                for endpoint in info.endpoints() { root.revive(index, slot, endpoint.address); }
                info.encode(self.buffer(badge)?);
                return Ok(handle(generation, 0x20 * c + index, iface));
            }
        }
        for b in 0..self.ehci.len() {
            let Some(bus) = self.ehci[b].as_mut() else { continue };
            for index in 0..bus.devices.len() {
                let Some(device) = bus.devices[index].as_mut() else { continue };
                let Some(iface) = (0..device.count).find(|&i| claims(badge, &device.interfaces[i].info) && device.interfaces[i].owner == 0) else { continue };
                let (info, generation) = (device.interfaces[iface].claim(badge), device.generation);
                for endpoint in info.endpoints() { bus.revive(index, endpoint.address); } // as xHCI's above (000-DRV-0177)
                info.encode(self.buffer(badge)?);
                return Ok(handle(generation, EHCI_BYTE + BUS_BYTES * b + index, iface));
            }
        }
        for o in 0..self.ohci.len() {
            let Some(bus) = self.ohci[o].as_mut() else { continue };
            for index in 0..bus.devices.len() {
                let Some(device) = bus.devices[index].as_mut() else { continue };
                let Some(iface) = (0..device.count).find(|&i| claims(badge, &device.interfaces[i].info) && device.interfaces[i].owner == 0) else { continue };
                let (info, generation) = (device.interfaces[iface].claim(badge), device.generation);
                for endpoint in info.endpoints() { bus.revive(index, endpoint.address); } // as xHCI's above (000-DRV-0177)
                info.encode(self.buffer(badge)?);
                return Ok(handle(generation, OHCI_BYTE + BUS_BYTES * o + index, iface));
            }
        }
        if let Some(bus) = self.dwc2.as_mut() {
            for index in 0..bus.devices.len() {
                let Some(device) = bus.devices[index].as_mut() else { continue };
                let Some(iface) = (0..device.count).find(|&i| claims(badge, &device.interfaces[i].info) && device.interfaces[i].owner == 0) else { continue };
                let (info, generation) = (device.interfaces[iface].claim(badge), device.generation);
                for endpoint in info.endpoints() { bus.revive(index, endpoint.address); } // as xHCI's above (000-DRV-0177)
                info.encode(self.buffer(badge)?);
                return Ok(handle(generation, DWC2_BYTE + index, iface));
            }
        }
        Err(Error::NotFound)
    }

    fn release(&mut self, handle: u32, badge: u16) -> Result<()> {
        let (index, iface) = self.interface(handle, badge)?;
        if let Some((b, _)) = ehci_device(handle) {
            let bus = self.ehci[b].as_mut().ok_or(Error::NotFound)?;
            let device = bus.devices[index].as_mut().ok_or(Error::NotFound)?;
            device.interfaces[iface].owner = 0;
            let info = device.interfaces[iface].info;
            for endpoint in info.endpoints() { if let Some(qh) = bus.pipe_of(index, endpoint.address) { bus.hc.forget(qh); } }
            if bus.stop_stream(index, iface) { let _ = bus.control(index, 0x01, 11, 0, info.number as u16, 0); }
            return Ok(());
        }
        if let Some((o, _)) = ohci_device(handle) {
            let bus = self.ohci[o].as_mut().ok_or(Error::NotFound)?;
            let device = bus.devices[index].as_mut().ok_or(Error::NotFound)?;
            device.interfaces[iface].owner = 0;
            let info = device.interfaces[iface].info;
            for endpoint in info.endpoints() { if let Some(ed) = bus.pipe_of(index, endpoint.address) { bus.hc.forget(ed); } }
            return Ok(());
        }
        if dwc2_device(handle).is_some() {
            let bus = self.dwc2.as_mut().ok_or(Error::NotFound)?;
            let device = bus.devices[index].as_mut().ok_or(Error::NotFound)?;
            device.interfaces[iface].owner = 0;
            let info = device.interfaces[iface].info;
            for endpoint in info.endpoints() { if let Some(p) = bus.pipe_of(index, endpoint.address) { bus.hc.forget(p); } }
            return Ok(());
        }
        let root = self.root(xhci_device(handle).0)?;
        let device = root.devices[index].as_mut().ok_or(Error::NotFound)?;
        device.interfaces[iface].owner = 0;
        let (slot, info) = (device.slot, device.interfaces[iface].info);
        for endpoint in info.endpoints() { root.xhci.forget(slot, dci(endpoint.address)); root.revive(index, slot, endpoint.address); }
        // Its streams end, and the device goes back to setting 0.
        root.end_bulk_streams(index, info.number);
        if root.xhci.streams_of(slot, Some(info.number)) != 0 { let _ = root.close_streams(index, info.number, 0); }
        Ok(())
    }

    fn release_all(&mut self, badge: u16) {
        if let Some(bus) = self.dwc2.as_mut() {
            for index in 0..bus.devices.len() {
                let Some(device) = bus.devices[index] else { continue };
                for iface in (0..device.count).filter(|&i| device.interfaces[i].owner == badge) {
                    for endpoint in device.interfaces[iface].info.endpoints() { if let Some(p) = bus.pipe_of(index, endpoint.address) { bus.hc.forget(p); } }
                    if let Some(d) = bus.devices[index].as_mut() { d.interfaces[iface].leave(); }
                }
            }
        }
        for bus in self.ohci.iter_mut().flatten() {
            for index in 0..bus.devices.len() {
                let Some(device) = bus.devices[index] else { continue };
                for iface in (0..device.count).filter(|&i| device.interfaces[i].owner == badge) {
                    for endpoint in device.interfaces[iface].info.endpoints() { if let Some(ed) = bus.pipe_of(index, endpoint.address) { bus.hc.forget(ed); } }
                    if let Some(d) = bus.devices[index].as_mut() { d.interfaces[iface].leave(); }
                }
            }
        }
        for bus in self.ehci.iter_mut().flatten() {
            for index in 0..bus.devices.len() {
                let Some(device) = bus.devices[index] else { continue };
                for iface in (0..device.count).filter(|&i| device.interfaces[i].owner == badge) {
                    for endpoint in device.interfaces[iface].info.endpoints() { if let Some(qh) = bus.pipe_of(index, endpoint.address) { bus.hc.forget(qh); } }
                    if let Some(d) = bus.devices[index].as_mut() { d.interfaces[iface].leave(); }
                    // A stream of the client's earlier instance stops, and its device goes back to setting 0.
                    if bus.stop_stream(index, iface) { let _ = bus.control(index, 0x01, 11, 0, device.interfaces[iface].info.number as u16, 0); }
                }
            }
        }
        for root in self.roots.iter_mut().flatten() {
            for index in 0..MAX_DEVICES {
                let Some(device) = root.devices[index] else { continue };
                for iface in (0..device.count).filter(|&i| device.interfaces[i].owner == badge) {
                    for endpoint in device.interfaces[iface].info.endpoints() { root.xhci.forget(device.slot, dci(endpoint.address)); root.revive(index, device.slot, endpoint.address); }
                    if let Some(d) = root.devices[index].as_mut() { d.interfaces[iface].leave(); }
                    let number = device.interfaces[iface].info.number;
                    root.end_bulk_streams(index, number);
                    if root.xhci.streams_of(device.slot, Some(number)) != 0 { let _ = root.close_streams(index, number, 0); }
                }
            }
        }
    }

    // A class driver may ask its interface (class and vendor requests, standard ones to the interface), its endpoints
    // (clearing a halt) and descriptors; it may not change the device's address or configuration.
    fn allowed(info: &Interface, request_type: u8, request: u8, index: u16) -> bool {
        let (kind, recipient) = ((request_type >> 5) & 3, request_type & 0x1F);
        match (kind, recipient) {
            (0, 0) => request == 6 && request_type & 0x80 != 0, // GET_DESCRIPTOR from the device
            // A USB-serial converter is set up by vendor requests to the device (800-LNK-0002); it has no other interface.
            (2, 0) => mind::usb::is_serial(info.vendor, info.product),
            // A Bluetooth controller's HCI command: a class request 0 to the device, host to device (700-DRV-0043).
            (1, 0) => mind::usb::is_bluetooth(info) && request == 0 && request_type & 0x80 == 0,
            (0, 1) if request == 11 => false, // SET_INTERFACE: `select`, which knows the setting's endpoints
            (_, 1) => index as u8 == info.number,
            (_, 2) => info.endpoints().iter().any(|e| e.address == index as u8),
            _ => false,
        }
    }

    fn control_request(&mut self, badge: u16, handle: u32, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<u16> {
        let (device, iface) = self.interface(handle, badge)?;
        if let Some((b, _)) = ehci_device(handle) { return self.ehci_control(b, badge, device, iface, request_type, request, value, index, length); }
        if let Some((o, _)) = ohci_device(handle) { return self.ohci_control(o, badge, device, iface, request_type, request, value, index, length); }
        if dwc2_device(handle).is_some() { return self.dwc2_control(badge, device, iface, request_type, request, value, index, length); }
        let c = xhci_device(handle).0;
        let root = self.root(c)?;
        let found = root.devices[device].ok_or(Error::NotFound)?;
        let info = found.interfaces[iface].info;
        // An endpoint of the interface's selected setting is the interface's too while its stream runs: a USB audio
        // endpoint is told its sampling frequency there (000-DRV-0073).
        let streams = request_type & 0x1F == 2 && index <= 0xFF && root.xhci.streams_of(found.slot, Some(info.number)) & 1 << dci(index as u8) != 0;
        if !Self::allowed(&info, request_type, request, index) && !streams { return Err(Error::Rights); }
        if length as usize > CONTROL_MAX { return Err(Error::Invalid); }
        let input = request_type & 0x80 != 0;
        if !input { let data: [u8; CONTROL_MAX] = { let mut d = [0; CONTROL_MAX]; d[..length as usize].copy_from_slice(&self.buffer(badge)?[..length as usize]); d }; self.root(c)?.small(length as usize).copy_from_slice(&data[..length as usize]); }
        let root = self.root(c)?;
        root.xhci.brief = info.class == HID;
        let got = root.control(device, request_type, request, value, index, length);
        root.xhci.brief = false;
        let got = got.map_err(refused)?;
        if input { let mut data = [0u8; CONTROL_MAX]; data[..got].copy_from_slice(self.root(c)?.small(got)); self.buffer(badge)?[..got].copy_from_slice(&data[..got]); }
        let queued = self.pending.iter().flatten().any(|p| p.c == c && p.slot == found.slot && p.target == dci(index as u8));
        if (request_type, request, value) == (0x02, 1, 0) && !queued { self.root(c)?.rewind(device, index as u8); }
        Ok(got as u16)
    }

    // A client's bulk transfer (000-DRV-0101). On xHCI it is started and answered at once if it ends within
    // BULK_SPIN_NS; else its answer is deferred and the loop gives it (`bulks`), usb_host serving the other clients
    // meanwhile. On EHCI it is waited on, as before.
    fn bulk_request(&mut self, badge: u16, handle: u32, address: u8, offset: u32, length: u32, mut call: wire::Call) {
        if let Some((b, _)) = ehci_device(handle) {
            let r = self.interface(handle, badge).and_then(|(index, iface)| self.ehci_bulk(b, badge, index, iface, address, offset, length));
            let _ = usb::reply_bulk(call, r);
            return;
        }
        if let Some((o, _)) = ohci_device(handle) {
            let r = self.interface(handle, badge).and_then(|(index, iface)| self.ohci_bulk(o, badge, index, iface, address, offset, length));
            let _ = usb::reply_bulk(call, r);
            return;
        }
        if dwc2_device(handle).is_some() {
            let r = self.interface(handle, badge).and_then(|(index, iface)| self.dwc2_bulk(badge, index, iface, address, offset, length));
            let _ = usb::reply_bulk(call, r);
            return;
        }
        let mut p = match self.bulk_begin(badge, handle, address, offset as usize, length as usize) { Ok(p) => p, Err(e) => { let _ = usb::reply_bulk(call, Err(e)); return } };
        if p.started && BULK_SPIN_NS > 0 {
            let done = self.roots[p.c].as_mut().and_then(|r| r.xhci.finished(p.slot, p.target, BULK_SPIN_NS));
            if let Some(done) = done { let r = self.bulk_end(&p, done); let _ = usb::reply_bulk(call, r); return; }
        }
        let free = self.pending.iter().position(Option::is_none);
        match (free, call.defer()) {
            (Some(at), Ok(())) => { p.call = Some(call); self.pending[at] = Some(p); self.deferred += 1; self.tally.deferred += 1; }
            // No room to defer it: waited on, as before.
            _ => {
                self.tally.waited += 1;
                let r = loop {
                    if !p.started { break Err(Error::Other(mind::abi::ERR_BUSY)); }
                    let done = self.roots[p.c].as_mut().and_then(|r| r.xhci.finished(p.slot, p.target, BULK_TIMEOUT_MS * 1_000_000));
                    break match done { Some(done) => self.bulk_end(&p, done), None => { self.abandon(&p); Err(Error::Other(ERR_TIMEOUT)) } };
                };
                let _ = usb::reply_bulk(call, r);
            }
        }
    }

    // A bulk transfer checked and, when a DMA buffer is free, put on its ring: a pool page for up to a page, else DATA
    // (one such transfer a controller at a time). Its call is set once it is deferred.
    fn bulk_begin(&mut self, badge: u16, handle: u32, address: u8, offset: usize, length: usize) -> Result<Pending> {
        let (index, iface) = self.interface(handle, badge)?;
        let c = xhci_device(handle).0;
        let device = self.root(c)?.devices[index].ok_or(Error::NotFound)?;
        let endpoint = device.interfaces[iface].info.endpoints().iter().copied().find(|e| e.address == address && e.is_bulk()).ok_or(Error::Invalid)?;
        let size = self.buffer(badge)?.len();
        if length == 0 || length > BULK_MAX || offset.checked_add(length).is_none_or(|end| end > size) { return Err(Error::Invalid); }
        let target = dci(endpoint.address);
        let at = device.rings[..device.ring_count].iter().position(|r| r.0 == target).ok_or(Error::Invalid)?;
        // A bulk stream holds the endpoint's ring while it runs (usb.wit 1.6), and so does a transfer not answered yet.
        if self.root(c)?.xhci.stream(device.slot, target).is_some() { return Err(Error::Invalid); }
        if self.pending.iter().flatten().any(|p| p.c == c && p.slot == device.slot && p.target == target) { return Err(Error::Invalid); }
        let generation = self.root(c)?.generation;
        let mut p = Pending { call: None, badge, c, generation, index, device: device.generation, at, slot: device.slot, target, address, input: endpoint.is_in(),
            offset, length, page: None, since: mind::time::uptime_ms() as u64, started: false };
        self.place(&mut p);
        Ok(p)
    }

    // Transfer `p` on its ring if a DMA buffer is free for it: its bytes there first when it is OUT.
    fn place(&mut self, p: &mut Pending) {
        let data_busy = self.pending.iter().flatten().any(|q| q.c == p.c && q.started && q.page.is_none());
        let Host { roots, buffers, .. } = self;
        let Some(root) = roots.get_mut(p.c).and_then(Option::as_mut) else { return };
        let page = if p.length <= xhci::PAGE { root.xhci.alloc() } else { None };
        if pending::place(p.length, xhci::PAGE, page.is_some(), data_busy) == pending::Place::Wait { return; }
        let Some(buffer) = buffers.get_mut(p.badge as usize).and_then(Option::as_mut) else { if let Some(page) = page { root.xhci.release(page); } return };
        let place = page.unwrap_or(DATA);
        if !p.input { root.xhci.dma.bytes(place, p.length).copy_from_slice(&buffer.as_mut_slice()[p.offset..p.offset + p.length]); }
        let Some(device) = root.devices[p.index].as_mut() else { if let Some(page) = page { root.xhci.release(page); } return };
        let mut ring = device.rings[p.at].1;
        let data = root.xhci.physical(place);
        root.xhci.start(p.slot, p.target, &mut ring, &[(data, p.length as u32, TYPE_NORMAL << 10 | IOC | ISP)]);
        if let Some(d) = root.devices[p.index].as_mut() { d.rings[p.at].1 = ring; }
        (p.page, p.started) = (page, true);
    }

    // Transfer `p`'s end: the bytes it moved (an IN one's copied to the client's buffer), or the error, its endpoint
    // reset as before; its DMA page back to the pool.
    fn bulk_end(&mut self, p: &Pending, done: core::result::Result<u32, u32>) -> Result<u32> {
        let Host { roots, buffers, .. } = self;
        let root = roots.get_mut(p.c).and_then(Option::as_mut).ok_or(Error::NotFound)?;
        let place = p.page.unwrap_or(DATA);
        let result = match done {
            Ok(residue) => {
                let got = p.length.saturating_sub(residue as usize);
                if p.input {
                    let buffer = buffers.get_mut(p.badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
                    buffer[p.offset..p.offset + got].copy_from_slice(root.xhci.dma.bytes(place, got));
                }
                Ok(got as u32)
            }
            Err(code) => {
                // A stall or another error halted the endpoint on the controller: reset it on both sides, so the next
                // transfer can run (BOT recovery; a transaction error halts it too, 211-DRV-0053).
                if let Some(ring) = root.devices[p.index].map(|d| d.rings[p.at].1) { root.xhci.recover(p.slot, p.target, &ring); }
                let _ = root.control(p.index, 0x02, 1, 0, p.address as u16, 0); // CLEAR_FEATURE ENDPOINT_HALT
                if code != STALL { mind::println!("[USB] SLOT {} ENDPOINT {:02X}: COMPLETION {}; THE ENDPOINT IS RESET", p.slot, p.address, code); }
                Err(Error::Invalid)
            }
        };
        if let Some(page) = p.page { root.xhci.release(page); }
        result
    }

    // Transfer `p` given up: its endpoint stopped and its TRB left behind, or every later transfer waits behind it (the
    // MacBook Pro's stick, 211-DRV-0053); its page back, once the controller cannot write it any more.
    fn abandon(&mut self, p: &Pending) {
        let Some(root) = self.roots.get_mut(p.c).and_then(Option::as_mut).filter(|r| r.generation == p.generation) else { return };
        if p.started { if let Some(ring) = root.devices[p.index].map(|d| d.rings[p.at].1) { root.xhci.restart(p.slot, p.target, &ring, false); } }
        if let Some(page) = p.page { root.xhci.release(page); }
    }

    // The deferred bulk transfers, from the loop (000-DRV-0101): each that ended is answered; one whose device, controller
    // or client went is answered not-found; one that waited for DATA is put on its ring once DATA is free; one with no
    // completion for BULK_TIMEOUT_MS is stopped and answered as timed out.
    fn bulks(&mut self) {
        for at in 0..MAX_PENDING {
            let Some(mut p) = self.pending[at].take() else { continue };
            let here = self.roots.get(p.c).and_then(Option::as_ref).filter(|r| r.generation == p.generation)
                .is_some_and(|r| r.devices[p.index].is_some_and(|d| d.generation == p.device && d.slot == p.slot));
            if here && !p.started { self.place(&mut p); if !p.started { self.pending[at] = Some(p); continue; } }
            let ended = if here { self.roots[p.c].as_mut().and_then(|r| r.xhci.finished(p.slot, p.target, 0)) } else { None };
            let waited = (mind::time::uptime_ms() as u64).saturating_sub(p.since);
            match pending::answer(here, false, ended, p.length, waited, BULK_TIMEOUT_MS) {
                None => self.pending[at] = Some(p),
                Some(pending::Answer::Gone) => {
                    // Its controller was set up again or its device went: the pages went with them, or go back here.
                    if let Some(root) = self.roots.get_mut(p.c).and_then(Option::as_mut).filter(|r| r.generation == p.generation) { if let Some(page) = p.page { root.xhci.release(page); } }
                    answer(&mut p, Err(Error::NotFound));
                    self.tally.gone += 1;
                }
                Some(pending::Answer::TimedOut) => { self.abandon(&p); answer(&mut p, Err(Error::Other(ERR_TIMEOUT))); self.tally.timed_out += 1; }
                Some(pending::Answer::Stopped) => { self.abandon(&p); answer(&mut p, Err(Error::NotFound)); self.tally.forgotten += 1; }
                Some(pending::Answer::Moved(_) | pending::Answer::Reset(_)) => {
                    let r = self.bulk_end(&p, ended.unwrap_or(Err(0)));
                    // The first answered from the loop is said, with how long it took (000-DRV-0101).
                    if !self.said_deferred { self.said_deferred = true; mind::println!("[USB] A BULK TRANSFER ANSWERED FROM THE LOOP: SLOT {} ENDPOINT {:02X}, {} BYTES, {} MS (000-DRV-0101)", p.slot, p.address, p.length, waited); }
                    answer(&mut p, r);
                    self.tally.answered += 1;
                    self.tally.longest_ms = self.tally.longest_ms.max(waited);
                }
            }
        }
    }

    // The bulk transfers of client `badge`'s earlier instance, given up when a new one attaches.
    fn forget_bulks(&mut self, badge: u16) {
        for at in 0..MAX_PENDING {
            if !self.pending[at].as_ref().is_some_and(|p| p.badge == badge) { continue; }
            let Some(mut p) = self.pending[at].take() else { continue };
            if pending::answer(true, true, None, p.length, 0, BULK_TIMEOUT_MS) != Some(pending::Answer::Stopped) { continue; }
            self.abandon(&p);
            answer(&mut p, Err(Error::NotFound));
            self.tally.forgotten += 1;
        }
    }

    // The minute's tally said when it held any, then begun again.
    fn say_tally(&mut self) {
        let now = mind::time::uptime_ms() as u64;
        if now.saturating_sub(self.tally.since) < 60_000 { return; }
        let t = &self.tally;
        if t.deferred + t.waited > 0 {
            mind::println!("[USB] BULK TRANSFERS FROM THE LOOP IN THE LAST MINUTE: {} DEFERRED, {} ANSWERED, {} NOT FOUND, {} TIMED OUT, {} STOPPED, {} WAITED ON; THE LONGEST {} MS (000-DRV-0101)",
                t.deferred, t.answered, t.gone, t.timed_out, t.forgotten, t.waited, t.longest_ms);
        }
        self.tally = Tally { since: now, ..Tally::default() };
    }
    fn pending_bulks(&self) -> bool { self.pending.iter().any(Option::is_some) }

    // Reports of an interrupt IN endpoint, each after a length byte; with `longest` (usb.wit 1.1), reports of several
    // packets after two length bytes. xHCI keeps to one packet of up to 64 bytes for now (211-DRV-0018).
    fn reports(&mut self, badge: u16, handle: u32, address: u8, longest: Option<u16>) -> Result<u16> {
        let (index, iface) = self.interface(handle, badge)?;
        if longest.is_some_and(|l| l == 0 || l as usize > 512) { return Err(Error::Invalid); }
        if let Some((b, _)) = ehci_device(handle) { return self.ehci_reports(b, badge, index, iface, address, longest); }
        if let Some((o, _)) = ohci_device(handle) { return self.ohci_reports(o, badge, index, iface, address, longest); }
        if dwc2_device(handle).is_some() { return self.dwc2_reports(badge, index, iface, address, longest); }
        let c = xhci_device(handle).0;
        let device = self.root(c)?.devices[index].ok_or(Error::NotFound)?;
        // An interrupt IN endpoint, or a full-speed bulk IN one, polled a packet at a time (usb.wit 1.3, 800-LNK-0002).
        let endpoint = device.interfaces[iface].info.endpoints().iter().copied()
            .find(|e| e.address == address && e.is_in() && (e.is_interrupt() || e.is_bulk() && e.packet <= 64)).ok_or(Error::Invalid)?;
        let target = dci(address);
        let xhci = &mut self.root(c)?.xhci;
        let armed = match xhci.armed(device.slot, target) {
            Some(armed) => armed,
            None => {
                let ring = device.rings[..device.ring_count].iter().find(|r| r.0 == target).ok_or(Error::Invalid)?.1;
                // A Bluetooth controller's events too lose nothing: an event of many packets broken by one dropped is lost whole (700-DRV-0047).
                let lossless = endpoint.is_bulk() || badge == mind::usb::BADGE_BLUETOOTH;
                if !xhci.arm(device.slot, target, ring, endpoint.packet, lossless) { return Err(Error::NoMemory); }
                mind::println!("[USB] {}SLOT {} ENDPOINT {}: POLLED (PACKET {}, INTERVAL {})", Tag(xhci.number), device.slot, target, endpoint.packet, endpoint.interval);
                xhci.armed(device.slot, target).ok_or(Error::NoMemory)?
            }
        };
        let wide = longest.is_some();
        let mut out = [0u8; 8 * 66]; let mut at = 0;
        let count = xhci.take_reports(armed, |report| { at += put(&mut out[at..], report, wide); })
            .map_err(|_| Error::NotFound)?;
        self.buffer(badge)?[..at].copy_from_slice(&out[..at]);
        Ok(count as u16)
    }

    // The same requests for a device on EHCI bus `b` (211-DRV-0004).
    #[allow(clippy::too_many_arguments)]
    fn ehci_control(&mut self, b: usize, badge: u16, device: usize, iface: usize, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<u16> {
        let Host { ehci, buffers, .. } = self;
        let bus = ehci[b].as_mut().ok_or(Error::NotFound)?;
        let info = bus.devices[device].ok_or(Error::NotFound)?.interfaces[iface].info;
        if !Self::allowed(&info, request_type, request, index) { return Err(Error::Rights); }
        if length as usize > CONTROL_MAX { return Err(Error::Invalid); }
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let input = request_type & 0x80 != 0;
        if !input { bus.hc.small(length as usize).copy_from_slice(&buffer[..length as usize]); }
        bus.hc.brief = info.class == HID;
        let got = bus.control(device, request_type, request, value, index, length);
        bus.hc.brief = false;
        let got = got.map_err(refused)?;
        if input { buffer[..got].copy_from_slice(bus.hc.small(got)); }
        Ok(got as u16)
    }

    #[allow(clippy::too_many_arguments)]
    fn ehci_bulk(&mut self, b: usize, badge: u16, index: usize, iface: usize, address: u8, offset: u32, length: u32) -> Result<u32> {
        let Host { ehci, buffers, .. } = self;
        let bus = ehci[b].as_mut().ok_or(Error::NotFound)?;
        let endpoint = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info.endpoints().iter().copied().find(|e| e.address == address && e.is_bulk()).ok_or(Error::Invalid)?;
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let (offset, length) = (offset as usize, length as usize);
        if length == 0 || length > BULK_MAX || offset.checked_add(length).is_none_or(|end| end > buffer.len()) { return Err(Error::Invalid); }
        let qh = bus.pipe_of(index, address).ok_or(Error::Invalid)?;
        if bus.hc.polled(qh) || bus.hc.armed(qh).is_some() { return Err(Error::Invalid); } // `isochronous` or `reports` gives its transfers
        if !endpoint.is_in() { bus.hc.data(length).copy_from_slice(&buffer[offset..offset + length]); }
        match bus.bulk(index, qh, endpoint.is_in(), length) {
            Ok(got) => { if endpoint.is_in() { buffer[offset..offset + got].copy_from_slice(bus.hc.data(got)); } Ok(got as u32) }
            Err(STALL) => { let _ = bus.control(index, 0x02, 1, 0, address as u16, 0); Err(Error::Invalid) } // CLEAR_FEATURE ENDPOINT_HALT
            Err(code) => Err(refused(code)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ehci_reports(&mut self, b: usize, badge: u16, index: usize, iface: usize, address: u8, longest: Option<u16>) -> Result<u16> {
        let Host { ehci, buffers, .. } = self;
        let bus = ehci[b].as_mut().ok_or(Error::NotFound)?;
        // An interrupt IN endpoint, or a full-speed bulk IN one polled a packet at a time (usb.wit 1.3).
        let endpoint = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info.endpoints().iter().copied()
            .find(|e| e.address == address && e.is_in() && (e.is_interrupt() || e.is_bulk() && e.packet <= 64)).ok_or(Error::Invalid)?;
        let qh = bus.pipe_of(index, address).ok_or(Error::Invalid)?;
        if bus.hc.polled(qh) { return Err(Error::Invalid); } // `isochronous` gives its transfers
        let wanted = longest.filter(|&l| l > endpoint.packet);
        let armed = match bus.hc.armed(qh) {
            Some(armed) if wanted.is_some_and(|l| l as u32 != bus.hc.armed_length(armed)) => return Err(Error::Invalid),
            Some(armed) => armed,
            None => {
                if !bus.hc.arm(qh, endpoint.packet, wanted) { return Err(Error::NoMemory); }
                mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: POLLED (PACKET {}, INTERVAL {}, REPORTS UP TO {} BYTES)", b, bus.address_of(index), address, endpoint.packet, endpoint.interval,
                    wanted.unwrap_or(endpoint.packet));
                let armed = bus.hc.armed(qh).ok_or(Error::NoMemory)?;
                if endpoint.is_bulk() || badge == mind::usb::BADGE_BLUETOOTH { bus.hc.keep_all(armed); }
                armed
            }
        };
        let wide = longest.is_some();
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let mut at = 0;
        let count = bus.hc.take_reports(armed, |report| { at += put(&mut buffer[at..], report, wide); }).map_err(|_| Error::NotFound)?;
        Ok(count as u16)
    }

    // Alternate setting `alternate` of a claimed interface (usb.wit 1.2, 158); its isochronous endpoints stream (on xHCI
    // IN and OUT, 000-DRV-0073).
    fn select(&mut self, badge: u16, handle: u32, alternate: u8) -> Result<()> {
        let (index, iface) = self.interface(handle, badge)?;
        if let Some((b, _)) = ehci_device(handle) { return self.ehci_select(b, badge, index, iface, alternate); }
        if let Some((o, _)) = ohci_device(handle) { return self.ohci_select(o, badge, index, iface, alternate); }
        if dwc2_device(handle).is_some() { return self.dwc2_select(badge, index, iface, alternate); }
        let root = self.root(xhci_device(handle).0)?;
        let device = root.devices[index].ok_or(Error::NotFound)?;
        let mut info = device.interfaces[iface].info;
        // Setting 0's endpoints are the interface's own from its set-up, so a close reads no descriptor (000-DRV-0081).
        let (endpoints, count) = if close::reads_descriptor(alternate, info.endpoints().iter().any(EndpointInfo::is_isochronous)) {
            let (config, total) = root.config_of(index).ok_or(Error::Other(ERR_TIMEOUT))?;
            setting(&config[..total], info.number, alternate).ok_or(Error::Invalid)?
        } else { (info.endpoints, info.count) };
        let streams = &endpoints[..count as usize];
        if root.no_isochronous && streams.iter().any(EndpointInfo::is_isochronous) {
            mind::println!("[USB] {}SLOT {} INTERFACE {} SETTING {}: REFUSED: THIS CONTROLLER TAKES NO STREAM (IT STOPPED WITH AN ERROR WHILE IT STREAMED)", Tag(root.xhci.number), device.slot, info.number, alternate);
            return Err(Error::Invalid);
        }
        match close::order(root.xhci.streams_of(device.slot, Some(info.number)) != 0, streams.iter().any(EndpointInfo::is_isochronous)) {
            close::Order::RequestFirst => root.close_streams(index, info.number, alternate).map_err(refused)?,
            order => {
                if order == close::Order::EndpointsFirst { root.streams(index, info.number, streams)?; }
                if let Err(code) = root.control(index, 0x01, 11, alternate as u16, info.number as u16, 0) {
                    let _ = root.streams(index, info.number, &[]);
                    return Err(refused(code));
                }
            }
        }
        for t in streams.iter().filter(|e| e.is_isochronous()) {
            let Some(at) = root.xhci.stream(device.slot, dci(t.address)) else { continue };
            if t.is_in() { root.xhci.take_stream(at, &mut []); } // every TD on the ring
            mind::println!("[USB] {}SLOT {} INTERFACE {} SETTING {}: ENDPOINT {:02X} STREAMS {} ({} BYTES EVERY {} US); STATE {}, USBSTS {:08X}", Tag(root.xhci.number), device.slot, info.number, alternate,
                t.address, if t.is_in() { "IN" } else { "OUT" }, (t.packet & 0x7FF) as u32 * ((t.packet >> 11 & 3) as u32 + 1), 125u32 << iso_interval(device.speed, t.interval),
                root.xhci.endpoint_state(device.output, dci(t.address)), root.xhci.status());
        }
        (info.endpoints, info.count) = (endpoints, count);
        info.encode(self.buffer(badge)?);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn ehci_select(&mut self, b: usize, badge: u16, index: usize, iface: usize, alternate: u8) -> Result<()> {
        let Host { ehci, buffers, .. } = self;
        let bus = ehci[b].as_mut().ok_or(Error::NotFound)?;
        let device = bus.devices[index].ok_or(Error::NotFound)?;
        let mut info = device.interfaces[iface].info;
        let (config, total) = bus.config(index).ok_or(Error::Other(ERR_TIMEOUT))?;
        let (endpoints, count) = setting(&config[..total], info.number, alternate).ok_or(Error::Invalid)?;
        // The interface's stream stops before its setting changes.
        bus.stop_stream(index, iface);
        let stream = endpoints[..count as usize].iter().copied().find(|e| e.is_isochronous() && e.is_in());
        let address = bus.address_of(index);
        if let Some(e) = stream {
            let why = if bus.streams.iter().all(Option::is_some) { Some("TWO STREAMS RUN ON THIS CONTROLLER") } else if info.speed != 3 { Some("NOT A HIGH-SPEED DEVICE (SPLIT ISOCHRONOUS IS NOT DONE)") } else { None };
            if let Some(why) = why { mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: NO STREAM: {}", b, address, e.address, why); return Err(Error::Invalid); }
        }
        bus.control(index, 0x01, 11, alternate as u16, info.number as u16, 0).map_err(refused)?;
        if let Some(e) = stream {
            match bus.hc.start_iso(address, e.address & 0xF, e.packet, e.interval) {
                Ok(frames) => {
                    if let Some(free) = bus.streams.iter_mut().find(|s| s.is_none()) { *free = Some(ehci::Stream { index, iface, endpoint: e.address, told: false }); }
                    mind::println!("[USB] EHCI {} DEVICE {} INTERFACE {} SETTING {}: ENDPOINT {:02X} STREAMS ({} BYTES A MICROFRAME EVERY {}, {} FRAMES OF ITDS)",
                        b, address, info.number, alternate, e.address, (e.packet & 0x7FF) as u32 * ((e.packet >> 11 & 3) as u32 + 1), 1u32 << (e.interval.clamp(1, 4) - 1), frames);
                }
                Err(why) => {
                    mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: NO STREAM: {}", b, address, e.address, why);
                    let _ = bus.control(index, 0x01, 11, 0, info.number as u16, 0);
                    return Err(Error::Invalid);
                }
            }
        }
        (info.endpoints, info.count) = (endpoints, count);
        info.encode(buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice());
        Ok(())
    }

    // The same requests for a device on OHCI bus `o` (100004-DRV-0067), as on EHCI; no isochronous setting.
    #[allow(clippy::too_many_arguments)]
    fn ohci_control(&mut self, o: usize, badge: u16, device: usize, iface: usize, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<u16> {
        let Host { ohci, buffers, .. } = self;
        let bus = ohci[o].as_mut().ok_or(Error::NotFound)?;
        let info = bus.devices[device].ok_or(Error::NotFound)?.interfaces[iface].info;
        if !Self::allowed(&info, request_type, request, index) { return Err(Error::Rights); }
        if length as usize > CONTROL_MAX { return Err(Error::Invalid); }
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let input = request_type & 0x80 != 0;
        if !input { bus.hc.small(length as usize).copy_from_slice(&buffer[..length as usize]); }
        bus.hc.brief = info.class == HID;
        let got = bus.control(device, request_type, request, value, index, length);
        bus.hc.brief = false;
        let got = got.map_err(refused)?;
        if input { buffer[..got].copy_from_slice(bus.hc.small(got)); }
        Ok(got as u16)
    }

    #[allow(clippy::too_many_arguments)]
    fn ohci_bulk(&mut self, o: usize, badge: u16, index: usize, iface: usize, address: u8, offset: u32, length: u32) -> Result<u32> {
        let Host { ohci, buffers, .. } = self;
        let bus = ohci[o].as_mut().ok_or(Error::NotFound)?;
        let endpoint = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info.endpoints().iter().copied().find(|e| e.address == address && e.is_bulk()).ok_or(Error::Invalid)?;
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let (offset, length) = (offset as usize, length as usize);
        if length == 0 || length > BULK_MAX || offset.checked_add(length).is_none_or(|end| end > buffer.len()) { return Err(Error::Invalid); }
        let ed = bus.pipe_of(index, address).ok_or(Error::Invalid)?;
        if bus.hc.armed(ed).is_some() { return Err(Error::Invalid); } // `reports` polls it
        if !endpoint.is_in() { bus.hc.data(length).copy_from_slice(&buffer[offset..offset + length]); }
        match bus.bulk(index, ed, endpoint.is_in(), length) {
            Ok(got) => { if endpoint.is_in() { buffer[offset..offset + got].copy_from_slice(bus.hc.data(got)); } Ok(got as u32) }
            Err(STALL) => { let _ = bus.control(index, 0x02, 1, 0, address as u16, 0); Err(Error::Invalid) } // CLEAR_FEATURE ENDPOINT_HALT
            Err(code) => Err(refused(code)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ohci_reports(&mut self, o: usize, badge: u16, index: usize, iface: usize, address: u8, longest: Option<u16>) -> Result<u16> {
        let Host { ohci, buffers, .. } = self;
        let bus = ohci[o].as_mut().ok_or(Error::NotFound)?;
        // An interrupt IN endpoint, or a full-speed bulk IN one polled a packet at a time (usb.wit 1.3).
        let endpoint = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info.endpoints().iter().copied()
            .find(|e| e.address == address && e.is_in() && (e.is_interrupt() || e.is_bulk() && e.packet <= 64)).ok_or(Error::Invalid)?;
        let ed = bus.pipe_of(index, address).ok_or(Error::Invalid)?;
        let wanted = longest.filter(|&l| l > endpoint.packet);
        let armed = match bus.hc.armed(ed) {
            Some(armed) if wanted.is_some_and(|l| l as u32 != bus.hc.armed_length(armed)) => return Err(Error::Invalid),
            Some(armed) => armed,
            None => {
                if !bus.hc.arm(ed, endpoint.packet, wanted) { return Err(Error::NoMemory); }
                mind::println!("[USB] OHCI {} DEVICE {} ENDPOINT {:02X}: POLLED (PACKET {}, INTERVAL {}, REPORTS UP TO {} BYTES)", o, bus.address_of(index), address, endpoint.packet, endpoint.interval,
                    wanted.unwrap_or(endpoint.packet));
                let armed = bus.hc.armed(ed).ok_or(Error::NoMemory)?;
                if endpoint.is_bulk() || badge == mind::usb::BADGE_BLUETOOTH { bus.hc.keep_all(armed); }
                armed
            }
        };
        let wide = longest.is_some();
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let mut at = 0;
        let count = bus.hc.take_reports(armed, |report| { at += put(&mut buffer[at..], report, wide); }).map_err(|_| Error::NotFound)?;
        Ok(count as u16)
    }

    // Alternate setting `alternate` of a claimed interface on OHCI: one without isochronous endpoints only.
    fn ohci_select(&mut self, o: usize, badge: u16, index: usize, iface: usize, alternate: u8) -> Result<()> {
        let Host { ohci, buffers, .. } = self;
        let bus = ohci[o].as_mut().ok_or(Error::NotFound)?;
        let mut info = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info;
        let (config, total) = bus.config(index).ok_or(Error::Other(ERR_TIMEOUT))?;
        let (endpoints, count) = setting(&config[..total], info.number, alternate).ok_or(Error::Invalid)?;
        if endpoints[..count as usize].iter().any(EndpointInfo::is_isochronous) {
            mind::println!("[USB] OHCI {} DEVICE {} INTERFACE {} SETTING {}: NO STREAM: OHCI KEEPS NO ISOCHRONOUS STREAM", o, bus.address_of(index), info.number, alternate);
            return Err(Error::Invalid);
        }
        bus.control(index, 0x01, 11, alternate as u16, info.number as u16, 0).map_err(refused)?;
        (info.endpoints, info.count) = (endpoints, count);
        info.encode(buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice());
        Ok(())
    }

    // The same requests for a device on the DWC2 bus (100005-DRV-0151), as on OHCI; no isochronous setting.
    #[allow(clippy::too_many_arguments)]
    fn dwc2_control(&mut self, badge: u16, device: usize, iface: usize, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<u16> {
        let Host { dwc2, buffers, .. } = self;
        let bus = dwc2.as_mut().ok_or(Error::NotFound)?;
        let info = bus.devices[device].ok_or(Error::NotFound)?.interfaces[iface].info;
        if !Self::allowed(&info, request_type, request, index) { return Err(Error::Rights); }
        if length as usize > CONTROL_MAX { return Err(Error::Invalid); }
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let input = request_type & 0x80 != 0;
        if !input { bus.hc.small(length as usize).copy_from_slice(&buffer[..length as usize]); }
        bus.hc.brief = info.class == HID;
        let got = bus.control(device, request_type, request, value, index, length);
        bus.hc.brief = false;
        let got = got.map_err(refused)?;
        if input { buffer[..got].copy_from_slice(bus.hc.small(got)); }
        Ok(got as u16)
    }

    fn dwc2_bulk(&mut self, badge: u16, index: usize, iface: usize, address: u8, offset: u32, length: u32) -> Result<u32> {
        let Host { dwc2, buffers, .. } = self;
        let bus = dwc2.as_mut().ok_or(Error::NotFound)?;
        let endpoint = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info.endpoints().iter().copied().find(|e| e.address == address && e.is_bulk()).ok_or(Error::Invalid)?;
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let (offset, length) = (offset as usize, length as usize);
        if length == 0 || length > BULK_MAX || offset.checked_add(length).is_none_or(|end| end > buffer.len()) { return Err(Error::Invalid); }
        let p = bus.pipe_of(index, address).ok_or(Error::Invalid)?;
        if bus.hc.armed(p).is_some() { return Err(Error::Invalid); } // `reports` polls it
        if !endpoint.is_in() { bus.hc.data(length).copy_from_slice(&buffer[offset..offset + length]); }
        match bus.hc.bulk(p, endpoint.is_in(), length) {
            Ok(got) => { if endpoint.is_in() { buffer[offset..offset + got].copy_from_slice(bus.hc.data(got)); } Ok(got as u32) }
            Err(dwc2::STALL) => { let _ = bus.control(index, 0x02, 1, 0, address as u16, 0); Err(Error::Invalid) } // CLEAR_FEATURE ENDPOINT_HALT
            Err(code) => Err(refused(code)),
        }
    }

    fn dwc2_reports(&mut self, badge: u16, index: usize, iface: usize, address: u8, longest: Option<u16>) -> Result<u16> {
        let Host { dwc2, buffers, .. } = self;
        let bus = dwc2.as_mut().ok_or(Error::NotFound)?;
        // An interrupt IN endpoint, or a full-speed bulk IN one polled a packet at a time (usb.wit 1.3).
        let endpoint = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info.endpoints().iter().copied()
            .find(|e| e.address == address && e.is_in() && (e.is_interrupt() || e.is_bulk() && e.packet <= 64)).ok_or(Error::Invalid)?;
        let p = bus.pipe_of(index, address).ok_or(Error::Invalid)?;
        let wanted = longest.filter(|&l| l > endpoint.packet);
        let armed = match bus.hc.armed(p) {
            Some(armed) if wanted.is_some_and(|l| l as u32 != bus.hc.armed_length(armed)) => return Err(Error::Invalid),
            Some(armed) => armed,
            None => {
                if !bus.hc.arm(p, endpoint.packet, endpoint.interval, wanted) { return Err(Error::NoMemory); }
                mind::println!("[USB] DWC2 DEVICE {} ENDPOINT {:02X}: POLLED (PACKET {}, INTERVAL {}, REPORTS UP TO {} BYTES)", bus.address_of(index), address, endpoint.packet, endpoint.interval,
                    wanted.unwrap_or(endpoint.packet));
                let armed = bus.hc.armed(p).ok_or(Error::NoMemory)?;
                if badge == mind::usb::BADGE_BLUETOOTH { bus.hc.keep_all(armed); }
                armed
            }
        };
        // A newly armed endpoint is polled at once, so that its first answer holds what the device has.
        bus.hc.pump();
        let wide = longest.is_some();
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let mut at = 0;
        let count = bus.hc.take_reports(armed, |report| { at += put(&mut buffer[at..], report, wide); }).map_err(|_| Error::NotFound)?;
        Ok(count as u16)
    }

    // Alternate setting `alternate` of a claimed interface on the DWC2 bus: one without isochronous endpoints only.
    fn dwc2_select(&mut self, badge: u16, index: usize, iface: usize, alternate: u8) -> Result<()> {
        let Host { dwc2, buffers, .. } = self;
        let bus = dwc2.as_mut().ok_or(Error::NotFound)?;
        let mut info = bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info;
        let (config, total) = bus.config(index).ok_or(Error::Other(ERR_TIMEOUT))?;
        let (endpoints, count) = setting(&config[..total], info.number, alternate).ok_or(Error::Invalid)?;
        if endpoints[..count as usize].iter().any(EndpointInfo::is_isochronous) {
            mind::println!("[USB] DWC2 DEVICE {} INTERFACE {} SETTING {}: NO STREAM: THE DWC2 DRIVER KEEPS NO ISOCHRONOUS STREAM", bus.address_of(index), info.number, alternate);
            return Err(Error::Invalid);
        }
        bus.control(index, 0x01, 11, alternate as u16, info.number as u16, 0).map_err(refused)?;
        (info.endpoints, info.count) = (endpoints, count);
        info.encode(buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice());
        Ok(())
    }

    // The packets of the stream of isochronous IN endpoint `address` (usb.wit 1.2, 158).
    #[allow(clippy::too_many_arguments)]
    fn isochronous(&mut self, badge: u16, handle: u32, address: u8, offset: u32, length: u32) -> Result<u32> {
        let (index, iface) = self.interface(handle, badge)?;
        if ohci_device(handle).is_some() || dwc2_device(handle).is_some() { return Err(Error::Invalid); } // OHCI and DWC2 keep no stream
        let Some((b, _)) = ehci_device(handle) else { return self.xhci_stream(badge, handle, index, address, offset, length, true) };
        let Host { ehci, buffers, .. } = self;
        let bus = ehci[b].as_mut().ok_or(Error::NotFound)?;
        // A bulk endpoint kept polled: its transfers. One that an error stopped runs again.
        if let Some(qh) = bus.pipe_of(index, address).filter(|_| bus.devices[index].is_some_and(|d| d.interfaces[iface].info.endpoints().iter().any(|e| e.address == address && e.is_bulk()))) {
            let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
            let (offset, length) = (offset as usize, length as usize);
            if offset.checked_add(length).is_none_or(|end| end > buffer.len()) { return Err(Error::Invalid); }
            let written = bus.hc.take_polled(qh, &mut buffer[offset..offset + length]).ok_or(Error::Invalid)?;
            if let Some(code) = bus.hc.polled_halted(qh) {
                mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: A POLLED TRANSFER ENDED WITH COMPLETION {}", b, bus.address_of(index), address, code);
                let _ = bus.control(index, 0x02, 1, 0, address as u16, 0); // CLEAR_FEATURE ENDPOINT_HALT, then its ring anew
                if bus.hc.polled_halted(qh).is_some() { bus.hc.rewind(qh); }
            }
            return Ok(written as u32);
        }
        let at = bus.stream_of(index, iface).filter(|&at| bus.streams[at].is_some_and(|s| s.endpoint == address)).ok_or(Error::Invalid)?;
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let (offset, length) = (offset as usize, length as usize);
        if offset.checked_add(length).is_none_or(|end| end > buffer.len()) { return Err(Error::Invalid); }
        let written = bus.hc.take_iso(bus.address_of(index), address & 0xF, &mut buffer[offset..offset + length]).ok_or(Error::Invalid)?;
        if let Some(stream) = bus.streams[at].as_mut().filter(|s| written > 0 && !s.told) {
            stream.told = true;
            mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: FIRST PACKETS ({} BYTES WITH THEIR LENGTHS)", b, bus.address_of(index), address, written);
        }
        Ok(written as u32)
    }

    // An xHCI stream of a claimed interface (000-DRV-0073): an IN one's packets into the buffer (`input`), or the OUT
    // packets in the buffer onto its ring. The bytes written or taken.
    #[allow(clippy::too_many_arguments)]
    fn xhci_stream(&mut self, badge: u16, handle: u32, index: usize, address: u8, offset: u32, length: u32, input: bool) -> Result<u32> {
        if (address & 0x80 != 0) != input { return Err(Error::Invalid); }
        let c = xhci_device(handle).0;
        let slot = self.root(c)?.devices[index].ok_or(Error::NotFound)?.slot;
        let Host { roots, buffers, .. } = self;
        let root = roots.get_mut(c).and_then(Option::as_mut).ok_or(Error::NotFound)?;
        let at = root.xhci.stream(slot, dci(address)).ok_or(Error::Invalid)?;
        let buffer = buffers.get_mut(badge as usize).and_then(Option::as_mut).ok_or(Error::NotFound)?.as_mut_slice();
        let (offset, length) = (offset as usize, length as usize);
        if offset.checked_add(length).is_none_or(|end| end > buffer.len()) { return Err(Error::Invalid); }
        root.xhci.pump();
        let moved = if input { root.xhci.take_stream(at, &mut buffer[offset..offset + length]) } else { root.xhci.put_stream(at, &buffer[offset..offset + length]) };
        // A bulk stream that halted on an error (158-DRV-0082): the endpoint reset on both sides, as `bulk` does, and its
        // TDs on the ring again.
        if root.xhci.bulk_halted(at) {
            root.xhci.recover_bulk(at);
            let _ = root.control(index, 0x02, 1, 0, address as u16, 0); // CLEAR_FEATURE ENDPOINT_HALT
            root.xhci.take_stream(at, &mut []);
        }
        Ok(moved as u32)
    }

    // A bulk IN endpoint kept polled, its transfers then taken by `isochronous`, or no longer (usb.wit 1.6, 158-DRV-0082).
    fn bulk_stream(&mut self, badge: u16, handle: u32, address: u8, on: bool) -> Result<()> {
        let (index, iface) = self.interface(handle, badge)?;
        if let Some((b, _)) = ehci_device(handle) { return self.ehci_bulk_stream(b, index, iface, address, on); }
        if ohci_device(handle).is_some() || dwc2_device(handle).is_some() { return Err(Error::Invalid); }
        let root = self.root(xhci_device(handle).0)?;
        let device = root.devices[index].ok_or(Error::NotFound)?;
        let info = device.interfaces[iface].info;
        if !info.endpoints().iter().any(|e| e.address == address && e.is_bulk() && e.is_in()) { return Err(Error::Invalid); }
        let target = dci(address);
        let at = device.rings[..device.ring_count].iter().position(|r| r.0 == target).ok_or(Error::Invalid)?;
        if !on {
            if let Some(ring) = root.xhci.end_bulk_stream(device.slot, target) { if let Some(d) = root.devices[index].as_mut() { d.rings[at].1 = ring; } }
            return Ok(());
        }
        if root.xhci.stream(device.slot, target).is_some() { return Ok(()); }
        let Some(tds) = root.xhci.new_bulk_stream(device.slot, target, info.number, device.rings[at].1) else {
            mind::println!("[USB] {}SLOT {} ENDPOINT {:02X}: NO ROOM FOR A BULK STREAM", Tag(root.xhci.number), device.slot, address);
            return Err(Error::NoMemory);
        };
        mind::println!("[USB] {}SLOT {} ENDPOINT {:02X}: KEPT POLLED BY {} TRANSFERS OF {} BYTES", Tag(root.xhci.number), device.slot, address, tds, BULK_STREAM_BYTES);
        Ok(())
    }

    // The same on EHCI (usb.wit 1.7, 205-DRV-0169).
    fn ehci_bulk_stream(&mut self, b: usize, index: usize, iface: usize, address: u8, on: bool) -> Result<()> {
        let bus = self.ehci[b].as_mut().ok_or(Error::NotFound)?;
        if !bus.devices[index].ok_or(Error::NotFound)?.interfaces[iface].info.endpoints().iter().any(|e| e.address == address && e.is_bulk() && e.is_in()) { return Err(Error::Invalid); }
        let (qh, device) = (bus.pipe_of(index, address).ok_or(Error::Invalid)?, bus.address_of(index));
        if !on {
            if let Some(s) = bus.hc.stop_polled(qh) {
                mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: BULK STREAM ENDED: {} BYTES IN {} TRANSFERS, {} ERRORS; ITS SPILL HELD {} BYTES AT MOST, FULL {} TIMES, {} LEFT UNREAD; ITS RING STOOD EMPTY {} TIMES",
                    b, device, address, s.bytes, s.transfers, s.errors, s.spilled, s.full, s.left, s.dry);
            }
            return Ok(());
        }
        match bus.hc.start_polled(qh) {
            Ok(tds) => { mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: KEPT POLLED BY {} TRANSFERS OF {} BYTES", b, device, address, tds, BULK_STREAM_BYTES); Ok(()) }
            Err(why) => { mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: NO BULK STREAM: {}", b, device, address, why); Err(Error::NoMemory) }
        }
    }

    // The OUT packets of the selected setting's isochronous endpoint `address` (usb.wit 1.5, 000-DRV-0073).
    fn isochronous_out(&mut self, badge: u16, handle: u32, address: u8, offset: u32, length: u32) -> Result<u32> {
        let (index, _) = self.interface(handle, badge)?;
        if ehci_device(handle).is_some() || ohci_device(handle).is_some() || dwc2_device(handle).is_some() { return Err(Error::Invalid); } // EHCI streams IN only, OHCI and DWC2 none
        self.xhci_stream(badge, handle, index, address, offset, length, false)
    }

    // A client's device set up anew: its port reset, as if it had been unplugged and plugged in (000-DRV-0181). Refused
    // while another client holds one of its interfaces.
    fn reset(&mut self, badge: u16, handle: u32) -> Result<()> {
        let (index, _) = self.interface(handle, badge)?;
        fn free(interfaces: &[Iface], badge: u16) -> bool { interfaces.iter().all(|i| i.owner == 0 || i.owner == badge) }
        if let Some((b, _)) = ehci_device(handle) {
            let bus = self.ehci[b].as_mut().ok_or(Error::NotFound)?;
            if !bus.devices[index].is_some_and(|d| free(&d.interfaces[..d.count], badge)) { return Err(Error::Invalid); }
            bus.reset(index);
        } else if let Some((o, _)) = ohci_device(handle) {
            let bus = self.ohci[o].as_mut().ok_or(Error::NotFound)?;
            if !bus.devices[index].is_some_and(|d| free(&d.interfaces[..d.count], badge)) { return Err(Error::Invalid); }
            bus.reset(index);
        } else if dwc2_device(handle).is_some() {
            let bus = self.dwc2.as_mut().ok_or(Error::NotFound)?;
            if !bus.devices[index].is_some_and(|d| free(&d.interfaces[..d.count], badge)) { return Err(Error::Invalid); }
            bus.reset(index);
        } else {
            let root = self.root(xhci_device(handle).0)?;
            if !root.devices[index].is_some_and(|d| free(&d.interfaces[..d.count], badge)) { return Err(Error::Invalid); }
            root.reset(index);
        }
        self.scanned = 0; // the scan that resets the port comes with this answer's turn of the loop
        Ok(())
    }

    fn serve(&mut self, badge: u16, request: usb::Request, call: wire::Call) {
        let _ = match request {
            usb::Request::Attach { buffer } => {
                // The earlier buffer goes first: its address may be the one the new mapping gets.
                let result = if !known(badge) { Err(Error::Rights) } else {
                    self.forget_bulks(badge);
                    drop(self.buffers[badge as usize].take());
                    self.release_all(badge); // a new buffer is a new client instance: the old one's interfaces are free
                    Mapping::new(buffer).and_then(|m| if m.len() < mind::usb::BUFFER { Err(Error::Invalid) } else { self.buffers[badge as usize] = Some(m); Ok(()) })
                };
                usb::reply_attach(call, result)
            }
            usb::Request::Claim => { let r = self.claim(badge); usb::reply_claim(call, r) }
            usb::Request::Release { handle } => { let r = self.release(handle, badge); usb::reply_release(call, r) }
            usb::Request::Control { handle, request_type, request, value, index, length } => { let r = self.control_request(badge, handle, request_type, request, value, index, length); usb::reply_control(call, r) }
            usb::Request::Bulk { handle, address, offset, length } => { self.bulk_request(badge, handle, address, offset, length, call); Ok(()) }
            usb::Request::Reports { handle, address } => { let r = self.reports(badge, handle, address, None); usb::reply_reports(call, r) }
            usb::Request::ReportsUpTo { handle, address, longest } => { let r = self.reports(badge, handle, address, Some(longest)); usb::reply_reports_up_to(call, r) }
            usb::Request::Select { handle, alternate } => { let r = self.select(badge, handle, alternate); usb::reply_select(call, r) }
            usb::Request::Isochronous { handle, address, offset, length } => { let r = self.isochronous(badge, handle, address, offset, length); usb::reply_isochronous(call, r) }
            usb::Request::IsochronousOut { handle, address, offset, length } => { let r = self.isochronous_out(badge, handle, address, offset, length); usb::reply_isochronous_out(call, r) }
            usb::Request::BulkStream { handle, address, on } => { let r = self.bulk_stream(badge, handle, address, on); usb::reply_bulk_stream(call, r) }
            usb::Request::Reset { handle } => { let r = self.reset(badge, handle); usb::reply_reset(call, r) }
        };
    }
}

// A deferred bulk transfer's answer to its client (000-DRV-0101).
fn answer(p: &mut Pending, result: Result<u32>) { if let Some(call) = p.call.take() { let _ = usb::reply_bulk(call, result); } }

// One report into `out` after its length (one byte, or two, low first, when `wide`); the bytes written.
fn put(out: &mut [u8], report: &[u8], wide: bool) -> usize {
    let head = if wide { 2 } else { 1 };
    let length = report.len().min(if wide { u16::MAX as usize } else { u8::MAX as usize }).min(out.len().saturating_sub(head));
    if out.len() < head { return 0; }
    if wide { out[..2].copy_from_slice(&(length as u16).to_le_bytes()); } else { out[0] = length as u8; }
    out[head..head + length].copy_from_slice(&report[..length]);
    head + length
}

// The OHCI companion of EHCI `nth`, a board's node (100004-DRV-0067): the registers' page and the DMA region mapped once
// more, the controller OHCI_AT into the page, its area `from` in the region. Its first line names what the page held.
#[inline(never)]
fn companion_ohci(nth: usize, bar_slot: usize, dma_slot: usize, from: usize, slot: &mut Option<ohci::Bus>) {
    let (mmio, dma) = match (Mmio::map(bar_slot), Dma::map(dma_slot)) {
        (Ok(mmio), Ok(dma)) => (mmio, dma),
        (mmio, dma) => { mind::println!("[USB] OHCI {}: EHCI {}'S PAGE OR REGION NOT MAPPED AGAIN (REGISTERS {:?}, DMA {:?})", nth, nth, mmio.err(), dma.err()); return }
    };
    // The PHY's PMU registers share the page (0x800 on): read for the record, as the firmware left them.
    let pmu = |offset: usize| if mmio.len() >= offset + 4 { mmio.read32(offset) } else { 0 };
    // HCCONTROL's functional state 2 (bits 6-7): the firmware left it running, writing its HCCA (HCHCCA) every frame.
    let reg = |offset: usize| mmio.read32(OHCI_AT + offset);
    mind::println!("[USB] OHCI {}: AT {:#X} OF EHCI {}'S PAGE, AS THE FIRMWARE LEFT IT: HCREVISION {:08X}, HCCONTROL {:08X}, HCHCCA {:08X}, HCFMINTERVAL {:08X}; THE PHY'S PMU AT 0X800 {:08X}, 0X810 {:08X}",
        nth, OHCI_AT, nth, reg(0), reg(4), reg(0x18), reg(0x34), pmu(0x800), pmu(0x810));
    match ohci::Ohci::init(mmio, OHCI_AT, dma, from) {
        Ok(hc) => *slot = Some(ohci::Bus::new(hc, nth as u8)),
        Err(why) => mind::println!("[USB] OHCI {}: {}", nth, why),
    }
}

// The controllers are set up one at a time in frames of their own, each gone before the next and before the loop: a
// bus is 9 KiB, and built in main's frame their temporaries took the stack the loop's requests need (64 KiB; an xHCI
// stream's set-up ran out, 100004-DRV-0067).
#[inline(never)]
fn start_xhci(nth: usize, bar_slot: usize, dma_slot: usize, slot: &mut Option<Controller>) {
    let tag = Tag(nth as u8);
    if nth > 0 && mind::dev::cap_info(bar_slot).0 != mind::abi::CAP_KIND_MMIO { return; }
    let (Ok(mmio), Ok(dma)) = (Mmio::map(bar_slot), Dma::map(dma_slot)) else { mind::println!("[USB] {}NO CONTROLLER OR DMA REGION", tag); return };
    // A board's DWC3 (205-DRV-0136): init names `snps,dwc3` in the arguments, and its node has no PCI configuration.
    let node = Some(dwc3::node(mind::process::args_str())).filter(|n| nth == 0 && n.dwc3 && mind::dev::device_config(bar_slot, 0).is_err());
    let Some(xhci) = dwc3::before_xhci(node, Core(mmio), |window| Xhci::init(window.0, dma, nth as u8, node.is_some())) else { mind::println!("[USB] {}CONTROLLER DID NOT START", tag); return };
    let config = |offset| mind::dev::device_config(bar_slot, offset).unwrap_or(0);
    if nth == 0 { mind::println!("[USB] XHCI: {} PORTS, {} SLOTS", xhci.ports(), xhci.slots); }
    else { mind::println!("[USB] XHCI {}: {:04X}:{:04X}, {} PORTS, {} SLOTS", nth, config(0) & 0xFFFF, config(0) >> 16, xhci.ports(), xhci.slots); }
    // Intel 7-9 series: the ports the kernel moved from EHCI (XUSB2PR, USB3_PSSEN) and those the firmware lets move
    // (their masks); a port left on EHCI is not seen here (211-PRT-0004).
    if config(0) & 0xFFFF == 0x8086 {
        mind::println!("[USB] {}INTEL ROUTING: USB 2 {:X} OF MASK {:X}, USB 3 {:X} OF MASK {:X}", tag, config(0xD0), config(0xD4), config(0xD8), config(0xDC));
    }
    // Every root port's status at start: bit 0 a device, bits 10-13 its speed, bits 5-8 the link state.
    for port in 1..=xhci.ports() { mind::println!("[USB] {}PORT {} PORTSC {:08X}", tag, port, xhci.port_status(port)); }
    *slot = Some(Controller { xhci, devices: [None; MAX_DEVICES], generation: 0, root_failed: 0, step: "", root_tries: [0; 64], no_isochronous: false, suspects: [None; 4], restarts: 0, since: mind::time::uptime_ms() as u64 });
}

// A DWC3 node's whole range (205-DRV-0136): the xHCI at 0, the core's globals at 0xC100.
struct Core(Mmio);
impl dwc3::Registers for Core {
    fn len(&self) -> usize { self.0.len() }
    fn read32(&self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write32(&self, offset: usize, value: u32) { self.0.write32(offset, value) }
    fn now_us(&self) -> u64 { mind::time::monotonic_ns() / 1_000 }
    // A millisecond or more is slept; less is spun.
    fn pause_us(&self, us: u64) {
        if us >= 1_000 { mind::time::sleep((us / 1_000) as usize); return; }
        let until = mind::time::monotonic_ns() + us * 1_000;
        while mind::time::monotonic_ns() < until { core::hint::spin_loop(); }
    }
    fn say(&self, line: core::fmt::Arguments) { mind::println!("{}", line); }
}

// EHCI `nth` init granted (211-DRV-0004): its own registers and DMA region. For a board's node with a companion, the
// offset of the region's tail it lends the OHCI.
#[inline(never)]
fn start_ehci(nth: usize, bar_slot: usize, dma_slot: usize, slot: &mut Option<ehci::Bus>) -> Option<usize> {
    if mind::dev::cap_info(bar_slot).0 != mind::abi::CAP_KIND_MMIO { return None; }
    // Which controller, and where its registers are: a BAR of 1 KiB may start inside a page (211-KRN-0021); a device
    // tree's node has no PCI configuration (100004-DRV-0067).
    let platform = match mind::dev::device_config(bar_slot, 0) {
        Ok(id) => { mind::println!("[USB] EHCI {}: {:04X}:{:04X}, REGISTERS AT {:08X}", nth, id & 0xFFFF, id >> 16, mind::dev::device_config(bar_slot, 0x10).unwrap_or(0) & !0xF); false }
        Err(_) => { mind::println!("[USB] EHCI {}: A PLATFORM NODE'S REGISTERS, NOT ON PCI", nth); true }
    };
    let (mmio, dma) = match (Mmio::map(bar_slot), Dma::map(dma_slot)) {
        (Ok(mmio), Ok(dma)) => (mmio, dma),
        (mmio, dma) => { mind::println!("[USB] EHCI {}: NOT MAPPED (REGISTERS {:?}, DMA {:?})", nth, mmio.err(), dma.err()); return None }
    };
    let window = mmio.len();
    // The capability registers and the window, checked before any other read or write (205-DRV-0138).
    let (first, hcs, hcc) = (mmio.read32(0), mmio.read32(4), mmio.read32(8));
    mind::println!("[USB] EHCI {}: CAPLENGTH {:02X}, HCIVERSION {:04X}, HCSPARAMS {:08X}, HCCPARAMS {:08X} ({}-BIT DMA), A WINDOW OF {} BYTES",
        nth, first & 0xFF, first >> 16, hcs, hcc, if hcc & 1 != 0 { 64 } else { 32 }, window);
    let op = match ehci::capabilities(&mmio) { Ok((op, ..)) => op, Err(why) => { mind::println!("[USB] EHCI {}: {}", nth, why); return None } };
    // A board's EHCI as the firmware left it: USBCMD's run and schedule bits, and the lists it reads (100004-DRV-0067).
    if platform {
        mind::println!("[USB] EHCI {}: AS THE FIRMWARE LEFT IT: USBCMD {:08X}, USBSTS {:08X}, PERIODICLISTBASE {:08X}, ASYNCLISTADDR {:08X}, CONFIGFLAG {:08X}",
            nth, mmio.read32(op), mmio.read32(op + 4), mmio.read32(op + 0x14), mmio.read32(op + 0x18), mmio.read32(op + 0x40));
    }
    let mut hc = match ehci::Ehci::init(mmio, dma) { Ok(hc) => hc, Err(why) => { mind::println!("[USB] EHCI {}: {}", nth, why); return None } };
    // A board's EHCI node with a companion: its OHCI is OHCI_AT into the same page, its DMA area the region's tail.
    let companion = if platform && hc.companions > 0 && window >= OHCI_AT + 0x100 { hc.lend_tail(ohci::DMA_BYTES) } else { None };
    *slot = Some(ehci::Bus::new(hc, nth as u8));
    companion
}

// The DWC2 init granted in SLOT_DEV0 and SLOT_MEM (100005-DRV-0151): its registers as the firmware left them, then the
// core in host mode.
#[inline(never)]
fn start_dwc2(bar_slot: usize, dma_slot: usize, slot: &mut Option<dwc2::Bus>) {
    let (mmio, dma) = match (Mmio::map(bar_slot), Dma::map(dma_slot)) {
        (Ok(mmio), Ok(dma)) => (mmio, dma),
        (mmio, dma) => { mind::println!("[USB] DWC2: NOT MAPPED (REGISTERS {:?}, DMA {:?})", mmio.err(), dma.err()); return }
    };
    if mmio.len() >= dwc2::WINDOW_LEAST {
        let r = dwc2::Dwc2::registers(&mmio);
        mind::println!("[USB] DWC2: AS THE FIRMWARE LEFT IT: GSNPSID {:08X}, GHWCFG2 {:08X}, GHWCFG3 {:08X}, GHWCFG4 {:08X}, GUSBCFG {:08X}, GAHBCFG {:08X}, GINTSTS {:08X}, HCFG {:08X}, HPRT0 {:08X}",
            r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8]);
    }
    mind::println!("[USB] DWC2: A WINDOW OF {} BYTES, DMA AT {:#X} ({} BYTES)", mmio.len(), dma.physical(0), dma.len());
    match dwc2::Dwc2::init(mmio, dma) {
        Ok(hc) => *slot = Some(dwc2::Bus::new(hc)),
        Err(why) => mind::println!("[USB] DWC2: {}", why),
    }
}

// An OHCI on its own in mind::usb::OHCI's slots (a PCI OHCI), as bus `nth`.
#[inline(never)]
fn start_ohci(nth: usize, bar_slot: usize, dma_slot: usize, slot: &mut Option<ohci::Bus>) {
    match mind::dev::device_config(bar_slot, 0) {
        Ok(id) => mind::println!("[USB] OHCI {}: {:04X}:{:04X}, REGISTERS AT {:08X}", nth, id & 0xFFFF, id >> 16, mind::dev::device_config(bar_slot, 0x10).unwrap_or(0) & !0xF),
        Err(_) => mind::println!("[USB] OHCI {}: A PLATFORM NODE'S REGISTERS, NOT ON PCI", nth),
    }
    match (Mmio::map(bar_slot), Dma::map(dma_slot)) {
        (Ok(mmio), Ok(dma)) => match ohci::Ohci::init(mmio, 0, dma, 0) {
            Ok(hc) => *slot = Some(ohci::Bus::new(hc, nth as u8)),
            Err(why) => mind::println!("[USB] OHCI {}: {}", nth, why),
        },
        (mmio, dma) => mind::println!("[USB] OHCI {}: NOT MAPPED (REGISTERS {:?}, DMA {:?})", nth, mmio.err(), dma.err()),
    }
}

// An xHCI controller that stopped with an error, or left a command unanswered, set up again (000-DRV-0073, 0075).
#[inline(never)]
fn set_up_again(slot: &mut Option<Controller>) {
    let Some(old) = slot.take() else { return };
    let (number, status, generation) = (old.xhci.number, old.xhci.status(), old.generation);
    let halted = old.xhci.failed();
    let no_isochronous = old.no_isochronous || halted || old.xhci.streaming();
    if halted { mind::println!("[USB] {}THE CONTROLLER STOPPED WITH AN ERROR (USBSTS {:08X}): SET UP AGAIN, ITS DEVICES FOUND ANEW, NO STREAM ON IT FROM NOW", Tag(number), status); }
    else { mind::println!("[USB] {}THE CONTROLLER LEFT A COMMAND UNANSWERED (USBSTS {:08X}): SET UP AGAIN, ITS DEVICES FOUND ANEW{}", Tag(number), status, if no_isochronous { ", NO STREAM ON IT" } else { "" }); }
    let now = mind::time::uptime_ms() as u64;
    let restarts = if now.saturating_sub(old.since) > RESTARTS_APART_MS { 1 } else { old.restarts.saturating_add(1) };
    if restarts > MAX_RESTARTS { mind::println!("[USB] {}THE CONTROLLER WAS SET UP AGAIN {} TIMES IN A ROW: LEFT OFF", Tag(number), old.restarts); return; }
    let suspects = old.suspects;
    match old.xhci.start_again() {
        Some(xhci) => *slot = Some(Controller { xhci, devices: [None; MAX_DEVICES], generation: generation.wrapping_add(1), root_failed: 0, step: "", root_tries: [0; 64], no_isochronous, suspects, restarts, since: now }),
        None => mind::println!("[USB] {}THE CONTROLLER DID NOT START AGAIN", Tag(number)),
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let roots: &'static mut [Option<Controller>; XHCI_MAX] = unsafe { &mut *core::ptr::addr_of_mut!(XHCI_ROOTS) };
    // The first xHCI controller, then the further ones init granted (213-DRV-0048): their own registers and DMA regions.
    // A board's DWC2 named by init takes SLOT_DEV0 and SLOT_MEM in the first xHCI's place (100005-DRV-0151).
    let dwc2_named = dwc2::named(mind::process::args_str());
    for (nth, (bar_slot, dma_slot)) in core::iter::once((SLOT_DEV0, SLOT_MEM)).chain(mind::usb::XHCI.iter().copied()).enumerate() {
        if nth == 0 && dwc2_named { continue; }
        start_xhci(nth, bar_slot, dma_slot, &mut roots[nth]);
    }
    let dwc2_bus: &'static mut Option<dwc2::Bus> = unsafe { &mut *core::ptr::addr_of_mut!(DWC2_BUS) };
    if dwc2_named { start_dwc2(SLOT_DEV0, SLOT_MEM, dwc2_bus); }
    let buses: &'static mut [Option<ehci::Bus>; EHCI_MAX] = unsafe { &mut *core::ptr::addr_of_mut!(EHCI_BUSES) };
    let ohci_buses: &'static mut [Option<ohci::Bus>; OHCI_MAX] = unsafe { &mut *core::ptr::addr_of_mut!(OHCI_BUSES) };
    for (nth, &(bar_slot, dma_slot)) in mind::usb::EHCI.iter().enumerate() {
        if let Some(from) = start_ehci(nth, bar_slot, dma_slot, &mut buses[nth]) { companion_ohci(nth, bar_slot, dma_slot, from, &mut ohci_buses[nth]); }
    }
    // OHCI controllers on their own, on the buses the companions left free.
    for &(bar_slot, dma_slot) in mind::usb::OHCI.iter() {
        if mind::dev::cap_info(bar_slot).0 != mind::abi::CAP_KIND_MMIO { continue; }
        let Some(free) = ohci_buses.iter().position(Option::is_none) else { break };
        start_ohci(free, bar_slot, dma_slot, &mut ohci_buses[free]);
    }
    // EHCI or OHCI alone serves too: the Allwinner SoCs have no xHCI (100004-DRV-0067).
    if roots.iter().all(Option::is_none) && buses.iter().all(Option::is_none) && ohci_buses.iter().all(Option::is_none) && dwc2_bus.is_none() { return; }
    let mut host = Host { roots, buffers: core::array::from_fn(|_| None), scanned: 0, ehci: buses, ohci: ohci_buses, dwc2: dwc2_bus, pending: [const { None }; MAX_PENDING], deferred: 0, said_deferred: false, tally: Tally::default() };
    // Ports that come up a little later are found by the next scans.
    mind::time::sleep(50);
    for root in host.roots.iter_mut().flatten() { root.scan(); }
    for bus in host.ehci.iter_mut().flatten() { bus.scan(); }
    for bus in host.ohci.iter_mut().flatten() { bus.scan(); }
    if let Some(bus) = host.dwc2.as_mut() { bus.scan(); }
    host.scanned = mind::time::uptime_ms() as u64;
    let mut looked = 0;
    loop {
        let streaming = host.ehci.iter().flatten().any(|bus| bus.streaming() || bus.hc.polling()) || host.roots.iter().flatten().any(|r| r.xhci.streaming());
        // A deferred bulk transfer is looked at every millisecond (000-DRV-0101).
        let wait = if host.pending_bulks() { 1 } else if streaming { STREAM_MS } else { SCAN_MS as u32 };
        // A request that took long is not followed by the wait's 2 ms as well: a camera beside a busy service needs its ring full (205-DRV-0167).
        if streaming && mind::time::monotonic_ns() >= looked + LATE_NS {
            for root in host.roots.iter_mut().flatten() { root.xhci.pump(); root.xhci.spill_streams(); }
            for bus in host.ehci.iter_mut().flatten() { bus.hc.pump(); }
        }
        let received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, wait);
        // A bulk stream's finished transfers go into its spill and their TDs back on the ring (158-DRV-0082).
        for root in host.roots.iter_mut().flatten() { root.xhci.pump(); if streaming { root.xhci.spill_streams(); root.xhci.watch_streams(); } }
        looked = mind::time::monotonic_ns();
        // The deferred bulk transfers that ended are answered, and their minute's tally said (000-DRV-0101).
        if host.pending_bulks() { host.bulks(); }
        host.say_tally();
        // A controller that stopped with an error is set up again, its devices found anew by the next scan, and it takes
        // no stream from then on: its other devices (the link's converter on the Ryzen) come back (000-DRV-0073). So is
        // one that left a command unanswered, the device it stopped at left alone (000-DRV-0075): the boot stick and
        // the Bluetooth on the Ryzen's first AMD xHCI were lost with it, when a speakerphone was plugged in there.
        for slot in host.roots.iter_mut() {
            if slot.as_ref().is_some_and(|r| r.xhci.failed() || r.xhci.stuck) { set_up_again(slot); }
        }
        for bus in host.ehci.iter_mut().flatten() { bus.hc.pump(); }
        for bus in host.ohci.iter_mut().flatten() { bus.hc.pump(); }
        if let Some(bus) = host.dwc2.as_mut() { bus.hc.pump(); }
        let now = mind::time::uptime_ms() as u64;
        if now >= host.scanned + SCAN_MS {
            for root in host.roots.iter_mut().flatten() { root.scan(); }
            for bus in host.ehci.iter_mut().flatten() { bus.scan(); }
            for bus in host.ohci.iter_mut().flatten() { bus.scan(); }
            if let Some(bus) = host.dwc2.as_mut() { bus.scan(); }
            // From the scan's end: a try at a silent device takes seconds, and the clients are served before the next one.
            host.scanned = mind::time::uptime_ms() as u64;
        }
        let Ok(request) = received else { continue };
        match usb::decode(&request, RECEIVED_CAP) {
            Ok((call_request, call)) => host.serve(request.badge, call_request, call),
            Err(reason) => if request.is_call { let _ = wire::reject(reason); },
        }
    }
}
