// EHCI host controllers (211-DRV-0004): on an Intel Mac the internal keyboard and trackpad sit behind the
// rate-matching hub of an EHCI controller, whose ports the chipset cannot hand to xHCI. Polled like xhci.rs: control
// and bulk transfers through queue heads on the asynchronous schedule, interrupt IN endpoints through rings of
// transfer descriptors on the periodic schedule, split transactions for full- and low-speed devices behind a
// high-speed hub, isochronous IN streams of high-speed devices through rings of iTDs (a camera, 158, and a microphone
// beside it, 205-DRV-0170), and bulk IN endpoints kept polled through rings of descriptors of a page each (bulk
// cameras, 205-DRV-0169). The bus
// (devices, hubs, interfaces) follows the xHCI one in main.rs. A full- or low-speed device on a root port is handed to
// the companion controller by the port's owner bit, where the controller has one (100004-DRV-0067: the Allwinner
// SoCs' OHCI, ohci.rs, which takes the tail of this controller's DMA region). tests/usb_ehci_host.rs runs this file
// against a model of the controller.
use alloc::vec::Vec;
use crate::classes::{barrier, PortTries, GONE};
use crate::iso_ring::{Descriptors, Ring};
use crate::revive;
use crate::spill::Spill;
use crate::words;
use crate::xhci::{control_attempts, wait, wait_for};
use crate::{speed_name, Iface, CLASS_HUB, MAX_INTERFACES};
use mind::dev::{Dma, Mmio};
use mind::usb::{EndpointInfo, Interface, BULK_STREAM_BYTES, CONTROL_MAX, MAX_ENDPOINTS};

// Passive inventory only: never allocate pipes or grant access for vendor interfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct QuectelPort {
    pub number: u8, pub class: u8, pub subclass: u8, pub protocol: u8,
    pub bulk_in: u8, pub bulk_out: u8,
}

pub(crate) fn quectel_ports(vendor: u16, product: u16, config: &[u8], mut report: impl FnMut(QuectelPort)) {
    if (vendor, product) != (0x2c7c, 0x0125) || config.len() < 9 || config[..2] != [9, 2]
        || usize::from(u16::from_le_bytes([config[2], config[3]])) != config.len() { return; }
    let mut ports = [QuectelPort::default(); 8];
    let expected = config[4] as usize;
    if expected == 0 || expected > ports.len() { return; }
    let (mut count, mut remaining, mut active) = (0usize, 0u8, false);
    let mut rest = &config[9..];
    while !rest.is_empty() {
        let n = rest[0] as usize;
        if n < 2 || n > rest.len() { return; }
        let (d, tail) = rest.split_at(n);
        rest = tail;
        match d[1] {
            4 => {
                if n < 9 || remaining != 0 { return; }
                remaining = d[4];
                active = d[3] == 0;
                if !active { continue; }
                if count >= expected || ports[..count].iter().any(|p| p.number == d[2]) { return; }
                ports[count] = QuectelPort { number: d[2], class: d[5], subclass: d[6], protocol: d[7], ..Default::default() };
                count += 1;
            }
            5 => {
                if n < 7 || remaining == 0 || d[2] & 0x70 != 0 || d[2] & 15 == 0 { return; }
                remaining -= 1;
                if !active || d[3] & 3 != 2 { continue; }
                let p = &mut ports[count - 1];
                let ep = if d[2] & 0x80 != 0 { &mut p.bulk_in } else { &mut p.bulk_out };
                if *ep != 0 { return; }
                *ep = d[2];
            }
            _ => {}
        }
    }
    if count == expected && remaining == 0 {
        for &p in &ports[..count] { report(p); }
    }
}

// One controller's DMA region: the periodic frame list, queue heads, transfer descriptors and buffers.
const FRAMES: usize = 0x0000; // 1024 frame list entries
const QHS: usize = 0x1000; const QH: usize = 128; const MAX_QHS: usize = 64;
const TDS: usize = 0x3000; const TD: usize = 64; const MAX_TDS: usize = 256;
pub const SMALL: usize = 0x7000; // control data, up to CONTROL_MAX
const SETUP: usize = 0x8000; // the setup packet
const REPORTS: usize = 0x9000; const REPORT: usize = 64; // interrupt report buffers, RING per armed endpoint
// Reports of several packets (a MacBook trackpad's finger data, 211-DRV-0018): up to LONG bytes, for LONG_SLOTS endpoints.
const LONG: usize = 512; const LONG_SLOTS: usize = 2; const LONG_AREA: usize = REPORTS + MAX_INTERRUPTS * RING * REPORT;
pub const DATA: usize = 0x10000; // bulk data, a chunk at a time
const DMA_BYTES: usize = mind::usb::EHCI_DMA_BYTES;
const CHUNK: usize = 16 * 1024; // bulk bytes per descriptor (five pages hold it at any alignment)
// The isochronous stream (158): up to MAX_FRAMES iTDs, then their buffers, each page aligned; a queue of what they got.
const ITDS: usize = 0x20000; const ITD: usize = 128; const MAX_FRAMES: usize = 64;
// Two streams at once (205-DRV-0170): a wide one (a camera's), its data to the region's end, and a narrow one (a
// microphone's: 512 bytes a frame at most), its data in a part of its own.
const STREAMS: usize = 2; const WIDE: usize = 0; const NARROW: usize = 1; const NARROW_BYTES: usize = 512;
const NARROW_DATA: usize = ITDS + STREAMS * MAX_FRAMES * ITD;
const ISO_DATA: usize = NARROW_DATA + MAX_FRAMES * NARROW_BYTES;
const ISO_QUEUE: usize = 1 << 20; const NARROW_QUEUE: usize = 128 * 1024;
// Bulk IN endpoints kept polled (205-DRV-0169): POLLED transfers of a page each, POLLED_LEAST at least, their buffers taken
// from the region's end, below the companion's. 64 pages last 7 ms at the most a high-speed bus moves. What the client
// has not taken yet waits in a spill.
const MAX_POLLED: usize = 2; const POLLED: usize = 64; const POLLED_LEAST: usize = 16; const POLLED_AREA: usize = POLLED * BULK_STREAM_BYTES;
const POLLED_SPILL: usize = 1 << 20;
// iTD transaction words: active, the errors (data buffer, babble, transaction), the length from bit 16.
const ITD_ACTIVE: u32 = 1 << 31; const ITD_ERRORS: u32 = 7 << 28;

// Transfer descriptor token: status, PID, error count, interrupt on complete, length, data toggle.
const ACTIVE: u32 = 0x80; const HALTED: u32 = 0x40; const BUFFER_ERROR: u32 = 0x20; const BABBLE: u32 = 0x10; const XACT: u32 = 0x08; const MISSED: u32 = 0x04;
const PID_OUT: u32 = 0; const PID_IN: u32 = 1 << 8; const PID_SETUP: u32 = 2 << 8; const PIDS: u32 = 3 << 8; const CERR: u32 = 3 << 10; const IOC: u32 = 1 << 15; const TOGGLE: u32 = 1 << 31;
const T: u32 = 1; const TYPE_QH: u32 = 2;
const STALL: u32 = 6; // as xHCI names a stall
// A halted descriptor's status as xHCI names it. An error halts it when its tries are used up (CERR 0); a halt with tries
// left is a stall, whatever an earlier try that was repeated left in the status (EHCI 1.0, table 3-16). Only a missed
// complete-split of an IN halts it with tries left as well (table 4-13).
pub(crate) fn code_of(halted: u32) -> u32 {
    if halted & BABBLE != 0 { 3 } else if halted & (MISSED | PIDS) == MISSED | PID_IN { 4 } else if halted & CERR != 0 { STALL } else if halted & (XACT | MISSED) != 0 { 4 } else if halted & BUFFER_ERROR != 0 { 2 } else { STALL }
}
const POLLED_TOKEN: u32 = ACTIVE | PID_IN | CERR | (BULK_STREAM_BYTES as u32) << 16;

const RING: usize = 8; const QUEUE: usize = 8; const MAX_INTERRUPTS: usize = 16;
pub const MAX_DEVICES: usize = 16; const MAX_PIPES: usize = 6; const MAX_DEPTH: u8 = 5;
const SCAN_TRIES: u8 = 3;
const SWEEP_MS: u64 = 5_000; // every hub port is looked at this often; between, only those its status endpoint names

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind { Control, Bulk, Interrupt }

