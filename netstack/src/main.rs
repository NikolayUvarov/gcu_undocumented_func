#![no_std]
#![no_main]
// Network stack: IPv4 with DHCP (static QEMU fallback), ARP, ICMP echo, a DNS resolver, UDP and TCP (smoltcp) over the
// network card drivers' frames. Serves idl/socket.wit 2.15. Holds clients of up to CARDS card drivers (slots 2 and 3,
// and the Wi-Fi station `wlan` in slot 4) and nothing of the devices themselves (Appendix B.6: packet and flow
// endpoints with quotas, no power over the device); each card is an interface of its own (issue 105) and a flow goes
// out through the one its route names. What each client may reach comes from the badge of its capability (policy.rs,
// MC-11.6). The policy takes cards out of use and puts them back (socket.wit 2.11, 550-NET-0062). 127.0.0.0/8 is an
// interface of the stack's own, for TCP between programs under the same grants (socket.wit 2.14, 104000-NET-0122).
extern crate alloc;

mod dns;
mod first;
mod listen;
mod name;
mod policy;
mod poll;
mod questions;
mod repeats;
mod sends;
mod stream;
mod turn;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_DEV0, SLOT_DEV1, SLOT_LOADER};
use mind::deadline::Deadline;
use mind::held_wait::HeldWaits;
use mind::idl::codec::List;
use mind::idl::{net, socket, wire};
use mind::ipc::{self, Endpoint};
use mind::mem::Pages;
use mind::netring::{self, Ring};
use listen::Listener;
use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{Device, DeviceCapabilities, Loopback, Medium};
use smoltcp::socket::{dhcpv4, icmp, tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpAddress, IpCidr, IpEndpoint, Ipv4Address, Ipv4Cidr};
use policy::{Access, Policy};
use sends::{Fate, Tally};
use mind::network::{boot_badge, BoundRefusal, BADGE_OPERATOR, SOCKETS_TOTAL, SOCKET_BOUNDS};
use socket::{Error, Protocol};

const RECEIVED: usize = 9;
const FRAME_MAX: usize = 1514;
const SOCKETS: usize = SOCKETS_TOTAL; // all clients together, with SOCKETS_BOOT_RESERVE kept for boot services (264-NET-0118)
const CLOSING_MAX: usize = 16; // closing TCP sockets kept before the oldest is aborted, staying inside the 16 MiB quota
// A listening socket receives into 8 KiB: up to 32 of them wait for a peer, and it keeps its buffers once connected.
const TCP_LISTEN: usize = 8192;
// A connection a client opens receives into 128 KiB, a window scaled past 64 KiB: 8 KiB a round trip held the DEXP's downloads
// to about 54 KB/s (801-NET-0088), and the Ryzen's sender waited on a 19 to 65 KB window a third of the time (801-NET-0092).
const TCP_RECEIVE: usize = 128 * 1024;
// A closed connection that received this much says how fast, and how often its client found the queue full (801-NET-0092).
const SUMMED: u64 = 1 << 20;
// A client that reads and gets nothing for this long has its connection named in the log, once (801-NET-0088).
const STALL_MS: u64 = 5000;
const UDP_PACKETS: usize = 8;
const UDP_BUFFER: usize = 8192;
const POLL_MS: u32 = 10;
const DISCOVER_AGAIN: smoltcp::time::Duration = smoltcp::time::Duration::from_secs(4); // RFC 2131, 4.1; smoltcp's own is 10 s (550-NET-0147)
const FALLBACK_MS: u64 = 3000; // without a DHCP lease by then: QEMU user networking's static setup
const HOLD_MS: u64 = 30_000; // a lease held through a link down this long at most, while its connections wait (801-NET-0089)
// QEMU's own MAC prefix (52:54:00), its default for a card: that setup is for such a card alone, never a real one on a real
// network (000-NET-0054: the Ryzen's RTL8168 showed 10.0.2.15 for 11 s before its lease).
const QEMU_OUI: u64 = 0x52_54_00;
const ICMP_IDENT: u16 = 0x4D49;
const PINGS: usize = 16; // echo requests waiting for their replies, all clients together
const ECHO_MAX: u16 = 1472; // an echo's data bytes: one frame on a 1500-byte MTU (socket.wit 2.6)
const EPHEMERAL: u16 = 49152;
// The first local port of this start, any of them (RFC 6056): a stack started anew that began at the same one met the
// peers' ends of the connections its predecessor left, and its first connections waited out their time.
fn first_port() -> u16 { EPHEMERAL + (mind::random::u64().unwrap_or_else(mind::time::rdtsc) % (u16::MAX - EPHEMERAL) as u64) as u16 }
const SLOT_STATION: usize = 4; // the Wi-Fi station's client when one runs (550-NET-0018, 550-KRN-0097)
const CARDS: usize = 3; // SLOT_DEV0, SLOT_DEV1 (one virtio_net instance per card) and the station, which answers once joined
const DRIVERS: [usize; CARDS] = [SLOT_DEV0, SLOT_DEV1, SLOT_STATION];
const KINDS: [socket::CardKind; CARDS] = [socket::CardKind::Wired, socket::CardKind::Wired, socket::CardKind::Wireless];
const NO_CARD: u8 = 255; // socket.wit 2.5 `prefer`: no preferred card
const LOOP: usize = CARDS; // a socket's `link` on loopback, and the card its `sockets` entry names (socket.wit 2.14)

// Transmit checksum offload (issue 106, socket.wit `offload`): off until the operator turns it on; the benchmark
// (docs/profile/network.md) showed no gain worth trusting the device with it by default.
static OFFLOAD: AtomicBool = AtomicBool::new(false);

// The same whole-ms clock as Turn charges, including a failed or late card call.
static IPC_MS: [AtomicU64; CARDS] = [const { AtomicU64::new(0) }; CARDS];
// The longest of them since the last minute's line.
static LONGEST_MS: [AtomicU64; CARDS] = [const { AtomicU64::new(0) }; CARDS];

#[derive(Clone, Copy)]
struct CardDeadline { index: usize, deadline: Deadline }
impl CardDeadline {
    // No call is begun with less time than a card may take to answer: one given up on is a frame lost, and TCP is silent for a second after it.
    fn remaining(self, now: u64) -> Option<u32> { self.deadline.remaining(now).filter(|left| *left >= turn::CALL_MS) }
    fn call<T>(self, f: impl FnOnce() -> mind::sys::Result<T>) -> mind::sys::Result<T> {
        let start = now_ms();
        let value = self.deadline.call(f);
        let took = now_ms().saturating_sub(start);
        IPC_MS[self.index].fetch_add(took, Ordering::Relaxed);
        LONGEST_MS[self.index].fetch_max(took, Ordering::Relaxed);
        value
    }
}

// Frames handed to each card, by what became of them, and frames received.
static SENDS: [sends::Counts; CARDS] = [sends::Counts::NEW; CARDS];
static RECEIVED_FRAMES: [AtomicU64; CARDS] = [const { AtomicU64::new(0) }; CARDS];

// TCP segments a card was handed again, and the milliseconds their connections had sent nothing before (000-NET-0140).
static AGAIN: [[AtomicU64; 2]; CARDS] = [const { [const { AtomicU64::new(0) }; 2] }; CARDS];

// For each TCP connection, the segments handed to a card, those with data and those it refused, the peer's last window
// field (before its scale) and when (801-NET-0093), and what was sent again (000-NET-0140): a send that stops says which
// side holds it. `flow`: the peer's address and port and ours; 0: free.
struct Seen { flow: AtomicU64, segments: AtomicU64, data: AtomicU64, refused: AtomicU64, window: AtomicU32, window_ms: AtomicU64, sent: repeats::Sent }
impl Seen {
    const NEW: Seen = Seen { flow: AtomicU64::new(0), segments: AtomicU64::new(0), data: AtomicU64::new(0), refused: AtomicU64::new(0), window: AtomicU32::new(0), window_ms: AtomicU64::new(0), sent: repeats::Sent::NEW };
    fn counts(&self) -> [u64; 3] { [self.segments.load(Ordering::Relaxed), self.data.load(Ordering::Relaxed), self.refused.load(Ordering::Relaxed)] }
}
const FLOWS_SEEN: usize = 32;
static SEEN: [Seen; FLOWS_SEEN] = [const { Seen::NEW }; FLOWS_SEEN];
static SEEN_NEXT: AtomicUsize = AtomicUsize::new(0);

fn flow(peer: [u8; 4], port: u16, ours: u16) -> u64 { (u32::from_be_bytes(peer) as u64) << 32 | (port as u64) << 16 | ours as u64 }
fn seen(flow: u64) -> Option<&'static Seen> { SEEN.iter().find(|s| flow != 0 && s.flow.load(Ordering::Relaxed) == flow) }

// An IPv4 TCP segment: both addresses and ports, the window field, and what of it takes sequence numbers.
struct Tcp { from: ([u8; 4], u16), to: ([u8; 4], u16), window: u16, segment: repeats::Segment }
fn tcp_of(frame: &[u8]) -> Option<Tcp> {
    if frame.len() < 34 || frame[12..14] != [0x08, 0x00] || frame[14] >> 4 != 4 || frame[23] != 6 { return None; }
    let ihl = (frame[14] & 0x0F) as usize * 4;
    let total = u16::from_be_bytes([frame[16], frame[17]]) as usize;
    if ihl < 20 || frame.len() < 14 + ihl + 20 { return None; }
    let tcp = &frame[14 + ihl..];
    let header = (tcp[12] >> 4) as usize * 4;
    let (address, port) = (|at: usize| [frame[at], frame[at + 1], frame[at + 2], frame[at + 3]], |at: usize| u16::from_be_bytes([tcp[at], tcp[at + 1]]));
    Some(Tcp { from: (address(26), port(0)), to: (address(30), port(2)), window: port(14),
               segment: repeats::Segment { sequence: u32::from_be_bytes([tcp[4], tcp[5], tcp[6], tcp[7]]), data: total.saturating_sub(ihl + header) as u32, syn: tcp[13] & 2 != 0, fin: tcp[13] & 1 != 0 } })
}

// A frame handed to card `index`, and what became of it.
fn note_sent(index: usize, frame: &[u8], fate: Fate) -> usize {
    SENDS[index].add(fate);
    let Some(tcp) = tcp_of(frame) else { return 0 };
    let (key, data) = (flow(tcp.to.0, tcp.to.1, tcp.from.1), tcp.segment.data as usize);
    let entry = seen(key).unwrap_or_else(|| {
        let entry = &SEEN[SEEN_NEXT.fetch_add(1, Ordering::Relaxed) % FLOWS_SEEN];
        for counter in [&entry.segments, &entry.data, &entry.refused, &entry.window_ms] { counter.store(0, Ordering::Relaxed); }
        entry.sent.reset();
        entry.flow.store(key, Ordering::Relaxed);
        entry
    });
    entry.segments.fetch_add(1, Ordering::Relaxed);
    if let Some(waited) = entry.sent.note(tcp.segment, now_ms()) {
        AGAIN[index][0].fetch_add(1, Ordering::Relaxed); AGAIN[index][1].fetch_add(waited, Ordering::Relaxed);
    }
    if data > 0 { entry.data.fetch_add(1, Ordering::Relaxed); }
    if fate != Fate::Taken { entry.refused.fetch_add(1, Ordering::Relaxed); return 0; }
    data
}

// A frame received: the window field a peer gives a port we sent from.
fn note_received(frame: &[u8]) {
    let Some(tcp) = tcp_of(frame) else { return };
    if let Some(entry) = seen(flow(tcp.from.0, tcp.from.1, tcp.to.1)) { entry.window.store(tcp.window as u32, Ordering::Relaxed); entry.window_ms.store(now_ms(), Ordering::Relaxed); }
}
// A driver's frames as a smoltcp device: one IDL call per frame.
// `offload`: the driver completes TCP and UDP checksums (it offers it and OFFLOAD is on). `ring`: the frame ring shared
// with the driver (net.wit 1.2, issue 107), the lent capability and whether frames were queued since the last kick;
// without one, every frame is a call.
// `first`: the echo request kept until its hop is known; in `Tx` for what answers a received frame (first.rs).
// `retry`: a ring to lend at the next kick, as the last attach had no time left to be sent; `silent`: a call had no
// answer, said once until the driver answers again (000-NET-0044).
struct Card { endpoint: Endpoint, index: usize, up: bool, offers: bool, offload: bool, frame: [u8; FRAME_MAX], ring: Option<Shared>, wake: turn::Wake, kicked: u64, deadline: CardDeadline,
              retry: bool, silent: bool, first: first::First }
// `answered`: the driver said it has the ring (its `attach` or a later kick answered `Ok`).
struct Shared { _pages: Pages, cap: usize, ring: Ring, answered: bool }
struct Rx<'a>(&'a [u8]);
struct Tx<'a> { endpoint: Endpoint, index: usize, up: bool, offload: bool, ring: Option<Ring>, wake: &'a mut turn::Wake, deadline: CardDeadline,
               first: Option<&'a mut first::First> }

