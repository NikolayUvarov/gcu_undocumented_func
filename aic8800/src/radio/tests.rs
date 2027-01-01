//! The radio against the chip's model (tests/aic8800_chip.rs) and a test access point (wpa's authenticator): genuine
//! EAPOL frames both ways; the answer before any key, the keys, the port, then the link; every way a join ends, with
//! the keys out of the firmware and nothing of the association kept. Made-up networks and keys (MC-12.1).
#![allow(dead_code)]
use super::*;
use crate::fw;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::{vec, vec::Vec};
use wpa::authenticator::{Authenticator, FRAME_MAX};
use wpa::eapol::Gtk;

include!("../../../tests/aic8800_chip.rs");

const OWN: [u8; 6] = [2, 0, 0, 0, 0, 1];
const AP: [u8; 6] = [2, 0, 0, 0, 0, 2];
const OTHER: [u8; 6] = [2, 0, 0, 0, 0, 3];
const PMK: [u8; 32] = [0x51; 32];
const CH: u8 = 6;
const STA: u8 = 9;
const GTK: Gtk = Gtk { id: 1, key: [0x77; 16] };
const CHANNELS: [u8; 15] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 36, 40];

fn random(out: &mut [u8; 32]) -> bool { out.fill(0x5A); true }

fn radio() -> (Radio<'static, Direct>, Rc<RefCell<Fw>>) {
    let (ctl, fw) = control();
    NOTES.with(|n| n.borrow_mut().clear());
    (Radio::new(ctl, (Box::leak(vec![0; FRAMES_BYTES].into_boxed_slice()), Box::leak(vec![0; reorder::BYTES].into_boxed_slice())), 0, OWN, true, &CHANNELS, random, noted), fw)
}

// SCANU_RESULT_IND's parameters for a beacon of `bssid`.
fn result(bssid: [u8; 6], ssid: &[u8], channel: u8, rssi: i8, privacy: bool, rsn: &[u8]) -> Vec<u8> {
    let mut frame = vec![0u8; 24 + 12];
    frame[0] = 0x80;
    frame[16..22].copy_from_slice(&bssid);
    frame[34] = if privacy { 0x11 } else { 0x01 };
    frame.extend_from_slice(&[0, ssid.len() as u8]);
    frame.extend_from_slice(ssid);
    frame.extend_from_slice(&[3, 1, channel]);
    frame.extend_from_slice(rsn);
    let mut p = vec![0u8; scan::RESULT_HEADER];
    p[0..2].copy_from_slice(&(frame.len() as u16).to_le_bytes());
    p[4..6].copy_from_slice(&msg::frequency(channel).to_le_bytes());
    p[6] = if channel > 14 { msg::BAND_5G } else { msg::BAND_2G4 };
    p[9] = rssi as u8;
    p.extend_from_slice(&frame);
    p
}

fn scanned(r: &mut Radio<Direct>, fw: &Rc<RefCell<Fw>>, results: &[Vec<u8>]) {
    let mut records: Vec<Vec<u8>> = results.iter().map(|p| e2a(msg::SCANU_RESULT_IND, p)).collect();
    records.push(e2a(msg::SCANU_START_CFM, &[0, 0, results.len() as u8]));
    fw.borrow_mut().after.insert(msg::SCANU_START_REQ, records);
    r.scan(&[]).unwrap();
    assert!(until(r, |r| r.waiting().0 > 0));
    assert_eq!(r.event().unwrap().happened, Happened::ScanDone);
}

fn lab(r: &mut Radio<Direct>, fw: &Rc<RefCell<Fw>>) { scanned(r, fw, &[result(AP, b"lab", CH, -50, true, &own_rsne())]); }

// SM_CONNECT_IND's parameters: the status, the access point, its station index.
fn connect_ind(status: u16) -> Vec<u8> { connect_ind_of(status, AP) }
fn connect_ind_of(status: u16, ap: [u8; 6]) -> Vec<u8> {
    let mut p = vec![0u8; msg::CONNECT_IND_PARAM];
    p[0..2].copy_from_slice(&status.to_le_bytes());
    p[2..8].copy_from_slice(&ap);
    p[10] = STA;
    p[11] = CH;
    p[820..822].copy_from_slice(&3u16.to_le_bytes());
    p
}

// A data record as the chip uploads it: RX header, then an 802.11 data frame from the DS (access point `transmitter`).
fn rx(dst: [u8; 6], src: [u8; 6], transmitter: [u8; 6], ethertype: [u8; 2], body: &[u8], protected: bool) -> Vec<u8> {
    let mut mpdu = vec![0x08, 0x02, 0, 0];
    for a in [dst, transmitter, src] { mpdu.extend_from_slice(&a); }
    mpdu.extend_from_slice(&[0x10, 0]);
    if protected { mpdu.extend_from_slice(&[1, 0, 0, 0x20, 0, 0, 0, 0]); }
    mpdu.extend_from_slice(&[0xAA, 0xAA, 0x03, 0, 0, 0]);
    mpdu.extend_from_slice(&ethertype);
    mpdu.extend_from_slice(body);
    let mut record = vec![0u8; bus::RX_HW_HEADER];
    record[0..2].copy_from_slice(&(mpdu.len() as u16).to_le_bytes());
    let decr = if protected { data::DECR_CCMP128 } else { data::DECR_NONE };
    record[data::RX_STATUS_AT..data::RX_STATUS_AT + 4].copy_from_slice(&(decr << 2).to_le_bytes());
    let flags = data::RX_FLAG_UPLOAD | (STA as u32) << 16;
    record[data::RX_FLAGS_AT..data::RX_FLAGS_AT + 4].copy_from_slice(&flags.to_le_bytes());
    record.extend_from_slice(&mpdu);
    while record.len() % 4 != 0 { record.push(0); }
    record
}

fn eapol_to_station(frame: &[u8]) -> Vec<u8> { eapol_of(AP, frame) }
fn eapol_of(ap: [u8; 6], frame: &[u8]) -> Vec<u8> { rx(OWN, ap, ap, [0x88, 0x8E], frame, false) }

fn until(r: &mut Radio<Direct>, done: impl Fn(&Radio<Direct>) -> bool) -> bool {
    for _ in 0..2000 { if done(r) { return true; } r.pump().unwrap(); }
    done(r)
}

// A data frame the station sent: its descriptor and payload.
fn sent(record: &[u8]) -> (&[u8], &[u8]) { (&record[4..4 + data::DESC], &record[4 + data::DESC..]) }

// The frame kinds the chip took, in order: a message's id, or 0 for a data frame.
fn order(fw: &Fw) -> Vec<u16> { fw.frames.iter().map(|f| if f[2] == bus::TYPE_DATA { 0 } else { msg::u16_at(f, 8) }).collect() }

fn ids(fw: &Fw) -> Vec<u16> { fw.requests.iter().map(|r| r.0).collect() }

/// Joined and up: scan, join, the 4-way handshake with the test access point. The access point is returned.
fn up(r: &mut Radio<Direct>, fw: &Rc<RefCell<Fw>>) -> Authenticator { up_at(r, fw, AP) }

fn up_at(r: &mut Radio<Direct>, fw: &Rc<RefCell<Fw>>, bssid: [u8; 6]) -> Authenticator {
    let (mut ap, before) = answered(r, fw, bssid);
    let m2 = sent(&fw.borrow().data[before]).1.to_vec();
    ap.message_2(&m2).unwrap();
    let mut m = [0u8; FRAME_MAX];
    let n = ap.message_3(&GTK, [9, 0, 0, 0, 0, 0, 0, 0], &mut m).unwrap();
    {
        let mut f = fw.borrow_mut();
        f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![0, 4], vec![0, 5]]));
        f.queue(vec![eapol_of(bssid, &m[..n])]);
    }
    assert!(until(r, |r| r.linked()), "up");
    let m4 = sent(fw.borrow().data.last().unwrap()).1.to_vec();
    ap.confirmation(&m4).unwrap();
    ap
}

