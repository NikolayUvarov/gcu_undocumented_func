//! Qualcomm HTC (Host Target Communications) protocol layer (100005-MOB-0045, W7).
//! Framing, endpoint connection (`WMI_CONTROL`, `HTT_DATA`), setup completion, and TX credit accounting
//! following ISC-licensed `ath10k/htc.{c,h}` (wire layouts and state transitions only).
#![allow(dead_code)]

pub const HEADER_SIZE: usize = 8;
pub const EP_CTRL: u8 = 0;
pub const MAX_ENDPOINTS: usize = 9;

pub const FLAG_NEED_CREDIT_UPDATE: u8 = 1 << 0;
pub const FLAG_HAS_TRAILER: u8 = 1 << 1;

pub const MSG_READY_ID: u16 = 1;
pub const MSG_CONNECT_SERVICE_ID: u16 = 2;
pub const MSG_CONNECT_SERVICE_RESP_ID: u16 = 3;
pub const MSG_SETUP_COMPLETE_ID: u16 = 4;
pub const MSG_SETUP_COMPLETE_EX_ID: u16 = 5;
const DISABLE_CREDIT_FLOW: u16 = 1 << 3;
// WCN3990 starts with one WMI credit regardless of READY's advertised count.
const WMI_CREDITS: u16 = 1;

pub const SVC_HTC_CTRL: u16 = 0x0001;
pub const SVC_WMI_CONTROL: u16 = 0x0100;
pub const SVC_HTT_DATA: u16 = 0x0300;

pub const CONN_STATUS_SUCCESS: u8 = 0;
pub const TRAILER_CREDIT_REPORT: u8 = 1;

/// Decoded 8-byte HTC frame header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameHeader {
    pub endpoint_id: u8,
    pub flags: u8,
    pub payload_len: u16,
    pub control: [u8; 4],
}

impl FrameHeader {
    pub fn encode(&self, out: &mut [u8]) {
        out[0] = self.endpoint_id;
        out[1] = self.flags;
        out[2..4].copy_from_slice(&self.payload_len.to_le_bytes());
        out[4..8].copy_from_slice(&self.control);
    }

    pub fn decode(raw: &[u8]) -> Result<Self, Error> {
        if raw.len() < HEADER_SIZE { return Err(Error::Truncated); }
        Ok(Self {
            endpoint_id: raw[0],
            flags: raw[1],
            payload_len: u16::from_le_bytes([raw[2], raw[3]]),
            control: [raw[4], raw[5], raw[6], raw[7]],
        })
    }
}

/// Both READY formats start with the same fields and message ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadyInfo {
    pub credit_count: u16,
    pub credit_size: u16,
    pub max_endpoints: u8,
}

/// Events produced when processing an incoming HTC frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    Ready(ReadyInfo),
    ServiceConnected { service_id: u16, endpoint_id: u8, max_msg_size: u16 },
    ServiceRefused { service_id: u16, status: u8 },
    Data { endpoint_id: u8, payload: &'a [u8] },
    ControlIgnored(u16),
    TrailerOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BufferTooSmall,
    Truncated,
    BadTrailer,
    BadControl,
    TooLarge,
    UnknownEndpoint,
    NoCredits,
}

#[derive(Clone, Copy)]
struct EndpointState {
    connected: bool,
    service_id: u16,
    max_msg_size: u16,
    tx_credits: u16,
}

impl EndpointState {
    const EMPTY: Self = Self { connected: false, service_id: 0, max_msg_size: 0, tx_credits: 0 };
}

/// HTC state machine managing endpoint map and TX credit pools.
pub struct Htc {
    pub ready: Option<ReadyInfo>,
    pub setup_complete: bool,
    pending: Option<u16>,
    endpoints: [EndpointState; MAX_ENDPOINTS],
}

impl Htc {
    pub const fn new() -> Self {
        let mut endpoints = [EndpointState::EMPTY; MAX_ENDPOINTS];
        endpoints[0] = EndpointState { connected: true, service_id: SVC_HTC_CTRL, max_msg_size: 256, tx_credits: 0 };
        Self { ready: None, setup_complete: false, pending: None, endpoints }
    }

