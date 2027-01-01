#![no_std]
#![no_main]
// A733's raw frame service; failed starts retain their DMA mapping until init quiesces the device.
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_IRQ, CAP_KIND_MMIO, SLOT_DEV0, SLOT_IRQ, SLOT_MEM};
use mind::dev::{cap_info, Dma, Irq, Mmio};
use mind::idl::{net, wire};
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};
use mind::network::BADGE_COUNTERS;
use mind::netring::{self, Ring};
mod rings;
mod controller;
mod line;
mod pump;
mod shared;
#[cfg(feature = "diagnostics")]
mod diagnostics;
use controller::{Bus, Controller};
use rings::{Rings, Receive, MAX_FRAME, DMA_BYTES};
use pump::{Held, HELD};
const RING_IDLE_MS: u64 = 1000;
const WAITERS: usize = 4;
const RECEIVED_CAP: usize = 9;
fn now() -> u64 { mind::time::monotonic_ns() / 1_000_000 }
struct Hardware(Mmio);
impl Bus for Hardware {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value); }
    fn now(&self) -> u64 { now() }
    fn sleep(&mut self) { mind::time::sleep(1); }
}
struct Device { controller: Controller<Hardware>, rings: Rings, pending: Pages, held: Held,
    counters: net::Counters, checked: u64, progress: u64, traffic: Option<u64> }
