//! A local test AP, genuine signed EAPOL replies and explicit device completion faults.
extern crate std;
use super::*;
use crate::wmi_htt as wmi;
use std::{cell::{Cell, RefCell}, rc::Rc, vec, vec::Vec};
use wpa::{authenticator::{Authenticator, FRAME_MAX}, eapol::Gtk};

const OWN: Mac = [2, 0, 0, 0, 0, 1];
const AP: Mac = [2, 0, 0, 0, 0, 2];
const BSSID: u64 = 0x0200_0000_0002;
const PMK: [u8; 32] = [0x51; 32];

const BASE: u64 = 0xb700_0000;
const OFFSET: usize = 62 * 1024;

#[derive(Default)]
struct Memory {
    bytes: Vec<u8>,
    rx: Vec<u32>,
    extra: u64,
    visible: Cell<bool>,
}

impl Pool for Memory {
    fn base(&self) -> u64 { BASE + self.extra }
    fn len(&self) -> usize { wmi::SURVEY_POOL_SIZE }
    fn load(&self, at: usize) -> u32 {
        assert!(at >= wmi::POOL_SIZE && at % 4 == 0);
        self.rx[(at - wmi::POOL_SIZE) / 4]
    }
    fn store(&mut self, at: usize, value: u32) {
        if at >= wmi::POOL_SIZE {
            assert!(at % 4 == 0 && at < self.len());
            if self.rx.is_empty() {
                self.rx.resize((self.len() - wmi::POOL_SIZE) / 4, 0);
                self.rx[0] = 127;
            }
            self.rx[(at - wmi::POOL_SIZE) / 4] = value;
            return;
        }
        assert!((OFFSET..OFFSET + 160).contains(&at) && at % 4 == 0);
        self.bytes.resize(160, 0xff);
        self.bytes[at - OFFSET..][..4].copy_from_slice(&value.to_le_bytes());
        self.visible.set(false);
    }
    fn barrier(&self) { self.visible.set(true); }
}

#[derive(Default)]
struct Io {
    completion: Option<DataStatus>,
    outcomes: std::collections::VecDeque<DataStatus>,
    reclaim: bool,
    fail: &'static str,
    dma: Memory,
    ids: Vec<u32>,
    tx: Rc<RefCell<Vec<Vec<u8>>>>,
    pair: usize,
    group: usize,
    cleared: usize,
}

impl PeerIo for Io {
    fn prepare(&mut self, ap: Mac, channel: u8) -> bool { assert_eq!((ap, channel), (AP, 8)); self.fail != "prepare" }
    fn wait_after_m2_loss(&self) -> bool { self.fail.starts_with("wait-") }
    fn pool(&mut self) -> &mut dyn Pool { &mut self.dma }
    fn submit_wmi(&mut self, cmd: &[u8]) -> bool {
        let word = |i: usize| u32::from_le_bytes(cmd[i..i + 4].try_into().unwrap());
        match word(0) {
            0x6005 => {
                assert_eq!((word(4), &cmd[8..14], word(16)), (101 << 16 | 76, &AP[..], 0));
                assert_eq!((word(20), word(24), word(28), word(32), word(36)), (1, 8, 5, 17, 10));
                assert_eq!((word(56), word(64), word(76), word(80)), (1, 1, 6, 0));
                assert_eq!(word(84), 17 << 16 | 8);
                assert_eq!(&cmd[88..96], &[130, 132, 139, 150, 12, 18, 0, 0]);
                assert_eq!((word(96), word(100), cmd.len()), (17 << 16, 102 << 16 | 16, 120));
                return self.fail != "associate";
            }
            0x5005 => {
                assert_eq!((word(4), word(8), word(12), &cmd[16..22]), (92 << 16 | 16, 0, 8, &AP[..]));
                return self.fail != "up";
            }
            0x5009 => {
                assert_eq!((word(4), word(8), &cmd[12..18]), (96 << 16 | 92, 0, &AP[..]));
                assert_eq!((word(28), word(88), word(100), cmd.len()), (4, 16, 17 << 16 | 16, 120));
                assert!(cmd[104..].iter().any(|&b| b != 0));
                match (word(20), word(24)) {
                    (0, 0) => {
                        self.pair += 1;
                        assert_eq!(cmd[32..40], [0; 8]);
                        return self.fail != "pair";
                    }
                    (1, 1) => {
                        self.group += 1;
                        assert_eq!(cmd[32..40], [9; 8]);
                        return self.fail != "group";
                    }
                    _ => panic!("unexpected key location"),
                }
            }
            0x7008 => {}
            _ => panic!("unexpected WMI command"),
        }
        assert!(self.dma.visible.get());
        let word = |i: usize| u32::from_le_bytes(cmd[i..i + 4].try_into().unwrap());
        assert_eq!((word(0), word(4), word(8), word(16)), (0x7008, 422 << 16 | 28, 0, 0));
        self.ids.push(word(12));
        assert_eq!(word(20) as u64, BASE + OFFSET as u64);
        assert_eq!(word(24), 0);
        let len = word(28) as usize;
        let prefix = len.next_multiple_of(4).min(64);
        assert_eq!((word(32), word(36)), (prefix as u32, 17 << 16 | prefix as u32));
        assert_eq!(cmd[40..], self.dma.bytes[..prefix]);
        assert!(self.dma.bytes[len..].iter().all(|&v| v == 0));
        let bytes = &self.dma.bytes[..len];
        let h = frame::header(bytes).unwrap();
        assert_eq!((h.a1, h.a2, h.a3), (AP, OWN, AP));
        match h.subtype {
            frame::AUTHENTICATION => assert_eq!(&bytes[24..], &[0, 0, 1, 0, 0, 0]),
            frame::ASSOCIATION_REQUEST => {
                assert!(len > 64);
                assert_eq!(&bytes[28..33], b"\x00\x03lab");
                assert!(bytes.ends_with(&scan::own_rsne()));
            }
            _ => panic!("unexpected management command"),
        }
        self.tx.borrow_mut().push(bytes.to_vec());
        self.fail != "management"
    }
    fn peer_id(&self, id: u16) -> bool { id == 7 }
    fn next(&mut self, _: &mut [u8]) -> Result<Incoming, Error> { Ok(Incoming::Idle) }
    fn data(&mut self, eth: &[u8]) -> Result<(), Error> {
        if self.fail == "data-busy" { self.fail = ""; return Err(Error::Busy); }
        if self.completion.is_some() { return Err(Error::Busy); }
        if self.fail == "data-fatal" { return Err(Error::Transport); }
        self.completion = Some(if self.fail == "data-noack" {
            self.fail = "";
            DataStatus::NoAck
        } else {
            self.ethernet(eth, false)?;
            DataStatus::Ack
        });
        Ok(())
    }
    fn poll_data(&mut self) -> Result<Option<DataStatus>, Error> {
        if self.fail == "data-stale" && self.completion.is_some() { return Err(Error::Transport); }
        Ok(self.completion.take().or_else(|| self.outcomes.pop_front()))
    }
    fn ethernet(&mut self, eth: &[u8], no_encrypt: bool) -> Result<(), Error> {
        if eth[12..14] == [8, 6] {
            assert!(!no_encrypt);
            assert_eq!(self.group, 2);
            return Ok(());
        }
        assert_eq!(no_encrypt, self.group < 2);
        assert_eq!((&eth[..6], &eth[6..12], &eth[12..14]), (&AP[..], &OWN[..], &[0x88, 0x8e][..]));
        self.tx.borrow_mut().push(eth[14..].to_vec());
        if self.fail == "reply" && self.pair != 0 || self.fail == "missing" { return Err(Error::Transport); }
        if self.fail == "wait-incomplete" { return Err(Error::Transport); }
        if matches!(self.fail, "noack" | "unclear" | "wait-twice") || self.fail == "wait-first" && self.tx.borrow().len() == 3
            || self.fail == "wait-final" && self.pair != 0 { return Err(Error::NoAck); }
        Ok(())
    }
    fn clear(&mut self, linked_rx: Option<&mut WcnRadio>) -> bool { self.reclaim = linked_rx.is_some(); self.cleared += 1; !matches!(self.fail, "clear" | "unclear") }
}

