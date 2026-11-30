#![no_std]
#![no_main]
// Ring 3 driver of the Allwinner sun8i EMAC with an external RGMII PHY (100004-DRV-0120): the Orange Pi Zero 3's EMAC0
// (allwinner,sun50i-h616-emac0) and the A64's, serving net.wit 1.3 to netstack. Its registers in SLOT_DEV0 (the node's
// page), its descriptor lists and buffers in the DMA region in SLOT_MEM (below 4 GiB, uncached where DMA is not coherent,
// 100004-KRN-0304), polled: no interrupt is bound. Its bus clock, reset, pins and EMAC clock register are init's to open.
// Arguments: the node's compatible string, `phy=N` (the PHY's MDIO address), `mode=` (the tree's phy-mode), `mac=` (the
// station address, xx:xx:xx:xx:xx:xx) and `clock=` (EMAC_EPHY_CLK_REG0 as init left it, hex), all but the first optional.
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_MMIO, SLOT_DEV0, SLOT_MEM};
use mind::dev::{cap_info, Dma, Mmio};
use mind::idl::{net, wire};
use mind::ipc::Endpoint;
use mind::network::BADGE_COUNTERS;

mod emac;
mod nic;
mod phy;
mod rings;

use emac::{Emac, Fault};
use nic::{Event, Nic, StartError, Whence};
use rings::{DMA_BYTES, MAX_FRAME};

const TAG: &str = "[SUN8I_EMAC]";
const POLL_MS: u32 = 20;
const WAITERS: usize = 4;
const RECEIVED_CAP: usize = 9;

struct Regs(Mmio);
impl emac::Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}

struct System;
impl emac::Clock for System {
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&mut self) { mind::time::sleep(1); }
}

type Card = Nic<Regs, System>;

// The arguments init passes.
struct Args<'a> { compatible: &'a str, phy: Option<u8>, mode: Option<&'a str>, mac: Option<&'a str>, clock: Option<u32> }

fn args(text: &str) -> Args<'_> {
    let mut args = Args { compatible: "", phy: None, mode: None, mac: None, clock: None };
    for word in text.split_whitespace() {
        if let Some(value) = word.strip_prefix("phy=") { args.phy = value.parse().ok().filter(|&at: &u8| at < 32); }
        else if let Some(value) = word.strip_prefix("mode=") { args.mode = Some(value); }
        else if let Some(value) = word.strip_prefix("mac=") { args.mac = Some(value); }
        else if let Some(value) = word.strip_prefix("clock=") { args.clock = u32::from_str_radix(value.trim_start_matches("0x"), 16).ok(); }
        else if word.contains(',') { args.compatible = word; }
    }
    args
}

struct Mac([u8; 6]);
impl core::fmt::Display for Mac {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let m = self.0;
        write!(f, "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", m[0], m[1], m[2], m[3], m[4], m[5])
    }
}

// A fault in words.
struct Why(Fault);
impl core::fmt::Display for Why {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 {
            Fault::Unclocked => f.write_str("ITS REGISTERS READ AS ZERO: ITS BUS CLOCK IS GATED OR ITS RESET ASSERTED (THE CCU'S EMAC_BGR_REG, INIT'S TO OPEN)"),
            Fault::Reset => write!(f, "ITS SOFT RESET DID NOT END WITHIN {} MS: A CLOCK INPUT IS MISSING (THE PHY'S RGMII RECEIVE CLOCK, OR THE PHY'S 25 MHZ REFERENCE)", emac::RESET_NS / 1_000_000),
            Fault::Mdio { phy, register } => write!(f, "AN MDIO TRANSACTION (PHY {}, REGISTER {}) DID NOT END WITHIN {} MS", phy, register, emac::MDIO_NS / 1_000_000),
            Fault::NoPhy(Some(at)) => write!(f, "NO PHY ANSWERS AT MDIO ADDRESS {}", at),
            Fault::NoPhy(None) => f.write_str("NO PHY ANSWERS AT ANY MDIO ADDRESS"),
            Fault::NoAutonegotiation(status) => write!(f, "THE PHY CANNOT AUTONEGOTIATE (BMSR {:#06x})", status),
            Fault::Stop(tx, rx) => write!(f, "ITS DMA DID NOT STOP (TX STATE {}, RX STATE {})", tx, rx),
        }
    }
}

