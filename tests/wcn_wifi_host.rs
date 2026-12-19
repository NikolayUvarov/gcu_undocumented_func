//! Host tests for wcn_wifi's JR510 hardware guards, WMI-TLV scan/beacon path, and HTT Ethernet data path (100005-MOB-0045).
//! Verifies `wcn_wifi` refuses to touch hardware unless compatible and all five JR510 physical regions match exactly.
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[test]
fn panel_stops_are_exact_and_a_typo_never_requests_a_radio_probe() {
    use startup::{panel_stop, PanelStop};
    assert_eq!(panel_stop(Some("panel-rpm-only")), PanelStop::Power);
    assert_eq!(panel_stop(Some("panel-before-qrtr")), PanelStop::Link);
    assert_eq!(panel_stop(Some("panel-qrtr-hello")), PanelStop::Hello);
    assert_eq!(panel_stop(Some("panel-first-request")), PanelStop::Announce);
    assert_eq!(panel_stop(Some("panel-one-locator")), PanelStop::Locator);
    assert_eq!(panel_stop(Some("panel-after-locator")), PanelStop::AfterLocator);
    assert_eq!(panel_stop(Some("panel-after-locator ")), PanelStop::Invalid);
    assert_eq!(panel_stop(Some("panel-after-open")), PanelStop::AfterOpen);
    assert_eq!(panel_stop(Some("panel-storage-open")), PanelStop::StorageOpen);
    assert_eq!(panel_stop(Some("panel-storage-pause")), PanelStop::StoragePause);
    assert_eq!(panel_stop(Some("panel-before-io")), PanelStop::BeforeIo);
    assert_eq!(panel_stop(Some("panel-before-io!")), PanelStop::Invalid);
    assert_eq!(panel_stop(Some("panel-one-io")), PanelStop::Io(1));
    for (n, word) in [(2, "two"), (3, "three"), (4, "four"), (5, "five")] {
        assert_eq!(panel_stop(Some(&format!("panel-{word}-io"))), PanelStop::Io(n));
    }
    for bad in ["panel-0-io", "panel-six-io", "panel-five-io!", "panel-Three-io"] {
        assert_eq!(panel_stop(Some(bad)), PanelStop::Invalid);
    }
    assert_eq!(panel_stop(Some("panel-one-io!")), PanelStop::Invalid);
    assert_eq!(panel_stop(Some("panel-before-tftp")), PanelStop::BeforeTftp);
    assert_eq!(panel_stop(Some("panel-before-tftp ")), PanelStop::Invalid);
    assert_eq!(panel_stop(Some("panel-before-wlfw")), PanelStop::Discovery);
    for bad in ["panel", "panel-before-qrtr ", "panel-qrtr-hello!", "panel-rpm", "panel-before-wl", "panel-storage-pause ", "panel-storage-open!", "panel-after-open?"] {
        assert_eq!(panel_stop(Some(bad)), PanelStop::Invalid);
    }
    for other in [None, Some("vdev2"), Some("vdev-step")] {
        assert_eq!(panel_stop(other), PanelStop::None);
    }
}

#[test]
fn panel_hello_needs_both_directions_and_a_drained_glink_fifo() {
    use qrtr::*;
    for dest in [LOCAL_NODE_AP, NODE_BCAST] {
        let mut wire = [0; HEADER_SIZE + CTRL_SIZE];
        encode_ctrl(&CtrlMsg::Hello, 0, dest, &mut wire).unwrap();
        for peer_first in [false, true] {
            let mut check = startup::PanelHello::default();
            assert!(!check.complete(false));
            if peer_first { assert!(check.receive(&wire)); } else { check.sent(); }
            assert!(!check.complete(false));
            if peer_first { check.sent(); } else { assert!(check.receive(&wire)); }
            assert!(!check.complete(true));
            assert!(check.complete(false));
        }
    }
}

#[test]
fn panel_hello_rejects_other_peers_ports_commands_and_lengths() {
    use qrtr::*;
    let mut packet = [0; HEADER_SIZE + CTRL_SIZE + 1];
    let n = encode_ctrl(&CtrlMsg::Hello, 0, LOCAL_NODE_AP, &mut packet).unwrap();
    let mut check = startup::PanelHello::default();
    check.sent();
    for len in (0..n).chain([n+1]) { assert!(!check.receive(&packet[..len])); }
    for (offset, word) in [(0, 9), (4, PKT_DATA), (8, 1), (12, 4), (20, 19),
        (24, 3), (28, 14), (HEADER_SIZE, PKT_BYE)] {
        let mut bad = packet;
        bad[offset..offset+4].copy_from_slice(&word.to_le_bytes());
        assert!(!check.receive(&bad[..n]));
    }
    assert!(!check.complete(false));
}

#[test]
fn panel_stops_require_the_unmixed_usb_power_trial_on_b() {
    use startup::{panel_allowed, Mode::*};
    let bench = Some("sd-power8");
    let usb = Some("1");
    assert!(panel_allowed(PowerCheck, true, 1, bench, usb, false));
    for other in [Station, Compare, Ready, Survey, Repeat, Peer, Channel(8), Receive] {
        assert!(!panel_allowed(other, true, 1, bench, usb, false));
    }
    assert!(!panel_allowed(PowerCheck, false, 1, bench, usb, false));
    assert!(!panel_allowed(PowerCheck, true, 0, bench, usb, false));
    assert!(!panel_allowed(PowerCheck, true, 2, bench, usb, false));
    assert!(!panel_allowed(PowerCheck, true, 1, Some("sd-compare8"), usb, false));
    assert!(!panel_allowed(PowerCheck, true, 1, bench, None, false));
    assert!(!panel_allowed(PowerCheck, true, 1, bench, usb, true));
}

#[test]
fn only_private_power_check_defers_rpm_for_the_panel_observation() {
    use startup::{panel_observation_ms, Mode::*};
    assert_eq!(panel_observation_ms(PowerCheck, true), Some(6_000));
    assert_eq!(panel_observation_ms(PowerCheck, false), None);
    for mode in [Ready, Station, Survey, Repeat, Peer, Channel(8), Receive] {
        assert_eq!(panel_observation_ms(mode, true), None);
        assert_eq!(panel_observation_ms(mode, false), None);
    }
}

#[test]
fn only_an_enrolled_probe_with_a_stop_ack_keeps_the_modem() {
    use startup::{keep_modem, Mode::*};
    assert!(keep_modem(PowerCheck, true, true));
    for private in [false, true] {
        for stopped in [false, true] {
            if !private || !stopped { assert!(!keep_modem(PowerCheck, private, stopped)); }
            for mode in [Ready, Station, Survey, Repeat, Peer, Channel(8), Receive] {
                assert!(!keep_modem(mode, private, stopped));
            }
        }
    }
}

#[test]
fn station_mode_is_explicit_and_exclusive() {
    use startup::{mode, Mode};
    assert_eq!(mode("qcom,icnss station24"), Some(Mode::Station));
    for bad in ["station", "station24-pair", "passive24 station24", "station24 passive24-rx", "station24 station24"] {
        assert_eq!(mode(bad), None);
    }
}

#[path = "../common/abi.rs"] mod abi;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;
#[path = "../qcom_ipc/src/qmi.rs"]
pub mod qmi;
#[path = "../qcom_ipc/src/rmtfs.rs"]
pub mod rmtfs;
#[path = "../qcom_ipc/src/tftp.rs"]
pub mod tftp;
#[path = "../qcom_ipc/src/glink.rs"]
pub mod glink;
#[path = "../qcom_ipc/src/glink_rpm.rs"]
pub mod glink_rpm;
#[path = "../qcom_ipc/src/rpm.rs"]
pub mod rpm;
mod qcom_ipc { pub use crate::{glink, glink_rpm, rpm, shm, qmi, qrtr, rmtfs, tftp}; }
#[path = "../wcn_wifi/src/power.rs"]
mod power;

#[test]
fn display_votes_only_add_active_enables_for_l12_and_l18() {
    let ordinary: Vec<_> = power::votes(false).collect();
    let trial: Vec<_> = power::votes(true).collect();
    assert_eq!(ordinary.len(), 9);
    assert_eq!(&trial[..9], &ordinary);
    assert_eq!(trial.len(), 11);
    for (expected, &(kind, id, fields)) in [12, 18].iter().zip(&trial[9..]) {
        assert!(!ordinary.iter().any(|v| (v.0, v.1) == (rpm::RES_LDOA, *expected)));
        assert_eq!((kind, id), (rpm::RES_LDOA, *expected));
        assert_eq!(fields, &[rpm::Kvp::new(rpm::KEY_SWEN, 1)]);
    }
}
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../wcn_wifi/src/firmware.rs"]
mod firmware;
#[path = "../wcn_wifi/src/modem_ram.rs"]
mod modem_ram;
#[path = "../wcn_wifi/src/wlfw.rs"]
mod wlfw;
#[path = "../wcn_wifi/src/ce.rs"]
mod ce;
#[path = "../wcn_wifi/src/htc.rs"]
mod htc;
#[path = "../wcn_wifi/src/startup.rs"]
mod startup;
#[path = "../wcn_wifi/src/jr510.rs"]
mod jr510;
#[path = "../wcn_wifi/src/wmi_htt.rs"]
mod wmi_htt;

use jr510::{
    verify_jr510, GuardError, SlotGrant, APCS_IPC_MIN_SIZE, APCS_IPC_PAGE_BASE, COMPATIBLE,
    KIND_DMA, KIND_MMIO, RPM_MSG_RAM_BASE, RPM_MSG_RAM_SIZE, SLOT_APCS, SLOT_MSA, SLOT_RPM_RAM,
    SLOT_SMEM, SLOT_TCSR, SMEM_BASE, SMEM_SIZE, TCSR_MUTEX_BASE, TCSR_MUTEX_MIN_SIZE,
    WLAN_MSA_BASE, WLAN_MSA_SIZE,
};
use wmi_htt::{
    HttEvent, RadioEvent, WcnRadio, WmiWriter, HTT_T2H_RX_IND, HTT_T2H_VERSION_CONF,
    SCAN_EVENT_COMPLETED, TAG_ARRAY_BYTE, TAG_STRUCT_MGMT_RX_HDR, TAG_STRUCT_READY_EVENT,
    TAG_STRUCT_SCAN_EVENT, WMI_MGMT_RX_EVENTID, WMI_READY_EVENTID, WMI_SCAN_EVENTID,
};

fn jr510_slot(slot: usize) -> SlotGrant {
    match slot {
        SLOT_RPM_RAM => SlotGrant { kind: KIND_MMIO, base: RPM_MSG_RAM_BASE, size: RPM_MSG_RAM_SIZE },
        SLOT_SMEM => SlotGrant { kind: KIND_MMIO, base: SMEM_BASE, size: SMEM_SIZE },
        SLOT_TCSR => SlotGrant { kind: KIND_MMIO, base: TCSR_MUTEX_BASE, size: TCSR_MUTEX_MIN_SIZE },
        SLOT_APCS => SlotGrant { kind: KIND_MMIO, base: APCS_IPC_PAGE_BASE, size: APCS_IPC_MIN_SIZE },
        SLOT_MSA => SlotGrant { kind: KIND_DMA, base: WLAN_MSA_BASE, size: WLAN_MSA_SIZE },
        _ => SlotGrant { kind: 0, base: 0, size: 0 },
    }
}

#[test]
fn jr510_guard_accepts_only_exact_poco_c40_regions() {
    assert_eq!(verify_jr510(COMPATIBLE, jr510_slot), Ok(()));

    // Wrong compatible string refused.
    assert_eq!(verify_jr510("brcm,bcm4329-fmac", jr510_slot), Err(GuardError::BadCompatible));
    assert_eq!(verify_jr510("", jr510_slot), Err(GuardError::BadCompatible));

    // Wrong base on SMEM (e.g. another board/QEMU) refused.
    assert_eq!(
        verify_jr510(COMPATIBLE, |s| {
            let mut g = jr510_slot(s);
            if s == SLOT_SMEM { g.base = 0x4000_0000; }
            g
        }),
        Err(GuardError::WrongBase("smem", 0x4000_0000))
    );

    // Wrong size on RPM message RAM refused.
    assert_eq!(
        verify_jr510(COMPATIBLE, |s| {
            let mut g = jr510_slot(s);
            if s == SLOT_RPM_RAM { g.size = 0x4000; }
            g
        }),
        Err(GuardError::WrongSize("rpm-msg-ram", 0x4000))
    );

    // Missing / wrong kind on APCS IPC refused.
    assert_eq!(
        verify_jr510(COMPATIBLE, |s| {
            let mut g = jr510_slot(s);
            if s == SLOT_APCS { g.kind = 0; }
            g
        }),
        Err(GuardError::WrongKind("apcs-ipc"))
    );
}

