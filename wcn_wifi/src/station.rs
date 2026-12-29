//! WCN3990 host station for wlanfm 1.1. The station service selects the BSS, channel and PMK.
use crate::wmi_htt::{HeardBss, Pool, RadioEvent, WcnRadio, JR510_SURVEY};
use dot11::{frame::{self, Mac}, scan::{self, Security}};
use wpa::handshake::{Supplicant, REPLY_MAX};
use zeroize::{Zeroize, Zeroizing};

pub(crate) mod management;
mod peer;
mod receive;
use management::Reply;

const JOIN_MS: u64 = 10_000;

// A missing peer may send no leave frame. Require sustained traffic loss, never just an idle clock.
#[derive(Default)]
struct PeerLoss {
    first: u64,
    last: u64,
    missing: u16,
}

impl PeerLoss {
    fn completed(&mut self, status: DataStatus, now: u64) {
        if status != DataStatus::NoAck {
            *self = Self::default();
            return;
        }
        if self.missing == 0 || now.wrapping_sub(self.last) > 30_000 {
            self.first = now;
            self.missing = 0;
        }
        self.last = now;
        self.missing = self.missing.saturating_add(1);
    }

    fn sustained(&self) -> bool {
        self.missing >= 8 && self.last.wrapping_sub(self.first) >= 8_000
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Busy, Unsupported, Refused, Timeout, Transport, Handshake, Left, NoAck }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase { Authentication, Association, Peer(u16), Keys, Up, Down }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Incoming { Idle, Wmi(usize), Htt(usize) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataStatus { Ack, NoAck, Discard, Postpone }

/// Data success transfers ownership. EAPOL requires a completed HTT send.
pub trait PeerIo {
    fn prepare(&mut self, ap: Mac, channel: u8) -> bool;
    fn wait_after_m2_loss(&self) -> bool { false }
    fn pool(&mut self) -> &mut dyn Pool;
    fn submit_wmi(&mut self, command: &[u8]) -> bool;
    fn ethernet(&mut self, frame: &[u8], no_encrypt: bool) -> Result<(), Error>;
    fn data(&mut self, frame: &[u8]) -> Result<(), Error>;
    fn poll_data(&mut self) -> Result<Option<DataStatus>, Error>;
    fn peer_id(&self, id: u16) -> bool;
    fn next(&mut self, out: &mut [u8]) -> Result<Incoming, Error>;
    fn clear(&mut self, linked_rx: Option<&mut WcnRadio>) -> bool;
}

pub(crate) fn mac(v: u64) -> Option<Mac> {
    let m: Mac = v.to_be_bytes()[2..].try_into().ok()?;
    (v >> 48 == 0 && v != 0 && !frame::group(&m)).then_some(m)
}

/// Hardware and cipher support only. The caller still has to supply the permitted transmit channels.
pub fn supported(b: &HeardBss) -> bool {
    mac(b.bssid).is_some() && b.privacy && (1..=32).contains(&b.ssid_len)
        && JR510_SURVEY.contains(&b.channel) && (2..=wpa::handshake::RSNE_MAX).contains(&b.rsn_len)
        && b.rsn[0] == frame::RSN && usize::from(b.rsn[1]) + 2 == b.rsn_len
        && scan::security(&b.rsn[..b.rsn_len]) == Security::Wpa2
}

/// Diagnostic shape only. Do not retain peer addresses, frames, descriptor IDs or credentials.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct JoinCheck {
    step: &'static str,
    bytes: u16,
    status: Option<u16>,
    tx_pending: bool,
    early_reply: bool,
    retries: u8,
}

/// The exclusive borrow prevents replacing the survey or starting a second peer during a join.
pub struct Station<'a> {
    radio: &'a mut WcnRadio,
    io: &'a mut dyn PeerIo,
    index: usize,
    own: Mac,
    ap: Mac,
    pmk: Zeroizing<[u8; 32]>,
    handshake: Option<Supplicant>,
    phase: Phase,
    pending: Option<u32>,
    early: Option<Reply>,
    install: Option<peer::Install>,
    replay: receive::Replay,
    started: u64,
    last: JoinCheck,
    mgmt_retries: u8,
    response_since: Option<u64>,
    auth_no_ack_since: Option<u64>,
    m2_loss: bool,
    sequence: u16,
    retry_frame: bool,
    dropped_header: u8,
    completed_data: u64,
    lost_data: u64,
    last_data: Option<DataStatus>,
    loss: PeerLoss,
}

