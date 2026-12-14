//! Qualcomm WMI-TLV command/event codec, HTT data framing, and `wlanfm`-compatible radio state (100005-MOB-0045, W7).
//! Wire constants follow ISC-licensed `ath10k/wmi-tlv.{c,h}` and `ath10k/htt.h` (layouts only).
//! Bridges WCN3990 WMI-TLV/HTT frames to MIND's `wlanfm.wit` semantics (`info`, `scan`, `results`, `join`, `leave`, `send`/`receive`).
#![allow(dead_code)]

use crate::qcom_ipc::shm::align4;

/// WMI-TLV command and event IDs (group << 12 | index, ath10k WMI-TLV).
pub const WMI_INIT_CMDID: u32 = 0x0000_0001;
pub const WMI_START_SCAN_CMDID: u32 = 0x0000_3001;
pub const WMI_STOP_SCAN_CMDID: u32 = 0x0000_3002;
pub const WMI_PDEV_SET_REGDOMAIN_CMDID: u32 = 0x0000_5001;
pub const WMI_VDEV_CREATE_CMDID: u32 = 0x0000_6001;
pub const WMI_VDEV_START_REQUEST_CMDID: u32 = 0x0000_6003;
pub const WMI_VDEV_UP_CMDID: u32 = 0x0000_6005;
pub const WMI_VDEV_DOWN_CMDID: u32 = 0x0000_6006;
pub const WMI_VDEV_INSTALL_KEY_CMDID: u32 = 0x0000_6009;
pub const WMI_PEER_CREATE_CMDID: u32 = 0x0000_7001;
pub const WMI_PEER_ASSOC_CMDID: u32 = 0x0000_7006;
pub const WMI_MGMT_TX_SEND_CMDID: u32 = 0x0000_9001;

pub const WMI_SERVICE_READY_EVENTID: u32 = 0x0000_1001;
pub const WMI_READY_EVENTID: u32 = 0x0000_1002;
pub const WMI_SCAN_EVENTID: u32 = 0x0000_3001;
pub const WMI_MGMT_RX_EVENTID: u32 = 0x0000_9001;

/// Common WMI-TLV tags (`header = (tag << 16) | len`).
pub const TAG_STRUCT_FIXED_PARAM: u16 = 0x0001;
pub const TAG_ARRAY_BYTE: u16 = 0x0005;
pub const TAG_ARRAY_UINT32: u16 = 0x0006;
pub const TAG_STRUCT_READY_EVENT: u16 = 0x0013;
pub const TAG_STRUCT_SCAN_EVENT: u16 = 0x001C;
pub const TAG_STRUCT_MGMT_RX_HDR: u16 = 0x0033;

pub const SCAN_EVENT_COMPLETED: u32 = 1 << 2;

/// HTT message types.
pub const HTT_H2T_VER_REQ: u8 = 0x00;
pub const HTT_H2T_TX_FRM: u8 = 0x02;
pub const HTT_T2H_VERSION_CONF: u8 = 0x00;
pub const HTT_T2H_RX_IND: u8 = 0x01;
pub const HTT_T2H_TX_COMPL_IND: u8 = 0x07;

pub const MAX_HEARD: usize = 32;
pub const MAX_EVENTS: usize = 16;
pub const MAX_ETH_FRAME: usize = 1514;
pub const MIN_ETH_FRAME: usize = 14;
pub const MAX_RX_FRAMES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BufferTooSmall,
    Truncated,
    BadTlv,
    NoLink,
    InvalidFrame,
    QueueFull,
}

