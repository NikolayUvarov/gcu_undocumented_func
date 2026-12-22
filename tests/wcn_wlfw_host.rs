//! Host tests for wcn_wifi's WLFW QMI client (service 0x45, W6 of 100005-MOB-0045).
//! Models a WLFW firmware server answering IND_REGISTER, MSA_INFO, MSA_READY, CAP, multi-segment BDF_DOWNLOAD,
//! FW_READY_IND, WLAN_CFG and WLAN_MODE, plus error/bounds checks (MSA escape, QMI failure, txn mismatch).
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;
#[path = "../qcom_ipc/src/qmi.rs"]
pub mod qmi;
mod qcom_ipc { pub use crate::{qmi, qrtr}; }
#[path = "../wcn_wifi/src/wlfw.rs"]
mod wlfw;
#[path = "../wcn_wifi/src/ce.rs"]
mod ce;

use qcom_ipc::qmi::{MsgType, QmiResult, SubReader, TlvReader, TlvWriter, ERR_INVALID_ARG};
use wlfw::{
    encode_result_resp, Error, MsaRegion, Stage, WlfwClient, MAX_BDF_CHUNK, MODE_MISSION,
    MSG_BDF_DOWNLOAD, MSG_CAP, MSG_FW_READY_IND, MSG_IND_REGISTER, MSG_MSA_INFO, MSG_MSA_READY,
    MSG_WLAN_CFG, MSG_WLAN_MODE,
};

struct ModelWlfw {
    msa_regions: Vec<(u64, u32, u8)>,
    board_id: u32,
    received_bdf: Vec<u8>,
    saw_wlan_cfg: bool,
    mode_set: Option<u32>,
    fail_on_msg: Option<u16>,
}

impl ModelWlfw {
    fn jr510() -> Self {
        // Exact live JR510 MSA regions from mob41-w5l-wlfw (64 KiB secure + 1984 KiB non-secure).
        Self {
            msa_regions: vec![(0x8870_0000, 0x1_0000, 1), (0x8871_0000, 0x1f_0000, 0)],
            board_id: 0xFF, // live JR510 CAP omits TLV 0x11 -> defaults to 0xFF -> bdwlan.bin
            received_bdf: Vec::new(),
            saw_wlan_cfg: false,
            mode_set: None,
            fail_on_msg: None,
        }
    }

