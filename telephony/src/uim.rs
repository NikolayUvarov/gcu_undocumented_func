//! Qualcomm QMI User Identity Module (`UIM`, service `0x0B`) client (100005-MOB-0047).
//! Handles card/application status (`GET_CARD_STATUS`, `CARD_STATUS_IND`) and PIN1 verification (`VERIFY_PIN`).
//! Wire message IDs and TLV layouts follow public `libqmi` QMI UIM definitions (layouts only).
#![allow(dead_code)]

extern crate alloc;

use alloc::vec::Vec;
use crate::qcom_ipc::qmi::{self, MsgType, SubReader, TlvReader, TlvWriter};

pub const SERVICE_ID: u32 = 0x0B;

pub const MSG_VERIFY_PIN: u16 = 0x0026;
pub const MSG_GET_CARD_STATUS: u16 = 0x002F;
pub const MSG_CARD_STATUS_IND: u16 = 0x0032;

/// QMI UIM session type for primary GW provisioning application.
pub const SESSION_PRIMARY_GW: u8 = 0x00;
/// QMI UIM PIN identifier for PIN1.
pub const PIN_ID_1: u8 = 0x01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimState {
    Absent,
    Present,
    PinRequired,
    PukRequired,
    Ready,
    Error,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    pub app_type: u8,
    pub app_state: u8,
    pub pin1_state: u8,
    pub pin1_retries: u8,
    pub puk1_retries: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardInfo {
    pub card_state: u8,
    pub error_code: u8,
    pub apps: Vec<AppInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardStatus {
    pub index_gw_primary: u16,
    pub cards: Vec<CardInfo>,
}

impl CardStatus {
    /// Summarizes the primary GW application into `(SimState, pin1_retries)`.
    pub fn primary_summary(&self) -> (SimState, u8) {
        let Some(card) = self.cards.first() else {
            return (SimState::Absent, 0);
        };
        match card.card_state {
            0 => return (SimState::Absent, 0),
            2 => return (SimState::Error, 0),
            1 => {}
            _ => return (SimState::Unknown, 0),
        }
        let app_idx = (self.index_gw_primary & 0x00FF) as usize;
        let app = card.apps.get(app_idx).or_else(|| card.apps.first());
        let Some(app) = app else {
            return (SimState::Present, 0);
        };
        let state = match app.app_state {
            2 => SimState::PinRequired,
            3 => SimState::PukRequired,
            5 => SimState::Ready,
            1 | 4 => SimState::Present,
            _ => SimState::Unknown,
        };
        (state, app.pin1_retries)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifyPinOutcome {
    pub verified: bool,
    pub qmi_error: u16,
    pub verify_retries_left: Option<u8>,
    pub unblock_retries_left: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UimError {
    Wire(qmi::Error),
    Qmi(u16),
    UnexpectedMsg(u16),
    MissingTlv,
    InvalidPin,
}

impl From<qmi::Error> for UimError {
    fn from(e: qmi::Error) -> Self { Self::Wire(e) }
}

pub fn encode_get_card_status(txn_id: u16, out: &mut [u8]) -> Result<usize, qmi::Error> {
    TlvWriter::new(out, MsgType::Request, txn_id, MSG_GET_CARD_STATUS)?.finish()
}

pub fn decode_card_status_tlv(raw: &[u8]) -> Result<CardStatus, UimError> {
    let mut r = SubReader::new(raw);
    let index_gw_primary = r.u16()?;
    let _index_1x_primary = r.u16()?;
    let _index_gw_secondary = r.u16()?;
    let _index_1x_secondary = r.u16()?;
    let num_cards = r.u8()? as usize;
    let mut cards = Vec::with_capacity(num_cards.min(4));
    for _ in 0..num_cards {
        let card_state = r.u8()?;
        let _upin_state = r.u8()?;
        let _upin_retries = r.u8()?;
        let _upuk_retries = r.u8()?;
        let error_code = r.u8()?;
        let num_apps = r.u8()? as usize;
        let mut apps = Vec::with_capacity(num_apps.min(8));
        for _ in 0..num_apps {
            let app_type = r.u8()?;
            let app_state = r.u8()?;
            let _perso_state = r.u8()?;
            let _perso_feature = r.u8()?;
            let _perso_retries = r.u8()?;
            let _perso_unblock_retries = r.u8()?;
            let aid_len = r.u8()? as usize;
            let _aid = r.bytes(aid_len)?;
            let _upin_replaces_pin1 = r.u8()?;
            let pin1_state = r.u8()?;
            let pin1_retries = r.u8()?;
            let puk1_retries = r.u8()?;
            let _pin2_state = r.u8()?;
            let _pin2_retries = r.u8()?;
            let _puk2_retries = r.u8()?;
            apps.push(AppInfo { app_type, app_state, pin1_state, pin1_retries, puk1_retries });
        }
        cards.push(CardInfo { card_state, error_code, apps });
    }
    Ok(CardStatus { index_gw_primary, cards })
}

pub fn decode_get_card_status(resp: &[u8]) -> Result<CardStatus, UimError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != MSG_GET_CARD_STATUS {
        return Err(UimError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(UimError::MissingTlv)?;
    if !res.is_ok() {
        return Err(UimError::Qmi(res.error));
    }
    let raw = reader.find(0x10).ok_or(UimError::MissingTlv)?;
    decode_card_status_tlv(raw)
}

pub fn decode_card_status_ind(ind: &[u8]) -> Result<CardStatus, UimError> {
    let (hdr, reader) = TlvReader::parse(ind)?;
    if hdr.msg_type != MsgType::Indication || hdr.msg_id != MSG_CARD_STATUS_IND {
        return Err(UimError::UnexpectedMsg(hdr.msg_id));
    }
    let raw = reader.find(0x10).ok_or(UimError::MissingTlv)?;
    decode_card_status_tlv(raw)
}

/// Encodes `VERIFY_PIN` (`0x0026`) for PIN1 on the primary GW session.
pub fn encode_verify_pin(txn_id: u16, pin: &str, out: &mut [u8]) -> Result<usize, UimError> {
    let b = pin.as_bytes();
    if b.len() < 4 || b.len() > 8 || !b.iter().all(|c| c.is_ascii_digit()) {
        return Err(UimError::InvalidPin);
    }
    let mut w = TlvWriter::new(out, MsgType::Request, txn_id, MSG_VERIFY_PIN)?;
    // TLV 0x01: Session Information (primary GW, empty AID).
    w.write_tlv(0x01, |sub| {
        sub.u8(SESSION_PRIMARY_GW)?;
        sub.u8(0)?;
        Ok(())
    })?;
    // TLV 0x02: Info (PIN1 + 1-byte length + ASCII digits).
    w.write_tlv(0x02, |sub| {
        sub.u8(PIN_ID_1)?;
        sub.u8(b.len() as u8)?;
        sub.bytes(b)
    })?;
    Ok(w.finish()?)
}

pub fn decode_verify_pin(resp: &[u8]) -> Result<VerifyPinOutcome, UimError> {
    let (hdr, reader) = TlvReader::parse(resp)?;
    if hdr.msg_type != MsgType::Response || hdr.msg_id != MSG_VERIFY_PIN {
        return Err(UimError::UnexpectedMsg(hdr.msg_id));
    }
    let res = reader.find_result().ok_or(UimError::MissingTlv)?;
    let (verify_retries_left, unblock_retries_left) = match reader.find(0x10) {
        Some(raw) if raw.len() >= 2 => (Some(raw[0]), Some(raw[1])),
        _ => (None, None),
    };
    Ok(VerifyPinOutcome {
        verified: res.is_ok(),
        qmi_error: res.error,
        verify_retries_left,
        unblock_retries_left,
    })
}
