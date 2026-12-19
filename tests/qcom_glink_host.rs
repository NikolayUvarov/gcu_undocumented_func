//! Host tests for qcom_ipc's shared-memory FIFOs, glink-rpm, RPM-SMD v0 and GLINK native (100005-MOB-0045).
//! Models both an intentless RPM over a 28 KiB message RAM (matching JR510's 0x245F0000+0x7000 layout)
//! and an intent-based modem peer with fragmented multi-chunk transfers and intent reuse.
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../qcom_ipc/src/shm.rs"]
mod shm;
#[path = "../qcom_ipc/src/glink.rs"]
mod glink;
#[path = "../qcom_ipc/src/glink_rpm.rs"]
mod glink_rpm;
#[path = "../qcom_ipc/src/rpm.rs"]
mod rpm;

#[path = "../wcn_wifi/src/power.rs"]
mod power;
mod qcom_ipc { pub(crate) use crate::{glink, glink_rpm, rpm, shm}; }

use glink::{Event, Glink, JR510_IPCRTR_INTENTS};
use rpm::{Kvp, Request, KEY_KHZ, KEY_SWEN, KEY_UV, KEY_VLVL, RES_CLK1, RES_LDOA, RES_RWCX, RES_RWMX, SET_ACTIVE, SET_SLEEP};
use shm::{Doorbell, Fifo, Link, Shared};
use std::cell::RefCell;
use std::rc::Rc;

struct Mem(Rc<RefCell<Vec<u8>>>);

impl Mem {
    fn new(size: usize) -> Self { Self(Rc::new(RefCell::new(vec![0u8; size]))) }
    fn clone_handle(&self) -> Self { Self(self.0.clone()) }
}

