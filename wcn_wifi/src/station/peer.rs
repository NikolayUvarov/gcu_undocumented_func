//! WCN3990 station peer, vdev and CCMP confirmations on WMI endpoint one.
use super::{Error, Phase, Station};
use crate::wmi_htt::{self as wmi, WmiIter, WmiWriter};
use dot11::frame;
use wpa::handshake::{Step, REPLY_MAX};
use zeroize::{Zeroize, Zeroizing};

pub(super) const ASSOCIATED: u32 = 0x6006;
pub(super) const INSTALLED: u32 = 0x5003;
const INSTALL_MS: u64 = 2000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Association {
    pub aid: u16,
    caps: u16,
    rates: [u8; 12],
    count: usize,
}

impl Association {
    pub fn parse(body: &[u8], channel: u8) -> Option<Self> {
        if body.len() < 6 { return None; }
        let caps = u16::from_le_bytes([body[0], body[1]]);
        let aid = u16::from_le_bytes([body[4], body[5]]) & 0x3fff;
        let required = frame::CAPABILITY_ESS | frame::CAPABILITY_PRIVACY;
        if caps & required != required || body[2..4] != [0, 0] || !(1..=2007).contains(&aid) { return None; }
        let (base, more) = frame::rates(channel, true);
        let mut assoc = Self { aid, caps, rates: [0; 12], count: 0 };
        let mut seen = [false; 2];
        let mut ies = &body[6..];
        while !ies.is_empty() {
            let len = usize::from(*ies.get(1)?);
            let rates = ies.get(2..2 + len)?;
            let kind = ies[0];
            ies = &ies[2 + len..];
            if !matches!(kind, frame::RATES | frame::EXTENDED_RATES) { continue; }
            let extended = usize::from(kind == frame::EXTENDED_RATES);
            if seen[extended] || len == 0 || extended == 0 && len > 8 { return None; }
            seen[extended] = true;
            for &rate in rates {
                let matched = base.iter().chain(more).find(|&&v| v & 127 == rate & 127);
                let Some(&hw) = matched else {
                    if rate & 128 != 0 { return None; }
                    continue;
                };
                if !assoc.rates[..assoc.count].contains(&hw) {
                    assoc.rates[assoc.count] = hw;
                    assoc.count += 1;
                }
            }
        }
        (seen[0] && assoc.count > 0).then_some(assoc)
    }
}

// A successful firmware reply is required for each key, even when both arrived in the same M3.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key { Pairwise, Group(u8) }

impl Key {
    fn fields(self) -> (u32, u32) {
        match self { Self::Pairwise => (0, 0), Self::Group(id) => (u32::from(id), 1) }
    }
}

struct Group {
    id: u8,
    key: Zeroizing<[u8; 16]>,
    rsc: [u8; 8],
}

pub(super) struct Install {
    started: u64,
    waiting: Key,
    rsc: [u8; 8],
    next: Option<Group>,
    reply: Zeroizing<[u8; 14 + REPLY_MAX]>,
    len: usize,
    initial: bool,
}

impl Install {
    pub(super) fn stage(&self) -> &'static str {
        match self.waiting { Key::Pairwise => "PAIRWISE INSTALL", Key::Group(_) => "GROUP INSTALL" }
    }

    pub fn expired(&self, now: u64) -> bool { now.wrapping_sub(self.started) >= INSTALL_MS }
}

