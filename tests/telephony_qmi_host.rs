//! End-to-end host tests for QMI DMS, UIM, NAS, and WMS clients over `qcom_ipc` QRTR/QMI
//! against a synthetic modem model (100005-MOB-0047).
//! Uses synthetic IMEIs, operators, and phone numbers only; no real device data.
extern crate alloc;

#[path = "../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../qcom_ipc/src/qmi.rs"]
pub mod qmi;
#[path = "../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;

mod qcom_ipc {
    pub use crate::qmi;
}

#[path = "../telephony/src/pdu.rs"]
mod pdu;
#[path = "../telephony/src/dms.rs"]
mod dms;
#[path = "../telephony/src/uim.rs"]
mod uim;
#[path = "../telephony/src/nas.rs"]
mod nas;
#[path = "../telephony/src/wms.rs"]
mod wms;

use dms::OperatingMode;
use nas::{Rat, RegState};
use pdu::{decode_deliver, decode_submit, encode_submit, encode_tp_address, encode_ucs2, MultipartAssembler};
use qmi::{MsgType, QmiResult, SubReader, TlvReader, TlvWriter, TxnAlloc, ERR_INTERNAL, ERR_MALFORMED_MSG};
use qrtr::{encode_instance, CtrlMsg, Router, RxEvent, ServiceEntry, LOCAL_NODE_AP};
use uim::SimState;
use wms::EventReport;

const MODEM_NODE: u32 = 0;
const PORT_DMS: u32 = 0x1002;
const PORT_NAS: u32 = 0x1003;
const PORT_WMS: u32 = 0x1005;
const PORT_UIM: u32 = 0x100B;

/// Synthetic modem QMI responder for DMS, UIM, NAS, and WMS.
struct MockModem {
    mode: u8,
    pin_expected: &'static str,
    pin_verified: bool,
    pin_retries: u8,
    sent_pdus: Vec<Vec<u8>>,
    stored_pdus: Vec<(u32, u8, Vec<u8>)>,
    acked_txns: Vec<(u32, bool)>,
    next_wms_msg_id: u16,
}

impl MockModem {
    fn new() -> Self {
        Self {
            mode: 0, // Online
            pin_expected: "2468",
            pin_verified: false,
            pin_retries: 3,
            sent_pdus: Vec::new(),
            stored_pdus: Vec::new(),
            acked_txns: Vec::new(),
            next_wms_msg_id: 100,
        }
    }

    fn announce_services(&self, router: &mut Router) {
        let mut wire = [0u8; 128];
        for (svc, port) in [
            (dms::SERVICE_ID, PORT_DMS),
            (nas::SERVICE_ID, PORT_NAS),
            (wms::SERVICE_ID, PORT_WMS),
            (uim::SERVICE_ID, PORT_UIM),
        ] {
            let entry = ServiceEntry {
                service: svc,
                instance: encode_instance(1, 0),
                node: MODEM_NODE,
                port,
            };
            let n = qrtr::encode_ctrl(&CtrlMsg::NewServer(entry), MODEM_NODE, LOCAL_NODE_AP, &mut wire).unwrap();
            let ev = router.on_rx(&wire[..n]).unwrap();
            assert!(matches!(ev, RxEvent::Control(CtrlMsg::NewServer(_))));
        }
    }

    /// Routes a QRTR wire packet from AP to the appropriate modem QMI service and returns a QRTR reply packet.
    fn exchange(&mut self, router: &mut Router, tx_wire: &[u8]) -> Vec<u8> {
        let (hdr, payload) = qrtr::decode_packet(tx_wire).unwrap();
        let mut resp_qmi = vec![0u8; 1024];
        let rlen = match hdr.dst_port {
            PORT_DMS => self.handle_dms(payload, &mut resp_qmi),
            PORT_UIM => self.handle_uim(payload, &mut resp_qmi),
            PORT_NAS => self.handle_nas(payload, &mut resp_qmi),
            PORT_WMS => self.handle_wms(payload, &mut resp_qmi),
            other => panic!("unexpected modem dst_port {:#x}", other),
        };
        let reply_hdr = qrtr::Header {
            version: qrtr::VERSION_1,
            pkt_type: qrtr::PKT_DATA,
            src_node: MODEM_NODE,
            src_port: hdr.dst_port,
            confirm_rx: 0,
            size: rlen as u32,
            dst_node: hdr.src_node,
            dst_port: hdr.src_port,
        };
        let mut rx_wire = vec![0u8; 1100];
        let wn = qrtr::encode_packet(&reply_hdr, &resp_qmi[..rlen], &mut rx_wire).unwrap();
        match router.on_rx(&rx_wire[..wn]).unwrap() {
            RxEvent::Data { payload, .. } => payload.to_vec(),
            other => panic!("expected RxEvent::Data, got {:?}", other),
        }
    }