    pub fn endpoint_for(&self, service_id: u16) -> Option<u8> {
        self.endpoints.iter().enumerate().find(|(_, e)| e.connected && e.service_id == service_id).map(|(i, _)| i as u8)
    }

    pub fn credits(&self, ep: u8) -> u16 {
        self.endpoints.get(ep as usize).map_or(0, |e| e.tx_credits)
    }

    /// Encodes `MSG_CONNECT_SERVICE_ID` on `EP_CTRL` requesting a connection to `service_id`.
    pub fn build_connect_service(&mut self, service_id: u16, out: &mut [u8]) -> Result<usize, Error> {
        if self.ready.is_none() || self.pending.is_some() || self.endpoint_for(service_id).is_some() {
            return Err(Error::BadControl);
        }
        let conn_flags = match service_id {
            SVC_WMI_CONTROL => WMI_CREDITS << 8,
            SVC_HTT_DATA => DISABLE_CREDIT_FLOW,
            _ => return Err(Error::BadControl),
        };
        let payload_len = 8usize;
        if out.len() < HEADER_SIZE + payload_len { return Err(Error::BufferTooSmall); }
        FrameHeader { endpoint_id: EP_CTRL, flags: 0, payload_len: payload_len as u16, control: [0; 4] }.encode(&mut out[..8]);
        out[8..10].copy_from_slice(&MSG_CONNECT_SERVICE_ID.to_le_bytes());
        out[10..12].copy_from_slice(&service_id.to_le_bytes());
        out[12..14].copy_from_slice(&conn_flags.to_le_bytes());
        out[14] = 0; // meta_len
        out[15] = 0; // reserved
        self.pending = Some(service_id);
        Ok(HEADER_SIZE + payload_len)
    }

    /// Encodes `MSG_SETUP_COMPLETE_EX_ID` on `EP_CTRL`.
    pub fn build_setup_complete(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        let payload_len = 12usize;
        if out.len() < HEADER_SIZE + payload_len { return Err(Error::BufferTooSmall); }
        FrameHeader { endpoint_id: EP_CTRL, flags: 0, payload_len: payload_len as u16, control: [0; 4] }.encode(&mut out[..8]);
        out[8..10].copy_from_slice(&MSG_SETUP_COMPLETE_EX_ID.to_le_bytes());
        out[10..12].copy_from_slice(&0u16.to_le_bytes());
        out[12..16].copy_from_slice(&0u32.to_le_bytes()); // flags
        out[16] = 0; // max_msgs_per_bundled_recv
        out[17..20].copy_from_slice(&[0; 3]);
        self.setup_complete = true;
        Ok(HEADER_SIZE + payload_len)
    }

    /// Only WMI uses flow control. The credit cost includes the HTC header.
    pub fn wrap_tx(&mut self, endpoint_id: u8, payload: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        let ep = self.endpoints.get_mut(endpoint_id as usize).filter(|e| e.connected).ok_or(Error::UnknownEndpoint)?;
        if payload.len() > ep.max_msg_size as usize { return Err(Error::TooLarge); }
        if out.len() < HEADER_SIZE + payload.len() { return Err(Error::BufferTooSmall); }
        let mut flags = 0;
        if ep.service_id == SVC_WMI_CONTROL {
            let size = self.ready.ok_or(Error::BadControl)?.credit_size as usize;
            let cost = (HEADER_SIZE + payload.len()).div_ceil(size);
            if cost > ep.tx_credits as usize { return Err(Error::NoCredits); }
            ep.tx_credits -= cost as u16;
            flags = FLAG_NEED_CREDIT_UPDATE;
        }
        FrameHeader { endpoint_id, flags, payload_len: payload.len() as u16, control: [0; 4] }.encode(&mut out[..8]);
        out[HEADER_SIZE..HEADER_SIZE + payload.len()].copy_from_slice(payload);
        Ok(HEADER_SIZE + payload.len())
    }