// The queue holds QUEUE reports of `stride` bytes, on the heap: long ones in the controller's state overflowed the
// program's 64 KiB stack, where it is built (211-DRV-0018). `lossless`: a full queue leaves done descriptors with us, so
// the device is NAKed.
struct Interrupt { qh: usize, tds: [usize; RING], next: usize, length: u32, buffer: usize, stride: usize, queue: Vec<u8>, lengths: [u16; QUEUE], head: usize, count: usize, failed: bool, code: u32, revivals: u32, reported: bool, lossless: bool }

// The isochronous stream: its device and endpoint, the order of its ring (iso_ring.rs) and what the iTDs hold.
struct Iso { address: u8, endpoint: u8, ring: Ring, packets: Packets }

// Every microframe `step` apart an iTD moves up to `slot` bytes into its buffer of `area` bytes. The packets go to
// `queue`, a ring of two length bytes (bit 15: an error) and the data each. `itds`, `data`: its iTDs and buffers in the region.
struct Packets { itds: usize, data: usize, step: usize, slot: usize, area: usize, queue: Vec<u8>, head: usize, len: usize, stats: IsoStats, gap: bool }

// The ring's view of the iTDs in the DMA region.
struct Itds<'a> { dma: &'a mut Dma, packets: &'a mut Packets }

impl Descriptors for Itds<'_> {
    fn active(&self, k: usize) -> bool { (0..8).any(|t| self.dma.read32(self.packets.itds + k * ITD + 4 + t * 4) & ITD_ACTIVE != 0) }
    fn lost(&mut self) { self.packets.gap = true; } // what the device had for those frames is gone
    fn collect(&mut self, k: usize) {
        barrier();
        let p = &mut *self.packets;
        for n in 0..8 / p.step {
            let word = self.dma.read32(p.itds + k * ITD + 4 + n * p.step * 4);
            let (length, error) = (((word >> 16) & 0xFFF) as usize, word & ITD_ERRORS != 0);
            if length == 0 { if error { (p.stats.errors, p.gap) = (p.stats.errors + 1, true); } continue; }
            p.push(self.dma.bytes(p.data + k * p.area + n * p.slot, length.min(p.slot)), error);
        }
    }
    fn arm(&mut self, k: usize) {
        let (itds, step, slot) = (self.packets.itds, self.packets.step, self.packets.slot);
        let first = (self.packets.data + k * self.packets.area) % 4096; // the region begins on a page
        for t in 0..8 {
            let word = if t % step != 0 { 0 } else {
                let offset = first + t / step * slot;
                ITD_ACTIVE | (slot as u32) << 16 | ((offset / 4096) as u32) << 12 | (offset % 4096) as u32
            };
            self.dma.write32(itds + k * ITD + 4 + t * 4, word);
        }
    }
}

// A polled bulk IN endpoint: its queue head, its ring's descriptors and the page each fills, the one that ends next, and
// what ended. `halted`: an error stopped the queue head (as xHCI names it); its owner clears the device's halt.
struct Polled { qh: usize, tds: Vec<usize>, area: usize, next: usize, spill: Spill, halted: Option<u32>, stats: PolledStats }

/// What a polled bulk endpoint moved: transfers and their bytes, the errors that stopped it, the times every transfer of
/// its ring had ended when it was looked at (the device waited), and the most bytes its spill held.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct PolledStats { pub transfers: u64, pub bytes: u64, pub errors: u32, pub dry: u32, pub spilled: usize, pub full: u64, pub left: usize }

/// What a stream moved: packets and their bytes, those with errors, those the full queue dropped, frames armed too late.
#[derive(Clone, Copy, Default)]
pub struct IsoStats { pub packets: u64, pub bytes: u64, pub errors: u64, pub dropped: u64, pub late: u64 }

// A ring's bytes from `at` on, wrapping at its end.
fn ring_write(ring: &mut [u8], at: usize, data: &[u8]) {
    let first = data.len().min(ring.len() - at);
    ring[at..at + first].copy_from_slice(&data[..first]);
    ring[..data.len() - first].copy_from_slice(&data[first..]);
}
fn ring_read(ring: &[u8], at: usize, out: &mut [u8]) {
    let first = out.len().min(ring.len() - at);
    out[..first].copy_from_slice(&ring[at..at + first]);
    let rest = out.len() - first;
    out[first..].copy_from_slice(&ring[..rest]);
}

impl Packets {
    // A packet into the queue, or counted as dropped when the queue has no room for it. The first one after packets that
    // were lost carries the error's mark too (`gap`, 205-DRV-0170).
    fn push(&mut self, data: &[u8], error: bool) {
        let need = 2 + data.len();
        let room = self.queue.len();
        if self.len + need > room { (self.stats.dropped, self.gap) = (self.stats.dropped + 1, true); return; }
        let after_loss = core::mem::take(&mut self.gap);
        let head = (data.len() as u16 | if error || after_loss { 0x8000 } else { 0 }).to_le_bytes();
        let at = (self.head + self.len) % room;
        ring_write(&mut self.queue, at, &head);
        let mut to = at + 2;
        words::pieces(data, |piece| { ring_write(&mut self.queue, to % room, piece); to += piece.len(); });
        self.len += need;
        self.stats.packets += 1; self.stats.bytes += data.len() as u64;
        if error { self.stats.errors += 1; }
    }
}

/// A root port after its reset, or before one: a high-speed device enabled, a full- or low-speed one (a companion
/// controller's), or no device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Root { High, Full, Low, Nothing }

// `companions`, `per_companion`: HCSPARAMS' N_CC and N_PCC (0: no companion, as on Intel chipsets).
pub struct Ehci {
    mmio: Mmio, dma: Dma, op: usize, pub ports: usize, high: u32, pub companions: u8, pub per_companion: u8,
    qhs: u64, tds: [u64; MAX_TDS / 64], head: usize, chain: usize,
    // `root`: the root port of the device whose transfer is waited for (0: not looked at), so that the wait ends with it.
    interrupts: [Option<Interrupt>; MAX_INTERRUPTS], pub last: u32, pub brief: bool, root: usize, iso: [Option<Iso>; STREAMS], iso_end: usize,
    polled: [Option<Polled>; MAX_POLLED],
}

fn qh_at(i: usize) -> usize { QHS + i * QH }
fn td_at(i: usize) -> usize { TDS + i * TD }

/// CAPLENGTH, HCSPARAMS and HCCPARAMS; Err, before any write, for a window reading as no EHCI (clocks off: 205-DRV-0138).
pub fn capabilities(mmio: &Mmio) -> Result<(usize, u32, u32), &'static str> {
    // CAPLENGTH from the whole first register, as some SoCs' buses take no byte read there.
    let (first, hcs, hcc) = (mmio.read32(0), mmio.read32(4), mmio.read32(8));
    let (op, version) = ((first & 0xFF) as usize, first >> 16);
    if op < 0x0C || op % 4 != 0 || version == 0 || version == 0xFFFF || op + 0x44 + 4 * (hcs & 0xF) as usize > mmio.len() {
        return Err("NO EHCI REGISTERS THERE (CAPLENGTH, HCIVERSION OR THE PORTS OUT OF RANGE)");
    }
    Ok((op, hcs, hcc))
}