impl Card {
    // Lends the driver a fresh frame ring (at start, and after the driver said it holds none: a restart lost the old
    // one). A ring is revoked only when the driver said it does not hold it: it may map one whose `attach` had no answer
    // in time, and its next access to a revoked ring faults (000-KRN-0129).
    fn attach(&mut self) {
        if let Some(old) = self.ring.take() { let _ = ipc::revoke(old.cap); let _ = ipc::drop_cap(old.cap); }
        // An attach never sent cannot be held: with no time left in this turn no ring is lent, and the next kick lends one.
        let Some(left) = self.deadline.remaining(now_ms()) else {
            self.retry = true;
            self.unanswered(format_args!("NO TIME LEFT IN ITS TURN TO LEND THE FRAME RING, AT THE NEXT"));
            return;
        };
        self.retry = false;
        let Some(pages) = Pages::new(netring::BYTES) else { return };
        let ring = unsafe { Ring::new(pages.address() as *mut u8) };
        ring.reset();
        let Ok(cap) = pages.share() else { return };
        match self.deadline.call(|| net::attach(self.endpoint, cap)) {
            Ok(Ok(_)) => {
                self.ring = Some(Shared { _pages: pages, cap, ring, answered: true }); self.kicked = now_ms(); self.silent = false;
                mind::println!("[NETSTACK] CARD {}: FRAME RING ATTACHED", self.index);
            }
            // Refused: the driver holds no mapping of it.
            Ok(Err(error)) => {
                let _ = ipc::revoke(cap); let _ = ipc::drop_cap(cap); self.silent = false;
                mind::println!("[NETSTACK] CARD {}: FRAME RING REFUSED ({:?}): A CALL A FRAME", self.index, error);
            }
            // No answer in time: it stays lent, and the next kick (at once) says whether the driver has it.
            Err(_) => {
                self.ring = Some(Shared { _pages: pages, cap, ring, answered: false }); self.kicked = 0;
                mind::println!("[NETSTACK] CARD {}: FRAME RING LENT, NO ANSWER IN {} MS", self.index, left);
            }
        }
    }

    // A call without an answer, said once until the driver answers again (000-NET-0044).
    fn unanswered(&mut self, what: core::fmt::Arguments) {
        if !self.silent { self.silent = true; mind::println!("[NETSTACK] CARD {}: {}", self.index, what); }
    }

    // Wakes the driver for queued frames, and at least every 300 ms so it keeps serving the ring.
    fn kick(&mut self) {
        if self.ring.is_none() && self.retry { self.attach(); }
        let Some(shared) = self.ring.as_mut() else { return };
        let now = now_ms();
        if !self.wake.due(now.saturating_sub(self.kicked), shared.ring.sending(), shared.answered && !self.silent) { return; }
        self.kicked = now;
        let left = self.deadline.remaining(now);
        match left.ok_or(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)).and_then(|_| self.deadline.call(|| net::kick(self.endpoint))) {
            Ok(Ok(())) if !shared.answered => { shared.answered = true; self.silent = false; mind::println!("[NETSTACK] CARD {}: THE DRIVER HAS OUR RING (A LATE ANSWER)", self.index); }
            Ok(Ok(())) => self.silent = false,
            Ok(Err(_)) => { self.silent = false; mind::println!("[NETSTACK] CARD {}: DRIVER WITHOUT OUR RING, ATTACHING AGAIN", self.index); self.attach(); }
            // The driver busy or restarting, or no time left in this turn: the frames wait in the ring.
            Err(_) => match left {
                Some(ms) => self.unanswered(format_args!("A KICK HAD NO ANSWER IN {} MS", ms)),
                None => self.unanswered(format_args!("NO TIME LEFT IN ITS TURN TO KICK THE DRIVER")),
            },
        }
    }
}

// For an IPv4 TCP or UDP frame (not a fragment): puts the pseudo-header sum in its checksum field and returns where the
// summed bytes start, where the field is from there (virtio_net_hdr `csum_start`, `csum_offset`) and where the IP
// packet ends.
fn partial(frame: &mut [u8]) -> Option<(usize, usize, usize)> {
    if frame.len() < 34 || frame[12..14] != [0x08, 0x00] || frame[14] >> 4 != 4 { return None; }
    let ihl = (frame[14] & 0x0F) as usize * 4;
    let field = match frame[23] { 6 => 16, 17 => 6, _ => return None };
    if frame[20] & 0x3F != 0 || frame[21] != 0 { return None; } // more fragments or an offset
    let total = u16::from_be_bytes([frame[16], frame[17]]) as usize;
    let (start, length) = (14 + ihl, total.checked_sub(ihl)?);
    if ihl < 20 || 14 + total > frame.len() || field + 2 > length { return None; }
    let mut sum = frame[26..34].chunks(2).map(|w| u16::from_be_bytes([w[0], w[1]]) as u32).sum::<u32>() + frame[23] as u32 + length as u32;
    while sum > 0xFFFF { sum = (sum & 0xFFFF) + (sum >> 16); }
    frame[start + field..start + field + 2].copy_from_slice(&(sum as u16).to_be_bytes());
    Some((start, field, 14 + total))
}

// Completes a partial checksum in software: the one's complement of the sum from `start` to `end`.
fn complete(frame: &mut [u8], start: usize, field: usize, end: usize) {
    let data = &frame[start..end];
    let mut sum = data.chunks_exact(2).map(|w| u16::from_be_bytes([w[0], w[1]]) as u32).sum::<u32>();
    if data.len() % 2 == 1 { sum += (data[data.len() - 1] as u32) << 8; }
    while sum > 0xFFFF { sum = (sum & 0xFFFF) + (sum >> 16); }
    let mut value = !(sum as u16);
    if value == 0 && frame[23] == 17 { value = 0xFFFF; } // UDP: 0 means "no checksum"
    frame[start + field..start + field + 2].copy_from_slice(&value.to_be_bytes());
}
impl smoltcp::phy::RxToken for Rx<'_> {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R { f(self.0) }
}
impl smoltcp::phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut frame = [0u8; FRAME_MAX];
        let len = len.min(FRAME_MAX);
        let result = f(&mut frame[..len]);
        if let Some(first) = self.first { first.answered(&frame[..len]); }
        if let Some(ring) = self.ring {
            // Through the shared ring: the checksum is left to the card with offload, else finished here. A full ring
            // drops the frame (TCP sends it again).
            let (start, field) = match partial(&mut frame[..len]) {
                Some((start, field, _)) if self.offload => (start as u16, field as u16),
                Some((start, field, end)) => { complete(&mut frame[..len], start, field, end); (0, 0) }
                None => (0, 0),
            };
            let taken = ring.send(&frame[..len], start, field);
            self.wake.queued(note_sent(self.index, &frame[..len], Fate::of(Some(taken), self.up)));
            return result;
        }
        // TCP and UDP checksums are finished here: by the card with offload, else in software (smoltcp leaves them).
        let offloaded = match partial(&mut frame[..len]) {
            Some((start, field, _)) if self.offload && matches!(self.deadline.call(|| net::send_partial(self.endpoint, &frame[..len], start as u16, field as u16)), Ok(Ok(()))) => Some(true),
            Some((start, field, end)) => { complete(&mut frame[..len], start, field, end); None }
            None => None,
        };
        let answer = offloaded.or_else(|| match self.deadline.call(|| net::send(self.endpoint, &frame[..len])) {
            Err(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)) => None,
            answer => Some(matches!(answer, Ok(Ok(())))),
        });
        note_sent(self.index, &frame[..len], Fate::of(answer, self.up));
        result
    }
}
impl Device for Card {
    type RxToken<'a> = Rx<'a>;
    type TxToken<'a> = Tx<'a>;
    fn receive(&mut self, _: Instant) -> Option<(Rx<'_>, Tx<'_>)> {
        let now = now_ms();
        self.deadline.remaining(now)?;
        let ring = self.ring.as_ref().map(|shared| shared.ring);
        let len = match self.first.again(&mut self.frame, now) {
            Some(len) => len,
            None => {
                let len = match ring {
                    // A malformed slot consumes one turn too; a peer cannot keep us skipping forever.
                    Some(ring) => match ring.receive(&mut self.frame) { Some(frame) if frame.len != 0 => frame.len, _ => return None },
                    None => match self.deadline.call(|| net::receive(self.endpoint, &mut self.frame)) { Ok(Ok(len)) => len.min(FRAME_MAX), _ => return None },
                };
                RECEIVED_FRAMES[self.index].fetch_add(1, Ordering::Relaxed);
                note_received(&self.frame[..len]);
                self.first.came(&self.frame[..len]);
                len
            }
        };
        Some((Rx(&self.frame[..len]), Tx { endpoint: self.endpoint, index: self.index, up: self.up, offload: self.offload, ring, wake: &mut self.wake, deadline: self.deadline, first: Some(&mut self.first) }))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        self.deadline.remaining(now_ms())?;
        let ring = self.ring.as_ref().map(|shared| shared.ring);
        Some(Tx { endpoint: self.endpoint, index: self.index, up: self.up, offload: self.offload, ring, wake: &mut self.wake, deadline: self.deadline, first: None })
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet; caps.max_transmission_unit = FRAME_MAX;
        // smoltcp verifies received checksums; TCP and UDP ones to send are finished in `Tx` (by the card or in software),
        // so offload can be switched while the interface runs.
        caps.checksum.tcp = smoltcp::phy::Checksum::Rx; caps.checksum.udp = smoltcp::phy::Checksum::Rx;
        caps
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind { Udp, Tcp, Listen }

// A client's socket: its interface (`link`) and its handle in that interface's socket set.
#[derive(Clone, Copy)]
struct Slot { owner: (u64, u16), kind: Kind, link: usize, handle: SocketHandle, generation: u32, sent: u64, received: u64, got: u64, waiting: u64, stalled: bool,
              // When it was opened, the client's reads that got bytes, and those that found the receive queue full (801-NET-0092).
              opened: u64, reads: u32, full: u32,
              // Bytes the peer acknowledged, since when, whether a stop was named, and its port's counts then (801-NET-0093).
              acked: u64, acked_ms: u64, quiet: bool, since: [u64; 3] }

// An echo's data: 1 to 16 bytes repeated over it (socket.wit 2.6); `MINDCORE` by default, as `ping` sends.
#[derive(Clone, Copy)]
struct Pattern { bytes: [u8; 16], len: u8 }
impl Pattern {
    fn new(bytes: &[u8]) -> Self { let mut p = Self { bytes: [0; 16], len: bytes.len().min(16) as u8 }; p.bytes[..p.len as usize].copy_from_slice(&bytes[..p.len as usize]); p }
    fn at(&self, index: usize) -> u8 { self.bytes[index % self.len as usize] }
}
impl Default for Pattern { fn default() -> Self { Self::new(b"MINDCORE") } }

enum Waiting {
    // Each echo request has an ICMP socket of its own, gone with its reply or its deadline: one to a neighbour that
    // never answers waits at the head of its own queue alone, not of the card's (000-NET-0039).
    // `with`: a `ping-with` call, answered with the reply's size and whether its data are `pattern` over `size` bytes.
    Ping { call: wire::Call, link: usize, handle: SocketHandle, ident: u16, sequence: u16, sent: u64, deadline: u64, with: bool, size: u16, pattern: Pattern },
    // `query` goes to `server` again each second without an answer, last at `sent` (000-NET-0139).
    Resolve { call: wire::Call, link: usize, handle: SocketHandle, id: u16, deadline: u64, query: Vec<u8>, server: IpEndpoint, sent: u64 },
    Connect { call: wire::Call, index: usize, deadline: u64 },
}

// One interface: a card and its configuration, with the sockets that go out through it.
struct Link {
    card: Card, iface: Interface, sockets: SocketSet<'static>, dhcp: SocketHandle,
    mac: u64, address: Option<Ipv4Cidr>, gateway: Option<Ipv4Address>, dns: Option<Ipv4Address>, leased: bool, started: u64,
    // When the lease in use began, and the card's sends then: a lease that ends says what became of them (100005-NET-0132).
    lease_at: u64, lease_sends: Tally,
    // Whether the card says its link is up, and when that was last asked (550-NET-0023).
    up: bool, checked: u64,
    // Out of use (socket.wit 2.11): no route, no address, nothing sent, DHCP included; its link is still watched.
    off: bool,
    // Since when its link went down with a lease: the address and connections stay until a lease says the same (801-NET-0089).
    held: Option<u64>,
}

// What the first lease after a held link-down said, and when the link went down (801-NET-0089).
#[derive(Clone, Copy)]
enum Back { Same(u64), Other(u64) }

// Loopback (104000-NET-0122): 127.0.0.1/8 on a device of the stack's own, so no card ever carries it.
struct Lo { device: Loopback, iface: Interface, sockets: SocketSet<'static> }
impl Lo {
    fn new() -> Self {
        let mut device = Loopback::new(Medium::Ethernet);
        let mut iface = Interface::new(Config::new(HardwareAddress::Ethernet(EthernetAddress([2, 0, 0, 0, 0, 1]))), &mut device, instant());
        iface.update_ip_addrs(|addrs| { let _ = addrs.push(IpCidr::Ipv4(Ipv4Cidr::new(Ipv4Address::new(127, 0, 0, 1), 8))); });
        Self { device, iface, sockets: SocketSet::new(Vec::new()) }
    }
    // Two passes: what one sends the next receives, so a segment and its answer both go in one poll.
    fn poll(&mut self) {
        if self.sockets.iter().next().is_none() { return; }
        for _ in 0..2 { poll::interface(&mut self.iface, &mut self.device, &mut self.sockets, instant(), || true); }
    }
}
fn loopback(address: u32) -> bool { address >> 24 == 127 }

// A socket's set: its card's interface's, or loopback's.
fn sockets_in<'a>(links: &'a mut [Option<Link>; CARDS], lo: &'a mut Lo, link: usize) -> Option<&'a mut SocketSet<'static>> {
    if link == LOOP { Some(&mut lo.sockets) } else { links[link].as_mut().map(|l| &mut l.sockets) }
}

struct Stack {
    links: [Option<Link>; CARDS], tried: [Option<u64>; CARDS], turn: turn::Turn<CARDS>, visited: u8,
    // The minute of the cards' last counts, and each card's frames taken, refused and visits passed over then (801-NET-0093).
    minute: u64, counted: [(Tally, [u64; 7]); CARDS],
    slots: [Option<Slot>; SOCKETS], generations: [u32; SOCKETS], waiting: Vec<Waiting>, closing: Vec<(usize, SocketHandle, u64)>,
    sequence: u16, next_port: u16,
    // The card the default route goes out through, as last logged.
    default: Option<usize>,
    // The cards out of use, a bit each (socket.wit 2.11, 550-NET-0062).
    off: u8,
    // The card the operator or the policy prefers as the default (socket.wit 2.5, 550-NET-0025).
    preferred: Option<usize>,
    // The listening sockets, by their slot's index (socket.wit 2.9).
    listeners: [Option<Listener>; SOCKETS],
    // The machine's name, sent in DHCP (000-NET-0050).
    name: name::Name,
    // The policy's DNS resolver (`resolver A.B.C.D[:PORT]`, socket.wit 2.16); None uses the default card's DNS on 53.
    resolver: Option<(u32, u16)>,
    lo: Lo,
}

fn now_ms() -> u64 { mind::time::monotonic_ns() / 1_000_000 }
fn instant() -> Instant { Instant::from_micros((mind::time::monotonic_ns() / 1000) as i64) }
fn ip(address: u32) -> IpAddress { IpAddress::Ipv4(Ipv4Address::from(address)) }
fn text(address: Ipv4Address) -> [u8; 4] { address.octets() }

impl Link {
    // The interface of card `index`, or None while its driver does not answer.
    fn new(index: usize, deadline: CardDeadline, options: &'static [smoltcp::wire::DhcpOption<'static>]) -> Option<Self> {
        let endpoint = Endpoint(DRIVERS[index]);
        let info = match deadline.call(|| net::info(endpoint)) { Ok(Ok(info)) => info, _ => return None };
        let bytes = info.mac.to_be_bytes();
        let offers = deadline.call(|| net::offloads(endpoint)).is_ok_and(|o| o & 1 != 0);
        let mut card = Card { endpoint, index, up: info.link, offers, offload: offers && OFFLOAD.load(Ordering::Relaxed), frame: [0; FRAME_MAX], ring: None, wake: turn::Wake::default(), kicked: 0, deadline, retry: false, silent: false, first: first::First::default() };
        card.attach();
        let mut config = Config::new(HardwareAddress::Ethernet(EthernetAddress([bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]])));
        config.random_seed = mind::time::rdtsc();
        let iface = Interface::new(config, &mut card, instant());
        let mut sockets = SocketSet::new(Vec::new());
        let mut client = dhcpv4::Socket::new();
        client.set_outgoing_options(options);
        let mut retry = client.get_retry_config();
        retry.discover_timeout = DISCOVER_AGAIN;
        client.set_retry_config(retry);
        let dhcp = sockets.add(client);
        let ring = match card.ring.as_ref() { Some(shared) if shared.answered => " (FRAME RING)", Some(_) => " (FRAME RING LENT, NO ANSWER YET)", None => "" };
        mind::println!("[NETSTACK] CARD {} READY{}{}, WAITING FOR DHCP", index, ring, if offers { " (CHECKSUM OFFLOAD AVAILABLE)" } else { "" });
        Some(Self { card, iface, sockets, dhcp, mac: info.mac, address: None, gateway: None, dns: None, leased: false, started: now_ms(),
                    up: info.link, checked: now_ms(), off: false, held: None, lease_at: 0, lease_sends: Tally::default() })
    }

