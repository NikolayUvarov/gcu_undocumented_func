//! Qualcomm QMI Device Management Service (`DMS`, service `0x02`) client (100005-MOB-0047).
//! Wire message IDs and TLV tags follow public `libqmi` / Qualcomm QMI DMS definitions (layouts only).
#![allow(dead_code)]

extern crate alloc;

use alloc::string::String;
use crate::qcom_ipc::qmi::{self, MsgType, QmiResult, TlvReader, TlvWriter};

pub const SERVICE_ID: u32 = 0x02;

pub const MSG_GET_REV_ID: u16 = 0x0023;
pub const MSG_GET_IDS: u16 = 0x0025;
pub const MSG_GET_OPERATING_MODE: u16 = 0x002D;
pub const MSG_SET_OPERATING_MODE: u16 = 0x002E;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatingMode {
    Online,
    LowPower,
    FactoryTest,
    Offline,
    ShuttingDown,
    Unknown(u8),
}

impl OperatingMode {
    pub fn from_qmi(v: u8) -> Self {
        match v {
            0 => Self::Online,
            1 | 6 => Self::LowPower,
            2 => Self::FactoryTest,
            3 => Self::Offline,
            4 | 5 => Self::ShuttingDown,
            other => Self::Unknown(other),
        }
    }

    pub fn to_qmi(self) -> u8 {
        match self {
            Self::Online => 0,
            Self::LowPower => 1,
            Self::FactoryTest => 2,
            Self::Offline => 3,
            Self::ShuttingDown => 5,
            Self::Unknown(v) => v,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceIds {
    pub esn: String,
    pub imei: String,
    pub meid: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DmsError {
    Wire(qmi::Error),
    Qmi(u16),
    UnexpectedMsg(u16),
    MissingTlv,
}

impl From<qmi::Error> for DmsError {
    fn from(e: qmi::Error) -> Self { Self::Wire(e) }
}

fn check_resp<'a>(resp: &'a [u8], expected_msg: u16) -> Result<TlvReader<'a>, DmsError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != expected_msg {
        return Err(DmsError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(DmsError::MissingTlv)?;
    if !res.is_ok() {
        return Err(DmsError::Qmi(res.error));
    }
    Ok(reader)
}

pub fn encode_get_rev_id(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_REV_ID)?.finish()
}

pub fn decode_get_rev_id(resp: &[u8]) -> Result<String, DmsError> {
    let r = check_resp(resp, MSG_GET_REV_ID)?;
    let rev = r.find_str(0x01).ok_or(DmsError::MissingTlv)?;
    Ok(String::from(rev))
}

pub fn encode_get_ids(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_IDS)?.finish()
}

pub fn decode_get_ids(resp: &[u8]) -> Result<DeviceIds, DmsError> {
    let r = check_resp(resp, MSG_GET_IDS)?;
    Ok(DeviceIds {
        esn: r.find_str(0x10).map(String::from).unwrap_or_default(),
        imei: r.find_str(0x11).map(String::from).unwrap_or_default(),
        meid: r.find_str(0x12).map(String::from).unwrap_or_default(),
    })
}

pub fn encode_get_operating_mode(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_OPERATING_MODE)?.finish()
}

pub fn decode_get_operating_mode(resp: &[u8]) -> Result<OperatingMode, DmsError> {
    let r = check_resp(resp, MSG_GET_OPERATING_MODE)?;
    let mode = r.find_u8(0x01).ok_or(DmsError::MissingTlv)?;
    Ok(OperatingMode::from_qmi(mode))
}

pub fn encode_set_operating_mode(txn_id: u16, mode: OperatingMode, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_SET_OPERATING_MODE)?;
    w.u8(0x01, mode.to_qmi())?;
    w.finish()
}

pub fn decode_set_operating_mode(resp: &[u8]) -> Result<(), DmsError> {
    let _ = check_resp(resp, MSG_SET_OPERATING_MODE)?;
    Ok(())
}

/// Checks whether a 15-digit IMEI passes the standard Luhn check digit (for validation/tests).
pub fn valid_imei_format(imei: &str) -> bool {
    let b = imei.as_bytes();
    if b.len() != 15 || !b.iter().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let mut sum = 0u32;
    for (i, &ch) in b.iter().enumerate() {
        let mut d = (ch - b'0') as u32;
        if i % 2 == 1 {
            d *= 2;
            if d > 9 { d -= 9; }
        }
        sum += d;
    }
    sum % 10 == 0
}

pub fn encode_result_only(txn_id: u16, msg_id: u16, res: QmiResult, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Response, txn_id, msg_id)?;
    w.result(res)?;
    w.finish()
}
