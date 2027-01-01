#![no_std]
#![no_main]
// Ring 3 VirtIO network driver: the modern interface (configuration structures in a memory BAR, MSI-X, or the legacy
// line when MSI-X cannot be used) or, with the `legacy` feature, the legacy one (legacy.rs); a receive and a transmit
// virtqueue and frame buffers in its own DMA region. Serves idl/net.wit; holds nothing but its device (Appendix B.6:
// the driver neither parses nor routes frames).
use core::sync::atomic::{fence, Ordering};
use mind::abi::{BootInfo, CAP_KIND_IRQ, CAP_KIND_MMIO, CAP_KIND_PORTS, SLOT_DEV0, SLOT_IRQ, SLOT_MEM};
use mind::dev::{cap_info, Dma, Irq, Mmio};
use mind::virtio::{Layout, Modern, NO_VECTOR};

// LEGACY: the legacy VirtIO interface (cargo feature `legacy`, docs/legacy.md).
#[cfg(feature = "legacy")]
mod legacy;
use mind::idl::{net, wire};
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};
use mind::netring::{self, Ring};
use mind::network::BADGE_COUNTERS;

const F_CSUM: u32 = 1 << 0; const F_MAC: u32 = 1 << 5; const F_STATUS: u32 = 1 << 16;
const HDR_NEEDS_CSUM: u8 = 1; // virtio_net_hdr flags: the device completes the checksum (issue 106)
const DESC_WRITE: u16 = 2;
const RX: usize = 0; const TX: usize = 1;
// DMA layout: the two virtqueues in the first 64 KiB (up to 1024 entries each), then receive and transmit buffers.
const QUEUES_BYTES: usize = 64 * 1024; const BUFFER: usize = 2048; const RX_BUFFERS: usize = 32; const TX_BUFFERS: usize = 16;
const HEADER_MODERN: usize = 12; // VERSION_1 always carries num_buffers
const QUEUE_MAX: u16 = 256;
const FRAME_MAX: usize = 1514;
const PENDING: usize = 16; // received frames kept until a client takes them
const WAITERS: usize = 4;
const RECEIVED_CAP: usize = 9;
const POLL_MS: u32 = 20; // rings are also checked without an interrupt (a shared or lost line)
const RING_IDLE_MS: u64 = 1000; // a shared ring without a kick for this long is no longer served (its client is gone)

const fn align(value: usize) -> usize { (value + 4095) & !4095 }

// One split virtqueue: descriptor table, available ring, used ring (legacy layout, 4 KiB alignment).
struct Queue { size: usize, base: usize, avail: usize, used: usize, last_used: u16 }

impl Queue {
    fn new(size: usize, base: usize) -> Self {
        let avail = base + 16 * size;
        Self { size, base, avail, used: base + align(16 * size + 6 + 2 * size), last_used: 0 }
    }
    fn bytes(size: usize) -> usize { align(16 * size + 6 + 2 * size) + align(6 + 8 * size) }
}

// How the device is reached: legacy I/O registers, or the modern structures (notification offsets per queue).
enum Transport {
    #[cfg(feature = "legacy")]
    Legacy(legacy::Legacy), // LEGACY:
    Modern { modern: Modern, notify: [usize; 2], msix: bool },
}

struct Device {
    transport: Transport, header: usize, dma: Dma, memory: *mut u8, queues: [Queue; 2], mac: u64, features: u32,
    tx_free: [bool; TX_BUFFERS], pending: Pages, lengths: [usize; PENDING], head: usize, count: usize, // pending: PENDING frames in own heap
    counters: net::Counters,
}

impl Device {
    fn read8(&self, at: usize) -> u8 { unsafe { core::ptr::read_volatile(self.memory.add(at)) } }
    fn read16(&self, at: usize) -> u16 { unsafe { core::ptr::read_volatile(self.memory.add(at).cast::<u16>()) } }
    fn read32(&self, at: usize) -> u32 { unsafe { core::ptr::read_volatile(self.memory.add(at).cast::<u32>()) } }
    fn write16(&self, at: usize, value: u16) { unsafe { core::ptr::write_volatile(self.memory.add(at).cast::<u16>(), value) } }
    fn write32(&self, at: usize, value: u32) { unsafe { core::ptr::write_volatile(self.memory.add(at).cast::<u32>(), value) } }
    fn write64(&self, at: usize, value: u64) { unsafe { core::ptr::write_volatile(self.memory.add(at).cast::<u64>(), value) } }

