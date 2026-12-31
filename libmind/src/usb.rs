//! USB class drivers' side of `usb_host` (idl/usb.wit, issue 164): the badges that name a client's device class, the
//! description of a claimed interface, and a client that keeps its buffer attached to the current host instance.
use crate::idl::usb;
use crate::ipc::{self, Endpoint};
use crate::mem::Pages;
use crate::sys::{Error, Result};

/// A client's badge names the one device class it may claim.
pub const BADGE_HID: u16 = 1;
pub const BADGE_STORAGE: u16 = 2;
/// A camera's interfaces (158): the video gateway's.
pub const BADGE_VIDEO: u16 = 3;
/// Where `video_gw` holds its client: not in SLOT_DEV1, which is SLOT_VFS too (205-KRN-0477).
pub const SLOT_VIDEO: usize = 8;
/// Audio interfaces (000-DRV-0073): the audio gateway's, a USB speaker, microphone or speakerphone.
pub const BADGE_AUDIO: u16 = 6;
/// The interface class a badge allows (HID 3, mass storage 8, video 0x0E, audio 1).
pub fn class_of(badge: u16) -> Option<u8> { match badge { BADGE_HID => Some(3), BADGE_STORAGE => Some(8), BADGE_VIDEO => Some(0x0E), BADGE_AUDIO => Some(1), _ => None } }
/// USB-serial converters (800-LNK-0002): the vendor-specific interface (class 0xFF) of a chip `SERIAL_DEVICES` names.
pub const BADGE_SERIAL: u16 = 4;
/// The converters `usb_serial` drives, by vendor and product ID: the FTDI FT232R and the WCH CH340.
pub const SERIAL_DEVICES: [(u16, u16); 2] = [(0x0403, 0x6001), (0x1A86, 0x7523)];
pub fn is_serial(vendor: u16, product: u16) -> bool { SERIAL_DEVICES.contains(&(vendor, product)) }
/// Bluetooth controllers (700-DRV-0043): the HCI interface, wireless controller class 0xE0, RF subclass 1, Bluetooth
/// protocol 1. Its client sends HCI commands to the device as a whole, as the HCI's USB transport has them.
pub const BADGE_BLUETOOTH: u16 = 5;
/// Apple's vendor ID: its Broadcom controllers give the HCI interface the vendor's class 0xFF and keep 1 and 1 (700-DRV-0178).
pub const APPLE: u16 = 0x05AC;
/// The HCI interface is the one with the events' interrupt IN endpoint: the synchronous channels' has the same class
/// and isochronous endpoints only.
pub fn is_bluetooth(info: &Interface) -> bool {
    (info.subclass, info.protocol) == (1, 1) && (info.class == 0xE0 || info.class == 0xFF && info.vendor == APPLE)
        && info.endpoints().iter().any(|e| e.is_interrupt() && e.is_in())
}
/// A cellular modem's command interface (100001-DRV-0184): AT commands and their answers, over one pair of bulk endpoints.
pub const BADGE_MODEM: u16 = 7;
/// The modems whose command interface is known: vendor, product, and the interface's number. Quectel's EC25 and EG25-G.
pub const MODEMS: [(u16, u16, u8); 1] = [(0x2C7C, 0x0125, 2)];
/// Other functions of a modem have the class triple of its command port, so the number alone tells them apart; the endpoints come from the descriptor, and a layout without exactly one bulk endpoint each way is refused.
pub fn is_modem(info: &Interface) -> bool {
    let bulk = |input: bool| info.endpoints().iter().filter(|e| e.is_bulk() && e.is_in() == input).count();
    (info.class, info.subclass, info.protocol) == (0xFF, 0, 0) && MODEMS.contains(&(info.vendor, info.product, info.number)) && (bulk(true), bulk(false)) == (1, 1)
}
/// Every badge that names a class driver; a new badge is added here.
pub const ALL_BADGES: [u16; 7] = [BADGE_HID, BADGE_STORAGE, BADGE_VIDEO, BADGE_SERIAL, BADGE_BLUETOOTH, BADGE_AUDIO, BADGE_MODEM];
/// Entries in a table indexed by badge: one past the highest (700-DRV-0044).
pub const BADGES: usize = {
    let (mut n, mut i) = (0, 0);
    while i < ALL_BADGES.len() { if ALL_BADGES[i] as usize >= n { n = ALL_BADGES[i] as usize + 1; } i += 1; }
    n
};
/// Whether `badge` names a class driver at all.
pub fn known(badge: u16) -> bool { ALL_BADGES.contains(&badge) }
/// Whether the client with `badge` may claim interface `info`: its class, for a converter its chip, for a Bluetooth
/// controller its HCI interface, for a modem its command interface.
pub fn claims(badge: u16, info: &Interface) -> bool {
    if badge == BADGE_SERIAL { return info.class == 0xFF && is_serial(info.vendor, info.product); }
    if badge == BADGE_BLUETOOTH { return is_bluetooth(info); }
    if badge == BADGE_MODEM { return is_modem(info); }
    class_of(badge) == Some(info.class)
}
/// Whether some class driver may claim interface `info`: its endpoints get pipes when its device is set up.
pub fn served(info: &Interface) -> bool { ALL_BADGES.iter().any(|&badge| claims(badge, info)) }

