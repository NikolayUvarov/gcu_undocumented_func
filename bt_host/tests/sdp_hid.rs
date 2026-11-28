//! The SDP server (700-BLT-0007) and the classic HID host (700-BLT-0008) against constructed PDUs: searches answered
//! with the A2DP source's record and continued when the client takes less, a keyboard's and a mouse's channels opened,
//! the boot protocol set, their reports handed up. Evidence for these encodings only (MC-12.1).
mod common;
use bt_host::hci;
use bt_host::l2cap;
use bt_host::sdp::{self, answer, element, uuid32};
use common::*;

fn request(id: u8, tid: u16, params: &[u8]) -> Vec<u8> {
    let mut v = vec![id, (tid >> 8) as u8, tid as u8, (params.len() >> 8) as u8, params.len() as u8];
    v.extend_from_slice(params);
    v
}

#[test]
fn data_elements_are_read() {
    let e = element(&[0x35, 0x03, 0x19, 0x11, 0x0A, 0xFF]).unwrap();
    assert_eq!((e.kind, e.len, e.value), (sdp::SEQUENCE, 5, &[0x19, 0x11, 0x0A][..]));
    let u = element(e.value).unwrap();
    assert_eq!(uuid32(&u), Some(0x110A));
    // A 128-bit UUID on the base UUID, and one that is not.
    let long = [0x1C, 0, 0, 0x11, 0x0A, 0, 0, 0x10, 0, 0x80, 0, 0, 0x80, 0x5F, 0x9B, 0x34, 0xFB];
    assert_eq!(uuid32(&element(&long).unwrap()), Some(0x110A));
    let mut other = long;
    other[16] = 0;
    assert_eq!(uuid32(&element(&other).unwrap()), None);
    // Cut short.
    assert!(element(&[0x35, 0x05, 0x19]).is_none());
    assert!(element(&[0x0A, 1, 2]).is_none());
}

#[test]
fn a_search_for_the_a2dp_source_is_answered() {
    let mut out = [0u8; 512];
    // Service Search Attribute for Audio Source (0x110A), every attribute, up to 0x200 bytes.
    let r = request(sdp::SEARCH_ATTRIBUTE_REQUEST, 7, &[0x35, 0x03, 0x19, 0x11, 0x0A, 0x02, 0x00, 0x35, 0x05, 0x0A, 0x00, 0x00, 0xFF, 0xFF, 0x00]);
    let n = answer(&r, &mut out);
    assert_eq!(&out[..3], &[sdp::SEARCH_ATTRIBUTE_RESPONSE, 0, 7]);
    let count = u16::from_be_bytes([out[5], out[6]]) as usize;
    assert_eq!(n, 7 + count + 1);
    assert_eq!(out[n - 1], 0);
    // A list of one record's list: its handle, class, protocols (L2CAP PSM 0x0019, AVDTP 1.3), group, profile, features.
    let lists = element(&out[7..7 + count]).unwrap();
    let record = element(lists.value).unwrap();
    let mut ids = Vec::new();
    let mut rest = record.value;
    while !rest.is_empty() {
        let id = element(rest).unwrap();
        let value = element(&rest[id.len..]).unwrap();
        ids.push(u16::from_be_bytes([id.value[0], id.value[1]]));
        rest = &rest[id.len + value.len..];
    }
    assert_eq!(ids, vec![0x0000, 0x0001, 0x0004, 0x0005, 0x0009, 0x0311]);
    // A search for something we have not (HID, 0x1124): an empty list.
    let r = request(sdp::SEARCH_ATTRIBUTE_REQUEST, 8, &[0x35, 0x03, 0x19, 0x11, 0x24, 0x02, 0x00, 0x35, 0x05, 0x0A, 0x00, 0x00, 0xFF, 0xFF, 0x00]);
    let n = answer(&r, &mut out);
    assert_eq!(&out[5..n], &[0, 3, 0x36, 0, 0, 0]);
    // Service Search for L2CAP: every record's handle (the A2DP source, AVRCP's controller); for AVRCP's controller
    // class, that record alone; for its target class (0x110C), none.
    let r = request(sdp::SEARCH_REQUEST, 9, &[0x35, 0x03, 0x19, 0x01, 0x00, 0x00, 0x05, 0x00]);
    let n = answer(&r, &mut out);
    assert_eq!(&out[..n], &[sdp::SEARCH_RESPONSE, 0, 9, 0, 13, 0, 2, 0, 2, 0, 1, 0, 1, 0, 1, 0, 2, 0]);
    let r = request(sdp::SEARCH_REQUEST, 11, &[0x35, 0x03, 0x19, 0x11, 0x0C, 0x00, 0x05, 0x00]);
    let n = answer(&r, &mut out);
    assert_eq!(&out[..n], &[sdp::SEARCH_RESPONSE, 0, 11, 0, 5, 0, 0, 0, 0, 0]);
    let r = request(sdp::SEARCH_REQUEST, 10, &[0x35, 0x03, 0x19, 0x11, 0x0F, 0x00, 0x05, 0x00]);
    let n = answer(&r, &mut out);
    assert_eq!(&out[..n], &[sdp::SEARCH_RESPONSE, 0, 10, 0, 9, 0, 1, 0, 1, 0, 1, 0, 2, 0]);
    // Service Attribute for that handle, the protocol list alone.
    let r = request(sdp::ATTRIBUTE_REQUEST, 10, &[0, 1, 0, 1, 0x01, 0x00, 0x35, 0x03, 0x09, 0x00, 0x04, 0x00]);
    let n = answer(&r, &mut out);
    assert_eq!(&out[7..n - 1], &[0x36, 0, 21, 0x09, 0, 4, 0x35, 0x10, 0x35, 0x06, 0x19, 0x01, 0x00, 0x09, 0x00, 0x19, 0x35, 0x06, 0x19, 0x00, 0x19, 0x09, 0x01, 0x03]);
    // An unknown handle; garbage.
    let r = request(sdp::ATTRIBUTE_REQUEST, 11, &[0, 9, 0, 9, 0x01, 0x00, 0x35, 0x03, 0x09, 0x00, 0x04, 0x00]);
    let n = answer(&r, &mut out);
    assert_eq!(&out[..n], &[sdp::ERROR, 0, 11, 0, 2, 0, 2]);
    let n = answer(&request(0x7F, 12, &[]), &mut out);
    assert_eq!(&out[..n], &[sdp::ERROR, 0, 12, 0, 2, 0, 3]);
}