    fn probe() -> Option<Self> {
        let mut dma = Dma::map(SLOT_MEM).ok()?;
        if dma.len() < QUEUES_BYTES + (RX_BUFFERS + TX_BUFFERS) * BUFFER { return None; }
        let memory = dma.bytes(0, 1).as_mut_ptr();
        let (transport, queues, mac, features) = match cap_info(SLOT_DEV0).0 {
            CAP_KIND_MMIO => Self::modern(&dma)?,
            #[cfg(feature = "legacy")]
            CAP_KIND_PORTS => { let (l, queues, mac, features) = legacy::Legacy::setup(&dma)?; (Transport::Legacy(l), queues, mac, features) } // LEGACY:
            #[cfg(not(feature = "legacy"))]
            CAP_KIND_PORTS => { mind::println!("[VIRTIO_NET] LEGACY INTERFACE ONLY: NOT SUPPORTED IN THIS BUILD"); return None; }
            _ => return None,
        };
        let header = match &transport {
            #[cfg(feature = "legacy")]
            Transport::Legacy(_) => legacy::HEADER,
            Transport::Modern { .. } => HEADER_MODERN,
        };
        let pending = Pages::new(PENDING * FRAME_MAX)?;
        let device = Self { transport, header, dma, memory, queues, mac, features, tx_free: [true; TX_BUFFERS], pending,
                            lengths: [0; PENDING], head: 0, count: 0, counters: net::Counters::default() };
        for id in 0..RX_BUFFERS { device.offer_rx(id as u16); }
        match &device.transport {
            #[cfg(feature = "legacy")]
            Transport::Legacy(l) => l.ready(),
            Transport::Modern { modern, .. } => modern.ready(),
        }
        device.notify(RX);
        Some(device)
    }

    // Modern interface: VERSION_1, queues of our size at three addresses each, MSI-X entry 0 for both queues and
    // configuration changes if the device takes it (init granted the vector), else the legacy line.
    fn modern(dma: &Dma) -> Option<(Transport, [Queue; 2], u64, u32)> {
        let layout = Layout::read(SLOT_DEV0)?;
        layout.single_bar()?;
        let modern = Modern { bar: Mmio::map(SLOT_DEV0).ok()?, layout };
        let features = modern.negotiate((F_CSUM | F_MAC | F_STATUS) as u64)? as u32;
        // init grants an MSI-X vector as a line above 15 (the device accepts vector numbers even with MSI-X off).
        let (kind, line, _) = cap_info(SLOT_IRQ);
        let mut msix = kind == CAP_KIND_IRQ && line >= 16;
        modern.set16(mind::virtio::MSIX_CONFIG, if msix { 0 } else { NO_VECTOR });
        if msix && modern.common16(mind::virtio::MSIX_CONFIG) != 0 { msix = false; modern.set16(mind::virtio::MSIX_CONFIG, NO_VECTOR); }
        let (mut queues, mut notify, mut base) = ([Queue::new(0, 0), Queue::new(0, 0)], [0usize; 2], 0);
        for index in 0..2 {
            modern.set16(mind::virtio::QUEUE_SELECT, index as u16);
            let size = modern.common16(mind::virtio::QUEUE_SIZE).min(QUEUE_MAX) as usize;
            if size < RX_BUFFERS || base + Queue::bytes(size) > QUEUES_BYTES { return None; }
            let queue = Queue::new(size, base);
            let addresses = (dma.physical(queue.base), dma.physical(queue.avail), dma.physical(queue.used));
            let set = |vector| modern.queue(index as u16, size as u16, addresses.0, addresses.1, addresses.2, vector);
            let (_, at) = match set(if msix { 0 } else { NO_VECTOR }) { Some(done) => done, None if msix => { msix = false; set(NO_VECTOR)? } None => return None };
            queues[index] = queue; notify[index] = at; base += Queue::bytes(size);
        }
        let mac = if features & F_MAC != 0 { (0..6).fold(0u64, |mac, i| mac << 8 | modern.device8(i) as u64) } else { 0 };
        Some((Transport::Modern { modern, notify, msix }, queues, mac, features))
    }

    fn rx_buffer(&self, id: usize) -> usize { QUEUES_BYTES + id * BUFFER }
    fn tx_buffer(&self, id: usize) -> usize { QUEUES_BYTES + (RX_BUFFERS + id) * BUFFER }