/// The client's buffer: control data and descriptions at its start, bulk data anywhere in it.
pub const BUFFER: usize = 68 * 1024;
/// The largest control transfer and bulk transfer.
pub const CONTROL_MAX: usize = 4096;
pub const BULK_MAX: usize = 64 * 1024;
/// The bytes of each transfer usb_host keeps queued on a bulk IN endpoint that `bulk-stream` polls (usb.wit 1.6): a page.
pub const BULK_STREAM_BYTES: usize = 4096;

pub const MAX_ENDPOINTS: usize = 4;

/// `usb_host`'s EHCI controllers (211-DRV-0004): the slots of each one's register window and DMA region, and the
/// region's size; init grants them, after the xHCI controller's own, PCI EHCIs first, then a board's EHCI nodes. Four:
/// the H5 with its expansion board has three nodes, HCI0, HCI2 and HCI3 (100004-MOB-0019). 128 KiB of schedules and
/// buffers, then an isochronous stream's 64 descriptors and 768 KiB of their buffers (158): 904 KiB a controller, from
/// the kernel's arena, its OHCI companion's 96 KiB among them.
pub const EHCI: [(usize, usize); 4] = [(3, 8), (7, 9), (15, 16), (17, 18)];
/// `usb_host`'s further xHCI controllers after the first (213-DRV-0048: the Ryzen 9 5900HX machine's second): the slots
/// of each one's register window (BAR0) and DMA region, of the first's size; init grants them as it does the EHCI ones.
pub const XHCI: [(usize, usize); 1] = [(10, 11)];
// The queues and TDs, the iTDs, then the isochronous data: 2304 KiB hold 64 frames (64 ms) of a 3x1024-byte stream
// beside the companion OHCI's loan (205-DRV-0157: with 768 KiB, 16 frames fell behind 850 times in 10 s on the A733).
pub const EHCI_DMA_BYTES: usize = 128 * 1024 + 8 * 1024 + 2304 * 1024;
/// `usb_host`'s OHCI controllers on their own (100004-DRV-0067: a PCI OHCI, class 0C:03:10): the slots of each one's
/// register window (BAR0) and DMA region, and the region's size. An Allwinner SoC's OHCI comes in its EHCI's page and
/// region instead; init fills these slots for a PCI OHCI (100004-KRN-0308).
pub const OHCI: [(usize, usize); 1] = [(13, 14)];
pub const OHCI_DMA_BYTES: usize = 96 * 1024;
/// The DMA region init grants `usb_host` for a board's DWC2 (100005-DRV-0151: the POCO C40's), in SLOT_MEM, below 4 GiB:
/// the setup packet, control data, report buffers and a bulk transfer's data.
pub const DWC2_DMA_BYTES: usize = 128 * 1024;

/// One endpoint of an interface: address (bit 7: IN), attributes (bits 0-1: 1 isochronous, 2 bulk, 3 interrupt), packet
/// size, interval. An isochronous endpoint's packet is wMaxPacketSize as is: bits 11-12 count its extra transactions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EndpointInfo { pub address: u8, pub attributes: u8, pub packet: u16, pub interval: u8 }

impl EndpointInfo {
    pub fn is_in(&self) -> bool { self.address & 0x80 != 0 }
    pub fn is_isochronous(&self) -> bool { self.attributes & 3 == 1 }
    pub fn is_bulk(&self) -> bool { self.attributes & 3 == 2 }
    pub fn is_interrupt(&self) -> bool { self.attributes & 3 == 3 }
}

