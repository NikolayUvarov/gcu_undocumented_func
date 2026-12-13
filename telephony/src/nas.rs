//! Qualcomm QMI Network Access Service (`NAS`, service `0x03`) client (100005-MOB-0047).
//! Handles registration (`GET_SERVING_SYSTEM`, `SERVING_SYSTEM_IND`), home network (`GET_HOME_NETWORK`),
//! signal strength (`GET_SIGNAL_STRENGTH`), and indication registration (`INDICATION_REGISTER`).
//! Wire message IDs and TLV layouts follow public `libqmi` QMI NAS definitions (layouts only).
#![allow(dead_code)]

extern crate alloc;

use alloc::string::String;
use crate::qcom_ipc::qmi::{self, MsgType, SubReader, TlvReader, TlvWriter};

pub const SERVICE_ID: u32 = 0x03;

pub const MSG_INDICATION_REGISTER: u16 = 0x0003;
pub const MSG_GET_SIGNAL_STRENGTH: u16 = 0x0020;
pub const MSG_GET_SERVING_SYSTEM: u16 = 0x0024;
pub const MSG_SERVING_SYSTEM_IND: u16 = 0x0024;
pub const MSG_GET_HOME_NETWORK: u16 = 0x0025;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegState {
    NotRegistered,
    RegisteredHome,
    Searching,
    Denied,
    RegisteredRoaming,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rat {
    None,
    Gsm,
    Umts,
    Lte,
    Nr5g,
    Other(u8),
}

impl Rat {
    pub fn from_qmi_radio_if(v: u8) -> Self {
        match v {
            0x00 => Self::None,
            0x04 => Self::Gsm,
            0x05 => Self::Umts,
            0x08 => Self::Lte,
            0x0C => Self::Nr5g,
            other => Self::Other(other),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServingSystem {
    pub reg_state: RegState,
    pub cs_attached: bool,
    pub ps_attached: bool,
    pub rat: Rat,
    pub mcc: u16,
    pub mnc: u16,
    pub operator: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignalStrength {
    /// Positive magnitude of RSSI in -dBm (e.g. 75 means -75 dBm; 0 = unknown).
    pub rssi_neg_dbm: u8,
    pub rat: Rat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeNetwork {
    pub mcc: u16,
    pub mnc: u16,
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NasError {
    Wire(qmi::Error),
    Qmi(u16),
    UnexpectedMsg(u16),
    MissingTlv,
}

impl From<qmi::Error> for NasError {
    fn from(e: qmi::Error) -> Self { Self::Wire(e) }
}

pub fn encode_indication_register(txn_id: u16, serving_sys: bool, sig_info: bool, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_INDICATION_REGISTER)?;
    w.bool(0x10, serving_sys)?;
    w.bool(0x14, sig_info)?;
    w.finish()
}

pub fn decode_indication_register(resp: &[u8]) -> Result<(), NasError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != MSG_INDICATION_REGISTER {
        return Err(NasError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(NasError::MissingTlv)?;
    if !res.is_ok() {
        return Err(NasError::Qmi(res.error));
    }
    Ok(())
}

pub fn encode_get_signal_strength(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_SIGNAL_STRENGTH)?;
    w.u16(0x10, 0x00FF)?;
    w.finish()
}

pub fn decode_get_signal_strength(resp: &[u8]) -> Result<SignalStrength, NasError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != MSG_GET_SIGNAL_STRENGTH {
        return Err(NasError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(NasError::MissingTlv)?;
    if !res.is_ok() {
        return Err(NasError::Qmi(res.error));
    }
    let raw = reader.find(0x01).ok_or(NasError::MissingTlv)?;
    let mut sr = SubReader::new(raw);
    let rssi = sr.u8()? as i8;
    let radio_if = sr.u8()?;
    let neg = if rssi < 0 { rssi.unsigned_abs() } else { 0 };
    Ok(SignalStrength { rssi_neg_dbm: neg, rat: Rat::from_qmi_radio_if(radio_if) })
}

pub fn encode_get_serving_system(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_SERVING_SYSTEM)?.finish()
}

fn parse_serving_system(reader: &TlvReader<'_>) -> Result<ServingSystem, NasError> {
    let raw = reader.find(0x01).ok_or(NasError::MissingTlv)?;
    let mut sr = SubReader::new(raw);
    let raw_reg = sr.u8()?;
    let cs_attach = sr.u8()? == 1;
    let ps_attach = sr.u8()? == 1;
    let _selected_net = sr.u8()?;
    let num_ifs = sr.u8()? as usize;
    let mut rat = Rat::None;
    for i in 0..num_ifs {
        let iface = sr.u8()?;
        if i == 0 {
            rat = Rat::from_qmi_radio_if(iface);
        }
    }
    let roaming = reader.find_u8(0x10).map(|v| v == 0).unwrap_or(false);
    let reg_state = match raw_reg {
        0 => RegState::NotRegistered,
        1 => if roaming { RegState::RegisteredRoaming } else { RegState::RegisteredHome },
        2 => RegState::Searching,
        3 => RegState::Denied,
        _ => RegState::Unknown,
    };
    let (mcc, mnc, operator) = match reader.find(0x12) {
        Some(plmn) => {
            let mut pr = SubReader::new(plmn);
            let mcc = pr.u16()?;
            let mnc = pr.u16()?;
            let name = pr.str_u8().unwrap_or("");
            (mcc, mnc, String::from(name))
        }
        None => (0, 0, String::new()),
    };
    Ok(ServingSystem { reg_state, cs_attached: cs_attach, ps_attached: ps_attach, rat, mcc, mnc, operator })
}

pub fn decode_get_serving_system(resp: &[u8]) -> Result<ServingSystem, NasError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != MSG_GET_SERVING_SYSTEM {
        return Err(NasError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(NasError::MissingTlv)?;
    if !res.is_ok() {
        return Err(NasError::Qmi(res.error));
    }
    parse_serving_system(&reader)
}

pub fn decode_serving_system_ind(ind: &[u8]) -> Result<ServingSystem, NasError> {
    let (hdr, reader) = TlvReader::parse(ind)?;
    if hdr.msg_type != MsgType::Indication || hdr.msg_id != MSG_SERVING_SYSTEM_IND {
        return Err(NasError::UnexpectedMsg(hdr.msg_id));
    }
    parse_serving_system(&reader)
}

pub fn encode_get_home_network(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_HOME_NETWORK)?.finish()
}

pub fn decode_get_home_network(resp: &[u8]) -> Result<HomeNetwork, NasError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != MSG_GET_HOME_NETWORK {
        return Err(NasError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(NasError::MissingTlv)?;
    if !res.is_ok() {
        return Err(NasError::Qmi(res.error));
    }
    let raw = reader.find(0x01).ok_or(NasError::MissingTlv)?;
    let mut sr = SubReader::new(raw);
    let mcc = sr.u16()?;
    let mnc = sr.u16()?;
    let description = String::from(sr.str_u8()?);
    Ok(HomeNetwork { mcc, mnc, description })
}
