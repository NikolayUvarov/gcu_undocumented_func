//! WCN3990 host station for wlanfm 1.1. The station service selects the BSS, channel and PMK.
use crate::wmi_htt::{HeardBss, RadioEvent, WcnRadio, JR510_SURVEY};
use dot11::{frame::{self, Mac}, scan::{self, Security}};
use wpa::handshake::{Supplicant, REPLY_MAX};
use zeroize::{Zeroize, Zeroizing};

const JOIN_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Busy, Unsupported, Refused, Timeout, Transport, Handshake, Left }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase { Authentication, Association, Keys, Up, Down }

/// Success means peer completion, including device acknowledgement of an installed key, never just enqueue.
pub trait PeerIo {
    fn prepare(&mut self, ap: Mac, channel: u8) -> bool;
    fn management(&mut self, frame: &[u8]) -> bool;
    fn associate(&mut self, aid: u16) -> bool;
    fn eapol(&mut self, ethernet: &[u8]) -> bool;
    fn pairwise(&mut self, key: &[u8; 16]) -> bool;
    fn group(&mut self, id: u8, key: &[u8; 16], rsc: [u8; 8]) -> bool;
    fn clear(&mut self) -> bool;
}

fn mac(v: u64) -> Option<Mac> {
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
    started: u64,
}

impl<'a> Station<'a> {
    pub fn join(radio: &'a mut WcnRadio, io: &'a mut dyn PeerIo, allowed: &[u8], ssid: &[u8],
                bssid: u64, channel: u8, pmk: &[u8; 32], now: u64) -> Result<Self, Error> {
        if !radio.can_rescan() { return Err(Error::Busy); }
        let own = mac(radio.mac).ok_or(Error::Unsupported)?;
        let ap = mac(bssid).ok_or(Error::Unsupported)?;
        if own == ap || !allowed.contains(&channel) || ssid.iter().all(|&v| v == 0) { return Err(Error::Unsupported); }
        let index = radio.heard().iter().position(|b| b.bssid == bssid && b.channel == channel
            && supported(b) && &b.ssid[..b.ssid_len] == ssid).ok_or(Error::Unsupported)?;
        let b = &radio.heard()[index];
        let hs = Supplicant::new(own, ap, &scan::own_rsne(), &b.rsn[..b.rsn_len]).map_err(|_| Error::Unsupported)?;
        let mut out = [0; 32];
        let n = frame::authentication(&mut out, &own, &ap, 1, 0).map_err(|_| Error::Unsupported)?;
        radio.clear_link();
        if !io.prepare(ap, channel) || !io.management(&out[..n]) {
            if !io.clear() { radio.transport_failed(); }
            return Err(Error::Transport);
        }
        Ok(Self { radio, io, index, own, ap, pmk: Zeroizing::new(*pmk), handshake: Some(hs),
                  phase: Phase::Authentication, started: now })
    }

    pub fn linked(&self) -> bool { self.phase == Phase::Up }

    pub fn tick(&mut self, now: u64) -> Result<(), Error> {
        if self.phase == Phase::Down { return Err(Error::Left); }
        if !self.linked() && now.wrapping_sub(self.started) >= JOIN_MS { return self.end(Error::Timeout, 0); }
        Ok(())
    }