fn node_table(smem: usize, ce: bool) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    for (name, base, len) in [
        ("qcom,rpm-msg-ram", RPM_MSG_RAM_BASE, RPM_MSG_RAM_SIZE),
        ("qcom,smem", smem, SMEM_SIZE),
        ("syscon", TCSR_MUTEX_BASE, TCSR_MUTEX_MIN_SIZE),
        ("jlq,jr510-apcs-global", APCS_IPC_PAGE_BASE, APCS_IPC_MIN_SIZE),
        ("mind,jr510-wlan-msa", WLAN_MSA_BASE, WLAN_MSA_SIZE),
    ] {
        assert!(t.add(name.as_bytes(), 0, &[(base as u64, len as u64)], &[]));
    }
    if ce { assert!(t.add(b"qcom,icnss", 0, &[(0x2c80_0000, 0x800000)], &[])); }
    t
}

fn hidden_slot(s: usize) -> (usize, usize, usize) {
    if s == abi::SLOT_DEV0 { return (abi::CAP_KIND_MMIO, 0, 0x800000); }
    let g = jr510_slot(s);
    (g.kind, 0, g.size)
}

#[test]
fn jr510_handoff_uses_real_cap_info_shapes_and_checks_the_independent_table() {
    use jr510::{table_slot, verify_handoff};
    assert!(table_slot((abi::CAP_KIND_MEMORY, abi::CAP_READ as usize, 4096)));
    for invalid in [(2, 3, 4096), (2, 1, 0), (2, 1, usize::MAX), (8, 1, 4096), (2, 1, 0x100000)] {
        assert!(!table_slot(invalid));
    }
    let t = node_table(SMEM_BASE, true);
    let bytes = t.as_bytes();
    let dma = |s| (s == SLOT_MSA).then_some(WLAN_MSA_BASE);
    assert_eq!(verify_handoff(COMPATIBLE, bytes, hidden_slot, dma), Ok(true));
    assert!(verify_handoff("wrong", bytes, hidden_slot, dma).is_err());
    assert!(verify_handoff(COMPATIBLE, bytes, hidden_slot, |_| None).is_err());
    assert!(verify_handoff(COMPATIBLE, bytes, hidden_slot, |_| Some(0xb7000000)).is_err());
    for slot in [SLOT_APCS, SLOT_MSA, SLOT_RPM_RAM, SLOT_SMEM, SLOT_TCSR, abi::SLOT_DEV0] {
        for field in 0..3 {
            let bad = |s| {
                let (k, base, size) = hidden_slot(s);
                if slot != s { return (k, base, size); }
                match field { 0 => (abi::CAP_KIND_MEMORY, base, size), 1 => (k, 1, size), _ => (k, base, size + 4096) }
            };
            assert!(verify_handoff(COMPATIBLE, bytes, bad, dma).is_err());
        }
    }
    let bare = node_table(SMEM_BASE, false);
    assert!(verify_handoff(COMPATIBLE, bare.as_bytes(), hidden_slot, dma).is_err());
    let no_ce = |s| if s == abi::SLOT_DEV0 { (0, 0, 0) } else { hidden_slot(s) };
    assert_eq!(verify_handoff(COMPATIBLE, bare.as_bytes(), no_ce, dma), Ok(false));
}

#[test]
fn jr510_handoff_refuses_malformed_tables_and_aliases_before_mmio() {
    let check = |bytes: &[u8]| jr510::verify_handoff(COMPATIBLE, bytes, hidden_slot, |_| Some(WLAN_MSA_BASE));
    let mut t = node_table(SMEM_BASE, true);
    let mut b = t.as_bytes().to_vec();
    assert!(check(&b[..b.len()-1]).is_err());
    put_word(&mut b, 4, 1);
    assert!(check(&b).is_err());
    assert!(check(node_table(SMEM_BASE + 4096, true).as_bytes()).is_err());
    assert!(check(node_table(0x40000000, true).as_bytes()).is_err());
    t.add(b"jlq,busmon", 0, &[(jr510::APCS_IPC_REG_ADDR as u64, 4)], &[]);
    assert!(check(t.as_bytes()).is_err());
    let mut t = node_table(SMEM_BASE, true);
    t.add(b"qcom,smem", 0, &[(SMEM_BASE as u64, SMEM_SIZE as u64)], &[]);
    assert!(check(t.as_bytes()).is_err());
}

#[test]
fn wmi_ready_scan_beacon_and_htt_ethernet_roundtrip() {
    let mut radio = WcnRadio::new();
    radio.expect_station_address([2, 17, 34, 51, 68, 85]).unwrap();
    let mut buf = [0u8; 512];

    radio.on_wmi_event(&service()).unwrap();
    // 1. WMI_READY_EVENTID delivers radio MAC 02:11:22:33:44:55.
    let mut w = WmiWriter::new(&mut buf, WMI_READY_EVENTID).unwrap();
    let mut ready_body = [0u8; 36];
    abi(&mut ready_body);
    ready_body[24..30].copy_from_slice(&[0x02, 0x11, 0x22, 0x33, 0x44, 0x55]);
    w.tlv(TAG_STRUCT_READY_EVENT, &ready_body).unwrap();
    let len = w.finish();
    radio.on_wmi_event(&buf[..len]).unwrap();
    assert!(radio.ready);
    assert_eq!(radio.mac, 0x0000_0211_2233_4455);

    // 2. Start scan on channels [1, 6, 11].
    let scan_cmd_len = radio.build_start_scan(&[1, 6, 11], 0, &mut buf).unwrap();
    assert!(scan_cmd_len > 24 && radio.scanning);

    // 3. Deliver a Beacon in WMI_MGMT_RX_EVENTID (channel 6 = 2437 MHz, SNR 40 -> -55 dBm, Privacy=1, RSN IE).
    let mut beacon = vec![0u8; 36];
    beacon[0] = 0x80; // Beacon
    beacon[16..22].copy_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]); // BSSID
    beacon[34..36].copy_from_slice(&0x0011u16.to_le_bytes()); // ESS + Privacy
    beacon.extend_from_slice(&[0, 8]); // SSID IE
    beacon.extend_from_slice(b"MIND-NET");
    beacon.extend_from_slice(&[3, 1, 6]); // DS Param ch 6
    beacon.extend_from_slice(&[48, 4, 1, 0, 0x00, 0x0F]); // RSN IE

    let mut w = WmiWriter::new(&mut buf, WMI_MGMT_RX_EVENTID).unwrap();
    let mut rx_hdr = [0u8; 40];
    rx_hdr[0..4].copy_from_slice(&2437u32.to_le_bytes());
    rx_hdr[4..8].copy_from_slice(&40u32.to_le_bytes());
    put_word(&mut rx_hdr, 16, beacon.len() as u32);
    w.tlv(TAG_STRUCT_MGMT_RX_HDR, &rx_hdr).unwrap();
    w.tlv(TAG_ARRAY_BYTE, &beacon).unwrap();
    let len = w.finish();
    radio.on_wmi_event(&buf[..len]).unwrap();

    // 4. Deliver WMI_SCAN_EVENTID (completed).
    let mut w = WmiWriter::new(&mut buf, WMI_SCAN_EVENTID).unwrap();
    let mut done = [0u8; 24];
    put_word(&mut done, 0, SCAN_EVENT_COMPLETED);
    put_word(&mut done, 12, 0xa001);
    put_word(&mut done, 16, 0xa001);
    w.tlv(TAG_STRUCT_SCAN_EVENT, &done).unwrap();
    let len = w.finish();
    radio.on_wmi_event(&buf[..len]).unwrap();

    assert!(!radio.scanning);
    assert_eq!(radio.pop_event(), Some(RadioEvent::ScanDone));
    assert_eq!(radio.heard().len(), 1);
    let bss = radio.heard()[0];
    assert_eq!(bss.bssid, 0x0000_AABB_CCDD_EEFF);
    assert_eq!(&bss.ssid[..bss.ssid_len], b"MIND-NET");
    assert_eq!((bss.channel, bss.signal, bss.privacy), (6, 55, true));
    assert_eq!(&bss.rsn[..bss.rsn_len], &[48, 4, 1, 0, 0x00, 0x0F]);

    // 5. HTT version + TX refused before link up + TX/RX Ethernet frame after link up.
    assert_eq!(radio.on_htt_rx(&[HTT_T2H_VERSION_CONF, 5, 3, 0]).unwrap(), HttEvent::VersionConf { major: 3, minor: 5 });
    assert_eq!(radio.htt_version, (3, 5));
    let eth = [0xFFu8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x02, 0x11, 0x22, 0x33, 0x44, 0x55, 0x08, 0x06, 0x00, 0x01];
    assert_eq!(radio.build_tx_eth(&eth, &mut buf), Err(wmi_htt::Error::NoLink));
    radio.joined_bssid = bss.bssid;
    radio.joined_channel = 6;
    let tx_len = radio.build_tx_eth(&eth, &mut buf).unwrap();
    assert_eq!(tx_len, 12 + eth.len());

    let mut htt_rx = vec![HTT_T2H_RX_IND, 0, 0, 0];
    htt_rx.extend_from_slice(&(eth.len() as u16).to_le_bytes());
    htt_rx.extend_from_slice(&[0, 0]);
    htt_rx.extend_from_slice(&eth);
    assert_eq!(radio.on_htt_rx(&htt_rx).unwrap(), HttEvent::RxFrame { vdev_id: 0, eth: &eth });
    assert_eq!(radio.pending_rx_frames(), 1);
    let mut out_eth = [0u8; 64];
    let n = radio.pop_rx_frame(&mut out_eth).unwrap();
    assert_eq!(&out_eth[..n], &eth);
}