#[test]
fn a_long_answer_is_continued() {
    let mut out = [0u8; 512];
    let mut got = Vec::new();
    let mut cont = vec![0u8];
    // At most 16 bytes an answer.
    for _ in 0..20 {
        let mut p = vec![0x35, 0x03, 0x19, 0x11, 0x0A, 0x00, 0x10, 0x35, 0x05, 0x0A, 0x00, 0x00, 0xFF, 0xFF];
        p.extend_from_slice(&cont);
        let n = answer(&request(sdp::SEARCH_ATTRIBUTE_REQUEST, 1, &p), &mut out);
        let count = u16::from_be_bytes([out[5], out[6]]) as usize;
        assert!(count <= 16);
        got.extend_from_slice(&out[7..7 + count]);
        cont = out[7 + count..n].to_vec();
        if cont == [0] { break; }
    }
    assert_eq!(cont, vec![0]);
    let whole = element(&got).unwrap();
    assert_eq!(whole.len, got.len());
    // A continuation state past the end.
    let n = answer(&request(sdp::SEARCH_ATTRIBUTE_REQUEST, 2, &[0x35, 0x03, 0x19, 0x11, 0x0A, 0x00, 0x10, 0x35, 0x05, 0x0A, 0x00, 0x00, 0xFF, 0xFF, 2, 0x10, 0]), &mut out);
    assert_eq!(&out[..n], &[sdp::ERROR, 0, 2, 0, 2, 0, 5]);
}

/// A keyboard after pairing; the HID control channel we opened, configured.
fn keyboard() -> (Sim, u16) {
    let mut s = Sim::new("11:22:33:44:55:66 hid\n");
    s.tick(10);
    s.connected(0x0B);
    s.pair(0x0B);
    s.encrypted(0x0B);
    let f = s.frames();
    assert_eq!(le16(&f[0].2, 4), l2cap::PSM_HID_CONTROL);
    let (ident, control) = (f[0].2[1], le16(&f[0].2, 6));
    configure(&mut s, ident, control, 0x0070);
    (s, control)
}

