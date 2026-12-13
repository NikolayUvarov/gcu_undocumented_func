//! Host tests for `TelephonyCore` (badge authority, audit logging, PIN privacy, SMS + multipart
//! handling, EFS sync guards) and the `sms` console command parser/formatter/sanitizer (100005-MOB-0047).
extern crate alloc;

#[path = "../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../qcom_ipc/src/qmi.rs"]
pub mod qmi;
#[path = "../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;

mod qcom_ipc {
    pub use crate::{qmi, qrtr};
}

#[path = "../telephony/src/pdu.rs"]
mod pdu;
#[path = "../telephony/src/rmtfs.rs"]
mod rmtfs;
#[path = "../telephony/src/dms.rs"]
mod dms;
#[path = "../telephony/src/uim.rs"]
mod uim;
#[path = "../telephony/src/nas.rs"]
mod nas;
#[path = "../telephony/src/wms.rs"]
mod wms;
#[path = "../telephony/src/service.rs"]
mod service;

#[path = "../sms/src/cli.rs"]
pub mod cli;
#[path = "../sms/src/demo.rs"]
pub mod demo;

use dms::OperatingMode;
use pdu::{encode_tp_address, encode_ucs2};
use qmi::{MsgType, QmiResult, SubReader, TlvReader, TlvWriter};
use rmtfs::{PartitionImage, RmtfsServer, SyncSink, WriteBackPolicy, SECTOR_SIZE};
use service::{
    QmiTransport, ServiceError, TelephonyCore, BADGE_EFS_SYNC, BADGE_READ, BADGE_SIM_PIN,
    BADGE_SMS_SEND,
};
use uim::SimState;

struct FakeModemTransport {
    mode: u8,
    pin_ok: bool,
    sent_count: usize,
    acks: Vec<u32>,
}

impl FakeModemTransport {
    fn new() -> Self { Self { mode: 0, pin_ok: false, sent_count: 0, acks: Vec::new() } }
}

impl QmiTransport for FakeModemTransport {
    fn transact(&mut self, service_id: u32, qmi_req: &[u8]) -> Result<Vec<u8>, ServiceError> {
        let (hdr, r) = TlvReader::parse(qmi_req).map_err(|_| ServiceError::Failed)?;
        let mut out = vec![0u8; 512];
        let mut w = TlvWriter::new(&mut out, MsgType::Response, hdr.txn_id, hdr.msg_id).unwrap();
        match (service_id, hdr.msg_id) {
            (dms::SERVICE_ID, dms::MSG_GET_OPERATING_MODE) => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.u8(0x01, self.mode).unwrap();
            }
            (dms::SERVICE_ID, dms::MSG_SET_OPERATING_MODE) => {
                self.mode = r.find_u8(0x01).unwrap();
                w.result(QmiResult::SUCCESS).unwrap();
            }
            (dms::SERVICE_ID, dms::MSG_GET_REV_ID) => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.str(0x01, "SYNTHETIC-REV").unwrap();
            }
            (dms::SERVICE_ID, dms::MSG_GET_IDS) => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.str(0x11, "350000000000006").unwrap();
            }
            (uim::SERVICE_ID, uim::MSG_GET_CARD_STATUS) => {
                w.result(QmiResult::SUCCESS).unwrap();
                let st = if self.pin_ok { 5u8 } else { 2u8 };
                w.write_tlv(0x10, |sub| {
                    sub.u16(0)?; sub.u16(0xFFFF)?; sub.u16(0xFFFF)?; sub.u16(0xFFFF)?;
                    sub.u8(1)?; sub.u8(1)?; sub.u8(0)?; sub.u8(0)?; sub.u8(0)?; sub.u8(0)?; sub.u8(1)?;
                    sub.u8(2)?; sub.u8(st)?; sub.u8(0)?; sub.u8(0)?; sub.u8(0)?; sub.u8(0)?;
                    sub.u8(0)?; sub.u8(0)?; sub.u8(1)?; sub.u8(3)?; sub.u8(10)?; sub.u8(0)?; sub.u8(3)?; sub.u8(10)
                }).unwrap();
            }
            (uim::SERVICE_ID, uim::MSG_VERIFY_PIN) => {
                let mut sr = SubReader::new(r.find(0x02).unwrap());
                let _ = sr.u8().unwrap();
                if sr.str_u8().unwrap() == "1234" {
                    self.pin_ok = true;
                    w.result(QmiResult::SUCCESS).unwrap();
                } else {
                    w.result(QmiResult::failure(12)).unwrap();
                    w.bytes(0x10, &[2, 10]).unwrap();
                }
            }
            (nas::SERVICE_ID, nas::MSG_GET_SERVING_SYSTEM) => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| { sub.u8(1)?; sub.u8(1)?; sub.u8(1)?; sub.u8(1)?; sub.u8(1)?; sub.u8(0x08) }).unwrap();
                w.u8(0x10, 1).unwrap();
                w.write_tlv(0x12, |sub| { sub.u16(250)?; sub.u16(1)?; sub.str_u8("SYNTH-NET") }).unwrap();
            }
            (nas::SERVICE_ID, nas::MSG_GET_SIGNAL_STRENGTH) => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| { sub.u8((-68i8) as u8)?; sub.u8(0x08) }).unwrap();
            }
            (wms::SERVICE_ID, wms::MSG_GET_SMSC_ADDRESS) => {
                w.result(QmiResult::SUCCESS).unwrap();
                w.write_tlv(0x01, |sub| { sub.bytes(b"145")?; sub.str_u8("15550000000") }).unwrap();
            }
            (wms::SERVICE_ID, wms::MSG_RAW_SEND) => {
                self.sent_count += 1;
                w.result(QmiResult::SUCCESS).unwrap();
                w.u16(0x01, self.sent_count as u16).unwrap();
            }
            (wms::SERVICE_ID, wms::MSG_SEND_ACK) => {
                let mut sr = SubReader::new(r.find(0x01).unwrap());
                let _ = sr.u8().unwrap();
                self.acks.push(sr.u32().unwrap());
                w.result(QmiResult::SUCCESS).unwrap();
            }
            _ => { w.result(QmiResult::failure(3)).unwrap(); }
        }
        let n = w.finish().unwrap();
        out.truncate(n);
        Ok(out)
    }
}