impl Device {
    fn probe(retained: &mut Option<Dma>) -> Result<Self, &'static str> {
        let address = controller::profile(mind::process::args_str()).map_err(|_| "UNQUALIFIED BOARD PROFILE OR MAC")?;
        if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO || cap_info(SLOT_MEM).0 != CAP_KIND_DMA { return Err("MISSING MMIO OR DMA GRANT"); }
        let regs = Mmio::map(SLOT_DEV0).map_err(|_| "MMIO MAP")?;
        if regs.len() < controller::SPAN { return Err("MMIO SPAN"); }
        let mut controller = Controller::new(Hardware(regs), address).map_err(|e| { mind::println!("[A733_GMAC] {:?}", e); "IDENTITY" })?;
        *retained = Some(Dma::map(SLOT_MEM).map_err(|_| "DMA MAP")?);
        let dma = retained.as_mut().unwrap();
        let pending = Pages::new(HELD * MAX_FRAME).ok_or("HELD FRAMES")?;
        controller.reset().map_err(|e| { mind::println!("[A733_GMAC] {:?}", e); "DMA RESET" })?;
        if dma.len() < DMA_BYTES { return Err("DMA SIZE"); }
        let physical = dma.physical(0); let len = dma.len();
        let rings = unsafe { Rings::new(dma.bytes(0, DMA_BYTES).as_mut_ptr(), len, physical) }.map_err(|_| "DMA REGION")?;
        controller.start(&rings).map_err(|e| { let _ = controller.reset(); mind::println!("[A733_GMAC] {:?}", e); "START" })?;
        mind::println!("[A733_GMAC] YT8531 CLOCK: BEFORE A012/27/0C={:04X?}; 125 MHZ, NO AUTO SLEEP, READBACK CHECKED", controller.phy_before);
        mind::println!("[A733_GMAC] GMAC210 VERSION={:08X} PHY={:08X} MAC={:012X} DMA={:#X} BYTES={} TX={} RX={}", controller::VERSION, controller::PHY_ID, controller.mac, physical, DMA_BYTES, rings::TX_SLOTS, rings::RX_SLOTS);
        if controller.speed == 0 { mind::println!("[A733_GMAC] AUTONEGOTIATING"); }
        else { mind::println!("[A733_GMAC] KEPT LINK {} MBIT/S FULL DUPLEX", controller.speed); }
        Ok(Self { controller, rings, pending, held: Held::new(), counters: net::Counters::default(), checked: 0, progress: now(), traffic: None })
    }
    fn running(&self) -> bool { self.controller.running }
    fn fail(&mut self, reason: &str) {
        let stopped = self.controller.reset();
        mind::println!("[A733_GMAC] {}: RESET={:?}; DMA RETAINED", reason, stopped);
    }
    // One pass over the card: its status as read, then cleared.
    fn service(&mut self) -> u32 {
        if !self.running() { return 0; }
        #[cfg(feature = "diagnostics")]
        diagnostics::snapshot(&mut self.controller.bus);
        if now().saturating_sub(self.checked) >= 500 {
            self.checked = now(); let old = self.controller.speed;
            match self.controller.link() {
                Ok(speed) if speed != old => { self.progress = now(); mind::println!("[A733_GMAC] LINK {} MBIT/S FULL DUPLEX (0=DOWN)", speed); }
                Ok(_) => (), Err(_) => { self.fail("PHY READ TIMEOUT"); return 0; }
            }
        }
        let status = self.controller.bus.read(0x1160);
        #[cfg(feature = "diagnostics")]
        diagnostics::observe(status);
        if status & (1 << 12) != 0 { self.fail("FATAL DMA BUS ERROR"); return status; }
        self.controller.bus.write(0x1160, status & 0xffff);
        for _ in 0..rings::TX_SLOTS {
            let Some(ok) = self.rings.reclaim() else { break; };
            self.progress = now();
            if ok { self.counters.sent = self.counters.sent.saturating_add(1); self.traffic = Some(self.progress); }
            else { self.counters.dropped = self.counters.dropped.saturating_add(1); }
        }
        let mut frame = [0; MAX_FRAME]; let mut returned = false;
        // Leave completed descriptors with the CPU until their frames can be queued.
        for _ in self.held.count()..HELD {
            match self.rings.receive(&mut frame) {
                Receive::Empty => break,
                Receive::Frame(n) if self.held.push(self.pending.as_mut_slice(), &frame[..n]) => self.counters.received = self.counters.received.saturating_add(1),
                _ => self.counters.dropped = self.counters.dropped.saturating_add(1),
            }
            returned = true;
        }
        if returned { self.controller.rx(&self.rings); self.traffic = Some(now()); }
        if self.controller.speed != 0 && self.rings.pending() != 0 && now().saturating_sub(self.progress) >= 5000 { self.fail("TX COMPLETION TIMEOUT"); }
        status
    }
    fn send(&mut self, frame: &[u8]) -> Result<(), net::Error> {
        Transmit { controller: &mut self.controller, rings: &mut self.rings, progress: &mut self.progress }.send(frame)
    }
    fn receive(&mut self, frame: &mut [u8; MAX_FRAME]) -> Result<usize, net::Error> {
        if !self.running() { return Err(net::Error::NoDevice); }
        let held = self.held.front(self.pending.as_slice()).ok_or(net::Error::Empty)?;
        let len = held.len(); frame[..len].copy_from_slice(held); self.held.pop(); Ok(len)
    }
    fn pump(&mut self, ring: &Ring) {
        if !self.running() { return; }
        let mut tx = Transmit { controller: &mut self.controller, rings: &mut self.rings, progress: &mut self.progress };
        let moved = pump::pump(&mut self.held, self.pending.as_slice(), ring, &mut tx);
        if moved.sent != 0 { self.traffic = Some(now()); }
        self.counters.dropped = self.counters.dropped.saturating_add(moved.dropped as u64);
    }
    fn info(&mut self) -> Result<net::Info, net::Error> {
        if !self.running() { return Err(net::Error::NoDevice); }
        Ok(net::Info { mac: self.controller.network_mac(), mtu: 1500, link: self.controller.speed != 0 })
    }
}
struct Transmit<'a> { controller: &'a mut Controller<Hardware>, rings: &'a mut Rings, progress: &'a mut u64 }
impl Transmit<'_> {
    fn send(&mut self, frame: &[u8]) -> Result<(), net::Error> {
        if !self.controller.running { return Err(net::Error::NoDevice); }
        if self.controller.speed == 0 { return Err(net::Error::Busy); }
        let empty = self.rings.pending() == 0;
        self.rings.send(frame).map_err(|e| if e == rings::Error::Length { net::Error::Invalid } else { net::Error::Busy })?;
        if empty { *self.progress = now(); }
        self.controller.tx(self.rings); Ok(())
    }
}
impl pump::Card for Transmit<'_> {
    fn ready(&mut self) -> bool { self.controller.running && self.controller.speed != 0 && self.rings.ready() }
    fn queue(&mut self, frame: &[u8]) -> bool { self.send(frame).is_ok() }
}