    // Puts descriptor `id` (pointing at `offset`, `len` bytes) on the available ring of queue `q`.
    fn offer(&self, q: usize, id: u16, offset: usize, len: usize, flags: u16) {
        let queue = &self.queues[q];
        let (desc, index) = (queue.base + 16 * id as usize, self.read16(queue.avail + 2));
        self.write64(desc, self.dma.physical(offset)); self.write32(desc + 8, len as u32); self.write16(desc + 12, flags); self.write16(desc + 14, 0);
        self.write16(queue.avail + 4 + 2 * (index as usize % queue.size), id);
        fence(Ordering::SeqCst); // the descriptor and ring entry are visible before the index moves
        self.write16(queue.avail + 2, index.wrapping_add(1));
        fence(Ordering::SeqCst);
    }
    fn offer_rx(&self, id: u16) { self.offer(RX, id, self.rx_buffer(id as usize), BUFFER, DESC_WRITE); }
    fn notify(&self, q: usize) {
        match &self.transport {
            #[cfg(feature = "legacy")]
            Transport::Legacy(l) => l.notify(q),
            Transport::Modern { modern, notify, .. } => modern.notify(notify[q], q as u16),
        }
    }
    // Acknowledges a legacy-line interrupt (reading the ISR); MSI-X messages need no acknowledgement.
    fn acknowledge(&self) {
        match &self.transport {
            #[cfg(feature = "legacy")]
            Transport::Legacy(l) => l.acknowledge(),
            Transport::Modern { modern, msix: false, .. } => { let _ = modern.isr(); }
            _ => {}
        }
    }
    fn mode(&self) -> &'static str {
        match &self.transport {
            #[cfg(feature = "legacy")]
            Transport::Legacy(_) => "LEGACY INTX",
            Transport::Modern { msix: true, .. } => "MODERN MSI-X",
            Transport::Modern { .. } => "MODERN INTX",
        }
    }

    // Takes finished receive buffers into the pending frames and gives them back to the device; frees sent buffers.
    fn service(&mut self) {
        let (used, size, mut last) = { let queue = &self.queues[RX]; (queue.used, queue.size, queue.last_used) };
        let mut returned = false;
        while last != self.read16(used + 2) {
            fence(Ordering::SeqCst);
            let entry = used + 4 + 8 * (last as usize % size);
            let (id, len) = (self.read32(entry) as usize, self.read32(entry + 4) as usize);
            if id < RX_BUFFERS {
                let frame = len.saturating_sub(self.header).min(FRAME_MAX);
                if self.count == PENDING || frame < 14 { self.counters.dropped += 1; } else {
                    let slot = (self.head + self.count) % PENDING;
                    let start = self.rx_buffer(id) + self.header;
                    for i in 0..frame { let byte = self.read8(start + i); self.pending.as_mut_slice()[slot * FRAME_MAX + i] = byte; }
                    self.lengths[slot] = frame; self.count += 1; self.counters.received += 1;
                }
                self.offer_rx(id as u16); returned = true;
            }
            last = last.wrapping_add(1);
        }
        self.queues[RX].last_used = last;
        if returned { self.notify(RX); }
        let (used, size, mut last) = { let queue = &self.queues[TX]; (queue.used, queue.size, queue.last_used) };
        while last != self.read16(used + 2) {
            fence(Ordering::SeqCst);
            let id = self.read32(used + 4 + 8 * (last as usize % size)) as usize;
            if id < TX_BUFFERS { self.tx_free[id] = true; }
            last = last.wrapping_add(1);
        }
        self.queues[TX].last_used = last;
    }

    // Moves frames through the shared ring (net.wit 1.2): received frames waiting here into its receive ring, frames
    // the stack queued into the device's transmit queue while it has room.
    fn pump(&mut self, ring: &Ring) {
        while self.count > 0 {
            let slot = self.head;
            if !ring.deliver(&self.pending.as_slice()[slot * FRAME_MAX..slot * FRAME_MAX + self.lengths[slot]]) { break; }
            self.head = (self.head + 1) % PENDING; self.count -= 1;
        }
        let mut frame = [0u8; FRAME_MAX];
        while self.tx_free.iter().any(|&free| free) {
            let Some(sent) = ring.take_sent(&mut frame) else { break };
            let partial = (sent.start != 0 || sent.offset != 0).then_some((sent.start, sent.offset));
            if sent.len == 0 || self.send(&frame[..sent.len], partial).is_err() { self.counters.dropped += 1; }
        }
    }

    // `partial`: (start, offset) of a checksum the device completes (only with F_CSUM).
    fn send(&mut self, frame: &[u8], partial: Option<(u16, u16)>) -> Result<(), net::Error> {
        if frame.len() < 14 || frame.len() > FRAME_MAX { return Err(net::Error::Invalid); }
        if let Some((start, offset)) = partial {
            if self.features & F_CSUM == 0 || start as usize + offset as usize + 2 > frame.len() { return Err(net::Error::Invalid); }
        }
        self.service();
        let id = self.tx_free.iter().position(|&free| free).ok_or(net::Error::Busy)?;
        self.tx_free[id] = false;
        let at = self.tx_buffer(id);
        let mut header = [0u8; HEADER_MODERN];
        if let Some((start, offset)) = partial {
            header[0] = HDR_NEEDS_CSUM; header[6..8].copy_from_slice(&start.to_le_bytes()); header[8..10].copy_from_slice(&offset.to_le_bytes());
        }
        for (i, &byte) in header[..self.header].iter().enumerate() { unsafe { core::ptr::write_volatile(self.memory.add(at + i), byte) } }
        for (i, &byte) in frame.iter().enumerate() { unsafe { core::ptr::write_volatile(self.memory.add(at + self.header + i), byte) } }
        self.offer(TX, id as u16, at, self.header + frame.len(), 0);
        self.notify(TX);
        self.counters.sent += 1;
        Ok(())
    }

    fn receive(&mut self) -> Option<&[u8]> {
        self.service();
        if self.count == 0 { return None; }
        let slot = self.head;
        self.head = (self.head + 1) % PENDING; self.count -= 1;
        Some(&self.pending.as_slice()[slot * FRAME_MAX..slot * FRAME_MAX + self.lengths[slot]])
    }

    fn link(&self) -> bool {
        self.features & F_STATUS == 0 || match &self.transport {
            #[cfg(feature = "legacy")]
            Transport::Legacy(l) => l.link(),
            Transport::Modern { modern, .. } => modern.device16(6) & 1 != 0,
        }
    }
    fn info(&self) -> net::Info { net::Info { mac: self.mac, mtu: (FRAME_MAX - 14) as u16, link: self.link() } }
}