// Same frame sizes and tags as the JR510 CE2 trace, with synthetic contents.
fn put_word(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn abi(buf: &mut [u8]) {
    for (offset, value) in [(0, 0x01000000), (4, 1186), (8, 0x5f414351), (12, 0x4c4d)] {
        put_word(buf, offset, value);
    }
}

fn service() -> [u8; 324] {
    let mut event = [0u8; 324];
    put_word(&mut event, 0, 1);
    put_word(&mut event, 4, (32 << 16) | 128);
    abi(&mut event[12..]);
    put_word(&mut event, 8 + 36, 1);
    put_word(&mut event, 8 + 76, 68);
    put_word(&mut event, 136, (33 << 16) | 40);
    put_word(&mut event, 180, (16 << 16) | 128);
    put_word(&mut event, 312, 18 << 16);
    put_word(&mut event, 316, (16 << 16) | 4);
    event
}

fn ready() -> [u8; 44] {
    let mut event = [0u8; 44];
    put_word(&mut event, 0, 2);
    put_word(&mut event, 4, (35 << 16) | 36);
    abi(&mut event[8..]);
    event[32..38].copy_from_slice(&[2, 17, 34, 51, 68, 85]);
    event
}

#[test]
fn wmi_firmware_events_are_distinct_from_station_readiness() {
    let mut radio = WcnRadio::new();
    radio.expect_station_address([2, 17, 34, 51, 68, 85]).unwrap();
    let mut avail = [0u8; 48];
    put_word(&mut avail, 0, 3);
    put_word(&mut avail, 4, (559 << 16) | 20);
    put_word(&mut avail, 28, (16 << 16) | 16);
    radio.on_wmi_event(&avail).unwrap();
    assert_eq!(radio.available_reports, 1);
    assert!(radio.service.is_none() && !radio.ready);
    assert!(radio.on_wmi_event(&ready()).is_err());
    avail[28] = 20;
    assert!(radio.on_wmi_event(&avail).is_err());
    assert_eq!(radio.available_reports, 1);
    let s = service();
    for n in 4..316 {
        assert!(radio.on_wmi_event(&s[..n]).is_err());
        assert!(radio.service.is_none());
    }
    for offset in [12, 20, 80, 136, 312, 316] {
        let mut bad = s;
        bad[offset] ^= 1;
        assert!(radio.on_wmi_event(&bad).is_err());
        assert!(radio.service.is_none());
    }
    radio.on_wmi_event(&s).unwrap();
    assert!(radio.on_wmi_event(&s).is_err());
    let info = radio.service.unwrap();
    assert_eq!((info.abi_revision, info.rf_chains, info.memory_requests, info.max_scan_channels), (1186, 1, 0, 68));
    assert!(!radio.ready);
    for offset in [8, 12, 32, 40] {
        let mut bad = ready();
        bad[offset] ^= 1;
        assert!(radio.on_wmi_event(&bad).is_err());
        assert!(!radio.ready && radio.mac == 0);
    }
    let mut trailing = ready().to_vec();
    trailing.extend_from_slice(&[1, 0, 32, 0]);
    assert!(radio.on_wmi_event(&trailing).is_err());
    assert!(!radio.ready && radio.mac == 0);
    radio.on_wmi_event(&ready()).unwrap();
    assert!(radio.ready);
    assert_eq!(radio.joined_bssid, 0);
}

#[test]
fn survey_htt_ring_refuses_unaligned_short_or_truncated_dma() {
    use wmi_htt::encode_htt_rx_ring;
    let mut out = [0xaa; 48];
    for base in [0, 1, 0xb7010004, 0xffff0000, u64::MAX] {
        assert!(encode_htt_rx_ring(base, &mut out).is_err());
    }
    assert!(encode_htt_rx_ring(0xb7010000, &mut out[..47]).is_err());
    assert_eq!(encode_htt_rx_ring(0xb7010000, &mut out).unwrap(), 48);
    assert_eq!(out[..4], [2,1,0,0]);
    assert_eq!(out[4..12], 0xb7010000u64.to_le_bytes());
    assert_eq!(out[12..20], 0xb7010400u64.to_le_bytes());
    assert_eq!(out[20..28], [128,0,0,8,255,255,127,0]);
    assert_eq!(out[28..48], [74,0,90,0,27,0,37,0,4,0,26,0,7,0,12,0,1,0,2,0]);
}

#[test]
fn passive_survey_uses_only_one_channel_and_a_valid_station() {
    use wmi_htt::{passive_channels, station_vdev};
    let mut buf = [0xff; 44];
    for ch in [0, 14, 44, 255] {
        assert!(passive_channels(&[ch], &mut buf).is_err());
    }
    assert!(passive_channels(&[8], &mut buf[..43]).is_err());
    assert!(passive_channels(&[], &mut buf).is_err());
    assert!(passive_channels(&[8, 8], &mut [0; 100]).is_err());
    assert_eq!(passive_channels(&[8], &mut buf).unwrap(), 44);
    assert_eq!(&buf[..16], &[3, 48, 0, 0, 4, 0, 79, 0, 1, 0, 0, 0, 28, 0, 18, 0]);
    assert_eq!(&buf[16..20], &[24, 0, 80, 0]);
    assert_eq!(&buf[20..24], &2447u32.to_le_bytes());
    assert_eq!(&buf[20..24], &buf[24..28]);
    assert_eq!(&buf[32..36], &0x281u32.to_le_bytes());
    assert_eq!(buf[36..], [0; 8]);
    let mut buf = [0xff; 56];
    for mac in [[0; 6], [1; 6]] {
        assert_eq!(station_vdev(mac, &mut buf), Err(wmi_htt::Error::InvalidFrame));
    }
    for n in 0..56 {
        assert_eq!(station_vdev([2; 6], &mut buf[..n]), Err(wmi_htt::Error::BufferTooSmall));
    }
    assert_eq!(station_vdev([2; 6], &mut buf).unwrap(), 56);
    assert_eq!(&buf[..8], &[1, 80, 0, 0, 28, 0, 86, 0]);
    assert_eq!(&buf[8..20], &[0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(buf[20..26], [2; 6]);
    assert_eq!(buf[26..28], [0; 2]);
    assert_eq!(buf[28..36], [1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(buf[36..44], [16, 0, 18, 0, 12, 0, 0x9b, 1]);
    assert_eq!(buf[44..], [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
}

#[test]
fn wmi_passive_scan_uses_real_fields_and_only_matching_completions() {
    let mut radio = WcnRadio::new();
    radio.expect_station_address([2, 17, 34, 51, 68, 85]).unwrap();
    let mut buf = [0u8; 512];
    assert!(radio.build_start_scan(&[1], 0, &mut buf).is_err());
    radio.on_wmi_event(&service()).unwrap();
    radio.on_wmi_event(&ready()).unwrap();
    assert!(radio.build_start_scan(&[1], 0, &mut buf[..24]).is_err());
    assert!(radio.build_start_scan(&[1; 65], 0, &mut buf).is_err());
    assert!(radio.build_start_scan(&[0], 0, &mut buf).is_err());
    assert!(!radio.scanning);
    let n = radio.build_start_scan(&[6, 44], 0, &mut buf).unwrap();
    assert_eq!(n, 132);
    assert_eq!(&buf[..8], &[1, 48, 0, 0, 100, 0, 77, 0]);
    assert_eq!(buf[64] & 1, 1);
    assert_eq!(&buf[72..76], &2u32.to_le_bytes());
    assert_eq!(&buf[108..112], &[8, 0, 16, 0]);
    assert_eq!(&buf[112..116], &2437u32.to_le_bytes());
    assert_eq!(&buf[116..120], &5220u32.to_le_bytes());
    assert_eq!(&buf[120..132], &[0, 0, 19, 0, 0, 0, 19, 0, 0, 0, 17, 0]);
    let mut ev = [0u8; 32];
    put_word(&mut ev, 0, 0x3001);
    put_word(&mut ev, 4, (36 << 16) | 24);
    put_word(&mut ev, 8, 2);
    put_word(&mut ev, 20, 0xa001);
    put_word(&mut ev, 24, 0xa000);
    radio.on_wmi_event(&ev).unwrap();
    assert!(radio.scanning && radio.pop_event().is_none());
    put_word(&mut ev, 24, 0xa001);
    radio.on_wmi_event(&ev).unwrap();
    radio.on_wmi_event(&ev).unwrap();
    assert_eq!(radio.pop_event(), Some(RadioEvent::ScanDone));
    assert!(radio.pop_event().is_none());
}

#[test]
fn wmi_init_requires_the_tested_profile_and_no_memory_grants() {
    use wmi_htt::{build_jr510_init, ServiceReady};
    let mut radio = WcnRadio::new();
    radio.expect_station_address([2, 17, 34, 51, 68, 85]).unwrap();
    radio.on_wmi_event(&service()).unwrap();
    let info = radio.service.unwrap();
    let mut buf = [0x55u8; 220];
    for unsupported in [ServiceReady { memory_requests: 1, ..info }, ServiceReady { rf_chains: 2, ..info },
        ServiceReady { abi_revision: 0, ..info }] {
        assert!(build_jr510_init(unsupported, &mut buf).is_err());
        assert_eq!(buf, [0x55; 220]);
    }
    for n in 0..220 {
        assert!(build_jr510_init(info, &mut buf[..n]).is_err());
    }
    assert_eq!(build_jr510_init(info, &mut buf), Ok(220));
    assert_eq!(&buf[..8], &[1, 0, 0, 0, 28, 0, 74, 0]);
    assert_eq!(&buf[12..16], &53u32.to_le_bytes());
    assert_eq!(&buf[32..40], &[0, 0, 0, 0, 176, 0, 75, 0]);
    assert_eq!(&buf[216..], &[0, 0, 18, 0]);
    assert!(!radio.ready);
}

#[test]
fn wmi_ready_must_match_the_dms_address_before_link_setup() {
    let mut radio = WcnRadio::new();
    radio.on_wmi_event(&service()).unwrap();
    assert!(radio.on_wmi_event(&ready()).is_err());
    assert!(radio.expect_station_address([0; 6]).is_err());
    assert!(radio.expect_station_address([1; 6]).is_err());
    radio.expect_station_address([2, 17, 34, 51, 68, 85]).unwrap();
    assert!(radio.expect_station_address([2; 6]).is_err());
    let mut mismatch = ready();
    mismatch[37] ^= 1;
    assert!(radio.on_wmi_event(&mismatch).is_err());
    assert!(!radio.ready && radio.mac == 0 && radio.joined_bssid == 0);
    radio.on_wmi_event(&ready()).unwrap();
    assert!(radio.ready && radio.joined_bssid == 0);
}

use startup::{Pool, Startup, State, Error as CeError};
use ce::{ce_base, CeBus, REG_SR_BA_LO, REG_SR_SIZE, REG_DR_BA_LO, REG_DR_SIZE,
    REG_SR_WR_INDEX, REG_DR_WR_INDEX, REG_CURRENT_SRRI, REG_CURRENT_DRRI};

#[derive(Clone)]
struct Bank(std::collections::BTreeMap<usize, u32>);

impl CeBus for Bank {
    fn read32(&self, reg: usize) -> u32 { self.0.get(&reg).copied().unwrap_or(0) }
    fn write32(&mut self, reg: usize, val: u32) { self.0.insert(reg, val); }
}

fn storage_cap(s: usize) -> (usize, usize, usize) {
    match s {
        modem_ram::SNAPSHOT => (abi::CAP_KIND_MEMORY, abi::CAP_READ as usize, 2 * rmtfs::BYTES),
        modem_ram::TRANSFER => (KIND_DMA, 0, rmtfs::BYTES),
        abi::SLOT_MEM => (KIND_DMA, 0, startup::SURVEY_POOL_SIZE),
        _ => (0, 0, 0),
    }
}

#[test]
fn jr510_storage_guards_require_the_two_distinct_grants() {
    use modem_ram::{check, Error, SNAPSHOT, TRANSFER};
    let t = node_table(SMEM_BASE, true);
    let dma = |s| Some(if s == TRANSFER { 0xb4000000 } else { 0xb6000000 });
    let none = |_| (0, 0, 0);
    assert_eq!(check(t.as_bytes(), false, none, dma), Ok(None));
    assert_eq!(check(t.as_bytes(), true, none, dma), Err(Error::Missing));
    assert_eq!(check(t.as_bytes(), true, storage_cap, dma), Ok(Some(0xb4000000)));
    for slot in [SNAPSHOT, TRANSFER, abi::SLOT_MEM] {
        for field in 0..4 {
            let bad = |s| {
                let (kind, rights, size) = storage_cap(s);
                if s != slot { return (kind, rights, size); }
                match field {
                    0 => (0, 0, 0),
                    1 => (KIND_MMIO, rights, size),
                    2 => (kind, rights | abi::CAP_WRITE as usize, size),
                    _ => (kind, rights, size - 4096),
                }
            };
            assert!(check(t.as_bytes(), true, bad, dma).is_err());
        }
    }
}

#[test]
fn jr510_storage_dma_excludes_reservations_guard_pages_and_ce() {
    use modem_ram::{check, Error, TRANSFER};
    let mut t = node_table(SMEM_BASE, true);
    for slot in [TRANSFER, abi::SLOT_MEM] {
        for bad in [None, Some(0), Some(0xb4000008), Some(WLAN_MSA_BASE), Some(SMEM_BASE),
                    Some(0xe0000000), Some(0xfffff000), Some(usize::MAX)] {
            let dma = |s| if s == slot { bad } else { Some(0xb6000000) };
            assert!(check(t.as_bytes(), true, storage_cap, dma).is_err());
        }
    }
    let base = 0xb4000000;
    for ce in [base - startup::SURVEY_POOL_SIZE, base, base + rmtfs::BYTES] {
        let dma = |s| Some(if s == TRANSFER { base } else { ce });
        assert_eq!(check(t.as_bytes(), true, storage_cap, dma), Err(Error::Overlap));
    }
    let dma = |s| Some(if s == TRANSFER { base } else { base + rmtfs::BYTES + 4096 });
    assert!(check(t.as_bytes(), true, storage_cap, dma).is_ok());
    assert_eq!(check(&[], true, storage_cap, dma), Err(Error::Table));
    assert!(t.add(b"overlap", 0, &[(base as u64 - 4096, 4096)], &[]));
    assert_eq!(check(t.as_bytes(), true, storage_cap, dma), Err(Error::Overlap));
}

#[test]
fn jr510_modem_window_preserves_both_ends_of_the_device_transfer() {
    use rmtfs::Window;
    let mut transfer = modem_ram::Transfer(Memory(0xb4000000, vec![0; rmtfs::BYTES / 4]));
    let mut bytes = [0; 512];
    for (i, byte) in bytes.iter_mut().enumerate() { *byte = i as u8; }
    for offset in [0, rmtfs::BYTES - bytes.len()] {
        transfer.write(offset, &bytes);
        assert_eq!(transfer.0.load(offset), 0x03020100);
        let mut result = [0; 512];
        transfer.read(offset, &mut result);
        assert_eq!(result, bytes);
    }
    assert_eq!(transfer.0.load(512), 0);
}

struct Memory(u64, Vec<u32>);
impl Pool for Memory {
    fn base(&self) -> u64 { self.0 }
    fn len(&self) -> usize { self.1.len() * 4 }
    fn load(&self, at: usize) -> u32 { assert_eq!(at % 4, 0); self.1[at / 4] }
    fn store(&mut self, at: usize, val: u32) { assert_eq!(at % 4, 0); self.1[at / 4] = val; }
    fn barrier(&self) {}
}

const STATION: [u8; 6] = [2, 17, 34, 51, 68, 85];

fn fresh() -> (Startup, Bank, Memory) {
    let mut io = Bank(Default::default());
    for p in [0, 3] {
        io.write32(ce_base(p) + REG_DR_BA_LO, 0x88701000 + p as u32 * 4096);
        io.write32(ce_base(p) + REG_DR_SIZE, 32);
        io.write32(ce_base(p) + REG_DR_WR_INDEX, 1);
    }
    io.write32(ce_base(2) + REG_SR_BA_LO, 0x88708000);
    io.write32(ce_base(2) + REG_SR_SIZE, 64);
    io.write32(ce_base(2) + REG_SR_WR_INDEX, 1);
    (Startup::new(), io, Memory(0xb7000000, vec![0xa5a5a5a5; startup::POOL_SIZE / 4]))
}

fn receive(s: &mut Startup, io: &mut Bank, m: &mut Memory, pkt: &[u8]) -> State {
    let n = io.read32(ce_base(2) + REG_DR_WR_INDEX);
    let slot = io.read32(ce_base(2) + REG_CURRENT_DRRI);
    assert_eq!(n, (slot + 1) % 64);
    let desc = 16 * slot as usize;
    let data = m.load(desc) as usize - m.base() as usize;
    let logical = *io.0.entry(usize::MAX).or_insert(0);
    assert_eq!(logical % 64, slot);
    assert_eq!(data, 8192 + 2048 * (logical as usize % 12));
    io.0.insert(usize::MAX, logical + 1);
    for (i, word) in pkt.chunks_exact(4).enumerate() {
        m.store(data + i * 4, u32::from_le_bytes(word.try_into().unwrap()));
    }
    m.store(desc + 8, pkt.len() as u32);
    io.write32(ce_base(2) + REG_CURRENT_DRRI, n);
    s.poll(io, m, 10)
}

fn transmitted(s: &mut Startup, io: &mut Bank, m: &mut Memory, pipe: usize) -> Vec<u8> {
    let n = io.read32(ce_base(pipe) + REG_SR_WR_INDEX);
    assert_eq!(n, 1 + io.read32(ce_base(pipe) + REG_CURRENT_SRRI));
    let ring = io.read32(ce_base(pipe) + REG_SR_BA_LO) as usize - m.base() as usize;
    let desc = ring + 16 * (n as usize - 1);
    let data = m.load(desc) as usize - m.base() as usize;
    assert_eq!(data, if pipe == 3 { 40960 + 2048 * ((n as usize - 1) % 4) } else { 32768 + 2048 * (n as usize - 1) });
    let len = m.load(desc + 8) as usize;
    let frame = (0..len / 4).flat_map(|i| m.load(data + i * 4).to_le_bytes()).collect();
    io.write32(ce_base(pipe) + REG_CURRENT_SRRI, n);
    assert_eq!(s.poll(io, m, 10), State::Running);
    frame
}

fn htc_packet(ep: u8, payload: &[u8]) -> Vec<u8> {
    let mut pkt = vec![ep, 0, 0, 0, 0, 0, 0, 0];
    pkt[2..4].copy_from_slice(&(payload.len() as u16).to_le_bytes());
    pkt.extend_from_slice(payload);
    pkt
}

fn initial_frames() -> Vec<Vec<u8>> {
    vec![
        htc_packet(0, &[1, 0, 2, 0, 136, 8, 22, 0, 0, 0, 0, 0]),
        htc_packet(0, &[3, 0, 0, 1, 0, 1, 248, 7, 0, 0, 0, 0]),
        htc_packet(0, &[3, 0, 0, 3, 0, 2, 208, 7, 0, 0, 0, 0]),
        htc_packet(1, &service()),
    ]
}

#[test]
fn startup_requires_fresh_rings_and_a_private_32_bit_pool() {
    for (addr, len) in [(0, 65536), (0x80000001, 65536), (0xb7000000, 65532),
                         (0xffff1000, 65536), (0x886ff000, 65536), (0x888ff000, 65536)] {
        let (mut s, mut io, mut m) = fresh();
        let before = io.clone();
        m.0 = addr;
        m.1.truncate(len / 4);
        assert_eq!(s.start(&mut io, &mut m, STATION, 0), Err(CeError::Pool));
        assert_eq!(io.0, before.0);
        assert_eq!(m.load(0), 0xa5a5a5a5);
    }
    for (p, reg, val) in [(0, REG_DR_SIZE, 31), (0, REG_DR_BA_LO, 0x888fff00),
                          (2, REG_DR_SIZE, 64), (2, REG_SR_WR_INDEX, 0), (2, REG_CURRENT_DRRI, 1)] {
        let (mut s, mut io, mut m) = fresh();
        io.write32(ce_base(p) + reg, val);
        let before = io.clone();
        assert!(s.start(&mut io, &mut m, STATION, 0).is_err());
        assert_eq!(io.0, before.0);
        assert_eq!(m.load(0), 0xa5a5a5a5);
    }
}

#[test]
fn startup_stops_on_bad_descriptor_index_or_deadline_and_never_reuses_dma() {
    for (off, val, done, expected) in [(0, 1, 1, CeError::Descriptor), (4, 1, 1, CeError::Descriptor),
        (8, 2049, 1, CeError::Descriptor), (8, 8, 2, CeError::Index), (8, 0, 0, CeError::Timeout)] {
        let (mut s, mut io, mut m) = fresh();
        s.start(&mut io, &mut m, STATION, 0).unwrap();
        m.store(8, 16);
        m.store(off, val);
        io.write32(ce_base(2) + REG_CURRENT_DRRI, done);
        let before = io.clone();
        let now = if done == 0 { 1000 } else { 10 };
        assert_eq!(s.poll(&mut io, &mut m, now), State::Failed(expected));
        assert_eq!(s.poll(&mut io, &mut m, now + 1), State::Failed(expected));
        assert_eq!(s.start(&mut io, &mut m, STATION, now), Err(CeError::Busy));
        assert_eq!(io.0, before.0);
    }
}

#[test]
fn startup_connects_control_then_posts_wmi_init_and_requires_the_station_address() {
    for case in 0..4 {
        let (mut s, mut io, mut m) = fresh();
        s.start(&mut io, &mut m, STATION, 0).unwrap();
        assert_eq!(io.read32(ce_base(2) + REG_DR_BA_LO), 0xb7000000);
        for (i, packet) in initial_frames().iter().enumerate() {
            if i == 3 && case == 2 { io.write32(ce_base(3) + REG_SR_SIZE, 32); }
            let result = receive(&mut s, &mut io, &mut m, packet);
            if i == 3 && case == 2 {
                assert_eq!(result, State::Failed(CeError::Busy));
                assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 0);
                break;
            }
            assert_eq!(result, State::Running);
            let tx = transmitted(&mut s, &mut io, &mut m, if i == 3 { 3 } else { 0 });
            if i < 3 {
                assert_eq!(tx[5] as usize, i);
                assert_eq!(tx[8], [2, 2, 5][i]);
            } else {
                assert_eq!(tx.len(), 228);
                assert_eq!((tx[0], tx[8], tx[14]), (1, 1, 74));
            }
        }
        if case == 2 { continue; }
        let mut intermediate = vec![0; 80 + 4];
        put_word(&mut intermediate, 0, 0x4009);
        put_word(&mut intermediate, 4, (428 << 16) | 76);
        if case == 3 {
            intermediate[6] ^= 1;
            assert_eq!(receive(&mut s, &mut io, &mut m, &htc_packet(1, &intermediate)), State::Failed(CeError::Protocol));
            continue;
        }
        assert_eq!(receive(&mut s, &mut io, &mut m, &htc_packet(1, &intermediate)), State::Running);
        assert!(!s.radio.ready);
        let mut report = ready();
        if case == 1 { report[37] ^= 1; }
        let expected = if case == 1 { State::Failed(CeError::Protocol) } else { State::Ready };
        assert_eq!(receive(&mut s, &mut io, &mut m, &htc_packet(1, &report)), expected);
        assert_eq!(s.radio.ready, case == 0);
        assert_eq!(s.radio.joined_bssid, 0);
    }
}

fn survey_ready() -> (Startup, Bank, Memory) {
    let (mut s, mut io, mut m) = fresh();
    m.1.resize(startup::SURVEY_POOL_SIZE / 4, 0xa5a5a5a5);
    io.write32(ce_base(1) + REG_SR_BA_LO, 0x88710000);
    io.write32(ce_base(1) + REG_SR_SIZE, 32);
    io.write32(ce_base(4) + REG_DR_BA_LO, 0x88711000);
    io.write32(ce_base(4) + REG_DR_SIZE, 256);
    io.write32(ce_base(4) + REG_DR_WR_INDEX, 1);
    assert_eq!(s.survey(&mut io, &mut m, 0), Err(CeError::Busy));
    s.start(&mut io, &mut m, STATION, 0).unwrap();
    for (i, pkt) in initial_frames().iter().enumerate() {
        assert_eq!(receive(&mut s, &mut io, &mut m, pkt), State::Running);
        transmitted(&mut s, &mut io, &mut m, if i == 3 { 3 } else { 0 });
    }
    assert_eq!(receive(&mut s, &mut io, &mut m, &htc_packet(1, &ready())), State::Ready);
    let index = io.read32(ce_base(2) + REG_DR_WR_INDEX);
    assert_eq!(s.poll(&mut io, &mut m, 10001), State::Ready);
    assert_eq!(io.read32(ce_base(2) + REG_DR_WR_INDEX), index);
    (s, io, m)
}

fn htt_response(s: &mut Startup, io: &mut Bank, m: &mut Memory, version: u32) -> State {
    assert_eq!(io.read32(ce_base(1) + REG_DR_WR_INDEX), 1);
    assert_eq!(io.read32(ce_base(4) + REG_SR_WR_INDEX), 1);
    assert_eq!(m.load(2048 + 8), 12);
    assert_eq!(m.load(51200), 0x00040002);
    assert_eq!(m.load(51208), 0);
    io.write32(ce_base(4) + REG_CURRENT_SRRI, 1);
    assert_eq!(s.poll(io, m, 10), State::Running);
    m.store(1024 + 8, 12);
    m.store(49152, 0x00040002);
    m.store(49160, version);
    io.write32(ce_base(1) + REG_CURRENT_DRRI, 1);
    s.poll(io, m, 10)
}

#[test]
fn htt_rejects_a_short_grant_busy_device_and_unknown_version_before_the_ring() {
    let (mut s, mut io, mut m) = survey_ready();
    m.1.truncate(startup::POOL_SIZE / 4);
    assert_eq!(s.survey(&mut io, &mut m, 10), Err(CeError::Pool));
    assert_eq!(io.read32(ce_base(1) + REG_DR_WR_INDEX), 0);
    let (mut s, mut io, mut m) = survey_ready();
    io.write32(ce_base(4) + REG_SR_SIZE, 2);
    assert_eq!(s.survey(&mut io, &mut m, 10), Err(CeError::Busy));
    assert_eq!(io.read32(ce_base(1) + REG_DR_WR_INDEX), 0);
    let (mut s, mut io, mut m) = survey_ready();
    s.survey(&mut io, &mut m, 10).unwrap();
    assert_eq!(htt_response(&mut s, &mut io, &mut m, 0x036c00), State::Failed(CeError::Protocol));
    assert_eq!(m.load(65536), 0);
    assert_eq!(io.read32(ce_base(4) + REG_SR_WR_INDEX), 1);
}

fn survey_control() -> (Startup, Bank, Memory) {
    let (mut s, mut io, mut m) = survey_ready();
    s.survey(&mut io, &mut m, 10).unwrap();
    assert_eq!(htt_response(&mut s, &mut io, &mut m, 0x036d00), State::Running);
    assert_eq!(s.radio.htt_version, (3,109));
    assert_eq!(io.read32(ce_base(4) + REG_SR_WR_INDEX), 2);
    assert_eq!(m.load(65536), 127);
    for i in 0..127 {
        assert_eq!(m.load(66560 + i*8), 0xb7011000 + i as u32*2048);
        assert_eq!(m.load(66564 + i*8), 0);
    }
    assert_eq!(m.load(66560 + 127*8), 0);
    let msg = (m.load(2064) as u64 - m.base()) as usize;
    assert_eq!(m.load(2064 + 8), 56);
    assert_eq!(m.load(msg + 8), 258);
    assert_eq!(m.load(msg + 12), 0xb7010000);
    io.write32(ce_base(4) + REG_CURRENT_SRRI, 2);
    assert_eq!(s.poll(&mut io, &mut m, 10), State::Running);
    assert_eq!(s.survey(&mut io, &mut m, 10), Err(CeError::Busy));
    (s, io, m)
}

const EP0_CREDIT: [u8; 16] = [0, 2, 8, 0, 8, 0, 0, 0, 1, 4, 0, 0, 1, 1, 0, 0];

fn survey_scan_event(kind: u32, freq: u32) -> Vec<u8> {
    let mut raw = [0u8; 32];
    for (i, word) in [0x3001, (36 << 16) | 24, kind, 0, freq, 0xa001, 0xa001, 0].iter().enumerate() {
        put_word(&mut raw, i*4, *word);
    }
    htc_packet(1, &raw)
}

fn begin_survey() -> (Startup, Bank, Memory) {
    let (mut s, mut io, mut m) = survey_control();
    let mut notice = [0u8; 16];
    put_word(&mut notice, 0, 0x401f);
    put_word(&mut notice, 4, (792 << 16) | 8);
    assert_eq!(receive(&mut s, &mut io, &mut m, &htc_packet(1, &notice)), State::Running);
    assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 1);
    for (i, (id, len)) in [(0x3003u32, 136), (0x5001, 64), (0x3001, 156)].into_iter().enumerate() {
        assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
        let frame = transmitted(&mut s, &mut io, &mut m, 3);
        assert_eq!(frame.len(), len);
        assert_eq!(frame[5] as usize, i+1);
        assert_eq!(frame[8..12], id.to_le_bytes());
        if i == 1 {
            assert_eq!(frame[28..34], STATION);
            assert_eq!(frame[36..44], [1, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(frame[44..52], [16, 0, 18, 0, 12, 0, 0x9b, 1]);
            assert_eq!(frame[52..], [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        }
        if i == 2 {
            assert_eq!(frame[72], 0x31);
            assert_eq!(frame[80], 4);
            assert_eq!(frame[84], 1);
            assert_eq!(frame[120..136], [108,9,0,0,133,9,0,0,143,9,0,0,158,9,0,0]);
            assert_eq!(frame[136..144], [0,0,19,0,8,0,19,0]);
            assert_eq!(frame[144..152], [255,255,255,255,255,255,0,0]);
        }
    }
    assert!(s.radio.scanning);
    (s, io, m)
}

#[test]
fn survey_tracks_ep0_credits_dwell_and_controlled_payload_reuse() {
    let (mut s, mut io, mut m) = begin_survey();
    assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(1, 0)), State::Running);
    assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
    for freq in [2412, 2437, 2447, 2462] {
        assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(8, freq)), State::Running);
        let mut info = [0; 32];
        put_word(&mut info, 0, 0x4002);
        put_word(&mut info, 4, (38 << 16) | 24);
        assert_eq!(receive(&mut s, &mut io, &mut m, &htc_packet(1, &info)), State::Running);
    }
    assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(2, 0)), State::SurveyDone);
    assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));
    assert_eq!(s.radio.joined_bssid, 0);
    assert!(s.radio.heard().is_empty());
    assert_eq!(s.survey(&mut io, &mut m, 11), Err(CeError::Busy));
}

fn test_beacon(channel: u32, counter: u8) -> Vec<u8> {
    let mut frame = [0u8; 44];
    frame[0] = 0x80;
    frame[16] = 2;
    frame[21] = counter;
    frame[36..].copy_from_slice(&[0, 3, b'l', b'a', b'b', 3, 1, channel as u8]);
    let mut header = [0u8; 40];
    put_word(&mut header, 0, channel);
    put_word(&mut header, 4, 42);
    put_word(&mut header, 16, frame.len() as u32);
    let mut msg = [0; 128];
    let mut w = WmiWriter::new(&mut msg, WMI_MGMT_RX_EVENTID).unwrap();
    w.tlv(TAG_STRUCT_MGMT_RX_HDR, &header).unwrap().tlv(TAG_ARRAY_BYTE, &frame).unwrap();
    let len = w.finish();
    htc_packet(1, &msg[..len])
}

#[test]
fn survey_reuses_only_completed_ce2_slots_and_keeps_unique_networks_across_wrap() {
    let (mut s, mut io, mut m) = begin_survey();
    assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(1, 0)), State::Running);
    let mut logical = io.read32(ce_base(2) + REG_CURRENT_DRRI) as usize;
    for channel in [1, 6, 8, 11] {
        let freq = 2407 + 5 * channel;
        assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(8, freq)), State::Running);
        logical += 1;
        for _ in 0..42 {
            let slot = logical % 64;
            assert_eq!(m.load(slot * 16), m.base() as u32 + 8192 + (logical % 12) as u32 * 2048);
            assert_eq!(receive(&mut s, &mut io, &mut m, &test_beacon(channel, channel as u8)), State::Running);
            logical += 1;
        }
    }
    assert!(logical > 128);
    assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(2, 0)), State::SurveyDone);
    assert_eq!(s.radio.heard().len(), 4);
    assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));
    assert_eq!(s.radio.joined_bssid, 0);
}