/// Scanned, associated with `bssid`, message 1 answered: the access point, and where message 2 is in the sent frames.
fn answered(r: &mut Radio<Direct>, fw: &Rc<RefCell<Fw>>, bssid: [u8; 6]) -> (Authenticator, usize) {
    scanned(r, fw, &[result(bssid, b"lab", CH, -50, true, &own_rsne())]);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(0, bssid))]);
    r.join(b"lab", bssid, CH, Security::Wpa2Psk, &PMK).unwrap();
    let mut ap = Authenticator::new(PMK, bssid, OWN, &own_rsne(), [0x33; 32]).unwrap();
    let mut m = [0u8; FRAME_MAX];
    let n = ap.message_1(&mut m).unwrap();
    let before = fw.borrow().data.len();
    fw.borrow_mut().queue(vec![eapol_of(bssid, &m[..n])]);
    assert!(until(r, |_| fw.borrow().data.len() > before), "message 2 sent");
    (ap, before)
}

// Every event waiting, in order, as what happened and its cause.
fn events(r: &mut Radio<Direct>) -> Vec<(Happened, Cause)> { std::iter::from_fn(|| r.event().ok()).map(|h| (h.happened, h.cause)).collect() }

// The keys the firmware holds after its requests, by the indexes it gave: `given` for each added, in turn.
fn held(fw: &Fw, given: &[u8]) -> Vec<u8> {
    let (mut keys, mut given) = (Vec::new(), given.iter());
    for (id, p) in &fw.requests {
        match *id {
            msg::MM_KEY_ADD_REQ => { let hw = *given.next().expect("an index for each key"); if !keys.contains(&hw) { keys.push(hw); } }
            msg::MM_KEY_DEL_REQ => keys.retain(|k| *k != p[0]),
            _ => {}
        }
    }
    keys
}

// What the radio logged in this test.
std::thread_local! { static NOTES: RefCell<Vec<std::string::String>> = const { RefCell::new(Vec::new()) }; }
fn noted(line: core::fmt::Arguments) { NOTES.with(|n| n.borrow_mut().push(std::format!("{line}"))); }
fn logged(text: &str) -> usize { NOTES.with(|n| n.borrow().iter().filter(|l| l.contains(text)).count()) }

#[test]
fn a_scan_is_passive_and_keeps_each_bssid_once_at_its_strongest() {
    let (mut r, fw) = radio();
    scanned(&mut r, &fw, &[
        result(AP, b"lab", CH, -70, true, &own_rsne()),
        result(AP, b"lab", CH, -50, true, &own_rsne()),
        result(AP, b"lab", CH, -60, true, &own_rsne()),
        result(OTHER, b"open", 36, -40, false, &[]),
    ]);
    let p = fw.borrow().requests.iter().find(|q| q.0 == msg::SCANU_START_REQ).unwrap().1.clone();
    assert_eq!(p[367] as usize, CHANNELS.len());
    for k in 0..CHANNELS.len() { assert_eq!(msg::Channel::get(&p[6 * k..]).flags, msg::CHAN_NO_IR, "every channel listen-only"); }
    let mut out = [NO_BSS; 16];
    assert_eq!(r.results(0, &mut out), Ok(2));
    assert_eq!((out[0].bssid, out[0].signal, out[0].ssid(), out[0].channel, out[0].privacy, out[0].rsn()), (AP, 50, &b"lab"[..], CH, true, &own_rsne()[..]));
    assert_eq!((out[1].bssid, out[1].signal, out[1].privacy, out[1].rsn_len), (OTHER, 40, false, 0));
    assert_eq!(r.results(1, &mut out), Ok(1));
    assert_eq!(r.results(5, &mut out), Ok(0));
    assert_eq!(r.scan(&[200]), Err(Refusal::Invalid), "a channel the radio may not use");
}

#[test]
fn a_wpa2_join_goes_up_only_after_the_answer_the_keys_and_the_port() {
    let (mut r, fw) = radio();
    let ap = up(&mut r, &fw);
    let f = fw.borrow();
    // The join: this BSS on its channel, the host's control port for EAPOL, the station's RSN element.
    let c = &f.requests.iter().find(|q| q.0 == msg::SM_CONNECT_REQ).unwrap().1;
    assert_eq!((&c[1..4], &c[34..40], msg::u16_at(c, 40), msg::u32_at(c, 48), &c[52..54]), (&b"lab"[..], &AP[..], msg::frequency(CH), msg::CONTROL_PORT_HOST | msg::WPA_WPA2_IN_USE, &[0x88u8, 0x8E][..]));
    assert_eq!(&c[64..64 + 22], &own_rsne()[..]);
    // Message 2, then message 4, each EAPOL to the access point asking a confirm; then the keys, then the port.
    let o = order(&f);
    let at = |id: u16, nth: usize| o.iter().enumerate().filter(|(_, &x)| x == id).nth(nth).unwrap().0;
    assert!(at(0, 1) < at(msg::MM_KEY_ADD_REQ, 0) && at(msg::MM_KEY_ADD_REQ, 1) < at(msg::ME_SET_CONTROL_PORT_REQ, 0), "{o:?}");
    for record in &f.data {
        let (d, _) = sent(record);
        assert_eq!((msg::u32_at(d, 4) >> 31, &d[8..14], &d[14..20], &d[20..22], d[25]), (1, &AP[..], &OWN[..], &[0x88u8, 0x8E][..], STA));
    }
    assert_eq!(f.tx_confirms, 2);
    let keys: Vec<&Vec<u8>> = f.requests.iter().filter(|q| q.0 == msg::MM_KEY_ADD_REQ).map(|q| &q.1).collect();
    assert_eq!((keys[0][1], keys[0][43], keys[0][40], &keys[0][8..24]), (STA, 1, msg::CIPHER_CCMP, &ap.ptk().unwrap().tk[..]));
    assert_eq!((keys[1][0], keys[1][1], keys[1][43], &keys[1][8..24]), (GTK.id, 0xFF, 0, &GTK.key[..]));
    assert_eq!(f.requests.iter().find(|q| q.0 == msg::ME_SET_CONTROL_PORT_REQ).unwrap().1, vec![STA, 1]);
    drop(f);
    assert_eq!(r.event(), Ok(Happening { happened: Happened::LinkUp, bssid: AP, channel: CH, cause: Cause::None, reason: 0 }));
    assert_eq!(r.info().channel, CH);
}

#[test]
fn frames_go_both_ways_once_up_and_only_the_access_points_reach_the_station() {
    let (mut r, fw) = radio();
    let _ap = up(&mut r, &fw);
    let mut eth = vec![0u8; 60];
    eth[0..6].copy_from_slice(&AP);
    eth[6..12].copy_from_slice(&OWN);
    eth[12..14].copy_from_slice(&[0x08, 0x00]);
    eth[14..].iter_mut().enumerate().for_each(|(k, b)| *b = k as u8);
    r.send(&eth).unwrap();
    let (d, payload) = { let f = fw.borrow(); let (d, p) = sent(f.data.last().unwrap()); (d.to_vec(), p.to_vec()) };
    assert_eq!((msg::u16_at(&d, 0), msg::u32_at(&d, 4), &d[20..22], d[22], d[24], d[25]), (46, 0, &[0x08u8, 0x00][..], data::HWQ_BE, 0, STA));
    assert_eq!(payload, eth[14..]);
    assert_eq!(r.send(&eth[..13]), Err(Refusal::Invalid));
    let body: Vec<u8> = (0..40).collect();
    fw.borrow_mut().queue(vec![
        rx(OWN, OTHER, AP, [0x08, 0x00], &body, true),
        rx(OWN, OTHER, OTHER, [0x08, 0x00], &body, true),
        rx([0xFF; 6], OTHER, AP, [0x08, 0x06], &body, true),
    ]);
    assert!(until(&mut r, |r| r.waiting().1 == 2));
    let mut out = [0u8; data::FRAME_MAX];
    let n = r.receive(&mut out).unwrap();
    assert_eq!((&out[0..6], &out[6..12], &out[12..14], &out[14..n]), (&OWN[..], &OTHER[..], &[0x08u8, 0x00][..], &body[..]));
    assert_eq!(&out[..6], &OWN);
    assert_eq!(r.receive(&mut out).map(|_| out[12..14].to_vec()), Ok(vec![0x08, 0x06]));
    assert_eq!(r.receive(&mut out), Err(Refusal::Empty));
}