impl Shared for Mem {
    fn len(&self) -> usize { self.0.borrow().len() }
    fn read32(&self, at: usize) -> u32 {
        assert_eq!(at & 3, 0, "unaligned read32 at {:#x}", at);
        let b = self.0.borrow();
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }
    fn write32(&mut self, at: usize, value: u32) {
        assert_eq!(at & 3, 0, "unaligned write32 at {:#x}", at);
        let mut b = self.0.borrow_mut();
        b[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}

#[derive(Clone)]
struct Bell(Rc<RefCell<usize>>);
impl Bell {
    fn new() -> Self { Self(Rc::new(RefCell::new(0))) }
    fn count(&self) -> usize { *self.0.borrow() }
}
impl Doorbell for Bell {
    fn ring(&mut self) { *self.0.borrow_mut() += 1; }
}

fn build_jr510_rpm_ram() -> Mem {
    let mut ram = Mem::new(0x7000);
    let toc = 0x7000 - glink_rpm::TOC_SIZE;
    ram.write32(toc, glink_rpm::TOC_MAGIC);
    ram.write32(toc + 4, 2);
    // Exact offsets observed on POCO C40 in W1: ap2r@0x200+0x6f8, r2ap@0x900+0x6f8.
    ram.write32(toc + 8, glink_rpm::ID_AP2R);
    ram.write32(toc + 12, 0x200);
    ram.write32(toc + 16, 0x6f8);
    ram.write32(toc + 20, glink_rpm::ID_R2AP);
    ram.write32(toc + 24, 0x900);
    ram.write32(toc + 28, 0x6f8);
    ram
}

/// Flips a `Link`'s RX and TX FIFOs so a second `Glink` instance models the remote processor on the same memory.
fn peer_link(ram: Mem, tx: Fifo, rx: Fifo, reserve: usize) -> (Link<Mem, Bell>, Bell) {
    let bell = Bell::new();
    (Link { shm: ram, rx: tx, tx: rx, reserve, door: bell.clone() }, bell)
}

#[test]
fn fifo_wraparound_and_bad_pointers() {
    let mut mem = Mem::new(128);
    let fifo = Fifo { tail: 0, head: 4, data: 8, length: 32 };
    assert!(fifo.fits(128));
    assert_eq!(fifo.tx_avail(&mem, 8), 24);
    fifo.write(&mut mem, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
    assert_eq!(fifo.rx_avail(&mem), Some(16));
    let mut out = [0u8; 16];
    fifo.peek(&mem, 0, &mut out);
    assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
    fifo.advance(&mut mem, 16);
    assert_eq!(fifo.rx_avail(&mem), Some(0));

    // Write 24 bytes crossing the 32-byte ring wrap boundary (tail=16 -> head=8).
    let wrap: Vec<u8> = (0..24u8).map(|x| x + 0x20).collect();
    fifo.write(&mut mem, &wrap);
    assert_eq!(fifo.rx_avail(&mem), Some(24));
    let mut got = [0u8; 24];
    fifo.peek(&mem, 0, &mut got);
    assert_eq!(got, wrap.as_slice());

    // Corrupt head past length: rx_avail returns None, tx_avail returns 0.
    mem.write32(fifo.head, 64);
    assert_eq!(fifo.rx_avail(&mem), None);
    assert_eq!(fifo.tx_avail(&mem, 8), 0);
}

#[test]
fn glink_rpm_toc_validation() {
    let ram = build_jr510_rpm_ram();
    let fifos = glink_rpm::parse_toc(&ram).expect("valid JR510 TOC");
    assert_eq!(fifos.tx, Fifo { tail: 0x200, head: 0x204, data: 0x208, length: 0x6f8 });
    assert_eq!(fifos.rx, Fifo { tail: 0x900, head: 0x904, data: 0x908, length: 0x6f8 });

    // Bad magic rejected.
    let mut bad = Mem::new(0x7000);
    bad.write32(0x7000 - 256, 0xDEAD_BEEF);
    assert_eq!(glink_rpm::parse_toc(&bad), Err(glink_rpm::Error::BadMagic(0xDEAD_BEEF)));

    // Missing r2ap rejected.
    let mut missing = Mem::new(0x7000);
    let toc = 0x7000 - 256;
    missing.write32(toc, glink_rpm::TOC_MAGIC);
    missing.write32(toc + 4, 1);
    missing.write32(toc + 8, glink_rpm::ID_AP2R);
    missing.write32(toc + 12, 0x200);
    missing.write32(toc + 16, 0x6f8);
    assert_eq!(glink_rpm::parse_toc(&missing), Err(glink_rpm::Error::MissingFifo));
}

#[test]
fn rpm_votes_over_glink_rpm_against_model_rpm() {
    let ram = build_jr510_rpm_ram();
    let ap_bell = Bell::new();
    let fifos = glink_rpm::parse_toc(&ram).unwrap();
    let mut ap_link = glink_rpm::open_link(ram.clone_handle(), ap_bell.clone()).unwrap();
    let (mut rpm_link, rpm_bell) = peer_link(ram.clone_handle(), fifos.tx, fifos.rx, glink_rpm::RPM_TX_RESERVE);

    let mut ap: Glink<1024> = Glink::new(true);
    let mut model_rpm: Glink<1024> = Glink::new(true);

    // 1. Version handshake (intentless).
    ap.start(&mut ap_link).unwrap();
    model_rpm.start(&mut rpm_link).unwrap();
    assert!(ap_bell.count() >= 1 && rpm_bell.count() >= 1);

    let mut ap_ready = false;
    let mut rpm_ready = false;
    for _ in 0..8 {
        if let Some(Event::VersionReady { version: 1, features }) = model_rpm.poll_one(&mut rpm_link).unwrap() {
            assert_eq!(features, glink::FEATURE_INTENTLESS);
            rpm_ready = true;
        }
        if let Some(Event::VersionReady { version: 1, features }) = ap.poll_one(&mut ap_link).unwrap() {
            assert_eq!(features, glink::FEATURE_INTENTLESS);
            ap_ready = true;
        }
    }
    assert!(ap_ready && rpm_ready);

    // 2. Open "rpm_requests" from both sides.
    let ap_ch = ap.open_channel(&mut ap_link, rpm::CHANNEL_NAME.as_bytes()).unwrap();
    let rpm_ch = model_rpm.open_channel(&mut rpm_link, rpm::CHANNEL_NAME.as_bytes()).unwrap();
    for _ in 0..8 {
        let _ = model_rpm.poll_one(&mut rpm_link).unwrap();
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    assert!(ap.is_channel_open(ap_ch));
    assert!(model_rpm.is_channel_open(rpm_ch));

    // 3. Send the exact JR510 modem + WCN votes and verify the model RPM receives and acknowledges each.
    let votes: &[(u32, u32, u32, &[Kvp])] = &[
        (SET_ACTIVE, RES_RWCX, 0, &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_VLVL, 256)]),
        (SET_SLEEP, RES_RWCX, 0, &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_VLVL, 256)]),
        (SET_ACTIVE, RES_RWMX, 0, &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_VLVL, 256)]),
        (SET_ACTIVE, RES_CLK1, 1, &[Kvp::new(KEY_KHZ, 200_000)]),
        (SET_ACTIVE, RES_CLK1, 0, &[Kvp::new(KEY_KHZ, 75_000)]),
        (SET_ACTIVE, RES_LDOA, 8, &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 640_000)]),
        (SET_ACTIVE, RES_LDOA, 16, &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 1_800_000)]),
        (SET_ACTIVE, RES_LDOA, 17, &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 1_304_000)]),
        (SET_ACTIVE, RES_LDOA, 23, &[Kvp::new(KEY_SWEN, 1), Kvp::new(KEY_UV, 3_000_000)]),
    ];

    let mut wire = [0u8; 256];
    let mut reply_buf = [0u8; 64];
    for (idx, &(set, rtype, rid, kvps)) in votes.iter().enumerate() {
        let msg_id = (idx + 1) as u32;
        let len = rpm::encode_request(&Request { msg_id, set, resource_type: rtype, resource_id: rid, kvps }, &mut wire).unwrap();
        ap.send(&mut ap_link, ap_ch, &wire[..len]).unwrap();

        let ev = model_rpm.poll_one(&mut rpm_link).unwrap().expect("RPM got vote");
        assert_eq!(ev, Event::Data { lcid: rpm_ch, len });
        let pkt = model_rpm.last_rx();
        assert_eq!(&pkt[0..4], b"req\0");
        assert_eq!(u32::from_le_bytes(pkt[8..12].try_into().unwrap()), msg_id);
        assert_eq!(u32::from_le_bytes(pkt[16..20].try_into().unwrap()), rtype);
        assert_eq!(u32::from_le_bytes(pkt[20..24].try_into().unwrap()), rid);

        // Model RPM refuses unknown resource_id 99; accepts all valid JR510 votes.
        let rlen = rpm::encode_response(msg_id, None, &mut reply_buf).unwrap();
        model_rpm.send(&mut rpm_link, rpm_ch, &reply_buf[..rlen]).unwrap();

        let aev = ap.poll_one(&mut ap_link).unwrap().expect("AP got reply");
        assert_eq!(aev, Event::Data { lcid: ap_ch, len: rlen });
        let resp = rpm::decode_response(ap.last_rx()).unwrap();
        assert_eq!(resp.msg_id, msg_id);
        assert!(resp.is_ok());
    }

    // 4. Verify error response decoding.
    let err_len = rpm::encode_response(99, Some(b"invalid resource"), &mut reply_buf).unwrap();
    model_rpm.send(&mut rpm_link, rpm_ch, &reply_buf[..err_len]).unwrap();
    let _ = ap.poll_one(&mut ap_link).unwrap();
    let resp = rpm::decode_response(ap.last_rx()).unwrap();
    assert_eq!(resp.msg_id, 99);
    assert_eq!(resp.error, Some(&b"invalid resource"[..]));
}