#[test]
fn failed_survey_discards_partial_results_and_never_reports_a_late_completion() {
    for error in [CeError::Protocol, CeError::Timeout] {
        let (mut s, mut io, mut m) = begin_survey();
        for pkt in [survey_scan_event(1, 0), survey_scan_event(8, 2412), test_beacon(1, 1)] {
            assert_eq!(receive(&mut s, &mut io, &mut m, &pkt), State::Running);
        }
        assert_eq!(s.radio.heard().len(), 1);
        let completion = survey_scan_event(2, 0);
        let state = if error == CeError::Timeout {
            s.poll(&mut io, &mut m, 10011)
        } else {
            receive(&mut s, &mut io, &mut m, &completion)
        };
        assert_eq!(state, State::Failed(error));
        assert!(!s.radio.scanning && !s.radio.ready);
        assert!(s.radio.heard().is_empty());
        s.radio.expire_scan(10012);
        s.radio.on_wmi_event(&completion[8..]).unwrap();
        assert_eq!(s.poll(&mut io, &mut m, 10013), state);
        assert!(s.radio.pop_event().is_none());
        assert_eq!(s.radio.build_start_scan(&[1], 10014, &mut [0; 512]), Err(wmi_htt::Error::NoLink));
    }
}

#[test]
fn survey_stops_at_the_logical_limit_across_multiple_wraps() {
    let (mut s, mut io, mut m) = begin_survey();
    assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(1, 0)), State::Running);
    assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(8, 2412)), State::Running);
    let first = io.read32(ce_base(2) + REG_CURRENT_DRRI);
    for i in first..256 {
        let state = receive(&mut s, &mut io, &mut m, &test_beacon(1, 1));
        assert_eq!(state, if i == 255 { State::Failed(CeError::Limit) } else { State::Running });
    }
    assert_eq!(io.read32(ce_base(2) + REG_DR_WR_INDEX), 0);
    assert!(!s.radio.ready && !s.radio.scanning && s.radio.heard().is_empty());
    s.radio.expire_scan(10011);
    assert!(s.radio.pop_event().is_none());
}