struct DummySink { count: usize }
impl SyncSink for DummySink {
    fn write_partition(&mut self, _name: &str, _data: &[u8], _sha256_hex: &str) -> Result<(), &'static str> {
        self.count += 1;
        Ok(())
    }
}

fn make_core(policy: WriteBackPolicy) -> TelephonyCore<FakeModemTransport> {
    let mut fs1 = PartitionImage::new("/boot/modem_fs1", "modemst1", false, vec![0xAA; 2 * SECTOR_SIZE]);
    fs1.dirty = true;
    let fsg = PartitionImage::new("/boot/modem_fsg", "fsg", true, vec![0xBB; 2 * SECTOR_SIZE]);
    let rmtfs = RmtfsServer::new(policy, 0x8A00_0000, 4 * SECTOR_SIZE, vec![fs1, fsg]);
    TelephonyCore::new(FakeModemTransport::new(), rmtfs)
}

#[test]
fn badge_authority_and_audit_logging_enforced() {
    let mut core = make_core(WriteBackPolicy::ExplicitLoggedSync);
    let mut sink = DummySink { count: 0 };

    // Badge 0 is refused everywhere (MC-3.1).
    assert_eq!(core.status(0, 10), Err(ServiceError::Denied));
    assert_eq!(core.send_sms(0, 10, "+15550100", "hi"), Err(ServiceError::Denied));
    assert_eq!(core.unlock_pin(0, 10, "1234"), Err(ServiceError::Denied));
    assert_eq!(core.sync_efs(0, 10, "modemst1", &mut sink), Err(ServiceError::Denied));

    // Read-only badge may read status & EFS, cannot send SMS, unlock PIN, or sync EFS.
    let st = core.status(BADGE_READ, 11).unwrap();
    assert_eq!(st.operator, "SYNTH-NET");
    assert!(!st.emergency_calls_supported);
    assert_eq!(core.send_sms(BADGE_READ, 11, "+15550100", "hi"), Err(ServiceError::Denied));
    assert_eq!(core.unlock_pin(BADGE_READ, 11, "1234"), Err(ServiceError::Denied));
    assert_eq!(core.sync_efs(BADGE_READ, 11, "modemst1", &mut sink), Err(ServiceError::Denied));

    // PIN unlock requires BADGE_SIM_PIN and NEVER logs the PIN digits.
    assert_eq!(core.unlock_pin(BADGE_SIM_PIN, 12, "9999"), Err(ServiceError::PinIncorrect));
    assert_eq!(core.unlock_pin(BADGE_SIM_PIN, 12, "1234"), Ok(SimState::Ready));
    assert!(core.audit_log().iter().all(|l| !l.contains("1234") && !l.contains("9999")));

    // Radio toggle requires BADGE_SIM_PIN.
    assert_eq!(core.set_radio(BADGE_SIM_PIN, 12, false), Ok(OperatingMode::LowPower));

    // Sending SMS requires BADGE_SMS_SEND, logs recipient/parts/bytes (MC-10.3), never logs body.
    let secret_body = "TOP-SECRET-SMS-CONTENT";
    let id = core.send_sms(BADGE_SMS_SEND, 13, "+15550199", secret_body).unwrap();
    assert_eq!(id, 1);
    assert!(core.audit_log().iter().any(|l| l.contains("SMS SENT") && l.contains("+15550199")));
    assert!(core.audit_log().iter().all(|l| !l.contains(secret_body)));

    // EFS sync requires BADGE_EFS_SYNC; fsg is still refused even with BADGE_EFS_SYNC.
    assert_eq!(core.sync_efs(BADGE_EFS_SYNC, 14, "fsg", &mut sink), Err(ServiceError::Denied));
    let digest = core.sync_efs(BADGE_EFS_SYNC, 14, "modemst1", &mut sink).unwrap();
    assert_eq!(digest.len(), 64);
    assert_eq!(sink.count, 1);
}