fn radio(rsn: &[u8]) -> WcnRadio {
    let mut r = WcnRadio::new();
    r.service = Some(wmi::ServiceReady { abi_revision: 1186, rf_chains: 1, memory_requests: 0, max_scan_channels: 68 });
    r.bind_station_pool(&Memory::default()).unwrap();
    r.station_services.management_wmi = true;
    r.station_services.peer_confirmation = true;
    r.htt_version = (3, 109);
    r.full_reorder = true;
    r.ready = true;
    r.mac = BSSID - 1;
    let mut buf = [0; 768];
    r.build_survey(0, &mut buf).unwrap();
    let mut beacon = vec![0; 36];
    beacon[0] = 0x80;
    beacon[16..22].copy_from_slice(&AP);
    beacon[34] = 17;
    beacon.extend_from_slice(&[0, 3, b'l', b'a', b'b', 3, 1, 8]);
    beacon.extend_from_slice(rsn);
    let mut header = [0; 40];
    header[0] = 8;
    header[4] = 60;
    header[16..20].copy_from_slice(&(beacon.len() as u32).to_le_bytes());
    let mut w = wmi::WmiWriter::new(&mut buf, wmi::WMI_MGMT_RX_EVENTID).unwrap();
    w.tlv(wmi::TAG_STRUCT_MGMT_RX_HDR, &header).unwrap().tlv(wmi::TAG_ARRAY_BYTE, &beacon).unwrap();
    let len = w.finish();
    r.on_wmi_event(&buf[..len]).unwrap();
    let mut body = [0; 24];
    body[0] = 2;
    body[12..16].copy_from_slice(&wmi::SCAN_REQUEST.to_le_bytes());
    body[16..20].copy_from_slice(&r.scan_id().to_le_bytes());
    let mut w = wmi::WmiWriter::new(&mut buf, wmi::WMI_SCAN_EVENTID).unwrap();
    w.tlv(wmi::TAG_STRUCT_SCAN_EVENT, &body).unwrap();
    let len = w.finish();
    r.on_wmi_event(&buf[..len]).unwrap();
    assert_eq!(r.pop_event(), Some(RadioEvent::ScanDone));
    r
}

fn join<'a>(r: &'a mut WcnRadio, io: &'a mut Io) -> Station<'a> {
    Station::join(r, io, &[8], b"lab", BSSID, 8, &PMK, 0).unwrap()
}

fn management(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut frame = vec![0; 24];
    frame[0] = kind << 4;
    frame[4..10].copy_from_slice(&OWN);
    frame[10..16].copy_from_slice(&AP);
    frame[16..22].copy_from_slice(&AP);
    frame.extend_from_slice(data);
    frame
}

fn rx(channel: u32, frame: &[u8]) -> Vec<u8> {
    let mut head = [0; 40];
    head[..4].copy_from_slice(&channel.to_le_bytes());
    head[16..20].copy_from_slice(&(frame.len() as u32).to_le_bytes());
    let mut bytes = [0; 256];
    let mut w = wmi::WmiWriter::new(&mut bytes, 0x7001).unwrap();
    w.tlv(44, &head).unwrap().tlv(17, frame).unwrap();
    let n = w.finish();
    bytes[..n].to_vec()
}

fn completion(id: u32, status: u32, bundle: bool) -> Vec<u8> {
    let mut bytes = [0; 64];
    let mut w = wmi::WmiWriter::new(&mut bytes, if bundle { 0x7007 } else { 0x7006 }).unwrap();
    if bundle {
        w.tlv(552, &1u32.to_le_bytes()).unwrap().tlv(16, &id.to_le_bytes()).unwrap()
            .tlv(16, &status.to_le_bytes()).unwrap();
    } else {
        let mut info = [0; 16];
        info[..4].copy_from_slice(&id.to_le_bytes());
        info[4..8].copy_from_slice(&status.to_le_bytes());
        w.tlv(423, &info).unwrap();
    }
    let n = w.finish();
    bytes[..n].to_vec()
}

fn auth() -> Vec<u8> { rx(2447, &management(frame::AUTHENTICATION, &[0, 0, 2, 0, 0, 0])) }
fn associated(aid: u8) -> Vec<u8> {
    rx(8, &management(frame::ASSOCIATION_RESPONSE,
        &[17, 0, 0, 0, aid, 192, 1, 4, 2, 4, 11, 22, 50, 2, 12, 18]))
}

fn peer_confirmation() -> Vec<u8> {
    let mut bytes = [0; 24];
    let mut head = [0; 16];
    head[4..10].copy_from_slice(&AP);
    wmi::WmiWriter::new(&mut bytes, 0x6006).unwrap().tlv(434, &head).unwrap();
    bytes.to_vec()
}

fn installed(group: bool, status: u8) -> Vec<u8> {
    let mut bytes = [0; 32];
    let mut head = [0; 24];
    head[4..10].copy_from_slice(&AP);
    head[12] = u8::from(group);
    head[16] = u8::from(group);
    head[20] = status;
    wmi::WmiWriter::new(&mut bytes, 0x5003).unwrap().tlv(42, &head).unwrap();
    bytes.to_vec()
}

fn associate(s: &mut Station<'_>) {
    let mut other = auth();
    other[8..12].copy_from_slice(&6u32.to_le_bytes());
    s.wmi_event(&other, 1).unwrap();
    assert_eq!(s.phase, Phase::Authentication);
    assert_eq!(s.stage(), "AUTHENTICATION");
    s.wmi_event(&completion(0, 0, false), 1).unwrap();
    assert_eq!(s.phase, Phase::Authentication);
    s.wmi_event(&auth(), 2).unwrap();
    assert_eq!(s.phase, Phase::Association);
    assert_eq!(s.stage(), "ASSOCIATION");
    s.wmi_event(&associated(8), 3).unwrap();
    assert_eq!(s.phase, Phase::Association);
    s.wmi_event(&completion(1, 0, true), 3).unwrap();
    assert_eq!(s.phase, Phase::Peer(8));
    assert_eq!(s.stage(), "PEER CONFIRMATION");
    s.wmi_event(&peer_confirmation(), 3).unwrap();
    assert_eq!(s.phase, Phase::Keys);
    assert_eq!(s.stage(), "WPA2 HANDSHAKE");
    assert!(!s.linked());
    assert_eq!(s.event(), None);
}

fn ethernet(bytes: &[u8]) -> Vec<u8> {
    let mut eth = Vec::from(OWN);
    eth.extend_from_slice(&AP);
    eth.extend_from_slice(&[0x88, 0x8e]);
    eth.extend_from_slice(bytes);
    eth
}

fn indication(s: &mut Station<'_>, eth: &[u8], pn: u64) -> Vec<u8> {
    use wmi::rx_ring::{RX_BASE, PAYLOAD};
    let at = RX_BASE + 3 * wmi::BUF;
    let dma = s.io.pool();
    let group = eth[0] & 1 != 0;
    let flags = if group { 4 } else { 0 };
    dma.store(at + 4, 1 << 31 | flags);
    let cipher = if pn > 0 { (6 << 28) | (1 << 13) } else { 7 << 28 };
    dma.store(at + 16, 7 | 1 << 11 | cipher);
    dma.store(at + 20, pn as u32);
    dma.store(at + 24, (pn >> 32) as u32);
    dma.store(at + 28, eth.len() as u32);
    dma.store(at + 36, 2 << 8);
    dma.store(at + 52, if group { 1 << 6 } else { 0 });
    dma.store(at + 64, 3 << 14);
    dma.store(at + 80, 2 << 10);
    let mut raw = [0; 24];
    raw[0] = 8;
    raw[1] = 2 | if pn != 0 { 64 } else { 0 };
    raw[4..10].copy_from_slice(&eth[..6]);
    raw[10..16].copy_from_slice(&AP);
    raw[16..22].copy_from_slice(&eth[6..12]);
    let mut padded = if pn == 2 { vec![] } else { vec![0, 0] };
    padded.extend_from_slice(eth);
    for (start, data) in [(74 * 4, &raw[..]), (PAYLOAD, &padded[..])] {
        for (i, chunk) in data.chunks(4).enumerate() {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            dma.store(at + start + 4 * i, u32::from_le_bytes(word));
        }
    }
    let mut result = vec![0x12, 0, 7, 0, 0, 0, 1, 0];
    result.extend_from_slice(&(BASE + at as u64).to_le_bytes());
    result.extend_from_slice(&(eth.len() as u32).to_le_bytes());
    result
}