#[test]
fn a_leave_takes_the_keys_out_disassociates_and_a_rejoin_starts_afresh() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    assert_eq!(r.event().unwrap().happened, Happened::LinkUp);
    assert!(r.holds_keys());
    let from = fw.borrow().requests.len();
    r.leave().unwrap();
    let after: Vec<(u16, Vec<u8>)> = fw.borrow().requests[from..].to_vec();
    assert_eq!(after, vec![(msg::MM_KEY_DEL_REQ, vec![4]), (msg::MM_KEY_DEL_REQ, vec![5]), (msg::SM_DISCONNECT_REQ, vec![3, 0, 0, 0])]);
    assert_eq!(r.event(), Ok(Happening { happened: Happened::LinkDown, bssid: AP, channel: CH, cause: Cause::Left, reason: 0 }));
    assert!(!r.holds_keys() && !r.linked());
    assert_eq!(r.send(&[0; 60]), Err(Refusal::Invalid));
    r.leave().unwrap();
    assert_eq!(r.event(), Err(Refusal::Empty), "no link-down without a link");
    // A new join: a new handshake, a fresh ANonce answered, up again.
    let _ = up(&mut r, &fw);
    assert!(r.linked());
}

#[test]
fn a_refused_key_ends_the_join_without_a_link_and_takes_out_what_went_in() {
    let (mut r, fw) = radio();
    lab(&mut r, &fw);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0))]);
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
    let mut ap = Authenticator::new(PMK, AP, OWN, &own_rsne(), [0x33; 32]).unwrap();
    let mut m = [0u8; FRAME_MAX];
    let n = ap.message_1(&mut m).unwrap();
    fw.borrow_mut().queue(vec![eapol_to_station(&m[..n])]);
    assert!(until(&mut r, |_| fw.borrow().data.len() == 1));
    let m2 = sent(&fw.borrow().data[0]).1.to_vec();
    ap.message_2(&m2).unwrap();
    let n = ap.message_3(&GTK, [0; 8], &mut m).unwrap();
    {
        let mut f = fw.borrow_mut();
        f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![0, 4], vec![1, 0]]));
        f.queue(vec![eapol_to_station(&m[..n])]);
    }
    assert!(until(&mut r, |r| r.waiting().0 > 0));
    assert_eq!(r.event().map(|h| (h.happened, h.cause)), Ok((Happened::LinkDown, Cause::Handshake)));
    let f = fw.borrow();
    assert!(!ids(&f).contains(&msg::ME_SET_CONTROL_PORT_REQ), "no port without every key");
    assert!(f.requests.contains(&(msg::MM_KEY_DEL_REQ, vec![4])) && ids(&f).contains(&msg::SM_DISCONNECT_REQ));
    drop(f);
    assert!(!r.linked() && !r.holds_keys());
}

#[test]
fn an_answer_the_chip_did_not_send_ends_the_join_before_any_key() {
    let (mut r, fw) = radio();
    lab(&mut r, &fw);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0))]);
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
    let mut ap = Authenticator::new(PMK, AP, OWN, &own_rsne(), [0x33; 32]).unwrap();
    let mut m = [0u8; FRAME_MAX];
    let n = ap.message_1(&mut m).unwrap();
    fw.borrow_mut().queue(vec![eapol_to_station(&m[..n])]);
    assert!(until(&mut r, |_| fw.borrow().data.len() == 1));
    let m2 = sent(&fw.borrow().data[0]).1.to_vec();
    ap.message_2(&m2).unwrap();
    let n = ap.message_3(&GTK, [0; 8], &mut m).unwrap();
    {
        let mut f = fw.borrow_mut();
        f.tx_status = 0;
        f.queue(vec![eapol_to_station(&m[..n])]);
    }
    assert!(until(&mut r, |r| r.waiting().0 > 0));
    assert_eq!(r.event().map(|h| h.cause), Ok(Cause::Handshake));
    assert!(!ids(&fw.borrow()).contains(&msg::MM_KEY_ADD_REQ), "no key after an answer not sent");
    assert!(!r.holds_keys());
}

#[test]
fn a_join_not_answered_is_asked_for_once_more_and_goes_up() {
    let (mut r, fw) = radio();
    lab(&mut r, &fw);
    let unanswered = || vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(NOT_ANSWERED, [0; 6]))];
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, unanswered());
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
    let asked = |fw: &Rc<RefCell<Fw>>| fw.borrow().requests.iter().filter(|q| q.0 == msg::SM_CONNECT_REQ).cloned().collect::<Vec<_>>();
    assert!(until(&mut r, |_| asked(&fw).len() == 2));
    let both = asked(&fw);
    assert_eq!(both[0], both[1], "the same request");
    // No event yet: the station waits as for one join; the access point then answers, and the handshake of the join goes on.
    assert_eq!(events(&mut r), []);
    let mut ap = Authenticator::new(PMK, AP, OWN, &own_rsne(), [0x33; 32]).unwrap();
    let mut m = [0u8; FRAME_MAX];
    let n = ap.message_1(&mut m).unwrap();
    fw.borrow_mut().queue(vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0)), eapol_to_station(&m[..n])]);
    assert!(until(&mut r, |_| fw.borrow().data.len() == 1));
    let m2 = sent(&fw.borrow().data[0]).1.to_vec();
    ap.message_2(&m2).unwrap();
    let n = ap.message_3(&GTK, [9, 0, 0, 0, 0, 0, 0, 0], &mut m).unwrap();
    {
        let mut f = fw.borrow_mut();
        f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![0, 4], vec![0, 5]]));
        f.queue(vec![eapol_to_station(&m[..n])]);
    }
    assert!(until(&mut r, |r| r.linked()));
    assert_eq!(events(&mut r), [(Happened::LinkUp, Cause::None)]);
}

#[test]
fn a_join_is_repeated_once_and_only_where_no_access_point_spoke() {
    let asked = |fw: &Rc<RefCell<Fw>>| ids(&fw.borrow()).iter().filter(|&&id| id == msg::SM_CONNECT_REQ).count();
    // Not answered twice: refused with the firmware's status, after two requests; the next join has its own repeat.
    let (mut r, fw) = radio();
    lab(&mut r, &fw);
    for join in 1..=2 {
        fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(NOT_ANSWERED, [0; 6]))]);
        r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
        assert!(until(&mut r, |_| asked(&fw) == 2 * join));
        assert!(r.waiting().0 == 0);
        fw.borrow_mut().queue(vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(NOT_ANSWERED, [0; 6]))]);
        assert!(until(&mut r, |r| r.waiting().0 > 0));
        assert_eq!(r.event().map(|h| (h.cause, h.reason)), Ok((Cause::Refused, NOT_ANSWERED)));
        assert!(!r.holds_keys());
        for _ in 0..50 { r.pump().unwrap(); }
        assert_eq!(asked(&fw), 2 * join);
    }
    // An access point named, or another status: its own refusal, taken at once.
    for (status, bssid) in [(NOT_ANSWERED, AP), (17, [0; 6]), (17, AP)] {
        let (mut r, fw) = radio();
        lab(&mut r, &fw);
        fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(status, bssid))]);
        r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
        assert!(until(&mut r, |r| r.waiting().0 > 0));
        assert_eq!((r.event().map(|h| (h.cause, h.reason)), asked(&fw)), (Ok((Cause::Refused, status)), 1));
    }
    // Left while the repeat is under way, and one never answered: the join's own deadline, counted from its first request.
    for left in [true, false] {
        let (mut r, fw) = radio();
        lab(&mut r, &fw);
        fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(NOT_ANSWERED, [0; 6]))]);
        r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
        r.ctl.sdio.now += JOIN_NS - 1_000_000_000;
        assert!(until(&mut r, |_| asked(&fw) == 2));
        assert_eq!(events(&mut r), []);
        if left { r.leave().unwrap(); } else { r.ctl.sdio.now += 1_000_000_000; r.pump().unwrap(); }
        assert_eq!(events(&mut r), [(Happened::LinkDown, if left { Cause::Left } else { Cause::Timeout })]);
        assert!(!r.holds_keys());
    }
}

