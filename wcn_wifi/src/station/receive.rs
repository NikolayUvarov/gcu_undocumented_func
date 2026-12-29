//! HTT in-order RX for the selected WCN3990 BSS. No raw DMA address leaves this path.
use super::{DataStatus, Error, Incoming, Phase, Station};
use crate::wmi_htt::{rx_ring::{self, Record, PAYLOAD}, Pool, BUF, MAX_ETH_FRAME, MIN_ETH_FRAME, POOL_SIZE};
use dot11::frame;
use zeroize::Zeroizing;

#[derive(Default)]
pub(super) struct Replay {
    pub pair: [u64; 17],
    pub group: [u64; 17],
    pub gtk: Option<u8>,
}

fn bytes(pool: &dyn Pool, offset: usize, dest: &mut [u8]) {
    for (i, block) in dest.chunks_mut(4).enumerate() {
        block.copy_from_slice(&pool.load(offset + i * 4).to_le_bytes()[..block.len()]);
    }
}

impl Station<'_> {
    /// Consume at most one transport message per call, returning to the modem loop between calls.
    pub fn pump(&mut self, random: &[u8; 32], now: u64) -> Result<bool, Error> {
        self.tick(now)?;
        match self.io.poll_data() {
            Ok(Some(status)) => {
                self.completed_data = self.completed_data.saturating_add(1);
                if status == DataStatus::NoAck { self.lost_data = self.lost_data.saturating_add(1); }
                self.last_data = Some(status);
                if self.linked() && self.install.is_none() {
                    self.loss.completed(status, now);
                } else {
                    self.loss = Default::default();
                }
            }
            Ok(None) => {}
            Err(_) => {
                self.note("DATA COMPLETION", 0, None);
                let _ = self.disconnect(0);
                self.radio.transport_failed();
                return Err(Error::Transport);
            }
        }
        let mut payload = Zeroizing::new([0; BUF]);
        match self.io.next(&mut *payload) {
            Ok(Incoming::Idle) => {
                self.idle(now)?;
                // Process queued receives first. A fresh protected frame cancels the loss observation.
                if self.loss.sustained() && now.wrapping_sub(self.loss.last) <= 1_000
                    && self.linked() && self.install.is_none() && self.pending.is_none() {
                    self.note("DATA ACK LOSS", 0, None);
                    self.disconnect_inner(0, true)?;
                    return Err(Error::Left);
                }
                return Ok(false);
            }
            Ok(Incoming::Wmi(n)) if n <= BUF => self.wmi_event(&payload[..n], now)?,
            Ok(Incoming::Htt(n)) if n <= BUF => {
                self.note("HTT DATA", n, None);
                self.htt_event(&payload[..n], random, now)?;
            }
            _ => {
                self.note("READ", 0, None);
                let _ = self.disconnect(0);
                self.radio.transport_failed();
                return Err(Error::Transport);
            }
        }
        Ok(true)
    }

    pub fn receive(&mut self, out: &mut [u8]) -> usize {
        if self.linked() { self.radio.pop_rx_frame(out).unwrap_or(0) } else { 0 }
    }

    pub fn send(&mut self, eth: &[u8]) -> Result<(), Error> {
        if !self.linked() { return Err(Error::Left); }
        if self.install.is_some() { return Err(Error::Busy); }
        if !(MIN_ETH_FRAME..=MAX_ETH_FRAME).contains(&eth.len()) || eth[6..12] != self.own
            || eth[..6] == [0; 6] || eth[12..14] == frame::ETHERTYPE_EAPOL.to_be_bytes()
        {
            return Err(Error::Refused);
        }
        match self.io.data(eth) {
            Ok(()) => Ok(()),
            Err(Error::Busy) => Err(Error::Busy),
            Err(_) => self.end(Error::Transport, 0),
        }
    }

    /// Validate the entire completion list before allowing any of its frames to advance the session.
    pub fn htt_event(&mut self, payload: &[u8], random: &[u8; 32], now: u64) -> Result<(), Error> {
        self.tick(now)?;
        match self.batch(payload, random, now) {
            Ok(false) => Ok(()),
            Ok(true) => Err(Error::NoAck),
            Err(e) => {
                // A partial receive may have left buffers out of the ring.
                let _ = self.disconnect(0);
                self.radio.transport_failed();
                Err(e)
            }
        }
    }

    // Report a lost reply only after returning the entire validated batch to firmware.
    fn batch(&mut self, payload: &[u8], random: &[u8; 32], now: u64) -> Result<bool, Error> {
        let (items, unknown) = rx_ring::station_items(payload, self.linked() && self.install.is_none()).map_err(|why| {
            self.note(why, payload.len(), None);
            Error::Transport
        })?;
        let id = u16::from_le_bytes([payload[2], payload[3]]);
        let peer = unknown == 0 && self.io.peer_id(id);
        let pool = self.io.pool();
        let posted = self.radio.posted_rx;
        if !self.radio.station_pool(pool) || pool.load(POOL_SIZE) as usize != posted {
            self.note("RX INDEX", payload.len(), None);
            return Err(Error::Transport);
        }
        let mut taken = 0;
        let mut deliver = 0u128;
        let mut flags = [0; rx_ring::SLOTS];
        for (i, item) in items.clone().enumerate() {
            let record = match rx_ring::checked_slot(pool, item, &mut taken) {
                Ok(record) => record,
                Err(why) => {
                    self.note(why, payload.len(), None);
                    return Err(Error::Transport);
                }
            };
            if peer && record.ethernet && item[10] & 1 == 0 {
                deliver |= 1u128 << i;
                flags[i] = record.attention;
            }
        }
        let mut processed = 0;
        let mut no_ack = false;
        for (i, item) in items.enumerate() {
            let record = rx_ring::checked_slot(self.io.pool(), item, &mut processed).map_err(|why| {
                self.note(why, payload.len(), None);
                Error::Transport
            })?;
            if deliver & (1u128 << i) != 0 {
                if !record.ethernet || record.attention != flags[i] {
                    self.note("RX CHANGED", payload.len(), None);
                    return Err(Error::Transport);
                }
                if !no_ack {
                    match self.msdu(record, random, now) {
                        Err(Error::NoAck) if self.phase == Phase::Down => no_ack = true,
                        other => other?,
                    }
                }
            }
        }
        // Return only completed slots after copying. Zero DONE and the old packet before publication.
        rx_ring::repost(self.radio, self.io.pool(), taken).map_err(|_| Error::Transport)?;
        self.dropped_header |= unknown;
        Ok(no_ack)
    }

    fn msdu(&mut self, record: Record, random: &[u8; 32], now: u64) -> Result<(), Error> {
        if !matches!(self.phase, Phase::Keys | Phase::Up) || self.install.is_some() { return Ok(()); }
        let Record { at, len, attention, .. } = record;
        let dma = self.io.pool();
        let mpdu = dma.load(at + 16);
        let protected = mpdu & (1 << 13) != 0;
        if attention & (3 << 3) != 0 || mpdu & (3 << 11) != 1 << 11
            || !matches!((protected, mpdu >> 28), (true, 6) | (false, 7)) { return Ok(()); }
        let mut raw = [0; 32];
        bytes(dma, at + 74 * 4, &mut raw);
        let Ok(h) = frame::header(&raw) else { return Ok(()); };
        if h.kind != frame::TYPE_DATA || !matches!(h.subtype, 0 | 8) || h.a2 != self.ap
            || h.flags & (frame::FROM_DS | frame::TO_DS | 4) != frame::FROM_DS
            || (h.flags & frame::PROTECTED != 0) != protected || raw[22] & 15 != 0
            || h.tid.is_some() && raw[24] & 128 != 0
        {
            return Ok(());
        }
        let group = frame::group(&h.a1);
        if group != (attention & 4 != 0) || !group && h.a1 != self.own { return Ok(()); }
        let pad = (dma.load(at + 20 * 4) as usize >> 10) & 7;
        let mut packet = Zeroizing::new([0; MAX_ETH_FRAME + 7]);
        bytes(dma, at + PAYLOAD, &mut packet[..len + pad]);
        // Some WCN3990 profiles deliver an unpadded frame. Accept only an unambiguous address match.
        let matches = |n| packet[n..n + 6] == h.a1 && packet[n + 6..n + 12] == h.a3;
        let offset = match (matches(0), pad != 0 && matches(pad)) {
            (true, false) => 0,
            (false, true) => pad,
            _ => return Ok(()),
        };
        let eth = &packet[offset..len + offset];
        let eapol = eth[12..14] == frame::ETHERTYPE_EAPOL.to_be_bytes();
        if protected {
            if self.phase != Phase::Up { return Ok(()); }
            let key = (dma.load(at + 52) as u8) >> 6;
            if group && self.replay.gtk != Some(key) || !group && key != 0 { return Ok(()); }
            let tid = h.tid.unwrap_or(16) as usize;
            let pn = u64::from(dma.load(at + 20)) | u64::from(dma.load(at + 24) & 0xffff) << 32;
            let floor = if group { &mut self.replay.group[tid] } else { &mut self.replay.pair[tid] };
            if pn <= *floor { return Ok(()); }
            *floor = pn;
            self.loss = Default::default();
        } else if self.phase != Phase::Keys || !eapol {
            return Ok(());
        }
        if eapol {
            return self.eapol(self.radio.heard()[self.index].channel, eth, random, now);
        }
        self.radio.queue_rx(eth);
        Ok(())
    }
}