fn configure(s: &mut Sim, ident: u8, local: u16, remote: u16) {
    let (l, r) = (local.to_le_bytes(), remote.to_le_bytes());
    s.send(0x0B, l2cap::SIGNALLING, &sig(l2cap::CONNECTION_RESPONSE, ident, &[r[0], r[1], l[0], l[1], 0, 0, 0, 0]), 64);
    let f = s.frames();
    s.send(0x0B, l2cap::SIGNALLING, &[sig(l2cap::CONFIGURATION_RESPONSE, f[0].2[1], &[l[0], l[1], 0, 0, 0, 0]), sig(l2cap::CONFIGURATION_REQUEST, 0x30, &[l[0], l[1], 0, 0])].concat(), 64);
}

#[test]
fn a_keyboard_and_its_reports() {
    let (mut s, control) = keyboard();
    assert_eq!(s.ups(), vec!["keys"]);
    // Control open: Set Protocol (boot), then the interrupt channel asked for.
    let f = s.frames();
    let set = f.iter().find(|f| f.1 == 0x70).unwrap();
    assert_eq!(set.2, vec![0x70]);
    let req = f.iter().find(|f| f.1 == l2cap::SIGNALLING && f.2[0] == l2cap::CONNECTION_REQUEST).unwrap();
    assert_eq!(le16(&req.2, 4), l2cap::PSM_HID_INTERRUPT);
    let interrupt = le16(&req.2, 6);
    s.send(0x0B, control, &[0x00], 64);
    assert!(s.logged("BOOT PROTOCOL SET"));
    configure(&mut s, req.2[1], interrupt, 0x0071);
    s.frames();
    assert!(s.logged("HID 00B: READY"));
    // "a" pressed then released, as boot reports with ID 1.
    s.send(0x0B, interrupt, &[0xA1, 0x01, 0x00, 0x00, 0x04, 0, 0, 0, 0, 0], 64);
    s.send(0x0B, interrupt, &[0xA1, 0x01, 0x00, 0x00, 0x00, 0, 0, 0, 0, 0], 64);
    // A report of another type, and one too short: left out.
    s.send(0x0B, interrupt, &[0xA2, 0x01, 0x00], 64);
    s.send(0x0B, interrupt, &[0xA1, 0x01, 0x00], 64);
    assert_eq!(s.ups(), vec!["keyboard [00, 00, 04, 00, 00, 00, 00, 00]", "keyboard [00, 00, 00, 00, 00, 00, 00, 00]"]);
    // The lights go out on the interrupt channel.
    s.stack.hid.lights(&mut s.stack.ctl, &s.stack.chans, 0x02);
    assert_eq!(s.frames().last().map(|f| (f.1, f.2.clone())), Some((0x71, vec![0xA2, 0x01, 0x02])));
    // The link goes with a key held: released.
    s.send(0x0B, interrupt, &[0xA1, 0x01, 0x02, 0x00, 0x05, 0, 0, 0, 0, 0], 64);
    s.ups();
    s.event(hci::EV_DISCONNECTION_COMPLETE, &[0, 0x0B, 0, 0x08]);
    assert_eq!(s.ups(), vec!["keyboard [00, 00, 00, 00, 00, 00, 00, 00]"]);
}

#[test]
fn a_mouse_that_reconnects_opens_its_own_channels() {
    let mut s = Sim::new("11:22:33:44:55:66 hid\n");
    let mut req = PEER.0.to_vec();
    req.extend_from_slice(&[0x80, 0x25, 0x00, 1]);
    s.event(hci::EV_CONNECTION_REQUEST, &req);
    s.connected(0x0B);
    // It has the key: Link Key Request answered, it authenticates and encrypts, then opens control and interrupt.
    s.stack.devices.get_mut(PEER).unwrap().key = Some(([7; 16], 4));
    assert_eq!(ops(&s.event(hci::EV_LINK_KEY_REQUEST, &PEER.0)), vec![hci::LINK_KEY_REPLY]);
    s.encrypted(0x0B);
    for (ident, psm, cid) in [(1u8, l2cap::PSM_HID_CONTROL, 0x40u16), (2, l2cap::PSM_HID_INTERRUPT, 0x41)] {
        let (p, c) = (psm.to_le_bytes(), cid.to_le_bytes());
        s.send(0x0B, l2cap::SIGNALLING, &sig(l2cap::CONNECTION_REQUEST, ident, &[p[0], p[1], c[0], c[1]]), 64);
        let f = s.frames();
        let local = le16(&f[0].2, 4);
        assert_eq!(&f[0].2[8..12], &[0, 0, 0, 0], "accepted at once: the link is secure");
        let l = local.to_le_bytes();
        s.send(0x0B, l2cap::SIGNALLING, &[sig(l2cap::CONFIGURATION_RESPONSE, f[1].2[1], &[l[0], l[1], 0, 0, 0, 0]), sig(l2cap::CONFIGURATION_REQUEST, 9, &[l[0], l[1], 0, 0])].concat(), 64);
        s.frames();
    }
    let interrupt = s.stack.chans.find(0x0B, l2cap::PSM_HID_INTERRUPT).unwrap().local;
    // A boot mouse report: buttons, X, Y, wheel.
    s.send(0x0B, interrupt, &[0xA1, 0x02, 0x01, 0x05, 0xFB, 0x00], 64);
    assert_eq!(s.ups(), vec!["pointer [01, 05, FB, 00]"]);
}