fn mac_text(mac: u64) -> [u8; 17] {
    let mut text = [b':'; 17];
    for i in 0..6 {
        let byte = (mac >> (40 - 8 * i)) as u8;
        text[i * 3] = b"0123456789ABCDEF"[(byte >> 4) as usize]; text[i * 3 + 1] = b"0123456789ABCDEF"[(byte & 15) as usize];
    }
    text
}

// Received frames waiting: those kept here, and one for a lent ring that holds some.
fn waiting(d: &Device, ring: &Option<(Mapping, Ring)>) -> u32 { d.count as u32 + ring.as_ref().is_some_and(|(_, r)| r.receiving()) as u32 }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let mut device = Device::probe();
    let irq = Irq(SLOT_IRQ);
    let mut waiters: [Option<wire::Call>; WAITERS] = [const { None }; WAITERS];
    let mut scratch = [0u8; net::REQUEST_MAX];
    let mut frame = [0u8; FRAME_MAX];
    // The stack's shared frame ring, the PID that lent it and when it last kicked (net.wit 1.2).
    let mut ring: Option<(Mapping, Ring)> = None;
    let mut owner = 0u64;
    let mut kicked = 0u64;
    match &device {
        Some(d) => {
            let _ = irq.bind(Endpoint::SERVICE);
            mind::println!("[VIRTIO_NET] MAC={} LINK={} QUEUES={}/{} {}", core::str::from_utf8(&mac_text(d.mac)).unwrap_or("?"),
                           if d.link() { "UP" } else { "DOWN" }, d.queues[RX].size, d.queues[TX].size, d.mode());
        }
        None => mind::println!("[VIRTIO_NET] NO DEVICE"),
    }
    loop {
        // Clients parked in `wait` are answered once a frame is waiting, here or in the stack's ring (205-NET-0146).
        if let Some(waiting) = device.as_ref().map(|d| waiting(d, &ring)).filter(|&n| n > 0) {
            for waiter in waiters.iter_mut() { if let Some(call) = waiter.take() { let _ = net::reply_wait(call, waiting); } }
        }
        let received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, POLL_MS);
        if let Some(d) = device.as_mut() {
            if matches!(&received, Ok(request) if request.irq.is_some()) {
                d.acknowledge();
                d.counters.interrupts += 1;
                let _ = irq.ack();
            }
            d.service();
            let now = mind::time::uptime_ms() as u64;
            // A ring whose lender ended is dropped at once: received frames go to `receive` again (the shell's ARP).
            if ring.is_some() && !mind::process::alive(owner) { ring = None; mind::println!("[VIRTIO_NET] FRAME RING DROPPED: ITS CLIENT ENDED"); }
            if let Some((_, r)) = ring.as_ref().filter(|_| now - kicked < RING_IDLE_MS) { d.pump(r); }
        }
        let Ok(request) = received else { continue };
        if request.irq.is_some() { continue; }
        let (sender, reader) = (request.sender, request.badge & BADGE_COUNTERS != 0);
        let (request, call) = match net::decode(&request, RECEIVED_CAP, &mut scratch) { Ok(decoded) => decoded, Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; } };
        // A client that only reads the card (net.wit 1.3): its other calls are refused, a ring it lends dropped unused.
        if reader && !matches!(request, net::Request::Info | net::Request::Counters | net::Request::Offloads) {
            let _ = match request {
                net::Request::Send { .. } => net::reply_send(call, Err(net::Error::Denied)),
                net::Request::SendPartial { .. } => net::reply_send_partial(call, Err(net::Error::Denied)),
                net::Request::Receive => net::reply_receive(call, Err(net::Error::Denied)),
                net::Request::Attach { ring: lent } => { let _ = mind::ipc::drop_cap(lent); net::reply_attach(call, Err(net::Error::Denied)) }
                net::Request::Kick => net::reply_kick(call, Err(net::Error::Denied)),
                _ => wire::reject(wire::Reject::Invalid),
            };
            continue;
        }
        let _ = match (request, device.as_mut()) {
            (net::Request::Counters, d) => net::reply_counters(call, &d.map_or(net::Counters::default(), |d| d.counters)),
            (net::Request::Info, None) => net::reply_info(call, Err(net::Error::NoDevice)),
            (net::Request::Send { .. }, None) => net::reply_send(call, Err(net::Error::NoDevice)),
            (net::Request::Receive, None) => net::reply_receive(call, Err(net::Error::NoDevice)),
            (net::Request::Wait, None) => net::reply_wait(call, 0),
            (net::Request::Info, Some(d)) => net::reply_info(call, Ok(&d.info())),
            (net::Request::Send { frame: data }, Some(d)) => net::reply_send(call, d.send(data, None)),
            (net::Request::SendPartial { frame: data, start, offset }, Some(d)) => net::reply_send_partial(call, d.send(data, Some((start, offset)))),
            (net::Request::Attach { ring: lent }, Some(d)) => {
                // The new ring replaces the old one (whose mapping goes with it).
                let result = match Mapping::new(lent) {
                    Ok(mapping) if mapping.len() >= netring::BYTES && mapping.address() % 64 == 0 => {
                        let shared = unsafe { Ring::new(mapping.as_ptr::<u8>()) };
                        ring = Some((mapping, shared)); kicked = mind::time::uptime_ms() as u64; owner = sender;
                        mind::println!("[VIRTIO_NET] FRAME RING ATTACHED: {} SLOTS EACH WAY", netring::SLOTS);
                        Ok(netring::SLOTS as u32)
                    }
                    _ => Err(net::Error::Invalid),
                };
                if let Some((_, r)) = ring.as_ref() { d.pump(r); }
                // Test only (000-NET-0036): the answer comes after the stack's deadline, the ring already mapped.
                #[cfg(feature = "late-attach")]
                mind::time::sleep(400);
                net::reply_attach(call, result)
            }
            (net::Request::Kick, Some(d)) => match ring.as_ref() {
                Some((_, r)) => { kicked = mind::time::uptime_ms() as u64; d.service(); d.pump(r); net::reply_kick(call, Ok(())) }
                None => net::reply_kick(call, Err(net::Error::Invalid)),
            },
            (net::Request::Attach { .. }, None) => net::reply_attach(call, Err(net::Error::NoDevice)),
            (net::Request::Kick, None) => net::reply_kick(call, Err(net::Error::NoDevice)),
            (net::Request::Offloads, d) => net::reply_offloads(call, d.map_or(0, |d| (d.features & F_CSUM != 0) as u32)),
            (net::Request::SendPartial { .. }, None) => net::reply_send_partial(call, Err(net::Error::NoDevice)),
            (net::Request::Receive, Some(d)) => {
                let got = d.receive().map(|data| { frame[..data.len()].copy_from_slice(data); data.len() });
                net::reply_receive(call, got.map(|len| &frame[..len]).ok_or(net::Error::Empty))
            }
            (net::Request::Wait, Some(d)) => {
                if waiting(d, &ring) > 0 { net::reply_wait(call, waiting(d, &ring)) } else {
                    let mut call = call;
                    match (waiters.iter().position(Option::is_none), call.defer()) {
                        (Some(index), Ok(())) => { waiters[index] = Some(call); Ok(()) }
                        _ => net::reply_wait(call, 0),
                    }
                }
            }
        };
    }
}