/// Encodes one WMI-TLV command (`cmd_id` + TLVs padded to 4 bytes).
pub struct WmiWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> WmiWriter<'a> {
    pub fn new(buf: &'a mut [u8], cmd_id: u32) -> Result<Self, Error> {
        if buf.len() < 4 { return Err(Error::BufferTooSmall); }
        buf[0..4].copy_from_slice(&cmd_id.to_le_bytes());
        Ok(Self { buf, pos: 4 })
    }

    pub fn tlv(&mut self, tag: u16, payload: &[u8]) -> Result<&mut Self, Error> {
        let padded = align4(payload.len());
        if self.buf.len() - self.pos < 4 + padded { return Err(Error::BufferTooSmall); }
        let hdr = ((tag as u32) << 16) | (payload.len() as u32 & 0xFFFF);
        self.buf[self.pos..self.pos + 4].copy_from_slice(&hdr.to_le_bytes());
        self.buf[self.pos + 4..self.pos + 4 + payload.len()].copy_from_slice(payload);
        for b in &mut self.buf[self.pos + 4 + payload.len()..self.pos + 4 + padded] { *b = 0; }
        self.pos += 4 + padded;
        Ok(self)
    }

    pub fn finish(self) -> usize { self.pos }
}

/// Iterates WMI-TLV entries inside an incoming WMI event payload (after the 4-byte `event_id`).
pub struct WmiIter<'a> {
    body: &'a [u8],
    pos: usize,
}

impl<'a> WmiIter<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<(u32, Self), Error> {
        if raw.len() < 4 { return Err(Error::Truncated); }
        let event_id = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
        Ok((event_id, Self { body: &raw[4..], pos: 0 }))
    }

    pub fn next_tlv(&mut self) -> Result<Option<(u16, &'a [u8])>, Error> {
        if self.pos >= self.body.len() { return Ok(None); }
        if self.pos + 4 > self.body.len() { return Err(Error::BadTlv); }
        let hdr = u32::from_le_bytes([self.body[self.pos], self.body[self.pos + 1], self.body[self.pos + 2], self.body[self.pos + 3]]);
        let tag = (hdr >> 16) as u16;
        let len = (hdr & 0xFFFF) as usize;
        let start = self.pos + 4;
        let padded = align4(len);
        if start + padded > self.body.len() { return Err(Error::BadTlv); }
        self.pos = start + padded;
        Ok(Some((tag, &self.body[start..start + len])))
    }
}

/// Encodes an HTT H2T version request (4 bytes).
pub fn encode_htt_ver_req(out: &mut [u8]) -> Result<usize, Error> {
    if out.len() < 4 { return Err(Error::BufferTooSmall); }
    out[0..4].copy_from_slice(&[HTT_H2T_VER_REQ, 0, 0, 0]);
    Ok(4)
}

/// Wraps an Ethernet 802.3 frame (14..=1514 bytes) into an HTT H2T `TX_FRM` packet for CE4.
pub fn encode_htt_tx_frame(vdev_id: u8, msdu_id: u16, eth: &[u8], out: &mut [u8]) -> Result<usize, Error> {
    if eth.len() < MIN_ETH_FRAME || eth.len() > MAX_ETH_FRAME { return Err(Error::InvalidFrame); }
    let hdr_len = 12usize;
    if out.len() < hdr_len + eth.len() { return Err(Error::BufferTooSmall); }
    out[0] = HTT_H2T_TX_FRM;
    out[1] = 0x02; // Ethernet-II framing
    out[2] = vdev_id;
    out[3] = 0; // tid
    out[4..6].copy_from_slice(&(eth.len() as u16).to_le_bytes());
    out[6..8].copy_from_slice(&msdu_id.to_le_bytes());
    out[8..12].copy_from_slice(&0u32.to_le_bytes()); // peer_id / flags
    out[hdr_len..hdr_len + eth.len()].copy_from_slice(eth);
    Ok(hdr_len + eth.len())
}

/// Decoded HTT T2H packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttEvent<'a> {
    VersionConf { major: u8, minor: u8 },
    RxFrame { vdev_id: u8, eth: &'a [u8] },
    TxComplete { msdu_id: u16, status: u8 },
    Other(u8),
}