// 700-BLT-0013: an Apple Magic Trackpad told by its Device ID, put in the report protocol and switched to its touch
// reports as Linux's hid-magicmouse does (v6.12), or put back in the boot protocol when they do not come.

/// A Device ID record's attribute lists (Device ID 1.3): specification 1.3, vendor, product, version, primary, source.
fn device_id_lists(vendor: u16, product: u16, version: u16, source: u16) -> Vec<u8> {
    let u = |a: u16, v: u16| vec![0x09, (a >> 8) as u8, a as u8, 0x09, (v >> 8) as u8, v as u8];
    let record: Vec<u8> = [u(0x0200, 0x0103), u(0x0201, vendor), u(0x0202, product), u(0x0203, version), vec![0x09, 0x02, 0x04, 0x28, 0x01], u(0x0205, source)].concat();
    [vec![0x35, record.len() as u8 + 2, 0x35, record.len() as u8], record].concat()
}

/// A Service Search Attribute response carrying `part`, then continuation state `cont`.
fn response(tid: u16, part: &[u8], cont: &[u8]) -> Vec<u8> {
    let len = 2 + part.len() + cont.len();
    [vec![sdp::SEARCH_ATTRIBUTE_RESPONSE, (tid >> 8) as u8, tid as u8, (len >> 8) as u8, len as u8, (part.len() >> 8) as u8, part.len() as u8], part.to_vec(), cont.to_vec()].concat()
}

#[test]
fn the_device_id_is_asked_and_read() {
    let mut out = [0u8; 32];
    // UUID 0x1200, at most 200 bytes, attributes 0x0200-0x0205, no continuation.
    let n = sdp::device_id_request(7, &[0], &mut out);
    assert_eq!(&out[..n], &[0x06, 0, 7, 0, 15, 0x35, 0x03, 0x19, 0x12, 0x00, 0x00, 0xC8, 0x35, 0x05, 0x0A, 0x02, 0x00, 0x02, 0x05, 0x00]);
    let id = sdp::device_id(&device_id_lists(0x05AC, 0x030E, 0x0160, 2)).unwrap();
    assert_eq!(id, sdp::DeviceId { vendor: 0x05AC, product: 0x030E, version: 0x0160, source: 2 });
    // No record, a record without a product, a list cut short.
    assert_eq!(sdp::device_id(&[0x35, 0x00]), None);
    assert_eq!(sdp::device_id(&[0x35, 0x08, 0x35, 0x06, 0x09, 0x02, 0x01, 0x09, 0x05, 0xAC]), None);
    assert_eq!(sdp::device_id(&device_id_lists(0x05AC, 0x030E, 0x0160, 2)[..20]), None);
    assert_eq!(bt_host::hid::Pad::of(id), Some(bt_host::hid::Pad::Magic));
    assert_eq!(bt_host::hid::Pad::of(sdp::DeviceId { vendor: 0x004C, product: 0x0265, version: 0x0110, source: 1 }), Some(bt_host::hid::Pad::Magic2));
    // The maintainer's Apple keyboard is no trackpad, nor a product 030E of another vendor.
    assert_eq!(bt_host::hid::Pad::of(sdp::DeviceId { vendor: 0x05AC, product: 0x0255, version: 0, source: 2 }), None);
    assert_eq!(bt_host::hid::Pad::of(sdp::DeviceId { vendor: 0x046D, product: 0x030E, version: 0, source: 2 }), None);
}

