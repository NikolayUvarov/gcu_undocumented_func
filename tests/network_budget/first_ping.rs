//! Host tests of the first echo request of a neighbour the stack does not know (netstack/src/first.rs, 550-NET-0154), on
//! smoltcp's own interface with an empty neighbour table. `Card` takes frames in the order netstack's card does.
#![allow(dead_code)]
extern crate alloc;

#[path = "../../netstack/src/first.rs"]
mod first;

use first::{First, KEPT_MS};
use smoltcp::iface::{Config, Interface, PollIngressSingleResult, SocketSet};
use smoltcp::phy::{self, ChecksumCapabilities, Device, DeviceCapabilities, Medium};
use smoltcp::socket::udp;
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpCidr, Ipv4Address};
use std::collections::VecDeque;

const OURS: [u8; 4] = [10, 0, 2, 15];
const PEER: [u8; 4] = [10, 0, 2, 77];
const GATEWAY: [u8; 4] = [10, 0, 2, 2];
const FAR: [u8; 4] = [192, 0, 2, 9];
const OUR_MAC: [u8; 6] = [2, 0, 0, 0, 0, 1];
const PEER_MAC: [u8; 6] = [2, 0, 0, 0, 0, 2];

// `keeps`: as netstack's card does; without it, as smoltcp alone.
struct Card { inbox: VecDeque<Vec<u8>>, outbox: Vec<Vec<u8>>, frame: [u8; 1514], first: First, keeps: bool, now: u64 }

struct Rx<'a>(&'a [u8]);
impl phy::RxToken for Rx<'_> {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R { f(self.0) }
}
struct Tx<'a> { outbox: &'a mut Vec<Vec<u8>>, first: Option<&'a mut First> }
impl phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut frame = vec![0; len];
        let result = f(&mut frame);
        if let Some(first) = self.first { first.answered(&frame); }
        self.outbox.push(frame);
        result
    }
}
impl Device for Card {
    type RxToken<'a> = Rx<'a>;
    type TxToken<'a> = Tx<'a>;
    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet;
        caps.max_transmission_unit = 1514;
        caps.checksum = ChecksumCapabilities::default();
        caps
    }
    fn receive(&mut self, _: Instant) -> Option<(Rx<'_>, Tx<'_>)> {
        let len = match self.first.again(&mut self.frame, self.now).filter(|_| self.keeps) {
            Some(len) => len,
            None => {
                let frame = self.inbox.pop_front()?;
                self.frame[..frame.len()].copy_from_slice(&frame);
                self.first.came(&frame);
                frame.len()
            }
        };
        Some((Rx(&self.frame[..len]), Tx { outbox: &mut self.outbox, first: Some(&mut self.first) }))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> { Some(Tx { outbox: &mut self.outbox, first: None }) }
}