#[test]
fn survey_refuses_wrong_credit_early_completion_wrong_dwell_and_timeout() {
    for i in [12, 13] {
        let (mut s, mut io, mut m) = survey_control();
        let mut invalid = EP0_CREDIT;
        invalid[i] = 2;
        assert_eq!(receive(&mut s, &mut io, &mut m, &invalid), State::Failed(CeError::Protocol));
        assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 1);
    }
    for bad in [survey_scan_event(2, 0), survey_scan_event(8, 5180), survey_scan_event(1, 0)] {
        let (mut s, mut io, mut m) = begin_survey();
        assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(1, 0)), State::Running);
        assert_eq!(receive(&mut s, &mut io, &mut m, &bad), State::Failed(CeError::Protocol));
        assert!(s.radio.pop_event().is_none());
    }
    let (mut s, mut io, mut m) = begin_survey();
    assert_eq!(s.poll(&mut io, &mut m, 1010), State::Failed(CeError::Timeout));
    assert_eq!(s.poll(&mut io, &mut m, 1011), State::Failed(CeError::Timeout));
}

fn test_radio() -> WcnRadio {
    let mut r = WcnRadio::new();
    r.expect_station_address([2, 17, 34, 51, 68, 85]).unwrap();
    r.on_wmi_event(&service()).unwrap();
    r.on_wmi_event(&ready()).unwrap();
    r
}

#[test]
fn scan_deadline_wraps_and_late_events_cannot_end_a_new_scan() {
    let mut r = test_radio();
    let mut buf = [0u8; 512];
    assert!(r.build_start_scan(&[6, 6], 0, &mut buf).is_err());
    let start = usize::MAX - 500;
    r.build_start_scan(&[6], start, &mut buf).unwrap();
    assert_eq!(&buf[56..60], &10000u32.to_le_bytes());
    r.expire_scan(start.wrapping_add(9999));
    assert!(r.scanning && r.pop_event().is_none());
    r.expire_scan(start.wrapping_add(10000));
    r.expire_scan(start.wrapping_add(10001));
    assert!(!r.scanning);
    assert_eq!(r.build_start_scan(&[44], 20000, &mut buf), Err(wmi_htt::Error::QueueFull));
    assert_eq!(r.pop_event(), Some(RadioEvent::ScanDone));
    assert!(r.pop_event().is_none());
    r.build_start_scan(&[44], 20000, &mut buf).unwrap();
    let mut ev = [0u8; 32];
    put_word(&mut ev, 0, WMI_SCAN_EVENTID);
    put_word(&mut ev, 4, (u32::from(TAG_STRUCT_SCAN_EVENT) << 16) | 24);
    put_word(&mut ev, 8, SCAN_EVENT_COMPLETED);
    put_word(&mut ev, 20, 0xa001);
    put_word(&mut ev, 24, 0xa001);
    r.on_wmi_event(&ev).unwrap();
    assert!(r.scanning && r.pop_event().is_none());
    put_word(&mut ev, 24, 0xa002);
    r.on_wmi_event(&ev).unwrap();
    assert_eq!(r.pop_event(), Some(RadioEvent::ScanDone));
}

#[test]
fn scan_results_require_matching_requested_channels_and_complete_elements() {
    let mut r = test_radio();
    let mut buf = [0u8; 512];
    r.build_start_scan(&[6, 44, 149], 0, &mut buf).unwrap();
    let beacon = |ch: u32, snr: u32, extra: &[u8]| {
        let mut buf = [0u8; 256];
        let mut hdr = [0u8; 40];
        let mut frame = vec![0u8; 36];
        frame[0] = 0x80;
        frame[16] = 2;
        frame.extend_from_slice(&[0, 1, b'x']);
        frame.extend_from_slice(extra);
        put_word(&mut hdr, 0, ch);
        put_word(&mut hdr, 4, snr);
        put_word(&mut hdr, 16, frame.len() as u32);
        let mut w = WmiWriter::new(&mut buf, WMI_MGMT_RX_EVENTID).unwrap();
        w.tlv(TAG_STRUCT_MGMT_RX_HDR, &hdr).unwrap().tlv(TAG_ARRAY_BYTE, &frame).unwrap();
        let n = w.finish();
        buf[..n].to_vec()
    };
    for freq in [2438, 5221, 5030, 5896] {
        assert!(r.on_wmi_event(&beacon(freq, 40, &[])).is_err());
    }
    r.on_wmi_event(&beacon(1, 40, &[])).unwrap();
    for ie in [&[3, 1, 1][..], &[48, 8, 1], &[0, 1, b'y'], &[48], &[3, 0], &[48, 1, 0, 48, 1, 0]] {
        r.on_wmi_event(&beacon(2437, 40, ie)).unwrap();
    }
    assert!(r.heard().is_empty());
    r.on_wmi_event(&beacon(2437, 40, &[3, 1, 6])).unwrap();
    r.on_wmi_event(&beacon(44, 95, &[])).unwrap();
    assert_eq!(r.heard().len(), 1);
    assert_eq!((r.heard()[0].channel, r.heard()[0].signal), (6, 55));
    r.on_wmi_event(&beacon(5745, 60, &[])).unwrap();
    assert_eq!((r.heard()[0].channel, r.heard()[0].signal), (149, 35));
    r.expire_scan(10000);
    r.on_wmi_event(&beacon(6, 80, &[])).unwrap();
    assert_eq!(r.heard()[0].channel, 149);
}

#[test]
fn short_receiver_does_not_consume_or_truncate_ethernet() {
    let mut r = test_radio();
    let mut packet = [0x5au8; 22];
    packet[..8].copy_from_slice(&[HTT_T2H_RX_IND, 0, 0, 0, 14, 0, 0, 0]);
    r.on_htt_rx(&packet).unwrap();
    let mut small = [0; 13];
    assert_eq!(r.pop_rx_frame(&mut small), None);
    assert_eq!(small, [0; 13]);
    assert_eq!(r.pending_rx_frames(), 1);
    let mut whole = [0; 14];
    assert_eq!(r.pop_rx_frame(&mut whole), Some(14));
    assert_eq!(whole, [0x5a; 14]);
    assert_eq!(r.pending_rx_frames(), 0);
}