/// A trackpad that we paged: its control channel open and the boot protocol set, its interrupt channel open, our SDP
/// channel to it open; that channel's local ID and our request on it.
fn trackpad() -> (Sim, u16, u16, u16, Vec<u8>) {
    let (mut s, control) = keyboard();
    let f = s.frames();
    assert!(f.iter().any(|f| f.1 == 0x70 && f.2 == [0x70]), "the boot protocol first, as for every device");
    let conn = |psm: u16| f.iter().find(|x| x.1 == l2cap::SIGNALLING && x.2[0] == l2cap::CONNECTION_REQUEST && le16(&x.2, 4) == psm).expect("a channel asked for").clone();
    let (interrupt, query) = (conn(l2cap::PSM_HID_INTERRUPT), conn(l2cap::PSM_SDP));
    s.send(0x0B, control, &[0x00], 64);
    assert!(s.logged("HID 00B: BOOT PROTOCOL SET"));
    configure(&mut s, interrupt.2[1], le16(&interrupt.2, 6), 0x0071);
    s.frames();
    configure(&mut s, query.2[1], le16(&query.2, 6), 0x0072);
    let asked = s.frames().into_iter().find(|f| f.1 == 0x72).expect("the request on the SDP channel").2;
    assert!(s.logged("HID 00B: READY"));
    assert_eq!(s.ups(), vec!["keys"]);
    (s, control, le16(&interrupt.2, 6), le16(&query.2, 6), asked)
}

/// What the stack sent on the trackpad's control channel (the peer's 0x0070).
fn on_control(s: &mut Sim) -> Vec<Vec<u8>> { s.frames().into_iter().filter(|f| f.1 == 0x70).map(|f| f.2).collect() }

fn touch_report(id: u8) -> Vec<u8> { [vec![0xA1, id, 0x01, 0x12, 0x34], vec![0x0C, 0x40, 0x13, 0x00, 0x30, 0x28, 0x25, 0x80, 0x40]].concat() }

#[test]
fn a_magic_trackpad_is_switched_to_its_touch_reports() {
    let (mut s, control, interrupt, query, asked) = trackpad();
    let tid = u16::from_be_bytes([asked[1], asked[2]]);
    assert_eq!(&asked[5..], &[0x35, 0x03, 0x19, 0x12, 0x00, 0x00, 0xC8, 0x35, 0x05, 0x0A, 0x02, 0x00, 0x02, 0x05, 0x00]);
    s.send(0x0B, query, &response(tid, &device_id_lists(0x05AC, 0x030E, 0x0160, 2), &[0]), 64);
    assert!(s.logged("HID 00B: DEVICE ID 05AC:030E, VERSION 0160 (USB-IF VENDOR ID): A MAGIC TRACKPAD"));
    // Our SDP channel closed; Set Protocol (report), then once answered the feature report D7 01 by SET_REPORT.
    let f = s.frames();
    assert!(f.iter().any(|f| f.1 == l2cap::SIGNALLING && f.2[0] == l2cap::DISCONNECTION_REQUEST && le16(&f.2, 6) == query));
    assert_eq!(f.iter().filter(|f| f.1 == 0x70).map(|f| f.2.clone()).collect::<Vec<_>>(), vec![vec![0x71]]);
    s.send(0x0B, control, &[0x00], 64);
    assert_eq!(on_control(&mut s), vec![vec![0x53, 0xD7, 0x01]]);
    s.send(0x0B, control, &[0x00], 64);
    assert!(s.logged("HID 00B: TOUCH REPORTS ASKED FOR (HANDSHAKE 0)"));
    // Its touch reports go up whole; a pointer report after them is still a pointer's, and the protocol stays.
    s.send(0x0B, interrupt, &touch_report(0x28), 64);
    s.send(0x0B, interrupt, &[0xA1, 0xF7, 4, 0x28, 0, 0, 0, 0x28, 0, 0, 0], 64);
    assert!(s.logged("HID 00B: TOUCH REPORTS ON: [28, 01, 12, 34, 0C, 40, 13, 00, 30, 28, 25, 80, 40]"));
    s.tick(5_000);
    s.send(0x0B, interrupt, &[0xA1, 0x02, 0x00, 0x05, 0x00], 64);
    assert_eq!(s.ups(), vec!["touch [28, 01, 12, 34, 0C, 40, 13, 00, 30, 28, 25, 80, 40]", "touch [F7, 04, 28, 00, 00, 00, 28, 00, 00, 00]", "pointer [00, 05, 00]"]);
    assert!(on_control(&mut s).is_empty() && !s.logged("THE BOOT PROTOCOL AGAIN"));
    // The trackpad gone: its touches forgotten.
    s.event(hci::EV_DISCONNECTION_COMPLETE, &[0, 0x0B, 0, 0x08]);
    assert_eq!(s.ups(), vec!["touch []"]);
}

