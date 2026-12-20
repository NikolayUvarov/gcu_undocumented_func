//! Qualcomm WMI-TLV command/event codec, HTT data framing, and `wlanfm`-compatible radio state (100005-MOB-0045, W7).
//! Wire constants follow ISC-licensed `ath10k/wmi-tlv.{c,h}` and `ath10k/htt.h` (layouts only).
//! The survey feeds wlanfm 1.1. The device path remains passive until peer and key completion is wired.
#![allow(dead_code)]

use crate::qcom_ipc::shm::align4;

#[path = "rx_ring.rs"]
pub mod rx_ring;

pub const POOL_SIZE: usize = 64 * 1024;
pub const SURVEY_POOL_SIZE: usize = POOL_SIZE + 4096 + 128 * BUF;
pub const BUF: usize = 2048;

pub trait Pool {
    fn base(&self) -> u64;
    fn len(&self) -> usize;
    fn load(&self, offset: usize) -> u32;
    fn store(&mut self, offset: usize, value: u32);
    fn barrier(&self);
}

/// WMI-TLV command and event IDs (group << 12 | index, ath10k WMI-TLV).
pub const WMI_INIT_CMDID: u32 = 0x0000_0001;
pub const WMI_START_SCAN_CMDID: u32 = 0x0000_3001;
pub const WMI_STOP_SCAN_CMDID: u32 = 0x0000_3002;
pub const WMI_PDEV_SET_REGDOMAIN_CMDID: u32 = 0x0000_4001;
pub const WMI_VDEV_CREATE_CMDID: u32 = 0x0000_5001;
pub const WMI_VDEV_START_REQUEST_CMDID: u32 = 0x0000_5003;
pub const WMI_VDEV_UP_CMDID: u32 = 0x0000_5005;
pub const WMI_VDEV_STOP_CMDID: u32 = 0x0000_5006;
pub const WMI_VDEV_DOWN_CMDID: u32 = 0x0000_5007;
pub const WMI_VDEV_INSTALL_KEY_CMDID: u32 = 0x0000_5009;
pub const WMI_PEER_CREATE_CMDID: u32 = 0x0000_6001;
pub const WMI_PEER_DELETE_CMDID: u32 = 0x0000_6002;
pub const WMI_PEER_ASSOC_CMDID: u32 = 0x0000_6005;
pub const WMI_MGMT_TX_SEND_CMDID: u32 = 0x0000_7008;

pub const WMI_SERVICE_READY_EVENTID: u32 = 1;
pub const WMI_READY_EVENTID: u32 = 2;
pub const WMI_SERVICE_AVAILABLE_EVENTID: u32 = 3;
pub const WMI_SCAN_EVENTID: u32 = 0x3001;
pub const WMI_VDEV_START_RESP_EVENTID: u32 = 0x5001;
pub const WMI_VDEV_STOPPED_EVENTID: u32 = 0x5002;
pub const WMI_UPDATE_STATS_EVENTID: u32 = 0x1d004;
pub const WMI_WLAN_FREQ_AVOID_EVENTID: u32 = 0x1d00a;
pub const WMI_ROAM_SCAN_CHANNEL_LIST_EVENTID: u32 = 0xb00a;
pub const WMI_MGMT_RX_EVENTID: u32 = 0x7001;

pub const TAG_ARRAY_UINT32: u16 = 16;
pub const TAG_ARRAY_BYTE: u16 = 17;
pub const TAG_ARRAY_STRUCT: u16 = 18;
pub const TAG_ARRAY_FIXED_STRUCT: u16 = 19;
pub const TAG_STRUCT_SERVICE_READY: u16 = 32;
pub const TAG_STRUCT_READY_EVENT: u16 = 35;
pub const TAG_STRUCT_SCAN_EVENT: u16 = 36;
pub const TAG_STRUCT_MGMT_RX_HDR: u16 = 44;
// CRC, decrypt, MIC or key-cache errors describe a single received frame.
const RX_ERROR: u32 = 0x01 | 0x08 | 0x10 | 0x20;
pub const TAG_STRUCT_AVOID_FREQ_RANGES: u16 = 71;
pub const TAG_STRUCT_START_SCAN: u16 = 77;
pub const TAG_STRUCT_SERVICE_AVAILABLE: u16 = 559;

