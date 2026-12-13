//! Qualcomm QMI Wireless Messaging Service (`WMS`, service `0x05`) client (100005-MOB-0047).
//! Handles SMS event reporting (`SET_EVENT_REPORT`, `EVENT_REPORT_IND`), sending (`RAW_SEND`),
//! storage read/list/delete (`RAW_READ`, `LIST_MESSAGES`, `DELETE`), `GET_SMSC_ADDRESS`, and `SEND_ACK`.
//! Wire message IDs and TLV layouts follow public `libqmi` QMI WMS definitions (layouts only).
#![allow(dead_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use crate::qcom_ipc::qmi::{self, MsgType, SubReader, TlvReader, TlvWriter};

pub const SERVICE_ID: u32 = 0x05;

pub const MSG_SET_EVENT_REPORT: u16 = 0x0001;
pub const MSG_EVENT_REPORT_IND: u16 = 0x0001;
pub const MSG_RAW_SEND: u16 = 0x0020;
pub const MSG_RAW_READ: u16 = 0x0022;
pub const MSG_DELETE: u16 = 0x0024;
pub const MSG_LIST_MESSAGES: u16 = 0x0031;
pub const MSG_GET_SMSC_ADDRESS: u16 = 0x0034;
pub const MSG_SEND_ACK: u16 = 0x0041;

/// 3GPP GSM/UMTS/LTE point-to-point SMS PDU format (`QMI_WMS_MESSAGE_FORMAT_GSM_WCDMA_POINT_TO_POINT`).
pub const FORMAT_GW_PP: u8 = 0x06;
/// Storage types: `0` = UIM (SIM), `1` = NV (modem).
pub const STORAGE_UIM: u8 = 0x00;
pub const STORAGE_NV: u8 = 0x01;
/// Ack link protocol: `0x01` = GW (3GPP).
pub const ACK_PROTOCOL_GW: u8 = 0x01;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredMessageEntry {
    pub memory_index: u32,
    pub tag: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawReadResult {
    pub tag: u8,
    pub format: u8,
    pub pdu: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventReport {
    /// Modem stored a new MT SMS in SIM/NV memory and asks the host to read it.
    StoredMt { storage_type: u8, memory_index: u32 },
    /// Modem delivered a raw MT SMS directly over transfer-route (must be ACKed via `SEND_ACK` if `ack_required`).
    TransferRouteMt {
        ack_required: bool,
        transaction_id: u32,
        format: u8,
        pdu: Vec<u8>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WmsError {
    Wire(qmi::Error),
    Qmi(u16),
    UnexpectedMsg(u16),
    MissingTlv,
}

impl From<qmi::Error> for WmsError {
    fn from(e: qmi::Error) -> Self { Self::Wire(e) }
}

fn check_resp<'a>(resp: &'a [u8], expected_msg: u16) -> Result<TlvReader<'a>, WmsError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != expected_msg {
        return Err(WmsError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(WmsError::MissingTlv)?;
    if !res.is_ok() {
        return Err(WmsError::Qmi(res.error));
    }
    Ok(reader)
}

pub fn encode_set_event_report(
    txn_id: u16,
    new_mt: bool,
    transfer_route_mt: bool,
    out: &mut [u8],
) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_SET_EVENT_REPORT)?;
    w.bool(0x10, new_mt)?;
    w.bool(0x11, transfer_route_mt)?;
    w.finish()
}

pub fn decode_set_event_report(resp: &[u8]) -> Result<(), WmsError> {
    let _ = check_resp(resp, MSG_SET_EVENT_REPORT)?;
    Ok(())
}

pub fn decode_event_report_ind(ind: &[u8]) -> Result<EventReport, WmsError> {
    let (hdr, reader) = TlvReader::parse(ind)?;
    if hdr.msg_type != MsgType::Indication || hdr.msg_id != MSG_EVENT_REPORT_IND {
        return Err(WmsError::UnexpectedMsg(hdr.msg_id));
    }
    if let Some(raw) = reader.find(0x11) {
        let mut sr = SubReader::new(raw);
        let ack_indicator = sr.u8()?;
        let transaction_id = sr.u32()?;
        let format = sr.u8()?;
        let len = sr.u16()? as usize;
        let pdu = sr.bytes(len)?.to_vec();
        return Ok(EventReport::TransferRouteMt {
            ack_required: ack_indicator == 0,
            transaction_id,
            format,
            pdu,
        });
    }
    if let Some(raw) = reader.find(0x10) {
        let mut sr = SubReader::new(raw);
        let storage_type = sr.u8()?;
        let memory_index = sr.u32()?;
        return Ok(EventReport::StoredMt { storage_type, memory_index });
    }
    Err(WmsError::MissingTlv)
}

pub fn encode_raw_send(txn_id: u16, pdu: &[u8], out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_RAW_SEND)?;
    w.write_tlv(0x01, |sub| {
        sub.u8(FORMAT_GW_PP)?;
        sub.u16(pdu.len() as u16)?;
        sub.bytes(pdu)
    })?;
    w.finish()
}