impl Station<'_> {
    pub(super) fn associate(&mut self, peer: Association) -> Result<(), Error> {
        let mut body = [0; 76];
        body[..6].copy_from_slice(&self.ap);
        body[12] = 1;
        body[16..18].copy_from_slice(&peer.aid.to_le_bytes());
        body[20] = 1 | 4; // Open-system authentication done, PTK four-way exchange required.
        body[24..26].copy_from_slice(&peer.caps.to_le_bytes());
        body[28] = 10;
        body[48] = 1;
        body[56] = 1; // One stream on the 2.4 GHz legacy G station.
        body[68] = peer.count as u8;
        let mut command = [0; 124];
        let mut w = WmiWriter::new(&mut command, wmi::WMI_PEER_ASSOC_CMDID).unwrap();
        w.tlv(101, &body).unwrap().tlv(wmi::TAG_ARRAY_BYTE, &peer.rates[..peer.count]).unwrap()
            .tlv(wmi::TAG_ARRAY_BYTE, &[]).unwrap().tlv(102, &[0; 16]).unwrap();
        let len = w.finish();
        self.phase = Phase::Peer(peer.aid);
        self.note("PEER SUBMIT", len, None);
        if !self.io.submit_wmi(&command[..len]) { return self.end(Error::Transport, 0); }
        Ok(())
    }

    pub(super) fn confirm(&mut self, event: u32, mut iter: WmiIter<'_>) -> Result<(), Error> {
        self.note("CONFIRM TLV", 0, None);
        let Ok(Some((tag, body))) = iter.next_tlv() else { return self.end(Error::Transport, 0); };
        self.note("CONFIRM TAG", body.len(), Some(tag));
        if !matches!(iter.next_tlv(), Ok(None)) || !matches!((event, tag, body.len()),
            (ASSOCIATED, 434, 16) | (INSTALLED, 42, 24)) {
            return self.end(Error::Transport, 0);
        }
        if body[..4] != [0; 4] || body[4..10] != self.ap { return Ok(()); }
        if event == ASSOCIATED {
            let Phase::Peer(aid) = self.phase else { return Ok(()); };
            // The status word follows the padded MAC. A missing peer cannot authorize VDEV_UP.
            let status = u32::from_le_bytes(body[12..16].try_into().unwrap());
            self.note("PEER STATUS", body.len(), u16::try_from(status).ok());
            if status != 0 { return self.end(Error::Transport, 0); }
            let mut data = [0; 16];
            data[4..6].copy_from_slice(&aid.to_le_bytes());
            data[8..14].copy_from_slice(&self.ap);
            let mut cmd = [0; 24];
            WmiWriter::new(&mut cmd, wmi::WMI_VDEV_UP_CMDID).unwrap().tlv(92, &data).unwrap();
            self.note("VDEV UP", cmd.len(), None);
            if !self.io.submit_wmi(&cmd) { return self.end(Error::Transport, 0); }
            self.phase = Phase::Keys;
            return Ok(());
        }
        let Some(install) = self.install.as_ref() else { return Ok(()); };
        let (index, flags) = install.waiting.fields();
        if body[12..16] != index.to_le_bytes() || body[16..20] != flags.to_le_bytes() { return Ok(()); }
        let status = u32::from_le_bytes(body[20..24].try_into().unwrap());
        self.note("KEY STATUS", body.len(), u16::try_from(status).ok());
        if status != 0 { return self.end(Error::Transport, 0); }
        let install = self.install.as_mut().unwrap();
        match install.waiting {
            Key::Pairwise => self.replay.pair.fill(0),
            Key::Group(id) => {
                self.replay.gtk = Some(id);
                self.replay.group.fill(u64::from_le_bytes(install.rsc) & 0xffff_ffff_ffff);
            }
        }
        if let Some(group) = install.next.take() {
            install.rsc = group.rsc;
            install.waiting = Key::Group(group.id);
            return self.send_key(Key::Group(group.id), &group.key, group.rsc);
        }
        let sent = self.io.ethernet(&install.reply[..install.len], install.initial);
        let initial = install.initial;
        self.install = None;
        if let Err(e) = sent {
            self.note("KEY REPLY TX", 0, None);
            return self.end(e, 0);
        }
        if initial {
            let b = &self.radio.heard()[self.index];
            let (bssid, channel) = (b.bssid, b.channel);
            self.phase = Phase::Up;
            self.radio.joined_bssid = bssid;
            self.radio.joined_channel = channel;
            self.radio.push_event(wmi::RadioEvent::LinkUp { bssid, channel });
        }
        Ok(())
    }

    pub(super) fn deliver(&mut self, step: &mut Step, reply: &[u8], now: u64) -> Result<(), Error> {
        let mut out = Zeroizing::new([0; 14 + REPLY_MAX]);
        out[..6].copy_from_slice(&self.ap);
        out[6..12].copy_from_slice(&self.own);
        out[12..14].copy_from_slice(&frame::ETHERTYPE_EAPOL.to_be_bytes());
        out[14..14 + reply.len()].copy_from_slice(reply);
        let len = 14 + reply.len();
        let pair = step.pairwise.as_mut().map(|key| {
            let value = Zeroizing::new(*key);
            key.zeroize();
            value
        });
        let mut group = step.group.as_mut().map(|(gtk, rsc)| {
            let value = Group { id: gtk.id, key: Zeroizing::new(gtk.key), rsc: *rsc };
            gtk.key.zeroize();
            value
        });
        let initial = self.phase == Phase::Keys && pair.is_some() && group.is_some();
        let (waiting, key, rsc) = if let Some(pair) = pair {
            (Key::Pairwise, pair, [0; 8])
        } else if let Some(group) = group.take() {
            (Key::Group(group.id), group.key, group.rsc)
        } else {
            if let Err(e) = self.io.ethernet(&out[..len], self.phase == Phase::Keys) {
                // A retired M2 can lack a MAC ACK even when the AP received it. Wait once under the original join deadline.
                if e == Error::NoAck && self.phase == Phase::Keys && !self.m2_loss && self.io.wait_after_m2_loss()
                    && self.handshake.as_ref().is_some_and(|hs| hs.ptk().is_none())
                {
                    self.m2_loss = true;
                    self.note("M2 NO ACK WAIT", 0, None);
                    return Ok(());
                }
                self.note("HANDSHAKE REPLY TX", 0, None);
                return self.end(e, 0);
            }
            return Ok(());
        };
        self.install = Some(Install { started: now, waiting, rsc, next: group, reply: out, len, initial });
        self.send_key(waiting, &key, rsc)
    }

    fn send_key(&mut self, kind: Key, key: &[u8; 16], rsc: [u8; 8]) -> Result<(), Error> {
        let (index, flags) = kind.fields();
        let mut body = [0; 92];
        body[4..10].copy_from_slice(&self.ap);
        body[12..16].copy_from_slice(&index.to_le_bytes());
        body[16..20].copy_from_slice(&flags.to_le_bytes());
        body[20] = 4; // CCMP-128.
        body[24..32].copy_from_slice(&rsc);
        body[80] = 16;
        let mut cmd = Zeroizing::new([0; 120]);
        WmiWriter::new(&mut *cmd, wmi::WMI_VDEV_INSTALL_KEY_CMDID).unwrap()
            .tlv(96, &body).unwrap().tlv(wmi::TAG_ARRAY_BYTE, key).unwrap();
        if !self.io.submit_wmi(&*cmd) { return self.end(Error::Transport, 0); }
        Ok(())
    }
}