#[test]
fn live_input_is_exactly_two_pinned_files_and_zero_padding() {
    use firmware::{staged, Error, Store, BOARD, BYTES, DSP, STAGED};
    let mut input = vec![0; STAGED];
    let mut out = vec![0; BYTES];
    assert_eq!(staged(&input[1..], DSP, &mut out), Err(Error::Size));
    assert_eq!(staged(&input, "private", &mut out), Err(Error::Open));
    assert_eq!(staged(&input, BOARD, &mut out), Err(Error::Size));
    input[BYTES - 1] = 77;
    let mut board = vec![0; 26328];
    staged(&input, BOARD, &mut board).unwrap();
    assert_eq!(board.last(), Some(&77));
    input[BYTES] = 1;
    assert_eq!(staged(&input, BOARD, &mut board), Err(Error::Size));
    input[BYTES] = 0;
    assert_eq!(Store::load(&mut out, |p, b| staged(&input, p, b)).err(), Some((DSP, Error::Digest)));
}

fn scan_round(kind: u32, mhz: u32, round: u32) -> Vec<u8> {
    let mut packet = survey_scan_event(kind, mhz);
    put_word(&mut packet, 32, 0xa001 + round);
    packet
}

fn finish_round(s: &mut Startup, io: &mut Bank, m: &mut Memory, round: u32, credit: bool) {
    assert_eq!(receive(s, io, m, &scan_round(1, 0, round)), State::Running);
    if credit { assert_eq!(receive(s, io, m, &EP0_CREDIT), State::Running); }
    for freq in [2412, 2437, 2447, 2462] {
        assert_eq!(receive(s, io, m, &scan_round(8, freq, round)), State::Running);
        if freq == 2412 {
            for _ in 0..90 {
                assert_eq!(receive(s, io, m, &test_beacon(1, 1 + round as u8)), State::Running);
            }
        }
    }
    if round != 0 {
        assert_eq!(receive(s, io, m, &scan_round(2, 0, round - 1)), State::Running);
        assert_eq!(s.radio.pop_event(), None);
    }
    assert_eq!(receive(s, io, m, &scan_round(2, 0, round)), State::SurveyDone);
    assert_eq!(s.radio.heard().len(), 1);
    assert_eq!(s.radio.heard()[0].bssid & 255, u64::from(round + 1));
}

#[test]
fn repeated_scans_reuse_the_station_and_preserve_the_htt_inbox() {
    let (mut s, mut io, mut m) = begin_survey();
    let htt = m.1[49152 / 4..].to_vec();
    for round in 0..3 {
        if round != 0 {
            s.rescan(&mut io, &mut m, 10).unwrap();
            if round == 2 {
                assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 5);
                assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
            }
            assert_eq!(s.rescan(&mut io, &mut m, 10), Err(CeError::Busy));
            let f = transmitted(&mut s, &mut io, &mut m, 3);
            assert_eq!(f[5], 3 + round as u8);
            assert_eq!(f[8..12], 0x3001u32.to_le_bytes());
            assert_eq!(f[16..20], (0xa001u32 + round).to_le_bytes());
            assert_eq!(f[20..24], 0xa001u32.to_le_bytes());
            assert!(s.radio.heard().is_empty());
        }
        finish_round(&mut s, &mut io, &mut m, round, round != 1);
        assert_eq!(s.rescan(&mut io, &mut m, 10), Err(CeError::Busy));
        assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));
        assert_eq!(s.radio.joined_bssid, 0);
        assert_eq!(io.read32(ce_base(4) + REG_SR_WR_INDEX), 2);
        assert_eq!(&m.1[49152 / 4..], &htt);
    }
    assert_eq!(s.rescan(&mut io, &mut m, 10), Err(CeError::Limit));
    assert_eq!(s.state, State::SurveyDone);
}

#[test]
fn rescan_needs_fresh_credit_and_rejects_an_unissued_scan_id() {
    for credit in [false, true] {
        let (mut s, mut io, mut m) = begin_survey();
        finish_round(&mut s, &mut io, &mut m, 0, credit);
        assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));
        s.rescan(&mut io, &mut m, 10).unwrap();
        if credit {
            transmitted(&mut s, &mut io, &mut m, 3);
            assert_eq!(receive(&mut s, &mut io, &mut m, &scan_round(1, 0, 2)), State::Failed(CeError::Protocol));
        } else {
            assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 4);
            assert_eq!(s.poll(&mut io, &mut m, 1010), State::Failed(CeError::Timeout));
        }
        assert!(s.radio.heard().is_empty());
        assert_eq!(s.radio.pop_event(), None);
        assert_eq!(s.rescan(&mut io, &mut m, 10), Err(CeError::Busy));
    }
}

#[test]
fn damaged_management_frames_do_not_abort_a_survey_or_enter_results() {
    let (mut s, mut io, mut m) = begin_survey();
    for pkt in [survey_scan_event(1, 0), survey_scan_event(8, 2412)] {
        assert_eq!(receive(&mut s, &mut io, &mut m, &pkt), State::Running);
    }
    for status in [1, 8, 16, 32, 9] {
        let mut bad = test_beacon(1, 2);
        put_word(&mut bad, 36, status);
        assert_eq!(receive(&mut s, &mut io, &mut m, &bad), State::Running);
        assert!(s.radio.heard().is_empty());
    }
    assert_eq!(receive(&mut s, &mut io, &mut m, &test_beacon(1, 3)), State::Running);
    for freq in [2437, 2447, 2462] {
        assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(8, freq)), State::Running);
    }
    assert_eq!(receive(&mut s, &mut io, &mut m, &survey_scan_event(2, 0)), State::SurveyDone);
    assert_eq!(s.radio.heard().len(), 1);
    assert_eq!(s.radio.heard()[0].bssid & 255, 3);
}

#[test]
fn frame_error_cannot_hide_a_malformed_wmi_envelope_or_unknown_status() {
    for (status, len) in [(1, 45), (32, u32::MAX), (0x8000_0001, 44)] {
        let (mut s, mut io, mut m) = begin_survey();
        for pkt in [survey_scan_event(1, 0), survey_scan_event(8, 2412)] {
            assert_eq!(receive(&mut s, &mut io, &mut m, &pkt), State::Running);
        }
        let mut bad = test_beacon(1, 4);
        put_word(&mut bad, 32, len);
        put_word(&mut bad, 36, status);
        assert_eq!(receive(&mut s, &mut io, &mut m, &bad), State::Failed(CeError::Protocol));
        assert!(s.radio.heard().is_empty());
    }
}

fn station_event(id: u32, tag: u16, body: &[u8]) -> Vec<u8> {
    let mut buf = [0u8; 64];
    let mut msg = WmiWriter::new(&mut buf, id).unwrap();
    msg.tlv(tag, body).unwrap();
    let len = msg.finish();
    htc_packet(1, &buf[..len])
}

fn stop_stats(n: usize) -> Vec<u8> {
    let mut buf = [0; 300];
    let mut msg = WmiWriter::new(&mut buf, 0x1d004).unwrap();
    msg.tlv(70, &[0; 56]).unwrap();
    msg.tlv(17, &vec![0xaa; n]).unwrap();
    msg.tlv(544, &[0; 4]).unwrap();
    for _ in 0..3 { msg.tlv(18, &[]).unwrap(); }
    let len = msg.finish();
    htc_packet(1, &buf[..len])
}

fn roam_notice() -> Vec<u8> {
    let mut event = station_event(0xb00a, 871, &[0; 44]);
    event.extend_from_slice(&[0, 0, 16, 0]);
    event[2] += 4;
    event
}

fn after_survey(credit: bool) -> (Startup, Bank, Memory) {
    let (mut s, mut io, mut m) = begin_survey();
    finish_round(&mut s, &mut io, &mut m, 0, credit);
    assert_eq!(s.check_channel(&mut io, &mut m, 1, 10), Err(CeError::Busy));
    assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));
    (s, io, m)
}

#[test]
fn channel_check_requires_one_mode_one_heard_channel_and_the_same_pool() {
    use startup::{mode, Mode};
    assert_eq!(mode("qcom,icnss"), Some(Mode::Ready));
    assert_eq!(mode("qcom,icnss passive24"), Some(Mode::Survey));
    assert_eq!(mode("passive24-repeat"), Some(Mode::Repeat));
    for ch in [1, 6, 8, 11] {
        assert_eq!(mode(&format!("qcom,icnss passive24-tune={ch}")), Some(Mode::Channel(ch)));
    }
    for args in ["passive24-tune", "passive24-tune=", "passive24-tune=2", "passive24-tune=256",
                 "passive24-repeat passive24-tune=8", "passive24-tune=8 passive24-tune=6"] {
        assert_eq!(mode(args), None);
    }
    let (mut s, mut io, mut m) = after_survey(true);
    for ch in [0, 2, 6, 8, 11, 36, 255] {
        assert_eq!(s.check_channel(&mut io, &mut m, ch, 10), Err(CeError::Peer));
    }
    m.0 += 4096;
    assert_eq!(s.check_channel(&mut io, &mut m, 1, 10), Err(CeError::Pool));
    assert_eq!(s.rescan(&mut io, &mut m, 10), Err(CeError::Pool));
    assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 4);
    assert_eq!(s.state, State::SurveyDone);
    m.0 -= 4096;
    s.rescan(&mut io, &mut m, 10).unwrap();
    transmitted(&mut s, &mut io, &mut m, 3);
    finish_round(&mut s, &mut io, &mut m, 1, true);
    assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));
    assert_eq!(s.check_channel(&mut io, &mut m, 1, 10), Err(CeError::Busy));
}

#[test]
fn channel_start_and_stop_require_firmware_responses_in_both_credit_orders() {
    for credit_first in [false, true] {
        let (mut s, mut io, mut m) = after_survey(credit_first);
        let htt = m.1[49152 / 4..].to_vec();
        s.check_channel(&mut io, &mut m, 1, 10).unwrap();
        assert_eq!(s.rescan(&mut io, &mut m, 10), Err(CeError::Busy));
        if !credit_first {
            assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 4);
            assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
        }
        let start = transmitted(&mut s, &mut io, &mut m, 3);
        assert_eq!(start[5], 4);
        let mut expected = [0u8; 112];
        for (at, val) in [(0, 0x5003), (4, (88 << 16) | 72), (16, 100), (20, 1), (76, 1),
                          (80, (80 << 16) | 24), (84, 2412), (88, 2412), (96, 0x281), (108, 18 << 16)] {
            put_word(&mut expected, at, val);
        }
        assert_eq!(start[8..], expected);
        let ack = station_event(0x5001, 40, &[0; 16]);
        let (first, second) = if credit_first { (&EP0_CREDIT[..], &ack[..]) } else { (&ack[..], &EP0_CREDIT[..]) };
        assert_eq!(receive(&mut s, &mut io, &mut m, first), State::Running);
        assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 5);
        assert_eq!(receive(&mut s, &mut io, &mut m, &test_beacon(1, 9)), State::Running);
        assert_eq!(receive(&mut s, &mut io, &mut m, second), State::Running);
        let stop = transmitted(&mut s, &mut io, &mut m, 3);
        assert_eq!(stop[5], 5);
        assert_eq!(stop[8..], [6, 80, 0, 0, 4, 0, 93, 0, 0, 0, 0, 0]);
        if credit_first { assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running); }
        assert_eq!(receive(&mut s, &mut io, &mut m, &roam_notice()), State::Running);
        for len in [164, 0] {
            let mut stats = stop_stats(len);
            if len == 164 {
                // Opaque counter bytes do not change how the report is framed.
                stats[238] ^= 1;
                stats[246] ^= 1;
            }
            assert_eq!(receive(&mut s, &mut io, &mut m, &stats), State::Running);
        }
        assert_eq!(s.radio.pop_event(), None);
        assert_eq!(receive(&mut s, &mut io, &mut m, &station_event(0x5002, 41, &[0; 4])), State::ChannelStopped);
        assert_eq!(s.radio.heard().len(), 1);
        assert_eq!(s.radio.joined_bssid, 0);
        assert_eq!(s.radio.pop_event(), None);
        assert_eq!(io.read32(ce_base(4) + REG_SR_WR_INDEX), 2);
        assert_eq!(&m.1[49152 / 4..], &htt);
        assert_eq!(s.check_channel(&mut io, &mut m, 1, 10), Err(CeError::Busy));
        assert_eq!(s.rescan(&mut io, &mut m, 10), Err(CeError::Busy));
    }
}