fn probe(args: &Args) -> Option<(Card, Dma)> {
    if !emac::supported(args.compatible) {
        mind::println!("{} {} IS NO EMAC THIS DRIVER SERVES (AN INTERNAL PHY'S ARE NOT WRITTEN): NOT DRIVEN", TAG, if args.compatible.is_empty() { "NO COMPATIBLE STRING" } else { args.compatible });
        return None;
    }
    let mode = args.mode.unwrap_or("rgmii");
    if emac::mode(mode).is_none() { mind::println!("{} PHY-MODE {} IS NO RGMII MODE: NOT DRIVEN", TAG, mode); return None; }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); return None; }
    if cap_info(SLOT_MEM).0 != CAP_KIND_DMA { mind::println!("{} NO DMA REGION IN SLOT_MEM", TAG); return None; }
    let registers = Mmio::map(SLOT_DEV0).ok()?;
    if registers.len() < emac::SPAN { mind::println!("{} ITS REGISTERS ARE {} BYTES, FEWER THAN THE {} IT USES", TAG, registers.len(), emac::SPAN); return None; }
    if let Some(clock) = args.clock.filter(|&value| !emac::syscon_is_rgmii(value)) {
        mind::println!("{} THE EMAC CLOCK REGISTER IS {:#010x}: NOT RGMII TO AN EXTERNAL PHY ON THE INTERNAL TRANSMIT CLOCK, SO FRAMES MAY NOT PASS", TAG, clock);
    }
    let mut emac = Emac::new(Regs(registers), System);
    let Some((mac, whence)) = nic::choose_mac(args.mac, emac.left_address()) else {
        mind::println!("{} MAC {} IN ITS ARGUMENT IS NO STATION ADDRESS: NOT DRIVEN", TAG, args.mac.unwrap_or(""));
        return None;
    };
    let mut dma = Dma::map(SLOT_MEM).ok()?;
    if dma.len() < DMA_BYTES { mind::println!("{} ITS DMA REGION IS {} BYTES, FEWER THAN THE {} ITS RINGS TAKE", TAG, dma.len(), DMA_BYTES); return None; }
    let (length, physical) = (dma.len(), dma.physical(0));
    let base = dma.bytes(0, DMA_BYTES).as_mut_ptr();
    // The region stays mapped in the Dma returned with the card, for as long as the driver runs.
    match unsafe { Nic::start(emac, mac, args.phy, base, length, physical) } {
        Ok(card) => {
            mind::println!("{} {}: MAC {} ({}), PHY {} ID {:#010x} ({}), PHY-MODE {}, {}; RINGS {} TX AND {} RX AT {:#x}; POLLED; AUTONEGOTIATING",
                TAG, args.compatible, Mac(mac), match whence { Whence::Argument => "FROM ITS ARGUMENT", Whence::Left => "LEFT IN ADDR0", Whence::Fixed => "FIXED, THE SAME ON EVERY BOARD GIVEN NONE" },
                card.phy_at, card.phy.id, if args.phy.is_some() { "ITS ARGUMENT" } else { "FOUND" }, mode,
                if card.phy.gigabit { "1000BASE-T ADVERTISED" } else { "NO 1000BASE-T" }, rings::TX_SLOTS, rings::RX_SLOTS, physical);
            Some((card, dma))
        }
        Err(StartError::Fault(fault)) => { mind::println!("{} INITIALIZATION FAILED: {}", TAG, Why(fault)); None }
        Err(StartError::Region(error)) => { mind::println!("{} ITS DMA REGION AT {:#x} IS REFUSED: {:?} (THE EMAC TAKES 32-BIT ADDRESSES)", TAG, physical, error); None }
    }
}