    fn handle(&mut self, req: &[u8], out: &mut [u8]) -> usize {
        let (hdr, r) = TlvReader::parse(req).unwrap();
        assert_eq!(hdr.msg_type, MsgType::Request);
        if self.fail_on_msg == Some(hdr.msg_id) {
            return encode_result_resp(hdr.txn_id, hdr.msg_id, QmiResult::failure(ERR_INVALID_ARG), out).unwrap();
        }
        let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id).unwrap();
        w.result(QmiResult::SUCCESS).unwrap();
        match hdr.msg_id {
            MSG_IND_REGISTER => {
                // Exact WCN3990 TLV numbers & widths (verified live in mob41-w5l-wlfw).
                assert_eq!(r.find_bool(0x10), Some(true));
                assert_eq!(r.find_bool(0x13), Some(true));
                assert_eq!(r.find_bool(0x14), Some(true));
                assert_eq!(r.find_u32(0x15), Some(wlfw::CLIENT_ID_HOST));
                assert_eq!(r.find(0x16), None); // 0x16 is 1-byte request_mem_enable, never 4-byte client_id
                assert_eq!(r.find_bool(0x18), Some(true));
            }
            MSG_MSA_INFO => {
                assert_eq!(r.find_u64(0x01), Some(0x8870_0000));
                assert_eq!(r.find_u32(0x02), Some(0x20_0000));
                // Live WLFW returns mem_region_info in mandatory TLV 0x03.
                w.write_tlv(0x03, |sub| {
                    sub.u8(self.msa_regions.len() as u8)?;
                    for &(addr, sz, sec) in &self.msa_regions {
                        sub.u64(addr)?;
                        sub.u32(sz)?;
                        sub.u8(sec)?;
                    }
                    Ok(())
                }).unwrap();
            }
            MSG_MSA_READY => {}
            MSG_CAP => {
                w.write_tlv(0x10, |sub| { sub.u32(0x0120)?; sub.u32(0x4007)?; Ok(()) }).unwrap();
                if self.board_id != 0xFF {
                    w.u32(0x11, self.board_id).unwrap();
                }
                w.u32(0x12, 0x4067_0000).unwrap();
                w.write_tlv(0x13, |sub| { sub.u32(0x342f_0064)?; sub.bytes(b"2022-07-30 22:01")?; Ok(()) }).unwrap();
                w.str(0x14, "QC_IMAGE_VERSION_STRING=WLAN.HL.3.4.2.c4-00100-QCAHLSWMTPLZ-1").unwrap();
            }
            MSG_BDF_DOWNLOAD => {
                assert_eq!(r.find_bool(0x01), Some(true));
                // TLV 0x15 (bdf_type) must be QMI_UNSIGNED_1_BYTE (len == 1).
                assert_eq!(r.find(0x15), Some(&[0u8][..]));
                let mut data = SubReader::new(r.find(0x13).unwrap());
                let seg_len = data.u16().unwrap() as usize;
                assert!(seg_len <= MAX_BDF_CHUNK);
                let chunk = data.bytes(seg_len).unwrap();
                self.received_bdf.extend_from_slice(chunk);
            }
            0x0026 => {
                assert_eq!(&req[7..], &[1, 1, 0, 0]);
            }
            wlfw::MSG_MAC_ADDR => {
                assert_eq!(&req[7..], &[0x10, 6, 0, 2, 17, 34, 51, 68, 85]);
            }
            MSG_WLAN_CFG => {
                assert_eq!(r.find_str(0x10), Some("MIND-WCN3990"));
                let pipes = SubReader::new(r.find(0x11).unwrap()).u8().unwrap();
                let svcs = SubReader::new(r.find(0x12).unwrap()).u8().unwrap();
                assert_eq!(pipes as usize, ce::WCN3990_PIPES.len());
                assert_eq!(svcs as usize, ce::WCN3990_SVC_MAP.len());
                let raw = r.find(0x13).unwrap();
                assert_eq!(raw.len(), 49);
                let mut shadow = SubReader::new(raw);
                assert_eq!(shadow.u8(), Ok(12));
                for (slot, pipe) in [0, 3, 4, 5, 7, 1, 2, 7, 8, 9, 10, 11].into_iter().enumerate() {
                    assert_eq!(shadow.u16(), Ok(pipe));
                    assert_eq!(shadow.u16(), Ok(if slot < 5 { 0x3c } else { 0x40 }));
                }
                self.saw_wlan_cfg = true;
            }
            MSG_WLAN_MODE => {
                self.mode_set = r.find_u32(0x01);
            }
            other => panic!("unexpected WLFW msg {:#x}", other),
        }
        w.finish().unwrap()
    }
}