// Received frames waiting: those kept here, and one for a lent ring that holds some (205-NET-0146).
fn waiting(d: &Device, ring: &Option<(Mapping, Ring)>) -> u32 { d.held.count() as u32 + ring.as_ref().is_some_and(|(_, r)| r.receiving()) as u32 }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("a733_gmac — Orange Pi 4 Pro GMAC210 Ethernet, no offloads.\nUsage: started by init with a733-gmac210.");
    let mut retained = None;
    let mut device = match Device::probe(&mut retained) {
        Ok(d) => Some(d),
        Err(e) => { mind::println!("[A733_GMAC] INITIALIZATION REFUSED: {}; DMA MAPPING RETAINED", e); None }
    };
    // The MAC's line ends the same wait as a request (205-DRV-0196); without it the card is asked every 1 to 5 ms.
    let irq = Irq(SLOT_IRQ);
    let mut listening = device.is_some() && cap_info(SLOT_IRQ).0 == CAP_KIND_IRQ && irq.bind(Endpoint::SERVICE).is_ok();
    if let Some(d) = device.as_mut() {
        if listening { d.controller.listen(true); }
        mind::println!("[A733_GMAC] THE CARD IS READ {}", if listening { "WHEN ITS INTERRUPT COMES" } else { "EVERY 1 TO 5 MS: NO LINE" });
    }
    let (mut line, mut stream, mut rang) = (line::Line::new(), line::Stream::new(), false);
    let mut waiters: [Option<wire::Call>; WAITERS] = [const { None }; WAITERS];
    let mut scratch = [0u8; net::REQUEST_MAX];
    let mut frame = [0u8; MAX_FRAME];
    // The stack's frame ring (net.wit 1.2), the PID that lent it and when it last kicked (213-DRV-0130).
    let mut ring: Option<(Mapping, Ring)> = None;
    let (mut owner, mut kicked) = (0u64, 0u64);
    loop {
        // One pass per wake. A kick notifies us of work, it need not wait for DMA or MDIO.
        if let Some(d) = device.as_mut() {
            let received = d.counters.received;
            line.pass(d.service());
            let streams = stream.pass(now(), d.counters.received.wrapping_sub(received) as usize) && d.running();
            // Let through again only once the pass cleared what it told of: the line is a level. In a stream it stays quiet.
            if rang && !streams {
                rang = false;
                d.counters.interrupts = d.counters.interrupts.saturating_add(1);
                if !d.running() || line.rang() { let _ = irq.ack(); }
                else { listening = false; d.controller.listen(false); mind::println!("[A733_GMAC] THE LINE RANG {} TIMES FOR NOTHING: THE CARD IS READ EVERY 1 TO 5 MS", line::EMPTY_RUN); }
            }
            // A ring whose lender ended is dropped: received frames go to `receive` again.
            if ring.is_some() && !mind::process::alive(owner) { ring = None; mind::println!("[A733_GMAC] FRAME RING DROPPED: ITS CLIENT ENDED"); }
            if let Some((_, r)) = ring.as_ref().filter(|_| now().saturating_sub(kicked) < RING_IDLE_MS) { d.pump(r); }
            if waiting(d, &ring) != 0 || !d.running() {
                for waiter in &mut waiters { if let Some(call) = waiter.take() { let _ = net::reply_wait(call, if d.running() { waiting(d, &ring) } else { 0 }); } }
            }
        }
        let wait = match device.as_ref().filter(|d| d.running()) {
            Some(d) if listening => line::wait_ms(if ring.is_some() && now().saturating_sub(kicked) < RING_IDLE_MS { d.held.count() } else { 0 }, d.rings.pending(), rang),
            d => pump::poll_ms(now(), d.and_then(|d| d.traffic)),
        };
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, wait) else { continue; };
        if request.irq.is_some() { rang = true; continue; }
        let (sender, reader) = (request.sender, request.badge & BADGE_COUNTERS != 0);
        let (request, call) = match net::decode(&request, RECEIVED_CAP, &mut scratch) {
            Ok(decoded) => decoded,
            Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; }
        };
        if reader && !matches!(request, net::Request::Info | net::Request::Counters | net::Request::Offloads) {
            let _ = match request {
                net::Request::Send { .. } => net::reply_send(call, Err(net::Error::Denied)),
                net::Request::SendPartial { .. } => net::reply_send_partial(call, Err(net::Error::Denied)),
                net::Request::Receive => net::reply_receive(call, Err(net::Error::Denied)),
                net::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); net::reply_attach(call, Err(net::Error::Denied)) }
                net::Request::Kick => net::reply_kick(call, Err(net::Error::Denied)),
                _ => wire::reject(wire::Reject::Invalid),
            };
            continue;
        }
        let _ = match request {
            net::Request::Info => net::reply_info(call, device.as_mut().ok_or(net::Error::NoDevice).and_then(Device::info).as_ref().map_err(|&e| e)),
            net::Request::Counters => {
                #[cfg(feature = "diagnostics")]
                if let Some(d) = device.as_mut().filter(|d| d.running()) { diagnostics::pressure(&mut d.controller.bus); }
                net::reply_counters(call, &device.as_ref().map_or(net::Counters::default(), |d| d.counters))
            }
            net::Request::Offloads => net::reply_offloads(call, 0), // no checksum is completed: a ring's slot that asks for one is dropped
            net::Request::Send { frame } => net::reply_send(call, device.as_mut().ok_or(net::Error::NoDevice).and_then(|d| d.send(frame))),
            net::Request::SendPartial { .. } => net::reply_send_partial(call, Err(net::Error::Invalid)),
            net::Request::Receive => {
                let got = device.as_mut().ok_or(net::Error::NoDevice).and_then(|d| d.receive(&mut frame));
                net::reply_receive(call, got.map(|length| &frame[..length]))
            }
            net::Request::Attach { ring: lent } => match device.as_mut() {
                // The new ring replaces the old one, whose mapping goes with it.
                Some(_) => {
                    let result = match Mapping::new(lent) {
                        Ok(mapping) if mapping.len() >= netring::BYTES && mapping.address() % 64 == 0 => {
                            let shared = unsafe { Ring::new(mapping.as_ptr::<u8>()) };
                            ring = Some((mapping, shared)); (owner, kicked) = (sender, now());
                            mind::println!("[A733_GMAC] FRAME RING ATTACHED: {} SLOTS EACH WAY", netring::SLOTS);
                            Ok(netring::SLOTS as u32)
                        }
                        _ => Err(net::Error::Invalid),
                    };
                    net::reply_attach(call, result)
                }
                None => { let _ = mind::ipc::drop_cap(lent); net::reply_attach(call, Err(net::Error::NoDevice)) }
            },
            net::Request::Kick => match (device.as_mut(), ring.as_ref()) {
                (Some(_), Some(_)) if sender != owner => net::reply_kick(call, Err(net::Error::Denied)),
                (Some(_), Some(_)) => { kicked = now(); net::reply_kick(call, Ok(())) }
                (None, _) => net::reply_kick(call, Err(net::Error::NoDevice)),
                (Some(_), None) => net::reply_kick(call, Err(net::Error::Invalid)),
            },
            net::Request::Wait => {
                let ready = device.as_ref().filter(|d| d.running());
                if ready.is_none_or(|d| waiting(d, &ring) != 0) { net::reply_wait(call, ready.map_or(0, |d| waiting(d, &ring))) }
                else {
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