fn say(event: Event) {
    match event {
        Event::Link(Some(link)) => mind::println!("{} LINK UP: {} MBIT/S {} DUPLEX", TAG, link.speed.mbit(), if link.full { "FULL" } else { "HALF" }),
        Event::Link(None) => mind::println!("{} LINK DOWN", TAG),
        Event::LinkUnread(fault) => mind::println!("{} THE LINK COULD NOT BE READ: {}; THE LAST STATE KEPT", TAG, Why(fault)),
        Event::TxStalled { queued, tx_state, rx_state, descriptor } =>
            mind::println!("{} NO FRAME SENT FOR {} S WITH {} QUEUED: TX DMA STATE {}, RX {}, ITS DESCRIPTOR {:#x}", TAG, nic::TX_WATCHDOG_NS / 1_000_000_000, queued, tx_state, rx_state, descriptor),
        Event::Stopped(Ok(())) => mind::println!("{} STOPPED: BOTH DMAS STOPPED, THE REGION RETAINED", TAG),
        Event::Stopped(Err(fault)) => mind::println!("{} STOPPED: {}; THE REGION RETAINED", TAG, Why(fault)),
    }
}

fn reply_error(error: nic::Error) -> net::Error {
    match error { nic::Error::NoDevice => net::Error::NoDevice, nic::Error::Busy => net::Error::Busy, nic::Error::Empty => net::Error::Empty, nic::Error::Invalid => net::Error::Invalid }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sun8i_emac — driver of the Allwinner sun8i Gigabit Ethernet (EMAC) with an RGMII PHY, serving net.wit to netstack.\nUsage: started by init with the node's compatible string, phy=N, mode=, mac= and clock=.");
    let args = args(mind::process::args_str());
    let mut held = probe(&args);
    if held.is_none() { mind::println!("{} NO DEVICE: EVERY REQUEST IS ANSWERED NO-DEVICE", TAG); }
    let mut waiters: [Option<wire::Call>; WAITERS] = [const { None }; WAITERS];
    let mut scratch = [0u8; net::REQUEST_MAX];
    let mut frame = [0u8; MAX_FRAME];
    loop {
        let received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, POLL_MS);
        let mut card = held.as_mut().map(|(card, _)| card);
        if let Some(c) = card.as_mut() {
            c.service(say);
            if c.waiting() || !c.running() {
                for waiter in &mut waiters { if let Some(call) = waiter.take() { let _ = net::reply_wait(call, c.waiting() as u32); } }
            }
        }
        let Ok(request) = received else { continue; };
        if request.irq.is_some() { continue; }
        let reader = request.badge & BADGE_COUNTERS != 0;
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
        let running = card.as_ref().filter(|c| c.running());
        let _ = match request {
            net::Request::Info => net::reply_info(call, running.map(|c| net::Info { mac: emac::as_u64(&c.mac), mtu: 1500, link: c.link.is_some() }).ok_or(net::Error::NoDevice).as_ref().map_err(|&e| e)),
            net::Request::Counters => net::reply_counters(call, &card.as_ref().map_or(net::Counters::default(), |c| net::Counters { sent: c.stats.sent, received: c.stats.received, dropped: c.stats.dropped, interrupts: 0 })),
            net::Request::Offloads => net::reply_offloads(call, 0),
            net::Request::Send { frame } => net::reply_send(call, card.as_mut().ok_or(nic::Error::NoDevice).and_then(|c| c.send(frame)).map_err(reply_error)),
            net::Request::SendPartial { .. } => net::reply_send_partial(call, Err(net::Error::Invalid)),
            net::Request::Receive => {
                let got = card.as_mut().ok_or(nic::Error::NoDevice).and_then(|c| c.receive(&mut frame)).map_err(reply_error);
                net::reply_receive(call, got.map(|length| &frame[..length]))
            }
            // No shared frame ring (net 1.2): netstack goes on with a call a frame.
            net::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); net::reply_attach(call, Err(net::Error::Invalid)) }
            net::Request::Kick => net::reply_kick(call, Err(net::Error::Invalid)),
            net::Request::Wait => {
                if running.is_none() || running.is_some_and(|c| c.waiting()) { net::reply_wait(call, running.is_some_and(|c| c.waiting()) as u32) }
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