pub fn decode_htt_rx(pkt: &[u8]) -> Result<HttEvent<'_>, Error> {
    if pkt.len() < 4 { return Err(Error::Truncated); }
    match pkt[0] {
        HTT_T2H_VERSION_CONF => Ok(HttEvent::VersionConf { major: pkt[2], minor: pkt[1] }),
        HTT_T2H_RX_IND => {
            if pkt.len() < 8 { return Err(Error::Truncated); }
            let vdev_id = pkt[1];
            let frame_len = u16::from_le_bytes([pkt[4], pkt[5]]) as usize;
            if 8 + frame_len > pkt.len() { return Err(Error::Truncated); }
            Ok(HttEvent::RxFrame { vdev_id, eth: &pkt[8..8 + frame_len] })
        }
        HTT_T2H_TX_COMPL_IND => {
            if pkt.len() < 8 { return Err(Error::Truncated); }
            let status = pkt[1];
            let msdu_id = u16::from_le_bytes([pkt[4], pkt[5]]);
            Ok(HttEvent::TxComplete { msdu_id, status })
        }
        other => Ok(HttEvent::Other(other)),
    }
}

/// One scanned BSS record matching `idl/wlanfm.wit` `heard`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeardBss {
    pub bssid: u64,
    pub ssid: [u8; 32],
    pub ssid_len: usize,
    pub channel: u8,
    pub signal: u8, // minus dBm (60 = -60 dBm)
    pub privacy: bool,
    pub rsn: [u8; 257],
    pub rsn_len: usize,
    pub wpa: [u8; 257],
    pub wpa_len: usize,
}

impl HeardBss {
    pub const EMPTY: Self = Self {
        bssid: 0,
        ssid: [0; 32],
        ssid_len: 0,
        channel: 0,
        signal: 0,
        privacy: false,
        rsn: [0; 257],
        rsn_len: 0,
        wpa: [0; 257],
        wpa_len: 0,
    };
}

/// Radio event matching `idl/wlanfm.wit` `event`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioEvent {
    ScanDone,
    LinkUp { bssid: u64, channel: u8 },
    LinkDown { bssid: u64, channel: u8, reason: u16 },
}

/// Extracts a `HeardBss` from an 802.11 Beacon or Probe Response management frame (body starts at offset 24).
pub fn parse_beacon_or_probe_resp(mgmt: &[u8], channel: u8, signal_minus_dbm: u8) -> Option<HeardBss> {
    if mgmt.len() < 36 { return None; } // 24-byte 802.11 hdr + 12-byte fixed fields
    let fc0 = mgmt[0];
    let ftype = (fc0 >> 2) & 0x3;
    let subtype = (fc0 >> 4) & 0xF;
    if ftype != 0 || (subtype != 8 && subtype != 5) { return None; } // Beacon (8) or Probe Resp (5)
    let bssid = ((mgmt[16] as u64) << 40)
        | ((mgmt[17] as u64) << 32)
        | ((mgmt[18] as u64) << 24)
        | ((mgmt[19] as u64) << 16)
        | ((mgmt[20] as u64) << 8)
        | (mgmt[21] as u64);
    let cap = u16::from_le_bytes([mgmt[34], mgmt[35]]);
    let mut bss = HeardBss::EMPTY;
    bss.bssid = bssid;
    bss.channel = channel;
    bss.signal = signal_minus_dbm;
    bss.privacy = (cap & (1 << 4)) != 0;

    let mut at = 36;
    while at + 2 <= mgmt.len() {
        let eid = mgmt[at];
        let elen = mgmt[at + 1] as usize;
        if at + 2 + elen > mgmt.len() { break; }
        let body = &mgmt[at + 2..at + 2 + elen];
        let whole = &mgmt[at..at + 2 + elen];
        match eid {
            0 => {
                let n = elen.min(32);
                bss.ssid[..n].copy_from_slice(&body[..n]);
                bss.ssid_len = n;
            }
            3 if elen >= 1 => { bss.channel = body[0]; }
            48 => {
                let n = whole.len().min(bss.rsn.len());
                bss.rsn[..n].copy_from_slice(&whole[..n]);
                bss.rsn_len = n;
            }
            221 if elen >= 4 && &body[0..4] == &[0x00, 0x50, 0xF2, 0x01] => {
                let n = whole.len().min(bss.wpa.len());
                bss.wpa[..n].copy_from_slice(&whole[..n]);
                bss.wpa_len = n;
            }
            _ => {}
        }
        at += 2 + elen;
    }
    Some(bss)
}