impl Ehci {
    pub fn init(mmio: Mmio, mut dma: Dma) -> Result<Self, &'static str> {
        if dma.len() < DMA_BYTES { return Err("DMA REGION TOO SMALL"); }
        let (op, hcs, hcc) = capabilities(&mmio)?;
        let (base, end) = (dma.physical(0), dma.physical(DMA_BYTES - 1));
        // Every structure and buffer shares the upper 32 address bits (CTRLDSSEGMENT); a 32-bit controller needs zero.
        if base >> 32 != end >> 32 { return Err("DMA REGION CROSSES A 4 GIB LINE"); }
        if base >> 32 != 0 && hcc & 1 == 0 { return Err("DMA REGION ABOVE 4 GIB FOR A 32-BIT CONTROLLER"); }
        mmio.write32(op, mmio.read32(op) & !1);
        if !wait(|| mmio.read32(op + 4) & 1 << 12 != 0) { return Err("DID NOT HALT"); }
        mmio.write32(op, 2);
        if !wait(|| mmio.read32(op) & 2 == 0) { return Err("DID NOT RESET"); }
        dma.zero(0, LONG_AREA + LONG_SLOTS * RING * LONG);
        let (companions, per_companion) = ((hcs >> 12 & 0xF) as u8, (hcs >> 8 & 0xF) as u8);
        let mut ehci = Self { mmio, dma, op, ports: (hcs & 0xF) as usize, high: (base >> 32) as u32, companions, per_companion, qhs: 0, tds: [0; MAX_TDS / 64], head: 0, chain: 0,
            interrupts: [const { None }; MAX_INTERRUPTS], last: 0, brief: false, root: 0, iso: [const { None }; STREAMS], iso_end: DMA_BYTES, polled: [const { None }; MAX_POLLED] };
        // The asynchronous list's head (H, halted, linked to itself) and the periodic chain's head every frame names.
        ehci.head = ehci.qh_alloc().ok_or("NO QUEUE HEAD")?; ehci.chain = ehci.qh_alloc().ok_or("NO QUEUE HEAD")?;
        let (head, chain) = (qh_at(ehci.head), qh_at(ehci.chain));
        let head_link = ehci.physical(head) | TYPE_QH;
        ehci.write_qh(head, head_link, 1 << 15 | 2 << 12 | 64 << 16, 1 << 30, HALTED);
        ehci.write_qh(chain, T, 2 << 12 | 64 << 16, 1 << 30 | 0x01, 0);
        let chain_link = ehci.physical(chain) | TYPE_QH;
        for frame in 0..1024 { ehci.dma.write32(FRAMES + frame * 4, chain_link); }
        if hcc & 1 != 0 { ehci.mmio.write32(op + 0x10, ehci.high); } // CTRLDSSEGMENT
        ehci.mmio.write32(op + 0x14, ehci.physical(FRAMES)); ehci.mmio.write32(op + 0x18, ehci.physical(head));
        ehci.mmio.write32(op + 0x08, 0); // polled: no interrupts
        ehci.mmio.write32(op, 8 << 16 | 1 << 5 | 1 << 4 | 1); // 1 ms threshold, asynchronous and periodic schedules, run
        let mmio = &ehci.mmio;
        if !wait(|| mmio.read32(op + 4) & 1 << 12 == 0) { return Err("DID NOT RUN"); }
        mmio.write32(op + 0x40, 1); // CONFIGFLAG: every port to this controller, until `hand_over` gives one to a companion
        if hcs & 1 << 4 != 0 { for port in 1..=ehci.ports { let at = ehci.portsc(port); mmio.write32(at, (mmio.read32(at) & !0x2A) | 1 << 12); } }
        mind::time::sleep(20);
        Ok(ehci)
    }

    fn physical(&self, offset: usize) -> u32 { self.dma.physical(offset) as u32 }
    /// The region's last `bytes`, from a page's start, lent to the companion controller (the Allwinner SoCs' OHCI,
    /// 100004-DRV-0067) before any stream: the isochronous stream keeps what is before them. Their offset.
    pub fn lend_tail(&mut self, bytes: usize) -> Option<usize> {
        let at = self.iso_end.checked_sub(bytes)? & !0xFFF;
        if self.iso.iter().any(Option::is_some) || self.polling() || at < ISO_DATA + 4 * 4096 { return None; }
        self.iso_end = at;
        Some(at)
    }
    fn write_qh(&mut self, at: usize, link: u32, characteristics: u32, capabilities: u32, token: u32) {
        self.dma.write32(at, link); self.dma.write32(at + 4, characteristics); self.dma.write32(at + 8, capabilities);
        self.dma.write32(at + 12, 0); self.dma.write32(at + 16, T); self.dma.write32(at + 20, T); self.dma.write32(at + 24, token);
        for word in 0..10 { self.dma.write32(at + 28 + word * 4, if word >= 5 { self.high } else { 0 }); }
    }
    fn qh_alloc(&mut self) -> Option<usize> { let i = (0..MAX_QHS).find(|&i| self.qhs & 1 << i == 0)?; self.qhs |= 1 << i; Some(i) }
    fn td_alloc(&mut self) -> Option<usize> {
        let i = (0..MAX_TDS).find(|&i| self.tds[i / 64] & 1 << (i % 64) == 0)?; self.tds[i / 64] |= 1 << (i % 64); Some(i)
    }
    fn td_free(&mut self, i: usize) { self.tds[i / 64] &= !(1 << (i % 64)); }

    // A transfer descriptor: `next` (None: the end), the token, and its buffer in this region.
    fn write_td(&mut self, td: usize, next: Option<usize>, token: u32, buffer: usize) {
        let at = td_at(td);
        let next = next.map_or(T, |n| self.physical(td_at(n)));
        let page = self.physical(buffer);
        self.dma.write32(at, next); self.dma.write32(at + 4, T);
        for k in 0..5 { self.dma.write32(at + 12 + k * 4, if k == 0 { page } else { (page & !0xFFF).wrapping_add(k as u32 * 0x1000) }); self.dma.write32(at + 32 + k * 4, self.high); }
        // The token last: on a ring the controller may read the descriptor as soon as it is active.
        barrier();
        self.dma.write32(at + 8, token);
    }
    fn token(&self, td: usize) -> u32 { self.dma.read32(td_at(td) + 8) }

    // Root ports: PORTSC from 0x44; bit 0 a device, bit 2 enabled, bits 1, 3, 5 changes (write one to clear).
    fn portsc(&self, port: usize) -> usize { self.op + 0x44 + 4 * (port - 1) }
    pub fn port_status(&self, port: usize) -> u32 { self.mmio.read32(self.portsc(port)) }
    pub fn connected(&self, port: usize) -> bool { self.port_status(port) & 1 != 0 }
    /// Clears a root port's change bits; true if the connection changed.
    pub fn acknowledge(&self, port: usize) -> bool {
        let value = self.port_status(port);
        if value & 0x2A != 0 { self.mmio.write32(self.portsc(port), value); }
        value & 2 != 0
    }
    /// Resets a root port and says what is on it: a high-speed device it then enables, or a full- or low-speed one,
    /// which only a companion controller serves (Intel chipsets put a rate-matching hub in its place). A low-speed
    /// device is known by its line state before any reset (EHCI 1.0, 4.2.2), and is not reset. `again` resets an enabled
    /// port too: its device was set up, or half set up, and answers at address 0 only after a reset, as on xHCI.
    pub fn enable_port(&mut self, port: usize, again: bool) -> Root {
        let at = self.portsc(port);
        let value = self.mmio.read32(at);
        if value & 1 == 0 { return Root::Nothing; }
        if value & 4 != 0 && !again { return Root::High; }
        if value & 4 == 0 && (value >> 10) & 3 == 1 { return Root::Low; }
        self.mmio.write32(at, (value & !(0x2A | 4)) | 1 << 8);
        mind::time::sleep(50);
        self.mmio.write32(at, self.mmio.read32(at) & !(0x2A | 4 | 1 << 8));
        let mmio = &self.mmio;
        if !wait(|| mmio.read32(at) & 1 << 8 == 0) { return Root::Nothing; }
        mind::time::sleep(10); // reset recovery, TRSTRCY (USB 2.0 7.1.7.5), before the first request (100004-DRV-0149)
        let value = self.mmio.read32(at);
        if value & 1 == 0 { Root::Nothing } else if value & 4 == 0 { Root::Full } else { Root::High }
    }
    /// Gives root port `port` to its companion controller (the owner bit): its device is the companion's until it is
    /// unplugged, when the port comes back to this controller by itself (EHCI 1.0, 4.2.2).
    pub fn hand_over(&mut self, port: usize) {
        let at = self.portsc(port);
        self.mmio.write32(at, (self.mmio.read32(at) & !(0x2A | 4)) | 1 << 13);
    }
    /// Whether a companion controller holds root port `port`.
    pub fn companion_holds(&self, port: usize) -> bool { self.port_status(port) & 1 << 13 != 0 }

    /// A queue head for endpoint `endpoint` of device `address`, linked into its schedule. Full- and low-speed
    /// devices behind a high-speed hub go through its transaction translator `tt` (hub address, port).
    pub fn pipe(&mut self, address: u8, endpoint: u8, speed: u8, packet: u16, tt: Option<(u8, u8)>, kind: Kind) -> Option<usize> {
        let qh = self.qh_alloc()?;
        let eps = match speed { 1 => 0, 2 => 1, _ => 2 };
        let mut characteristics = address as u32 | (endpoint as u32 & 0xF) << 8 | eps << 12 | (packet as u32 & 0x7FF) << 16;
        if kind == Kind::Control { characteristics |= 1 << 14; if speed != 3 { characteristics |= 1 << 27; } }
        if kind != Kind::Interrupt && speed == 3 { characteristics |= 4 << 28; } // NAK reload: high speed only, zero for a split
        let (hub, port) = if speed == 3 { (0, 0) } else { tt.unwrap_or((0, 0)) };
        let mut capabilities = 1 << 30 | (hub as u32) << 16 | (port as u32) << 23;
        // Interrupt: a start in microframe 0 of every frame, and for a split its completions in microframes 2 to 4.
        if kind == Kind::Interrupt { capabilities |= if speed == 3 { 0x01 } else { 0x1C << 8 | 0x01 }; }
        let list = if kind == Kind::Interrupt { self.chain } else { self.head };
        let link = self.dma.read32(qh_at(list));
        self.write_qh(qh_at(qh), link, characteristics, capabilities, 0);
        barrier();
        let me = self.physical(qh_at(qh)) | TYPE_QH;
        self.dma.write32(qh_at(list), me);
        Some(qh)
    }

    /// Unlinks a queue head (and an interrupt ring or a polled one on it) once the controller no longer uses it, and frees it.
    pub fn drop_pipe(&mut self, qh: usize) {
        if let Some(i) = self.interrupts.iter().position(|e| e.as_ref().is_some_and(|e| e.qh == qh)) {
            let tds = self.interrupts[i].as_ref().unwrap().tds;
            self.interrupts[i] = None;
            self.unlink(qh, true);
            for td in tds { self.td_free(td); }
        } else { self.stop_polled(qh); self.unlink(qh, self.in_chain(qh)); }
        self.qhs &= !(1 << qh);
    }
    fn in_chain(&self, qh: usize) -> bool {
        let mut at = self.chain;
        for _ in 0..MAX_QHS { let link = self.dma.read32(qh_at(at)); if link & T != 0 { return false; } at = (link as usize & !0x1F).wrapping_sub(self.physical(QHS) as usize) / QH; if at == qh { return true; } }
        false
    }
    fn unlink(&mut self, qh: usize, periodic: bool) {
        let me = self.physical(qh_at(qh)) | TYPE_QH;
        let next = self.dma.read32(qh_at(qh));
        let start = if periodic { self.chain } else { self.head };
        let mut at = start;
        for _ in 0..MAX_QHS {
            let link = self.dma.read32(qh_at(at));
            if link == me { self.dma.write32(qh_at(at), next); break; }
            if link & T != 0 { break; }
            at = ((link & !0x1F) - self.physical(QHS)) as usize / QH;
            if at == start { break; }
        }
        if periodic { mind::time::sleep(2); return; } // two frames: the controller has left it
        // The asynchronous list: the advance doorbell says when the controller holds no copy of it.
        let (op, mmio) = (self.op, &self.mmio);
        mmio.write32(op, mmio.read32(op) | 1 << 6);
        wait(|| mmio.read32(op + 4) & 1 << 5 != 0);
        mmio.write32(op + 4, 1 << 5);
    }

    // Whether nothing is connected any more to the root port of the device waited for. A controller ends a transfer to a
    // device that is gone by itself after three tries (EHCI 1.0, 3.5.3: CERR); QEMU's does not.
    fn unplugged(&self) -> bool { self.root != 0 && !self.connected(self.root) }

    // Starts descriptors `tds` (linked, the first at index 0) on idle queue head `qh` and waits for all of them, or a
    // halt; Ok(bytes not moved by the data descriptors in `data`), Err(code as xHCI names it; 0: no answer; GONE).
    fn run(&mut self, qh: usize, tds: &[usize], data: &[usize], attempts: usize) -> Result<u32, u32> {
        let at = qh_at(qh);
        let toggle = self.dma.read32(at + 24) & TOGGLE; // bulk endpoints keep their data toggle in the queue head
        self.dma.write32(at + 20, T); self.dma.write32(at + 24, toggle);
        barrier();
        let first = self.physical(td_at(tds[0]));
        self.dma.write32(at + 16, first);
        let done = wait_for(attempts, || {
            self.pump_polled(); // a camera's transfers do not wait for this one
            tds.iter().any(|&td| self.token(td) & HALTED != 0) || tds.iter().all(|&td| self.token(td) & ACTIVE == 0) || self.unplugged()
        });
        // In this order: once none is active, none halts any more, so a halt since the wait ended is not taken for the end.
        let ended = tds.iter().all(|&td| self.token(td) & ACTIVE == 0);
        let halted = tds.iter().map(|&td| self.token(td)).find(|token| token & HALTED != 0);
        let code = match halted { Some(token) => Some(code_of(token)), None if ended => None, None if done => Some(GONE), None => Some(0) };
        self.last = code.unwrap_or(1);
        let residue = data.iter().map(|&td| (self.token(td) >> 16) & 0x7FFF).sum();
        if let Some(code) = code { self.reset(qh, tds, (code == STALL).then_some(0)); }
        for &td in tds { self.td_free(td); }
        match code { None => Ok(residue), Some(code) => Err(code) }
    }

    // After a halt or no answer, or a polled endpoint's end: the queue head is taken out, emptied and put back with data
    // toggle `toggle` (TOGGLE or 0), or its own (None). A transfer starts again from DATA0 after a stall alone, whose halt
    // the caller clears on the device too; after anything else the device was told of nothing and keeps its own, and a
    // packet with the other one is taken for a repeat and dropped (000-DRV-0175).
    fn reset(&mut self, qh: usize, tds: &[usize], toggle: Option<u32>) {
        let periodic = self.in_chain(qh);
        self.unlink(qh, periodic);
        self.empty(qh, tds, toggle, periodic);
    }
    // Queue head `qh`, out of its schedule, emptied and put back.
    fn empty(&mut self, qh: usize, tds: &[usize], toggle: Option<u32>, periodic: bool) {
        for &td in tds { self.dma.write32(td_at(td) + 8, 0); }
        let at = qh_at(qh);
        let toggle = toggle.unwrap_or(self.dma.read32(at + 24) & TOGGLE);
        self.dma.write32(at + 12, 0); self.dma.write32(at + 16, T); self.dma.write32(at + 20, T); self.dma.write32(at + 24, toggle);
        let list = if periodic { self.chain } else { self.head };
        self.dma.write32(at, self.dma.read32(qh_at(list)));
        barrier();
        let me = self.physical(at) | TYPE_QH;
        self.dma.write32(qh_at(list), me);
    }

    /// A control transfer on pipe `qh` with up to CONTROL_MAX bytes of data in SMALL; the bytes moved. At most `control_attempts`.
    pub fn control(&mut self, qh: usize, request_type: u8, request: u8, value: u16, index: u16, length: u16) -> Result<usize, u32> {
        if length as usize > CONTROL_MAX { return Err(2); }
        let setup = [request_type, request, value as u8, (value >> 8) as u8, index as u8, (index >> 8) as u8, length as u8, (length >> 8) as u8];
        self.dma.bytes(SETUP, 8).copy_from_slice(&setup);
        let input = request_type & 0x80 != 0;
        let (Some(first), Some(status)) = (self.td_alloc(), self.td_alloc()) else { return Err(0) };
        let data = if length > 0 { self.td_alloc() } else { None };
        let status_pid = if input && length > 0 { PID_OUT } else { PID_IN };
        self.write_td(first, Some(data.unwrap_or(status)), ACTIVE | PID_SETUP | CERR | 8 << 16, SETUP);
        if let Some(data) = data { self.write_td(data, Some(status), ACTIVE | if input { PID_IN } else { PID_OUT } | CERR | TOGGLE | (length as u32) << 16, SMALL); }
        self.write_td(status, None, ACTIVE | status_pid | CERR | TOGGLE | IOC, SMALL);
        let tds: &[usize] = match data { Some(data) => &[first, data, status], None => &[first, status] };
        let tds: [usize; 3] = [tds[0], tds[1], *tds.get(2).unwrap_or(&tds[1])];
        let count = if data.is_some() { 3 } else { 2 };
        let residue = self.run(qh, &tds[..count], data.as_slice(), control_attempts(self.brief))?;
        Ok((length as u32).saturating_sub(residue) as usize)
    }

    /// A bulk transfer of `length` bytes in DATA on pipe `qh`, a chunk at a time; the bytes moved (fewer: a short packet).
    pub fn bulk(&mut self, qh: usize, input: bool, length: usize) -> Result<usize, u32> {
        let mut moved = 0;
        while moved < length {
            let chunk = (length - moved).min(CHUNK);
            let td = self.td_alloc().ok_or(0u32)?;
            self.write_td(td, None, ACTIVE | if input { PID_IN } else { PID_OUT } | CERR | IOC | (chunk as u32) << 16, DATA + moved);
            let residue = self.run(qh, &[td], &[td], 4_000)? as usize;
            moved += chunk - residue;
            if residue > 0 { break; }
        }
        Ok(moved)
    }

    /// Starts polling interrupt IN pipe `qh` with a ring of descriptors of up to `packet` bytes each, or of `longest`
    /// bytes for reports of several packets that end with a short one.
    pub fn arm(&mut self, qh: usize, packet: u16, longest: Option<u16>) -> bool {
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
        let mut tds = [0usize; RING];
        for k in 0..RING { match self.td_alloc() { Some(td) => tds[k] = td, None => { for &td in &tds[..k] { self.td_free(td); } return false } } }
        self.fill(&tds, length, buffer, stride);
        self.interrupts[slot] = Some(Interrupt { qh, tds, next: 0, length, buffer, stride, queue: alloc::vec![0; QUEUE * stride], lengths: [0; QUEUE], head: 0, count: 0, failed: false, code: 0, revivals: 0, reported: false, lossless: false });
        let at = qh_at(qh);
        self.dma.write32(at + 20, T); self.dma.write32(at + 24, 0);
        barrier();
        let first = self.physical(td_at(tds[0]));
        self.dma.write32(at + 16, first);
        true
    }
    // The ring of a polled endpoint's descriptors, all the controller's.
    fn fill(&mut self, tds: &[usize; RING], length: u32, buffer: usize, stride: usize) {
        for k in 0..RING { self.write_td(tds[k], Some(tds[(k + 1) % RING]), ACTIVE | PID_IN | CERR | length << 16, buffer + k * stride); }
    }
    /// The code (as xHCI names it) armed endpoint `qh` failed with; None: it did not.
    pub fn failure(&self, qh: usize) -> Option<u32> { self.interrupts.iter().flatten().find(|e| e.qh == qh && e.failed).map(|e| e.code) }

    /// Polls armed endpoint `qh` again after a failure, its ring whole and its toggle as `reset` keeps it; how often so far.
    pub fn revive(&mut self, qh: usize) -> Option<u32> {
        let slot = self.armed(qh)?;
        let e = self.interrupts[slot].as_mut().filter(|e| e.failed)?;
        e.failed = false; e.next = 0; e.revivals += 1;
        let (code, revivals, tds, length, buffer, stride) = (e.code, e.revivals, e.tds, e.length, e.buffer, e.stride);
        self.reset(qh, &tds, (code == STALL).then_some(0));
        self.fill(&tds, length, buffer, stride);
        barrier();
        let first = self.physical(td_at(tds[0]));
        self.dma.write32(qh_at(qh) + 16, first);
        Some(revivals)
    }
    pub fn armed(&self, qh: usize) -> Option<usize> { self.interrupts.iter().position(|e| e.as_ref().is_some_and(|e| e.qh == qh)) }
    /// Armed endpoint `index` loses no report to a client that comes late (700-DRV-0178).
    pub fn keep_all(&mut self, index: usize) { if let Some(e) = self.interrupts[index].as_mut() { e.lossless = true; } }
    /// The report length an armed endpoint polls with.
    pub fn armed_length(&self, index: usize) -> u32 { self.interrupts[index].as_ref().map_or(0, |e| e.length) }

    /// Collects the reports the controller has put in the interrupt rings and the isochronous stream's packets, and
    /// gives their descriptors back to it.
    pub fn pump(&mut self) {
        self.pump_iso();
        self.pump_polled();
        for slot in 0..MAX_INTERRUPTS {
            loop {
                let Some(e) = self.interrupts[slot].as_ref() else { break };
                if e.failed || e.lossless && e.count == QUEUE { break; }
                let (td, length, buffer) = (e.tds[e.next], e.length, e.buffer + e.next * e.stride);
                let token = self.token(td);
                if token & ACTIVE != 0 { break; }
                if token & HALTED != 0 {
                    if revive::said(e.revivals) { mind::println!("[USB] EHCI QUEUE HEAD {}: INTERRUPT TRANSFER FAILED (STATUS {:02X}, {} TRIES LEFT)", e.qh, token & 0xFF, (token & CERR) >> 10); }
                    if let Some(e) = self.interrupts[slot].as_mut() { e.failed = true; e.code = code_of(token); }
                    break;
                }
                let got = (length - ((token >> 16) & 0x7FFF).min(length)) as usize;
                let mut report = [0u8; LONG]; report[..got].copy_from_slice(self.dma.bytes(buffer, got));
                let next = { let e = self.interrupts[slot].as_mut().unwrap();
                    if !e.reported { e.reported = true; mind::println!("[USB] EHCI QUEUE HEAD {}: FIRST REPORT ({} BYTES)", e.qh, got); }
                    let at = (e.head + e.count) % QUEUE;
                    if e.count == QUEUE { e.head = (e.head + 1) % QUEUE; } else { e.count += 1; }
                    e.queue[at * e.stride..at * e.stride + got].copy_from_slice(&report[..got]); e.lengths[at] = got as u16;
                    let next = e.tds[(e.next + 1) % RING]; e.next = (e.next + 1) % RING; next };
                self.write_td(td, Some(next), ACTIVE | PID_IN | CERR | length << 16, buffer);
                if let Some(e) = self.interrupts[slot].as_mut().filter(|e| revive::lost(e.revivals)) { (e.failed, e.code) = (true, revive::TRANSACTION_ERROR); }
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
    /// What endpoint `qh` still held for a client that is gone: a polled bulk one's ring ends.
    pub fn forget(&mut self, qh: usize) { self.stop_polled(qh); if let Some(i) = self.armed(qh) { if let Some(e) = self.interrupts[i].as_mut() { e.count = 0; } } }

    // The frame the controller is in (FRINDEX's frame bits: the frame list's index).
    fn frame(&self) -> usize { ((self.mmio.read32(self.op + 0x0C) >> 3) & 0x3FF) as usize }

    /// Starts the stream of isochronous IN endpoint `endpoint` of high-speed device `address`: `packet` is the
    /// descriptor's wMaxPacketSize, `interval` its bInterval. The ring's frames, or why it cannot run.
    pub fn start_iso(&mut self, address: u8, endpoint: u8, packet: u16, interval: u8) -> Result<usize, &'static str> {
        let (size, mult) = ((packet & 0x7FF) as usize, (packet >> 11 & 3) as usize + 1);
        if size == 0 || mult > 3 { return Err("NO PACKET SIZE"); }
        let (slot, step) = (size * mult, 1usize << (interval.clamp(1, 4) - 1)); // microframes apart: 1, 2, 4 or 8
        let bytes = 8 / step * slot;
        let at = if bytes <= NARROW_BYTES && self.iso[NARROW].is_none() { NARROW } else if self.iso[WIDE].is_none() { WIDE } else { return Err("TWO STREAMS RUN ON THIS CONTROLLER, OR A CAMERA'S"); };
        // A narrow frame's bytes stay within a page: a power of two of them.
        let (itds, data, area, room) = if at == NARROW { (ITDS + MAX_FRAMES * ITD, NARROW_DATA, bytes.next_power_of_two(), NARROW_QUEUE) } else { (ITDS, ISO_DATA, bytes.next_multiple_of(4096), ISO_QUEUE) };
        let mut frames = MAX_FRAMES;
        if at == WIDE {
            let room = self.polled.iter().flatten().map(|p| p.area).min().unwrap_or(self.iso_end) - ISO_DATA;
            while frames > 4 && frames * area > room { frames /= 2; }
            if frames * area > room { return Err("PACKETS TOO LARGE"); }
        }
        let mut queue = Vec::new();
        if queue.try_reserve_exact(room).is_err() { return Err("NO MEMORY FOR ITS QUEUE"); }
        queue.resize(room, 0);
        // Each iTD's fixed words: the pages of its buffer with the device, endpoint, IN, packet size and transactions.
        let chain = self.physical(qh_at(self.chain)) | TYPE_QH;
        for k in 0..frames {
            let (itd, buffer) = (itds + k * ITD, data + k * area);
            let (first, end) = (buffer & !0xFFF, buffer + area);
            self.dma.write32(itd, chain);
            for word in 0..8 { self.dma.write32(itd + 4 + word * 4, 0); }
            for page in 0..7 {
                let pointer = if first + page * 4096 < end { self.physical(first + page * 4096) } else { 0 };
                let low = match page { 0 => (endpoint as u32 & 0xF) << 8 | address as u32, 1 => 1 << 11 | size as u32, 2 => mult as u32, _ => 0 };
                self.dma.write32(itd + 0x24 + page * 4, pointer | low);
                self.dma.write32(itd + 0x40 + page * 4, self.high);
            }
        }
        self.iso[at] = Some(Iso { address, endpoint, ring: Ring::new(frames, self.frame()), packets: Packets { itds, data, step, slot, area, queue, head: 0, len: 0, stats: IsoStats::default(), gap: false } });
        self.link_iso();
        self.pump_iso();
        Ok(frames)
    }
    // The frame list as the streams are: each frame names the narrow stream's iTD, that the wide one's, that the interrupt
    // chain. The narrow ring has MAX_FRAMES iTDs always, so each of them runs in frames of one iTD of the wide ring.
    fn link_iso(&mut self) {
        let chain = self.physical(qh_at(self.chain)) | TYPE_QH;
        let wide = self.iso[WIDE].as_ref().map(|i| (i.packets.itds, i.ring.frames));
        let narrow = self.iso[NARROW].as_ref().map(|i| i.packets.itds);
        let after = |hc: &Self, j: usize| wide.map_or(chain, |(itds, frames)| hc.physical(itds + j % frames * ITD));
        barrier();
        if let Some(itds) = narrow { for k in 0..MAX_FRAMES { let next = after(self, k); self.dma.write32(itds + k * ITD, next); } }
        barrier();
        for j in 0..1024 { let first = narrow.map_or_else(|| after(self, j), |itds| self.physical(itds + j % MAX_FRAMES * ITD)); self.dma.write32(FRAMES + j * 4, first); }
    }

    /// Stops the stream of endpoint number `endpoint` (the frame list names it no more) and says what it moved.
    pub fn stop_iso(&mut self, address: u8, endpoint: u8) -> Option<IsoStats> {
        let at = self.iso_at(address, endpoint)?;
        let iso = self.iso[at].take()?;
        self.link_iso();
        mind::time::sleep(2); // two frames: the controller has left the iTDs
        Some(IsoStats { late: iso.ring.late, ..iso.packets.stats })
    }
    fn iso_at(&self, address: u8, endpoint: u8) -> Option<usize> { self.iso.iter().position(|i| i.as_ref().is_some_and(|i| (i.address, i.endpoint) == (address, endpoint))) }

    // Collects the iTDs the controller is done with, in the order it ran them, and arms them again ahead of it.
    fn pump_iso(&mut self) {
        let frame = self.frame();
        let Ehci { dma, iso, .. } = self;
        for iso in iso.iter_mut().flatten() { iso.ring.pump(frame, &mut Itds { dma, packets: &mut iso.packets }); }
    }

    /// The queued packets into `out` (two length bytes and the packet each, whole packets only); the bytes written.
    pub fn take_iso(&mut self, address: u8, endpoint: u8, out: &mut [u8]) -> Option<usize> {
        self.pump_iso();
        let at = self.iso_at(address, endpoint)?;
        let p = &mut self.iso[at].as_mut()?.packets;
        let mut written = 0;
        while p.len >= 2 {
            let head = u16::from_le_bytes([p.queue[p.head], p.queue[(p.head + 1) % p.queue.len()]]);
            let need = 2 + (head & 0x7FFF) as usize;
            if written + need > out.len() { break; }
            ring_read(&p.queue, p.head, &mut out[written..written + need]);
            p.head = (p.head + need) % p.queue.len();
            p.len -= need; written += need;
        }
        Some(written)
    }

    fn polled_of(&self, qh: usize) -> Option<usize> { self.polled.iter().position(|p| p.as_ref().is_some_and(|p| p.qh == qh)) }
    pub fn polled(&self, qh: usize) -> bool { self.polled_of(qh).is_some() }
    /// Whether any bulk endpoint is kept polled.
    pub fn polling(&self) -> bool { self.polled.iter().any(Option::is_some) }

    /// Keeps idle bulk IN pipe `qh` polled (usb.wit 1.7, 205-DRV-0169): a ring of transfers of BULK_STREAM_BYTES, each
    /// back on it once its bytes are in the spill, so the device never waits on the client. The transfers, or why not.
    pub fn start_polled(&mut self, qh: usize) -> Result<usize, &'static str> {
        if let Some(p) = self.polled_of(qh).and_then(|at| self.polled[at].as_ref()) { return Ok(p.tds.len()); }
        if self.armed(qh).is_some() { return Err("ITS REPORTS ARE READ ALREADY"); }
        let Some(at) = self.polled.iter().position(Option::is_none) else { return Err("TWO ENDPOINTS ARE POLLED ALREADY") };
        let area = self.iso_end - (at + 1) * POLLED_AREA;
        if area < ISO_DATA + self.iso[WIDE].as_ref().map_or(0, |i| i.ring.frames * i.packets.area) { return Err("NO ROOM BESIDE THE ISOCHRONOUS STREAM"); }
        let mut tds = Vec::new();
        if tds.try_reserve_exact(POLLED).is_err() { return Err("NO MEMORY"); }
        while tds.len() < POLLED { match self.td_alloc() { Some(td) => tds.push(td), None => break } }
        if tds.len() < POLLED_LEAST { for td in tds { self.td_free(td); } return Err("TOO FEW DESCRIPTORS LEFT"); }
        let count = tds.len();
        self.polled[at] = Some(Polled { qh, tds, area, next: 0, spill: Spill::new(POLLED_SPILL), halted: None, stats: PolledStats::default() });
        self.arm_polled(at);
        Ok(count)
    }
    // Every transfer of ring `at` active, from its first, on its idle queue head, which keeps its data toggle.
    fn arm_polled(&mut self, at: usize) {
        let Some(mut p) = self.polled[at].take() else { return };
        for (k, &td) in p.tds.iter().enumerate() { self.write_td(td, Some(p.tds[(k + 1) % p.tds.len()]), POLLED_TOKEN, p.area + k * BULK_STREAM_BYTES); }
        let head = qh_at(p.qh);
        let toggle = self.dma.read32(head + 24) & TOGGLE;
        self.dma.write32(head + 20, T); self.dma.write32(head + 24, toggle);
        barrier();
        let first = self.physical(td_at(p.tds[0]));
        self.dma.write32(head + 16, first);
        (p.next, p.halted) = (0, None);
        self.polled[at] = Some(p);
    }
    // The transfers that ended, in order, into their spills, and back on their rings; a full spill leaves them there.
    fn pump_polled(&mut self) {
        for at in 0..MAX_POLLED {
            let Some(mut p) = self.polled[at].take() else { continue };
            let mut ended = 0;
            while p.halted.is_none() && ended < p.tds.len() {
                let (td, buffer) = (p.tds[p.next], p.area + p.next * BULK_STREAM_BYTES);
                let token = self.token(td);
                if token & ACTIVE != 0 { break; }
                barrier();
                if token & HALTED != 0 {
                    // Its bytes are lost with it: the client is given an error in their place.
                    p.halted = Some(code_of(token));
                    p.stats.errors += 1;
                    p.spill.push(&[], true);
                    break;
                }
                let got = BULK_STREAM_BYTES - ((token >> 16) as usize & 0x7FFF).min(BULK_STREAM_BYTES);
                if !p.spill.push(self.dma.bytes(buffer, got), false) { break; }
                (p.stats.transfers, p.stats.bytes) = (p.stats.transfers + 1, p.stats.bytes + got as u64);
                self.write_td(td, Some(p.tds[(p.next + 1) % p.tds.len()]), POLLED_TOKEN, buffer);
                p.next = (p.next + 1) % p.tds.len();
                ended += 1;
            }
            if ended == p.tds.len() { p.stats.dry += 1; }
            self.polled[at] = Some(p);
        }
    }
    /// The transfers of polled endpoint `qh` that ended, oldest first, into `out`: two length bytes each (bit 15 an
    /// error), then the bytes, whole transfers only. The bytes written; None where it is not polled.
    pub fn take_polled(&mut self, qh: usize, out: &mut [u8]) -> Option<usize> {
        self.pump_polled();
        Some(self.polled[self.polled_of(qh)?].as_mut()?.spill.take(out))
    }
    /// The error that stopped polled endpoint `qh`, as xHCI names it.
    pub fn polled_halted(&self, qh: usize) -> Option<u32> { self.polled[self.polled_of(qh)?].as_ref()?.halted }
    /// Ends the polling of bulk pipe `qh`, which keeps its data toggle for its later transfers; what it moved.
    pub fn stop_polled(&mut self, qh: usize) -> Option<PolledStats> {
        let at = self.polled_of(qh)?;
        // Out of the schedule first: the toggle is final only then.
        self.pump_polled();
        let p = self.polled[at].take()?;
        self.unlink(qh, false);
        let toggle = if p.halted == Some(STALL) { 0 } else { self.dma.read32(qh_at(qh) + 24) & TOGGLE };
        self.empty(qh, &p.tds, Some(toggle), false);
        for &td in &p.tds { self.td_free(td); }
        Some(PolledStats { spilled: p.spill.most, full: p.spill.refused, left: p.spill.len().0, ..p.stats })
    }
    /// The data toggle of pipe `qh` back at DATA0, as its device's is after CLEAR_FEATURE or SET_INTERFACE. A polled
    /// ring starts anew, whether an error had stopped it or not; an interrupt ring runs on.
    pub fn rewind(&mut self, qh: usize) {
        self.pump_polled();
        if let Some(at) = self.polled_of(qh) {
            let Some(p) = self.polled[at].take() else { return };
            self.reset(qh, &p.tds, Some(0));
            self.polled[at] = Some(p);
            self.arm_polled(at);
        } else if self.armed(qh).is_none() { self.dma.write32(qh_at(qh) + 24, 0); }
    }

    pub fn small(&mut self, length: usize) -> &mut [u8] { self.dma.bytes(SMALL, length) }
    pub fn data(&mut self, length: usize) -> &mut [u8] { self.dma.bytes(DATA, length) }
}