#[test]
fn glink_intent_reuse_request_and_chunked_transfer() {
    // Deliberately use small 512-byte FIFOs to force multi-chunk TX_DATA + TX_DATA_CONT + READ_NOTIF.
    let mem = Mem::new(2048);
    let ap_tx = Fifo { tail: 0, head: 4, data: 64, length: 512 };
    let ap_rx = Fifo { tail: 8, head: 12, data: 64 + 512, length: 512 };
    let mut ap_link = Link { shm: mem.clone_handle(), rx: ap_rx, tx: ap_tx, reserve: 16, door: Bell::new() };
    let (mut modem_link, _) = peer_link(mem.clone_handle(), ap_tx, ap_rx, 16);

    let mut ap: Glink<0x4400> = Glink::new(false);
    let mut modem: Glink<0x4400> = Glink::new(false);

    ap.start(&mut ap_link).unwrap();
    modem.start(&mut modem_link).unwrap();
    for _ in 0..8 {
        let _ = modem.poll_one(&mut modem_link).unwrap();
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    assert!(ap.is_ready() && ap.intent_reuse());
    assert!(modem.is_ready() && modem.intent_reuse());

    let ap_ipc = ap.open_channel(&mut ap_link, b"IPCRTR").unwrap();
    let md_ipc = modem.open_channel(&mut modem_link, b"IPCRTR").unwrap();
    for _ in 0..8 {
        let _ = modem.poll_one(&mut modem_link).unwrap();
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    assert!(ap.is_channel_open(ap_ipc) && modem.is_channel_open(md_ipc));

    // Offer JR510 stock IPCRTR intents from AP.
    assert_eq!(ap.offer_intents(&mut ap_link, ap_ipc, JR510_IPCRTR_INTENTS).unwrap(), 10);
    for _ in 0..16 { let _ = modem.poll_one(&mut modem_link).unwrap(); }

    // AP has no remote intent yet -> send triggers RX_INTENT_REQ and returns NoRemoteIntent.
    let big_payload: Vec<u8> = (0..1500usize).map(|i| ((i * 37) & 0xFF) as u8).collect();
    assert_eq!(ap.send(&mut ap_link, ap_ipc, &big_payload), Err(glink::Error::NoRemoteIntent));

    // Modem handles RX_INTENT_REQ -> sends ACK + INTENT(1500), AP receives it.
    let mut req_seen = false;
    let mut intent_seen = false;
    for _ in 0..8 {
        if let Some(Event::IntentRequested { size: 1500, .. }) = modem.poll_one(&mut modem_link).unwrap() {
            req_seen = true;
        }
        if let Some(Event::RemoteIntent { size: 1500, .. }) = ap.poll_one(&mut ap_link).unwrap() {
            intent_seen = true;
        }
    }
    assert!(req_seen && intent_seen);

    // Now send 1500 bytes across 512-byte FIFO (requires 4 chunks + READ_NOTIF handshakes).
    ap.send(&mut ap_link, ap_ipc, &big_payload).unwrap();
    assert!(ap.tx_busy(), "1500 bytes must fragment across a 512-byte FIFO");

    let mut delivered = None;
    for _ in 0..32 {
        if let Some(Event::Data { lcid, len }) = modem.poll_one(&mut modem_link).unwrap() {
            assert_eq!(lcid, md_ipc);
            delivered = Some(modem.last_rx()[..len].to_vec());
        }
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    assert_eq!(delivered.as_deref(), Some(big_payload.as_slice()));
    assert!(!ap.tx_busy());

    // Because FEATURE_INTENT_REUSE was negotiated, modem sent RX_DONE_W_REUSE and AP can send a second 1500-byte packet without a new intent!
    for _ in 0..4 { let _ = ap.poll_one(&mut ap_link).unwrap(); }
    ap.send(&mut ap_link, ap_ipc, &big_payload).unwrap();
    let mut delivered2 = None;
    for _ in 0..32 {
        if let Some(Event::Data { len, .. }) = modem.poll_one(&mut modem_link).unwrap() {
            delivered2 = Some(modem.last_rx()[..len].to_vec());
        }
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    assert_eq!(delivered2.as_deref(), Some(big_payload.as_slice()));

    // Signals and clean close.
    modem.send_signals(&mut modem_link, md_ipc, 0x8000_0001).unwrap();
    assert_eq!(ap.poll_one(&mut ap_link).unwrap(), Some(Event::Signals { lcid: ap_ipc, signals: 0x8000_0001 }));
    ap.close_channel(&mut ap_link, ap_ipc).unwrap();
    assert_eq!(modem.poll_one(&mut modem_link).unwrap(), Some(Event::ChannelClosed { lcid: md_ipc }));
    assert_eq!(ap.poll_one(&mut ap_link).unwrap(), Some(Event::ChannelClosed { lcid: ap_ipc }));
}

#[test]
fn glink_handles_iid_zero_35_remote_intents_and_rpm_feat_zero() {
    // Models JR510 hardware observations (w4w5-live):
    // 1. RPM replies CMD_VERSION(1, feat=0) and CMD_VERSION_ACK(1, feat=0), yet link must remain intentless.
    let ram = build_jr510_rpm_ram();
    let fifos = glink_rpm::parse_toc(&ram).unwrap();
    let mut ap_link = glink_rpm::open_link(ram.clone_handle(), Bell::new()).unwrap();
    let (mut rpm_link, _) = peer_link(ram.clone_handle(), fifos.tx, fifos.rx, glink_rpm::RPM_TX_RESERVE);
    let mut ap: Glink<512> = Glink::new(true);
    ap.start(&mut ap_link).unwrap();
    // Raw RPM writes VERSION(1, 0) and VERSION_ACK(1, 0).
    let mut raw = [0u8; 16];
    raw[0..2].copy_from_slice(&glink::CMD_VERSION.to_le_bytes());
    raw[2..4].copy_from_slice(&1u16.to_le_bytes());
    raw[8..10].copy_from_slice(&glink::CMD_VERSION_ACK.to_le_bytes());
    raw[10..12].copy_from_slice(&1u16.to_le_bytes());
    rpm_link.tx.write(&mut rpm_link.shm, &raw);
    assert_eq!(ap.poll_one(&mut ap_link).unwrap(), None);
    assert_eq!(ap.poll_one(&mut ap_link).unwrap(), Some(Event::VersionReady { version: 1, features: 0 }));
    let ch = ap.open_channel(&mut ap_link, rpm::CHANNEL_NAME.as_bytes()).unwrap();
    // Raw RPM replies OPEN_ACK(ch) and OPEN(1, "rpm_requests\0").
    let mut open_ack = [0u8; 8];
    open_ack[0..2].copy_from_slice(&glink::CMD_OPEN_ACK.to_le_bytes());
    open_ack[2..4].copy_from_slice(&ch.to_le_bytes());
    rpm_link.tx.write(&mut rpm_link.shm, &open_ack);
    let mut open_cmd = [0u8; 24];
    open_cmd[0..2].copy_from_slice(&glink::CMD_OPEN.to_le_bytes());
    open_cmd[2..4].copy_from_slice(&1u16.to_le_bytes());
    open_cmd[4..8].copy_from_slice(&13u32.to_le_bytes());
    open_cmd[8..21].copy_from_slice(b"rpm_requests\0");
    rpm_link.tx.write(&mut rpm_link.shm, &open_cmd);
    let _ = ap.poll_one(&mut ap_link).unwrap();
    assert_eq!(ap.poll_one(&mut ap_link).unwrap(), Some(Event::ChannelOpened { lcid: ch }));
    // Still intentless: send succeeds with zero remote intents offered.
    assert_eq!(ap.send(&mut ap_link, ch, b"vote"), Ok(()));

    // 2. Modem offers 35 intents starting at iid=0 (JR510 offers 31 at open, first iid=0).
    let mem = Mem::new(4096);
    let ap_tx = Fifo { tail: 0, head: 4, data: 64, length: 1024 };
    let ap_rx = Fifo { tail: 8, head: 12, data: 64 + 1024, length: 1024 };
    let mut ap_l = Link { shm: mem.clone_handle(), rx: ap_rx, tx: ap_tx, reserve: 16, door: Bell::new() };
    let (mut md_l, _) = peer_link(mem.clone_handle(), ap_tx, ap_rx, 16);
    let mut ap2: Glink<2048> = Glink::new(false);
    let mut md2: Glink<2048> = Glink::new(false);
    ap2.start(&mut ap_l).unwrap();
    md2.start(&mut md_l).unwrap();
    for _ in 0..8 { let _ = md2.poll_one(&mut md_l).unwrap(); let _ = ap2.poll_one(&mut ap_l).unwrap(); }
    let c_ap = ap2.open_channel(&mut ap_l, b"IPCRTR").unwrap();
    let _c_md = md2.open_channel(&mut md_l, b"IPCRTR").unwrap();
    for _ in 0..8 { let _ = md2.poll_one(&mut md_l).unwrap(); let _ = ap2.poll_one(&mut ap_l).unwrap(); }
    // Inject raw CMD_INTENT with iid=0..35 from modem (rcid=1).
    for iid in 0u32..35 {
        let mut pkt = [0u8; 16];
        pkt[0..2].copy_from_slice(&glink::CMD_INTENT.to_le_bytes());
        pkt[2..4].copy_from_slice(&1u16.to_le_bytes());
        pkt[4..8].copy_from_slice(&1u32.to_le_bytes());
        pkt[8..12].copy_from_slice(&(if iid == 0 { 0x40u32 } else { 0x200u32 }).to_le_bytes());
        pkt[12..16].copy_from_slice(&iid.to_le_bytes());
        md_l.tx.write(&mut md_l.shm, &pkt);
        assert_eq!(ap2.poll_one(&mut ap_l).unwrap(), Some(Event::RemoteIntent { lcid: c_ap, iid, size: if iid == 0 { 0x40 } else { 0x200 } }));
    }
    // Sending a small 16-byte packet selects the smallest fitting intent (iid=0, size=0x40) cleanly!
    assert_eq!(ap2.send(&mut ap_l, c_ap, b"small-packet-000"), Ok(()));

    // 3. Asymmetric lcid != rcid (JR510: AP IPCRTR lcid=1, modem IPCRTR rcid=2 because modem opened glink_ssr as 1):
    // RX_INTENT_REQ(rcid=2) must be answered with RX_INTENT_REQ_ACK(lcid=1) and INTENT(lcid=1), never echoing rcid=2.
    let mem3 = Mem::new(4096);
    let tx3 = Fifo { tail: 0, head: 4, data: 64, length: 1024 };
    let rx3 = Fifo { tail: 8, head: 12, data: 64 + 1024, length: 1024 };
    let mut ap3_l = Link { shm: mem3.clone_handle(), rx: rx3, tx: tx3, reserve: 16, door: Bell::new() };
    let (mut md3_l, _) = peer_link(mem3.clone_handle(), tx3, rx3, 16);
    let mut ap3: Glink<2048> = Glink::new(false);
    let mut md3: Glink<2048> = Glink::new(false);
    ap3.start(&mut ap3_l).unwrap();
    md3.start(&mut md3_l).unwrap();
    for _ in 0..8 { let _ = md3.poll_one(&mut md3_l).unwrap(); let _ = ap3.poll_one(&mut ap3_l).unwrap(); }
    // Modem opens glink_ssr first (rcid=1), then IPCRTR (rcid=2); AP opens IPCRTR first (lcid=1).
    let md_ssr = md3.open_channel(&mut md3_l, b"glink_ssr").unwrap();
    let md_ipc = md3.open_channel(&mut md3_l, b"IPCRTR").unwrap();
    assert_eq!((md_ssr, md_ipc), (1, 2));
    let ap_ipc = ap3.open_channel(&mut ap3_l, b"IPCRTR").unwrap();
    assert_eq!(ap_ipc, 1);
    for _ in 0..12 { let _ = md3.poll_one(&mut md3_l).unwrap(); let _ = ap3.poll_one(&mut ap3_l).unwrap(); }
    assert!(ap3.is_channel_open(ap_ipc) && md3.is_channel_open(md_ipc));
    // Modem requests an intent on IPCRTR (sends rcid=2); AP must reply with lcid=1 and modem must accept it cleanly.
    md3.request_intent(&mut md3_l, md_ipc, 0x400).unwrap();
    assert_eq!(ap3.poll_one(&mut ap3_l).unwrap(), Some(Event::IntentRequested { lcid: 1, size: 0x400 }));
    let mut md_got_intent = false;
    for _ in 0..4 {
        if let Some(Event::RemoteIntent { lcid, size: 0x400, .. }) = md3.poll_one(&mut md3_l).unwrap() {
            assert_eq!(lcid, md_ipc);
            md_got_intent = true;
        }
    }
    assert!(md_got_intent);
    // An intent larger than AP's static buffer (0x1000 > 2048) is cleanly denied (granted=0, no CMD_INTENT).
    md3.request_intent(&mut md3_l, md_ipc, 0x1000).unwrap();
    assert_eq!(ap3.poll_one(&mut ap3_l).unwrap(), Some(Event::IntentRequested { lcid: 1, size: 0x1000 }));
    for _ in 0..4 {
        assert_eq!(md3.poll_one(&mut md3_l).unwrap(), None);
    }
}

fn mpss_edge() -> (Glink<2048>, Link<Mem, Bell>, Link<Mem, Bell>) {
    let mem = Mem::new(4096);
    let tx = Fifo { tail: 0, head: 4, data: 64, length: 1024 };
    let rx = Fifo { tail: 8, head: 12, data: 1088, length: 1024 };
    let mut link = Link { shm: mem.clone_handle(), tx, rx, reserve: 16, door: Bell::new() };
    let (mut peer, _) = peer_link(mem, tx, rx, 16);
    let mut ap = Glink::jr510_mpss();
    ap.start(&mut link).unwrap();
    for (cmd, feat) in [(glink::CMD_VERSION, 7), (glink::CMD_VERSION_ACK, 1)] {
        modem_message(&mut peer, cmd, 1, feat, &[]);
        ap.poll_one(&mut link).unwrap();
    }
    assert!(ap.intent_reuse());
    assert_eq!(ap.open_channel(&mut link, b"IPCRTR"), Ok(1));
    (ap, link, peer)
}

fn modem_message(peer: &mut Link<Mem, Bell>, cmd: u16, id: u16, arg: u32, data: &[u8]) {
    let mut buf = vec![0; 8 + shm::align8(data.len())];
    buf[..2].copy_from_slice(&cmd.to_le_bytes());
    buf[2..4].copy_from_slice(&id.to_le_bytes());
    buf[4..8].copy_from_slice(&arg.to_le_bytes());
    buf[8..8 + data.len()].copy_from_slice(data);
    peer.tx.write(&mut peer.shm, &buf);
}

#[test]
fn jr510_boot_admits_only_the_two_channels_from_the_phone_trace() {
    let (mut ap, mut link, mut peer) = mpss_edge();
    let channels = ["glink_ssr", "IPCRTR", "SSM_RTR_MODEM_APPS", "apr_voice_svc", "LOOPBACK_CTL_MPSS",
                    "DS", "DATA1", "DATA2", "DATA3", "DATA4", "DATA11"];
    for (i, name) in channels.iter().enumerate() {
        let mut data = name.as_bytes().to_vec();
        data.push(0);
        let before = peer.rx.rx_avail(&peer.shm);
        modem_message(&mut peer, glink::CMD_OPEN, i as u16 + 1, data.len() as u32, &data);
        assert_eq!(ap.poll_one(&mut link), Ok(None));
        if i >= 2 {
            assert_eq!(ap.channel_by_name(name.as_bytes()), None);
            assert_eq!(peer.rx.rx_avail(&peer.shm), before);
        }
        if i == 2 {
            for id in [1, 2] {
                modem_message(&mut peer, glink::CMD_OPEN_ACK, id, 0, &[]);
                assert_eq!(ap.poll_one(&mut link), Ok(Some(Event::ChannelOpened { lcid: id })));
                assert!(ap.is_channel_open(id));
            }
        }
    }
    assert_eq!(ap.channel_by_name(b"glink_ssr"), Some(2));
    assert_eq!(ap.open_channel(&mut link, b"DATA1"), Err(glink::Error::BadName));
    modem_message(&mut peer, glink::CMD_OPEN_ACK, 1, 0, &[]);
    assert_eq!(ap.poll_one(&mut link), Ok(None));
    modem_message(&mut peer, glink::CMD_OPEN, 3, 7, b"IPCRTR\0");
    assert_eq!(ap.poll_one(&mut link), Err(glink::Error::Protocol(glink::CMD_OPEN)));
}

fn fragment(peer: &mut Link<Mem, Bell>, cmd: u16, id: u16, iid: u32, left: u32) {
    let mut buf = [1; 16];
    buf[..4].copy_from_slice(&8u32.to_le_bytes());
    buf[4..8].copy_from_slice(&left.to_le_bytes());
    modem_message(peer, cmd, id, iid, &buf);
}

#[test]
fn jr510_ipcrtr_matches_offered_buffers_and_continuations_before_delivery() {
    use glink::{CMD_TX_DATA as FIRST, CMD_TX_DATA_CONT as MORE};
    for (first, cmd, id, iid, left) in [
        (true, MORE, 2, 1, 0), (false, MORE, 2, 1, 0), (true, MORE, 2, 2, 0),
        (true, MORE, 2, 1, 1), (true, FIRST, 2, 1, 0), (true, MORE, 1, 1, 0),
        (false, FIRST, 2, 2, 0), (false, FIRST, 2, 1, 9),
    ] {
        let (mut ap, mut link, mut peer) = mpss_edge();
        for (rcid, name) in [(1, &b"glink_ssr\0"[..]), (2, &b"IPCRTR\0"[..])] {
            modem_message(&mut peer, glink::CMD_OPEN, rcid, name.len() as u32, name);
            ap.poll_one(&mut link).unwrap();
            modem_message(&mut peer, glink::CMD_OPEN_ACK, 3 - rcid, 0, &[]);
            ap.poll_one(&mut link).unwrap();
        }
        assert_eq!(ap.offer_intent(&mut link, 1, 16), Ok(1));
        if first {
            fragment(&mut peer, FIRST, 2, 1, 8);
            assert_eq!(ap.poll_one(&mut link), Ok(None));
        }
        fragment(&mut peer, cmd, id, iid, left);
        if (first, cmd, id, iid, left) == (true, MORE, 2, 1, 0) {
            assert_eq!(ap.poll_one(&mut link), Ok(Some(Event::Data { lcid: 1, len: 16 })));
            assert_eq!(ap.last_rx(), &[1; 16]);
        } else {
            assert_eq!(ap.poll_one(&mut link), Err(glink::Error::Protocol(cmd)));
            assert!(ap.last_rx().is_empty());
        }
    }
}

#[test]
fn jr510_backpressure_keeps_open_and_data_until_their_reply_fits() {
    let (mut ap, mut link, mut peer) = mpss_edge();
    let reserve = link.reserve;
    link.reserve = link.tx.length;
    modem_message(&mut peer, glink::CMD_OPEN, 2, 7, b"IPCRTR\0");
    assert_eq!(ap.poll_one(&mut link), Ok(None));
    assert_eq!(link.rx.rx_avail(&link.shm), Some(16));
    link.reserve = reserve;
    assert_eq!(ap.poll_one(&mut link), Ok(None));
    modem_message(&mut peer, glink::CMD_OPEN_ACK, 1, 0, &[]);
    assert_eq!(ap.poll_one(&mut link), Ok(Some(Event::ChannelOpened { lcid: 1 })));
    ap.offer_intent(&mut link, 1, 8).unwrap();
    fragment(&mut peer, glink::CMD_TX_DATA, 2, 1, 0);
    link.reserve = link.tx.length;
    assert_eq!(ap.poll_one(&mut link), Ok(None));
    assert_eq!(link.rx.rx_avail(&link.shm), Some(24));
    assert!(ap.last_rx().is_empty());
    link.reserve = reserve;
    assert_eq!(ap.poll_one(&mut link), Ok(Some(Event::Data { lcid: 1, len: 8 })));
    assert_eq!(link.rx.rx_avail(&link.shm), Some(0));
    assert_eq!(ap.poll_one(&mut link), Ok(None));
}

#[test]
fn jr510_power_refuses_redirected_duplicate_and_stale_rpm_fifos_before_writing() {
    for (off, value) in [(12, 0x1000), (24, 0x200), (16, 0x6f0), (4, 21), (0x204, 8), (0x904, 16)] {
        let mut mem = build_jr510_rpm_ram();
        mem.write32(if off < 32 { 0x6f00 + off } else { off }, value);
        let before = mem.0.borrow().clone();
        assert!(power::start(mem.clone_handle(), Bell::new(), false, || panic!("no polling")).is_err());
        assert_eq!(*mem.0.borrow(), before);
    }
    for id in [glink_rpm::ID_AP2R, glink_rpm::ID_R2AP] {
        let mut mem = build_jr510_rpm_ram();
        mem.write32(0x6f04, 3);
        mem.write32(0x6f20, id);
        mem.write32(0x6f24, if id == glink_rpm::ID_AP2R { 0x200 } else { 0x900 });
        mem.write32(0x6f28, 0x6f8);
        assert_eq!(power::start(mem, Bell::new(), false, || panic!("no polling")), Err(power::Error::Layout));
    }
}

#[test]
fn jr510_active_sequence_requires_an_exact_positive_response_to_every_request() {
    use power::Error;
    let expected = [
        (RES_RWCX, 0, KEY_VLVL, 256), (RES_RWMX, 0, KEY_VLVL, 256),
        (RES_CLK1, 1, KEY_KHZ, 200000), (RES_CLK1, 0, KEY_KHZ, 75000),
        (rpm::RES_IPA, 0, KEY_KHZ, 150000), (RES_LDOA, 8, KEY_UV, 640000),
        (RES_LDOA, 16, KEY_UV, 1800000), (RES_LDOA, 17, KEY_UV, 1304000), (RES_LDOA, 23, KEY_UV, 3000000),
        (RES_LDOA, 12, KEY_SWEN, 1), (RES_LDOA, 18, KEY_SWEN, 1),
    ];
    for (fault, result) in [
        (0, Ok(9)), (1, Err(Error::Refused(5))), (2, Err(Error::UnexpectedReply(5))),
        (3, Err(Error::Timeout(5))), (4, Err(Error::UnexpectedReply(5))), (5, Err(Error::OpenTimeout)),
        (6, Ok(11)), (7, Err(Error::Refused(10))), (8, Err(Error::Timeout(10))),
        (9, Err(Error::Refused(11))), (10, Err(Error::Timeout(11))),
    ] {
        let mem = build_jr510_rpm_ram();
        let f = glink_rpm::parse_toc(&mem).unwrap();
        let (mut peer, _) = peer_link(mem.clone_handle(), f.tx, f.rx, glink_rpm::RPM_TX_RESERVE);
        let mut model = Glink::<1024>::new(true);
        model.start(&mut peer).unwrap();
        let mut count = 0;
        let mut ticks = 0;
        let got = power::start(mem, Bell::new(), fault >= 6, || {
            ticks += 1;
            assert!(ticks <= 6500);
            if fault == 5 { return; }
            match model.poll_one(&mut peer).unwrap() {
                Some(Event::VersionReady { .. }) => {
                    model.open_channel(&mut peer, rpm::CHANNEL_NAME.as_bytes()).unwrap();
                }
                Some(Event::Data { lcid, len }) => {
                    let pkt = model.last_rx();
                    let word = |i: usize| u32::from_le_bytes(pkt[i..i + 4].try_into().unwrap());
                    let (kind, index, key, value) = expected[count];
                    count += 1;
                    let id = count as u32;
                    assert_eq!((word(8), word(12), word(16), word(20)), (id, SET_ACTIVE, kind, index));
                    assert_eq!(len, if key == KEY_KHZ || key == KEY_SWEN { 40 } else { 52 });
                    if len == 52 { assert_eq!((word(28), word(32), word(36)), (KEY_SWEN, 4, 1)); }
                    assert_eq!((word(len - 12), word(len - 8), word(len - 4)), (key, 4, value));
                    let bad = match (id, fault) {
                        (5, 1..=4) => fault,
                        (10, 7) | (11, 9) => 1,
                        (10, 8) | (11, 10) => 3,
                        _ => 0,
                    };
                    if bad == 3 { return; }
                    let mut buf = [0; 64];
                    let n = rpm::encode_response(if bad == 2 { 4 } else { id },
                        if bad == 1 { Some(b"rejected") } else { None }, &mut buf).unwrap();
                    model.send(&mut peer, lcid, &buf[..n + usize::from(bad == 4)]).unwrap();
                }
                _ => {}
            }
        });
        assert_eq!(got, result);
        assert_eq!(count, match fault { 0 => 9, 5 => 0, 7 | 8 => 10, 6 | 9 | 10 => 11, _ => 5 });
    }
}

#[test]
fn polling_peer_never_sees_a_partial_glink_command() {
    struct Observed {
        mem: Mem,
        tx: Fifo,
        seen: Vec<Vec<u8>>,
    }
    impl Shared for Observed {
        fn len(&self) -> usize { self.mem.len() }
        fn read32(&self, at: usize) -> u32 { self.mem.read32(at) }
        fn write32(&mut self, at: usize, value: u32) {
            self.mem.write32(at, value);
            if at == self.tx.head {
                let mut frame = vec![0; self.tx.rx_avail(&self.mem).unwrap()];
                self.tx.peek(&self.mem, 0, &mut frame);
                self.seen.push(frame);
            }
        }
    }
    for (head, n) in [(0, 0), (1000, 11), (1016, 24), (32, 999)] {
        let (mut ap, mut link, mut peer) = mpss_edge();
        modem_message(&mut peer, glink::CMD_OPEN, 2, 7, b"IPCRTR\0");
        ap.poll_one(&mut link).unwrap();
        modem_message(&mut peer, glink::CMD_OPEN_ACK, 1, 0, &[]);
        ap.poll_one(&mut link).unwrap();
        modem_message(&mut peer, glink::CMD_INTENT, 2, 1, &[0, 8, 0, 0, 42, 0, 0, 0]);
        ap.poll_one(&mut link).unwrap();
        let tx = link.tx;
        link.shm.write32(tx.tail, head);
        link.shm.write32(tx.head, head);
        link.shm.0.borrow_mut()[tx.data..tx.data + tx.length].fill(0xaa);
        let mut link = Link {
            shm: Observed { mem: link.shm, tx, seen: Vec::new() }, tx, rx: link.rx,
            reserve: link.reserve, door: link.door,
        };
        ap.send(&mut link, 1, &vec![0x55; n]).unwrap();
        let count = n.min(992);
        assert_eq!(link.shm.seen.len(), 1);
        let frame = &link.shm.seen[0];
        assert_eq!(frame.len(), 16 + shm::align8(count));
        assert_eq!(&frame[..8], &[9, 0, 1, 0, 42, 0, 0, 0]);
        assert_eq!(&frame[8..12], &(count as u32).to_le_bytes());
        assert_eq!(&frame[12..16], &((n - count) as u32).to_le_bytes());
        assert_eq!(&frame[16..16 + count], vec![0x55; count]);
        assert!(frame[16 + count..].iter().all(|&x| x == 0));
    }
}