    fn handle_dms(&mut self, req: &[u8], out: &mut [u8]) -> usize {
        let (hdr, r) = TlvReader::parse(req).unwrap();
        let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id).unwrap();
        match hdr.msg_id {
            dms::MSG_GET_REV_ID => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.str(0x01, "QTANG2-MOCK-REV-1.0").unwrap();
            }
            dms::MSG_GET_IDS => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.str(0x11, "350000000000006").unwrap(); // synthetic Luhn-valid IMEI
            }
            dms::MSG_GET_OPERATING_MODE => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.u8(0x01, self.mode).unwrap();
            }
            dms::MSG_SET_OPERATING_MODE => {
                if let Some(m) = r.find_u8(0x01) {
                    self.mode = m;
                    w.result(QmiResult::SUCCESS).unwrap();
                } else {
                    w.result(QmiResult::failure(ERR_MALFORMED_MSG)).unwrap();
                }
            }
            _ => {
                w.result(QmiResult::failure(ERR_INTERNAL)).unwrap();
            }
        }
        w.finish().unwrap()
    }

    fn write_card_status_tlv(w: &mut TlvWriter<'_>, app_state: u8, pin_retries: u8) {
        w.write_tlv(0x10, |sub| {
            sub.u16(0x0000)?; // index_gw_primary = card 0, app 0
            sub.u16(0xFFFF)?;
            sub.u16(0xFFFF)?;
            sub.u16(0xFFFF)?;
            sub.u8(1)?; // num_cards = 1
            sub.u8(1)?; // card_state = Present
            sub.u8(0)?; // upin_state
            sub.u8(0)?; // upin_retries
            sub.u8(0)?; // upuk_retries
            sub.u8(0)?; // error_code
            sub.u8(1)?; // num_apps = 1
            sub.u8(2)?; // app_type = USIM
            sub.u8(app_state)?;
            sub.u8(0)?; // perso_state
            sub.u8(0)?; // perso_feature
            sub.u8(0)?; // perso_retries
            sub.u8(0)?; // perso_unblock_retries
            sub.u8(4)?; // aid_len
            sub.bytes(&[0xA0, 0x00, 0x00, 0x00])?;
            sub.u8(0)?; // upin_replaces_pin1
            sub.u8(if app_state == 5 { 2 } else { 1 })?; // pin1_state
            sub.u8(pin_retries)?;
            sub.u8(10)?; // puk1_retries
            sub.u8(0)?; // pin2_state
            sub.u8(3)?; // pin2_retries
            sub.u8(10)?; // puk2_retries
            Ok(())
        })
        .unwrap();
    }

    fn handle_uim(&mut self, req: &[u8], out: &mut [u8]) -> usize {
        let (hdr, r) = TlvReader::parse(req).unwrap();
        let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id).unwrap();
        match hdr.msg_id {
            uim::MSG_GET_CARD_STATUS => {
                w.result(QmiResult::SUCCESS).unwrap();
                let app_state = if self.pin_verified { 5 } else { 2 };
                Self::write_card_status_tlv(&mut w, app_state, self.pin_retries);
            }
            uim::MSG_VERIFY_PIN => {
                let raw = r.find(0x02).unwrap();
                let mut sr = SubReader::new(raw);
                let _pin_id = sr.u8().unwrap();
                let pin_str = sr.str_u8().unwrap();
                if pin_str == self.pin_expected {
                    self.pin_verified = true;
                    self.pin_retries = 3;
                    w.result(QmiResult::SUCCESS).unwrap();
                } else {
                    self.pin_retries = self.pin_retries.saturating_sub(1);
                    w.result(QmiResult::failure(12)).unwrap(); // QMI_ERR_INCORRECT_PIN
                    w.bytes(0x10, &[self.pin_retries, 10]).unwrap();
                }
            }
            _ => {
                w.result(QmiResult::failure(ERR_INTERNAL)).unwrap();
            }
        }
        w.finish().unwrap()
    }

    fn handle_nas(&mut self, req: &[u8], out: &mut [u8]) -> usize {
        let (hdr, _r) = TlvReader::parse(req).unwrap();
        let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id).unwrap();
        match hdr.msg_id {
            nas::MSG_INDICATION_REGISTER => {
                w.result(QmiResult::SUCCESS).unwrap();
            }
            nas::MSG_GET_SIGNAL_STRENGTH => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| {
                    sub.u8((-73i8) as u8)?;
                    sub.u8(0x08)?; // LTE
                    Ok(())
                })
                .unwrap();
            }
            nas::MSG_GET_SERVING_SYSTEM => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| {
                    sub.u8(1)?; // Registered
                    sub.u8(1)?; // CS attached
                    sub.u8(1)?; // PS attached
                    sub.u8(1)?; // 3GPP
                    sub.u8(1)?; // 1 radio interface
                    sub.u8(0x08)?; // LTE
                    Ok(())
                })
                .unwrap();
                w.u8(0x10, 1).unwrap(); // Home
                w.write_tlv(0x12, |sub| {
                    sub.u16(250)?;
                    sub.u16(99)?;
                    sub.str_u8("MIND-TEST")
                })
                .unwrap();
            }
            nas::MSG_GET_HOME_NETWORK => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| {
                    sub.u16(250)?;
                    sub.u16(99)?;
                    sub.str_u8("MIND-HOME")
                })
                .unwrap();
            }
            _ => {
                w.result(QmiResult::failure(ERR_INTERNAL)).unwrap();
            }
        }
        w.finish().unwrap()
    }

    fn handle_wms(&mut self, req: &[u8], out: &mut [u8]) -> usize {
        let (hdr, r) = TlvReader::parse(req).unwrap();
        let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id).unwrap();
        match hdr.msg_id {
            wms::MSG_SET_EVENT_REPORT => {
                w.result(QmiResult::SUCCESS).unwrap();
            }
            wms::MSG_GET_SMSC_ADDRESS => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| {
                    sub.bytes(b"145")?;
                    sub.str_u8("15550000000")
                })
                .unwrap();
            }
            wms::MSG_RAW_SEND => {
                let raw = r.find(0x01).unwrap();
                let mut sr = SubReader::new(raw);
                let fmt = sr.u8().unwrap();
                assert_eq!(fmt, wms::FORMAT_GW_PP);
                let len = sr.u16().unwrap() as usize;
                let pdu = sr.bytes(len).unwrap().to_vec();
                self.sent_pdus.push(pdu);
                let id = self.next_wms_msg_id;
                self.next_wms_msg_id += 1;
                w.result(QmiResult::SUCCESS).unwrap();
                w.u16(0x01, id).unwrap();
            }
            wms::MSG_LIST_MESSAGES => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| {
                    sub.u32(self.stored_pdus.len() as u32)?;
                    for (idx, tag, _) in &self.stored_pdus {
                        sub.u32(*idx)?;
                        sub.u8(*tag)?;
                    }
                    Ok(())
                })
                .unwrap();
            }
            wms::MSG_RAW_READ => {
                let raw = r.find(0x01).unwrap();
                let mut sr = SubReader::new(raw);
                let _storage = sr.u8().unwrap();
                let index = sr.u32().unwrap();
                if let Some((_, tag, pdu)) = self.stored_pdus.iter().find(|(i, _, _)| *i == index) {
                    w.result(QmiResult::SUCCESS).unwrap();
                    w.write_tlv(0x01, |sub| {
                        sub.u8(*tag)?;
                        sub.u8(wms::FORMAT_GW_PP)?;
                        sub.u16(pdu.len() as u16)?;
                        sub.bytes(pdu)
                    })
                    .unwrap();
                } else {
                    w.result(QmiResult::failure(ERR_INTERNAL)).unwrap();
                }
            }
            wms::MSG_DELETE => {
                let index = r.find_u32(0x10).unwrap();
                self.stored_pdus.retain(|(i, _, _)| *i != index);
                w.result(QmiResult::SUCCESS).unwrap();
            }
            wms::MSG_SEND_ACK => {
                let raw = r.find(0x01).unwrap();
                let mut sr = SubReader::new(raw);
                let proto = sr.u8().unwrap();
                assert_eq!(proto, wms::ACK_PROTOCOL_GW);
                let tid = sr.u32().unwrap();
                let ok = sr.bool().unwrap();
                self.acked_txns.push((tid, ok));
                w.result(QmiResult::SUCCESS).unwrap();
            }
            _ => {
                w.result(QmiResult::failure(ERR_INTERNAL)).unwrap();
            }
        }
        w.finish().unwrap()
    }
}