fn inject(s: &mut Station<'_>, eth: &[u8], pn: u64, now: u64) -> Result<(), Error> {
    let pkt = indication(s, eth, pn);
    s.htt_event(&pkt, &[5; 32], now)
}

fn handshake(fail: &'static str, bad_mic: bool) {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io { fail, ..Io::default() };
    let mut ap = Authenticator::new(PMK, AP, OWN, &scan::own_rsne(), [9; 32]).unwrap();
    let mut buf = [0; FRAME_MAX];
    let mut n = ap.message_1(&mut buf).unwrap();
    let sent = io.tx.clone();
    let mut s = join(&mut r, &mut io);
    associate(&mut s);
    let mut alien = ethernet(&buf[..n]);
    alien[11] ^= 1;
    assert_eq!(s.send(&alien), Err(Error::Left));
    inject(&mut s, &alien, 0, 4).unwrap();
    inject(&mut s, &ethernet(&buf[..n]), 0, 5).unwrap();
    assert_eq!(s.receive(&mut [0; 256]), 0);
    assert_eq!(s.event(), None);
    assert!(!s.linked());
    {
        let tx = sent.borrow();
        assert_eq!(tx.len(), 3);
        assert_eq!(tx[0][0], frame::AUTHENTICATION << 4);
        assert_eq!(tx[1][0], frame::ASSOCIATION_REQUEST << 4);
        ap.message_2(&tx[2]).unwrap();
    }
    let mut gtk = Gtk { id: 1, key: [7; 16] };
    n = ap.message_3(&gtk, [9; 8], &mut buf).unwrap();
    if bad_mic { buf[81] ^= 1; }
    let third = ethernet(&buf[..n]);
    let mut result = inject(&mut s, &third, 0, 6);
    if result.is_ok() {
        assert!(s.install.is_some() && !s.linked());
        assert_eq!(s.stage(), "PAIRWISE INSTALL");
        s.eapol(8, &third, &[6; 32], 6).unwrap();
        s.wmi_event(&installed(true, 0), 6).unwrap();
        for offset in [8, 12, 20, 24] {
            let mut wrong = installed(false, 0);
            wrong[offset] ^= 1;
            s.wmi_event(&wrong, 6).unwrap();
        }
        assert_eq!(sent.borrow().len(), 3);
        if fail == "timeout" {
            assert_eq!(s.tick(2006), Err(Error::Timeout));
            assert!(s.install.is_none() && s.handshake.is_none());
            drop(s);
            assert!(!r.ready && io.group == 0);
            return;
        }
        result = s.wmi_event(&installed(false, u8::from(fail == "pair_status")), 6);
        if result.is_ok() {
            s.wmi_event(&installed(false, 0), 6).unwrap();
            assert_eq!(sent.borrow().len(), 3);
            assert!(s.install.is_some() && !s.linked());
            assert_eq!(s.stage(), "GROUP INSTALL");
            result = s.wmi_event(&installed(true, u8::from(fail == "group_status")), 6);
        }
    }
    if bad_mic || !fail.is_empty() {
        assert_eq!(result, Err(if bad_mic { Error::Handshake } else { Error::Transport }));
        assert!(!s.linked());
        assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
        assert!(s.handshake.is_none() && *s.pmk == [0; 32]);
        drop(s);
        assert_eq!(io.cleared, 1);
        assert_eq!(r.joined_bssid, 0);
        assert_eq!(io.group, usize::from(matches!(fail, "group" | "group_status" | "reply")));
        return;
    }
    result.unwrap();
    assert_eq!(s.stage(), "LINK UP");
    ap.confirmation(&sent.borrow()[3]).unwrap();
    assert_eq!(s.event(), Some(RadioEvent::LinkUp { bssid: BSSID, channel: 8 }));
    s.eapol(8, &third, &[6; 32], 7).unwrap();
    assert!(s.linked() && s.event().is_none());
    assert_eq!(sent.borrow().len(), 4);
    gtk.key[0] ^= 1;
    n = ap.group(&gtk, [9; 8], &mut buf).unwrap();
    inject(&mut s, &ethernet(&buf[..n]), 1, 8).unwrap();
    assert!(s.install.is_some() && sent.borrow().len() == 4);
    s.wmi_event(&installed(true, 0), 8).unwrap();
    assert!(s.install.is_none() && sent.borrow().len() == 5);
    assert!(s.linked() && s.event().is_none());
    let mut out = [0; 512];
    let mut eth = ethernet(&[0; 46]);
    eth[12..14].copy_from_slice(&[8, 6]);
    inject(&mut s, &eth, 0, 8).unwrap();
    inject(&mut s, &eth, 1, 8).unwrap();
    assert_eq!(s.receive(&mut out), 0);
    for (field, value, mask) in [(1, 128, 1), (5, 1, 3)] {
        let before = s.radio.posted_rx;
        let mut pkt = indication(&mut s, &eth, 2);
        pkt[field] = value;
        assert!(wmi::rx_ring::checked_items(&pkt).is_err());
        s.htt_event(&pkt, &[5; 32], 8).unwrap();
        assert_eq!(s.dropped_header(), mask);
        assert_eq!(s.radio.posted_rx, (before + 1) % 128);
        assert!(s.linked() && s.event().is_none());
        assert_eq!(s.receive(&mut out), 0);
    }
    inject(&mut s, &eth, 2, 8).unwrap();
    inject(&mut s, &eth, 2, 8).unwrap();
    assert_eq!(s.receive(&mut out[..2]), 0);
    assert_eq!(s.receive(&mut out), eth.len());
    assert_eq!(out[..eth.len()], eth);
    assert_eq!(s.receive(&mut out), 0);
    eth[..6].fill(255);
    let floor = 0x0909_0909_0909;
    inject(&mut s, &eth, floor, 8).unwrap();
    assert_eq!(s.receive(&mut out), 0);
    inject(&mut s, &eth, floor + 1, 8).unwrap();
    assert_eq!(s.receive(&mut out), eth.len());
    assert_eq!(s.send(&eth), Err(Error::Refused));
    eth[6..12].copy_from_slice(&OWN);
    assert_eq!(s.data_counts(), (0, 0));
    s.send(&eth).unwrap();
    assert_eq!(s.data_counts(), (0, 0));
    assert_eq!(s.send(&eth), Err(Error::Busy));
    s.pump(&[0; 32], 8).unwrap();
    assert_eq!(s.take_completion(), Some(DataStatus::Ack));
    assert_eq!(s.take_completion(), None);
    assert_eq!(s.data_counts(), (1, 0));
    eth[12..14].copy_from_slice(&[0x88, 0x8e]);
    assert_eq!(s.send(&eth), Err(Error::Refused));
    let end = management(frame::DEAUTHENTICATION, &[4, 0]);
    assert_eq!(s.wmi_event(&rx(8, &end), 9), Err(Error::Left));
    assert!(matches!(s.event(), Some(RadioEvent::LinkDown { reason: 4, .. })));
    assert!(!s.linked() && s.handshake.is_none() && *s.pmk == [0; 32]);
    drop(s);
    assert!(io.reclaim);
    assert_eq!((io.pair, io.group, io.cleared), (1, 2, 1));
    assert_eq!(r.joined_bssid, 0);
    ap.confirmation(sent.borrow().last().unwrap()).unwrap();
}