#[test]
fn a_magic_trackpad_2_answers_in_parts_and_with_an_error() {
    let (mut s, control, interrupt, query, asked) = trackpad();
    let tid = u16::from_be_bytes([asked[1], asked[2]]);
    // The answer in two parts: the second asked for with the continuation state of the first.
    let lists = device_id_lists(0x004C, 0x0265, 0x0110, 1);
    s.send(0x0B, query, &response(tid, &lists[..10], &[2, 0xAB, 0xCD]), 64);
    let again = s.frames().into_iter().find(|f| f.1 == 0x72).expect("asked again").2;
    let tid2 = u16::from_be_bytes([again[1], again[2]]);
    assert!(tid2 != tid && again.ends_with(&[0x02, 0x05, 2, 0xAB, 0xCD]));
    // An answer to another transaction is left out.
    s.send(0x0B, query, &response(tid, &lists[10..], &[0]), 64);
    assert!(!s.logged("DEVICE ID 004C"));
    s.send(0x0B, query, &response(tid2, &lists[10..], &[0]), 64);
    assert!(s.logged("HID 00B: DEVICE ID 004C:0265, VERSION 0110 (BLUETOOTH SIG VENDOR ID): A MAGIC TRACKPAD 2"));
    assert_eq!(on_control(&mut s), vec![vec![0x71]]);
    s.send(0x0B, control, &[0x00], 64);
    assert_eq!(on_control(&mut s), vec![vec![0x53, 0xF1, 0x02, 0x01]]);
    // "Invalid report ID", as some answer and switch all the same: the touch reports awaited.
    s.send(0x0B, control, &[0x02], 64);
    assert!(s.logged("TOUCH REPORTS ASKED FOR (HANDSHAKE 2)"));
    s.send(0x0B, interrupt, &touch_report(0x31), 64);
    assert!(s.logged("HID 00B: TOUCH REPORTS ON: [31,"));
    assert_eq!(s.ups().len(), 1);
}

/// A Magic Trackpad switched, the switch answered.
fn switched() -> (Sim, u16, u16) {
    let (mut s, control, interrupt, query, asked) = trackpad();
    s.send(0x0B, query, &response(u16::from_be_bytes([asked[1], asked[2]]), &device_id_lists(0x05AC, 0x030E, 0x0160, 2), &[0]), 64);
    s.send(0x0B, control, &[0x00], 64);
    s.send(0x0B, control, &[0x00], 64);
    assert!(s.logged("TOUCH REPORTS ASKED FOR"));
    s.frames();
    (s, control, interrupt)
}

#[test]
fn no_touch_reports_put_it_back_in_the_boot_protocol() {
    let (mut s, _, _) = switched();
    // Nothing comes while the pad is not touched: nothing to give up.
    s.tick(10_000);
    assert!(on_control(&mut s).is_empty());
    let (mut s, control2, interrupt2) = switched();
    // A pointer report soon after the switch (one on its way): still awaited.
    s.tick(500);
    s.send(0x0B, interrupt2, &[0xA1, 0x02, 0x00, 0x05, 0x00], 64);
    assert!(on_control(&mut s).is_empty());
    // Two seconds after it, pointer reports and no touches: the boot protocol again, said once.
    s.tick(1_600);
    s.send(0x0B, interrupt2, &[0xA1, 0x02, 0x00, 0x06, 0x00], 64);
    assert!(s.logged("HID 00B: NO TOUCH REPORTS, A POINTER REPORT INSTEAD: THE BOOT PROTOCOL AGAIN, A POINTER WITHOUT GESTURES"));
    assert_eq!(on_control(&mut s), vec![vec![0x70]]);
    s.send(0x0B, control2, &[0x00], 64);
    assert!(s.logged("HID 00B: BOOT PROTOCOL SET AGAIN"));
    // The pointer kept moving all along.
    s.send(0x0B, interrupt2, &[0xA1, 0x02, 0x00, 0x07, 0x00], 64);
    assert_eq!(s.ups(), vec!["pointer [00, 05, 00]", "pointer [00, 06, 00]", "pointer [00, 07, 00]"]);
    s.tick(5_000);
    assert!(on_control(&mut s).is_empty());
    assert_eq!(s.log.iter().filter(|l| l.contains("THE BOOT PROTOCOL AGAIN")).count(), 1);
}

