//! One WMI management frame in flight on the prepared station vdev.
use super::{peer, Error, Phase, Station};
use crate::wmi_htt::{self as wmi, WmiIter, WmiWriter, BUF, POOL_SIZE};
use dot11::{frame, scan};

pub(crate) const TX_COMMAND: u16 = 422;
pub(crate) const TX_COMPLETE: u32 = 0x7006;
const TX_REPORT: u16 = 423;
const NO_ACK: u32 = 3;
const MGMT_RETRIES: u8 = 2;
const RESPONSE_MS: u64 = 600;
const AUTH_BACKOFF_MS: u64 = 100;
pub(crate) const TX_BUNDLE_COMPLETE: u32 = 0x7007;
const TX_BUNDLE: u16 = 552;
pub(crate) const PREFIX: usize = 64;
pub(crate) const DESCRIPTORS: u32 = 50;

// Reserve the final CE buffer, above CE4 and below the HTT receive ring.
pub(crate) const OFFSET: usize = POOL_SIZE - BUF;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reply {
    Authenticated,
    Associated(peer::Association),
}

fn field(bytes: &[u8]) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| Error::Transport)?))
}

pub(crate) fn report(id: u32, mut iter: WmiIter<'_>) -> Result<(u32, u32), Error> {
    let mut next = || iter.next_tlv().map_err(|_| Error::Transport);
    let (tag, body) = next()?.ok_or(Error::Transport)?;
    match (id, tag) {
        (TX_COMPLETE, TX_REPORT) if matches!(body.len(), 16 | 20 | 40) => {
            // Extended reports append rate, PHY, retry count and TSF after the ACK RSSI.
            if let Some(tail) = next()? {
                if tail != (wmi::TAG_ARRAY_STRUCT, &[][..]) || next()?.is_some() { return Err(Error::Transport); }
            }
            Ok((field(&body[..4])?, field(&body[4..8])?))
        }
        (TX_BUNDLE_COMPLETE, TX_BUNDLE) if field(body)? == 1 => {
            // Descriptor and status arrays, optionally PPDU and ACK RSSI. Only one descriptor can be live.
            let mut values = [0; 4];
            let mut count = 0;
            while let Some((tag, bytes)) = next()? {
                if count == values.len() {
                    if tag != wmi::TAG_ARRAY_STRUCT || !bytes.is_empty() || next()?.is_some() { return Err(Error::Transport); }
                    break;
                }
                if tag != wmi::TAG_ARRAY_UINT32 { return Err(Error::Transport); }
                // A disabled optional PPDU or ACK report may have an empty array.
                if count < 2 || !bytes.is_empty() { values[count] = field(bytes)?; }
                count += 1;
            }
            if count < 2 { return Err(Error::Transport); }
            Ok((values[0], values[1]))
        }
        _ => Err(Error::Transport),
    }
}

pub(crate) fn encode(dma: &mut dyn wmi::Pool, id: u32, frame: &[u8; 160], n: usize, command: &mut [u8; 40 + PREFIX]) -> Result<usize, Error> {
    if id >= DESCRIPTORS { return Err(Error::Transport); }
    encode_one(dma, id, frame, n, command)
}

// Firmware echoes the host identifier. Both levels use the same single DMA buffer in strict sequence.
pub(crate) fn encode_comparison(dma: &mut dyn wmi::Pool, id: u32, frame: &[u8; 160], n: usize, command: &mut [u8; 40 + PREFIX]) -> Result<usize, Error> {
    if id >= 144 { return Err(Error::Transport); }
    encode_one(dma, id, frame, n, command)
}

fn encode_one(dma: &mut dyn wmi::Pool, id: u32, frame: &[u8; 160], n: usize, command: &mut [u8; 40 + PREFIX]) -> Result<usize, Error> {
    if !(24..=frame.len()).contains(&n) { return Err(Error::Transport); }
    let addr = dma.base() + OFFSET as u64;
    let prefix = n.next_multiple_of(4).min(PREFIX);
    let mut fixed = [0; 28];
    // Vdev zero, already tuned. The command carries a padded prefix and firmware reads the full DMA frame.
    fixed[4..8].copy_from_slice(&id.to_le_bytes());
    fixed[12..20].copy_from_slice(&addr.to_le_bytes());
    fixed[20..24].copy_from_slice(&(n as u32).to_le_bytes());
    fixed[24..28].copy_from_slice(&(prefix as u32).to_le_bytes());
    let encoded = WmiWriter::new(command, wmi::WMI_MGMT_TX_SEND_CMDID).and_then(|mut w| {
        w.tlv(TX_COMMAND, &fixed)?.tlv(wmi::TAG_ARRAY_BYTE, &frame[..prefix])?;
        Ok(w.finish())
    });
    for (i, bytes) in frame.chunks_exact(4).enumerate() {
        dma.store(OFFSET + i * 4, u32::from_le_bytes(bytes.try_into().unwrap()));
    }
    dma.barrier();
    encoded.map_err(|_| Error::Transport)
}