pub const SCAN_EVENT_COMPLETED: u32 = 1 << 1;
pub const SCAN_REQUEST: u32 = 0xa001;
const SCAN_MS: usize = 10_000;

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
        if payload.len() > 65532 { return Err(Error::BadTlv); }
        let padded = align4(payload.len());
        if self.buf.len() - self.pos < 4 + padded { return Err(Error::BufferTooSmall); }
        let hdr = ((tag as u32) << 16) | padded as u32;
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
        Ok((event_id & 0xffffff, Self { body: &raw[4..], pos: 0 }))
    }

    pub fn next_tlv(&mut self) -> Result<Option<(u16, &'a [u8])>, Error> {
        if self.pos >= self.body.len() { return Ok(None); }
        if self.pos + 4 > self.body.len() { return Err(Error::BadTlv); }
        let hdr = u32::from_le_bytes([self.body[self.pos], self.body[self.pos + 1], self.body[self.pos + 2], self.body[self.pos + 3]]);
        let tag = (hdr >> 16) as u16;
        let len = (hdr & 0xFFFF) as usize;
        let start = self.pos + 4;
        if len % 4 != 0 || start + len > self.body.len() { return Err(Error::BadTlv); }
        self.pos = start + len;
        Ok(Some((tag, &self.body[start..start + len])))
    }
}

/// WCN3990 64-bit HTT ring with 127 dedicated buffers and one unused slot.
pub fn encode_htt_rx_ring(base: u64, out: &mut [u8]) -> Result<usize, Error> {
    const AREA: u64 = 4096 + 128 * 2048;
    if base == 0 || base & 4095 != 0 || base > (1u64 << 32) - AREA {
        return Err(Error::InvalidFrame);
    }
    let data = out.get_mut(..48).ok_or(Error::BufferTooSmall)?;
    data[..4].copy_from_slice(&[2, 1, 0, 0]);
    data[4..12].copy_from_slice(&base.to_le_bytes());
    data[12..20].copy_from_slice(&(base + 1024).to_le_bytes());
    // WCN3990 v2 offsets are in words, in the order of the HTT setup message.
    for (slot, value) in data[20..].chunks_exact_mut(2).zip([
        128u16, 2048, 0xffff, 127, 74, 90, 27, 37, 4, 26, 7, 12, 1, 2,
    ]) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    Ok(data.len())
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
    if mgmt.len() < 36 || mgmt[0] & 3 != 0 || mgmt[16] & 1 != 0 || mgmt[16..22] == [0; 6] {
        return None;
    }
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

    let mut ssid_seen = false;
    let mut ds_seen = false;
    let mut at = 36;
    while at + 2 <= mgmt.len() {
        let eid = mgmt[at];
        let elen = mgmt[at + 1] as usize;
        if at + 2 + elen > mgmt.len() { return None; }
        let body = &mgmt[at + 2..at + 2 + elen];
        let whole = &mgmt[at..at + 2 + elen];
        match eid {
            0 => {
                if ssid_seen || elen > bss.ssid.len() { return None; }
                ssid_seen = true;
                let n = elen;
                bss.ssid[..n].copy_from_slice(&body[..n]);
                bss.ssid_len = n;
            }
            3 => {
                // A neighbouring channel's beacon cannot move the result to a channel the receiver did not visit.
                if ds_seen || body != [channel] { return None; }
                ds_seen = true;
            }
            48 => {
                if bss.rsn_len != 0 { return None; }
                let n = whole.len().min(bss.rsn.len());
                bss.rsn[..n].copy_from_slice(&whole[..n]);
                bss.rsn_len = n;
            }
            221 if elen >= 4 && &body[0..4] == &[0x00, 0x50, 0xF2, 0x01] => {
                if bss.wpa_len != 0 { return None; }
                let n = whole.len().min(bss.wpa.len());
                bss.wpa[..n].copy_from_slice(&whole[..n]);
                bss.wpa_len = n;
            }
            _ => {}
        }
        at += 2 + elen;
    }
    (at == mgmt.len() && ssid_seen).then_some(bss)
}

/// Converts a 2.4 / 5 GHz center frequency in MHz to an 802.11 channel number.
pub const fn mhz_to_channel(mhz: u32) -> u8 {
    if mhz == 2484 { 14 }
    else if mhz >= 2412 && mhz <= 2472 && (mhz - 2407) % 5 == 0 { ((mhz - 2407) / 5) as u8 }
    else if mhz >= 5160 && mhz <= 5895 && mhz % 5 == 0 { ((mhz - 5000) / 5) as u8 }
    else { 0 }
}

