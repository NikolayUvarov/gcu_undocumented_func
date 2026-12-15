//! A local test AP, genuine signed EAPOL replies and explicit device completion faults.
extern crate std;
use super::*;
use crate::wmi_htt as wmi;
use std::{cell::RefCell, rc::Rc, vec, vec::Vec};
use wpa::{authenticator::{Authenticator, FRAME_MAX}, eapol::Gtk};

const OWN: Mac = [2, 0, 0, 0, 0, 1];
const AP: Mac = [2, 0, 0, 0, 0, 2];
const BSSID: u64 = 0x0200_0000_0002;
const PMK: [u8; 32] = [0x51; 32];

#[derive(Default)]
struct Io {
    fail: &'static str,
    tx: Rc<RefCell<Vec<Vec<u8>>>>,
    pair: usize,
    group: usize,
    cleared: usize,
}

impl PeerIo for Io {
    fn prepare(&mut self, ap: Mac, channel: u8) -> bool { assert_eq!((ap, channel), (AP, 8)); self.fail != "prepare" }
    fn management(&mut self, bytes: &[u8]) -> bool { self.tx.borrow_mut().push(bytes.to_vec()); self.fail != "management" }
    fn associate(&mut self, aid: u16) -> bool { assert_eq!(aid, 8); self.fail != "associate" }
    fn eapol(&mut self, eth: &[u8]) -> bool {
        assert_eq!((&eth[..6], &eth[6..12], &eth[12..14]), (&AP[..], &OWN[..], &[0x88, 0x8e][..]));
        self.tx.borrow_mut().push(eth[14..].to_vec());
        self.fail != "reply" || self.pair == 0
    }
    fn pairwise(&mut self, _: &[u8; 16]) -> bool { self.pair += 1; self.fail != "pair" }
    fn group(&mut self, id: u8, _: &[u8; 16], rsc: [u8; 8]) -> bool {
        self.group += 1;
        assert_eq!(id, 1);
        assert_eq!(rsc[0], 9);
        self.fail != "group"
    }
    fn clear(&mut self) -> bool { self.cleared += 1; self.fail != "clear" }
}

fn radio(rsn: &[u8]) -> WcnRadio {
    let mut r = WcnRadio::new();
    r.service = Some(wmi::ServiceReady { abi_revision: 1186, rf_chains: 1, memory_requests: 0, max_scan_channels: 68 });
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

fn associate(s: &mut Station<'_>) {
    let auth = management(frame::AUTHENTICATION, &[0, 0, 2, 0, 0, 0]);
    s.management(6, &auth, 1).unwrap();
    assert_eq!(s.phase, Phase::Authentication);
    s.management(8, &auth, 2).unwrap();
    assert_eq!(s.phase, Phase::Association);
    s.management(8, &management(frame::ASSOCIATION_RESPONSE, &[17, 0, 0, 0, 8, 192]), 3).unwrap();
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
    s.eapol(8, &alien, &[5; 32], 4).unwrap();
    s.eapol(8, &ethernet(&buf[..n]), &[5; 32], 5).unwrap();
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
    let result = s.eapol(8, &third, &[6; 32], 6);
    if bad_mic || !fail.is_empty() {
        assert_eq!(result, Err(if bad_mic { Error::Handshake } else { Error::Transport }));
        assert!(!s.linked());
        assert!(matches!(s.event(), Some(RadioEvent::LinkDown { .. })));
        assert!(s.handshake.is_none() && *s.pmk == [0; 32]);
        drop(s);
        assert_eq!(io.cleared, 1);
        assert_eq!(r.joined_bssid, 0);
        assert_eq!(io.group, usize::from(matches!(fail, "group" | "reply")));
        return;
    }
    result.unwrap();
    ap.confirmation(&sent.borrow()[3]).unwrap();
    assert_eq!(s.event(), Some(RadioEvent::LinkUp { bssid: BSSID, channel: 8 }));
    s.eapol(8, &third, &[6; 32], 7).unwrap();
    assert!(s.linked() && s.event().is_none());
    assert_eq!(sent.borrow().len(), 4);
    gtk.key[0] ^= 1;
    n = ap.group(&gtk, [9; 8], &mut buf).unwrap();
    s.eapol(8, &ethernet(&buf[..n]), &[6; 32], 8).unwrap();
    assert!(s.linked() && s.event().is_none());
    let end = management(frame::DEAUTHENTICATION, &[4, 0]);
    assert_eq!(s.management(8, &end, 9), Err(Error::Left));
    assert!(matches!(s.event(), Some(RadioEvent::LinkDown { reason: 4, .. })));
    assert!(!s.linked() && s.handshake.is_none() && *s.pmk == [0; 32]);
    drop(s);
    assert_eq!((io.pair, io.group, io.cleared), (1, 2, 1));
    assert_eq!(r.joined_bssid, 0);
    ap.confirmation(sent.borrow().last().unwrap()).unwrap();
}

#[test]
fn join_rekey_duplicate_and_leave() { handshake("", false); }

#[test]
fn no_link_on_bad_mic_or_partial_install() {
    handshake("", true);
    for fault in ["pair", "group", "reply"] { handshake(fault, false); }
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
    assert_eq!(s.tick(JOIN_MS), Err(Error::Timeout));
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