#[test]
fn join_rekey_duplicate_and_leave() { handshake("", false); }

#[test]
fn retired_m2_can_receive_a_repeat_or_a_valid_next_message_without_claiming_link() {
    for mode in ["late", "repeat", "invalid", "final-loss"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io { fail: if mode == "final-loss" { "wait-final" } else { "wait-first" }, ..Io::default() };
        let mut ap = Authenticator::new(PMK, AP, OWN, &scan::own_rsne(), [9; 32]).unwrap();
        let mut buf = [0; FRAME_MAX];
        let n = ap.message_1(&mut buf).unwrap();
        let first = ethernet(&buf[..n]);
        let sent = io.tx.clone();
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        let before = s.radio.posted_rx;
        inject(&mut s, &first, 0, 5).unwrap();
        assert_eq!(s.radio.posted_rx, (before + 1) % 128);
        assert_eq!(s.waited_after_m2_loss(), mode != "final-loss");
        assert!(!s.linked() && s.event().is_none() && s.install.is_none());
        assert_eq!(s.send(&first), Err(Error::Left));
        s.tick(250).unwrap();
        assert_eq!(sent.borrow().len(), 3);
        if mode == "repeat" {
            inject(&mut s, &first, 0, 260).unwrap();
            assert_eq!(sent.borrow().len(), 4);
        }
        ap.message_2(sent.borrow().last().unwrap()).unwrap();
        let n = ap.message_3(&Gtk { id: 1, key: [7; 16] }, [9; 8], &mut buf).unwrap();
        if mode == "invalid" {
            buf[81] ^= 1;
            assert_eq!(inject(&mut s, &ethernet(&buf[..n]), 0, 300), Err(Error::Handshake));
            assert!(!s.linked() && s.handshake.is_none());
            continue;
        }
        inject(&mut s, &ethernet(&buf[..n]), 0, 300).unwrap();
        assert!(!s.linked() && s.install.is_some());
        s.wmi_event(&installed(false, 0), 301).unwrap();
        assert!(!s.linked() && s.event().is_none());
        let result = s.wmi_event(&installed(true, 0), 302);
        if mode == "final-loss" {
            assert_eq!(result, Err(Error::NoAck));
            assert!(!s.linked() && !s.waited_after_m2_loss());
            continue;
        }
        result.unwrap();
        assert!(s.linked());
        assert!(matches!(s.event(), Some(RadioEvent::LinkUp { .. })));
        ap.confirmation(sent.borrow().last().unwrap()).unwrap();
    }
}

#[test]
fn waiting_once_cannot_extend_the_join_or_rescue_unknown_tx_ownership() {
    for fail in ["wait-incomplete", "wait-twice", "wait-first"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io { fail, ..Io::default() };
        let mut ap = Authenticator::new(PMK, AP, OWN, &scan::own_rsne(), [9; 32]).unwrap();
        let mut buf = [0; FRAME_MAX];
        let n = ap.message_1(&mut buf).unwrap();
        let first = ethernet(&buf[..n]);
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        let result = inject(&mut s, &first, 0, 5);
        if fail == "wait-incomplete" {
            assert_eq!(result, Err(Error::Transport));
            assert!(!s.waited_after_m2_loss() && !s.radio.ready);
        } else {
            result.unwrap();
            assert!(s.waited_after_m2_loss());
            if fail == "wait-twice" {
                assert_eq!(inject(&mut s, &first, 0, 6), Err(Error::NoAck));
            } else {
                s.tick(JOIN_MS - 1).unwrap();
                assert_eq!(s.tick(JOIN_MS), Err(Error::Timeout));
            }
        }
        assert!(!s.linked() && s.handshake.is_none() && *s.pmk == [0; 32]);
        assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
        drop(s);
        assert_eq!(io.cleared, 1);
    }
}

#[test]
fn only_retired_eapol_loss_recycles_the_batch_and_allows_a_new_join() {
    for fail in ["noack", "missing", "unclear"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io { fail, ..Io::default() };
        let mut ap = Authenticator::new(PMK, AP, OWN, &scan::own_rsne(), [9; 32]).unwrap();
        let mut buf = [0; FRAME_MAX];
        let n = ap.message_1(&mut buf).unwrap();
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        let before = s.radio.posted_rx;
        let result = inject(&mut s, &ethernet(&buf[..n]), 0, 5);
        assert!(!s.linked() && s.handshake.is_none() && s.install.is_none());
        if fail != "noack" {
            assert_eq!(result, Err(Error::Transport));
            assert!(!s.radio.ready);
            continue;
        }
        assert_eq!(result, Err(Error::NoAck));
        assert_eq!(s.radio.posted_rx, (before + 1) % 128);
        assert_eq!(s.io.pool().load(wmi::rx_ring::RX_BASE + 3 * wmi::BUF + 4), 0);
        assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
        assert!(s.radio.can_rescan());
        drop(s);
        assert!(!io.reclaim);
        assert_eq!(io.cleared, 1);
        let next = join(&mut r, &mut io);
        assert!(!next.linked());
    }
}

#[test]
fn no_link_on_bad_mic_or_partial_install() {
    handshake("", true);
    for fault in ["pair", "group", "pair_status", "group_status", "timeout", "reply"] { handshake(fault, false); }
}

#[test]
fn selection_and_channel_stay_with_the_station() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    for (allowed, ssid, ap) in [(6, b"lab", BSSID), (8, b"bad", BSSID), (8, b"lab", BSSID + 1)] {
        assert_eq!(Station::join(&mut r, &mut io, &[allowed], ssid, ap, 8, &PMK, 0).err(), Some(Error::Unsupported));
    }
    let mut invalid = scan::own_rsne();
    invalid[7] = 2;
    for rsn in [&invalid[..], &[]] {
        let mut other = radio(rsn);
        assert_eq!(Station::join(&mut other, &mut io, &[8], b"lab", BSSID, 8, &PMK, 0).err(), Some(Error::Unsupported));
    }
    assert!(io.tx.borrow().is_empty());
}

#[test]
fn timeout_rejoin_and_cleanup_failure() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    let mut s = join(&mut r, &mut io);
    s.wmi_event(&completion(0, 0, false), 1).unwrap();
    assert_eq!(s.tick(JOIN_MS), Err(Error::Timeout));
    assert_eq!(s.stage(), "LINK DOWN");
    assert_eq!(s.tick(JOIN_MS + 1), Err(Error::Left));
    drop(s);
    assert!(matches!(r.pop_event(), Some(RadioEvent::LinkDown { .. })));
    io.fail = "clear";
    let mut s = join(&mut r, &mut io);
    assert_eq!(s.leave(), Err(Error::Transport));
    drop(s);
    assert!(!r.ready && r.heard().is_empty());
    assert_eq!(io.cleared, 2);
}

#[test]
fn management_waits_for_the_matching_descriptor_and_the_selected_ap() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    let tx = io.tx.clone();
    let mut s = join(&mut r, &mut io);
    for (at, bit) in [(28, 1), (28, 8), (28, 16), (28, 32), (53, 4), (56, 1), (62, 1), (68, 1), (74, 1)] {
        let mut bad = auth();
        bad[at] ^= bit;
        s.wmi_event(&bad, 1).unwrap();
        assert!(s.early.is_none());
    }
    s.wmi_event(&associated(8), 1).unwrap();
    assert!(s.early.is_none());
    s.wmi_event(&auth(), 2).unwrap();
    s.wmi_event(&auth(), 3).unwrap();
    s.wmi_event(&completion(1, 0, false), 4).unwrap();
    assert_eq!(tx.borrow().len(), 1);
    let mut bundle = completion(0, 0, true);
    bundle.extend_from_slice(&[4, 0, 16, 0, 0, 0, 0, 0, 4, 0, 16, 0, 0, 0, 0, 0]);
    s.wmi_event(&bundle, 5).unwrap();
    assert_eq!(tx.borrow().len(), 2);
    s.wmi_event(&completion(0, 1, false), 6).unwrap();
    s.wmi_event(&auth(), 7).unwrap();
    assert_eq!(s.pending, Some(1));
    let mut single = completion(1, 0, false);
    single[4] = 20;
    single.extend_from_slice(&[0; 4]);
    s.wmi_event(&single, 8).unwrap();
    assert_eq!(s.phase, Phase::Association);
    s.wmi_event(&associated(8), 9).unwrap();
    for offset in [8, 12] {
        let mut wrong = peer_confirmation();
        wrong[offset] ^= 1;
        s.wmi_event(&wrong, 9).unwrap();
        assert_eq!(s.phase, Phase::Peer(8));
    }
    s.wmi_event(&peer_confirmation(), 9).unwrap();
    assert_eq!(s.phase, Phase::Keys);
    assert!(!s.linked());
    drop(s);
    assert_eq!(io.ids, [0, 1]);
}