#[test]
fn station_rejects_foreign_stale_rejected_and_malformed_responses() {
    let ack = station_event(0x5001, 40, &[0; 16]);
    let mut duplicate = ack.clone();
    duplicate.extend_from_slice(&ack[12..]);
    duplicate[2] += 20;
    let mut invalid = vec![duplicate, station_event(0x5002, 41, &[0; 4]),
        station_event(0x5001, 40, &[0; 12]), station_event(0x5001, 41, &[0; 16]),
        station_event(0x5001, 40, &[0; 20]), survey_scan_event(2, 0)];
    for i in 0..4 {
        let mut body = [0; 16];
        body[4 * i] = 1;
        invalid.push(station_event(0x5001, 40, &body));
    }
    invalid.push(roam_notice());
    invalid.push(stop_stats(164));
    for bad in invalid {
        let (mut s, mut io, mut m) = after_survey(true);
        s.check_channel(&mut io, &mut m, 1, 10).unwrap();
        transmitted(&mut s, &mut io, &mut m, 3);
        assert_eq!(receive(&mut s, &mut io, &mut m, &bad), State::Failed(CeError::Protocol));
        assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 5);
        assert!(!s.radio.ready);
    }
    let mut rejected = vec![ack.clone(), station_event(0x5002, 41, &[1, 0, 0, 0]), station_event(0x5002, 41, &[])];
    rejected.push(stop_stats(160));
    for offset in [14, 72, 74, 240, 242, 248, 250, 254, 258] {
        let mut event = stop_stats(164);
        event[offset] ^= 1;
        rejected.push(event);
    }
    let mut trailing = stop_stats(0);
    trailing.extend_from_slice(&[0, 0, 18, 0]);
    trailing[2] += 4;
    rejected.push(trailing);
    for offset in [14, 16, 20, 56, 60, 62] {
        let mut event = roam_notice();
        event[offset] ^= 1;
        rejected.push(event);
    }
    for bad in rejected {
        let (mut s, mut io, mut m) = after_survey(true);
        s.check_channel(&mut io, &mut m, 1, 10).unwrap();
        transmitted(&mut s, &mut io, &mut m, 3);
        assert_eq!(receive(&mut s, &mut io, &mut m, &ack), State::Running);
        assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
        transmitted(&mut s, &mut io, &mut m, 3);
        assert_eq!(receive(&mut s, &mut io, &mut m, &bad), State::Failed(CeError::Protocol));
    }
}

#[test]
fn station_exchange_is_bounded_by_time_pool_and_receive_count() {
    for credit in [true, false] {
        let (mut s, mut io, mut m) = after_survey(credit);
        s.check_channel(&mut io, &mut m, 1, 10).unwrap();
        if credit { transmitted(&mut s, &mut io, &mut m, 3); }
        assert_eq!(s.poll(&mut io, &mut m, 1010), State::Failed(CeError::Timeout));
        assert_eq!(s.check_channel(&mut io, &mut m, 1, 1011), Err(CeError::Busy));
    }
    let (mut s, mut io, mut m) = after_survey(true);
    s.check_channel(&mut io, &mut m, 1, 10).unwrap();
    m.0 += 4096;
    assert_eq!(s.poll(&mut io, &mut m, 10), State::Failed(CeError::Pool));
    let (mut s, mut io, mut m) = after_survey(true);
    s.check_channel(&mut io, &mut m, 1, 10).unwrap();
    transmitted(&mut s, &mut io, &mut m, 3);
    for _ in 0..63 { assert_eq!(receive(&mut s, &mut io, &mut m, &test_beacon(1, 9)), State::Running); }
    assert_eq!(receive(&mut s, &mut io, &mut m, &test_beacon(1, 9)), State::Failed(CeError::Limit));
}

#[test]
fn reorder_capability_comes_only_from_the_first_service_array() {
    for (offset, value, expected) in [(248, 2, true), (248, 1, false), (192, 2, false), (320, 2, false)] {
        let mut s = service();
        s[offset] = value;
        let mut r = WcnRadio::new();
        assert!(r.on_wmi_event(&s[..315]).is_err());
        assert!(!r.full_reorder);
        r.on_wmi_event(&s).unwrap();
        assert_eq!(r.full_reorder, expected);
    }
    assert_eq!(startup::mode("qcom,icnss passive24-rx"), Some(startup::Mode::Receive));
    assert_eq!(startup::mode("passive24-repeat passive24-rx"), None);
}

fn rx_ready(queued: u32) -> (Startup, Bank, Memory) {
    let (mut s, mut io, m) = after_survey(true);
    s.radio.full_reorder = true;
    io.write32(ce_base(1) + REG_CURRENT_SRRI, 1);
    io.write32(ce_base(1) + REG_SR_WR_INDEX, 1 + queued);
    (s, io, m)
}

fn indication(m: &mut Memory, slots: &[usize]) -> Vec<u8> {
    let mut msg = vec![0x12, 0, 1, 0, 0, 0, slots.len() as u8, 0];
    for &slot in slots {
        let offset = startup::POOL_SIZE + 4096 + slot * 2048;
        msg.extend_from_slice(&(m.base() + offset as u64).to_le_bytes());
        msg.extend_from_slice(&[64, 0, 0, 0]);
        m.store(offset + 4, 1 << 31);
        m.store(offset + 28, 64);
        m.store(offset + 36, 2 << 8);
        m.store(offset + 64, 3 << 14);
    }
    htc_packet(2, &msg)
}

fn deliver_htt(s: &mut Startup, io: &mut Bank, m: &mut Memory, packet: &[u8]) -> State {
    let ce = ce_base(1);
    let index = io.read32(ce + REG_CURRENT_DRRI);
    let desc = 1024 + index as usize * 16;
    assert_eq!(io.read32(ce + REG_DR_WR_INDEX), index + 1);
    assert_eq!(m.load(desc) as u64, m.base() + 49152);
    for (i, word) in packet.chunks_exact(4).enumerate() {
        m.store(49152 + 4*i, u32::from_le_bytes(word.try_into().unwrap()));
    }
    m.store(desc + 8, packet.len() as u32);
    io.write32(ce + REG_CURRENT_DRRI, index + 1);
    io.write32(ce + REG_CURRENT_SRRI, index + 1);
    s.poll(io, m, 10)
}

#[test]
fn rx_requires_reorder_idle_ce1_and_a_whole_private_grant() {
    let (mut s, mut io, mut m) = after_survey(true);
    assert_eq!(s.check_receive(&mut io, &mut m, 10), Err(CeError::Peer));
    s.radio.full_reorder = true;
    m.0 += 4096;
    assert_eq!(s.check_receive(&mut io, &mut m, 10), Err(CeError::Pool));
    assert_eq!(io.read32(ce_base(1) + REG_DR_WR_INDEX), 1);
    for (reg, value) in [(REG_DR_WR_INDEX, 2), (REG_CURRENT_DRRI, 2), (REG_CURRENT_SRRI, 2), (REG_SR_WR_INDEX, 32)] {
        let (mut s, mut io, mut m) = rx_ready(1);
        io.write32(ce_base(1) + reg, value);
        assert_eq!(s.check_receive(&mut io, &mut m, 10), Err(CeError::Index));
        assert!(!s.radio.ready);
    }
    let (mut s, mut io, mut m) = rx_ready(0);
    s.check_receive(&mut io, &mut m, 10).unwrap();
    assert_eq!(s.state, State::RxDone(Default::default()));
    assert_eq!(io.read32(ce_base(1) + REG_DR_WR_INDEX), 1);
    assert_eq!(s.check_receive(&mut io, &mut m, 10), Err(CeError::Busy));
}

#[test]
fn htt_reuses_only_the_inbox_and_keeps_the_network_closed() {
    let (mut s, mut io, mut m) = rx_ready(2);
    let first = indication(&mut m, &[126, 0, 17]);
    let last = indication(&mut m, &[16, 25]);
    m.store(65536 + 4096 + 17*2048 + 4, (1 << 31) | (1 << 30));
    m.store(65536 + 4096 + 16*2048 + 36, 1 << 8);
    m.store(65536 + 4096 + 25*2048 + 64, 1 << 14);
    let saved = m.1[51200/4..].to_vec();
    s.check_receive(&mut io, &mut m, 10).unwrap();
    assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &first), State::Running);
    let State::RxDone(r) = deliver_htt(&mut s, &mut io, &mut m, &last) else { panic!() };
    assert_eq!((r.indications, r.completed, r.ethernet), (2, 5, 2));
    assert_eq!(s.radio.pending_rx_frames(), 0);
    assert_eq!(s.radio.joined_bssid, 0);
    assert_eq!(&m.1[51200/4..], &saved);
    assert_eq!(io.read32(ce_base(4) + REG_SR_WR_INDEX), 2);
}

#[test]
fn htt_rejects_invalid_headers_foreign_addresses_and_incomplete_slots() {
    for (at, value) in [(0,1), (1,2), (2,8), (8,1), (9,32), (9,64), (12,1), (13,1),
                        (14,0), (14,2), (16,1), (20,1), (24,0), (25,7), (27,1)] {
        let (mut s, mut io, mut m) = rx_ready(1);
        s.check_receive(&mut io, &mut m, 10).unwrap();
        let mut p = indication(&mut m, &[0]);
        p[at] = value;
        assert!(matches!(deliver_htt(&mut s, &mut io, &mut m, &p), State::Failed(_)), "byte {at}");
        assert_eq!(s.radio.pending_rx_frames(), 0);
        assert!(!s.radio.ready);
    }
    for addr in [0u64, 0xb7010800, 0xb7011001, 0xb7050800, 0x1b7011000, u64::MAX] {
        let (mut s, mut io, mut m) = rx_ready(1);
        s.check_receive(&mut io, &mut m, 10).unwrap();
        let mut p = indication(&mut m, &[0]);
        p[16..24].copy_from_slice(&addr.to_le_bytes());
        assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &p), State::Failed(CeError::Descriptor));
    }
    let (mut s, mut io, mut m) = rx_ready(1);
    s.check_receive(&mut io, &mut m, 10).unwrap();
    let pkt = indication(&mut m, &[1, 0]);
    m.store(65536 + 4096 + 4, 0);
    assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &pkt), State::Failed(CeError::Descriptor));
}

#[test]
fn same_slot_cannot_complete_twice_and_ce1_has_a_deadline_and_a_quota() {
    for multiple in [false, true] {
        let (mut s, mut io, mut m) = rx_ready(2);
        s.check_receive(&mut io, &mut m, 10).unwrap();
        if multiple {
            let pkt = indication(&mut m, &[42]);
            assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &pkt), State::Running);
        }
        let pkt = indication(&mut m, if multiple { &[42][..] } else { &[42, 42][..] });
        assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &pkt), State::Failed(CeError::Descriptor));
        assert!(!s.radio.ready);
    }
    let (mut s, mut io, mut m) = rx_ready(1);
    s.check_receive(&mut io, &mut m, 10).unwrap();
    assert_eq!(s.poll(&mut io, &mut m, 1010), State::Failed(CeError::Timeout));
    let (mut s, mut io, mut m) = rx_ready(17);
    s.check_receive(&mut io, &mut m, 10).unwrap();
    for slot in 0..16 {
        let pkt = indication(&mut m, &[slot]);
        let state = deliver_htt(&mut s, &mut io, &mut m, &pkt);
        if slot < 15 {
            assert_eq!(state, State::Running);
        } else {
            let State::RxDone(report) = state else { panic!() };
            assert_eq!(report.completed, 16);
        }
    }
    assert_eq!(io.read32(ce_base(1) + REG_DR_WR_INDEX), 17);
}

#[test]
fn only_a_structurally_empty_frequency_exclusion_preserves_a_running_survey() {
    let empty = htc_packet(1, &[10, 208, 1, 0, 4, 0, 71, 0, 0, 0, 0, 0, 0, 0, 18, 0]);
    let (mut s, mut io, mut m) = begin_survey();
    finish_round(&mut s, &mut io, &mut m, 0, true);
    assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));
    s.rescan(&mut io, &mut m, 10).unwrap();
    transmitted(&mut s, &mut io, &mut m, 3);
    assert_eq!(receive(&mut s, &mut io, &mut m, &scan_round(1, 0, 1)), State::Running);
    assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
    for freq in [2412, 2437, 2447, 2462] {
        assert_eq!(receive(&mut s, &mut io, &mut m, &scan_round(8, freq, 1)), State::Running);
        if freq == 2447 {
            assert_eq!(receive(&mut s, &mut io, &mut m, &empty), State::Running);
            assert_eq!(s.radio.pop_event(), None);
            assert!(s.radio.scanning);
        }
    }
    assert_eq!(receive(&mut s, &mut io, &mut m, &scan_round(2, 0, 1)), State::SurveyDone);
    assert_eq!(s.radio.pop_event(), Some(RadioEvent::ScanDone));

    let mut variants = vec![];
    for offset in [8, 12, 14, 16, 20, 22] {
        let mut bad = empty.clone();
        bad[offset] ^= 1;
        variants.push(bad);
    }
    variants.push(htc_packet(1, &empty[8..20]));
    let mut extra = empty[8..].to_vec();
    extra.extend_from_slice(&[0, 0, 18, 0]);
    variants.push(htc_packet(1, &extra));
    variants.push(htc_packet(1, &[10, 208, 1, 0, 4, 0, 71, 0, 1, 0, 0, 0, 12, 0, 18, 0,
        8, 0, 72, 0, 108, 9, 0, 0, 158, 9, 0, 0]));
    for bad in variants {
        let (mut s, mut io, mut m) = begin_survey();
        assert_eq!(receive(&mut s, &mut io, &mut m, &bad), State::Failed(CeError::Protocol));
        assert!(!s.radio.ready);
    }
}