#[test]
fn wlfw_full_bringup_sequence_with_26k_bdf() {
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    let mut srv = ModelWlfw::jr510();
    let mut req = [0u8; 7000];
    let mut resp = [0u8; 512];

    // 1. IND_REGISTER
    let n = client.build_ind_register(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::WaitMsaInfo);

    // 2. MSA_INFO (both regions inside 0x8870_0000 + 2 MiB)
    let n = client.build_msa_info(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::WaitMsaReady);
    assert_eq!(client.msa_region_count, 2);
    assert_eq!(client.msa_regions[0], Some(MsaRegion { addr: 0x8870_0000, size: 0x1_0000, secure_flag: 1 }));
    assert_eq!(client.msa_regions[1], Some(MsaRegion { addr: 0x8871_0000, size: 0x1f_0000, secure_flag: 0 }));

    // 3. MSA_READY
    let n = client.build_msa_ready(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::WaitCap);

    // 4. CAP + BDF filename formatting (live JR510 omits board_id -> 0xFF -> bdwlan.bin)
    let n = client.build_cap(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::NeedBdf);
    assert_eq!((client.cap.chip_id, client.cap.chip_family, client.cap.board_id, client.cap.fw_version), (0x0120, 0x4007, 0xFF, 0x342f_0064));
    let mut fname = [0u8; 16];
    assert_eq!(client.cap.bdf_filename(&mut fname), "bdwlan.bin");
    let mut cap_named = wlfw::Capabilities::ZERO;
    assert!(client.cap.frost_board());
    cap_named.board_id = 0x1A;
    assert!(!cap_named.frost_board());
    assert_eq!(cap_named.bdf_filename(&mut fname), "bdwlan.b1a");

    // 5. BDF_DOWNLOAD of a 26328-byte blob (stock JR510 bdwlan.bin size) -> 5 segments (4*6144 + 1752).
    let bdf: Vec<u8> = (0..26_328usize).map(|i| ((i * 7 + 3) & 0xFF) as u8).collect();
    let mut segs = 0;
    loop {
        let n = client.build_bdf_segment(&bdf, &mut req).unwrap();
        segs += 1;
        let r = srv.handle(&req[..n], &mut resp);
        if client.on_rx(&resp[..r]).unwrap() == Stage::NeedCalReport { break; }
    }
    assert_eq!(segs, 5);
    assert_eq!(srv.received_bdf, bdf);

    // JR510 has no saved calibration IDs. FW_READY follows the acknowledgement.
    let n = client.build_cal_report(&mut req).unwrap();
    assert_eq!(&req[..n], &[0, 10, 0, 0x26, 0, 4, 0, 1, 1, 0, 0]);
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::WaitFwReady);
    assert_eq!(client.next_request(&bdf, &mut req), Ok(None));
    let ind_len = TlvWriter::new(&mut resp, MsgType::Indication, 0, MSG_FW_READY_IND).unwrap().finish().unwrap();
    assert_eq!(client.on_rx(&resp[..ind_len]).unwrap(), Stage::WaitFwReady);
    assert!(client.fw_ready_seen);

    query_mac(&mut client);
    let n = client.next_request(&bdf, &mut req).unwrap().unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::NeedCfg);

    // 7. WLAN_CFG
    let n = client.build_wlan_cfg("MIND-WCN3990", ce::WCN3990_PIPES, ce::WCN3990_SVC_MAP, &mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::WaitWlanMode);
    assert!(srv.saw_wlan_cfg);

    // 8. WLAN_MODE (mission = 0)
    let n = client.build_wlan_mode(MODE_MISSION, &mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::MissionReady);
    assert_eq!(srv.mode_set, Some(MODE_MISSION));
}

#[test]
fn wlfw_refuses_msa_escape_and_qmi_errors() {
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    let mut srv = ModelWlfw::jr510();
    srv.msa_regions = vec![(0x8880_0000, 0x20_0000, 0)]; // extends to 0x88A0_0000 > 0x8890_0000!
    let mut req = [0u8; 512];
    let mut resp = [0u8; 512];

    let n = client.build_ind_register(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    client.on_rx(&resp[..r]).unwrap();

    let n = client.build_msa_info(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]), Err(Error::MsaOutOfBounds { addr: 0x8880_0000, size: 0x20_0000 }));

    // QMI error response halts the sequence with its exact message ID and QMI error code.
    let mut client2 = WlfwClient::new(0x8870_0000, 0x20_0000);
    let mut srv2 = ModelWlfw::jr510();
    srv2.fail_on_msg = Some(MSG_IND_REGISTER);
    let n = client2.build_ind_register(&mut req).unwrap();
    let r = srv2.handle(&req[..n], &mut resp);
    assert_eq!(client2.on_rx(&resp[..r]), Err(Error::QmiFailure(MSG_IND_REGISTER, ERR_INVALID_ARG)));

    // Default board_id 0xFF selects bdwlan.bin.
    let mut fname = [0u8; 16];
    assert_eq!(wlfw::Capabilities::ZERO.bdf_filename(&mut fname), "bdwlan.bin");
}