fn send_qmi(router: &mut Router, modem: &mut MockModem, src_port: u32, svc_id: u32, qmi_req: &[u8]) -> Vec<u8> {
    let ep = router.find_service(svc_id).expect("service must be registered in QRTR");
    let mut wire = vec![0u8; 1024];
    let n = router.encode_data(src_port, ep.node, ep.port, false, qmi_req, &mut wire).unwrap();
    modem.exchange(router, &wire[..n])
}

#[test]
fn dms_uim_nas_end_to_end_over_qrtr() {
    let mut router = Router::new(LOCAL_NODE_AP);
    let mut modem = MockModem::new();
    modem.announce_services(&mut router);

    let mut txns = TxnAlloc::new();
    let mut qbuf = [0u8; 256];
    let dms_port = router.alloc_port();
    let uim_port = router.alloc_port();
    let nas_port = router.alloc_port();

    // DMS: revision, synthetic IMEI, operating mode toggle
    let n = dms::encode_get_rev_id(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, dms_port, dms::SERVICE_ID, &qbuf[..n]);
    assert_eq!(dms::decode_get_rev_id(&resp).unwrap(), "QTANG2-MOCK-REV-1.0");

    let n = dms::encode_get_ids(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, dms_port, dms::SERVICE_ID, &qbuf[..n]);
    let ids = dms::decode_get_ids(&resp).unwrap();
    assert_eq!(ids.imei, "350000000000006");
    assert!(dms::valid_imei_format(&ids.imei));

    let n = dms::encode_set_operating_mode(txns.next(), OperatingMode::LowPower, &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, dms_port, dms::SERVICE_ID, &qbuf[..n]);
    dms::decode_set_operating_mode(&resp).unwrap();

    let n = dms::encode_get_operating_mode(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, dms_port, dms::SERVICE_ID, &qbuf[..n]);
    assert_eq!(dms::decode_get_operating_mode(&resp).unwrap(), OperatingMode::LowPower);

    // UIM: PIN required -> wrong PIN -> right PIN -> Ready + unsolicited CARD_STATUS_IND
    let n = uim::encode_get_card_status(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, uim_port, uim::SERVICE_ID, &qbuf[..n]);
    assert_eq!(uim::decode_get_card_status(&resp).unwrap().primary_summary(), (SimState::PinRequired, 3));

    let n = uim::encode_verify_pin(txns.next(), "9999", &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, uim_port, uim::SERVICE_ID, &qbuf[..n]);
    let wrong = uim::decode_verify_pin(&resp).unwrap();
    assert!(!wrong.verified);
    assert_eq!(wrong.verify_retries_left, Some(2));

    let n = uim::encode_verify_pin(txns.next(), "2468", &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, uim_port, uim::SERVICE_ID, &qbuf[..n]);
    assert!(uim::decode_verify_pin(&resp).unwrap().verified);

    let n = uim::encode_get_card_status(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, uim_port, uim::SERVICE_ID, &qbuf[..n]);
    assert_eq!(uim::decode_get_card_status(&resp).unwrap().primary_summary(), (SimState::Ready, 3));

    // Unsolicited UIM CARD_STATUS_IND
    let mut ind_buf = [0u8; 128];
    let mut w = TlvWriter::new(&mut ind_buf, MsgType::Indication, 0, uim::MSG_CARD_STATUS_IND).unwrap();
    MockModem::write_card_status_tlv(&mut w, 5, 3);
    let ind_len = w.finish().unwrap();
    assert_eq!(uim::decode_card_status_ind(&ind_buf[..ind_len]).unwrap().primary_summary(), (SimState::Ready, 3));

    // NAS: indication register, serving system, signal strength, home network, roaming indication
    let n = nas::encode_indication_register(txns.next(), true, true, &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, nas_port, nas::SERVICE_ID, &qbuf[..n]);
    nas::decode_indication_register(&resp).unwrap();

    let n = nas::encode_get_serving_system(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, nas_port, nas::SERVICE_ID, &qbuf[..n]);
    let ss = nas::decode_get_serving_system(&resp).unwrap();
    assert_eq!(ss.reg_state, RegState::RegisteredHome);
    assert_eq!(ss.rat, Rat::Lte);
    assert_eq!(ss.operator, "MIND-TEST");

    let n = nas::encode_get_signal_strength(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, nas_port, nas::SERVICE_ID, &qbuf[..n]);
    let sig = nas::decode_get_signal_strength(&resp).unwrap();
    assert_eq!(sig.rssi_neg_dbm, 73);
    assert_eq!(sig.rat, Rat::Lte);

    let n = nas::encode_get_home_network(txns.next(), &mut qbuf).unwrap();
    let resp = send_qmi(&mut router, &mut modem, nas_port, nas::SERVICE_ID, &qbuf[..n]);
    let home = nas::decode_get_home_network(&resp).unwrap();
    assert_eq!((home.mcc, home.mnc, home.description.as_str()), (250, 99, "MIND-HOME"));

    // Unsolicited NAS SERVING_SYSTEM_IND (roaming UMTS)
    let mut w = TlvWriter::new(&mut ind_buf, MsgType::Indication, 0, nas::MSG_SERVING_SYSTEM_IND).unwrap();
    w.write_tlv(0x01, |sub| {
        sub.u8(1)?;
        sub.u8(1)?;
        sub.u8(1)?;
        sub.u8(1)?;
        sub.u8(1)?;
        sub.u8(0x05)?; // UMTS
        Ok(())
    })
    .unwrap();
    w.u8(0x10, 0).unwrap(); // Roaming
    let ind_len = w.finish().unwrap();
    let roam = nas::decode_serving_system_ind(&ind_buf[..ind_len]).unwrap();
    assert_eq!(roam.reg_state, RegState::RegisteredRoaming);
    assert_eq!(roam.rat, Rat::Umts);
}