    /// Decodes an incoming HTC frame, applies any credit trailer, and returns the resulting `Event`.
    pub fn on_rx<'a>(&mut self, frame: &'a [u8]) -> Result<Event<'a>, Error> {
        let hdr = FrameHeader::decode(frame)?;
        let total = HEADER_SIZE + hdr.payload_len as usize;
        if total > frame.len() { return Err(Error::Truncated); }

        if !self.endpoints.get(hdr.endpoint_id as usize).is_some_and(|ep| ep.connected) {
            return Err(Error::UnknownEndpoint);
        }
        let mut payload_end = total;
        if hdr.flags & FLAG_HAS_TRAILER != 0 {
            let trailer_len = hdr.control[0] as usize;
            if trailer_len < 4 || trailer_len > hdr.payload_len as usize { return Err(Error::BadTrailer); }
            payload_end = total - trailer_len;
            self.parse_trailer(&frame[payload_end..total])?;
            if payload_end == HEADER_SIZE { return Ok(Event::TrailerOnly); }
        }

        let payload = &frame[HEADER_SIZE..payload_end];
        if hdr.endpoint_id != EP_CTRL {
            return Ok(Event::Data { endpoint_id: hdr.endpoint_id, payload });
        }
        if payload.len() < 2 { return Err(Error::Truncated); }
        let msg_id = u16::from_le_bytes([payload[0], payload[1]]);
        match msg_id {
            MSG_READY_ID => {
                if payload.len() < 8 { return Err(Error::Truncated); }
                let info = ReadyInfo {
                    credit_count: u16::from_le_bytes([payload[2], payload[3]]),
                    credit_size: u16::from_le_bytes([payload[4], payload[5]]),
                    max_endpoints: payload[6],
                };
                if info.credit_size == 0 || self.ready.is_some() { return Err(Error::BadControl); }
                self.ready = Some(info);
                Ok(Event::Ready(info))
            }
            MSG_CONNECT_SERVICE_RESP_ID => {
                if payload.len() < 8 { return Err(Error::Truncated); }
                let service_id = u16::from_le_bytes([payload[2], payload[3]]);
                if self.pending != Some(service_id) { return Err(Error::BadControl); }
                let status = payload[4];
                let ep_id = payload[5];
                let max_msg_size = u16::from_le_bytes([payload[6], payload[7]]);
                if status != CONN_STATUS_SUCCESS {
                    self.pending = None;
                    return Ok(Event::ServiceRefused { service_id, status });
                }
                let ep = self.endpoints.get_mut(ep_id as usize).ok_or(Error::UnknownEndpoint)?;
                if ep.connected || ep_id >= self.ready.ok_or(Error::BadControl)?.max_endpoints || max_msg_size == 0 {
                    return Err(Error::BadControl);
                }
                *ep = EndpointState {
                    connected: true,
                    service_id,
                    max_msg_size,
                    tx_credits: if service_id == SVC_WMI_CONTROL { WMI_CREDITS } else { 0 },
                };
                self.pending = None;
                Ok(Event::ServiceConnected { service_id, endpoint_id: ep_id, max_msg_size })
            }
            other => Ok(Event::ControlIgnored(other)),
        }
    }

    fn parse_trailer(&mut self, mut trailer: &[u8]) -> Result<(), Error> {
        // Validate every record before committing any returned credit.
        let mut endpoints = self.endpoints;
        while !trailer.is_empty() {
            let header = trailer.get(..4).ok_or(Error::BadTrailer)?;
            let end = 4 + header[1] as usize;
            let body = trailer.get(4..end).ok_or(Error::BadTrailer)?;
            if header[0] == TRAILER_CREDIT_REPORT {
                if body.is_empty() || body.len() % 4 != 0 { return Err(Error::BadTrailer); }
                for report in body.chunks_exact(4) {
                    let ep = endpoints.get_mut(report[0] as usize).filter(|ep| ep.connected).ok_or(Error::BadTrailer)?;
                    ep.tx_credits = ep.tx_credits.checked_add(report[1] as u16).ok_or(Error::BadTrailer)?;
                }
            }
            trailer = &trailer[end..];
        }
        self.endpoints = endpoints;
        Ok(())
    }
}