impl Station<'_> {
    fn retry_available(&self) -> bool {
        let limit = match self.phase {
            Phase::Authentication => DESCRIPTORS - 1,
            Phase::Association => DESCRIPTORS,
            _ => return false,
        };
        self.radio.next_management < limit && self.mgmt_retries < MGMT_RETRIES
    }

    // Poll both receive queues first. An acknowledged request missing its response is a new transaction.
    pub(super) fn idle(&mut self, now: u64) -> Result<(), Error> {
        if let Some(start) = self.auth_no_ack_since {
            let delay = AUTH_BACKOFF_MS << self.mgmt_retries;
            if now.wrapping_sub(start) < delay { return Ok(()); }
            self.auth_no_ack_since = None;
            if !self.retry_available() || now.wrapping_sub(self.started) >= super::JOIN_MS - RESPONSE_MS {
                return self.end(Error::Transport, 0);
            }
            self.mgmt_retries += 1;
            self.retry_frame = true;
            return self.submit();
        }
        let Some(start) = self.response_since else { return Ok(()); };
        if now.wrapping_sub(start) < RESPONSE_MS || self.pending.is_some() || self.early.is_some()
            || !self.retry_available() || now.wrapping_sub(self.started) >= super::JOIN_MS - RESPONSE_MS {
            return Ok(());
        }
        self.response_since = None;
        self.mgmt_retries += 1;
        self.sequence = self.radio.next_management as u16 + 1;
        self.retry_frame = false;
        self.submit()
    }

    pub(super) fn submit(&mut self) -> Result<(), Error> {
        let id = self.radio.next_management;
        if self.pending.is_some() || id >= DESCRIPTORS { return self.end(Error::Transport, 0); }
        let b = &self.radio.heard()[self.index];
        let mut frame = [0; 160];
        let length = match self.phase {
            Phase::Authentication => frame::authentication(&mut frame, &self.own, &self.ap, self.sequence, 0),
            Phase::Association => frame::association_request(&mut frame, &self.own, &self.ap,
                frame::CAPABILITY_ESS | frame::CAPABILITY_PRIVACY, &b.ssid[..b.ssid_len], b.channel,
                true, Some(&scan::own_rsne()), self.sequence, 0),
            _ => return self.end(Error::Transport, 0),
        };
        let Ok(n) = length else { return self.end(Error::Unsupported, 0); };
        if self.retry_frame { frame[1] |= frame::RETRY; }
        self.note("MGMT DMA", n, None);
        let dma = self.io.pool();
        if !self.radio.station_pool(dma) { return self.end(Error::Transport, 0); }
        let mut command = [0; 40 + PREFIX];
        let Ok(size) = encode(dma, id, &frame, n, &mut command) else { return self.end(Error::Transport, 0); };
        self.radio.next_management += 1;
        self.pending = Some(id);
        self.note("MGMT SUBMIT", n, None);
        if !self.io.submit_wmi(&command[..size]) { return self.end(Error::Transport, 0); }
        Ok(())
    }

    /// Consume one WMI event after HTC has validated the endpoint, payload length and credits.
    pub fn wmi_event(&mut self, payload: &[u8], now: u64) -> Result<(), Error> {
        self.tick(now)?;
        if payload.len() < 4 { self.note("WMI HEADER", payload.len(), None); }
        let Ok((id, iter)) = WmiIter::parse(payload) else { return self.end(Error::Transport, 0); };
        match id {
            peer::ASSOCIATED | peer::INSTALLED => self.confirm(id, iter),
            wmi::WMI_MGMT_RX_EVENTID => match wmi::management_rx(iter) {
                Ok(Some((ch, _, bytes))) => self.management(ch, bytes),
                Ok(None) => Ok(()),
                Err(_) => { self.note("MGMT RX", payload.len(), None); self.end(Error::Transport, 0) }
            },
            TX_COMPLETE | TX_BUNDLE_COMPLETE => {
                let Ok((descriptor, status)) = report(id, iter) else {
                    self.note("TX REPORT", payload.len(), None);
                    return self.end(Error::Transport, 0);
                };
                if self.pending != Some(descriptor) { return Ok(()); }
                self.note(if id == TX_COMPLETE { "TX COMPLETE" } else { "TX BUNDLE" },
                    payload.len(), u16::try_from(status).ok());
                self.pending = None;
                if status == NO_ACK && self.retry_available() && self.early.is_none() {
                    if self.phase == Phase::Authentication {
                        self.auth_no_ack_since = Some(now);
                        return Ok(());
                    }
                    self.mgmt_retries += 1;
                    self.retry_frame = true;
                    return self.submit();
                }
                if status != 0 { return self.end(Error::Transport, 0); }
                match self.early.take() {
                    Some(reply) => self.reply(reply),
                    None => { self.response_since = Some(now); Ok(()) }
                }
            }
            _ => Ok(()),
        }
    }

    pub(super) fn reply(&mut self, reply: Reply) -> Result<(), Error> {
        // A late response cannot turn an explicit no-ACK into a completed transaction.
        if self.auth_no_ack_since.is_some() { return Ok(()); }
        if self.pending.is_some() {
            if self.early.is_some_and(|old| old != reply) { return self.end(Error::Refused, 0); }
            self.early = Some(reply);
            return Ok(());
        }
        self.response_since = None;
        match reply {
            Reply::Authenticated => {
                self.sequence = self.radio.next_management as u16 + 1;
                self.retry_frame = false;
                self.phase = Phase::Association;
                self.mgmt_retries = 0;
                self.submit()
            }
            Reply::Associated(peer) => self.associate(peer),
        }
    }
}