#[test]
fn no_management_on_missing_service_exhaustion_or_changed_grant() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    r.station_services.management_wmi = false;
    r.station_services.management_htt = true;
    for case in 0..3 {
        if case == 1 { r.station_services.management_wmi = true; io.dma.extra = 4096; }
        if case == 2 { io.dma.extra = 0; r.next_management = 49; }
        assert_eq!(Station::join(&mut r, &mut io, &[8], b"lab", BSSID, 8, &PMK, 0).err(), Some(Error::Unsupported));
    }
    assert!(io.dma.bytes.is_empty());
    assert_eq!(io.cleared, 0);
}

#[test]
fn negative_completion_cannot_be_overridden_by_an_early_response_or_reused_after_rejoin() {
    for association in [false, true] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&auth(), 1).unwrap();
        if association {
            s.wmi_event(&completion(0, 0, false), 2).unwrap();
            s.wmi_event(&associated(8), 3).unwrap();
        }
        let id = u32::from(association);
        assert_eq!(s.wmi_event(&completion(id, 1, association), 4), Err(Error::Transport));
        assert!(!s.linked());
        assert!(s.handshake.is_none() && *s.pmk == [0; 32]);
        assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
        drop(s);
        let mut next = join(&mut r, &mut io);
        next.wmi_event(&completion(id, 0, false), 5).unwrap();
        next.wmi_event(&auth(), 6).unwrap();
        assert_eq!(next.pending, Some(id + 1));
        next.wmi_event(&completion(id + 1, 0, false), 7).unwrap();
        assert_eq!(next.phase, Phase::Association);
    }
}

#[test]
fn unconfirmed_dma_forces_reset_even_on_successful_peer_cleanup() {
    let mut wrong_count = completion(0, 0, true);
    wrong_count[8] = 2;
    let mut bad_length = completion(0, 0, true);
    bad_length[20] = 0;
    let mut duplicate = auth();
    duplicate.extend_from_slice(&[0, 0, 17, 0]);
    for pkt in [wrong_count, bad_length, duplicate, completion(0, 0, false)[..23].to_vec(),
                completion(0, 0, true)[..20].to_vec(), auth()[..75].to_vec(), vec![]] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        if pkt.is_empty() {
            assert_eq!(s.tick(JOIN_MS), Err(Error::Timeout));
        } else {
            assert_eq!(s.wmi_event(&pkt, 2), Err(Error::Transport));
        }
        assert_eq!(s.wmi_event(&completion(0, 0, false), 3), Err(Error::Left));
        drop(s);
        assert_eq!(io.cleared, 1);
        assert!(!r.ready && r.heard().is_empty());
    }
}

#[test]
fn refusal_and_conflicting_early_association_responses_do_not_open_the_data_path() {
    for phase in [0, 1, 2] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&completion(0, 0, false), 1).unwrap();
        let result = if phase == 0 {
            s.wmi_event(&rx(8, &management(frame::AUTHENTICATION, &[0, 0, 2, 0, 1, 0])), 2)
        } else {
            s.wmi_event(&auth(), 2).unwrap();
            if phase == 1 {
                s.wmi_event(&completion(1, 0, true), 3).unwrap();
                s.wmi_event(&associated(0), 4)
            } else {
                s.wmi_event(&associated(8), 3).unwrap();
                s.wmi_event(&associated(9), 4)
            }
        };
        assert_eq!(result, Err(Error::Refused));
        assert!(!s.linked() && s.handshake.is_none());
        drop(s);
        assert_eq!(io.cleared, 1);
        assert_eq!(r.ready, phase != 2);
    }
}

#[test]
fn peer_confirmation_requires_a_complete_zero_status_for_this_vdev_and_peer() {
    for fault in ["no status", "missing peer", "high bit", "extra", "bad tag", "bad length"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&completion(0, 0, false), 1).unwrap();
        s.wmi_event(&auth(), 1).unwrap();
        s.wmi_event(&completion(1, 0, true), 2).unwrap();
        s.wmi_event(&associated(8), 3).unwrap();
        assert_eq!(s.phase, Phase::Peer(8));
        let mut report = peer_confirmation();
        report[12] ^= 1;
        report[20] = 1;
        s.wmi_event(&report, 4).unwrap();
        assert_eq!(s.phase, Phase::Peer(8));
        let mut report = peer_confirmation();
        match fault {
            "no status" => { report[4] = 12; report.truncate(20); }
            "missing peer" => report[20] = 1,
            "high bit" => report[23] = 128,
            "extra" => report.extend_from_slice(&[0; 4]),
            "bad tag" => report[6] ^= 1,
            _ => report.truncate(23),
        }
        assert_eq!(s.wmi_event(&report, 5), Err(Error::Transport), "{fault}");
        assert!(!s.linked() && s.handshake.is_none());
        if fault == "missing peer" {
            assert_eq!((s.join_check().step, s.join_check().status), ("PEER STATUS", Some(1)));
        }
        drop(s);
        assert_eq!(io.cleared, 1);
        assert_eq!((io.pair, io.group), (0, 0));
    }
}

#[test]
fn invalid_peer_reports_and_rates_cannot_advance_the_station() {
    for failure in ["associate", "up", "short", "missing", "unsupported", "timeout"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io { fail: failure, ..Io::default() };
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&completion(0, 0, false), 1).unwrap();
        s.wmi_event(&auth(), 1).unwrap();
        s.wmi_event(&completion(1, 0, true), 2).unwrap();
        if failure == "missing" {
            let no_rates = management(frame::ASSOCIATION_RESPONSE, &[17, 0, 0, 0, 8, 192]);
            assert_eq!(s.wmi_event(&rx(8, &no_rates), 3), Err(Error::Refused));
        } else if failure == "unsupported" {
            let mut basic = associated(8);
            basic[84] = 255;
            assert_eq!(s.wmi_event(&basic, 3), Err(Error::Refused));
        } else {
            let mut result = s.wmi_event(&associated(8), 3);
            if failure != "associate" {
                assert_eq!(s.phase, Phase::Peer(8));
                result = match failure {
                    "timeout" => s.tick(JOIN_MS),
                    "short" => s.wmi_event(&peer_confirmation()[..19], 4),
                    _ => s.wmi_event(&peer_confirmation(), 4),
                };
            }
            assert_eq!(result, Err(if failure == "timeout" { Error::Timeout } else { Error::Transport }));
        }
        assert!(!s.linked());
        drop(s);
        assert_eq!(io.cleared, 1);
    }
    let mut r = radio(&scan::own_rsne());
    r.station_services.peer_confirmation = false;
    let mut io = Io::default();
    assert_eq!(Station::join(&mut r, &mut io, &[8], b"lab", BSSID, 8, &PMK, 0).err(), Some(Error::Unsupported));
    assert!(io.ids.is_empty());
}