pub fn decode_raw_send(resp: &[u8]) -> Result<u16, WmsError> {
    let r = check_resp(resp, MSG_RAW_SEND)?;
    Ok(r.find_u16(0x01).unwrap_or(0))
}

pub fn encode_raw_read(txn_id: u16, storage_type: u8, memory_index: u32, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_RAW_READ)?;
    w.write_tlv(0x01, |sub| {
        sub.u8(storage_type)?;
        sub.u32(memory_index)
    })?;
    w.finish()
}

pub fn decode_raw_read(resp: &[u8]) -> Result<RawReadResult, WmsError> {
    let r = check_resp(resp, MSG_RAW_READ)?;
    let raw = r.find(0x01).ok_or(WmsError::MissingTlv)?;
    let mut sr = SubReader::new(raw);
    let tag = sr.u8()?;
    let format = sr.u8()?;
    let len = sr.u16()? as usize;
    let pdu = sr.bytes(len)?.to_vec();
    Ok(RawReadResult { tag, format, pdu })
}

pub fn encode_delete(txn_id: u16, storage_type: u8, memory_index: u32, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_DELETE)?;
    w.u8(0x01, storage_type)?;
    w.u32(0x10, memory_index)?;
    w.finish()
}

pub fn decode_delete(resp: &[u8]) -> Result<(), WmsError> {
    let _ = check_resp(resp, MSG_DELETE)?;
    Ok(())
}

pub fn encode_list_messages(txn_id: u16, storage_type: u8, tag: Option<u8>, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_LIST_MESSAGES)?;
    w.u8(0x01, storage_type)?;
    if let Some(t) = tag {
        w.u8(0x10, t)?;
    }
    w.finish()
}

pub fn decode_list_messages(resp: &[u8]) -> Result<Vec<StoredMessageEntry>, WmsError> {
    let r = check_resp(resp, MSG_LIST_MESSAGES)?;
    let raw = r.find(0x01).ok_or(WmsError::MissingTlv)?;
    let mut sr = SubReader::new(raw);
    let count = sr.u32()? as usize;
    let mut entries = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        let memory_index = sr.u32()?;
        let tag = sr.u8()?;
        entries.push(StoredMessageEntry { memory_index, tag });
    }
    Ok(entries)
}

pub fn encode_get_smsc_address(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_SMSC_ADDRESS)?.finish()
}

pub fn decode_get_smsc_address(resp: &[u8]) -> Result<String, WmsError> {
    let r = check_resp(resp, MSG_GET_SMSC_ADDRESS)?;
    let raw = r.find(0x01).ok_or(WmsError::MissingTlv)?;
    let mut sr = SubReader::new(raw);
    let addr_type = sr.bytes(3)?;
    let digits = sr.str_u8()?;
    let mut out = String::new();
    if addr_type == b"145" && !digits.starts_with('+') {
        out.push('+');
    }
    out.push_str(digits);
    Ok(out)
}

pub fn encode_send_ack(txn_id: u16, wms_transaction_id: u32, success: bool, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_SEND_ACK)?;
    w.write_tlv(0x01, |sub| {
        sub.u8(ACK_PROTOCOL_GW)?;
        sub.u32(wms_transaction_id)?;
        sub.bool(success)
    })?;
    w.finish()
}

pub fn decode_send_ack(resp: &[u8]) -> Result<(), WmsError> {
    let _ = check_resp(resp, MSG_SEND_ACK)?;
    Ok(())
}
