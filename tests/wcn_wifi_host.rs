//! Host tests for wcn_wifi's JR510 hardware guards, WMI-TLV scan/beacon path, and HTT Ethernet data path (100005-MOB-0045).
//! Verifies `wcn_wifi` refuses to touch hardware unless compatible and all five JR510 physical regions match exactly.
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../qcom_ipc/src/rpm.rs"]
pub mod rpm;
mod qcom_ipc { pub use crate::{rpm, shm}; }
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
    let scan_cmd_len = radio.build_start_scan(&[1, 6, 11], &mut buf).unwrap();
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
fn wmi_passive_scan_uses_real_fields_and_only_matching_completions() {
    let mut radio = WcnRadio::new();
    radio.expect_station_address([2, 17, 34, 51, 68, 85]).unwrap();
    let mut buf = [0u8; 512];
    assert!(radio.build_start_scan(&[1], &mut buf).is_err());
    radio.on_wmi_event(&service()).unwrap();
    radio.on_wmi_event(&ready()).unwrap();
    assert!(radio.build_start_scan(&[1], &mut buf[..24]).is_err());
    assert!(radio.build_start_scan(&[1; 65], &mut buf).is_err());
    assert!(radio.build_start_scan(&[0], &mut buf).is_err());
    assert!(!radio.scanning);
    let n = radio.build_start_scan(&[6, 44], &mut buf).unwrap();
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