#[test]
fn only_completed_unique_rx_slots_reach_the_supplicant() {
    use wmi::rx_ring::RX_BASE;
    for fault in ["wrong-peer", "trailer", "alias", "reused", "index", "attention", "missing-done", "sender"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let sent = io.tx.clone();
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        let mut ap = Authenticator::new(PMK, AP, OWN, &scan::own_rsne(), [9; 32]).unwrap();
        let mut buf = [0; FRAME_MAX];
        let n = ap.message_1(&mut buf).unwrap();
        let mut pkt = indication(&mut s, &ethernet(&buf[..n]), 0);
        let at = RX_BASE + 3 * wmi::BUF;
        match fault {
            "wrong-peer" => pkt[2] = 8,
            "trailer" => pkt.push(0),
            "alias" => {
                pkt[6] = 2;
                pkt.extend_from_within(8..);
            }
            "reused" => {
                s.htt_event(&pkt, &[5; 32], 4).unwrap();
                assert_eq!(sent.borrow().len(), 3);
                assert_eq!(s.io.pool().load(at + 4), 0);
                assert_eq!(s.io.pool().load(wmi::POOL_SIZE), 0);
            }
            "index" => s.io.pool().store(wmi::POOL_SIZE, 2),
            "attention" => s.io.pool().store(at + 4, (1 << 31) | (1 << 29)),
            "missing-done" => s.io.pool().store(at + 4, 0),
            "sender" => s.io.pool().store(at + 74 * 4 + 12, 0),
            _ => unreachable!(),
        }
        let outcome = s.htt_event(&pkt, &[5; 32], 5);
        if matches!(fault, "wrong-peer" | "attention" | "sender") {
            assert!(outcome.is_ok() && s.phase == Phase::Keys);
            assert_eq!(s.io.pool().load(wmi::POOL_SIZE), 0);
        } else {
            assert_eq!(outcome, Err(Error::Transport));
            assert!(!s.radio.ready);
        }
        assert_eq!(sent.borrow().len(), if fault == "reused" { 3 } else { 2 });
    }
}

#[test]
fn extended_completion_keeps_status_and_descriptor_and_refuses_ambiguous_tails() {
    let parse = |pkt: &[u8]| {
        let (event, fields) = wmi::WmiIter::parse(pkt).unwrap();
        management::report(event, fields)
    };
    for len in (8..=44).step_by(4) {
        let mut packet = completion(7, 3, false);
        packet[4] = len;
        packet.resize(8 + len as usize, 0x61);
        let expected = if matches!(len, 16 | 20 | 40) { Ok((7, 3)) } else { Err(Error::Transport) };
        assert_eq!(parse(&packet), expected);
        packet.extend_from_slice(&[0, 0, 18, 0]);
        assert_eq!(parse(&packet), expected);
        packet.extend_from_slice(&[0, 0, 18, 0]);
        assert_eq!(parse(&packet), Err(Error::Transport));
    }
    let mut bundle = completion(49, 1, true);
    bundle.extend_from_slice(&[0, 0, 16, 0, 0, 0, 16, 0, 0, 0, 18, 0]);
    assert_eq!(parse(&bundle), Ok((49, 1)));
    bundle[28] = 4;
    bundle.extend_from_slice(&[0; 4]);
    assert_eq!(parse(&bundle), Err(Error::Transport));
    let mut missing_status = completion(0, 0, true);
    missing_status.truncate(20);
    missing_status.extend_from_slice(&[0, 0, 16, 0]);
    assert_eq!(parse(&missing_status), Err(Error::Transport));
}

#[test]
fn association_trace_distinguishes_tx_failure_from_ap_refusal_and_malformed_rx() {
    for fault in ["completion", "refused", "rx", "report"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&auth(), 1).unwrap();
        s.wmi_event(&completion(0, 0, false), 2).unwrap();
        assert_eq!(s.join_check().step, "MGMT SUBMIT");
        let (packet, step, status, error) = match fault {
            "completion" => {
                s.wmi_event(&associated(8), 3).unwrap();
                (completion(1, 3, false), "TX COMPLETE", Some(3), Error::Transport)
            }
            "refused" => (rx(8, &management(frame::ASSOCIATION_RESPONSE, &[17,0,17,0,0,0])),
                "ASSOC RESPONSE", Some(17), Error::Refused),
            "rx" => (vec![1, 0x70, 0, 0], "MGMT RX", None, Error::Transport),
            _ => (vec![6, 0x70, 0, 0], "TX REPORT", None, Error::Transport),
        };
        assert_eq!(s.wmi_event(&packet, 4), Err(error));
        let trace = s.join_check();
        assert_eq!((trace.step, trace.status), (step, status));
        assert!(trace.tx_pending && !s.linked());
        assert_eq!(trace.early_reply, fault == "completion");
        assert_eq!(*s.pmk, [0; 32]);
    }
}

#[test]
fn no_ack_retries_only_the_current_association_with_fresh_descriptors() {
    for recover in [false, true] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let frames = io.tx.clone();
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&completion(0, 0, false), 1).unwrap();
        s.wmi_event(&auth(), 2).unwrap();
        for n in 1..=2u32 {
            s.wmi_event(&completion(n, 3, n == 2), 3).unwrap();
            assert_eq!(s.pending, Some(n + 1));
            s.wmi_event(&completion(n, 0, false), 4).unwrap();
            assert_eq!(s.pending, Some(n + 1));
            assert_eq!(s.phase, Phase::Association);
            let sent = frames.borrow();
            let mut expected = sent[1].clone();
            assert_eq!(expected[1] & frame::RETRY, 0);
            expected[1] |= frame::RETRY;
            assert_eq!(sent[1 + n as usize], expected);
        }
        if recover {
            s.wmi_event(&completion(3, 0, false), 5).unwrap();
            s.wmi_event(&associated(8), 6).unwrap();
            assert_eq!(s.phase, Phase::Peer(8));
        } else {
            assert_eq!(s.wmi_event(&completion(3, 3, false), 5), Err(Error::Transport));
            assert_eq!((s.join_check().retries, s.join_check().status), (2, Some(3)));
            assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
            assert!(s.event().is_none() && *s.pmk == [0; 32]);
        }
        assert!(!s.linked());
        assert_eq!(frames.borrow().len(), 4);
    }
}

#[test]
fn no_retry_after_an_early_reply_or_with_an_exhausted_descriptor_set() {
    for exhaust in [false, true] {
        let mut r = radio(&scan::own_rsne());
        if exhaust { r.next_management = management::DESCRIPTORS - 2; }
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        if exhaust {
            s.wmi_event(&completion(management::DESCRIPTORS - 2, 0, false), 1).unwrap();
            s.wmi_event(&auth(), 2).unwrap();
        } else {
            s.wmi_event(&auth(), 2).unwrap();
        }
        let id = s.pending.unwrap();
        assert_eq!(s.wmi_event(&completion(id, 3, false), 5), Err(Error::Transport));
        assert_eq!(s.join_check().retries, 0);
        assert!(!s.linked() && s.pending.is_none());
    }
}

#[test]
fn retry_authentication_keeps_its_sequence_and_resets_the_budget_for_association() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    let tx = io.tx.clone();
    let mut s = join(&mut r, &mut io);
    s.wmi_event(&completion(0, 3, false), 1).unwrap();
    assert_eq!(s.pending, None);
    s.wmi_event(&completion(0, 0, false), 2).unwrap();
    s.wmi_event(&auth(), 3).unwrap();
    s.pump(&[0; 32], 100).unwrap();
    assert_eq!(s.pending, None);
    assert_eq!(s.phase, Phase::Authentication);
    s.pump(&[0; 32], 101).unwrap();
    assert_eq!(s.pending, Some(1));
    s.wmi_event(&completion(1, 3, true), 102).unwrap();
    s.pump(&[0; 32], 301).unwrap();
    assert_eq!(s.pending, None);
    s.pump(&[0; 32], 302).unwrap();
    assert_eq!(s.pending, Some(2));
    s.wmi_event(&completion(2, 0, false), 303).unwrap();
    s.wmi_event(&auth(), 304).unwrap();
    assert_eq!(s.phase, Phase::Association);
    assert_eq!(s.join_check().retries, 0);
    s.wmi_event(&completion(3, 3, false), 305).unwrap();
    s.wmi_event(&completion(4, 0, false), 306).unwrap();
    s.wmi_event(&associated(8), 307).unwrap();
    assert_eq!(s.phase, Phase::Peer(8));
    let sent = tx.borrow();
    let mut first = sent[0].clone();
    first[1] |= frame::RETRY;
    assert_eq!(sent[1], first);
    assert_eq!(sent[2], first);
    assert_eq!(sent[3][1] & frame::RETRY, 0);
    assert_ne!(sent[4][1] & frame::RETRY, 0);
}