#[test]
fn a_refusal_a_timeout_and_a_deauthentication_each_end_with_their_cause() {
    // Refused by the access point: its status, and no disassociation to send.
    let (mut r, fw) = radio();
    lab(&mut r, &fw);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(17))]);
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
    assert!(until(&mut r, |r| r.waiting().0 > 0));
    assert_eq!(r.event().map(|h| (h.cause, h.reason)), Ok((Cause::Refused, 17)));
    assert!(!ids(&fw.borrow()).contains(&msg::SM_DISCONNECT_REQ));
    assert!(!r.holds_keys());
    // Associated, but no exchange in ten seconds.
    let (mut r, fw) = radio();
    lab(&mut r, &fw);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0))]);
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
    r.pump().unwrap();
    r.ctl.sdio.now += JOIN_NS;
    r.pump().unwrap();
    assert_eq!(r.event().map(|h| h.cause), Ok(Cause::Timeout));
    assert!(ids(&fw.borrow()).contains(&msg::SM_DISCONNECT_REQ));
    // Up, then deauthenticated by the access point: its reason, the keys out.
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    let _ = r.event();
    let from = fw.borrow().requests.len();
    fw.borrow_mut().queue(vec![e2a(msg::SM_DISCONNECT_IND, &[7, 0, 0, 0])]);
    assert!(until(&mut r, |r| r.waiting().0 > 0));
    assert_eq!(r.event().map(|h| (h.happened, h.cause, h.reason)), Ok((Happened::LinkDown, Cause::Deauthenticated, 7)));
    assert_eq!(ids(&fw.borrow())[from..], [msg::MM_KEY_DEL_REQ, msg::MM_KEY_DEL_REQ]);
    assert!(!r.linked() && !r.holds_keys());
}

#[test]
fn eapol_from_another_sender_never_reaches_the_supplicant() {
    let (mut r, fw) = radio();
    lab(&mut r, &fw);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0))]);
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
    let mut ap = Authenticator::new(PMK, AP, OWN, &own_rsne(), [0x33; 32]).unwrap();
    let mut m = [0u8; FRAME_MAX];
    let n = ap.message_1(&mut m).unwrap();
    fw.borrow_mut().queue(vec![
        rx(OWN, OTHER, AP, [0x88, 0x8E], &m[..n], false),
        rx(OWN, AP, OTHER, [0x88, 0x8E], &m[..n], false),
        rx(OTHER, AP, AP, [0x88, 0x8E], &m[..n], false),
    ]);
    for _ in 0..50 { r.pump().unwrap(); }
    assert!(fw.borrow().data.is_empty(), "no answer to another sender or another station's frame");
}

#[test]
fn joins_the_radio_does_not_make_are_refused_before_any_request() {
    let (mut r, fw) = radio();
    let tkip = [0x30, 20, 1, 0, 0x00, 0x0F, 0xAC, 2, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 2, 0, 0];
    scanned(&mut r, &fw, &[result(AP, b"lab", CH, -50, true, &own_rsne()), result(OTHER, b"mixed", 1, -50, true, &tkip)]);
    let before = fw.borrow().requests.len();
    assert_eq!(r.join(b"lab", AP, CH, Security::Wpa2PskTkipGroup, &PMK), Err(Refusal::Unsupported));
    assert_eq!(r.join(b"lab", AP, CH, Security::Wpa2Psk, &[0; 32]), Err(Refusal::Invalid), "a zero PMK");
    assert_eq!(r.join(b"lab", OTHER, CH, Security::Wpa2Psk, &PMK), Err(Refusal::Invalid), "a BSS the scan did not hear");
    assert_eq!(r.join(b"lab", AP, 1, Security::Wpa2Psk, &PMK), Err(Refusal::Invalid), "another channel");
    assert_eq!(r.join(b"mixed", OTHER, 1, Security::Wpa2Psk, &PMK), Err(Refusal::Unsupported), "a TKIP group");
    assert_eq!(r.join(b"lab", AP, CH, Security::Open, &[0; 32]), Err(Refusal::Unsupported), "open to a private network");
    assert_eq!(fw.borrow().requests.len(), before);
    r.join(b"lab", [0; 6], 0, Security::Wpa2Psk, &PMK).unwrap();
    assert_eq!(r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK), Err(Refusal::Busy));
    assert_eq!(r.scan(&[]), Err(Refusal::Busy));
}

#[test]
fn a_group_rekey_while_up_installs_the_new_key_and_keeps_the_link() {
    let (mut r, fw) = radio();
    let mut ap = up(&mut r, &fw);
    let _ = r.event();
    let mut m = [0u8; FRAME_MAX];
    let next = Gtk { id: 2, key: [0x78; 16] };
    let n = ap.group(&next, [1, 0, 0, 0, 0, 0, 0, 0], &mut m).unwrap();
    let before = fw.borrow().data.len();
    {
        let mut f = fw.borrow_mut();
        f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![0, 6]]));
        f.queue(vec![rx(OWN, AP, AP, [0x88, 0x8E], &m[..n], true)]);
    }
    assert!(until(&mut r, |_| fw.borrow().requests.last().is_some_and(|q| q.0 == msg::MM_KEY_ADD_REQ)));
    let f = fw.borrow();
    assert_eq!(f.data.len(), before + 1, "the group answer");
    let k = &f.requests.last().unwrap().1;
    assert_eq!((k[0], k[1], &k[8..24]), (2, 0xFF, &next.key[..]));
    drop(f);
    assert!(r.linked());
    assert_eq!(r.event(), Err(Refusal::Empty), "no second link-up");
}

#[test]
fn a_cleanup_the_firmware_does_not_confirm_leaves_the_radio_refusing_joins() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    fw.borrow_mut().silent.insert(msg::SM_DISCONNECT_REQ);
    assert_eq!(r.leave(), Err(Refusal::Failed));
    assert!(!r.holds_keys());
    assert_eq!(r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK), Err(Refusal::Failed));
}

#[test]
fn an_open_network_goes_up_on_association() {
    let (mut r, fw) = radio();
    scanned(&mut r, &fw, &[result(AP, b"cafe", CH, -50, false, &[])]);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0))]);
    r.join(b"cafe", AP, CH, Security::Open, &[0; 32]).unwrap();
    assert!(until(&mut r, |r| r.linked()));
    let c = &fw.borrow().requests.iter().find(|q| q.0 == msg::SM_CONNECT_REQ).unwrap().1.clone();
    assert_eq!((msg::u32_at(c, 48), msg::u16_at(c, 54)), (0, 0), "no control port, no elements");
    assert!(!ids(&fw.borrow()).contains(&msg::MM_KEY_ADD_REQ));
}

#[test]
fn after_a_country_the_channels_it_may_send_on_are_probed_with_the_wildcard_ssid() {
    // 205-DRV-0141's board runs: a passive scan missed networks a join then could not find. Channels the country lets
    // the station send on are scanned actively, the others stay listen-only; before any country, all are passive.
    let (mut r, fw) = radio();
    let limits: Vec<(u8, u8, bool)> = CHANNELS.iter().map(|&c| (c, 20, c > 11)).collect();
    r.set_country(&limits).unwrap();
    lab(&mut r, &fw);
    let p = fw.borrow().requests.iter().rev().find(|q| q.0 == msg::SCANU_START_REQ).unwrap().1.clone();
    for (k, &c) in CHANNELS.iter().enumerate() {
        let ch = msg::Channel::get(&p[6 * k..]);
        if c > 11 { assert_eq!(ch.flags, msg::CHAN_NO_IR, "channel {c} listen-only"); } else { assert_eq!((ch.flags, ch.tx_power), (0, 20), "channel {c} probed"); }
    }
    assert_eq!((p[368], p[252]), (1, 0), "one SSID, the wildcard");
    // No channel the country allows sending on: passive, no SSID.
    let only_listen: Vec<(u8, u8, bool)> = CHANNELS.iter().map(|&c| (c, 20, true)).collect();
    r.set_country(&only_listen).unwrap();
    lab(&mut r, &fw);
    let p = fw.borrow().requests.iter().rev().find(|q| q.0 == msg::SCANU_START_REQ).unwrap().1.clone();
    assert!((0..CHANNELS.len()).all(|k| msg::Channel::get(&p[6 * k..]).flags == msg::CHAN_NO_IR));
    assert_eq!(p[368], 0);
}