/// Converts a 2.4 / 5 GHz center frequency in MHz to an 802.11 channel number.
pub const fn mhz_to_channel(mhz: u32) -> u8 {
    if mhz == 2484 { 14 }
    else if mhz >= 2412 && mhz <= 2472 { ((mhz - 2407) / 5) as u8 }
    else if mhz >= 5005 && mhz <= 5895 { ((mhz - 5000) / 5) as u8 }
    else { 0 }
}

/// Host radio state bridging WMI-TLV/HTT events to MIND's `wlanfm` service interface.
pub struct WcnRadio {
    pub mac: u64,
    pub ready: bool,
    pub scanning: bool,
    pub joined_bssid: u64,
    pub joined_channel: u8,
    pub country: [u8; 2],
    pub htt_version: (u8, u8),
    heard: [HeardBss; MAX_HEARD],
    heard_count: usize,
    events: [Option<RadioEvent>; MAX_EVENTS],
    ev_head: usize,
    ev_tail: usize,
    rx_frames: [[u8; MAX_ETH_FRAME]; MAX_RX_FRAMES],
    rx_lens: [usize; MAX_RX_FRAMES],
    rx_head: usize,
    rx_tail: usize,
    next_msdu_id: u16,
}

impl WcnRadio {
    pub const fn new() -> Self {
        Self {
            mac: 0,
            ready: false,
            scanning: false,
            joined_bssid: 0,
            joined_channel: 0,
            country: *b"00",
            htt_version: (0, 0),
            heard: [HeardBss::EMPTY; MAX_HEARD],
            heard_count: 0,
            events: [None; MAX_EVENTS],
            ev_head: 0,
            ev_tail: 0,
            rx_frames: [[0; MAX_ETH_FRAME]; MAX_RX_FRAMES],
            rx_lens: [0; MAX_RX_FRAMES],
            rx_head: 0,
            rx_tail: 0,
            next_msdu_id: 1,
        }
    }

    pub fn heard(&self) -> &[HeardBss] { &self.heard[..self.heard_count] }

    pub fn pop_event(&mut self) -> Option<RadioEvent> {
        if self.ev_head == self.ev_tail { return None; }
        let ev = self.events[self.ev_head].take();
        self.ev_head = (self.ev_head + 1) % MAX_EVENTS;
        ev
    }

    pub fn pop_rx_frame(&mut self, out: &mut [u8]) -> Option<usize> {
        if self.rx_head == self.rx_tail { return None; }
        let len = self.rx_lens[self.rx_head];
        let copy = len.min(out.len());
        out[..copy].copy_from_slice(&self.rx_frames[self.rx_head][..copy]);
        self.rx_head = (self.rx_head + 1) % MAX_RX_FRAMES;
        Some(copy)
    }

    pub fn pending_rx_frames(&self) -> usize {
        (self.rx_tail + MAX_RX_FRAMES - self.rx_head) % MAX_RX_FRAMES
    }

    /// Encodes a `WMI_START_SCAN_CMDID` for the requested channel list (clears prior scan results).
    pub fn build_start_scan(&mut self, channels: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        self.heard_count = 0;
        self.scanning = true;
        let mut w = WmiWriter::new(out, WMI_START_SCAN_CMDID)?;
        let mut fixed = [0u8; 16];
        fixed[0..4].copy_from_slice(&1u32.to_le_bytes()); // scan_id
        fixed[4..8].copy_from_slice(&0u32.to_le_bytes()); // vdev_id
        fixed[8..12].copy_from_slice(&(channels.len() as u32).to_le_bytes());
        w.tlv(TAG_STRUCT_FIXED_PARAM, &fixed)?;
        let mut freqs = [0u8; 64 * 4];
        let n = channels.len().min(64);
        for (i, &ch) in channels[..n].iter().enumerate() {
            let mhz: u32 = if ch == 14 { 2484 } else if ch <= 13 { 2407 + (ch as u32) * 5 } else { 5000 + (ch as u32) * 5 };
            freqs[i * 4..i * 4 + 4].copy_from_slice(&mhz.to_le_bytes());
        }
        w.tlv(TAG_ARRAY_UINT32, &freqs[..n * 4])?;
        Ok(w.finish())
    }