#[test]
fn incoming_wms_indication_and_sms_list_read_delete() {
    let mut core = make_core(WriteBackPolicy::RamOnly);
    let sender = encode_tp_address("+15550108888").unwrap();
    let ud = encode_ucs2("Привет!");
    let mut deliver = vec![0x00, 0x04];
    deliver.extend_from_slice(&sender);
    deliver.extend_from_slice(&[0x00, 0x08, 0x62, 0x21, 0x31, 0x81, 0x55, 0x00, 0x00, ud.len() as u8]);
    deliver.extend_from_slice(&ud);

    let mut ind = [0u8; 256];
    let mut w = TlvWriter::new(&mut ind, MsgType::Indication, 0, wms::MSG_EVENT_REPORT_IND).unwrap();
    w.write_tlv(0x11, |sub| {
        sub.u8(0)?; // ack required
        sub.u32(4242)?;
        sub.u8(wms::FORMAT_GW_PP)?;
        sub.u16(deliver.len() as u16)?;
        sub.bytes(&deliver)
    }).unwrap();
    let len = w.finish().unwrap();

    let id = core.handle_wms_indication(&ind[..len]).unwrap().unwrap();
    assert_eq!(core.transport.acks, vec![4242]);

    let list = core.list_sms(BADGE_READ, 20, 0).unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].unread);

    let msg = core.read_sms(BADGE_READ, 20, id).unwrap();
    assert_eq!(msg.body, "Привет!");
    assert!(!msg.unread);

    assert_eq!(core.delete_sms(BADGE_READ, 20, id), Err(ServiceError::Denied));
    core.delete_sms(BADGE_SMS_SEND, 20, id).unwrap();
    assert!(core.list_sms(BADGE_READ, 20, 0).unwrap().is_empty());
}

#[test]
fn sms_cli_parse_demo_and_sanitize_untrusted_text() {
    use cli::{Command, EXIT_OK};
    use demo::DemoClient;

    let (demo, cmd) = cli::parse("sms --demo send +15550101 Hello from MIND!").unwrap();
    assert!(demo);
    assert_eq!(cmd, Command::Send { to: "+15550101".into(), body: "Hello from MIND!".into() });

    let mut client = DemoClient::new();
    let (code, st_out) = cli::run(&Command::Status, &mut client);
    assert_eq!(code, EXIT_OK);
    assert!(st_out.contains("NOT SUPPORTED (MC-12.3)"));

    let (code, sent_out) = cli::run(&cmd, &mut client);
    assert_eq!(code, EXIT_OK);
    assert!(sent_out.contains("sent sms #2"));

    // Control characters (ANSI ESC \x1b, BEL \x07) in untrusted SMS text must be neutralized (MC-11.5).
    assert_eq!(cli::sanitize_text("ok \x1b[31mred\x07\nline2"), "ok ?[31mred?\nline2");

    // Unlock must never echo PIN.
    let (code, u_out) = cli::run(&Command::Unlock("0000".into()), &mut client);
    assert_eq!(code, EXIT_OK);
    assert!(!u_out.contains("0000"));
}