#[test]
fn a_trackpad_that_does_not_answer_or_refuses_keeps_the_boot_protocol() {
    // The switch unanswered.
    let (mut s, control, _, query, asked) = trackpad();
    s.send(0x0B, query, &response(u16::from_be_bytes([asked[1], asked[2]]), &device_id_lists(0x05AC, 0x030E, 0x0160, 2), &[0]), 64);
    assert_eq!(on_control(&mut s), vec![vec![0x71]]);
    s.send(0x0B, control, &[0x00], 64);
    assert_eq!(on_control(&mut s), vec![vec![0x53, 0xD7, 0x01]]);
    s.tick(bt_host::hid::ANSWER_MS + 100);
    assert!(s.logged("HID 00B: THE SWITCH TO TOUCH REPORTS NOT ANSWERED: THE BOOT PROTOCOL AGAIN"));
    assert_eq!(on_control(&mut s), vec![vec![0x70]]);
    // The report protocol refused: no feature report, the boot protocol kept.
    let (mut s, control, _, query, asked) = trackpad();
    s.send(0x0B, query, &response(u16::from_be_bytes([asked[1], asked[2]]), &device_id_lists(0x05AC, 0x030E, 0x0160, 2), &[0]), 64);
    assert_eq!(on_control(&mut s), vec![vec![0x71]]);
    s.send(0x0B, control, &[0x03], 64);
    assert!(s.logged("THE REPORT PROTOCOL REFUSED (HANDSHAKE 3): THE BOOT PROTOCOL KEPT"));
    s.tick(10_000);
    assert!(on_control(&mut s).is_empty());
}

#[test]
fn other_devices_keep_the_boot_protocol() {
    // The Apple keyboard: its Device ID read, no switch.
    let (mut s, _, interrupt, query, asked) = trackpad();
    s.send(0x0B, query, &response(u16::from_be_bytes([asked[1], asked[2]]), &device_id_lists(0x05AC, 0x0255, 0x0050, 2), &[0]), 64);
    assert!(s.logged("HID 00B: DEVICE ID 05AC:0255, VERSION 0050 (USB-IF VENDOR ID): THE BOOT PROTOCOL KEPT"));
    assert!(on_control(&mut s).is_empty());
    // Report 0x28 of a device that is no trackpad is no touch report.
    s.send(0x0B, interrupt, &touch_report(0x28), 64);
    assert!(s.ups().is_empty());
    // No Device ID record; an SDP error; no SDP channel.
    let (mut s, _, _, query, asked) = trackpad();
    s.send(0x0B, query, &response(u16::from_be_bytes([asked[1], asked[2]]), &[0x35, 0x00], &[0]), 64);
    assert!(s.logged("HID 00B: NO DEVICE ID IN ITS ANSWER: THE BOOT PROTOCOL KEPT"));
    let (mut s, _, _, query, asked) = trackpad();
    s.send(0x0B, query, &[sdp::ERROR, asked[1], asked[2], 0, 2, 0, 3], 64);
    assert!(s.logged("HID 00B: NO DEVICE ID IN ITS ANSWER"));
    assert!(on_control(&mut s).is_empty());
    let (mut s, control) = keyboard();
    let f = s.frames();
    let query = f.iter().find(|x| x.1 == l2cap::SIGNALLING && x.2[0] == l2cap::CONNECTION_REQUEST && le16(&x.2, 4) == l2cap::PSM_SDP).unwrap();
    let l = le16(&query.2, 6).to_le_bytes();
    s.send(0x0B, l2cap::SIGNALLING, &sig(l2cap::CONNECTION_RESPONSE, query.2[1], &[0, 0, l[0], l[1], 2, 0, 0, 0]), 64);
    assert!(s.logged("HID 00B: ITS DEVICE ID NOT READ (NO SDP CHANNEL): THE BOOT PROTOCOL KEPT"));
    s.send(0x0B, control, &[0x00], 64);
    assert!(on_control(&mut s).is_empty());
}

