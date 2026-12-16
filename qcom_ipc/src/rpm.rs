//! Qualcomm RPM-SMD v0 request/response wire codec over GLINK channel `rpm_requests` (100005-MOB-0045).
//! Encodes resource votes (active and sleep sets) as `"req\0"` messages with key/length/value triples and decodes replies.
#![allow(dead_code)]

pub const CHANNEL_NAME: &str = "rpm_requests";
pub const SERVICE_REQ: u32 = u32::from_le_bytes(*b"req\0");
pub const KEY_MSG_ID: u32 = u32::from_le_bytes(*b"msg#");
pub const KEY_ERR: u32 = u32::from_le_bytes(*b"err\0");

pub const SET_ACTIVE: u32 = 0;
pub const SET_SLEEP: u32 = 1;

/// Common 4-byte little-endian resource type tags.
pub const RES_RWCX: u32 = u32::from_le_bytes(*b"rwcx");
pub const RES_RWMX: u32 = u32::from_le_bytes(*b"rwmx");
pub const RES_CLK1: u32 = u32::from_le_bytes(*b"clk1");
pub const RES_LDOA: u32 = u32::from_le_bytes(*b"ldoa");
pub const RES_IPA: u32 = u32::from_le_bytes(*b"ipa\0");

/// Common 4-byte little-endian KVP keys.
pub const KEY_SWEN: u32 = u32::from_le_bytes(*b"swen");
pub const KEY_VLVL: u32 = u32::from_le_bytes(*b"vlvl");
pub const KEY_KHZ: u32 = u32::from_le_bytes(*b"KHz\0");
pub const KEY_UV: u32 = u32::from_le_bytes(*b"uv\0\0");

/// One 32-bit key/value pair inside an RPM request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kvp {
    pub key: u32,
    pub value: u32,
}

impl Kvp {
    pub const fn new(key: u32, value: u32) -> Self { Self { key, value } }
}

/// One RPM-SMD v0 resource vote request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a> {
    pub msg_id: u32,
    pub set: u32,
    pub resource_type: u32,
    pub resource_id: u32,
    pub kvps: &'a [Kvp],
}

/// Decoded RPM-SMD v0 response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Response<'a> {
    pub msg_id: u32,
    pub error: Option<&'a [u8]>,
}

impl<'a> Response<'a> {
    pub fn is_ok(&self) -> bool { self.error.is_none() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BufferTooSmall,
    Truncated,
    BadService(u32),
    MissingMsgId,
    MalformedKvp,
}

/// Encodes an RPM-SMD v0 request into `out`, returning the encoded byte length.
pub fn encode_request(req: &Request<'_>, out: &mut [u8]) -> Result<usize, Error> {
    let data_len = req.kvps.len().checked_mul(12).ok_or(Error::BufferTooSmall)?;
    let body_len = 20usize.checked_add(data_len).ok_or(Error::BufferTooSmall)?;
    let total = 8usize.checked_add(body_len).ok_or(Error::BufferTooSmall)?;
    if out.len() < total { return Err(Error::BufferTooSmall); }

    out[0..4].copy_from_slice(&SERVICE_REQ.to_le_bytes());
    out[4..8].copy_from_slice(&(body_len as u32).to_le_bytes());
    out[8..12].copy_from_slice(&req.msg_id.to_le_bytes());
    out[12..16].copy_from_slice(&req.set.to_le_bytes());
    out[16..20].copy_from_slice(&req.resource_type.to_le_bytes());
    out[20..24].copy_from_slice(&req.resource_id.to_le_bytes());
    out[24..28].copy_from_slice(&(data_len as u32).to_le_bytes());
    let mut at = 28;
    for kv in req.kvps {
        out[at..at + 4].copy_from_slice(&kv.key.to_le_bytes());
        out[at + 4..at + 8].copy_from_slice(&4u32.to_le_bytes());
        out[at + 8..at + 12].copy_from_slice(&kv.value.to_le_bytes());
        at += 12;
    }
    Ok(total)
}

/// Decodes an RPM-SMD v0 response packet.
pub fn decode_response(data: &[u8]) -> Result<Response<'_>, Error> {
    if data.len() < 8 { return Err(Error::Truncated); }
    let service = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    if service != SERVICE_REQ { return Err(Error::BadService(service)); }
    let body_len = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let end = 8usize.checked_add(body_len).ok_or(Error::Truncated)?;
    if end > data.len() { return Err(Error::Truncated); }

    let mut at = 8;
    let mut msg_id = None;
    let mut err_slice = None;
    while at < end {
        if at + 8 > end { return Err(Error::MalformedKvp); }
        let key = u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
        let len = u32::from_le_bytes([data[at + 4], data[at + 5], data[at + 6], data[at + 7]]) as usize;
        let val_start = at + 8;
        let val_end = val_start.checked_add(len).ok_or(Error::MalformedKvp)?;
        if val_end > end { return Err(Error::MalformedKvp); }
        let val = &data[val_start..val_end];
        if key == KEY_MSG_ID {
            if len != 4 { return Err(Error::MalformedKvp); }
            msg_id = Some(u32::from_le_bytes([val[0], val[1], val[2], val[3]]));
        } else if key == KEY_ERR {
            err_slice = Some(val);
        }
        at = val_end;
    }
    Ok(Response { msg_id: msg_id.ok_or(Error::MissingMsgId)?, error: err_slice })
}

/// Encodes an RPM-SMD v0 response (primarily for host tests modelling the RPM).
pub fn encode_response(msg_id: u32, error: Option<&[u8]>, out: &mut [u8]) -> Result<usize, Error> {
    let err_len = error.map_or(0, |e| 8 + e.len());
    let body_len = 12 + err_len;
    let total = 8 + body_len;
    if out.len() < total { return Err(Error::BufferTooSmall); }
    out[0..4].copy_from_slice(&SERVICE_REQ.to_le_bytes());
    out[4..8].copy_from_slice(&(body_len as u32).to_le_bytes());
    out[8..12].copy_from_slice(&KEY_MSG_ID.to_le_bytes());
    out[12..16].copy_from_slice(&4u32.to_le_bytes());
    out[16..20].copy_from_slice(&msg_id.to_le_bytes());
    if let Some(e) = error {
        out[20..24].copy_from_slice(&KEY_ERR.to_le_bytes());
        out[24..28].copy_from_slice(&(e.len() as u32).to_le_bytes());
        out[28..28 + e.len()].copy_from_slice(e);
    }
    Ok(total)
}