struct Host { card: Card, iface: Interface, sockets: SocketSet<'static> }

fn host(keeps: bool) -> Host {
    let mut card = Card { inbox: VecDeque::new(), outbox: Vec::new(), frame: [0; 1514], first: First::default(), keeps, now: 0 };
    let mut iface = Interface::new(Config::new(HardwareAddress::Ethernet(EthernetAddress(OUR_MAC))), &mut card, Instant::from_millis(0));
    iface.update_ip_addrs(|addrs| addrs.push(IpCidr::new(Ipv4Address::from(OURS).into(), 24)).unwrap());
    iface.routes_mut().add_default_ipv4_route(Ipv4Address::from(GATEWAY)).unwrap();
    Host { card, iface, sockets: SocketSet::new(Vec::new()) }
}

impl Host {
    // Everything in the inbox read at `now`; what was sent for it.
    fn turn(&mut self, now: u64, frames: &[Vec<u8>]) -> Vec<Vec<u8>> {
        self.card.now = now;
        self.card.inbox.extend(frames.iter().cloned());
        for _ in 0..16 {
            if matches!(self.iface.poll_ingress_single(Instant::from_millis(now as i64), &mut self.card, &mut self.sockets), PollIngressSingleResult::None) { break; }
        }
        assert!(self.card.inbox.is_empty(), "a frame is never given for ever");
        std::mem::take(&mut self.card.outbox)
    }
}

fn sum(bytes: &[u8]) -> [u8; 2] {
    let mut sum = bytes.chunks(2).map(|w| u16::from_be_bytes([w[0], *w.get(1).unwrap_or(&0)]) as u32).sum::<u32>();
    while sum > 0xFFFF { sum = (sum & 0xFFFF) + (sum >> 16); }
    (!(sum as u16)).to_be_bytes()
}

fn ipv4(source: [u8; 4], protocol: u8, payload: &[u8]) -> Vec<u8> {
    let mut packet = vec![0x45, 0, 0, 0, 0, 7, 0, 0, 64, protocol, 0, 0];
    packet[2..4].copy_from_slice(&((20 + payload.len()) as u16).to_be_bytes());
    packet.extend(source);
    packet.extend(OURS);
    let check = sum(&packet);
    packet[10..12].copy_from_slice(&check);
    [&OUR_MAC[..], &PEER_MAC, &[0x08, 0x00], &packet, payload].concat()
}

fn echo(source: [u8; 4], sequence: u16, data: &[u8]) -> Vec<u8> {
    let mut message = vec![8, 0, 0, 0, 0x4D, 0x49];
    message.extend(sequence.to_be_bytes());
    message.extend(data);
    let check = sum(&message);
    message[2..4].copy_from_slice(&check);
    ipv4(source, 1, &message)
}

// The peer's ARP message: `operation` 1 asks for `about`, 2 tells it that `from` is at PEER_MAC.
fn arp(operation: u8, from: [u8; 4], about: [u8; 4]) -> Vec<u8> {
    let to = if operation == 1 { [0xFF; 6] } else { OUR_MAC };
    [&to[..], &PEER_MAC, &[0x08, 0x06, 0, 1, 8, 0, 6, 4, 0, operation], &PEER_MAC, &from, &[0; 6], &about].concat()
}

fn asks_for(frame: &[u8]) -> Option<[u8; 4]> { (frame[12..14] == [8, 6] && frame[21] == 1).then(|| frame[38..42].try_into().unwrap()) }

// The echo reply `frame` is: whom it goes to, its sequence and its data.
fn reply(frame: &[u8]) -> Option<([u8; 4], u16, Vec<u8>)> {
    if frame[12..14] != [8, 0] || frame[23] != 1 || frame[34] != 0 { return None; }
    assert_eq!((&frame[..6], &frame[26..30]), (&PEER_MAC[..], &OURS[..]));
    Some((frame[30..34].try_into().unwrap(), u16::from_be_bytes([frame[40], frame[41]]), frame[42..].to_vec()))
}

#[test]
fn smoltcp_alone_loses_the_first_request() {
    let mut host = host(false);
    let sent = host.turn(0, &[echo(PEER, 1, b"first")]);
    assert_eq!(sent.iter().map(|f| asks_for(f)).collect::<Vec<_>>(), [Some(PEER)]);
    assert!(host.turn(5, &[arp(2, PEER, OURS)]).is_empty());
    assert_eq!(reply(&host.turn(1000, &[echo(PEER, 2, b"second")])[0]), Some((PEER, 2, b"second".to_vec())));
}

#[test]
fn the_first_request_is_answered_once_its_sender_is_known() {
    for data in [&b"first"[..], &[0x5A; 1472]] {
        let mut host = host(true);
        let sent = host.turn(0, &[echo(PEER, 1, data)]);
        assert_eq!(sent.iter().map(|f| asks_for(f)).collect::<Vec<_>>(), [Some(PEER)]);
        let sent = host.turn(5, &[arp(2, PEER, OURS)]);
        assert_eq!(sent.iter().map(|f| reply(f)).collect::<Vec<_>>(), [Some((PEER, 1, data.to_vec()))]);
        // The next ones go the usual way, and nothing is said twice.
        assert!(host.turn(6, &[arp(2, PEER, OURS)]).is_empty());
        assert_eq!(host.turn(1000, &[echo(PEER, 2, data)]).len(), 1);
    }
}

#[test]
fn a_known_neighbour_is_answered_at_once_an_hour_later_too() {
    let mut host = host(true);
    assert_eq!(host.turn(0, &[arp(1, PEER, OURS), echo(PEER, 1, b"known")]).iter().filter(|f| reply(f).is_some()).count(), 1);
    assert_eq!(reply(&host.turn(3_600_000, &[echo(PEER, 2, b"later")])[0]), Some((PEER, 2, b"later".to_vec())));
}

#[test]
fn the_same_address_set_again_forgets_neighbours_and_loses_nothing() {
    let mut host = host(true);
    host.turn(0, &[arp(1, PEER, OURS)]);
    host.iface.update_ip_addrs(|addrs| { addrs.clear(); addrs.push(IpCidr::new(Ipv4Address::from(OURS).into(), 24)).unwrap(); });
    assert_eq!(asks_for(&host.turn(10, &[echo(PEER, 1, b"again")])[0]), Some(PEER));
    assert_eq!(reply(&host.turn(14, &[arp(2, PEER, OURS)])[0]), Some((PEER, 1, b"again".to_vec())));
}

#[test]
fn a_request_from_beyond_the_gateway_waits_for_the_gateway() {
    let mut host = host(true);
    assert_eq!(asks_for(&host.turn(0, &[echo(FAR, 9, b"far")])[0]), Some(GATEWAY));
    assert_eq!(reply(&host.turn(3, &[arp(2, GATEWAY, OURS)])[0]), Some((FAR, 9, b"far".to_vec())));
}

#[test]
fn the_gateways_entry_ends_after_a_minute_though_packets_came_through_it() {
    let mut host = host(true);
    host.turn(0, &[arp(1, GATEWAY, OURS)]);
    assert_eq!(host.turn(30_000, &[echo(FAR, 1, b"one")]).iter().filter(|f| reply(f).is_some()).count(), 1);
    assert_eq!(asks_for(&host.turn(61_000, &[echo(FAR, 2, b"two")])[0]), Some(GATEWAY));
    assert_eq!(reply(&host.turn(61_002, &[arp(2, GATEWAY, OURS)])[0]), Some((FAR, 2, b"two".to_vec())));
}

#[test]
fn a_hop_that_answers_too_late_or_never_leaves_nothing_behind() {
    let mut host = host(true);
    host.turn(0, &[echo(PEER, 1, b"late")]);
    assert!(host.turn(KEPT_MS + 1, &[arp(2, PEER, OURS)]).is_empty());
    assert!(host.turn(KEPT_MS + 2, &[arp(2, PEER, OURS)]).is_empty());
}

#[test]
fn another_arp_message_does_not_use_the_request_up() {
    let mut host = host(true);
    host.turn(0, &[echo(PEER, 1, b"kept")]);
    // The hop asks the network for its gateway: smoltcp learns nothing from that. Then another host tells us its address.
    assert!(host.turn(2, &[arp(1, PEER, GATEWAY)]).is_empty());
    assert!(host.turn(3, &[arp(2, [10, 0, 2, 78], OURS)]).is_empty());
    assert_eq!(reply(&host.turn(5, &[arp(2, PEER, OURS)])[0]), Some((PEER, 1, b"kept".to_vec())));
}

#[test]
fn an_address_that_is_ours_no_more_is_not_answered_for() {
    let mut host = host(true);
    host.turn(0, &[echo(PEER, 1, b"old")]);
    host.iface.update_ip_addrs(|addrs| { addrs.clear(); addrs.push(IpCidr::new(Ipv4Address::new(10, 0, 2, 16).into(), 24)).unwrap(); });
    assert!(host.turn(5, &[arp(2, PEER, OURS), arp(2, PEER, [10, 0, 2, 16])]).is_empty());
}

#[test]
fn a_datagram_is_never_given_twice() {
    let mut host = host(true);
    let buffer = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 256]);
    let mut socket = udp::Socket::new(buffer(), buffer());
    socket.bind(7000).unwrap();
    let handle = host.sockets.add(socket);
    // Checksum 0: none. To a port nobody listens on, smoltcp wants to say so and asks for the sender's address.
    let datagram = |port: u16| ipv4(PEER, 17, &[&[0x1F, 0x40][..], &port.to_be_bytes(), &[0, 12, 0, 0], b"once"].concat());
    assert!(host.turn(0, &[datagram(7000)]).is_empty());
    assert_eq!(asks_for(&host.turn(1, &[datagram(7001)])[0]), Some(PEER));
    assert!(host.turn(5, &[arp(2, PEER, OURS)]).is_empty());
    let socket = host.sockets.get_mut::<udp::Socket>(handle);
    assert_eq!(socket.recv().unwrap().0, b"once");
    assert!(socket.recv().is_err());
}

#[test]
fn any_bytes_are_taken() {
    let mut seed = 7u32;
    let mut host = host(true);
    let shapes = [echo(PEER, 1, b"x"), arp(2, PEER, OURS), arp(1, PEER, OURS)];
    for round in 0..20_000u64 {
        let mut frame = shapes[round as usize % 3].clone();
        for _ in 0..3 { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); let at = (seed >> 8) as usize % frame.len(); frame[at] = (seed >> 24) as u8; }
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        frame.truncate((seed >> 8) as usize % (frame.len() + 1));
        host.card.first.came(&frame);
        host.card.first.answered(&frame);
        let _ = host.card.first.again(&mut [0; 1514], round);
        if frame.len() >= 14 { host.turn(round, &[frame]); }
    }
}