#[test]
fn limits_that_come_while_joined_end_the_link_and_are_applied() {
    // 205-DRV-0200: a station started anew sets its limits first and does not know of the link its predecessor made.
    let (mut r, fw) = radio();
    let limits: Vec<(u8, u8, bool)> = CHANNELS.iter().map(|&c| (c, 20, c > 11)).collect();
    let _ = up(&mut r, &fw);
    assert_eq!(events(&mut r), vec![(Happened::LinkUp, Cause::None)]);
    let from = fw.borrow().requests.len();
    assert!(r.set_country(&limits).is_ok());
    assert_eq!(ids(&fw.borrow())[from..], [msg::MM_KEY_DEL_REQ, msg::MM_KEY_DEL_REQ, msg::SM_DISCONNECT_REQ, msg::ME_CHAN_CONFIG_REQ], "the link ends before the limits");
    assert_eq!(events(&mut r), vec![(Happened::LinkDown, Cause::Left)]);
    assert!(!r.holds_keys() && !r.linked());
    // The new station's own join goes up.
    let _ = up(&mut r, &fw);
    assert!(r.linked());
    // A join over a link that stands ends that one first; a refused one leaves it.
    let _ = events(&mut r);
    assert_eq!(r.join(b"another", [0; 6], 0, Security::Wpa2Psk, &[7; 32]), Err(Refusal::Invalid));
    assert!(r.linked());
    let from = fw.borrow().requests.len();
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &[7; 32]).unwrap();
    assert_eq!(ids(&fw.borrow())[from..], [msg::MM_KEY_DEL_REQ, msg::MM_KEY_DEL_REQ, msg::SM_DISCONNECT_REQ, msg::SM_CONNECT_REQ]);
    assert_eq!(events(&mut r), vec![(Happened::LinkDown, Cause::Left)]);
    // The predecessor stopped in the middle of its join: that one ends too.
    r.leave().unwrap();
    let _ = events(&mut r);
    lab(&mut r, &fw);
    let _ = events(&mut r);
    r.join(b"lab", AP, CH, Security::Wpa2Psk, &[7; 32]).unwrap();
    assert!(r.set_country(&limits).is_ok());
    assert_eq!(events(&mut r), vec![(Happened::LinkDown, Cause::Left)]);
    let _ = up(&mut r, &fw);
    assert!(r.linked());
    // A scan under way keeps its channels: busy, as the interface has it.
    r.leave().unwrap();
    let _ = events(&mut r);
    r.scan(&[]).unwrap();
    assert_eq!(r.set_country(&limits).err(), Some(Refusal::Busy));
}

#[test]
fn a_step_lost_in_the_exchange_ends_the_join_once_with_nothing_kept() {
    // NET's review of wlanfm 1.1, section 4: each step lost in turn ends in one link-down, no link-up before it, the keys
    // out of the firmware and the PMK wiped.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Lost { Message1, Confirm2, Message3, Confirm4, Pairwise, Group, Port }
    for lost in [Lost::Message1, Lost::Confirm2, Lost::Message3, Lost::Confirm4, Lost::Pairwise, Lost::Group, Lost::Port] {
        let (mut r, fw) = radio();
        lab(&mut r, &fw);
        {
            let mut f = fw.borrow_mut();
            f.after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0))]);
            f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![0, 4], vec![0, 5]]));
            match lost {
                Lost::Confirm2 => f.tx_confirms_left = 0,
                Lost::Confirm4 => f.tx_confirms_left = 1,
                Lost::Pairwise => { f.answers_left.insert(msg::MM_KEY_ADD_REQ, 0); }
                Lost::Group => { f.answers_left.insert(msg::MM_KEY_ADD_REQ, 1); }
                Lost::Port => { f.silent.insert(msg::ME_SET_CONTROL_PORT_REQ); }
                Lost::Message1 | Lost::Message3 => {}
            }
        }
        r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK).unwrap();
        let mut ap = Authenticator::new(PMK, AP, OWN, &own_rsne(), [0x33; 32]).unwrap();
        let mut m = [0u8; FRAME_MAX];
        if lost != Lost::Message1 {
            let n = ap.message_1(&mut m).unwrap();
            fw.borrow_mut().queue(vec![eapol_to_station(&m[..n])]);
            assert!(until(&mut r, |_| fw.borrow().data.len() == 1), "{lost:?}: message 2 sent");
            if !matches!(lost, Lost::Message3 | Lost::Confirm2) {
                let m2 = sent(&fw.borrow().data[0]).1.to_vec();
                ap.message_2(&m2).unwrap();
                let n = ap.message_3(&GTK, [0; 8], &mut m).unwrap();
                fw.borrow_mut().queue(vec![eapol_to_station(&m[..n])]);
            }
        }
        for _ in 0..50 { r.pump().unwrap(); }
        if matches!(lost, Lost::Message1 | Lost::Message3) {
            assert!(!r.linked() && r.waiting().0 == 0, "{lost:?}: still joining");
            r.ctl.sdio.now += JOIN_NS;
        }
        for _ in 0..50 { r.pump().unwrap(); }
        let cause = if matches!(lost, Lost::Message1 | Lost::Message3) { Cause::Timeout } else { Cause::Handshake };
        assert_eq!(events(&mut r), [(Happened::LinkDown, cause)], "{lost:?}: one link-down, no link-up");
        assert!(!r.linked() && !r.holds_keys(), "{lost:?}");
        assert_eq!(r.send(&[0; 60]), Err(Refusal::Invalid), "{lost:?}");
        // The firmware disassociated and holds no key whose index it gave; one whose confirm was lost bars the next join.
        let f = fw.borrow();
        assert_eq!(ids(&f).iter().filter(|&&i| i == msg::SM_DISCONNECT_REQ).count(), 1, "{lost:?}");
        let gone: Vec<u8> = f.requests.iter().filter(|q| q.0 == msg::MM_KEY_DEL_REQ).map(|q| q.1[0]).collect();
        assert_eq!(gone, match lost { Lost::Group => vec![4], Lost::Port => vec![4, 5], _ => vec![] }, "{lost:?}");
        drop(f);
        let again = r.join(b"lab", AP, CH, Security::Wpa2Psk, &PMK);
        assert_eq!(again, if matches!(lost, Lost::Pairwise | Lost::Group) { Err(Refusal::Failed) } else { Ok(()) }, "{lost:?}");
    }
}

#[test]
fn an_association_with_another_bss_while_up_is_always_logged_and_ends_the_link_as_lost() {
    // NET's review of wlanfm 1.1, point 6: the keys belong to the old association.
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    assert_eq!(events(&mut r), [(Happened::LinkUp, Cause::None)]);
    r.st.traced = TRACE_MAX;
    let from = fw.borrow().requests.len();
    fw.borrow_mut().queue(vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(0, OTHER))]);
    assert!(until(&mut r, |r| r.waiting().0 > 0));
    assert_eq!(r.event(), Ok(Happening { happened: Happened::LinkDown, bssid: AP, channel: CH, cause: Cause::Lost, reason: 0 }));
    assert_eq!(fw.borrow().requests[from..], [(msg::MM_KEY_DEL_REQ, vec![4]), (msg::MM_KEY_DEL_REQ, vec![5]), (msg::SM_DISCONNECT_REQ, vec![3, 0, 0, 0])]);
    assert!(!r.linked() && !r.holds_keys());
    assert_eq!(logged("ANOTHER BSS, SO THE LINK ENDS"), 1, "past the trace's limit too");
    // Once, and a fresh join goes up again.
    for _ in 0..50 { r.pump().unwrap(); }
    assert_eq!(events(&mut r), []);
    let _ = up_at(&mut r, &fw, OTHER);
    assert_eq!(events(&mut r), [(Happened::LinkUp, Cause::None)]);
}