/// A claimed interface as `claim` describes it at the buffer's start. `left`: its last owner ended while it held it, so
/// the device may be in the middle of that owner's exchange (usb.wit 1.8, 000-DRV-0181).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Interface {
    pub class: u8, pub subclass: u8, pub protocol: u8, pub number: u8, pub speed: u8,
    pub vendor: u16, pub product: u16, pub count: u8, pub left: bool, pub endpoints: [EndpointInfo; MAX_ENDPOINTS],
}

pub const INTERFACE_BYTES: usize = LEFT_AT + 1;
const LEFT_AT: usize = 10 + 5 * MAX_ENDPOINTS; // after the rest, where a client of 1.7 does not look

impl Interface {
    pub fn encode(&self, out: &mut [u8]) {
        out[..10].copy_from_slice(&[self.class, self.subclass, self.protocol, self.number, self.speed, self.vendor as u8, (self.vendor >> 8) as u8, self.product as u8, (self.product >> 8) as u8, self.count]);
        out[LEFT_AT] = self.left as u8;
        for (i, e) in self.endpoints.iter().enumerate() {
            out[10 + 5 * i..15 + 5 * i].copy_from_slice(&[e.address, e.attributes, e.packet as u8, (e.packet >> 8) as u8, e.interval]);
        }
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let b = bytes.get(..INTERFACE_BYTES)?;
        let mut endpoints = [EndpointInfo::default(); MAX_ENDPOINTS];
        for (i, e) in endpoints.iter_mut().enumerate() {
            let at = 10 + 5 * i;
            *e = EndpointInfo { address: b[at], attributes: b[at + 1], packet: u16::from_le_bytes([b[at + 2], b[at + 3]]), interval: b[at + 4] };
        }
        Some(Self { class: b[0], subclass: b[1], protocol: b[2], number: b[3], speed: b[4], vendor: u16::from_le_bytes([b[5], b[6]]),
            product: u16::from_le_bytes([b[7], b[8]]), count: b[9].min(MAX_ENDPOINTS as u8), left: b[LEFT_AT] != 0, endpoints })
    }
    pub fn endpoints(&self) -> &[EndpointInfo] { &self.endpoints[..self.count as usize] }
}

/// A class driver's connection to `usb_host`. The buffer is a lease (revoked on re-attach and on drop); after the host
/// restarts every handle is gone, so the client claims its interfaces again.
/// `attaches`: how often it attached, once a host instance: a client that holds handles sees an instance end by it
/// (158-DRV-0082).
pub struct Host { endpoint: Endpoint, buffer: Pages, lease: usize, attached: bool, attaches: u32 }

impl Host {
    pub fn new(endpoint: Endpoint) -> Result<Self> { Self::with_buffer(endpoint, BUFFER) }
    /// A client with a larger buffer (a camera's packets, 158).
    pub fn with_buffer(endpoint: Endpoint, bytes: usize) -> Result<Self> {
        let buffer = Pages::new(bytes.max(BUFFER)).ok_or(Error::NoMemory)?;
        let lease = buffer.share()?;
        Ok(Self { endpoint, buffer, lease, attached: false, attaches: 0 })
    }
    pub fn buffer(&self) -> &[u8] { self.buffer.as_slice() }
    /// How often it attached to a host instance: handles claimed under an earlier count are gone.
    pub fn attaches(&self) -> u32 { self.attaches }
    pub fn buffer_mut(&mut self) -> &mut [u8] { self.buffer.as_mut_slice() }

    // A lost host instance (ERR_PEER) or one without our buffer (not-found) needs the buffer again.
    fn check<T>(&mut self, result: Result<T>) -> Result<T> {
        if matches!(result, Err(Error::Peer)) { self.attached = false; }
        result
    }