/// The firmware offers services before the host supplies WMI_INIT resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceReady {
    pub abi_revision: u32,
    pub rf_chains: u32,
    pub memory_requests: u32,
    pub max_scan_channels: u32,
}

fn word(buf: &[u8], off: usize) -> Result<u32, Error> {
    let b = buf.get(off..off + 4).ok_or(Error::BadTlv)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn abi(buf: &[u8]) -> Result<u32, Error> {
    if word(buf, 0)? != 0x01000000 || word(buf, 8)? != 0x5f414351 ||
        word(buf, 12)? != 0x4c4d || word(buf, 16)? != 0 || word(buf, 20)? != 0 {
        return Err(Error::InvalidFrame);
    }
    word(buf, 4)
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct StationServices {
    pub management_htt: bool,
    pub management_wmi: bool,
    pub peer_confirmation: bool,
    pub regulatory_db: bool,
    pub coex_sar: bool,
}

fn service_ready(mut it: WmiIter<'_>) -> Result<(ServiceReady, bool, StationServices), Error> {
    let (tag, b) = it.next_tlv()?.ok_or(Error::BadTlv)?;
    if tag != TAG_STRUCT_SERVICE_READY || b.len() < 104 { return Err(Error::BadTlv); }
    let info = ServiceReady {
        abi_revision: abi(&b[4..])?,
        rf_chains: word(b, 36)?,
        memory_requests: word(b, 72)?,
        max_scan_channels: word(b, 76)?,
    };
    if info.rf_chains == 0 || info.memory_requests > 16 { return Err(Error::InvalidFrame); }
    let mut reg = false;
    let mut bitmap = false;
    let mut full_reorder = false;
    let mut services = StationServices::default();
    let mut requests = None;
    while let Some((tag, body)) = it.next_tlv()? {
        match tag {
            TAG_STRUCT_SERVICE_READY => return Err(Error::BadTlv),
            33 => {
                if reg || body.len() < 36 { return Err(Error::BadTlv); }
                reg = true;
            }
            TAG_ARRAY_UINT32 if !bitmap => {
                if body.is_empty() || body.len() % 4 != 0 { return Err(Error::BadTlv); }
                // The base WMI map stores only four services per little-endian word.
                let has = |id: usize| id < body.len() && body[id / 4 * 4] & (1 << (id % 4)) != 0;
                full_reorder = has(65);
                services = StationServices {
                    coex_sar: has(50), management_htt: has(75), management_wmi: has(76), peer_confirmation: has(79), regulatory_db: has(117),
                };
                bitmap = true;
            }
            TAG_ARRAY_STRUCT if requests.is_none() => {
                let mut list = WmiIter { body, pos: 0 };
                let mut count = 0;
                while let Some((kind, req)) = list.next_tlv()? {
                    if kind != 34 || req.len() < 16 || count >= 16 { return Err(Error::BadTlv); }
                    count += 1;
                }
                requests = Some(count);
            }
            _ => {}
        }
    }
    if !reg || !bitmap || requests != Some(info.memory_requests) { return Err(Error::BadTlv); }
    Ok((info, full_reorder, services))
}

/// One-chain JR510 profile, without host memory chunks. Never supply unowned DMA addresses.
pub fn build_jr510_init(service: ServiceReady, out: &mut [u8]) -> Result<usize, Error> {
    if service.rf_chains != 1 || service.memory_requests != 0 || service.abi_revision != 1186 {
        return Err(Error::InvalidFrame);
    }
    let mut w = WmiWriter::new(out, WMI_INIT_CMDID)?;
    let mut init = [0u8; 28];
    // The host advertises the ABI it implements, independent of the target revision.
    for (i, value) in [0x01000000u32, 53, 0x5f414351, 0x4c4d].iter().enumerate() {
        init[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut resources = [0u8; 44 * 4];
    let words: [u32; 44] = [
        4, 33, 4, 4, 2, 66, 16, 1, 1, // vdevs, peers, offload, keys, TIDs, AST and chain masks
        100, 100, 100, 40, 2, 4, 4, 4, 8, // timeouts, Ethernet decap, scan and roam
        0, 0, 0, 1024, 2, 0, 0, 0, 0, // multicast, debug, WDS and DMA options
        2, 1056, 2, 1, 32, 2, 5, 22, 6, 0, // GTK, MSDUs, fragment and filter limits
        1, 1, 0, 0, 0, 0, 0, // TDLS, OCB and optional host features
    ];
    for (i, value) in words.iter().enumerate() {
        resources[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    w.tlv(74, &init)?.tlv(75, &resources)?.tlv(TAG_ARRAY_STRUCT, &[])?;
    Ok(w.finish())
}

fn passive_channel(channel: u8) -> [u8; 24] {
    let mut body = [0; 24];
    let freq = (2407 + 5 * u32::from(channel)).to_le_bytes();
    body[..4].copy_from_slice(&freq);
    body[4..8].copy_from_slice(&freq);
    // Legacy G mode, passive only, no AP, power fields left zero.
    body[12..16].copy_from_slice(&0x281u32.to_le_bytes());
    body
}

/// Passive 2.4 GHz survey only. The station chooses a permitted set before calling.
pub fn passive_channels(channels: &[u8], out: &mut [u8]) -> Result<usize, Error> {
    channel_list(channels, 0, out)
}

fn channel_list(channels: &[u8], cap: u8, out: &mut [u8]) -> Result<usize, Error> {
    if channels.is_empty() || channels.len() > 13 { return Err(Error::InvalidFrame); }
    let mut entries = [0u8; 28 * 13];
    for (i, &channel) in channels.iter().enumerate() {
        if !(1..=13).contains(&channel) || channels[..i].contains(&channel) {
            return Err(Error::InvalidFrame);
        }
        let entry = &mut entries[i * 28..][..28];
        entry[..4].copy_from_slice(&[24, 0, 80, 0]);
        let mut fields = passive_channel(channel);
        channel_limits(&mut fields, cap);
        entry[4..].copy_from_slice(&fields);
    }
    let mut cmd = WmiWriter::new(out, 0x3003)?;
    cmd.tlv(79, &(channels.len() as u32).to_le_bytes())?.tlv(TAG_ARRAY_STRUCT, &entries[..28 * channels.len()])?;
    Ok(cmd.finish())
}

pub const JR510_SURVEY: &[u8] = &[1, 6, 8, 11];

// The initial world survey stays at zero. This replaces its list on the UZ receive-only bench.
pub(crate) fn passive_power_list(channel: u8, cap: u8, out: &mut [u8]) -> Result<usize, Error> {
    if channel != 8 || !(1..=5).contains(&cap) { return Err(Error::InvalidFrame); }
    channel_list(&[channel], cap, out)
}

fn channel_limits(fields: &mut [u8; 24], cap: u8) {
    fields[17] = 2 * cap;
    fields[18] = 2 * cap;
    fields[21] = cap;
}

/// Create the station on vdev zero, using only the address confirmed by DMS and WMI.
pub fn station_vdev(mac: [u8; 6], out: &mut [u8]) -> Result<usize, Error> {
    if mac[0] & 1 != 0 || mac == [0; 6] { return Err(Error::InvalidFrame); }
    let mut fixed = [0u8; 28];
    fixed[4] = 2;
    fixed[12..18].copy_from_slice(&mac);
    fixed[20] = 1; // One band record on the single pdev.
    // VDEV_TXRX_STREAMS uses band index zero for 2.4 GHz. Match the single-chain WMI_INIT masks.
    let mut streams = [0u8; 16];
    streams[..4].copy_from_slice(&((411u32 << 16) | 12).to_le_bytes());
    streams[8] = 1;
    streams[12] = 1;
    let mut cmd = WmiWriter::new(out, WMI_VDEV_CREATE_CMDID)?;
    cmd.tlv(86, &fixed)?.tlv(TAG_ARRAY_STRUCT, &streams)?;
    Ok(cmd.finish())
}

/// Add or remove one default peer on vdev zero. Neither command associates or sends a frame.
pub fn station_peer(ap: [u8; 6], create: bool, out: &mut [u8]) -> Result<usize, Error> {
    if ap[0] & 1 != 0 || ap == [0; 6] { return Err(Error::InvalidFrame); }
    let mut fixed = [0u8; 16];
    fixed[4..10].copy_from_slice(&ap);
    let (id, tag, size) = if create { (WMI_PEER_CREATE_CMDID, 97, 16) } else { (WMI_PEER_DELETE_CMDID, 98, 12) };
    let mut cmd = WmiWriter::new(out, id)?;
    cmd.tlv(tag, &fixed[..size])?;
    Ok(cmd.finish())
}

/// Start vdev zero without an SSID, peer, beacon generation or hardware acknowledgements.
pub fn passive_start(channel: u8, out: &mut [u8]) -> Result<usize, Error> {
    station_start(channel, false, 0, out)
}

pub(crate) fn station_start(channel: u8, active: bool, cap: u8, out: &mut [u8]) -> Result<usize, Error> {
    if !JR510_SURVEY.contains(&channel) { return Err(Error::InvalidFrame); }
    let mut fixed = [0; 72];
    fixed[8] = 100; // Beacon interval in TU.
    fixed[12] = 1; // DTIM period.
    fixed[68] = u8::from(!active);
    let mut fields = passive_channel(channel);
    if cap > 5 || (active && cap == 0) { return Err(Error::InvalidFrame); }
    if active { fields[12] &= !0x80; }
    channel_limits(&mut fields, cap);
    let mut cmd = WmiWriter::new(out, WMI_VDEV_START_REQUEST_CMDID)?;
    cmd.tlv(88, &fixed)?.tlv(80, &fields)?.tlv(TAG_ARRAY_STRUCT, &[])?;
    Ok(cmd.finish())
}

pub fn station_stop(out: &mut [u8]) -> Result<usize, Error> {
    let mut cmd = WmiWriter::new(out, WMI_VDEV_STOP_CMDID)?;
    cmd.tlv(93, &0u32.to_le_bytes())?;
    Ok(cmd.finish())
}

/// A corrupt receive is dropped without exposing its payload to the survey or station.
pub(crate) fn management_rx(mut iter: WmiIter<'_>) -> Result<Option<(u8, u8, &[u8])>, Error> {
    let (tag, b) = iter.next_tlv()?.ok_or(Error::BadTlv)?;
    if tag != TAG_STRUCT_MGMT_RX_HDR || b.len() < 40 { return Err(Error::BadTlv); }
    let channel = word(b, 0)?;
    let ch = match channel {
        1..=14 | 32..=179 => channel as u8,
        _ => mhz_to_channel(channel),
    };
    let signal = 95 - word(b, 4)?.min(95) as u8;
    let len = word(b, 16)? as usize;
    let status = word(b, 20)?;
    if ch == 0 || status & !RX_ERROR != 0 { return Err(Error::InvalidFrame); }
    let (kind, frame) = iter.next_tlv()?.ok_or(Error::BadTlv)?;
    if kind != TAG_ARRAY_BYTE || len > frame.len() { return Err(Error::BadTlv); }
    while let Some((tag, _)) = iter.next_tlv()? {
        if matches!(tag, TAG_STRUCT_MGMT_RX_HDR | TAG_ARRAY_BYTE) { return Err(Error::BadTlv); }
    }
    Ok((status == 0).then_some((ch, signal, &frame[..len])))
}

/// Host radio state bridging WMI-TLV/HTT events to MIND's `wlanfm` service interface.
pub struct WcnRadio {
    expected_mac: Option<[u8; 6]>,
    pub mac: u64,
    pub ready: bool,
    pub service: Option<ServiceReady>,
    pub available_reports: u8,
    pub(crate) tpc_services: Option<u8>,
    pub full_reorder: bool,
    pub station_services: StationServices,
    station_pool: Option<u64>,
    pub(crate) next_management: u32,
    pub(crate) posted_rx: usize,
    scan_id: u32,
    scan_start_ms: usize,
    scan_channels: [u64; 3],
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
            expected_mac: None,
            mac: 0,
            ready: false,
            service: None,
            available_reports: 0,
            tpc_services: None,
            full_reorder: false,
            station_services: StationServices { coex_sar: false, management_htt: false, management_wmi: false, peer_confirmation: false, regulatory_db: false },
            station_pool: None,
            next_management: 0,
            posted_rx: rx_ring::SLOTS,
            scan_id: 0,
            scan_start_ms: 0,
            scan_channels: [0; 3],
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

    pub fn expect_station_address(&mut self, mac: [u8; 6]) -> Result<(), Error> {
        if self.ready || self.expected_mac.is_some() || mac[0] & 1 != 0 || mac == [0; 6] {
            return Err(Error::InvalidFrame);
        }
        self.expected_mac = Some(mac);
        Ok(())
    }

    /// Called once with the private, validated CE grant before the first READY.
    pub fn bind_station_pool(&mut self, dma: &impl Pool) -> Result<(), Error> {
        let base = dma.base();
        if self.ready || self.station_pool.is_some() || dma.len() != SURVEY_POOL_SIZE
            || base == 0 || base & 4095 != 0 || base > (1u64 << 32) - SURVEY_POOL_SIZE as u64
        {
            return Err(Error::InvalidFrame);
        }
        self.station_pool = Some(base);
        Ok(())
    }

    pub(crate) fn station_pool(&self, dma: &dyn Pool) -> bool {
        self.station_pool == Some(dma.base()) && dma.len() == SURVEY_POOL_SIZE
    }

    pub fn scan_id(&self) -> u32 { self.scan_id }

    pub fn can_rescan(&self) -> bool {
        self.ready && !self.scanning && self.ev_head == self.ev_tail && self.joined_bssid == 0
    }

    pub fn heard(&self) -> &[HeardBss] { &self.heard[..self.heard_count] }

    // Skip any undelivered successes after a fatal transport error.
    pub fn terminal_event(&mut self) -> Option<RadioEvent> {
        if self.ready { return None; }
        while let Some(e) = self.pop_event() {
            if matches!(e, RadioEvent::LinkDown { .. }) { return Some(e); }
        }
        None
    }

    pub fn pop_event(&mut self) -> Option<RadioEvent> {
        if self.ev_head == self.ev_tail { return None; }
        let ev = self.events[self.ev_head].take();
        self.ev_head = (self.ev_head + 1) % MAX_EVENTS;
        ev
    }

    pub fn pop_rx_frame(&mut self, out: &mut [u8]) -> Option<usize> {
        if self.rx_head == self.rx_tail { return None; }
        let len = self.rx_lens[self.rx_head];
        if out.len() < len { return None; }
        out[..len].copy_from_slice(&self.rx_frames[self.rx_head][..len]);
        self.rx_head = (self.rx_head + 1) % MAX_RX_FRAMES;
        Some(len)
    }

    pub fn pending_rx_frames(&self) -> usize {
        (self.rx_tail + MAX_RX_FRAMES - self.rx_head) % MAX_RX_FRAMES
    }

    /// Passive survey with wildcard BSSID, channel statistics and dwell events.
    pub fn build_survey(&mut self, now: usize, out: &mut [u8]) -> Result<usize, Error> {
        self.encode_scan(JR510_SURVEY, now, out, true)
    }

    pub(crate) fn repeat_survey(&mut self, channels: &[u8], now: usize, out: &mut [u8]) -> Result<usize, Error> {
        let len = self.encode_scan(channels, now, out, true)?;
        out[8 + 24..8 + 28].copy_from_slice(&160u32.to_le_bytes());
        out[8 + 48..8 + 52].copy_from_slice(&950u32.to_le_bytes());
        Ok(len)
    }

    /// Encodes a `WMI_START_SCAN_CMDID` for the requested channel list (clears prior scan results).
    pub fn build_start_scan(&mut self, channels: &[u8], now_ms: usize, out: &mut [u8]) -> Result<usize, Error> {
        self.encode_scan(channels, now_ms, out, false)
    }

    fn encode_scan(&mut self, channels: &[u8], now_ms: usize, out: &mut [u8], survey: bool) -> Result<usize, Error> {
        if !self.ready { return Err(Error::NoLink); }
        if self.scanning || channels.is_empty() || channels.len() > 64 ||
            channels.len() > self.service.ok_or(Error::NoLink)?.max_scan_channels as usize {
            return Err(Error::InvalidFrame);
        }
        // Keep room for the completion and the previous results until their event is consumed.
        if self.ev_head != self.ev_tail { return Err(Error::QueueFull); }
        let scan_id = 0xa000 | ((self.scan_id + 1) & 0xfff);
        let mut fixed = [0u8; 100];
        // Passive scan on vdev 0, with explicit dwell and rest intervals in milliseconds.
        for (offset, value) in [(0, scan_id), (4, SCAN_REQUEST), (12, 1), (16, SCAN_EVENT_COMPLETED),
            (20, 40), (24, 110), (28, 50), (32, 500), (44, 25), (48, SCAN_MS as u32),
            (56, 0x21), (64, channels.len() as u32)] {
            fixed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let bssids: &[u8] = if survey {
            for (offset, value) in [(16, 11u32), (24, 320), (56, 0x31), (68, 1)] {
                fixed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            &[255, 255, 255, 255, 255, 255, 0, 0]
        } else { &[] };
        let mut freqs = [0u8; 64 * 4];
        let mut selected = [0u64; 3];
        for (i, &ch) in channels.iter().enumerate() {
            let mhz: u32 = match ch {
                1..=13 => 2407 + u32::from(ch) * 5,
                14 => 2484,
                32..=179 => 5000 + u32::from(ch) * 5,
                _ => return Err(Error::InvalidFrame),
            };
            let mask = &mut selected[usize::from(ch / 64)];
            let bit = 1u64 << (ch % 64);
            if *mask & bit != 0 { return Err(Error::InvalidFrame); }
            *mask |= bit;
            freqs[i * 4..i * 4 + 4].copy_from_slice(&mhz.to_le_bytes());
        }
        let mut w = WmiWriter::new(out, WMI_START_SCAN_CMDID)?;
        w.tlv(TAG_STRUCT_START_SCAN, &fixed)?;
        w.tlv(TAG_ARRAY_UINT32, &freqs[..channels.len() * 4])?;
        w.tlv(TAG_ARRAY_FIXED_STRUCT, &[])?;
        w.tlv(TAG_ARRAY_FIXED_STRUCT, bssids)?;
        w.tlv(TAG_ARRAY_BYTE, &[])?;
        self.scan_id = scan_id;
        self.scan_start_ms = now_ms;
        self.scan_channels = selected;
        self.heard_count = 0;
        self.scanning = true;
        Ok(w.finish())
    }

    /// End the local scan even when the target loses its completion. The WMI request has the same time limit.
    pub fn expire_scan(&mut self, now_ms: usize) {
        if self.scanning && now_ms.wrapping_sub(self.scan_start_ms) >= SCAN_MS {
            self.finish_scan();
        }
    }

    // A failed transport cannot publish a partial survey or accept another scan before reset.
    pub fn transport_failed(&mut self) {
        self.ready = false;
        self.scanning = false;
        self.clear_link();
        self.scan_channels = [0; 3];
        self.heard[..self.heard_count].fill(HeardBss::EMPTY);
        self.heard_count = 0;
    }

    fn finish_scan(&mut self) {
        self.scanning = false;
        self.scan_channels = [0; 3];
        self.push_event(RadioEvent::ScanDone);
    }

    /// Wraps an Ethernet frame from `wlanfm::send` into an HTT TX packet (refuses when not joined).
    pub fn build_tx_eth(&mut self, eth: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        if self.station_pool.is_some() || self.joined_bssid == 0 { return Err(Error::NoLink); }
        let id = self.next_msdu_id;
        self.next_msdu_id = self.next_msdu_id.wrapping_add(1).max(1);
        encode_htt_tx_frame(0, id, eth, out)
    }

    /// Processes an incoming WMI-TLV event frame.
    pub fn on_wmi_event(&mut self, raw: &[u8]) -> Result<(), Error> {
        let (event_id, mut iter) = WmiIter::parse(raw)?;
        match event_id {
            WMI_SERVICE_AVAILABLE_EVENTID => {
                let (tag, b) = iter.next_tlv()?.ok_or(Error::BadTlv)?;
                if tag != TAG_STRUCT_SERVICE_AVAILABLE || b.len() < 20 || b.len() % 4 != 0 {
                    return Err(Error::BadTlv);
                }
                while iter.next_tlv()?.is_some() {}
                self.available_reports = self.available_reports.checked_add(1).ok_or(Error::InvalidFrame)?;
                // Extended services 192 and 251 advertise enhanced TPC and TPC statistics respectively.
                if word(b, 0)? == 128 && b.len() == 20 {
                    let enhanced = word(b, 12)? & 1;
                    let stats = (word(b, 16)? >> 27) & 1;
                    self.tpc_services = Some((enhanced | stats << 1) as u8);
                }
            }
            WMI_SERVICE_READY_EVENTID => {
                if self.service.is_some() { return Err(Error::InvalidFrame); }
                let (info, reorder, station) = service_ready(iter)?;
                self.station_services = station;
                self.service = Some(info);
                self.full_reorder = reorder;
            }
            WMI_READY_EVENTID => {
                let service = self.service.ok_or(Error::InvalidFrame)?;
                if self.ready || service.memory_requests != 0 { return Err(Error::InvalidFrame); }
                let (tag, b) = iter.next_tlv()?.ok_or(Error::BadTlv)?;
                if tag != TAG_STRUCT_READY_EVENT || b.len() < 36 { return Err(Error::BadTlv); }
                if abi(b)? != service.abi_revision || word(b, 32)? != 0 ||
                    Some(&b[24..30]) != self.expected_mac.as_ref().map(|mac| mac.as_slice()) { return Err(Error::InvalidFrame); }
                while let Some((tag, _)) = iter.next_tlv()? {
                    if tag == TAG_STRUCT_READY_EVENT { return Err(Error::BadTlv); }
                }
                self.mac = b[24..30].iter().fold(0, |v, &x| (v << 8) | u64::from(x));
                self.ready = true;
            }
            WMI_SCAN_EVENTID => {
                let (tag, b) = iter.next_tlv()?.ok_or(Error::BadTlv)?;
                if tag != TAG_STRUCT_SCAN_EVENT || b.len() < 24 { return Err(Error::BadTlv); }
                let completed = word(b, 0)? & SCAN_EVENT_COMPLETED != 0 &&
                    word(b, 12)? == SCAN_REQUEST && word(b, 16)? == self.scan_id && word(b, 20)? == 0;
                while iter.next_tlv()?.is_some() {}
                if self.scanning && completed {
                    self.finish_scan();
                }
            }
            WMI_MGMT_RX_EVENTID => {
                let Some((ch, signal, frame)) = management_rx(iter)? else { return Ok(()); };
                if self.scanning && self.scan_channels[usize::from(ch / 64)] & (1u64 << (ch % 64)) != 0 {
                    if let Some(bss) = parse_beacon_or_probe_resp(frame, ch, signal) {
                        self.record_heard(bss);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn queue_rx(&mut self, eth: &[u8]) {
        let next = (self.rx_tail + 1) % MAX_RX_FRAMES;
        if next != self.rx_head && (MIN_ETH_FRAME..=MAX_ETH_FRAME).contains(&eth.len()) {
            self.rx_frames[self.rx_tail][..eth.len()].copy_from_slice(eth);
            self.rx_lens[self.rx_tail] = eth.len();
            self.rx_tail = next;
        }
    }

    /// Inline framing is unavailable on the DMA station. It receives through the checked ring only.
    pub fn on_htt_rx<'a>(&mut self, pkt: &'a [u8]) -> Result<HttEvent<'a>, Error> {
        if self.station_pool.is_some() { return Err(Error::InvalidFrame); }
        let ev = decode_htt_rx(pkt)?;
        match ev {
            HttEvent::VersionConf { major, minor } => { self.htt_version = (major, minor); }
            HttEvent::RxFrame { eth, .. } => self.queue_rx(eth),
            _ => {}
        }
        Ok(ev)
    }

    fn record_heard(&mut self, bss: HeardBss) {
        // Match dot11::scan::List: larger minus-dBm is weaker, zero is unknown.
        let weakness = |h: &HeardBss| if h.signal == 0 { u8::MAX } else { h.signal };
        let heard = &mut self.heard[..self.heard_count];
        if let Some(existing) = heard.iter_mut().find(|h| h.bssid == bss.bssid) {
            if weakness(&bss) < weakness(existing) { *existing = bss; }
        } else if self.heard_count < MAX_HEARD {
            self.heard[self.heard_count] = bss;
            self.heard_count += 1;
        } else if let Some(weakest) = heard.iter_mut().max_by_key(|h| weakness(h)) {
            if weakness(&bss) < weakness(weakest) { *weakest = bss; }
        }
    }

    pub(crate) fn clear_link(&mut self) {
        self.joined_bssid = 0;
        self.joined_channel = 0;
        self.rx_head = 0;
        self.rx_tail = 0;
    }

    pub(crate) fn push_event(&mut self, ev: RadioEvent) {
        let next = (self.ev_tail + 1) % MAX_EVENTS;
        if next != self.ev_head {
            self.events[self.ev_tail] = Some(ev);
            self.ev_tail = next;
        }
    }
}