// The bus behind one EHCI controller: its devices, hubs and the interfaces class drivers claim, as in main.rs.
#[derive(Clone, Copy)]
pub struct Device {
    address: u8, root: u8, depth: u8, speed: u8,
    parent: Option<(usize, u8)>, tt: Option<(u8, u8)>,
    hub_ports: u8, failed: u16, tries: PortTries, status: Option<usize>, pending: u16,
    pub generation: u16, ep0: usize, pipes: [(u8, usize); MAX_PIPES], pipe_count: usize,
    pub interfaces: [Iface; MAX_INTERFACES], pub count: usize,
}

/// An isochronous stream: its device and interface, its endpoint's address, and whether its first packet was logged.
#[derive(Clone, Copy)]
pub struct Stream { pub index: usize, pub iface: usize, pub endpoint: u8, pub told: bool }

pub struct Bus {
    pub hc: Ehci, pub devices: [Option<Device>; MAX_DEVICES], generation: u16, addresses: u128,
    root_tries: [u8; 16], root_failed: u16, pub name: u8, swept: u64,
    /// The isochronous streams that run (158, 205-DRV-0170).
    pub streams: [Option<Stream>; STREAMS],
}

impl Bus {
    pub fn new(hc: Ehci, name: u8) -> Self {
        mind::println!("[USB] EHCI {}: {} PORTS", name, hc.ports);
        if hc.companions > 0 {
            mind::println!("[USB] EHCI {}: {} COMPANION CONTROLLERS OF {} PORTS EACH: FULL- AND LOW-SPEED DEVICES ON THE ROOT PORTS GO TO THEM", name, hc.companions, hc.per_companion);
        }
        for port in 1..=hc.ports { mind::println!("[USB] EHCI {} PORT {} PORTSC {:08X}", name, port, hc.port_status(port)); }
        Self { hc, devices: [None; MAX_DEVICES], generation: 0, addresses: 1, root_tries: [0; 16], root_failed: 0, name, swept: 0, streams: [None; STREAMS] }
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

    pub fn streaming(&self) -> bool { self.streams.iter().any(Option::is_some) }
    pub fn stream_of(&self, index: usize, iface: usize) -> Option<usize> { self.streams.iter().position(|s| s.is_some_and(|s| (s.index, s.iface) == (index, iface))) }

    /// Stops the isochronous stream of an interface, if it has one, and logs what it moved.
    pub fn stop_stream(&mut self, index: usize, iface: usize) -> bool {
        let Some(stream) = self.stream_of(index, iface).and_then(|at| self.streams[at].take()) else { return false };
        let address = self.address_of(index);
        if let Some(s) = self.hc.stop_iso(address, stream.endpoint & 0xF) {
            mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: STREAM STOPPED: {} PACKETS, {} BYTES, {} WITH ERRORS, {} DROPPED (QUEUE FULL), {} TIMES BEHIND",
                self.name, address, stream.endpoint, s.packets, s.bytes, s.errors, s.dropped, s.late);
        }
        true
    }