#[test]
fn indications_do_not_replace_a_pending_transaction() {
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    let mut srv = ModelWlfw::jr510();
    let mut req = [0u8; 6400];
    let mut resp = [0u8; 512];
    let bdf = vec![0x5a; 26_328];
    for (i, mid) in [0x20, 0x2d, 0x2e, 0x24, 0x25, 0x25, 0x25, 0x25, 0x25, 0x26, 0x33, 0x23, 0x22].into_iter().enumerate() {
        if mid == 0x33 { query_mac(&mut client); }
        let n = client.next_request(&bdf, &mut req).unwrap().unwrap();
        let (hdr, _) = TlvReader::parse(&req[..n]).unwrap();
        assert_eq!((hdr.msg_id, hdr.txn_id), (mid, i as u16 + 1));
        let before = client.stage;
        let r = srv.handle(&req[..n], &mut resp);
        if mid == 0x2d {
            client.on_rx(&[4, 1, 0, 0x2b, 0, 0, 0]).unwrap();
            assert!(client.msa_ready_ind_seen);
        }
        if mid == 0x26 {
            client.on_rx(&[4, 2, 0, 0x2c, 0, 14, 0, 16, 4, 0, 0, 0, 0, 0, 18, 4, 0, 43, 130, 0, 0]).unwrap();
            assert!(client.pin_connect_result_seen);
            client.on_rx(&[4, 3, 0, 0x21, 0, 0, 0]).unwrap();
            assert!(client.fw_ready_seen);
        }
        client.on_rx(&[4, 5, 0, 0x38, 0, 0, 0]).unwrap();
        assert_eq!(client.stage, before);
        assert_eq!(client.next_request(&bdf, &mut req), Ok(None));
        client.on_rx(&resp[..r]).unwrap();
    }
    assert_eq!(client.stage, Stage::MissionReady);
    assert_eq!(client.mission_address(), Some([2, 17, 34, 51, 68, 85]));
    assert_eq!(srv.received_bdf, bdf);
    assert_eq!(client.next_request(&bdf, &mut req), Ok(None));
}

#[test]
fn failed_report_or_unmatched_response_never_starts_mission_mode() {
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    let mut buf = [0u8; 128];
    assert_eq!(client.build_wlan_mode(MODE_MISSION, &mut buf), Err(Error::InvalidState));
    client.stage = Stage::NeedCalReport;
    client.on_rx(&[4, 1, 0, 0x21, 0, 0, 0]).unwrap();
    assert!(!client.fw_ready_seen);
    client.build_cal_report(&mut buf).unwrap();
    let n = encode_result_resp(1, 0x26, QmiResult::failure(ERR_INVALID_ARG), &mut buf).unwrap();
    assert_eq!(client.on_rx(&buf[..n]), Err(Error::QmiFailure(0x26, ERR_INVALID_ARG)));
    assert_eq!(client.next_request(&[], &mut buf), Ok(None));
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    client.build_ind_register(&mut buf).unwrap();
    let n = encode_result_resp(2, 0x20, QmiResult::SUCCESS, &mut buf).unwrap();
    assert_eq!(client.on_rx(&buf[..n]), Err(Error::TxnMismatch { expected: 1, got: 2 }));
    assert_eq!(client.next_request(&[], &mut buf), Ok(None));
}