#[test]
fn a_magic_trackpad_that_reconnects_is_asked_too() {
    let mut s = Sim::new("11:22:33:44:55:66 hid\n");
    let mut req = PEER.0.to_vec();
    req.extend_from_slice(&[0x94, 0x25, 0x00, 1]); // class 002594, as the maintainer's
    s.event(hci::EV_CONNECTION_REQUEST, &req);
    s.connected(0x0B);
    s.stack.devices.get_mut(PEER).unwrap().key = Some(([7; 16], 0));
    s.event(hci::EV_LINK_KEY_REQUEST, &PEER.0);
    s.encrypted(0x0B);
    // It opens control (its 0x40) and interrupt (0x41); we open SDP to it.
    let mut ours = Vec::new();
    for (ident, psm, cid) in [(1u8, l2cap::PSM_HID_CONTROL, 0x40u16), (2, l2cap::PSM_HID_INTERRUPT, 0x41)] {
        let (p, c) = (psm.to_le_bytes(), cid.to_le_bytes());
        s.send(0x0B, l2cap::SIGNALLING, &sig(l2cap::CONNECTION_REQUEST, ident, &[p[0], p[1], c[0], c[1]]), 64);
        let f = s.frames();
        let l = le16(&f[0].2, 4).to_le_bytes();
        s.send(0x0B, l2cap::SIGNALLING, &[sig(l2cap::CONFIGURATION_RESPONSE, f[1].2[1], &[l[0], l[1], 0, 0, 0, 0]), sig(l2cap::CONFIGURATION_REQUEST, 9, &[l[0], l[1], 0, 0])].concat(), 64);
        ours.extend(s.frames());
    }
    let (control, interrupt) = (s.stack.chans.find(0x0B, l2cap::PSM_HID_CONTROL).unwrap().local, s.stack.chans.find(0x0B, l2cap::PSM_HID_INTERRUPT).unwrap().local);
    assert!(ours.iter().any(|f| f.1 == 0x40 && f.2 == [0x70]));
    let query = ours.iter().find(|x| x.1 == l2cap::SIGNALLING && x.2[0] == l2cap::CONNECTION_REQUEST && le16(&x.2, 4) == l2cap::PSM_SDP).expect("our SDP channel").clone();
    let (ident, local, l) = (query.2[1], le16(&query.2, 6), le16(&query.2, 6).to_le_bytes());
    s.send(0x0B, l2cap::SIGNALLING, &sig(l2cap::CONNECTION_RESPONSE, ident, &[0x42, 0, l[0], l[1], 0, 0, 0, 0]), 64);
    let f = s.frames();
    s.send(0x0B, l2cap::SIGNALLING, &[sig(l2cap::CONFIGURATION_RESPONSE, f[0].2[1], &[l[0], l[1], 0, 0, 0, 0]), sig(l2cap::CONFIGURATION_REQUEST, 0x31, &[l[0], l[1], 0, 0])].concat(), 64);
    let asked = s.frames().into_iter().find(|f| f.1 == 0x42).expect("the request").2;
    s.send(0x0B, local, &response(u16::from_be_bytes([asked[1], asked[2]]), &device_id_lists(0x05AC, 0x030E, 0x0160, 2), &[0]), 64);
    assert!(s.logged("A MAGIC TRACKPAD"));
    // Known before the boot protocol was answered: the switch waits for that answer.
    let on_40 = |s: &mut Sim| s.frames().into_iter().filter(|f| f.1 == 0x40).map(|f| f.2).collect::<Vec<_>>();
    assert!(on_40(&mut s).is_empty());
    s.send(0x0B, control, &[0x00], 64);
    assert_eq!(on_40(&mut s), vec![vec![0x71]]);
    s.send(0x0B, control, &[0x00], 64);
    assert_eq!(on_40(&mut s), vec![vec![0x53, 0xD7, 0x01]]);
    s.send(0x0B, control, &[0x00], 64);
    s.send(0x0B, interrupt, &touch_report(0x28), 64);
    assert_eq!(s.ups(), vec!["touch [28, 01, 12, 34, 0C, 40, 13, 00, 30, 28, 25, 80, 40]"]);
}