#[test]
fn authentication_no_ack_never_consumes_the_last_descriptor_or_retries_forever() {
    for remaining in [2, 3, 4, 8] {
        let mut r = radio(&scan::own_rsne());
        r.next_management = management::DESCRIPTORS - remaining;
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        let retries = (remaining - 2).min(2);
        for n in 0..u64::from(retries) {
            s.wmi_event(&completion(s.pending.unwrap(), 3, false), n * 250 + 1).unwrap();
            assert_eq!(s.pending, None);
            s.pump(&[0; 32], n * 250 + 201).unwrap();
        }
        assert_eq!(s.wmi_event(&completion(s.pending.unwrap(), 3, false), 501), Err(Error::Transport));
        assert_eq!(u32::from(s.join_check().retries), retries);
        assert!(!s.linked() && s.pending.is_none());
        drop(s);
        assert!(r.next_management < management::DESCRIPTORS);
    }
}

#[test]
fn no_authentication_retry_after_leave_or_near_the_join_deadline() {
    for leave in [false, true] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let frames = io.tx.clone();
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&completion(0, 3, false), JOIN_MS - 200).unwrap();
        if leave { s.leave().unwrap(); }
        let outcome = s.pump(&[0; 32], JOIN_MS - 100);
        assert_eq!(outcome, Err(if leave { Error::Left } else { Error::Transport }));
        assert_eq!(frames.borrow().len(), 1);
        assert!(s.pending.is_none() && !s.linked());
    }
}

#[test]
fn acknowledged_management_without_a_response_restarts_the_request_after_idle() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    let tx = io.tx.clone();
    let mut s = join(&mut r, &mut io);
    s.pump(&[0; 32], 900).unwrap();
    assert_eq!(tx.borrow().len(), 1);
    s.wmi_event(&completion(0, 0, false), 901).unwrap();
    s.pump(&[0; 32], 1500).unwrap();
    assert_eq!(tx.borrow().len(), 1);
    s.pump(&[0; 32], 1501).unwrap();
    assert_eq!(s.pending, Some(1));
    s.wmi_event(&completion(0, 0, false), 1502).unwrap();
    assert_eq!(s.pending, Some(1));
    s.wmi_event(&auth(), 1503).unwrap();
    s.wmi_event(&completion(1, 0, false), 1504).unwrap();
    assert_eq!(s.phase, Phase::Association);
    s.wmi_event(&completion(2, 0, false), 1510).unwrap();
    s.pump(&[0; 32], 2110).unwrap();
    s.wmi_event(&completion(3, 3, false), 2111).unwrap();
    s.wmi_event(&completion(4, 0, false), 2112).unwrap();
    s.pump(&[0; 32], 3000).unwrap();
    assert_eq!(s.pending, None);
    s.wmi_event(&associated(8), 3001).unwrap();
    assert_eq!(s.phase, Phase::Peer(8));
    let frames = tx.borrow();
    assert_eq!(frames.len(), 5);
    for (i, frame) in frames.iter().enumerate() {
        assert_eq!(frame[1] & frame::RETRY != 0, i == 4);
        assert_eq!(u16::from_le_bytes([frame[22], frame[23]]) >> 4, [1, 2, 3, 4, 4][i]);
    }
}

#[test]
fn no_response_never_spends_reserved_association_id_or_restarts_the_join_deadline() {
    for (remaining, when) in [(2, 601), (8, JOIN_MS - 1)] {
        let mut r = radio(&scan::own_rsne());
        r.next_management = management::DESCRIPTORS - remaining;
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        s.wmi_event(&completion(management::DESCRIPTORS - remaining, 0, false), 1).unwrap();
        s.pump(&[0; 32], when).unwrap();
        assert!(s.pending.is_none());
        assert_eq!(s.pump(&[0; 32], JOIN_MS), Err(Error::Timeout));
        assert!(s.radio.ready);
    }
}

#[test]
fn fatal_rx_keeps_one_loss_event_and_records_only_the_failed_check() {
    use wmi::rx_ring::RX_BASE;
    for why in ["RX OFFLOAD", "RX FRAGMENT", "RX RESERVED", "RX VDEV", "RX PADDING",
                "RX EMPTY", "RX SIZE", "RX INCOMPLETE", "RX INDEX", "RX DUPLICATE", "RX RANGE", "RX ALIGN"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        let mut pkt = indication(&mut s, &ethernet(&[0; 64]), 0);
        let at = RX_BASE + 3 * wmi::BUF;
        match why {
            "RX OFFLOAD" => pkt[1] = 32,
            "RX FRAGMENT" => pkt[1] = 64,
            "RX RESERVED" => pkt[5] = 1,
            "RX VDEV" => pkt[4] = 1,
            "RX PADDING" => pkt[19] = 1,
            "RX EMPTY" => pkt[16..18].fill(0),
            "RX SIZE" => pkt[16..18].fill(255),
            "RX INCOMPLETE" => s.io.pool().store(at + 4, 0),
            "RX INDEX" => s.io.pool().store(wmi::POOL_SIZE, 2),
            "RX DUPLICATE" => { pkt[6] = 2; pkt.extend_from_within(8..); }
            "RX RANGE" => pkt[8..16].fill(0),
            "RX ALIGN" => pkt[8] = 1,
            _ => unreachable!(),
        }
        assert_eq!(s.htt_event(&pkt, &[5; 32], 4), Err(Error::Transport));
        assert_eq!(s.join_check().step, why);
        assert!(!s.radio.ready && !s.linked());
        assert_eq!(s.radio.terminal_event(), Some(RadioEvent::LinkDown { bssid: BSSID, channel: 8, reason: 0 }));
        assert_eq!(s.radio.terminal_event(), None);
    }
}

#[test]
fn terminal_event_never_publishes_old_success_or_drains_a_healthy_radio() {
    let mut r = radio(&scan::own_rsne());
    let up = RadioEvent::LinkUp { bssid: BSSID, channel: 8 };
    r.push_event(up);
    assert_eq!(r.terminal_event(), None);
    assert_eq!(r.pop_event(), Some(up));
    r.push_event(up);
    let down = RadioEvent::LinkDown { bssid: BSSID, channel: 8, reason: 0 };
    r.push_event(down);
    r.transport_failed();
    assert_eq!(r.terminal_event(), Some(down));
    assert_eq!(r.pop_event(), None);
}

#[test]
fn unknown_linked_header_cannot_bypass_completion_or_layout_checks() {
    for why in ["RX OFFLOAD", "RX FRAGMENT", "RX VDEV", "RX COUNT", "RX RANGE", "RX DUPLICATE", "RX INCOMPLETE"] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        s.phase = Phase::Up;
        let mut pkt = indication(&mut s, &ethernet(&[0; 64]), 2);
        pkt[5] = 1;
        let index = s.io.pool().load(wmi::POOL_SIZE);
        match why {
            "RX OFFLOAD" => pkt[1] = 32,
            "RX FRAGMENT" => pkt[1] = 64,
            "RX VDEV" => pkt[4] = 1,
            "RX COUNT" => pkt[6] = 2,
            "RX RANGE" => pkt[8..16].fill(0),
            "RX DUPLICATE" => { pkt[6] = 2; pkt.extend_from_within(8..); }
            "RX INCOMPLETE" => s.io.pool().store(wmi::rx_ring::RX_BASE + 3 * wmi::BUF + 4, 0),
            _ => unreachable!(),
        }
        assert_eq!(s.htt_event(&pkt, &[5; 32], 4), Err(Error::Transport));
        assert_eq!(s.join_check().step, why);
        assert_eq!(s.dropped_header(), 0);
        assert_eq!(s.io.pool().load(wmi::POOL_SIZE), index);
        assert!(!s.radio.ready && !s.linked());
    }
}

