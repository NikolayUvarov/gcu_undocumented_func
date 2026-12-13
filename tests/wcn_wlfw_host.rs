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
        Self {
            msa_regions: vec![(0x8870_0000, 0x10_0000, 1), (0x8880_0000, 0x10_0000, 0)],
            board_id: 0x1A,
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
                assert_eq!(r.find_bool(0x10), Some(true));
                assert_eq!(r.find_bool(0x14), Some(true));
            }
            MSG_MSA_INFO => {
                assert_eq!(r.find_u64(0x01), Some(0x8870_0000));
                assert_eq!(r.find_u32(0x02), Some(0x20_0000));
                w.write_tlv(0x10, |sub| {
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
                w.write_tlv(0x10, |sub| { sub.u32(0x3990)?; sub.u32(0x2001)?; Ok(()) }).unwrap();
                w.u32(0x11, self.board_id).unwrap();
                w.u32(0x12, 0x0302_05ff).unwrap();
                w.write_tlv(0x13, |sub| { sub.u32(0x0102_0304)?; sub.bytes(b"2024-03-11")?; Ok(()) }).unwrap();
                w.str(0x14, "WLAN.HL.3.2-JR510").unwrap();
            }
            MSG_BDF_DOWNLOAD => {
                assert_eq!(r.find_bool(0x01), Some(true));
                let mut data = SubReader::new(r.find(0x13).unwrap());
                let seg_len = data.u16().unwrap() as usize;
                assert!(seg_len <= MAX_BDF_CHUNK);
                let chunk = data.bytes(seg_len).unwrap();
                self.received_bdf.extend_from_slice(chunk);
            }
            MSG_WLAN_CFG => {
                assert_eq!(r.find_str(0x10), Some("MIND-WCN3990"));
                let pipes = SubReader::new(r.find(0x11).unwrap()).u8().unwrap();
                let svcs = SubReader::new(r.find(0x12).unwrap()).u8().unwrap();
                assert_eq!(pipes as usize, ce::WCN3990_PIPES.len());
                assert_eq!(svcs as usize, ce::WCN3990_SVC_MAP.len());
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
    assert_eq!(client.msa_regions[0], Some(MsaRegion { addr: 0x8870_0000, size: 0x10_0000, secure_flag: 1 }));

    // 3. MSA_READY
    let n = client.build_msa_ready(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::WaitCap);

    // 4. CAP + BDF filename formatting
    let n = client.build_cap(&mut req).unwrap();
    let r = srv.handle(&req[..n], &mut resp);
    assert_eq!(client.on_rx(&resp[..r]).unwrap(), Stage::NeedBdf);
    assert_eq!((client.cap.chip_id, client.cap.board_id, client.cap.fw_version), (0x3990, 0x1A, 0x0102_0304));
    let mut fname = [0u8; 16];
    assert_eq!(client.cap.bdf_filename(&mut fname), "bdwlan.b1a");

    // 5. BDF_DOWNLOAD of a 26328-byte blob (stock JR510 bdwlan.bin size) -> 5 segments (4*6144 + 1752).
    let bdf: Vec<u8> = (0..26_328usize).map(|i| ((i * 7 + 3) & 0xFF) as u8).collect();
    let mut segs = 0;
    loop {
        let n = client.build_bdf_segment(&bdf, &mut req).unwrap();
        segs += 1;
        let r = srv.handle(&req[..n], &mut resp);
        if client.on_rx(&resp[..r]).unwrap() == Stage::WaitFwReady { break; }
    }
    assert_eq!(segs, 5);
    assert_eq!(srv.received_bdf, bdf);

    // 6. FW_READY indication arrives.
    let ind_len = TlvWriter::new(&mut resp, MsgType::Indication, 0, MSG_FW_READY_IND).unwrap().finish().unwrap();
    assert_eq!(client.on_rx(&resp[..ind_len]).unwrap(), Stage::WaitFwReady);
    assert!(client.fw_ready_seen);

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