    fn configure(&mut self, address: Ipv4Cidr, gateway: Option<Ipv4Address>, dns: Option<Ipv4Address>, leased: bool) {
        self.iface.update_ip_addrs(|addrs| { addrs.clear(); let _ = addrs.push(IpCidr::Ipv4(address)); });
        self.iface.routes_mut().remove_default_ipv4_route();
        if let Some(gateway) = gateway { let _ = self.iface.routes_mut().add_default_ipv4_route(gateway); }
        let (old, new) = (self.address, Some(address));
        self.address = new; self.gateway = gateway; self.dns = dns; self.leased = leased;
        if old != new {
            let [a, b, c, d] = text(address.address());
            let g = gateway.map_or([0; 4], text); let n = dns.map_or([0; 4], text);
            mind::println!("[NETSTACK] {} {}.{}.{}.{}/{} GATEWAY {}.{}.{}.{} DNS {}.{}.{}.{} ON CARD {}", if leased { "DHCP" } else { "STATIC" }, a, b, c, d,
                           address.prefix_len(), g[0], g[1], g[2], g[3], n[0], n[1], n[2], n[3], self.card.index);
        }
    }

    // Runs the interface and applies DHCP results; nothing while the card is out of use. A lease that ends a hold says
    // whether the network is the one it had.
    fn poll(&mut self) -> Option<Back> {
        if self.off { return None; }
        let deadline = self.card.deadline;
        poll::interface(&mut self.iface, &mut self.card, &mut self.sockets, instant(), || deadline.remaining(now_ms()).is_some());
        self.card.kick();
        let event = self.sockets.get_mut::<dhcpv4::Socket>(self.dhcp).poll().map(|event| match event {
            dhcpv4::Event::Configured(config) => Some((config.address, config.router, config.dns_servers.first().copied())),
            dhcpv4::Event::Deconfigured => None,
        });
        match event {
            Some(Some((address, router, dns))) => {
                let back = self.held.take().map(|since| if Some(address) == self.address && router == self.gateway { Back::Same(since) } else { Back::Other(since) });
                self.configure(address, router, dns, true);
                (self.lease_at, self.lease_sends) = (now_ms(), SENDS[self.card.index].read());
                return back;
            }
            // Held: the old address stays until the new lease says whether it is still the card's.
            Some(None) => if self.held.is_none() {
                if let Some(cidr) = self.address.filter(|_| self.leased) {
                    let [a, b, c, d] = text(cidr.address());
                    mind::println!("[NETSTACK] CARD {} LEASE OF {}.{}.{}.{} ENDED AFTER {} S, ITS LINK {}: NOT RENEWED, OR TAKEN BACK; SINCE IT BEGAN {}", self.card.index, a, b, c, d,
                                   now_ms().saturating_sub(self.lease_at) / 1000, if self.up { "UP" } else { "DOWN" }, SENDS[self.card.index].read().since(self.lease_sends));
                }
                self.address = None; self.leased = false;
            },
            // QEMU user networking's static setup, for the first card only (another card's network is unknown), if QEMU's.
            None => if self.card.index == 0 && (self.mac >> 24) & 0xFF_FFFF == QEMU_OUI && self.up && self.address.is_none()
                && now_ms() - self.started > FALLBACK_MS {
                self.configure(Ipv4Cidr::new(Ipv4Address::new(10, 0, 2, 15), 24), Some(Ipv4Address::new(10, 0, 2, 2)), Some(Ipv4Address::new(10, 0, 2, 3)), false);
            },
        }
        None
    }

    // DHCP from the start: the link came up, or the card came back in use.
    fn restart(&mut self, now: u64) {
        self.sockets.get_mut::<dhcpv4::Socket>(self.dhcp).reset();
        self.started = now;
    }

    fn describe(&self) -> socket::Interface {
        socket::Interface { card: self.card.index as u8, address: self.address.map_or(0, |c| u32::from(c.address())), prefix: self.address.map_or(0, |c| c.prefix_len()),
                            gateway: self.gateway.map_or(0, u32::from), dns: self.dns.map_or(0, u32::from), mac: self.mac, dhcp: self.leased,
                            sent: SENDS[self.card.index].taken(), received: RECEIVED_FRAMES[self.card.index].load(Ordering::Relaxed) }
    }
}

impl Stack {
    fn new() -> Self {
        Self { links: [const { None }; CARDS], tried: [None; CARDS], turn: turn::Turn::new(), visited: 0, minute: 0, counted: [(Tally::default(), [0; 7]); CARDS], slots: [None; SOCKETS], generations: [0; SOCKETS], waiting: Vec::new(), closing: Vec::new(),
               sequence: 0, next_port: first_port(), default: None, off: 0, preferred: None, listeners: [const { None }; SOCKETS], name: name::Name::new(), resolver: None, lo: Lo::new() }
    }

    fn link(&mut self, index: usize) -> &mut Link { self.links[index].as_mut().expect("sockets live only on present links") }
    fn sockets(&mut self, link: usize) -> &mut SocketSet<'static> { sockets_in(&mut self.links, &mut self.lo, link).expect("sockets live only on present links") }
    fn sockets_ref(&self, link: usize) -> Option<&SocketSet<'static>> { if link == LOOP { Some(&self.lo.sockets) } else { self.links[link].as_ref().map(|l| &l.sockets) } }

    // The card a flow to `address` goes out through (0: the default card), among the cards up and in use: the card
    // whose own address it is; else one whose network holds it, the preferred one first, then the lowest (550-NET-0062);
    // else the preferred card if it has a gateway; else the first, wired before the station, that has (550-NET-0025);
    // else any card with an address. The stack keeps no host routes.
    fn route(&self, address: u32) -> Option<usize> {
        if loopback(address) { return None; }
        let target = Ipv4Address::from(address);
        let configured = |l: &Option<Link>| l.as_ref().filter(|l| l.up && !l.off).and_then(|l| l.address.map(|cidr| (cidr, l.gateway)));
        let gateway = |card: usize| configured(&self.links[card]).is_some_and(|(_, gateway)| gateway.is_some());
        let holds = |card: usize| configured(&self.links[card]).is_some_and(|(cidr, _)| address != 0 && cidr.contains_addr(&target));
        let own = |card: usize| configured(&self.links[card]).is_some_and(|(cidr, _)| address != 0 && cidr.address() == target);
        (0..CARDS).find(|&card| own(card))
            .or_else(|| self.preferred.filter(|&card| holds(card)))
            .or_else(|| (0..CARDS).find(|&card| holds(card)))
            .or_else(|| self.preferred.filter(|&card| gateway(card)))
            .or_else(|| (0..CARDS).find(|&card| gateway(card)))
            .or_else(|| self.links.iter().position(|l| configured(l).is_some()))
    }

    // Every card the stack has a slot for, as socket.wit 2.5 `cards` tells them.
    fn cards(&self) -> List<socket::Card, 4> {
        let mut list = List::default();
        for card in 0..CARDS {
            let link = self.links[card].as_ref();
            let up = link.is_some_and(|l| l.up);
            let configured = up && link.is_some_and(|l| !l.off && l.address.is_some() && l.gateway.is_some());
            list.push(socket::Card { card: card as u8, kind: KINDS[card], present: link.is_some(), up, configured,
                                     preferred: self.preferred == Some(card), default: self.default == Some(card) });
        }
        list
    }

    fn prefer(&mut self, card: u8) -> Result<(), Error> {
        let preferred = match card { NO_CARD => None, card if (card as usize) < CARDS => Some(card as usize), _ => return Err(Error::Invalid) };
        if preferred != self.preferred {
            self.preferred = preferred;
            match preferred { Some(card) => mind::println!("[NETSTACK] CARD {} PREFERRED AS THE DEFAULT", card), None => mind::println!("[NETSTACK] NO CARD PREFERRED") }
        }
        Ok(())
    }

    // Takes the cards of `cards` out of use and puts the others back (socket.wit 2.11, 550-NET-0062); `by` names who.
    fn withdraw(&mut self, cards: u8, by: &str) -> Result<(), Error> {
        if cards >> CARDS != 0 { return Err(Error::Invalid); }
        let changed = cards ^ self.off;
        self.off = cards;
        for index in (0..CARDS).filter(|&k| changed & 1 << k != 0) {
            if cards & 1 << index != 0 {
                let aborted = self.take_out(index);
                mind::println!("[NETSTACK] CARD {} OUT OF USE BY {}: ADDRESS DROPPED, {} CONNECTIONS ABORTED, NOTHING SENT THERE", index, by, aborted);
            } else {
                if let Some(link) = self.links[index].as_mut() { link.off = false; link.restart(now_ms()); }
                mind::println!("[NETSTACK] CARD {} IN USE AGAIN BY {}, WAITING FOR DHCP", index, by);
            }
        }
        // Allowed, as the operator decides; but Effector reaches the machine over the network.
        let present = (0..CARDS).filter(|&k| self.links[k].is_some()).fold(0u8, |m, k| m | 1 << k);
        if changed != 0 && present != 0 && cards & present == present {
            mind::println!("[NETSTACK] EVERY CARD OUT OF USE BY {}: NOTHING IS SENT; THE LINK'S CONSOLE (800-APP-0108) IS THE WAY BACK", by);
        }
        Ok(())
    }

    // Card `index`'s address and routes dropped and its TCP connections aborted, as at its link going down; marked out
    // of use if `self.off` says so. How many connections were aborted.
    fn take_out(&mut self, index: usize) -> usize {
        let off = self.off & 1 << index != 0;
        let Some(link) = self.links[index].as_mut() else { return 0 };
        link.off = off;
        link.held = None;
        link.address = None;
        link.gateway = None;
        link.leased = false;
        link.iface.update_ip_addrs(|addrs| addrs.clear());
        link.iface.routes_mut().remove_default_ipv4_route();
        self.abort(index)
    }