#[test]
fn unacknowledged_data_keeps_the_link_but_a_transport_fault_ends_it() {
    for fatal in [false, true] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        io.fail = if fatal { "data-fatal" } else { "data-noack" };
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        s.phase = Phase::Up;
        let mut eth = ethernet(&[0; 46]);
        eth[6..12].copy_from_slice(&OWN);
        eth[12..14].copy_from_slice(&[8, 6]);
        if fatal {
            assert_eq!(s.send(&eth), Err(Error::Transport));
            assert!(!s.linked());
            assert_eq!(s.data_counts(), (0, 0));
            assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
        } else {
            assert_eq!(s.send(&eth), Ok(()));
            assert_eq!(s.data_counts(), (0, 0));
            s.pump(&[0; 32], 8).unwrap();
            assert_eq!(s.take_completion(), Some(DataStatus::NoAck));
            assert!(s.linked() && s.event().is_none());
            assert_eq!(s.data_counts(), (1, 1));
            eth[12..14].copy_from_slice(&[0x88, 0x8e]);
            assert_eq!(s.send(&eth), Err(Error::Refused));
            assert!(s.linked());
        }
    }
}

#[test]
fn data_counts_exclude_busy_rejected_and_control_frames() {
    for (failure, expected, lost) in [("data-noack", Ok(()), 1), ("data-busy", Err(Error::Busy), 0)] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        io.fail = failure;
        io.group = 2;
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        s.phase = Phase::Up;
        let mut eth = ethernet(&[0; 46]);
        eth[6..12].copy_from_slice(&OWN);
        eth[12..14].copy_from_slice(&[8, 6]);
        assert_eq!(s.data_counts(), (0, 0));
        assert_eq!(s.send(&eth), expected);
        assert_eq!(s.data_counts(), (0, 0));
        s.pump(&[0; 32], 8).unwrap();
        assert_eq!(s.data_counts(), (lost, lost));
        s.send(&eth).unwrap();
        s.pump(&[0; 32], 9).unwrap();
        eth[12..14].copy_from_slice(&[0x88, 0x8e]);
        assert_eq!(s.send(&eth), Err(Error::Refused));
        assert_eq!(s.data_counts(), (lost + 1, lost));
    }
}

#[test]
fn invalid_completion_after_submission_disconnects_even_without_a_new_request() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io { fail: "data-stale", group: 2, ..Io::default() };
    let mut s = join(&mut r, &mut io);
    associate(&mut s);
    s.phase = Phase::Up;
    let mut eth = ethernet(&[0; 46]);
    eth[6..12].copy_from_slice(&OWN);
    eth[12..14].copy_from_slice(&[8, 6]);
    s.send(&eth).unwrap();
    assert_eq!(s.pump(&[0; 32], 8), Err(Error::Transport));
    assert_eq!(s.join_check().step, "DATA COMPLETION");
    assert_eq!(s.data_counts(), (0, 0));
    assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
    assert!(!s.linked() && !s.radio.ready);
}

#[test]
fn only_sustained_unacknowledged_data_can_expire_a_peer() {
    let mut run = PeerLoss::default();
    for i in 0..50 { run.completed(DataStatus::NoAck, 100 + i); }
    assert!(!run.sustained());
    run.completed(DataStatus::NoAck, 30_150);
    assert_eq!(run.missing, 1);
    for reset in [DataStatus::Ack, DataStatus::Discard, DataStatus::Postpone] {
        let mut run = PeerLoss::default();
        run.completed(DataStatus::NoAck, 30_150);
        for i in 0..7 { run.completed(DataStatus::NoAck, 31_000 + 2_000 * i); }
        assert!(run.sustained());
        run.completed(reset, 45_000);
        assert!(!run.sustained());
        assert_eq!(run.missing, 0);
    }
    let mut run = PeerLoss::default();
    for i in 0..7 { run.completed(DataStatus::NoAck, 2_000 * i); }
    assert!(!run.sustained());
    run.completed(DataStatus::NoAck, 14_000);
    assert!(run.sustained());
}

#[test]
fn silence_after_the_last_completion_cannot_extend_a_short_outage() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    io.outcomes.extend([DataStatus::NoAck; 8]);
    let mut s = join(&mut r, &mut io);
    associate(&mut s);
    s.phase = Phase::Up;
    for i in 0..8 { assert!(!s.pump(&[0; 32], 10 + 1000 * i).unwrap()); }
    assert!(!s.pump(&[0; 32], 200_000).unwrap());
    assert!(s.linked() && s.event().is_none());
}

#[test]
fn a_silent_peer_releases_the_radio_only_after_complete_cleanup() {
    for clear in [true, false] {
        let mut r = radio(&scan::own_rsne());
        let mut io = Io::default();
        io.outcomes.extend([DataStatus::NoAck; 9]);
        if !clear { io.fail = "clear"; }
        let mut s = join(&mut r, &mut io);
        associate(&mut s);
        s.phase = Phase::Up;
        for i in 0..8 { s.pump(&[0; 32], 10 + 1000 * i).unwrap(); }
        assert_eq!(s.pump(&[0; 32], 8010), Err(if clear { Error::Left } else { Error::Transport }));
        assert_eq!(s.data_counts(), (9, 9));
        assert_eq!(s.join_check().step, "DATA ACK LOSS");
        assert!(!s.linked() && !s.radio.can_rescan());
        assert_eq!(s.event(), Some(RadioEvent::LinkDown { bssid: BSSID, channel: 8, reason: 0 }));
        assert!(s.event().is_none());
        drop(s);
        assert!(io.reclaim);
        assert_eq!(io.cleared, 1);
        assert_eq!(r.can_rescan(), clear);
        if clear {
            let mut next = Io::default();
            let mut new = join(&mut r, &mut next);
            assert_eq!(new.loss.missing, 0);
            // The radio never reuses management descriptors from the old association.
            assert_eq!(new.radio.next_management, 3);
            new.wmi_event(&completion(0, 0, false), 1).unwrap();
            new.wmi_event(&auth(), 2).unwrap();
            assert_eq!(new.phase, Phase::Authentication);
            new.wmi_event(&completion(2, 0, false), 3).unwrap();
            assert_eq!(new.phase, Phase::Association);
            new.wmi_event(&associated(8), 4).unwrap();
            new.wmi_event(&completion(3, 0, true), 5).unwrap();
            assert_eq!(new.phase, Phase::Peer(8));
            new.wmi_event(&peer_confirmation(), 6).unwrap();
            assert_eq!(new.phase, Phase::Keys);
            assert!(!new.linked());
        }
    }
}

#[test]
fn only_fresh_protected_rx_resets_a_gap_before_teardown() {
    let mut r = radio(&scan::own_rsne());
    let mut io = Io::default();
    let mut s = join(&mut r, &mut io);
    associate(&mut s);
    s.phase = Phase::Up;
    let mut eth = ethernet(&[0; 46]);
    eth[12..14].copy_from_slice(&[8, 6]);
    inject(&mut s, &eth, 1, 7).unwrap();
    for i in 0..9 { s.loss.completed(DataStatus::NoAck, 10 + 1000 * i); }
    inject(&mut s, &eth, 1, 8011).unwrap();
    assert!(s.loss.sustained());
    inject(&mut s, &eth, 0, 8012).unwrap();
    assert!(s.loss.sustained());
    inject(&mut s, &eth, 2, 8013).unwrap();
    assert_eq!(s.loss.missing, 0);
    s.pump(&[0; 32], 8020).unwrap();
    assert!(s.linked() && s.event().is_none());
}