    /// Management frames for other stations, other channels and unrelated transactions do not advance the join.
    pub fn management(&mut self, channel: u8, bytes: &[u8], now: u64) -> Result<(), Error> {
        self.tick(now)?;
        let b = &self.radio.heard()[self.index];
        let Ok(h) = frame::header(bytes) else { return Ok(()) };
        if h.kind != frame::TYPE_MANAGEMENT || channel != b.channel || h.a2 != self.ap || h.a3 != self.ap
            || h.flags & !frame::RETRY != 0 || bytes[22] & 15 != 0 { return Ok(()); }
        let body = &bytes[h.len..];
        if matches!(h.subtype, frame::DEAUTHENTICATION | frame::DISASSOCIATION) && body.len() >= 2
            && (h.a1 == self.own || h.a1 == frame::BROADCAST) {
            return self.end(Error::Left, u16::from_le_bytes([body[0], body[1]]));
        }
        if h.a1 != self.own || body.len() < 6 { return Ok(()); }
        match (self.phase, h.subtype) {
            (Phase::Authentication, frame::AUTHENTICATION) if body[..4] == [0, 0, 2, 0] => {
                if body[4..6] != [0, 0] { return self.end(Error::Refused, 0); }
                let mut out = [0; 160];
                let capability = frame::CAPABILITY_ESS | frame::CAPABILITY_PRIVACY;
                let Ok(n) = frame::association_request(&mut out, &self.own, &self.ap, capability,
                    &b.ssid[..b.ssid_len], channel, true, Some(&scan::own_rsne()), 2, 0) else {
                    return self.end(Error::Unsupported, 0);
                };
                if !self.io.management(&out[..n]) { return self.end(Error::Transport, 0); }
                self.phase = Phase::Association;
            }
            (Phase::Association, frame::ASSOCIATION_RESPONSE) => {
                let aid = u16::from_le_bytes([body[4], body[5]]) & 0x3fff;
                if body[2..4] != [0, 0] || !(1..=2007).contains(&aid) { return self.end(Error::Refused, 0); }
                if !self.io.associate(aid) { return self.end(Error::Transport, 0); }
                self.phase = Phase::Keys;
            }
            _ => {}
        }
        Ok(())
    }

    /// Only a completed receive for this peer may reach the supplicant. The nonce comes from the local RNG.
    pub fn eapol(&mut self, channel: u8, eth: &[u8], random: &[u8; 32], now: u64) -> Result<(), Error> {
        self.tick(now)?;
        let b = &self.radio.heard()[self.index];
        if !matches!(self.phase, Phase::Keys | Phase::Up) || b.channel != channel || eth.len() < 14
            || eth[..6] != self.own || eth[6..12] != self.ap || eth[12..14] != frame::ETHERTYPE_EAPOL.to_be_bytes() { return Ok(()); }
        if random == &[0; 32] { return self.end(Error::Handshake, 0); }
        let mut reply = [0; REPLY_MAX];
        let hs = self.handshake.as_mut().ok_or(Error::Left)?;
        let mut step = match hs.receive(&eth[14..], random, &mut *self.pmk, &mut reply) {
            Ok(step) => step,
            Err(wpa::Error::Unexpected | wpa::Error::Replay | wpa::Error::Malformed) => return Ok(()),
            Err(_) => return self.end(Error::Handshake, 0),
        };
        let initial = self.phase == Phase::Keys && step.pairwise.is_some() && step.group.is_some();
        let pair = step.pairwise.as_mut().is_none_or(|tk| {
            let ok = self.io.pairwise(tk);
            tk.zeroize();
            ok
        });
        let group = step.group.as_mut().is_none_or(|(gtk, rsc)| {
            let ok = pair && self.io.group(gtk.id, &gtk.key, *rsc);
            gtk.key.zeroize();
            ok
        });
        if !pair || !group { return self.end(Error::Transport, 0); }
        let mut out = [0; 14 + REPLY_MAX];
        out[..6].copy_from_slice(&self.ap);
        out[6..12].copy_from_slice(&self.own);
        out[12..14].copy_from_slice(&frame::ETHERTYPE_EAPOL.to_be_bytes());
        out[14..14 + step.reply].copy_from_slice(&reply[..step.reply]);
        if !self.io.eapol(&out[..14 + step.reply]) { return self.end(Error::Transport, 0); }
        if initial {
            let bssid = b.bssid;
            self.phase = Phase::Up;
            self.radio.joined_bssid = bssid;
            self.radio.joined_channel = channel;
            self.radio.push_event(RadioEvent::LinkUp { bssid, channel });
        }
        Ok(())
    }

    pub fn event(&mut self) -> Option<RadioEvent> { self.radio.pop_event() }

    pub fn leave(&mut self) -> Result<(), Error> { self.disconnect(0) }

    fn disconnect(&mut self, reason: u16) -> Result<(), Error> {
        if self.phase == Phase::Down { return Ok(()); }
        self.phase = Phase::Down;
        self.pmk.zeroize();
        self.handshake = None;
        let b = &self.radio.heard()[self.index];
        let (bssid, channel) = (b.bssid, b.channel);
        self.radio.clear_link();
        self.radio.push_event(RadioEvent::LinkDown { bssid, channel, reason });
        if !self.io.clear() {
            self.radio.transport_failed();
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