#[test]
fn jr510_extended_station_start_matches_the_required_prefix_and_exact_length() {
    for (len, bad) in [(44, None), (44, Some(0)), (44, Some(4)), (44, Some(8)), (44, Some(12)),
                       (40, None), (48, None)] {
        let (mut s, mut io, mut m) = after_survey(true);
        s.check_channel(&mut io, &mut m, 1, 10).unwrap();
        transmitted(&mut s, &mut io, &mut m, 3);
        let mut body = vec![0; len];
        body[16..].fill(0xab);
        if let Some(i) = bad { body[i] = 1; }
        let state = receive(&mut s, &mut io, &mut m, &station_event(0x5001, 40, &body));
        if bad.is_some() || len != 44 {
            assert_eq!(state, State::Failed(CeError::Protocol));
            assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 5);
        } else {
            assert_eq!(state, State::Running);
            assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
            let stop = transmitted(&mut s, &mut io, &mut m, 3);
            assert_eq!(stop[8..12], 0x5006u32.to_le_bytes());
            assert_eq!(receive(&mut s, &mut io, &mut m, &station_event(0x5002, 41, &[0; 4])), State::ChannelStopped);
            assert_eq!(s.radio.joined_bssid, 0);
        }
    }
}

const MAP: [u8; 12] = [3, 0, 4, 0, 2, 0, 0, 0, 0, 1, 0, 0];

fn local_peer(credit: bool) -> (Startup, Bank, Memory) {
    let (mut s, mut io, mut m) = after_survey(credit);
    let ap = s.radio.heard()[0].bssid;
    io.write32(ce_base(1) + REG_CURRENT_SRRI, 1);
    io.write32(ce_base(1) + REG_SR_WR_INDEX, 1);
    s.check_peer(&mut io, &mut m, ap, 10).unwrap();
    if !credit {
        assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 4);
        assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
    }
    let add = transmitted(&mut s, &mut io, &mut m, 3);
    assert_eq!(add[8..], [1, 96, 0, 0, 16, 0, 97, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    (s, io, m)
}

fn mapped_peer(credit: bool) -> (Startup, Bank, Memory) {
    let (mut s, mut io, mut m) = local_peer(credit);
    io.write32(ce_base(1) + REG_SR_WR_INDEX, 2);
    assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, &MAP)), State::Running);
    assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 5);
    assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
    let delete = transmitted(&mut s, &mut io, &mut m, 3);
    assert_eq!(delete[8..], [2, 96, 0, 0, 12, 0, 98, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, 0]);
    (s, io, m)
}

#[test]
fn local_peer_map_and_unmap_are_not_a_link_or_an_rx_frame() {
    for credit in [false, true] {
        let (mut s, mut io, mut m) = mapped_peer(credit);
        io.write32(ce_base(1) + REG_SR_WR_INDEX, 3);
        assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, &[4, 0, 4, 0])), State::PeerReleased(1));
        assert_eq!(io.read32(ce_base(4) + REG_SR_WR_INDEX), 2);
        assert_eq!(s.radio.joined_bssid, 0);
        assert_eq!(s.radio.pending_rx_frames(), 0);
        assert_eq!(s.radio.pop_event(), None);
        assert_eq!(s.rescan(&mut io, &mut m, 11), Err(CeError::Busy));
    }
}

#[test]
fn local_peer_requires_one_heard_unicast_and_an_empty_inbox() {
    assert_eq!(startup::mode("passive24-uz-power8"), Some(startup::Mode::PowerCheck));
    for invalid in ["passive24-uz-power8 station24", "passive24-peer passive24-uz-power8", "passive24-uz-power9"] {
        assert_eq!(startup::mode(invalid), None);
    }
    assert_eq!(startup::mode("passive24-peer"), Some(startup::Mode::Peer));
    assert_eq!(startup::mode("passive24-peer passive24-rx"), None);
    let (mut s, mut io, mut m) = rx_ready(1);
    let ap = s.radio.heard()[0].bssid;
    for invalid in [0, s.radio.mac, ap + 1, ap | 1 << 40, ap | 1 << 48] {
        assert_eq!(s.check_peer(&mut io, &mut m, invalid, 10), Err(CeError::Peer));
    }
    assert_eq!(s.check_peer(&mut io, &mut m, ap, 10), Err(CeError::Index));
    m.0 += 4096;
    assert_eq!(s.check_peer(&mut io, &mut m, ap, 10), Err(CeError::Pool));
    assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 4);
    assert_eq!(io.read32(ce_base(1) + REG_DR_WR_INDEX), 1);
}

#[test]
fn local_peer_refuses_mismatches_duplicates_and_timeouts() {
    for i in [0, 1, 4, 9, 10, 11, 12, 13] {
        let (mut s, mut io, mut m) = local_peer(true);
        let mut map = MAP;
        if i == 12 { map[2..4].fill(255); }
        else if i < 12 { map[i] ^= 1; }
        io.write32(ce_base(1) + REG_SR_WR_INDEX, if i == 13 { 4 } else { 2 });
        assert!(matches!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, &map)), State::Failed(_)));
        assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 5);
        assert!(!s.radio.ready);
    }
    for payload in [&[4, 0, 5, 0][..], &[4, 1, 4, 0], &MAP] {
        let (mut s, mut io, mut m) = mapped_peer(false);
        io.write32(ce_base(1) + REG_SR_WR_INDEX, 3);
        assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, payload)), State::Failed(CeError::Protocol));
    }
    let (mut s, mut io, mut m) = local_peer(true);
    assert_eq!(s.poll(&mut io, &mut m, 1010), State::Failed(CeError::Timeout));
    assert!(!s.radio.ready);
}

#[test]
fn peer_id_must_fit_the_htt_rx_descriptor() {
    let (mut s, mut io, mut m) = local_peer(true);
    let mut map = MAP;
    map[2..4].copy_from_slice(&2048u16.to_le_bytes());
    io.write32(ce_base(1) + REG_SR_WR_INDEX, 2);
    assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, &map)), State::Failed(CeError::Peer));
    assert!(!s.radio.ready);
}

fn two_peer_ids(second: &[u8]) -> (Startup, Bank, Memory, State) {
    let (mut s, mut io, mut m) = local_peer(true);
    io.write32(ce_base(1) + REG_SR_WR_INDEX, 3);
    assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, &MAP)), State::Running);
    let result = deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, second));
    (s, io, m, result)
}

#[test]
fn two_peer_ids_must_be_distinct_and_for_the_selected_station() {
    for offset in [0, 1, 4, 10, 12] {
        let mut second = MAP;
        if offset < 12 {
            second[2] = 10;
            second[offset] ^= 1;
        }
        let (s, io, _, result) = two_peer_ids(&second);
        assert!(matches!(result, State::Failed(_)));
        assert_eq!(io.read32(ce_base(3) + REG_SR_WR_INDEX), 5);
        assert!(!s.radio.ready);
    }
}

#[test]
fn two_peer_ids_need_both_unmaps_in_either_order() {
    for (one, two, result) in [(4, 10, State::PeerReleased(2)), (10, 4, State::PeerReleased(2)),
                               (4, 4, State::Failed(CeError::Protocol)), (10, 5, State::Failed(CeError::Protocol))] {
        let mut second = MAP;
        second[2] = 10;
        let (mut s, mut io, mut m, state) = two_peer_ids(&second);
        assert_eq!(state, State::Running);
        assert_eq!(receive(&mut s, &mut io, &mut m, &EP0_CREDIT), State::Running);
        let delete = transmitted(&mut s, &mut io, &mut m, 3);
        assert_eq!(delete[8..12], [2, 96, 0, 0]);
        io.write32(ce_base(1) + REG_SR_WR_INDEX, 5);
        assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, &[4, 0, one, 0])), State::Running);
        assert_eq!(deliver_htt(&mut s, &mut io, &mut m, &htc_packet(2, &[4, 0, two, 0])), result);
        assert_eq!(s.radio.joined_bssid, 0);
        assert_eq!(s.radio.pop_event(), None);
    }
}

#[test]
fn station_capabilities_come_from_the_first_valid_service_bitmap() {
    for (offset, mask, expected) in [(256, 8, (true, false, false)), (260, 1, (false, true, false)),
                                    (260, 8, (false, false, true)), (320, 9, (false, false, false)),
                                    (261, 1, (false, false, false))] {
        let mut packet = service();
        packet[offset] = mask;
        let mut r = WcnRadio::new();
        assert!(r.on_wmi_event(&packet[..315]).is_err());
        assert_eq!(r.station_services, wmi_htt::StationServices::default());
        r.on_wmi_event(&packet).unwrap();
        let s = r.station_services;
        assert_eq!((s.management_htt, s.management_wmi, s.peer_confirmation), expected);
    }
}

#[test]
fn coex_sar_is_service_50_in_the_base_nibble_map_only() {
    // A service bit advertises support for a PDEV limit. It never confirms a specific value.
    for (offset, bit, expected) in [
        (232, 4, true), (232, 2, false), (232, 8, false), (233, 4, false),
        (190, 4, false), (320, 4, false),
    ] {
        let mut packet = service();
        packet[offset] = bit;
        let mut radio = WcnRadio::new();
        assert!(radio.on_wmi_event(&packet[..315]).is_err());
        assert!(!radio.station_services.coex_sar);
        radio.on_wmi_event(&packet).unwrap();
        assert_eq!(radio.station_services.coex_sar, expected);
        assert!(!radio.ready && radio.joined_bssid == 0);
    }
}

#[test]
fn comparison_never_shares_a_mode_with_a_survey_or_station() {
    assert_eq!(startup::mode("qcom,icnss compare8-b54"), Some(startup::Mode::Compare));
    for args in ["compare8", "compare8-b45", "compare8-b54 passive24", "station24 compare8-b54", "compare8-b54 compare8-b54"] {
        assert_eq!(startup::mode(args), None);
    }
}

#[test]
fn comparison_waits_only_for_disk_confirmation_after_survey() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static CLOCK: AtomicUsize = AtomicUsize::new(0);
    fn now() -> usize { CLOCK.load(Relaxed) }
    fn sleep(ms: usize) { assert_eq!(ms, 500); CLOCK.fetch_add(ms, Relaxed); }
    assert!(startup::confirmed_trial(|_| Some(now() >= 16_000), now, sleep));
    assert_eq!(now(), 16_000);
    assert!(!startup::confirmed_trial(|_| None, now, sleep));
    assert_eq!(now(), 16_000);
    assert!(!startup::confirmed_trial(|_| Some(false), now, sleep));
    assert_eq!(now(), 66_000);
    assert!(!startup::confirmed_trial(|ms| { assert_eq!(ms, 50_000); CLOCK.fetch_add(50_000, Relaxed); Some(true) }, now, sleep));
    assert!(startup::confirmed_trial(|_| Some(true), now, sleep));
}

#[test]
fn only_an_old_cable_offer_after_confirmation_is_unrelated_to_the_trial() {
    use startup::comparison_record as check;
    let pair = (b'B', b'B');
    for (trial, slot, ver, staged, failure, expected) in [
        (true, pair, 54, 0, "", Some(true)), (true, pair, 54, 0, "check: Older", Some(true)),
        (true, pair, 54, 0, "confirm: Older", None), (true, pair, 54, 0, "check: Older!", None),
        (false, pair, 54, 0, "", None), (true, (b'A', b'A'), 54, 0, "", None),
        (true, (b'B', b'A'), 54, 0, "", None), (true, pair, 52, 0, "", None), (true, pair, 54, 55, "", None),
    ] {
        assert_eq!(check(trial, slot.0, slot.1, ver, true, staged, failure), expected);
    }
    assert_eq!(check(true, b'B', b'B', 54, false, 0, ""), Some(false));
    assert_eq!(check(true, b'B', b'B', 54, false, 0, "check: Older"), None);
}

#[test]
fn storage_delay_only_applies_to_the_explicit_pause_trial() {
    use startup::{storage_pause_ms, PanelStop::*};
    assert_eq!(storage_pause_ms(StoragePause), Some(4000));
    for stop in [None, Power, Link, Hello, Announce, Locator, AfterLocator, StorageOpen, AfterOpen, Discovery, Invalid] {
        assert!(storage_pause_ms(stop).is_none());
    }
}