#[test]
fn missing_msa_map_and_changed_bdf_length_stop_before_the_next_segment() {
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    let mut buf = [0u8; 6400];
    client.stage = Stage::WaitMsaInfo;
    client.build_msa_info(&mut buf).unwrap();
    let n = encode_result_resp(1, 0x2d, QmiResult::SUCCESS, &mut buf).unwrap();
    assert!(matches!(client.on_rx(&buf[..n]), Err(Error::Qmi(qmi::Error::MalformedTlv))));
    assert!(matches!(client.stage, Stage::Failed(_)));
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    client.stage = Stage::NeedBdf;
    assert_eq!(client.build_bdf_segment(&[], &mut buf), Err(Error::InvalidState));
    client.build_bdf_segment(&[0; 6145], &mut buf).unwrap();
    let n = encode_result_resp(1, 0x25, QmiResult::SUCCESS, &mut buf).unwrap();
    client.on_rx(&buf[..n]).unwrap();
    assert_eq!(client.build_bdf_segment(&[0; 12], &mut buf), Err(Error::InvalidState));
}

#[test]
fn malformed_or_duplicate_success_cannot_advance_wlfw() {
    for body in [&[2,4,0,0,0,0,0,2,4,0,1,0,1,0][..], &[2,5,0,0,0,0,0,0], &[2,4,0,0,0,0,0,0]] {
        let mut c = WlfwClient::new(0x8870_0000, 0x20_0000);
        c.build_ind_register(&mut [0; 64]).unwrap();
        let mut pkt = vec![2,1,0,0x20,0,if body.len() == 8 && body[1] == 4 { 7 } else { body.len() as u8 },0];
        pkt.extend_from_slice(body);
        assert!(matches!(c.on_rx(&pkt), Err(Error::Qmi(qmi::Error::MalformedTlv))));
        assert!(matches!(c.stage, Stage::Failed(_)));
    }
}

fn query_mac(client: &mut WlfwClient) {
    let mut req = [0; 16];
    let n = client.build_dms_request(&mut req).unwrap();
    assert_eq!(&req[..n], &[0, 1, 0, 0x5c, 0, 7, 0, 1, 4, 0, 0, 0, 0, 0]);
    assert_eq!(client.next_request(&[], &mut req), Ok(None));
    assert_eq!(client.build_dms_request(&mut req), Err(Error::InvalidState));
    client.on_dms_rx(&VALID_DMS).unwrap();
    assert_eq!(client.stage, Stage::NeedMac);
    assert_eq!(client.mission_address(), None);
}

const VALID_DMS: [u8; 24] = [
    2, 1, 0, 0x5c, 0, 17, 0, 2, 4, 0, 0, 0, 0, 0, 0x10, 7, 0, 6, 2, 17, 34, 51, 68, 85,
];

fn waiting_for_dms() -> WlfwClient {
    let mut client = WlfwClient::new(0x8870_0000, 0x20_0000);
    assert!(client.build_dms_request(&mut [0; 16]).is_err());
    client.stage = Stage::WaitFwReady;
    client.fw_ready_seen = true;
    assert_eq!(client.next_request(&[], &mut [0; 640]), Ok(None));
    client.build_dms_request(&mut [0; 16]).unwrap();
    client
}

#[test]
fn dms_rejects_wrong_service_duplicate_truncated_and_invalid_identity() {
    assert!(waiting_for_dms().on_rx(&VALID_DMS).is_err());
    let mut bad = Vec::new();
    for len in 0..VALID_DMS.len() { bad.push(VALID_DMS[..len].to_vec()); }
    for offset in 0..19 {
        let mut msg = VALID_DMS.to_vec();
        msg[offset] ^= 1;
        bad.push(msg);
    }
    for extra in [&VALID_DMS[14..], &VALID_DMS[7..14]] {
        let mut msg = VALID_DMS.to_vec();
        msg.extend_from_slice(extra);
        msg[5] += extra.len() as u8;
        bad.push(msg);
    }
    let mut zero = VALID_DMS.to_vec();
    zero[18..].fill(0);
    bad.push(zero);
    for msg in bad {
        let mut client = waiting_for_dms();
        assert!(client.on_dms_rx(&msg).is_err());
        assert!(matches!(client.stage, Stage::Failed(_)));
        assert_eq!(client.mission_address(), None);
        assert_eq!(client.next_request(&[], &mut [0; 640]), Ok(None));
    }
}