#[test]
fn an_association_with_the_same_bss_while_up_is_logged_and_the_link_kept() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    let _ = events(&mut r);
    r.st.traced = TRACE_MAX;
    let from = fw.borrow().requests.len();
    for (status, bssid) in [(0, AP), (0, [0; 6]), (1, AP)] {
        fw.borrow_mut().queue(vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(status, bssid))]);
        for _ in 0..20 { r.pump().unwrap(); }
    }
    assert_eq!(logged("THE SAME BSS, THE LINK KEPT"), 3);
    assert!(r.linked() && r.holds_keys());
    assert_eq!((events(&mut r), fw.borrow().requests.len()), (vec![], from));
    // One it cannot read, and one with no join under way: logged, and nothing changes.
    fw.borrow_mut().queue(vec![e2a(msg::SM_CONNECT_IND, &[0; 8])]);
    for _ in 0..20 { r.pump().unwrap(); }
    r.leave().unwrap();
    let _ = events(&mut r);
    fw.borrow_mut().queue(vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(0, OTHER))]);
    for _ in 0..20 { r.pump().unwrap(); }
    assert_eq!((logged("SM_CONNECT_IND NOT READ"), logged("SM_CONNECT_IND WITH NO JOIN")), (1, 1));
    assert_eq!(events(&mut r), []);
    assert!(!r.linked() && !r.holds_keys());
}

#[test]
fn a_move_to_another_bss_during_the_exchange_ends_the_join_with_no_link_up() {
    // Between messages 1 and 3.
    let (mut r, fw) = radio();
    let _ = answered(&mut r, &fw, AP);
    fw.borrow_mut().queue(vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(0, OTHER))]);
    assert!(until(&mut r, |r| r.waiting().0 > 0));
    assert_eq!(events(&mut r), [(Happened::LinkDown, Cause::Lost)]);
    assert!(!r.holds_keys());
    // While a key's confirm, then the port's, is awaited: the keys go out again, and no link comes up.
    for id in [msg::MM_KEY_ADD_REQ, msg::ME_SET_CONTROL_PORT_REQ] {
        let (mut r, fw) = radio();
        let (mut ap, before) = answered(&mut r, &fw, AP);
        let m2 = sent(&fw.borrow().data[before]).1.to_vec();
        ap.message_2(&m2).unwrap();
        let mut m = [0u8; FRAME_MAX];
        let n = ap.message_3(&GTK, [0; 8], &mut m).unwrap();
        {
            let mut f = fw.borrow_mut();
            f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![0, 4], vec![0, 5]]));
            f.before.insert(id, vec![e2a(msg::SM_CONNECT_IND, &connect_ind_of(0, OTHER))]);
            f.queue(vec![eapol_to_station(&m[..n])]);
        }
        assert!(until(&mut r, |r| r.waiting().0 > 0));
        for _ in 0..50 { r.pump().unwrap(); }
        assert_eq!(events(&mut r), [(Happened::LinkDown, Cause::Lost)]);
        assert_eq!(held(&fw.borrow(), &[4, 5]), []);
        assert!(!r.linked() && !r.holds_keys());
    }
}

#[test]
fn repeated_group_rekeys_leave_only_the_last_keys_and_one_that_fails_ends_the_link() {
    let (mut r, fw) = radio();
    let mut ap = up(&mut r, &fw);
    let _ = events(&mut r);
    let mut m = [0u8; FRAME_MAX];
    // The firmware puts each new key at an index of its own, the worst case: 4 pairwise, 5 the first group key.
    let mut given = vec![4, 5];
    for k in 0..8u8 {
        let n = ap.group(&Gtk { id: 1 + (k + 1) % 2, key: [0x80 + k; 16] }, [1, 0, 0, 0, 0, 0, 0, 0], &mut m).unwrap();
        let sent_before = fw.borrow().data.len();
        given.push(10 + k);
        {
            let mut f = fw.borrow_mut();
            f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![0, 10 + k]]));
            f.queue(vec![rx(OWN, AP, AP, [0x88, 0x8E], &m[..n], true)]);
        }
        for _ in 0..50 { r.pump().unwrap(); }
        assert_eq!(fw.borrow().data.len(), sent_before + 1, "rekey {k} answered");
        let answer = sent(fw.borrow().data.last().unwrap()).1.to_vec();
        ap.confirmation(&answer).unwrap();
        assert!(r.linked(), "rekey {k}");
        let held = held(&fw.borrow(), &given);
        assert!(held.contains(&4) && held.contains(&(10 + k)) && held.len() <= 3, "rekey {k}: {held:?}");
    }
    assert_eq!(events(&mut r), []);
    // One the firmware refuses: the link ends once, and nothing of the association stays.
    let n = ap.group(&Gtk { id: 2, key: [0x99; 16] }, [1, 0, 0, 0, 0, 0, 0, 0], &mut m).unwrap();
    {
        let mut f = fw.borrow_mut();
        f.queued.insert(msg::MM_KEY_ADD_REQ, VecDeque::from(vec![vec![1, 0]]));
        f.queue(vec![rx(OWN, AP, AP, [0x88, 0x8E], &m[..n], true)]);
    }
    assert!(until(&mut r, |r| r.waiting().0 > 0));
    assert_eq!(events(&mut r), [(Happened::LinkDown, Cause::Handshake)]);
    assert!(!r.linked() && !r.holds_keys());
    // The refused key was never put in: its slot in the record is an index the firmware holds nowhere.
    given.push(0xFF);
    let left: Vec<u8> = held(&fw.borrow(), &given).into_iter().filter(|&k| k != 0xFF).collect();
    assert_eq!(left, []);
}

#[test]
fn after_a_leave_the_old_keys_are_out_before_a_join_to_the_same_or_another_bss() {
    for next in [AP, OTHER] {
        let (mut r, fw) = radio();
        let _ = up(&mut r, &fw);
        r.leave().unwrap();
        assert_eq!(events(&mut r), [(Happened::LinkUp, Cause::None), (Happened::LinkDown, Cause::Left)]);
        assert!(!r.holds_keys(), "the PMK, the handshake and the keys");
        assert_eq!(held(&fw.borrow(), &[4, 5]), []);
        let joins = |f: &Fw| f.requests.iter().filter(|q| q.0 == msg::SM_CONNECT_REQ).count();
        assert_eq!(joins(&fw.borrow()), 1, "no join before they were");
        let _ = up_at(&mut r, &fw, next);
        assert_eq!((joins(&fw.borrow()), held(&fw.borrow(), &[4, 5, 4, 5])), (2, vec![4, 5]));
        assert_eq!(events(&mut r), [(Happened::LinkUp, Cause::None)]);
    }
}

#[test]
fn a_chip_with_no_buffers_is_said_to_be_busy_at_once_and_read_meanwhile() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    let _ = events(&mut r);
    let mut frame = vec![0u8; 100];
    frame[..6].copy_from_slice(&AP);
    frame[6..12].copy_from_slice(&OWN);
    frame[12] = 8;
    let sent_before = fw.borrow().data.len();
    fw.borrow_mut().credit = bus::DATA_CREDITS_KEPT;
    let start = r.ctl.sdio.now;
    assert_eq!(r.send(&frame), Err(Refusal::Busy));
    assert!(r.ctl.sdio.now - start < 2 * bus::FRAME_CREDIT_NS, "{} ns", r.ctl.sdio.now - start);
    // What the chip received in the meantime is taken, and the link stays.
    fw.borrow_mut().queue(vec![rx(OWN, AP, AP, [8, 0], &[7; 60], true)]);
    assert!(until(&mut r, |r| r.waiting().1 == 1));
    assert!(r.linked());
    // Offered again once buffers are free: it goes out, once.
    fw.borrow_mut().credit = bus::DATA_CREDITS_KEPT + 1;
    assert_eq!(r.send(&frame), Ok(()));
    assert_eq!(fw.borrow().data.len(), sent_before + 1);
}