    /// The next interface of this client's class, attaching the buffer first if the host is new.
    pub fn claim(&mut self) -> Result<(u32, Interface)> {
        if !self.attached {
            let _ = ipc::revoke(self.lease);
            usb::attach(self.endpoint, self.lease)?;
            (self.attached, self.attaches) = (true, self.attaches.wrapping_add(1));
        }
        let result = usb::claim(self.endpoint);
        // Invalid: a new host instance without our buffer; attach again next time.
        if matches!(result, Err(Error::Invalid)) { self.attached = false; }
        let handle = self.check(result)?;
        Ok((handle, Interface::decode(self.buffer()).ok_or(Error::Invalid)?))
    }
    pub fn release(&mut self, handle: u32) -> Result<()> { let r = usb::release(self.endpoint, handle); self.check(r) }
    /// The interface's device set up anew through a reset of its port: the handle ends, claim it again (1.8).
    pub fn reset(&mut self, handle: u32) -> Result<()> { let r = usb::reset(self.endpoint, handle); self.check(r) }
    /// A control transfer; the data stage is at the buffer's start.
    pub fn control(&mut self, handle: u32, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<usize> {
        let r = usb::control(self.endpoint, handle, request_type, request, value, index, length);
        self.check(r).map(|n| n as usize)
    }
    /// A bulk transfer of `length` bytes at `offset` in the buffer.
    pub fn bulk(&mut self, handle: u32, address: u8, offset: usize, length: usize) -> Result<usize> {
        let r = usb::bulk(self.endpoint, handle, address, offset as u32, length as u32);
        self.check(r).map(|n| n as usize)
    }
    /// The interrupt reports received since the last call: each is a length byte and the report at the buffer's start.
    pub fn reports(&mut self, handle: u32, address: u8, mut each: impl FnMut(&[u8])) -> Result<usize> {
        let r = usb::reports(self.endpoint, handle, address);
        let count = self.check(r)? as usize;
        let buffer = self.buffer.as_slice();
        let mut at = 0;
        for _ in 0..count {
            let Some(&length) = buffer.get(at) else { break };
            let Some(report) = buffer.get(at + 1..at + 1 + length as usize) else { break };
            each(report);
            at += 1 + length as usize;
        }
        Ok(count)
    }
    /// The same for reports of up to `longest` bytes, several packets each (usb.wit 1.1, 211-DRV-0018).
    pub fn reports_up_to(&mut self, handle: u32, address: u8, longest: u16, mut each: impl FnMut(&[u8])) -> Result<usize> {
        let r = usb::reports_up_to(self.endpoint, handle, address, longest);
        let count = self.check(r)? as usize;
        let buffer = self.buffer.as_slice();
        let mut at = 0;
        for _ in 0..count {
            let Some(length) = buffer.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) else { break };
            let Some(report) = buffer.get(at + 2..at + 2 + length) else { break };
            each(report);
            at += 2 + length;
        }
        Ok(count)
    }
}

impl Host {
    /// Selects alternate setting `alternate` of a claimed interface; its endpoints (usb.wit 1.2, 158).
    pub fn select(&mut self, handle: u32, alternate: u8) -> Result<Interface> {
        let r = usb::select(self.endpoint, handle, alternate);
        self.check(r)?;
        Interface::decode(self.buffer()).ok_or(Error::Invalid)
    }
    /// The isochronous packets received since the last call, each with whether the controller saw an error in it.
    pub fn isochronous(&mut self, handle: u32, address: u8, mut each: impl FnMut(&[u8], bool)) -> Result<usize> {
        let length = self.buffer.as_slice().len();
        let r = usb::isochronous(self.endpoint, handle, address, 0, length as u32);
        let written = (self.check(r)? as usize).min(length);
        let buffer = &self.buffer.as_slice()[..written];
        let mut at = 0;
        while at + 2 <= written {
            let head = u16::from_le_bytes([buffer[at], buffer[at + 1]]);
            let Some(packet) = buffer.get(at + 2..at + 2 + (head & 0x7FFF) as usize) else { break };
            each(packet, head & 0x8000 != 0);
            at += 2 + packet.len();
        }
        Ok(written)
    }
    /// Keeps bulk IN endpoint `address` polled (`on`), its transfers then taken by `isochronous`, or stops it (usb.wit 1.6,
    /// 158-DRV-0082).
    pub fn bulk_stream(&mut self, handle: u32, address: u8, on: bool) -> Result<()> {
        let r = usb::bulk_stream(self.endpoint, handle, address, on);
        self.check(r)
    }
    /// Packets for an isochronous OUT endpoint, at `offset` in the buffer as two length bytes each and the packet
    /// (usb.wit 1.5, 000-DRV-0073); the bytes usb_host took.
    pub fn isochronous_out(&mut self, handle: u32, address: u8, offset: usize, length: usize) -> Result<usize> {
        let r = usb::isochronous_out(self.endpoint, handle, address, offset as u32, length as u32);
        self.check(r).map(|n| n as usize)
    }
}

impl Drop for Host { fn drop(&mut self) { let _ = ipc::revoke(self.lease); let _ = ipc::drop_cap(self.lease); } }