#[test]
fn dms_address_needs_an_acknowledged_wlfw_mac_command() {
    for refused in [true, false] {
        let mut client = waiting_for_dms();
        client.on_dms_rx(&VALID_DMS).unwrap();
        let mut req = [0; 640];
        let n = client.next_request(&[], &mut req).unwrap().unwrap();
        assert_eq!(&req[..n], &[0, 1, 0, 0x33, 0, 9, 0, 16, 6, 0, 2, 17, 34, 51, 68, 85]);
        assert_eq!(client.next_request(&[], &mut req), Ok(None));
        let (mid, result) = if refused { (0x33, QmiResult::failure(1)) } else { (0x23, QmiResult::SUCCESS) };
        let n = encode_result_resp(1, mid, result, &mut req).unwrap();
        assert!(client.on_rx(&req[..n]).is_err());
        assert_eq!(client.mission_address(), None);
        assert_eq!(client.next_request(&[], &mut req), Ok(None));
    }
}

#[test]
fn malformed_capabilities_cannot_select_the_default_board() {
    for (tag, len, duplicate) in [(0x10, 7, false), (0x11, 3, false), (0x11, 4, true),
                                  (0x12, 5, false), (0x13, 3, false), (0x13, 4, true)] {
        let mut client = WlfwClient::new(0x88700000, 0x200000);
        client.stage = Stage::WaitCap;
        let mut buf = [0; 128];
        let n = client.build_cap(&mut buf).unwrap();
        let tx = TlvReader::parse(&buf[..n]).unwrap().0.txn_id;
        let mut w = TlvWriter::new(&mut buf, MsgType::Response, tx, MSG_CAP).unwrap();
        w.result(QmiResult::SUCCESS).unwrap();
        w.bytes(tag, &[0; 8][..len]).unwrap();
        if duplicate { w.bytes(tag, &[0; 8][..len]).unwrap(); }
        let n = w.finish().unwrap();
        assert!(client.on_rx(&buf[..n]).is_err());
        assert!(matches!(client.stage, Stage::Failed(_)));
    }
}


#[test]
fn modem_boot_deadlines_cover_discovery_silence_and_the_whole_address_exchange() {
    let start = usize::MAX - 9;
    let mut boot = wlfw::BootTimer::new(start);
    assert!(!boot.expired(Stage::Init, false, start.wrapping_add(34_999)));
    assert!(boot.expired(Stage::Init, false, start.wrapping_add(35_000)));
    let mut boot = wlfw::BootTimer::new(0);
    assert!(!boot.expired(Stage::WaitCap, false, 32_000));
    assert!(boot.expired(Stage::WaitCap, false, 42_000));
    let mut boot = wlfw::BootTimer::new(0);
    assert!(!boot.expired(Stage::WaitFwReady, true, 2_000));
    assert!(!boot.expired(Stage::WaitDms, false, 6_000));
    assert!(!boot.expired(Stage::NeedMac, false, 9_000));
    assert!(boot.expired(Stage::WaitMac, false, 12_000));
    let mut boot = wlfw::BootTimer::new(0);
    for (i, stage) in [Stage::WaitIndRegister, Stage::WaitMsaInfo, Stage::WaitMsaReady, Stage::WaitCap].into_iter().enumerate() {
        assert!(!boot.expired(stage, false, 33_000 + 7_000 * i));
    }
    assert!(boot.expired(Stage::NeedBdf, false, 60_000));
    let mut ready = wlfw::BootTimer::new(0);
    assert!(!ready.expired(Stage::MissionReady, false, 600_000));
}