// An MSDU as an A-MSDU's subframe: destination, source, length, LLC/SNAP with its type, body; padded to four bytes.
fn subframe(dst: [u8; 6], src: [u8; 6], ethertype: [u8; 2], body: &[u8]) -> Vec<u8> {
    let mut s = [dst, src].concat();
    s.extend_from_slice(&(8 + body.len() as u16).to_be_bytes());
    s.extend_from_slice(&[0xAA, 0xAA, 0x03, 0, 0, 0]);
    s.extend_from_slice(&ethertype);
    s.extend_from_slice(body);
    while s.len() % 4 != 0 { s.push(0); }
    s
}

// A data record whose QoS control says A-MSDU, with `content` after the security header.
fn aggregate(transmitter: [u8; 6], content: &[u8]) -> Vec<u8> {
    let mut mpdu = vec![0x88, 0x42, 0, 0];
    for a in [OWN, transmitter, transmitter] { mpdu.extend_from_slice(&a); }
    mpdu.extend_from_slice(&[0x10, 0, 0x80, 0]);
    mpdu.extend_from_slice(&[1, 0, 0, 0x20, 0, 0, 0, 0]);
    mpdu.extend_from_slice(content);
    let mut record = vec![0u8; bus::RX_HW_HEADER];
    record[0..2].copy_from_slice(&(mpdu.len() as u16).to_le_bytes());
    record[data::RX_STATUS_AT..data::RX_STATUS_AT + 4].copy_from_slice(&(data::DECR_CCMP128 << 2).to_le_bytes());
    record[data::RX_FLAGS_AT..data::RX_FLAGS_AT + 4].copy_from_slice(&(data::RX_FLAG_UPLOAD | (STA as u32) << 16).to_le_bytes());
    record.extend_from_slice(&mpdu);
    while record.len() % 4 != 0 { record.push(0); }
    record
}

fn received(r: &mut Radio<Direct>) -> Vec<Vec<u8>> {
    let mut out = [0u8; data::FRAME_MAX];
    std::iter::from_fn(|| r.receive(&mut out).ok().map(|n| out[..n].to_vec())).collect()
}

#[test]
fn an_aggregate_is_taken_apart_and_each_of_its_frames_judged_by_itself() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    let m4 = fw.borrow().data.len();
    let bodies: Vec<Vec<u8>> = [1usize, 46, 1500, 3].iter().map(|&n| vec![n as u8; n]).collect();
    let mut content = subframe(OWN, OTHER, [8, 0], &bodies[0]);
    content.extend(subframe([0xFF; 6], OTHER, [8, 6], &bodies[1]));
    content.extend(subframe(OTHER, AP, [8, 0], &[9; 40]));
    content.extend(subframe(OWN, AP, [0x88, 0x8E], &[1, 3, 0, 95]));
    content.extend(subframe(OWN, AP, [0x86, 0xDD], &bodies[2]));
    let mut last = subframe(OWN, AP, [8, 0], &bodies[3]);
    last.truncate(14 + 8 + 3);
    content.extend(last);
    fw.borrow_mut().queue(vec![aggregate(AP, &content), rx(OWN, AP, AP, [8, 0], &[5; 50], true)]);
    while r.pump().unwrap() {}
    let got = received(&mut r);
    // Another station's frame and the EAPOL one inside an aggregate are left out, the others keep their order.
    assert_eq!(got.iter().map(|f| (f[..6].to_vec(), f[12..14].to_vec(), f.len() - 14)).collect::<Vec<_>>(),
        [(OWN.to_vec(), vec![8, 0], 1), (vec![0xFF; 6], vec![8, 6], 46), (OWN.to_vec(), vec![0x86, 0xDD], 1500), (OWN.to_vec(), vec![8, 0], 3), (OWN.to_vec(), vec![8, 0], 50)]);
    assert!(got[..4].iter().zip(&bodies).all(|(f, b)| f[14..] == b[..]) && got[0][6..12] == OTHER);
    assert_eq!((r.received().3, fw.borrow().data.len()), (1, m4));
}

#[test]
fn an_aggregate_that_is_none_or_is_cut_gives_nothing_past_the_fault() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    // An ordinary frame with the A-MSDU bit set on the way: its LLC/SNAP header stands where a destination would.
    let mut plain = vec![0xAA, 0xAA, 0x03, 0, 0, 0, 8, 0];
    plain.extend(subframe(OWN, AP, [8, 0], &[6; 60]));
    fw.borrow_mut().queue(vec![aggregate(AP, &plain)]);
    // A length past the record's end, one of nothing, and an aggregate from another transmitter.
    let mut cut = subframe(OWN, AP, [8, 0], &[1; 20]);
    let good = cut.len();
    cut.extend(subframe(OWN, AP, [8, 0], &[2; 20]));
    cut.truncate(good + 30);
    fw.borrow_mut().queue(vec![aggregate(AP, &cut)]);
    let mut empty = [OWN, AP].concat();
    empty.extend_from_slice(&[0, 0]);
    empty.extend(subframe(OWN, AP, [8, 0], &[3; 20]));
    fw.borrow_mut().queue(vec![aggregate(AP, &empty), aggregate(OTHER, &subframe(OWN, OTHER, [8, 0], &[4; 20]))]);
    while r.pump().unwrap() {}
    assert_eq!(received(&mut r).iter().map(|f| f[14]).collect::<Vec<_>>(), [1]);
    assert!(r.linked());
}

#[test]
fn a_frame_no_key_protected_is_not_taken_over_wpa2_and_is_over_an_open_network() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    fw.borrow_mut().queue(vec![rx(OWN, AP, AP, [8, 0], &[1; 60], false), rx([0xFF; 6], AP, AP, [8, 6], &[2; 60], false), rx(OWN, AP, AP, [8, 0], &[3; 60], true)]);
    while r.pump().unwrap() {}
    assert_eq!((received(&mut r).iter().map(|f| f[14]).collect::<Vec<_>>(), r.received().2), (vec![3], 2));
    r.leave().unwrap();
    let _ = events(&mut r);
    scanned(&mut r, &fw, &[result(AP, b"open", CH, -50, false, &[])]);
    fw.borrow_mut().after.insert(msg::SM_CONNECT_REQ, vec![e2a(msg::SM_CONNECT_IND, &connect_ind(0))]);
    r.join(b"open", AP, CH, Security::Open, &PMK).unwrap();
    assert!(until(&mut r, |r| r.linked()));
    fw.borrow_mut().queue(vec![rx(OWN, AP, AP, [8, 0], &[4; 60], false)]);
    assert!(until(&mut r, |r| r.waiting().1 == 1));
}

#[test]
fn frames_past_the_room_stay_in_the_chip_and_none_is_lost() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    // 40 reads of ten long frames: three times what the queue holds.
    for read in 0..40u8 { fw.borrow_mut().queue((0..10u8).map(|k| rx(OWN, AP, AP, [8, 0], &[&[read, k][..], &[0; 1400]].concat(), true)).collect()); }
    let mut got = Vec::new();
    let mut rounds = 0;
    while got.len() < 400 {
        while r.pump().unwrap() {}
        assert!(r.room() || r.waiting().1 > 40, "it stops for want of room alone");
        // The station takes a few at a time, and the chip is asked again.
        let mut out = [0u8; data::FRAME_MAX];
        for _ in 0..7 { if let Ok(n) = r.receive(&mut out) { got.push((out[14], out[15], n)); } }
        rounds += 1;
        assert!(rounds < 1000);
    }
    assert_eq!(got, (0..40).flat_map(|read| (0..10).map(move |k| (read, k, 1416))).collect::<Vec<_>>());
    assert_eq!(r.received().1, 0);
    assert!(r.received().0 > 40);
}