    pub fn control(&mut self, index: usize, request_type: u8, request: u8, value: u16, windex: u16, length: u16) -> Result<usize, u32> {
        let Some(device) = self.devices[index] else { return Err(0) };
        self.hc.root = device.root as usize;
        let result = self.hc.control(device.ep0, request_type, request, value, windex, length);
        self.hc.root = 0;
        if let Some(code) = result.err().filter(|&code| code != GONE) { mind::println!("[USB] EHCI {} DEVICE {} REQUEST {:02X} {:02X} {:04X}: COMPLETION {}", self.name, device.address, request_type, request, value, code); return result; }
        // The device's data toggles begin again with these two (USB 2.0, 9.4.5 and 9.4.10): the host's with them.
        match (request_type, request, value) {
            (0x02, 1, 0) => if let Some(qh) = self.pipe_of(index, windex as u8) { self.hc.rewind(qh); },
            (0x01, 11, _) => for iface in device.interfaces[..device.count].iter().filter(|i| i.info.number as u16 == windex) {
                for e in iface.info.endpoints() { if let Some(qh) = self.pipe_of(index, e.address) { self.hc.rewind(qh); } }
            },
            _ => {}
        }
        result
    }

    /// A bulk transfer on pipe `qh` of device `index` (the controller's `bulk`), given up once its root port is empty. After
    /// any end but a stall the device's port is asked at once: claimed again before the next look at the ports, a device
    /// that is gone would pass for one that only missed a transfer (211-DRV-0021).
    pub fn bulk(&mut self, index: usize, qh: usize, input: bool, length: usize) -> Result<usize, u32> {
        self.hc.root = self.devices[index].map_or(0, |d| d.root as usize);
        let result = self.hc.bulk(qh, input, length);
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
            // A port the companion holds is its own until the device there is unplugged.
            if self.hc.companion_holds(port) { self.hc.acknowledge(port); continue; }
            let changed = self.hc.acknowledge(port);
            let connected = self.hc.connected(port);
            let present = (0..MAX_DEVICES).find(|&i| self.devices[i].is_some_and(|d| d.parent.is_none() && d.root as usize == port));
            if changed { self.root_failed &= !(1 << port); self.root_tries[port] = 0; mind::println!("[USB] EHCI {} PORT {}: {} (PORTSC {:08X})", self.name, port, if connected { "CONNECTED" } else { "DISCONNECTED" }, self.hc.port_status(port)); }
            if let Some(index) = present { if !connected || changed { self.remove(index); } else { continue; } }
            if !connected || self.root_failed & 1 << port != 0 { continue; }
            let root = self.hc.enable_port(port, self.root_tries[port] > 0);
            let speed = match root { Root::Full => "FULL", _ => "LOW" };
            let set_up = match root {
                Root::High => {
                    self.hc.brief = self.root_tries[port] + 1 < SCAN_TRIES; // as on xHCI: all but the last try wait a second
                    let index = self.enumerate(port as u8, 0, 3, None);
                    self.hc.brief = false;
                    index
                }
                Root::Full | Root::Low if self.hc.companions > 0 => {
                    self.hc.hand_over(port);
                    self.hc.acknowledge(port);
                    mind::println!("[USB] EHCI {} PORT {}: A {}-SPEED DEVICE, HANDED TO THE COMPANION CONTROLLER (PORTSC {:08X})", self.name, port, speed, self.hc.port_status(port));
                    continue;
                }
                Root::Full | Root::Low => { mind::println!("[USB] EHCI {} PORT {}: A {}-SPEED DEVICE, NO COMPANION CONTROLLER", self.name, port, speed); None }
                Root::Nothing => None,
            };
            self.hc.acknowledge(port);
            if set_up.is_none() {
                self.root_tries[port] += 1;
                if self.root_tries[port] >= SCAN_TRIES { self.root_failed |= 1 << port; }
                mind::println!("[USB] EHCI {} PORT {}: DEVICE NOT SET UP (COMPLETION {}, PORTSC {:08X}, TRY {} OF {})", self.name, port, self.hc.last, self.hc.port_status(port), self.root_tries[port], SCAN_TRIES);
            }
        }
        // Hub ports: those the hub's status endpoint names, and all of them every SWEEP_MS or without one. Each port asked
        // is a control transfer: asking all of them four times a second kept usb_host from its clients (211-DRV-0017).
        let now = mind::time::uptime_ms() as u64;
        let sweep = now >= self.swept + SWEEP_MS;
        if sweep { self.swept = now; }
        for hub in 0..MAX_DEVICES {
            let Some(device) = self.devices[hub] else { continue };
            if device.hub_ports == 0 { continue; }
            let mut pending = device.pending;
            match device.status.and_then(|qh| self.hc.armed(qh)) {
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
                // Enable and over-current changes are cleared too, or the status endpoint would name the port on every poll.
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
                    mind::println!("[USB] EHCI {} HUB {} PORT {}: DEVICE NOT SET UP (COMPLETION {}, TRY {} OF 2)", self.name, device.address, port, self.hc.last, 2 - again as u8);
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

    // A device on a root port or a hub port: address, descriptors, configuration, its endpoints or its hub ports.
    fn enumerate(&mut self, root: u8, depth: u8, speed: u8, parent: Option<(usize, u8)>) -> Option<usize> {
        let index = self.devices.iter().position(Option::is_none)?;
        let address = (1..128u8).find(|&a| self.addresses & 1 << a == 0)?;
        let tt = parent.and_then(|(p, port)| { let hub = self.devices[p]?; if hub.speed == 3 && speed < 3 { Some((hub.address, port)) } else { hub.tt } });
        // Address 0 with the smallest packet size, for the first 8 bytes of the device descriptor and SET_ADDRESS.
        let zero = self.hc.pipe(0, 0, speed, if speed == 3 { 64 } else { 8 }, tt, Kind::Control)?;
        let mut device = Device { address: 0, root, depth, speed, parent, tt, hub_ports: 0, failed: 0, tries: PortTries::default(), status: None, pending: 0, generation: 0, ep0: zero, pipes: [(0, 0); MAX_PIPES], pipe_count: 0, interfaces: [Iface::default(); MAX_INTERFACES], count: 0 };
        self.devices[index] = Some(device);
        let first = self.control(index, 0x80, 6, 0x0100, 0, 8).ok().map(|_| self.hc.small(8)[7] as u16);
        let addressed = first.is_some() && self.control(index, 0x00, 5, address as u16, 0, 0).is_ok();
        self.hc.drop_pipe(zero);
        self.devices[index] = None;
        let packet = first.filter(|_| addressed)?;
        mind::time::sleep(2); // SET_ADDRESS recovery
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
        self.control(index, 0x80, 6, 0x0200, 0, 9).ok()?;
        let total = u16::from_le_bytes([self.hc.small(4)[2], self.hc.small(4)[3]]).clamp(9, CONTROL_MAX as u16);
        let received = self.control(index, 0x80, 6, 0x0200, 0, total).ok()?;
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
        mind::println!("[USB] EHCI {} {:04X}:{:04X} ADDRESS {} ({} SPEED){}", self.name, vendor, product, device.address, speed_name(device.speed), if hub { " HUB" } else { "" });
        quectel_ports(vendor, product, &config[..received.min(config.len())], |p| {
            mind::println!("[USB] EHCI {} QUECTEL IF {} {:02X}/{:02X}/{:02X} BULK IN {:02X} OUT {:02X}",
                self.name, p.number, p.class, p.subclass, p.protocol, p.bulk_in, p.bulk_out);
        });
        for i in &interfaces[..count] {
            mind::println!("[USB] EHCI {} DEVICE {} INTERFACE {}: CLASS {:02X}:{:02X}:{:02X}, {} ENDPOINTS {:02X?}", self.name, device.address, i.info.number, i.info.class, i.info.subclass, i.info.protocol, i.info.count,
                i.info.endpoints().iter().map(|e| (e.address, e.attributes, e.packet, e.interval)).collect::<Vec<_>>());
        }
        // Behind a high-speed hub its queue heads name the hub's translator: start-split in microframe 0, completions 2-4.
        if let Some((hub, port)) = device.tt {
            mind::println!("[USB] EHCI {} DEVICE {}: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB {} PORT {}", self.name, device.address, hub, port);
        }
        // Pipes for the endpoints of the interfaces a class driver serves, as on xHCI; a hub's ports are polled instead.
        let mut pipes = [(0u8, 0usize); MAX_PIPES]; let mut pipe_count = 0;
        for iface in interfaces[..count].iter().filter(|i| mind::usb::served(&i.info)) {
            for endpoint in iface.info.endpoints() {
                if !(endpoint.is_bulk() || endpoint.is_interrupt()) || pipe_count == MAX_PIPES { continue; }
                let kind = if endpoint.is_bulk() { Kind::Bulk } else { Kind::Interrupt };
                let Some(qh) = self.hc.pipe(device.address, endpoint.address & 0xF, device.speed, endpoint.packet, device.tt, kind) else { break };
                pipes[pipe_count] = (endpoint.address, qh); pipe_count += 1;
            }
        }
        if let Some(d) = self.devices[index].as_mut() { d.pipes = pipes; d.pipe_count = pipe_count; d.interfaces = interfaces; d.count = count; }
        if hub && device.depth < MAX_DEPTH {
            self.control(index, 0xA0, 6, 0x2900, 0, 9).ok()?;
            let descriptor: [u8; 9] = self.hc.small(9).try_into().ok()?;
            let (ports, power) = (descriptor[2].min(15), descriptor[5] as u64 * 2);
            for port in 1..=ports { let _ = self.control(index, 0x23, 3, 8, port as u16, 0); } // SET_FEATURE PORT_POWER
            mind::time::sleep(power.clamp(20, 500) as usize);
            // The status endpoint: a bit for each port whose status changed, polled on the periodic schedule.
            let endpoint = interfaces[..count].iter().filter(|i| i.info.class == CLASS_HUB).flat_map(|i| i.info.endpoints().iter().copied()).find(|e| e.is_interrupt() && e.is_in());
            let status = endpoint.and_then(|e| {
                let qh = self.hc.pipe(device.address, e.address & 0xF, device.speed, e.packet, device.tt, Kind::Interrupt)?;
                if self.hc.arm(qh, e.packet, None) { Some(qh) } else { self.hc.drop_pipe(qh); None }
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
        for iface in 0..MAX_INTERFACES { self.stop_stream(index, iface); }
        let Some(device) = self.devices[index].take() else { return };
        for &(_, qh) in &device.pipes[..device.pipe_count] { self.hc.drop_pipe(qh); }
        if let Some(qh) = device.status { self.hc.drop_pipe(qh); }
        self.hc.drop_pipe(device.ep0);
        if device.address != 0 { self.addresses &= !(1 << device.address); }
        mind::println!("[USB] EHCI {} DEVICE {} GONE", self.name, device.address);
    }

    /// A polled endpoint of device `index` that failed is polled again for its next owner, the device's halt cleared first
    /// after a stall (000-DRV-0177): three packets lost to a neighbour's plug no longer end it until a replug.
    pub fn revive(&mut self, index: usize, address: u8) {
        let Some(qh) = self.pipe_of(index, address) else { return };
        let Some(code) = self.hc.failure(qh) else { return };
        if code == STALL { let _ = self.control(index, 0x02, 1, 0, address as u16, 0); } // CLEAR_FEATURE ENDPOINT_HALT
        let Some(revivals) = self.hc.revive(qh) else { return };
        if !revive::said(revivals - 1) { return; }
        mind::println!("[USB] EHCI {} DEVICE {} ENDPOINT {:02X}: POLLED AGAIN FOR ITS NEXT OWNER AFTER COMPLETION {} ({}), {} TIMES SO FAR", self.name, self.address_of(index), address, code,
            if code == STALL { "ITS HALT CLEARED ON THE DEVICE" } else { "ITS TOGGLE KEPT" }, revivals);
    }
    /// The queue head of a device's endpoint.
    pub fn pipe_of(&self, index: usize, address: u8) -> Option<usize> {
        let device = self.devices[index]?;
        device.pipes[..device.pipe_count].iter().find(|p| p.0 == address).map(|p| p.1)
    }
    pub fn address_of(&self, index: usize) -> u8 { self.devices[index].map_or(0, |d| d.address) }
}