#[test]
fn wms_send_receive_multipart_ack_and_storage_ops() {
    let mut router = Router::new(LOCAL_NODE_AP);
    let mut modem = MockModem::new();
    modem.announce_services(&mut router);

    let mut txns = TxnAlloc::new();
    let mut qbuf = [0u8; 512];
    let wms_port = router.alloc_port();

    // Enable event reports and read SMSC address.
    let n = wms::encode_set_event_report(txns.next(), true, true, &mut qbuf).unwrap();
    wms::decode_set_event_report(&send_qmi(&mut router, &mut modem, wms_port, wms::SERVICE_ID, &qbuf[..n])).unwrap();

    let n = wms::encode_get_smsc_address(txns.next(), &mut qbuf).unwrap();
    let smsc = wms::decode_get_smsc_address(&send_qmi(&mut router, &mut modem, wms_port, wms::SERVICE_ID, &qbuf[..n])).unwrap();
    assert_eq!(smsc, "+15550000000");

    // Send a 2-part Cyrillic SMS over WMS RAW_SEND and verify modem received both segments intact.
    let mut long_cyrillic = String::new();
    for _ in 0..80 {
        long_cyrillic.push('Ж');
    }
    let pdus = encode_submit("+15550101234", &long_cyrillic, 1, 0x55, Some(&smsc)).unwrap();
    assert_eq!(pdus.len(), 2);
    for p in &pdus {
        let n = wms::encode_raw_send(txns.next(), p, &mut qbuf).unwrap();
        let resp = send_qmi(&mut router, &mut modem, wms_port, wms::SERVICE_ID, &qbuf[..n]);
        assert!(wms::decode_raw_send(&resp).unwrap() >= 100);
    }
    assert_eq!(modem.sent_pdus.len(), 2);
    let d1 = decode_submit(&modem.sent_pdus[0], true).unwrap();
    let d2 = decode_submit(&modem.sent_pdus[1], true).unwrap();
    assert_eq!(format!("{}{}", d1.text, d2.text), long_cyrillic);

    // Incoming unsolicited WMS EVENT_REPORT_IND (TransferRouteMt) + SEND_ACK + MultipartAssembler.
    let sender = encode_tp_address("+15550109999").unwrap();
    let mut asm = MultipartAssembler::new(4);
    for (seq, chunk, wms_tid) in [(2u8, "world!", 7002u32), (1u8, "Hello ", 7001u32)] {
        let mut ud = vec![0x05, 0x00, 0x03, 0x99, 2, seq];
        ud.extend_from_slice(&encode_ucs2(chunk));
        let mut deliver = vec![0x00, 0x44];
        deliver.extend_from_slice(&sender);
        deliver.extend_from_slice(&[0x00, 0x08, 0x62, 0x21, 0x31, 0x81, 0x50, 0x00, 0x00, ud.len() as u8]);
        deliver.extend_from_slice(&ud);

        let mut ind_buf = [0u8; 512];
        let mut w = TlvWriter::new(&mut ind_buf, MsgType::Indication, 0, wms::MSG_EVENT_REPORT_IND).unwrap();
        w.write_tlv(0x11, |sub| {
            sub.u8(0)?; // ack_required = true
            sub.u32(wms_tid)?;
            sub.u8(wms::FORMAT_GW_PP)?;
            sub.u16(deliver.len() as u16)?;
            sub.bytes(&deliver)
        })
        .unwrap();
        let ind_len = w.finish().unwrap();

        match wms::decode_event_report_ind(&ind_buf[..ind_len]).unwrap() {
            EventReport::TransferRouteMt { ack_required, transaction_id, format, pdu } => {
                assert!(ack_required);
                assert_eq!(format, wms::FORMAT_GW_PP);
                let parsed = decode_deliver(&pdu, true).unwrap();
                let res = asm.push(parsed).unwrap();
                // Send WMS ACK back to modem.
                let n = wms::encode_send_ack(txns.next(), transaction_id, true, &mut qbuf).unwrap();
                wms::decode_send_ack(&send_qmi(&mut router, &mut modem, wms_port, wms::SERVICE_ID, &qbuf[..n])).unwrap();
                if seq == 1 {
                    let complete = res.expect("second arriving part completes message");
                    assert_eq!(complete.body, "Hello world!");
                    assert_eq!(complete.parts, 2);
                } else {
                    assert!(res.is_none());
                }
            }
            other => panic!("unexpected event {:?}", other),
        }
    }
    assert_eq!(modem.acked_txns, vec![(7002, true), (7001, true)]);

    // Storage operations: LIST_MESSAGES -> RAW_READ -> DELETE
    modem.stored_pdus.push((5, 0x01, modem.sent_pdus[0].clone()));
    let n = wms::encode_list_messages(txns.next(), wms::STORAGE_UIM, None, &mut qbuf).unwrap();
    let list = wms::decode_list_messages(&send_qmi(&mut router, &mut modem, wms_port, wms::SERVICE_ID, &qbuf[..n])).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].memory_index, 5);

    let n = wms::encode_raw_read(txns.next(), wms::STORAGE_UIM, 5, &mut qbuf).unwrap();
    let read = wms::decode_raw_read(&send_qmi(&mut router, &mut modem, wms_port, wms::SERVICE_ID, &qbuf[..n])).unwrap();
    assert_eq!(read.pdu, modem.sent_pdus[0]);

    let n = wms::encode_delete(txns.next(), wms::STORAGE_UIM, 5, &mut qbuf).unwrap();
    wms::decode_delete(&send_qmi(&mut router, &mut modem, wms_port, wms::SERVICE_ID, &qbuf[..n])).unwrap();
    assert!(modem.stored_pdus.is_empty());
}