// A QoS data record with a sequence number, `ordered` by the chip's word, of `tid`; its body's first byte is the number's low one.
fn numbered(number: u16, tid: u8, ordered: bool, length: usize) -> Vec<u8> {
    let mut mpdu = vec![0x88, 0x42, 0, 0];
    for a in [OWN, AP, AP] { mpdu.extend_from_slice(&a); }
    mpdu.extend_from_slice(&(number << 4).to_le_bytes());
    mpdu.extend_from_slice(&[tid, 0, 1, 0, 0, 0x20, 0, 0, 0, 0, 0xAA, 0xAA, 0x03, 0, 0, 0, 8, 0]);
    mpdu.resize(mpdu.len() + length, number as u8);
    let mut record = vec![0u8; bus::RX_HW_HEADER];
    record[0..2].copy_from_slice(&(mpdu.len() as u16).to_le_bytes());
    // Received at 80 MHz in VHT, MCS 7.
    (record[12], record[21]) = (0x24, 0x87);
    record[data::RX_STATUS_AT..data::RX_STATUS_AT + 4].copy_from_slice(&(data::DECR_CCMP128 << 2).to_le_bytes());
    let flags = data::RX_FLAG_UPLOAD | (STA as u32) << 16 | if ordered { data::RX_FLAG_ORDER } else { 0 };
    record[data::RX_FLAGS_AT..data::RX_FLAGS_AT + 4].copy_from_slice(&flags.to_le_bytes());
    record.extend_from_slice(&mpdu);
    while record.len() % 4 != 0 { record.push(0); }
    record
}

fn numbers(r: &mut Radio<Direct>) -> Vec<u8> { received(r).iter().map(|f| f[14]).collect() }

#[test]
fn a_frame_sent_again_is_waited_for_and_given_up_in_time() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    fw.borrow_mut().queue([1, 3, 4].iter().map(|&n| numbered(n, 0, true, 60)).collect());
    while r.pump().unwrap() {}
    assert_eq!((numbers(&mut r), r.due_ms()), (vec![1], Some(50)));
    // Another priority and a frame to all are not held up by it.
    fw.borrow_mut().queue(vec![numbered(9, 5, true, 60), rx([0xFF; 6], AP, AP, [8, 6], &[77; 60], true)]);
    while r.pump().unwrap() {}
    assert_eq!(numbers(&mut r), [9, 77]);
    fw.borrow_mut().queue(vec![numbered(2, 0, true, 60)]);
    while r.pump().unwrap() {}
    assert_eq!((numbers(&mut r), r.due_ms()), (vec![2, 3, 4], None));
    // One that never comes: the frames behind it wait 50 ms, with nothing else to read.
    fw.borrow_mut().queue(vec![numbered(6, 0, true, 60)]);
    while r.pump().unwrap() {}
    r.ctl.sdio.now += reorder::GAP_NS / 2;
    assert!(!r.pump().unwrap() && r.waiting().1 == 0 && r.due_ms().unwrap() <= 25);
    r.ctl.sdio.now += reorder::GAP_NS / 2;
    assert!(!r.pump().unwrap());
    assert_eq!((numbers(&mut r), r.order().0.missing), (vec![6], 1));
    // The session is over: what waits goes up before the frame that says so.
    fw.borrow_mut().queue(vec![numbered(8, 0, true, 60), numbered(9, 0, false, 60), numbered(30, 0, true, 60)]);
    while r.pump().unwrap() {}
    assert_eq!(numbers(&mut r), [8, 9, 30]);
    assert_eq!(r.order().1, Some(data::Rate { format: "802.11AC", width: 2, mcs: 7 }));
}

#[test]
fn frames_that_wait_are_dropped_with_their_association() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    fw.borrow_mut().queue(vec![numbered(1, 0, true, 60), numbered(3, 0, true, 60)]);
    while r.pump().unwrap() {}
    r.leave().unwrap();
    let _ = events(&mut r);
    assert_eq!((r.waiting(), r.due_ms()), ((0, 0), None));
    lab(&mut r, &fw);
    let _ = up(&mut r, &fw);
    fw.borrow_mut().queue(vec![numbered(3, 0, true, 60)]);
    while r.pump().unwrap() {}
    assert_eq!(numbers(&mut r), [3], "the new association's window begins with its own first frame");
}

#[test]
fn the_chip_is_not_read_while_what_waits_for_its_turn_would_find_no_room() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    fw.borrow_mut().queue(vec![numbered(0, 0, true, 1400)]);
    // 63 frames wait for number 1; the ring fills with another priority's.
    for n in 2..64 { fw.borrow_mut().queue(vec![numbered(n, 0, true, 1400)]); }
    for n in 0..300 { fw.borrow_mut().queue(vec![numbered(n, 6, true, 1400)]); }
    let mut got = 0;
    for _ in 0..100_000 {
        while r.pump().unwrap() {}
        got += numbers(&mut r).len();
        if got == 1 + 62 + 300 { break; }
        r.ctl.sdio.now += 1_000_000;
    }
    assert_eq!((got, r.received().1), (363, 0));
}

#[test]
fn whatever_the_air_brings_is_read_within_its_record() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    let mut seed = 0x9E37_79B9u32;
    let mut next = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
    let whole = [rx(OWN, AP, AP, [8, 0], &[5; 300], true), aggregate(AP, &[subframe(OWN, OTHER, [8, 0], &[1; 61]), subframe([0xFF; 6], AP, [8, 6], &[2; 28]), subframe(OWN, AP, [8, 0], &[3; 700])].concat())];
    let (mut frames, mut refused) = (0u32, 0u32);
    for n in 0..200_000u32 {
        let mut record = whole[n as usize % 2].clone();
        for _ in 0..next() % 6 {
            // The headers twice as often as the rest.
            let at = if next() % 3 > 0 { next() as usize % 130 } else { next() as usize % record.len() };
            record[at] = if next() % 2 == 0 { next() as u8 } else { record[at] ^ 1 << (next() % 8) };
        }
        if next() % 4 == 0 { record.truncate(next() as usize % (record.len() + 1)); }
        // Half the cut ones name the length they have.
        if next() % 2 == 0 && record.len() > bus::RX_HW_HEADER { let left = (record.len() - bus::RX_HW_HEADER) as u16; record[..2].copy_from_slice(&left.to_le_bytes()); }
        match data::receive(&record) {
            Ok(got) => {
                let (mut bytes, range) = (0, record.as_ptr_range());
                for f in got {
                    assert!(f.payload.is_empty() || range.contains(&f.payload.as_ptr()) && f.payload.as_ptr_range().end <= range.end);
                    bytes += f.payload.len();
                    frames += 1;
                }
                assert!(bytes + bus::RX_HW_HEADER <= record.len(), "no byte is given twice");
            }
            Err(_) => refused += 1,
        }
        r.st.take(Record::Data(&record));
        if n % 16 == 0 { assert!(received(&mut r).iter().all(|f| (data::FRAME_MIN..=data::FRAME_MAX).contains(&f.len()))); }
    }
    assert!(frames > 100_000 && refused > 1_000, "{frames} frames, {refused} refused");
    assert!(r.linked());
}

#[test]
fn a_fragment_is_not_taken_for_a_frame() {
    let (mut r, fw) = radio();
    let _ = up(&mut r, &fw);
    let whole = rx(OWN, AP, AP, [8, 0], &[1; 60], true);
    let (mut first, mut last) = (whole.clone(), whole.clone());
    first[bus::RX_HW_HEADER + 1] |= 4;
    last[bus::RX_HW_HEADER + 22] |= 1;
    fw.borrow_mut().queue(vec![first, last, whole]);
    while r.pump().unwrap() {}
    assert_eq!(received(&mut r).len(), 1);
}