    /// Wraps an Ethernet frame from `wlanfm::send` into an HTT TX packet (refuses when not joined).
    pub fn build_tx_eth(&mut self, eth: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        if self.joined_bssid == 0 { return Err(Error::NoLink); }
        let id = self.next_msdu_id;
        self.next_msdu_id = self.next_msdu_id.wrapping_add(1).max(1);
        encode_htt_tx_frame(0, id, eth, out)
    }

    /// Processes an incoming WMI-TLV event frame.
    pub fn on_wmi_event(&mut self, raw: &[u8]) -> Result<(), Error> {
        let (event_id, mut iter) = WmiIter::parse(raw)?;
        match event_id {
            WMI_READY_EVENTID => {
                while let Some((tag, body)) = iter.next_tlv()? {
                    if tag == TAG_STRUCT_READY_EVENT && body.len() >= 12 {
                        // mac_addr stored in bytes 4..10 (two LE u32s in WMI MAC address struct)
                        self.mac = ((body[4] as u64) << 40)
                            | ((body[5] as u64) << 32)
                            | ((body[6] as u64) << 24)
                            | ((body[7] as u64) << 16)
                            | ((body[8] as u64) << 8)
                            | (body[9] as u64);
                        self.ready = true;
                    }
                }
            }
            WMI_SCAN_EVENTID => {
                while let Some((tag, body)) = iter.next_tlv()? {
                    if tag == TAG_STRUCT_SCAN_EVENT && body.len() >= 4 {
                        let ev_type = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
                        if ev_type & SCAN_EVENT_COMPLETED != 0 {
                            self.scanning = false;
                            self.push_event(RadioEvent::ScanDone);
                        }
                    }
                }
            }
            WMI_MGMT_RX_EVENTID => {
                let mut ch = 0u8;
                let mut signal = 0u8;
                while let Some((tag, body)) = iter.next_tlv()? {
                    if tag == TAG_STRUCT_MGMT_RX_HDR && body.len() >= 12 {
                        let mhz = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
                        let rssi_snr = u32::from_le_bytes([body[8], body[9], body[10], body[11]]);
                        ch = mhz_to_channel(mhz);
                        // Convert SNR-over-noise-floor (-95 dBm) into positive minus-dBm magnitude.
                        signal = 95u32.saturating_sub(rssi_snr.min(95)) as u8;
                    } else if tag == TAG_ARRAY_BYTE {
                        if let Some(bss) = parse_beacon_or_probe_resp(body, ch, signal) {
                            self.record_heard(bss);
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Processes an incoming HTT T2H packet (queues received Ethernet frames for `wlanfm::receive`).
    pub fn on_htt_rx<'a>(&mut self, pkt: &'a [u8]) -> Result<HttEvent<'a>, Error> {
        let ev = decode_htt_rx(pkt)?;
        match ev {
            HttEvent::VersionConf { major, minor } => { self.htt_version = (major, minor); }
            HttEvent::RxFrame { eth, .. } => {
                if eth.len() >= MIN_ETH_FRAME && eth.len() <= MAX_ETH_FRAME {
                    let next = (self.rx_tail + 1) % MAX_RX_FRAMES;
                    if next != self.rx_head {
                        self.rx_frames[self.rx_tail][..eth.len()].copy_from_slice(eth);
                        self.rx_lens[self.rx_tail] = eth.len();
                        self.rx_tail = next;
                    }
                }
            }
            _ => {}
        }
        Ok(ev)
    }

    fn record_heard(&mut self, bss: HeardBss) {
        if let Some(existing) = self.heard[..self.heard_count].iter_mut().find(|h| h.bssid == bss.bssid) {
            if bss.signal < existing.signal || existing.signal == 0 {
                *existing = bss;
            }
            return;
        }
        if self.heard_count < MAX_HEARD {
            self.heard[self.heard_count] = bss;
            self.heard_count += 1;
        }
    }

    fn push_event(&mut self, ev: RadioEvent) {
        let next = (self.ev_tail + 1) % MAX_EVENTS;
        if next != self.ev_head {
            self.events[self.ev_tail] = Some(ev);
            self.ev_tail = next;
        }
    }
}