impl<'a> Station<'a> {
    pub fn join(radio: &'a mut WcnRadio, io: &'a mut dyn PeerIo, allowed: &[u8], ssid: &[u8],
                bssid: u64, channel: u8, pmk: &[u8; 32], now: u64) -> Result<Self, Error> {
        if !radio.can_rescan() { return Err(Error::Busy); }
        if !radio.station_services.management_wmi || !radio.station_services.peer_confirmation
            || !radio.full_reorder || radio.htt_version != (3, 109) || !radio.station_pool(io.pool())
            || radio.next_management > management::DESCRIPTORS - 2
        {
            return Err(Error::Unsupported);
        }
        let own = mac(radio.mac).ok_or(Error::Unsupported)?;
        let ap = mac(bssid).ok_or(Error::Unsupported)?;
        if own == ap || !allowed.contains(&channel) || ssid.iter().all(|&v| v == 0) { return Err(Error::Unsupported); }
        let index = radio.heard().iter().position(|b| b.bssid == bssid && b.channel == channel
            && supported(b) && &b.ssid[..b.ssid_len] == ssid).ok_or(Error::Unsupported)?;
        let b = &radio.heard()[index];
        let hs = Supplicant::new(own, ap, &scan::own_rsne(), &b.rsn[..b.rsn_len]).map_err(|_| Error::Unsupported)?;
        radio.clear_link();
        if !io.prepare(ap, channel) {
            if !io.clear(None) { radio.transport_failed(); }
            return Err(Error::Transport);
        }
        let sequence = radio.next_management as u16 + 1;
        let mut station = Self { radio, io, index, own, ap, pmk: Zeroizing::new(*pmk), handshake: Some(hs),
            phase: Phase::Authentication, pending: None, early: None, install: None, replay: receive::Replay::default(), started: now, last: JoinCheck::default(),
            mgmt_retries: 0, response_since: None, auth_no_ack_since: None, m2_loss: false, sequence, retry_frame: false, dropped_header: 0, completed_data: 0, lost_data: 0, last_data: None, loss: PeerLoss::default() };
        station.submit()?;
        Ok(station)
    }