    // Aborts card `index`'s open TCP connections; how many.
    fn abort(&mut self, index: usize) -> usize {
        let Some(link) = self.links[index].as_mut() else { return 0 };
        let mut aborted = 0;
        for slot in self.slots.iter().flatten().filter(|s| s.link == index && matches!(s.kind, Kind::Tcp)) {
            let tcp = link.sockets.get_mut::<tcp::Socket>(slot.handle);
            if tcp.state() != tcp::State::Closed { tcp.abort(); aborted += 1; }
        }
        aborted
    }

    // Card `index`'s open TCP connections.
    fn connections(&mut self, index: usize) -> usize {
        let Some(link) = self.links[index].as_mut() else { return 0 };
        self.slots.iter().flatten().filter(|s| s.link == index && matches!(s.kind, Kind::Tcp))
            .filter(|s| link.sockets.get_mut::<tcp::Socket>(s.handle).state() != tcp::State::Closed).count()
    }

    // Asks card `index` once a second whether its link is up (550-NET-0023). Down with a lease: its address and TCP
    // connections are held for HOLD_MS, as a radio driver's restart takes seconds (801-NET-0089); new flows take another
    // card meanwhile. Up again: DHCP starts over, and a lease of the same address and gateway keeps them. Down with no
    // lease, or held past HOLD_MS: its address and routes go, and its connections are aborted so their owners learn at once.
    fn watch_link(&mut self, index: usize, now: u64) {
        let Some(link) = self.links[index].as_mut() else { return };
        if link.held.is_some_and(|since| now.saturating_sub(since) >= HOLD_MS) {
            let up = link.up;
            let aborted = self.take_out(index);
            mind::println!("[NETSTACK] CARD {} {} AFTER {} S: ADDRESS DROPPED, {} CONNECTIONS ABORTED", index,
                           if up { "HAS NO LEASE OF ITS ADDRESS" } else { "LINK STILL DOWN" }, HOLD_MS / 1000, aborted);
            return;
        }
        if now - link.checked < 1000 || link.card.deadline.remaining(now).is_none() { return; }
        link.checked = now;
        let up = match link.card.deadline.call(|| net::info(link.card.endpoint)) {
            Ok(Ok(info)) => info.link,
            // No answer in time is not a link that went down: the card is asked again later.
            Err(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)) => return,
            _ => false,
        };
        if up == link.up { return; }
        link.up = up;
        link.card.up = up;
        if up {
            if link.off { return mind::println!("[NETSTACK] CARD {} LINK UP, OUT OF USE", index); }
            match (link.held, link.address) {
                (Some(_), Some(cidr)) => { let [a, b, c, d] = text(cidr.address()); mind::println!("[NETSTACK] CARD {} LINK UP, ASKING DHCP WHETHER {}.{}.{}.{} IS STILL ITS ADDRESS", index, a, b, c, d) }
                _ => mind::println!("[NETSTACK] CARD {} LINK UP, WAITING FOR DHCP", index),
            }
            link.restart(now);
            // A name changed since the last read goes out with the new lease (000-NET-0050).
            if self.name.refresh(now) { self.apply_name(); }
            return;
        }
        if link.held.is_some() { return mind::println!("[NETSTACK] CARD {} LINK DOWN AGAIN, STILL HELD", index); }
        if link.leased {
            link.held = Some(now);
            let held = self.connections(index);
            return mind::println!("[NETSTACK] CARD {} LINK DOWN: ADDRESS AND {} CONNECTIONS HELD FOR {} S", index, held, HOLD_MS / 1000);
        }
        let aborted = self.take_out(index);
        mind::println!("[NETSTACK] CARD {} LINK DOWN: ADDRESS DROPPED, {} CONNECTIONS ABORTED", index, aborted);
    }

    // The first lease after a held link-down: the same address and gateway keep the connections; another network ends them.
    fn back(&mut self, index: usize, back: Back, now: u64) {
        match back {
            Back::Same(since) => {
                let kept = self.connections(index);
                mind::println!("[NETSTACK] CARD {} BACK ON ITS NETWORK AFTER {} MS: ADDRESS AND {} CONNECTIONS KEPT", index, now.saturating_sub(since), kept);
            }
            Back::Other(since) => {
                let aborted = self.abort(index);
                mind::println!("[NETSTACK] CARD {} BACK AFTER {} MS ON ANOTHER ADDRESS OR GATEWAY: {} CONNECTIONS ABORTED", index, now.saturating_sub(since), aborted);
            }
        }
    }

    // The name's option into every card's DHCP client: the next DISCOVER, REQUEST or renewal carries it.
    fn apply_name(&mut self) {
        let options = self.name.options();
        for link in self.links.iter_mut().flatten() { link.sockets.get_mut::<dhcpv4::Socket>(link.dhcp).set_outgoing_options(options); }
    }

    fn port(&mut self) -> u16 { let port = self.next_port; self.next_port = if port == u16::MAX { EPHEMERAL } else { port + 1 }; port }

    // One card's visit: an absent driver is asked again (every second), a present one's interface runs.
    fn visit(&mut self, visit: turn::Visit) {
        let (index, now) = (visit.index, visit.started_ms);
        let frames = || RECEIVED_FRAMES[index].load(Ordering::Relaxed) + SENDS[index].taken();
        let before = frames();
        self.visited |= 1 << index;
        let deadline = CardDeadline { index, deadline: Deadline::after(now, visit.remaining_ms) };
        if self.links[index].is_none() && turn::look(self.tried[index], now) {
            self.tried[index] = Some(now); self.links[index] = Link::new(index, deadline, self.name.options());
            if self.off & 1 << index != 0 && self.links[index].is_some() {
                self.take_out(index);
                mind::println!("[NETSTACK] CARD {} OUT OF USE FROM ITS START", index);
            }
        }
        if let Some(link) = self.links[index].as_mut() { link.card.deadline = deadline; }
        // Check link state before a busy receive queue can consume the remaining turn.
        self.watch_link(index, now_ms());
        if let Some(back) = self.links[index].as_mut().and_then(|link| link.poll()) { self.back(index, back, now_ms()); }
        let now = now_ms();
        if frames() != before { self.turn.moved(index, now); }
        self.turn.finish(now);
    }

    // Visits the cards, finishes waiting calls and frees closed sockets. `asked`: a client's request came since the last poll.
    fn poll(&mut self, asked: bool) {
        let now = now_ms();
        if self.name.read == 0 || now.saturating_sub(self.name.read) >= name::EVERY_MS {
            if self.name.refresh(now) { self.apply_name(); }
        }
        self.turn.begin(now_ms());
        self.visited = 0;
        while let Some(visit) = self.turn.next(now_ms()) { self.visit(visit); }
        // A busy card whose share is spent goes on, beside clients that ask without a pause for half of the time at most (205-NET-0155, 000-NET-0156).
        if let Some(visit) = self.turn.spare(now_ms(), asked) { self.visit(visit); }
        self.lo.poll();
        let default = self.route(0);
        if default != self.default {
            self.default = default;
            match default { Some(card) => mind::println!("[NETSTACK] DEFAULT ROUTE: CARD {}", card), None => mind::println!("[NETSTACK] DEFAULT ROUTE: NONE") }
        }
        let now = now_ms();
        self.finish_pings();
        let mut index = 0;
        while index < self.waiting.len() {
            if let Some(result) = self.check(index, now) {
                let waiting = self.waiting.swap_remove(index);
                let _ = match (waiting, result) {
                    (Waiting::Ping { call, link, handle, with, .. }, value) => {
                        self.sockets(link).remove(handle);
                        if with { socket::reply_ping_with(call, value.map(|time_us| socket::Echo { time_us, size: 0, matched: false }).as_ref().map_err(|e| *e)) } else { socket::reply_ping(call, value) }
                    }
                    (Waiting::Resolve { call, link, handle, .. }, value) => { self.sockets(link).remove(handle); socket::reply_resolve(call, value) }
                    (Waiting::Connect { call, index, .. }, value) => {
                        if value.is_err() { self.free(index); }
                        socket::reply_tcp_connect(call, value)
                    }
                };
            } else { index += 1; }
        }
        // Closed TCP connections leave once their queued data was sent, or after 10 s.
        let (links, lo) = (&mut self.links, &mut self.lo);
        self.closing.retain(|&(link, handle, since)| {
            let Some(sockets) = sockets_in(links, lo, link) else { return false };
            let done = matches!(sockets.get_mut::<tcp::Socket>(handle).state(), tcp::State::Closed | tcp::State::TimeWait) || now - since > 10_000;
            if done { sockets.remove(handle); }
            !done
        });
    }

    // The result of waiting call `index`, or None while it still waits.
    fn check(&mut self, index: usize, now: u64) -> Option<Result<u32, Error>> {
        match self.waiting[index] {
            Waiting::Ping { deadline, .. } => (now >= deadline).then_some(Err(Error::Timeout)),
            Waiting::Resolve { link, handle, id, deadline, .. } => {
                let socket = self.sockets(link).get_mut::<udp::Socket>(handle);
                while let Ok((data, _)) = socket.recv() {
                    if let Some(answer) = dns::answer(data, id) { return Some(answer.map_err(|missing| if missing { Error::NotFound } else { Error::Invalid })); }
                }
                if now >= deadline { return Some(Err(Error::Timeout)); }
                if let Waiting::Resolve { query, server, sent, .. } = &mut self.waiting[index] {
                    if dns::again(*sent, now) {
                        *sent = now;
                        if let Some(sockets) = sockets_in(&mut self.links, &mut self.lo, link) { let _ = sockets.get_mut::<udp::Socket>(handle).send_slice(query, *server); }
                    }
                }
                None
            }
            Waiting::Connect { index: slot, deadline, .. } => {
                let Some(s) = self.slots[slot] else { return Some(Err(Error::Closed)) };
                match self.sockets(s.link).get_mut::<tcp::Socket>(s.handle).state() {
                    tcp::State::Established => Some(Ok(self.id(slot))),
                    tcp::State::Closed => Some(Err(Error::Refused)),
                    _ => (now >= deadline).then_some(Err(Error::Timeout)),
                }
            }
        }
    }

    // Each waiting echo request's socket: its reply ends it, and the socket goes.
    fn finish_pings(&mut self) {
        let now = mind::time::monotonic_ns();
        let mut index = 0;
        while index < self.waiting.len() {
            let Waiting::Ping { link, handle, ident, sequence, size, pattern, .. } = self.waiting[index] else { index += 1; continue };
            let socket = self.sockets(link).get_mut::<icmp::Socket>(handle);
            // The reply's data bytes and whether they are what was sent.
            let mut answered = None;
            while let Ok((data, _)) = socket.recv() {
                let field = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
                if data.len() >= 8 && data[0] == 0 && field(4) == ident && field(6) == sequence {
                    let body = &data[8..];
                    answered = Some((body.len() as u16, body.len() == size as usize && body.iter().enumerate().all(|(i, &b)| b == pattern.at(i))));
                }
            }
            let Some((got, matched)) = answered else { index += 1; continue };
            if let Waiting::Ping { call, link, handle, sent, with, .. } = self.waiting.swap_remove(index) {
                self.sockets(link).remove(handle);
                let time_us = ((now - sent) / 1000) as u32;
                let _ = if with { socket::reply_ping_with(call, Ok(&socket::Echo { time_us, size: got, matched })) } else { socket::reply_ping(call, Ok(time_us)) };
            }
        }
    }

    fn id(&self, index: usize) -> u32 { (index as u32 + 1) | self.generations[index] << 8 }
    // The slot of handle `id` if it belongs to `owner`.
    fn slot(&self, id: u32, owner: (u64, u16), kind: Kind) -> Result<(usize, Slot), Error> {
        let index = (id & 0xFF) as usize;
        if index == 0 || index > SOCKETS { return Err(Error::NoSocket); }
        match self.slots[index - 1] {
            Some(s) if s.owner == owner && s.kind == kind && s.generation == id >> 8 => Ok((index - 1, s)),
            _ => Err(Error::NoSocket),
        }
    }
    fn admit(&self, owner: (u64, u16)) -> Result<(), BoundRefusal> {
        let boot = boot_badge(owner.1);
        let total_used = self.slots.iter().flatten().count();
        let app_used = self.slots.iter().flatten().filter(|s| !boot_badge(s.owner.1)).count();
        let client_used = self.slots.iter().flatten().filter(|s| s.owner == owner).count();
        SOCKET_BOUNDS.admit(boot, total_used, app_used, client_used)
    }
    fn log_bound(owner: (u64, u16), why: BoundRefusal) {
        match why {
            BoundRefusal::ClientMax(max) =>
                mind::println!("[NETSTACK] SOCKET REFUSED FOR PID {} (BADGE {}): CLIENT AT ITS {}-SOCKET BOUND (MC-5.2)", owner.0, owner.1, max),
            BoundRefusal::BootReserve { app_max, reserve } =>
                mind::println!("[NETSTACK] SOCKET REFUSED FOR PID {} (BADGE {}): APPLICATION POOL AT {} SOCKETS ({} RESERVED FOR BOOT SERVICES, MC-5.2)", owner.0, owner.1, app_max, reserve),
            BoundRefusal::PoolMax(total) =>
                mind::println!("[NETSTACK] SOCKET REFUSED FOR PID {} (BADGE {}): POOL AT {} SOCKETS (MC-5.2)", owner.0, owner.1, total),
        }
    }
    fn take(&mut self, owner: (u64, u16), kind: Kind, link: usize, handle: SocketHandle) -> Result<usize, Error> {
        if let Err(why) = self.admit(owner) {
            Self::log_bound(owner, why);
            self.sockets(link).remove(handle);
            return Err(Error::Limit);
        }
        let Some(index) = self.slots.iter().position(Option::is_none) else {
            Self::log_bound(owner, BoundRefusal::PoolMax(SOCKETS));
            self.sockets(link).remove(handle);
            return Err(Error::Limit);
        };
        self.generations[index] = (self.generations[index] + 1) & 0xFF_FFFF;
        self.slots[index] = Some(Slot { owner, kind, link, handle, generation: self.generations[index], sent: 0, received: 0, got: 0, waiting: 0, stalled: false,
                                       opened: now_ms(), reads: 0, full: 0, acked: 0, acked_ms: 0, quiet: false, since: [0; 3] });
        Ok(index)
    }
    fn retire_tcp(&mut self, link: usize, handle: SocketHandle, now: u64) {
        if self.closing.len() >= CLOSING_MAX {
            let (old_link, old_handle, _) = self.closing.remove(0);
            if let Some(old_sockets) = sockets_in(&mut self.links, &mut self.lo, old_link) {
                if old_sockets.iter().any(|(h, _)| h == old_handle) {
                    old_sockets.get_mut::<tcp::Socket>(old_handle).abort();
                    old_sockets.remove(old_handle);
                }
            }
        }
        self.closing.push((link, handle, now));
    }
    fn free(&mut self, index: usize) {
        let Some(slot) = self.slots[index].take() else { return };
        let now = now_ms();
        match slot.kind {
            Kind::Udp => { if let Some(sockets) = sockets_in(&mut self.links, &mut self.lo, slot.link) { sockets.remove(slot.handle); } }
            Kind::Tcp => {
                // A download's summary: a queue often full means its client read slower than the network brought it.
                if slot.received >= SUMMED {
                    let ms = now.saturating_sub(slot.opened).max(1);
                    mind::println!("[NETSTACK] TCP SOCKET {} CLOSED: {} KIB IN {} MS, {} KIB/S; ITS QUEUE FULL AT {} OF {} READS", index + 1, slot.received >> 10, ms,
                                   slot.received * 1000 / ms >> 10, slot.full, slot.reads);
                }
                if let Some(sockets) = sockets_in(&mut self.links, &mut self.lo, slot.link) {
                    sockets.get_mut::<tcp::Socket>(slot.handle).close();
                }
                self.retire_tcp(slot.link, slot.handle, now);
            }
            Kind::Listen => {
                let Some(listener) = self.listeners[index].take() else { return };
                if let Some(sockets) = sockets_in(&mut self.links, &mut self.lo, slot.link) {
                    for handle in listener.listening { sockets.remove(handle); }
                    for (handle, ..) in &listener.ready { sockets.get_mut::<tcp::Socket>(*handle).abort(); }
                }
                // Connections set up and never accepted are reset.
                for (handle, ..) in listener.ready { self.retire_tcp(slot.link, handle, now); }
                mind::println!("[NETSTACK] PORT {} NO LONGER LISTENS", listener.port);
            }
        }
    }
    // Whether `owner` may hold one more socket and the table has a free slot.
    fn check_room(&self, owner: (u64, u16)) -> Result<(), Error> {
        self.admit(owner).map_err(|why| { Self::log_bound(owner, why); Error::Limit })
    }
    // socket.wit 2.9 `tcp-listen`, once the grant may: on loopback if `local` (2.14), else on the default card.
    fn listen(&mut self, owner: (u64, u16), port: u16, backlog: u8, local: bool) -> Result<u32, Error> {
        if port == 0 || !(1..=listen::BACKLOG_MAX).contains(&backlog) { return Err(Error::Invalid); }
        let link = if local { LOOP } else { self.route(0).ok_or(Error::NoNetwork)? };
        listen::admit(port, backlog, self.listeners.iter().flatten().map(|l| (l.port, l.listening.len()))).map_err(|refusal| match refusal {
            listen::Refusal::Invalid => Error::Invalid,
            listen::Refusal::Taken => Error::Refused,
            listen::Refusal::Limit => Error::Limit,
        })?;
        self.check_room(owner)?;
        let listener = Listener::new(self.sockets(link), port, backlog, TCP_LISTEN).ok_or(Error::Invalid)?;
        // take() drops the first handle if it fails; the others go with it.
        let index = match self.take(owner, Kind::Listen, link, listener.listening[0]) {
            Ok(index) => index,
            Err(error) => { for &handle in &listener.listening[1..] { self.sockets(link).remove(handle); } return Err(error); }
        };
        self.listeners[index] = Some(listener);
        Ok(self.id(index))
    }
    // socket.wit 2.9 `tcp-accept`: the oldest connection set up on listener `id`, taken out as a connected socket.
    fn accept(&mut self, id: u32, owner: (u64, u16)) -> Result<socket::Accepted, Error> {
        let (index, slot) = self.slot(id, owner, Kind::Listen)?;
        let listener = self.listeners[index].as_ref().ok_or(Error::NoSocket)?;
        let Some(&(handle, address, port)) = listener.ready.first() else { return Err(Error::Again) };
        self.check_room(owner)?;
        let listening_port = listener.port;
        self.listeners[index].as_mut().map(|l| l.ready.remove(0));
        let socket = self.take(owner, Kind::Tcp, slot.link, handle)?;
        let [a, b, c, d] = address.to_be_bytes();
        mind::println!("[NETSTACK] PORT {} ACCEPTED {}.{}.{}.{}:{} FOR PID {} (BADGE {}), SOCKET {}", listening_port, a, b, c, d, port, owner.0, owner.1, self.id(socket));
        Ok(socket::Accepted { socket: self.id(socket), address, port })
    }
    // Each listener's sockets once the interfaces ran (socket.wit 2.9): a peer is kept if `admits` (the socket's owner,
    // its port, the peer's address), else reset at once and logged (listen.rs).
    fn listen_turn(&mut self, admits: &dyn Fn((u64, u16), u16, u32) -> bool) {
        let now = now_ms();
        for index in 0..SOCKETS {
            let (Some(slot), Some(listener)) = (self.slots[index], self.listeners[index].as_mut()) else { continue };
            let Some(sockets) = sockets_in(&mut self.links, &mut self.lo, slot.link) else { continue };
            let (owner, port, closing) = (slot.owner, listener.port, &mut self.closing);
            listener.turn(sockets, TCP_LISTEN, |address| admits(owner, port, address), |handle, address, peer| {
                closing.push((slot.link, handle, now));
                let [a, b, c, d] = address.to_be_bytes();
                mind::println!("[NETSTACK] PORT {} REFUSED {}.{}.{}.{}:{} (BADGE {}): NOT A NETWORK ITS GRANT NAMES", port, a, b, c, d, peer, owner.1);
            });
            // The slot's handle names one of its sockets that lives.
            if let Some(handle) = listener.handle() {
                if let Some(slot) = self.slots[index].as_mut() { slot.handle = handle; }
            }
        }
    }
    // The open sockets after skipping `start` matching entries (`only` its badge's, None every one), for
    // socket.wit 2.4 `sockets`.
    fn list(&self, start: u32, only: Option<u16>) -> List<socket::SocketInfo, 32> {
        let mut list = List::default();
        let mut skipped = 0usize;
        for index in 0..SOCKETS {
            let Some(slot) = self.slots[index] else { continue };
            if only.is_some_and(|badge| badge != slot.owner.1) { continue; }
            let Some(sockets) = self.sockets_ref(slot.link) else { continue };
            if skipped < start as usize { skipped += 1; continue; }
            let (protocol, local_port, remote, state) = match slot.kind {
                Kind::Udp => (Protocol::Udp, sockets.get::<udp::Socket>(slot.handle).endpoint().port, None, socket::TcpState::None),
                Kind::Tcp => {
                    let tcp = sockets.get::<tcp::Socket>(slot.handle);
                    (Protocol::Tcp, tcp.local_endpoint().map_or(0, |e| e.port), tcp.remote_endpoint(), tcp_state(tcp.state()))
                }
                Kind::Listen => (Protocol::Tcp, self.listeners[index].as_ref().map_or(0, |l| l.port), None, socket::TcpState::Listen),
            };
            let (remote_address, remote_port) = remote.map_or((0, 0), |e| { let IpAddress::Ipv4(address) = e.addr; (u32::from(address), e.port) });
            let info = socket::SocketInfo { id: self.id(index), protocol, card: slot.link as u8, local_port, remote_address, remote_port, state,
                                            pid: slot.owner.0, badge: slot.owner.1, sent: slot.sent, received: slot.received };
            if !list.push(info) { break; }
        }
        list
    }
    // Sockets of clients that ended.
    // A stream that stops: its client read bytes, asked again within a second and got nothing for STALL_MS. Named
    // once, with what smoltcp holds, and again when bytes come (801-NET-0088); an empty queue means nothing arrived.
    fn watch(&mut self, index: usize, result: &Result<usize, Error>) {
        let Some(mut slot) = self.slots[index] else { return };
        let now = now_ms();
        match result {
            Ok(n) if *n > 0 => {
                if slot.stalled { mind::println!("[NETSTACK] TCP SOCKET {}: BYTES AGAIN AFTER {} MS", index + 1, now - slot.got); }
                slot.got = now; slot.waiting = 0; slot.stalled = false;
            }
            Err(Error::Again) if slot.waiting == 0 => slot.waiting = now,
            Err(Error::Again) if !slot.stalled && slot.got != 0 && slot.waiting - slot.got <= 1000 && now - slot.got >= STALL_MS => {
                let socket = self.sockets(slot.link).get::<tcp::Socket>(slot.handle);
                let peer = socket.remote_endpoint().map(|e| alloc::format!("{}", e)).unwrap_or_else(|| alloc::string::String::from("?"));
                mind::println!("[NETSTACK] TCP SOCKET {} TO {}: NOTHING RECEIVED FOR {} MS WHILE ITS CLIENT READS ({}, QUEUE {} OF {}, {} BYTES UNSENT)",
                               index + 1, peer, now - slot.got, socket.state(), socket.recv_queue(), socket.recv_capacity(), socket.send_queue());
                slot.stalled = true;
            }
            _ => return,
        }
        self.slots[index] = Some(slot);
    }

    // A send that stops (801-NET-0093): bytes queued and none acknowledged for STALL_MS. Named once, with the segments
    // handed to the card for it since the last acknowledged byte, those it refused, those sent again and when, and the
    // peer's last window field; and again when bytes are acknowledged. Once a minute each card's frames refused, its
    // segments sent again and what they waited (000-NET-0140), and the visits passed over.
    fn watch_sends(&mut self, now: u64) {
        for index in 0..SOCKETS {
            let Some(mut slot) = self.slots[index] else { continue };
            if slot.kind != Kind::Tcp { continue; }
            let Some(sockets) = self.sockets_ref(slot.link) else { continue };
            let socket = sockets.get::<tcp::Socket>(slot.handle);
            let queued = socket.send_queue() as u64;
            let acked = slot.sent.saturating_sub(queued);
            let entry = match (socket.local_endpoint(), socket.remote_endpoint()) {
                (Some(ours), Some(peer)) => { let IpAddress::Ipv4(address) = peer.addr; seen(flow(address.octets(), peer.port, ours.port)) }
                _ => None,
            };
            let again = entry.map(|e| e.sent.read()).filter(|r| r.again > 0);
            let counts = entry.map_or([0; 3], Seen::counts);
            if acked != slot.acked || queued == 0 || slot.acked_ms == 0 {
                if slot.quiet {
                    match again {
                        Some(again) => mind::println!("[NETSTACK] TCP SOCKET {}: BYTES ACKNOWLEDGED AGAIN AFTER {} MS; SEGMENTS {}", index + 1, now - slot.acked_ms, again),
                        None => mind::println!("[NETSTACK] TCP SOCKET {}: BYTES ACKNOWLEDGED AGAIN AFTER {} MS", index + 1, now - slot.acked_ms),
                    }
                }
                if let Some(entry) = entry { entry.sent.clear(); }
                (slot.acked, slot.acked_ms, slot.quiet, slot.since) = (acked, now, false, counts);
            } else if !slot.quiet && now - slot.acked_ms >= STALL_MS {
                let peer = socket.remote_endpoint().map(|e| alloc::format!("{}", e)).unwrap_or_else(|| alloc::string::String::from("?"));
                let window = match entry.map(|e| (e.window.load(Ordering::Relaxed), e.window_ms.load(Ordering::Relaxed))) {
                    Some((field, at)) if at != 0 => alloc::format!("{} ({} MS AGO)", field, now.saturating_sub(at)),
                    _ => alloc::string::String::from("NONE SEEN"),
                };
                // Two lines or three: a record of logd's keeps 200 bytes, and one line lost its end there (000-NET-0140).
                mind::println!("[NETSTACK] TCP SOCKET {} TO {}: NOTHING ACKNOWLEDGED FOR {} MS WITH {} BYTES QUEUED ({})", index + 1, peer, now - slot.acked_ms, queued, socket.state());
                mind::println!("[NETSTACK] TCP SOCKET {}: SINCE THE LAST BYTE ACKNOWLEDGED, {} SEGMENTS HANDED TO THE CARD, {} WITH DATA, {} REFUSED; THE PEER'S LAST WINDOW FIELD {}",
                               index + 1, counts[0].saturating_sub(slot.since[0]), counts[1].saturating_sub(slot.since[1]), counts[2].saturating_sub(slot.since[2]), window);
                if let Some(again) = again { mind::println!("[NETSTACK] TCP SOCKET {}: SEGMENTS {}", index + 1, again); }
                slot.quiet = true;
            }
            self.slots[index] = Some(slot);
        }
        if now / 60_000 == self.minute { return; }
        self.minute = now / 60_000;
        for card in 0..CARDS {
            if self.links[card].is_none() { continue; }
            let (sends, counts) = (SENDS[card].read(), [self.turn.passed[card], self.turn.charged_ms[card], IPC_MS[card].load(Ordering::Relaxed), AGAIN[card][0].load(Ordering::Relaxed), AGAIN[card][1].load(Ordering::Relaxed), self.turn.spares[card], self.turn.beside[card]]);
            let (minute, [passed, charged, ipc, again, waited, spares, beside]) = (sends.since(self.counted[card].0), [0, 1, 2, 3, 4, 5, 6].map(|i| counts[i].saturating_sub(self.counted[card].1[i])));
            self.counted[card] = (sends, counts);
            if minute.any() || passed > 0 {
                mind::println!("[NETSTACK] CARD {} IN THE LAST MINUTE: {}, {} VISITS PASSED OVER ({} MS IN {} S), {} MS CARD IPC, {} MS INTERFACE",
                               card, minute, passed, turn::CARD_MS, turn::WINDOW_MS / 1000, ipc, charged.saturating_sub(ipc));
            }
            // A line of its own: a record of logd's keeps 200 bytes, and the one above is near that.
            let longest = LONGEST_MS[card].swap(0, Ordering::Relaxed);
            if longest >= turn::CALL_MS as u64 / 2 { mind::println!("[NETSTACK] CARD {} IN THE LAST MINUTE: A CALL TO ITS DRIVER TOOK {} MS (NONE IS BEGUN WITH LESS THAN {} MS LEFT)", card, longest, turn::CALL_MS); }
            if spares > 0 { mind::println!("[NETSTACK] CARD {} IN THE LAST MINUTE: {} SPARE VISITS PAST ITS SHARE, {} MS EACH AT MOST, {} OF THEM BESIDE A CLIENT THAT ASKED", card, spares, turn::SPARE_MS, beside); }
            if again > 0 { mind::println!("[NETSTACK] CARD {} IN THE LAST MINUTE: {} TCP SEGMENTS SENT AGAIN, AFTER {} MS WITH NOTHING SENT", card, again, waited); }
        }
    }

    fn reap(&mut self) {
        for index in 0..SOCKETS {
            if let Some(slot) = self.slots[index] { if !mind::process::alive(slot.owner.0) { self.free(index); } }
        }
    }

    fn udp_socket() -> udp::Socket<'static> {
        udp::Socket::new(udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; UDP_PACKETS], vec![0; UDP_BUFFER]),
                         udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; UDP_PACKETS], vec![0; UDP_BUFFER]))
    }

    // A UDP socket follows its datagrams: it moves to the interface the next destination is routed through.
    fn udp_link(&mut self, index: usize, address: u32) -> Result<SocketHandle, Error> {
        let slot = self.slots[index].ok_or(Error::NoSocket)?;
        if loopback(address) { return Err(Error::Unreachable); }
        let link = self.route(address).ok_or(Error::NoNetwork)?;
        if link == slot.link { return Ok(slot.handle); }
        let socket = self.sockets(slot.link).remove(slot.handle);
        let handle = self.sockets(link).add(socket);
        self.slots[index] = Some(Slot { link, handle, ..slot });
        Ok(handle)
    }

    // An echo request on a socket of its own, bound to an identifier of its own; returns the link, the socket, the
    // identifier and sequence its reply carries, and its deadline.
    fn ping(&mut self, address: u32, timeout: u32, size: u16, pattern: Pattern) -> Result<(usize, SocketHandle, u16, u16, u64), Error> {
        if size > ECHO_MAX { return Err(Error::Invalid); }
        if loopback(address) { return Err(Error::Unreachable); }
        let link = self.route(address).ok_or(Error::NoNetwork)?;
        if self.waiting.iter().filter(|w| matches!(w, Waiting::Ping { .. })).count() >= PINGS { return Err(Error::Again); }
        self.sequence = self.sequence.wrapping_add(1);
        let (ident, sequence) = (ICMP_IDENT.wrapping_add(self.sequence), self.sequence);
        let length = 8 + size as usize;
        let mut packet = vec![0u8; length];
        packet[0] = 8; packet[4..6].copy_from_slice(&ident.to_be_bytes()); packet[6..8].copy_from_slice(&sequence.to_be_bytes());
        for (i, byte) in packet[8..].iter_mut().enumerate() { *byte = pattern.at(i); }
        let sum = dns::checksum(&packet); packet[2..4].copy_from_slice(&sum.to_be_bytes());
        let mut echo = icmp::Socket::new(icmp::PacketBuffer::new(vec![icmp::PacketMetadata::EMPTY; 2], vec![0; 2 * length]),
                                         icmp::PacketBuffer::new(vec![icmp::PacketMetadata::EMPTY; 1], vec![0; length]));
        echo.bind(icmp::Endpoint::Ident(ident)).map_err(|_| Error::Again)?;
        echo.send_slice(&packet, ip(address)).map_err(|_| Error::Again)?;
        let handle = self.sockets(link).add(echo);
        Ok((link, handle, ident, sequence, now_ms() + timeout.clamp(100, 30_000) as u64))
    }

    fn set_resolver(&mut self, address: u32, port: u16) -> Result<(), Error> {
        if address == 0 && port == 0 { self.resolver = None; return Ok(()); }
        if address == 0 || port == 0 || loopback(address) { return Err(Error::Invalid); }
        self.resolver = Some((address, port));
        Ok(())
    }

    fn configured_resolver(&self) -> (u32, u16) { self.resolver.unwrap_or((self.dns(), 53)) }

    fn resolve(&mut self, name: &str, server: u32, port: u16, timeout: u32) -> Result<(usize, SocketHandle, u16, u64, Vec<u8>, IpEndpoint), Error> {
        let primary = self.route(0).ok_or(Error::NoNetwork)?;
        let (server, port) = if server != 0 {
            (server, if port == 0 { 53 } else { port })
        } else if let Some((addr, cfg_port)) = self.resolver {
            (addr, if port == 0 { cfg_port } else { port })
        } else {
            (u32::from(self.link(primary).dns.ok_or(Error::NoNetwork)?), if port == 0 { 53 } else { port })
        };
        if loopback(server) { return Err(Error::Unreachable); }
        let link = self.route(server).ok_or(Error::NoNetwork)?;
        let id = mind::time::rdtsc() as u16;
        let mut query = [0u8; 512];
        let len = dns::query(name, id, &mut query).ok_or(Error::Invalid)?;
        let mut socket = Self::udp_socket();
        let local = self.port();
        socket.bind(local).map_err(|_| Error::Limit)?;
        let server = IpEndpoint::new(ip(server), port);
        socket.send_slice(&query[..len], server).map_err(|_| Error::Again)?;
        Ok((link, self.sockets(link).add(socket), id, now_ms() + timeout.clamp(100, 30_000) as u64, query[..len].to_vec(), server))
    }

    // The default interface's configuration (idl/socket.wit `config`).
    fn config(&self) -> Option<socket::Config> {
        let link = self.links[self.route(0)?].as_ref()?;
        let cidr = link.address?;
        Some(socket::Config { address: u32::from(cidr.address()), prefix: cidr.prefix_len(), gateway: link.gateway.map_or(0, u32::from), dns: link.dns.map_or(0, u32::from), mac: link.mac, dhcp: link.leased })
    }
    // The DNS server of the default interface, as 0 without one.
    fn dns(&self) -> u32 { self.config().map_or(0, |c| c.dns) }

    // Answers one request; returns the bytes it moved (sent, received). `source` tells which datagrams the client may see,
    // `local` which ports it listens on loopback.
    fn handle(&mut self, request: socket::Request, call: wire::Call, owner: (u64, u16), source: &dyn Fn(u32, u16) -> bool, local: &dyn Fn(u16) -> bool) -> (usize, usize) {
        let mut moved = (0, 0);
        // The socket the request moves data through: what it moved is counted on it too (socket.wit 2.4).
        let through = match &request {
            socket::Request::UdpSend { socket: id, .. } | socket::Request::UdpReceive { socket: id } | socket::Request::TcpSend { socket: id, .. }
            | socket::Request::TcpReceive { socket: id, .. } => Some(*id),
            _ => None,
        };
        let _ = match request {
            socket::Request::Sockets { start } => {
                let only = (owner.1 != BADGE_OPERATOR).then_some(owner.1);
                let list = self.list(start, only);
                socket::reply_sockets(call, Ok(list.as_slice()))
            }
            socket::Request::Config => socket::reply_config(call, self.config().as_ref().ok_or(Error::NoNetwork)),
            socket::Request::Interfaces => {
                let mut list = List::<socket::Interface, 4>::default();
                for link in self.links.iter().flatten() { list.push(link.describe()); }
                socket::reply_interfaces(call, Ok(list.as_slice()))
            }
            socket::Request::Prefer { card } => socket::reply_prefer(call, self.prefer(card)),
            socket::Request::Withdraw { cards } => {
                let by = if matches!(policy::access(owner.1), Access::Operator) { "THE OPERATOR" } else { "THE POLICY" };
                socket::reply_withdraw(call, self.withdraw(cards, by))
            }
            socket::Request::Withdrawn => socket::reply_withdrawn(call, Ok(self.off)),
            socket::Request::Cards => socket::reply_cards(call, Ok(self.cards().as_slice())),
            socket::Request::Offload { enable } => {
                OFFLOAD.store(enable, Ordering::Relaxed);
                let mut cards = 0;
                for link in self.links.iter_mut().flatten() { link.card.offload = enable && link.card.offers; cards |= (link.card.offload as u32) << link.card.index; }
                mind::println!("[NETSTACK] CHECKSUM OFFLOAD {} (CARDS {:#b})", if enable { "ON" } else { "OFF" }, cards);
                socket::reply_offload(call, Ok(cards))
            }
            socket::Request::Ping { address, timeout_ms } => {
                let result = self.echo(call, address, timeout_ms, 8, Pattern::default(), false);
                if result.is_ok() { moved = (16, 16); }
                result.map(drop)
            }
            socket::Request::PingWith { address, timeout_ms, size, pattern } => {
                let pattern = if pattern.is_empty() { Pattern::default() } else { Pattern::new(pattern.as_slice()) };
                let result = self.echo(call, address, timeout_ms, size, pattern, true);
                // Its request's bytes and as many for the reply, counted when it is sent (socket.wit 2.6).
                if result.is_ok() { moved = (8 + size as usize, 8 + size as usize); }
                result.map(drop)
            }
            socket::Request::Resolve { name, server, port, timeout_ms } => match self.resolve(name.as_str(), server, port, timeout_ms) {
                Ok((link, handle, id, deadline, query, server)) => self.wait(call, |call| Waiting::Resolve { call, link, handle, id, deadline, query, server, sent: now_ms() }),
                Err(error) => socket::reply_resolve(call, Err(error)),
            },
            socket::Request::UdpOpen { port } => {
                let mut socket = Self::udp_socket();
                let port = if port == 0 { self.port() } else { port };
                let result = match (socket.bind(port), self.route(0)) {
                    (Err(_), _) => Err(Error::Invalid),
                    (Ok(()), None) => Err(Error::NoNetwork),
                    (Ok(()), Some(link)) => { let handle = self.sockets(link).add(socket); self.take(owner, Kind::Udp, link, handle).map(|index| self.id(index)) }
                };
                socket::reply_udp_open(call, result)
            }
            socket::Request::UdpSend { socket: id, address, port, data } => {
                let result = self.slot(id, owner, Kind::Udp).and_then(|(index, _)| {
                    let handle = self.udp_link(index, address)?;
                    let link = self.slots[index].map_or(0, |s| s.link);
                    self.sockets(link).get_mut::<udp::Socket>(handle).send_slice(data, IpEndpoint::new(ip(address), port)).map_err(|_| Error::Again)
                });
                if result.is_ok() { moved.0 = data.len(); }
                socket::reply_udp_send(call, result)
            }
            socket::Request::UdpReceive { socket: id } => {
                let mut datagram = socket::Datagram { address: 0, port: 0, data: List::default() };
                let result = self.slot(id, owner, Kind::Udp).and_then(|(_, slot)| {
                    let (data, meta) = self.sockets(slot.link).get_mut::<udp::Socket>(slot.handle).recv().map_err(|_| Error::Again)?;
                    let IpAddress::Ipv4(from) = meta.endpoint.addr;
                    if !source(u32::from(from), meta.endpoint.port) { return Err(Error::Again); } // a source the grant does not name: dropped
                    moved.1 = data.len();
                    datagram.address = u32::from(from); datagram.port = meta.endpoint.port;
                    datagram.data = List::from_slice(&data[..data.len().min(1472)]).unwrap_or_default();
                    Ok(())
                });
                socket::reply_udp_receive(call, result.map(|()| &datagram))
            }
            socket::Request::TcpConnect { address, port, timeout_ms } => match self.begin(address, port, owner) {
                Ok(index) => { let deadline = now_ms() + timeout_ms.clamp(100, 60_000) as u64; self.wait(call, |call| Waiting::Connect { call, index, deadline }) }
                Err(error) => socket::reply_tcp_connect(call, Err(error)),
            },
            // Begun and answered at once (2.13, 801-NET-0110): the caller asks `tcp-opened` and keeps its own deadline.
            socket::Request::TcpOpen { address, port } => socket::reply_tcp_open(call, self.begin(address, port, owner).map(|index| self.id(index))),
            socket::Request::TcpOpened { socket: id } => {
                let result = self.slot(id, owner, Kind::Tcp).and_then(|(_, slot)| match self.sockets(slot.link).get_mut::<tcp::Socket>(slot.handle).state() {
                    tcp::State::SynSent | tcp::State::SynReceived => Err(Error::Again),
                    tcp::State::Closed => Err(Error::Refused),
                    _ => Ok(()),
                });
                socket::reply_tcp_opened(call, result)
            }
            socket::Request::TcpSend { socket: id, data } => {
                let result = self.slot(id, owner, Kind::Tcp).and_then(|(_, slot)| {
                    let socket = self.sockets(slot.link).get_mut::<tcp::Socket>(slot.handle);
                    if !socket.may_send() { return Err(Error::Closed); }
                    socket.send_slice(data).map(|n| n as u32).map_err(|_| Error::Closed)
                });
                if let Ok(n) = result { moved.0 = n as usize; }
                socket::reply_tcp_send(call, result)
            }
            socket::Request::TcpReceive { socket: id, length } => {
                let mut buffer = [0u8; 4096];
                let result = self.slot(id, owner, Kind::Tcp).and_then(|(index, slot)| {
                    let socket = self.sockets(slot.link).get_mut::<tcp::Socket>(slot.handle);
                    let full = socket.recv_queue() == socket.recv_capacity();
                    let result = if socket.can_recv() {
                        let want = (length as usize).clamp(1, buffer.len());
                        socket.recv_slice(&mut buffer[..want]).map_err(|_| Error::Closed)
                    } else if !socket.may_recv() { Err(Error::Closed) } else { Err(Error::Again) };
                    self.watch(index, &result);
                    if let (Ok(n), Some(slot)) = (&result, self.slots[index].as_mut()) { if *n > 0 { slot.reads += 1; slot.full += full as u32; } }
                    result
                });
                if let Ok(n) = result { moved.1 = n; }
                socket::reply_tcp_receive(call, result.map(|n| &buffer[..n]))
            }
            // A listening socket on the default card (socket.wit 2.9), or on loopback (2.14): the backlog's sockets listen at once.
            socket::Request::TcpListen { port, backlog } => {
                let on_loopback = local(port);
                let result = self.listen(owner, port, backlog, on_loopback);
                if let Ok(id) = result { mind::println!("[NETSTACK] PORT {} LISTENS{} FOR PID {} (BADGE {}), BACKLOG {}, SOCKET {}", port, if on_loopback { " ON LOOPBACK" } else { "" }, owner.0, owner.1, backlog, id); }
                socket::reply_tcp_listen(call, result)
            }
            // The oldest connection set up on it, as a connected socket of the same client (socket.wit 2.9).
            socket::Request::TcpAccept { listener: id } => {
                let result = self.accept(id, owner);
                socket::reply_tcp_accept(call, result.as_ref().map_err(|e| *e))
            }
            socket::Request::Close { socket: id } => {
                let result = self.slot(id, owner, Kind::Udp).or_else(|_| self.slot(id, owner, Kind::Tcp)).or_else(|_| self.slot(id, owner, Kind::Listen))
                    .map(|(index, _)| self.free(index));
                socket::reply_close(call, result)
            }
            // Policy requests are answered in main.
            _ => Ok(()),
        };
        if let Some(id) = through {
            let index = (id & 0xFF) as usize;
            if let Some(slot) = (1..=SOCKETS).contains(&index).then(|| self.slots[index - 1].as_mut()).flatten().filter(|s| s.owner == owner) {
                slot.sent += moved.0 as u64;
                slot.received += moved.1 as u64;
            }
        }
        moved
    }

    /// Closes every socket held with `badge`; returns how many.
    fn close_badge(&mut self, badge: u16) -> u32 {
        let mut closed = 0;
        for index in 0..SOCKETS { if self.slots[index].is_some_and(|s| s.owner.1 == badge) { self.free(index); closed += 1; } }
        closed
    }
    fn close_owner(&mut self, owner: (u64, u16)) {
        for index in 0..SOCKETS { if self.slots[index].is_some_and(|s| s.owner == owner) { self.free(index); } }
    }
    fn sockets_of(&self, badge: u16) -> u32 { self.slots.iter().flatten().filter(|s| s.owner.1 == badge).count() as u32 }

    // Parks a call that waits for the network; it is answered from `poll`.
    // A TCP connection to `address`:`port` begun for `owner`: its slot, set up once its state is established.
    fn begin(&mut self, address: u32, port: u16, owner: (u64, u16)) -> Result<usize, Error> {
        let link = if loopback(address) { LOOP } else { self.route(address).ok_or(Error::NoNetwork)? };
        let socket = stream::socket(TCP_RECEIVE).ok_or(Error::Limit)?;
        let local = self.port();
        let (iface, sockets) = if link == LOOP { (&mut self.lo.iface, &mut self.lo.sockets) } else { let l = self.link(link); (&mut l.iface, &mut l.sockets) };
        let handle = sockets.add(socket);
        let connected = sockets.get_mut::<tcp::Socket>(handle).connect(iface.context(), IpEndpoint::new(ip(address), port), local);
        let taken = connected.map_err(|_| Error::Invalid).and_then(|()| self.take(owner, Kind::Tcp, link, handle));
        if taken.is_err() {
            let sockets = &mut self.sockets(link);
            if sockets.iter().any(|(h, _)| h == handle) { sockets.remove(handle); }
        }
        taken
    }

    fn wait(&mut self, mut call: wire::Call, make: impl FnOnce(wire::Call) -> Waiting) -> mind::sys::Result<()> {
        call.defer()?;
        self.waiting.push(make(call));
        Ok(())
    }

    // An echo request answered later (`ping`, or `ping-with` when `with`); its socket goes if the call cannot wait.
    fn echo(&mut self, call: wire::Call, address: u32, timeout: u32, size: u16, pattern: Pattern, with: bool) -> mind::sys::Result<()> {
        match self.ping(address, timeout, size, pattern) {
            Ok((link, handle, ident, sequence, deadline)) => {
                let waited = self.wait(call, |call| Waiting::Ping { call, link, handle, ident, sequence, sent: mind::time::monotonic_ns(), deadline, with, size, pattern });
                if waited.is_err() { self.sockets(link).remove(handle); }
                waited
            }
            Err(error) if with => socket::reply_ping_with(call, Err(error)),
            Err(error) => socket::reply_ping(call, Err(error)),
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    // Drivers may start later (or not at all, without a card): each absent one is asked again every second.
    let mut stack = Box::new(Stack::new());
    let mut scratch: Box<[u8; socket::REQUEST_MAX]> = vec![0u8; socket::REQUEST_MAX].into_boxed_slice().try_into().unwrap();
    let mut reaped = 0u64;
    let mut policy = Policy::default();
    let mut questions = questions::Questions::default();
    // Each card's own `wait` is held by a thread, so that a frame is read when it comes and not at the next look (205-NET-0146).
    let mut waits = HeldWaits::<CARDS>::new(Endpoint::SERVICE, mind::network::BADGE_LOOP, |card| matches!(net::wait(Endpoint(DRIVERS[card])), Ok(frames) if frames > 0)).keeping();
    let (mut read, mut woken) = ([(0u64, 0u64); CARDS], [false; CARDS]);
    let mut asked = false;
    loop {
        // One shared driver budget, then a client receive opportunity (550-NET-0032).
        stack.poll(core::mem::take(&mut asked));
        let read_ns = mind::time::monotonic_ns();
        for card in 0..CARDS {
            if waits.want(card, stack.links[card].as_ref().is_some_and(|link| !link.off)).is_err() { mind::println!("[NETSTACK] CARD {}: NO THREAD FOR ITS WAIT, LOOKED AT EVERY {} MS", card, POLL_MS); }
            // A card passed over, its budget spent, keeps its thread waiting until its next visit.
            if stack.visited & 1 << card != 0 {
                let (frames, sent) = (RECEIVED_FRAMES[card].load(Ordering::Relaxed), SENDS[card].taken());
                let (before, sent_before) = core::mem::replace(&mut read[card], (frames, sent));
                waits.moved(card, (frames - before + sent - sent_before) as u32, read_ns);
                let brought = frames != before;
                if brought && waits.held(card) && !core::mem::replace(&mut woken[card], true) { mind::println!("[NETSTACK] CARD {}: WOKEN BY ITS DRIVER WHEN A FRAME COMES", card); }
                waits.read(card, brought);
            }
        }
        let now = read_ns / 1_000_000;
        // Connections peers set up on listening sockets: the operator's from anywhere, a grant's from its networks.
        stack.listen_turn(&|owner: (u64, u16), port: u16, peer: u32| match policy::access(owner.1) {
            Access::Operator => true,
            Access::Grant(grant) => policy.admits(grant, port, peer, now),
            _ => false,
        });
        if now - reaped >= 1000 { reaped = now; stack.reap(); stack.watch_sends(now); }
        // Grants that ran out of time or volume lose their flows.
        for badge in policy.ended(now) {
            let closed = stack.close_badge(badge);
            questions.forget(badge);
            mind::println!("[NETSTACK] GRANT {} ENDED, {} SOCKETS CLOSED", badge, closed);
        }
        // A short batch never waits the idle poll interval when its sender stops, nor does a busy card passed over.
        let wait = if stack.turn.owes(now) || stack.links.iter().flatten().any(|l| !l.off && l.card.wake.deferred()) { 1 } else { POLL_MS };
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED, waits.period(wait, read_ns)) else { waits.quiet(); continue };
        if waits.take(&request) { stack.turn.moved(request.data[0].min(CARDS - 1), now_ms()); continue; }
        asked = true;
        let owner = (request.sender, request.badge);
        let (decoded, call) = match socket::decode(&request, RECEIVED, &mut scratch) { Ok(decoded) => decoded, Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; } };
        let now = now_ms();
        let badge = owner.1;
        // Policy requests: only from the broker's control client.
        match decoded {
            socket::Request::PolicySet { badge: grant, rules, seconds, bytes } => {
                let result = if matches!(policy::access(badge), Access::Policy) { policy.set(grant, rules.as_slice(), seconds, bytes, now) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_set(call, result); continue;
            }
            socket::Request::PolicyDrop { badge: grant } => {
                let result = if !matches!(policy::access(badge), Access::Policy) { Err(Error::Denied) } else if policy.drop(grant) { questions.forget(grant); Ok(stack.close_badge(grant)) } else { Err(Error::NotFound) };
                let _ = socket::reply_policy_drop(call, result); continue;
            }
            // Who may connect to a grant's listening sockets (socket.wit 2.9): only the broker sets it.
            socket::Request::PolicyListen { badge: grant, rules } => {
                let result = if matches!(policy::access(badge), Access::Policy) { policy.set_listen(grant, rules.as_slice()) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_listen(call, result); continue;
            }
            socket::Request::PolicyUsage { badge: grant } => {
                let sockets = stack.sockets_of(grant);
                let usage = if matches!(policy::access(badge), Access::Policy) { policy.usage(grant, now, sockets).ok_or(Error::NotFound) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_usage(call, usage.as_ref().map_err(|e| *e)); continue;
            }
            // A grant's question and its answer (socket.wit 2.8): asked by the grant, read and answered by the broker.
            socket::Request::Ask { host, port, why } => {
                let result = match policy::access(badge) {
                    Access::Grant(grant) => policy.check_caller_with(grant, owner.0, true, now, lookup_program)
                        .and_then(|()| questions.ask(grant, host.as_str(), port, why.as_str()).map_err(refusal)),
                    _ => Err(Error::Denied),
                };
                let _ = socket::reply_ask(call, result); continue;
            }
            socket::Request::Asked { id } => {
                let ruling = |state| match state {
                    questions::State::Pending => socket::Ruling { state: socket::QuestionState::Pending, address: 0 },
                    questions::State::Allowed(address) => socket::Ruling { state: socket::QuestionState::Allowed, address },
                    questions::State::Refused => socket::Ruling { state: socket::QuestionState::Refused, address: 0 },
                };
                let result = match policy::access(badge) {
                    Access::Grant(grant) => policy.check_caller_with(grant, owner.0, true, now, lookup_program).and_then(|()| questions.asked(grant, id).map(ruling).map_err(refusal)),
                    _ => Err(Error::NotFound),
                };
                let _ = socket::reply_asked(call, result.as_ref().map_err(|e| *e)); continue;
            }
            socket::Request::Questions => {
                let result = if matches!(policy::access(badge), Access::Policy) {
                    let mut list = List::<socket::Question, { questions::WAITING }>::default();
                    for q in questions.waiting() {
                        list.push(socket::Question { id: q.id, badge: q.badge, host: wire_text(&q.host), port: q.port, why: wire_text(&q.why) });
                    }
                    Ok(list)
                } else { Err(Error::Denied) };
                let _ = socket::reply_questions(call, result.as_ref().map(|l| l.as_slice()).map_err(|e| *e)); continue;
            }
            // A grant's own rules (socket.wit 2.10): a service the policy gives its servers learns them (111-NET-0057).
            socket::Request::GrantRules => {
                let result = match policy::access(badge) {
                    Access::Grant(grant) => policy.check_caller_with(grant, owner.0, true, now, lookup_program).and_then(|()| policy.rules(grant, now)),
                    _ => Err(Error::Denied),
                };
                let _ = socket::reply_grant_rules(call, result); continue;
            }
            // A grant's host names (socket.wit 2.12): set by the broker, read by the grant (111-NET-0074).
            socket::Request::PolicyNames { badge: grant, names } => {
                let result = if matches!(policy::access(badge), Access::Policy) { policy.set_names(grant, names.as_slice()) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_names(call, result); continue;
            }
            socket::Request::PolicyAdd { badge: grant, rules } => {
                let result = if matches!(policy::access(badge), Access::Policy) { policy.add_rules(grant, rules.as_slice()) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_add(call, result); continue;
            }
            socket::Request::GrantNames => {
                let result = match policy::access(badge) {
                    Access::Grant(grant) => policy.check_caller_with(grant, owner.0, true, now, lookup_program).and_then(|()| policy.names(grant, now)),
                    _ => Err(Error::Denied),
                };
                let _ = socket::reply_grant_names(call, result); continue;
            }
            // Where a grant's proxy listens (socket.wit 2.15): set by the broker in the proxy-only mode, read by the grant (104000-NET-0121).
            socket::Request::PolicyProxy { badge: grant, proxy } => {
                let result = if matches!(policy::access(badge), Access::Policy) { policy.set_proxy(grant, proxy) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_proxy(call, result); continue;
            }
            socket::Request::GrantProxy => {
                let result = match policy::access(badge) {
                    // Not only the grant's own task: `tls` asks on a flow lent to it (2.18, 104000-NET-0123).
                    Access::Grant(grant) => policy.check_caller_with(grant, owner.0, false, now, lookup_program).and_then(|()| policy.proxy(grant, now)),
                    _ => Err(Error::Denied),
                };
                let _ = socket::reply_grant_proxy(call, result.as_ref().map_err(|e| *e)); continue;
            }
            // A name asked of the configured server by a grant with a proxy: the proxy looks it up (2.18, 104000-NET-0123).
            socket::Request::Resolve { server: 0, port: 0, .. } if matches!(policy::access(badge), Access::Grant(grant) if policy.has_proxy(grant, now)) => {
                let result = match policy::access(badge) { Access::Grant(grant) => policy.check_caller_with(grant, owner.0, true, now, lookup_program), _ => Err(Error::Denied) };
                let _ = socket::reply_resolve(call, result.map(|()| 0)); continue;
            }
            // The policy's resolver and a grant's task/program binding (socket.wit 2.16–2.17, 264-NET-0117, 264-LBD-0003).
            socket::Request::PolicyResolver { address, port } => {
                let result = if matches!(policy::access(badge), Access::Policy) { stack.set_resolver(address, port) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_resolver(call, result); continue;
            }
            socket::Request::PolicyBind { badge: grant, pid } => {
                let result = if matches!(policy::access(badge), Access::Policy) {
                    policy.bind(grant, pid).map(|displaced| if let Some(old) = displaced { stack.close_owner((old, grant)); })
                } else { Err(Error::Denied) };
                let _ = socket::reply_policy_bind(call, result); continue;
            }
            socket::Request::PolicyProgram { badge: grant, program } => {
                let result = if matches!(policy::access(badge), Access::Policy) { policy.bind_program(grant, program.as_str()) } else { Err(Error::Denied) };
                let _ = socket::reply_policy_program(call, result); continue;
            }
            socket::Request::GrantOwner => {
                let result = match policy::access(badge) { Access::Grant(grant) => policy.owner(grant, now), _ => Err(Error::Denied) };
                let _ = socket::reply_grant_owner(call, result); continue;
            }
            socket::Request::GrantAdmit { pid } => {
                let result = match policy::access(badge) {
                    Access::Grant(grant) => policy.admit(grant, pid, now, lookup_program),
                    _ => Err(Error::Denied),
                };
                let _ = socket::reply_grant_admit(call, result); continue;
            }
            socket::Request::Decide { id, address, allowed, once } => {
                let result = if !matches!(policy::access(badge), Access::Policy) { Err(Error::Denied) } else {
                    match questions.pending(id) {
                        None => Err(Error::NotFound),
                        Some((grant, port)) if allowed => policy.add_rule(grant, address, port, once, now)
                            .and_then(|()| questions.settle(id, questions::State::Allowed(address)).map_err(refusal)),
                        Some(_) => questions.settle(id, questions::State::Refused).map_err(refusal),
                    }
                };
                let _ = socket::reply_decide(call, result); continue;
            }
            _ => {}
        }
        // Flow requests: the operator may do anything, a grant what its rules name, nobody else anything.
        let configured = stack.configured_resolver();
        let direct = !matches!(decoded, socket::Request::TcpOpen { .. } | socket::Request::TcpOpened { .. } | socket::Request::TcpSend { .. }
                               | socket::Request::TcpReceive { .. } | socket::Request::TcpListen { .. } | socket::Request::TcpAccept { .. } | socket::Request::Close { .. });
        let allowed = match policy::access(badge) {
            Access::Operator => Ok(()),
            // The broker reads the DNS server and looks up the host names of the policy (socket.wit 2.3).
            // It also applies the policy's preferred card (socket.wit 2.5).
            // And it takes the cards its `card N off` lines name out of use (socket.wit 2.11).
            Access::Policy => if matches!(decoded, socket::Request::Config | socket::Request::Resolve { .. } | socket::Request::Prefer { .. } | socket::Request::Cards
                                          | socket::Request::Withdraw { .. } | socket::Request::Withdrawn) { Ok(()) } else { Err(Error::Denied) },
            Access::Grant(_) if matches!(decoded, socket::Request::Prefer { .. } | socket::Request::Withdraw { .. } | socket::Request::Offload { .. }) => Err(Error::Denied),
            Access::Nothing => Err(Error::Denied),
            Access::Grant(grant) => policy.check_caller_with(grant, owner.0, direct, now, lookup_program).and_then(|()| match &decoded {
                socket::Request::Config | socket::Request::Interfaces | socket::Request::Cards | socket::Request::Withdrawn => Ok(()),
                socket::Request::Ping { address, .. } | socket::Request::PingWith { address, .. } => policy.allows(grant, Protocol::Icmp, *address, 0, now),
                socket::Request::Resolve { server, port, .. } => policy.allows_resolve(grant, *server, *port, configured, now),
                socket::Request::UdpOpen { .. } => policy.allows(grant, Protocol::Udp, 0, 0, now),
                socket::Request::UdpSend { address, port, .. } => policy.allows(grant, Protocol::Udp, *address, *port, now),
                socket::Request::TcpConnect { address, port, .. } | socket::Request::TcpOpen { address, port } => policy.allows(grant, Protocol::Tcp, *address, *port, now),
                socket::Request::TcpListen { port, .. } => policy.may_listen(grant, *port, now),
                socket::Request::Close { .. } => Ok(()),
                _ => policy.alive(grant, now),
            }),
        };
        match allowed {
            Err(error) => {
                if matches!(decoded, socket::Request::Withdraw { .. }) {
                    mind::println!("[NETSTACK] WITHDRAW REFUSED FOR BADGE {} (PID {}): ONLY THE POLICY AND THE OPERATOR TAKE CARDS OUT OF USE", badge, owner.0);
                } else if matches!(error, Error::Denied) && matches!(policy::access(badge), Access::Grant(_)) { mind::println!("[NETSTACK] DENIED FOR GRANT {}", badge); }
                let _ = refuse(decoded, call, error);
            }
            Ok(()) => {
                let grant = match policy::access(badge) { Access::Grant(grant) => Some(grant), _ => None };
                if let (Some(grant), socket::Request::TcpConnect { address, port, .. } | socket::Request::TcpOpen { address, port }) = (grant, &decoded) { policy.audit(grant, *address, *port); policy.spend(grant, *address, *port); }
                let source = |address: u32, port: u16| grant.is_none_or(|g| policy.allows(g, Protocol::Udp, address, port, now).is_ok());
                let local = |port: u16| grant.is_some_and(|g| policy.listens_on_loopback(g, port));
                let (sent, received) = stack.handle(decoded, call, owner, &source, &local);
                if let Some(grant) = grant { policy.charge(grant, sent, received); }
            }
        }
    }
}

// Answers a request with `error` (no network card, or refused by the policy).
fn refuse(request: socket::Request, call: wire::Call, error: Error) -> mind::sys::Result<()> {
    match request {
        socket::Request::Config => socket::reply_config(call, Err(error)),
        socket::Request::Ping { .. } => socket::reply_ping(call, Err(error)),
        socket::Request::PingWith { .. } => socket::reply_ping_with(call, Err(error)),
        socket::Request::Resolve { .. } => socket::reply_resolve(call, Err(error)),
        socket::Request::UdpOpen { .. } => socket::reply_udp_open(call, Err(error)),
        socket::Request::UdpSend { .. } => socket::reply_udp_send(call, Err(error)),
        socket::Request::UdpReceive { .. } => socket::reply_udp_receive(call, Err(error)),
        socket::Request::TcpConnect { .. } => socket::reply_tcp_connect(call, Err(error)),
        socket::Request::TcpSend { .. } => socket::reply_tcp_send(call, Err(error)),
        socket::Request::TcpReceive { .. } => socket::reply_tcp_receive(call, Err(error)),
        socket::Request::Close { .. } => socket::reply_close(call, Err(error)),
        socket::Request::PolicySet { .. } => socket::reply_policy_set(call, Err(error)),
        socket::Request::PolicyDrop { .. } => socket::reply_policy_drop(call, Err(error)),
        socket::Request::PolicyUsage { .. } => socket::reply_policy_usage(call, Err(error)),
        socket::Request::Interfaces => socket::reply_interfaces(call, Err(error)),
        socket::Request::Offload { .. } => socket::reply_offload(call, Err(error)),
        socket::Request::Sockets { .. } => socket::reply_sockets(call, Err(error)),
        socket::Request::Prefer { .. } => socket::reply_prefer(call, Err(error)),
        socket::Request::Cards => socket::reply_cards(call, Err(error)),
        socket::Request::Ask { .. } => socket::reply_ask(call, Err(error)),
        socket::Request::Asked { .. } => socket::reply_asked(call, Err(error)),
        socket::Request::Questions => socket::reply_questions(call, Err(error)),
        socket::Request::Decide { .. } => socket::reply_decide(call, Err(error)),
        socket::Request::PolicyListen { .. } => socket::reply_policy_listen(call, Err(error)),
        socket::Request::TcpListen { .. } => socket::reply_tcp_listen(call, Err(error)),
        socket::Request::TcpAccept { .. } => socket::reply_tcp_accept(call, Err(error)),
        socket::Request::GrantRules => socket::reply_grant_rules(call, Err(error)),
        socket::Request::Withdraw { .. } => socket::reply_withdraw(call, Err(error)),
        socket::Request::Withdrawn => socket::reply_withdrawn(call, Err(error)),
        socket::Request::PolicyNames { .. } => socket::reply_policy_names(call, Err(error)),
        socket::Request::GrantNames => socket::reply_grant_names(call, Err(error)),
        socket::Request::PolicyAdd { .. } => socket::reply_policy_add(call, Err(error)),
        socket::Request::TcpOpen { .. } => socket::reply_tcp_open(call, Err(error)),
        socket::Request::TcpOpened { .. } => socket::reply_tcp_opened(call, Err(error)),
        socket::Request::PolicyProxy { .. } => socket::reply_policy_proxy(call, Err(error)),
        socket::Request::GrantProxy => socket::reply_grant_proxy(call, Err(error)),
        socket::Request::PolicyResolver { .. } => socket::reply_policy_resolver(call, Err(error)),
        socket::Request::PolicyBind { .. } => socket::reply_policy_bind(call, Err(error)),
        socket::Request::PolicyProgram { .. } => socket::reply_policy_program(call, Err(error)),
        socket::Request::GrantOwner => socket::reply_grant_owner(call, Err(error)),
        socket::Request::GrantAdmit { .. } => socket::reply_grant_admit(call, Err(error)),
    }
}

// The verified `<package>/<helper>` or boot-disk identity `loader` started `pid` as (`loader.wit` 1.13, `socket.wit` 2.17).
fn lookup_program(pid: u64) -> Option<mind::idl::codec::Text<64>> {
    if mind::dev::cap_info(SLOT_LOADER).0 != CAP_KIND_ENDPOINT { return None; }
    wire::with_timeout(800, || mind::idl::loader::program_of(Endpoint::LOADER, pid)).ok()?.ok()
}

// What a question's bookkeeping refused, as socket.wit names it (2.8).
fn refusal(refusal: questions::Refusal) -> Error {
    match refusal { questions::Refusal::Invalid => Error::Invalid, questions::Refusal::Limit => Error::Limit, questions::Refusal::NotFound => Error::NotFound }
}

// A string the stack kept, back into the wire's bounded text (it came in as one, so it fits).
fn wire_text<const N: usize>(text: &str) -> mind::idl::codec::Text<N> { mind::idl::codec::Text::new(text).unwrap_or_default() }

// smoltcp's TCP state as socket.wit 2.4 names it.
fn tcp_state(state: tcp::State) -> socket::TcpState {
    use socket::TcpState as S;
    match state {
        tcp::State::Closed => S::Closed, tcp::State::Listen => S::Listen, tcp::State::SynSent => S::SynSent, tcp::State::SynReceived => S::SynReceived,
        tcp::State::Established => S::Established, tcp::State::FinWait1 => S::FinWait1, tcp::State::FinWait2 => S::FinWait2,
        tcp::State::CloseWait => S::CloseWait, tcp::State::Closing => S::Closing, tcp::State::LastAck => S::LastAck, tcp::State::TimeWait => S::TimeWait,
    }
}