    /// Report only the current step, never peer identifiers, frames or key material.
    pub fn stage(&self) -> &'static str {
        if let Some(install) = &self.install { return install.stage(); }
        match self.phase {
            Phase::Authentication => "AUTHENTICATION",
            Phase::Association => "ASSOCIATION",
            Phase::Peer(_) => "PEER CONFIRMATION",
            Phase::Keys => "WPA2 HANDSHAKE",
            Phase::Up => "LINK UP",
            Phase::Down => "LINK DOWN",
        }
    }

    pub fn join_check(&self) -> JoinCheck { self.last }

    pub fn waited_after_m2_loss(&self) -> bool { self.m2_loss }

    fn note(&mut self, step: &'static str, bytes: usize, status: Option<u16>) {
        self.last = JoinCheck { step, bytes: bytes.min(u16::MAX as usize) as u16, status,
            tx_pending: self.pending.is_some(), early_reply: self.early.is_some(), retries: self.mgmt_retries };
    }

    pub fn dropped_header(&self) -> u8 { self.dropped_header }

    // Only completed data descriptors count. No traffic identifiers, management frames or EAPOL.
    pub fn data_counts(&self) -> (u64, u64) { (self.completed_data, self.lost_data) }

    pub fn take_completion(&mut self) -> Option<DataStatus> { self.last_data.take() }

    pub fn linked(&self) -> bool { self.phase == Phase::Up }

    pub fn tick(&mut self, now: u64) -> Result<(), Error> {
        if self.phase == Phase::Down { return Err(Error::Left); }
        if !self.linked() && now.wrapping_sub(self.started) >= JOIN_MS
            || self.install.as_ref().is_some_and(|pending| pending.expired(now)) {
            return self.end(Error::Timeout, 0);
        }
        Ok(())
    }

    /// Management frames for other stations, other channels and unrelated transactions do not advance the join.
    fn management(&mut self, channel: u8, bytes: &[u8]) -> Result<(), Error> {
        let b = &self.radio.heard()[self.index];
        let Ok(h) = frame::header(bytes) else { return Ok(()) };
        if h.kind != frame::TYPE_MANAGEMENT || channel != b.channel || h.a2 != self.ap || h.a3 != self.ap
            || h.flags & !frame::RETRY != 0 || bytes[22] & 15 != 0 { return Ok(()); }
        let body = &bytes[h.len..];
        if matches!(h.subtype, frame::DEAUTHENTICATION | frame::DISASSOCIATION) && body.len() >= 2
            && (h.a1 == self.own || h.a1 == frame::BROADCAST) {
            self.note("DISCONNECT", bytes.len(), Some(u16::from_le_bytes([body[0], body[1]])));
            // The disconnect came from WMI, outside any HTT batch.
            self.disconnect_inner(u16::from_le_bytes([body[0], body[1]]), true)?;
            return Err(Error::Left);
        }
        if h.a1 != self.own || body.len() < 6 { return Ok(()); }
        match (self.phase, h.subtype) {
            (Phase::Authentication, frame::AUTHENTICATION) if body[..4] == [0, 0, 2, 0] => {
                if body[4..6] != [0, 0] { return self.end(Error::Refused, 0); }
                return self.reply(Reply::Authenticated);
            }
            (Phase::Association, frame::ASSOCIATION_RESPONSE) => {
                self.note("ASSOC RESPONSE", bytes.len(), Some(u16::from_le_bytes([body[2], body[3]])));
                let Some(peer) = peer::Association::parse(body, channel) else { return self.end(Error::Refused, 0); };
                return self.reply(Reply::Associated(peer));
            }
            _ => {}
        }
        Ok(())
    }

    /// Only a completed receive for this peer may reach the supplicant. The nonce comes from the local RNG.
    fn eapol(&mut self, channel: u8, eth: &[u8], random: &[u8; 32], now: u64) -> Result<(), Error> {
        self.tick(now)?;
        let b = &self.radio.heard()[self.index];
        if self.install.is_some() || !matches!(self.phase, Phase::Keys | Phase::Up) || b.channel != channel || eth.len() < 14
            || eth[..6] != self.own || eth[6..12] != self.ap || eth[12..14] != frame::ETHERTYPE_EAPOL.to_be_bytes() { return Ok(()); }
        if random == &[0; 32] { return self.end(Error::Handshake, 0); }
        let mut reply = Zeroizing::new([0; REPLY_MAX]);
        let hs = self.handshake.as_mut().ok_or(Error::Left)?;
        let mut step = match hs.receive(&eth[14..], random, &mut *self.pmk, &mut reply) {
            Ok(step) => step,
            Err(wpa::Error::Unexpected | wpa::Error::Replay | wpa::Error::Malformed) => return Ok(()),
            Err(_) => return self.end(Error::Handshake, 0),
        };
        let n = step.reply;
        self.deliver(&mut step, &reply[..n], now)
    }

    pub fn waiting(&self) -> usize { if self.linked() { self.radio.pending_rx_frames() } else { 0 } }

    pub fn event(&mut self) -> Option<RadioEvent> { self.radio.pop_event() }

    pub fn leave(&mut self) -> Result<(), Error> { self.disconnect(0) }

    fn disconnect(&mut self, reason: u16) -> Result<(), Error> {
        self.disconnect_inner(reason, false)
    }

    fn disconnect_inner(&mut self, reason: u16, outside_batch: bool) -> Result<(), Error> {
        if self.phase == Phase::Down { return Ok(()); }
        let linked = self.linked();
        let awaiting = self.pending.is_some() || matches!(self.phase, Phase::Peer(_)) || self.install.is_some();
        self.phase = Phase::Down;
        self.install = None;
        self.pmk.zeroize();
        self.handshake = None;
        let b = &self.radio.heard()[self.index];
        let (bssid, channel) = (b.bssid, b.channel);
        self.radio.clear_link();
        self.radio.push_event(RadioEvent::LinkDown { bssid, channel, reason });
        // Losing a completion leaves firmware with a DMA reference, even if peer cleanup succeeds.
        let clear = self.io.clear((outside_batch && linked && !awaiting).then_some(self.radio));
        if !clear || awaiting { self.radio.transport_failed(); }
        if !clear {
            return Err(Error::Transport);
        }
        Ok(())
    }

    fn end(&mut self, error: Error, reason: u16) -> Result<(), Error> {
        self.disconnect(reason)?;
        Err(error)
    }
}

impl Drop for Station<'_> {
    fn drop(&mut self) { let _ = self.leave(); }
}

#[cfg(test)]
mod tests;
