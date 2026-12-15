//! Qualcomm GLINK native protocol engine (100005-MOB-0045).
//! Implements VERSION/ACK, OPEN/OPEN_ACK, CLOSE/CLOSE_ACK, INTENT, RX_DONE/RX_DONE_W_REUSE,
//! RX_INTENT_REQ/ACK, TX_DATA/TX_DATA_CONT, READ_NOTIF and SIGNALS over any `Pipe` (glink-rpm or glink-smem).
//! Supports both intentless (RPM) and intent-based (mpss / IPCRTR) edges with multi-channel and chunked TX/RX.
#![allow(dead_code)]

use crate::shm::{align8, Pipe};

pub const VERSION: u16 = 1;
pub const FEATURE_INTENT_REUSE: u32 = 1 << 0;
pub const FEATURE_INTENTLESS: u32 = 1 << 1;

pub const CMD_VERSION: u16 = 0;
pub const CMD_VERSION_ACK: u16 = 1;
pub const CMD_OPEN: u16 = 2;
pub const CMD_CLOSE: u16 = 3;
pub const CMD_OPEN_ACK: u16 = 4;
pub const CMD_INTENT: u16 = 5;
pub const CMD_RX_DONE: u16 = 6;
pub const CMD_RX_INTENT_REQ: u16 = 7;
pub const CMD_RX_INTENT_REQ_ACK: u16 = 8;
pub const CMD_TX_DATA: u16 = 9;
pub const CMD_CLOSE_ACK: u16 = 11;
pub const CMD_TX_DATA_CONT: u16 = 12;
pub const CMD_READ_NOTIF: u16 = 13;
pub const CMD_RX_DONE_W_REUSE: u16 = 14;
pub const CMD_SIGNALS: u16 = 15;

pub const MAX_CHANNELS: usize = 8;
pub const MAX_NAME: usize = 32;
pub const MAX_INTENTS: usize = 64; // JR510 modem offers 31 IPCRTR intents immediately at open
pub const DEFAULT_BUF: usize = 0x4400; // matches JR510 IPCRTR max intent (17408 bytes)

/// Stock JR510 `IPCRTR` RX intent schedule: `(size, count)`.
pub const JR510_IPCRTR_INTENTS: &[(u32, usize)] = &[(0x800, 5), (0x2000, 3), (0x4400, 2)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotReady,
    ChannelTableFull,
    BadName,
    UnknownChannel,
    ChannelNotOpen,
    TxFull,
    TxBusy,
    NoRemoteIntent,
    PayloadTooLarge,
    IntentTableFull,
    Protocol(u16),
}

/// High-level events produced by `Glink::poll_one`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    VersionReady { version: u16, features: u32 },
    ChannelOpened { lcid: u16 },
    ChannelClosed { lcid: u16 },
    Data { lcid: u16, len: usize },
    IntentRequested { lcid: u16, size: u32 },
    RemoteIntent { lcid: u16, iid: u32, size: u32 },
    Signals { lcid: u16, signals: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Intent {
    iid: u32,
    size: u32,
    busy: bool,
    used: bool,
}

impl Intent {
    const EMPTY: Self = Self { iid: 0, size: 0, busy: false, used: false };
}

#[derive(Clone, Copy)]
struct Channel {
    used: bool,
    name: [u8; MAX_NAME],
    name_len: usize,
    lcid: u16,
    rcid: Option<u16>,
    local_open_sent: bool,
    local_open_acked: bool,
    remote_open: bool,
    local_closed: bool,
    local_intents: [Intent; MAX_INTENTS],
    remote_intents: [Intent; MAX_INTENTS],
    intent_req_pending: bool,
    signals: u32,
}

impl Channel {
    const EMPTY: Self = Self {
        used: false,
        name: [0; MAX_NAME],
        name_len: 0,
        lcid: 0,
        rcid: None,
        local_open_sent: false,
        local_open_acked: false,
        remote_open: false,
        local_closed: false,
        local_intents: [Intent::EMPTY; MAX_INTENTS],
        remote_intents: [Intent::EMPTY; MAX_INTENTS],
        intent_req_pending: false,
        signals: 0,
    };

    fn is_open(&self) -> bool { self.local_open_acked && self.remote_open && !self.local_closed }
    fn name_bytes(&self) -> &[u8] { &self.name[..self.name_len] }
}

#[derive(Clone, Copy)]
struct RxAssembly {
    lcid: u16,
    liid: u32,
    received: usize,
    remaining: usize,
}

#[derive(Clone, Copy)]
struct TxPending {
    lcid: u16,
    riid: u32,
    sent: usize,
    total: usize,
}

/// GLINK native protocol state machine with static RX/TX buffers of `BUF` bytes.
pub struct Glink<const BUF: usize = DEFAULT_BUF> {
    intentless: bool,
    jr510_mpss: bool,
    supported_features: u32,
    negotiated_features: u32,
    local_version_acked: bool,
    remote_version_seen: bool,
    version_announced: bool,
    next_lcid: u16,
    next_liid: u32,
    channels: [Channel; MAX_CHANNELS],
    rx_buf: [u8; BUF],
    rx_last_len: usize,
    rx_assembly: Option<RxAssembly>,
    tx_buf: [u8; BUF],
    tx_pending: Option<TxPending>,
}

impl<const BUF: usize> Glink<BUF> {
    /// Creates a GLINK engine; `intentless = true` for glink-rpm, `false` for glink-smem.
    pub fn new(intentless: bool) -> Self {
        let supported_features = if intentless { FEATURE_INTENTLESS } else { FEATURE_INTENT_REUSE };
        Self {
            intentless,
            jr510_mpss: false,
            supported_features,
            negotiated_features: 0,
            local_version_acked: false,
            remote_version_seen: false,
            version_announced: false,
            next_lcid: 1,
            next_liid: 1,
            channels: [Channel::EMPTY; MAX_CHANNELS],
            rx_buf: [0; BUF],
            rx_last_len: 0,
            rx_assembly: None,
            tx_buf: [0; BUF],
            tx_pending: None,
        }
    }

    /// The phone advertises more channels than we own. Only accept the pair used during WLAN boot.
    pub fn jr510_mpss() -> Self {
        let mut link = Self::new(false);
        link.jr510_mpss = true;
        link
    }

    fn permits_channel(&self, name: &[u8]) -> bool {
        !self.jr510_mpss || matches!(name, b"IPCRTR" | b"glink_ssr")
    }

    pub fn is_ready(&self) -> bool { self.local_version_acked && self.remote_version_seen }
    pub fn intent_reuse(&self) -> bool { !self.intentless && (self.negotiated_features & FEATURE_INTENT_REUSE != 0) }
    pub fn last_rx(&self) -> &[u8] { &self.rx_buf[..self.rx_last_len] }
    pub fn tx_busy(&self) -> bool { self.tx_pending.is_some() }

    /// Sends the initial `CMD_VERSION` handshake to the remote processor.
    pub fn start(&mut self, pipe: &mut impl Pipe) -> Result<(), Error> {
        self.send_cmd8(pipe, CMD_VERSION, VERSION, self.supported_features)?;
        pipe.kick();
        Ok(())
    }

    /// Opens a channel by name (e.g. `b"rpm_requests"` or `b"IPCRTR"`), returning its local channel ID (`lcid`).
    /// If the remote side already opened this channel name, reuses that slot and sends our `CMD_OPEN`.
    pub fn open_channel(&mut self, pipe: &mut impl Pipe, name: &[u8]) -> Result<u16, Error> {
        if !self.is_ready() { return Err(Error::NotReady); }
        if name.is_empty() || name.len() >= MAX_NAME || !self.permits_channel(name) { return Err(Error::BadName); }
        let idx = if let Some(i) = self.find_by_name(name) {
            i
        } else {
            let i = self.alloc_channel(name)?;
            i
        };
        let lcid = self.channels[idx].lcid;
        if !self.channels[idx].local_open_sent {
            let name_len = name.len() + 1; // NUL-terminated on wire
            let wire_len = 8 + align8(name_len);
            if pipe.tx_avail() < wire_len { return Err(Error::TxFull); }
            let mut pkt = [0u8; 8 + MAX_NAME + 8];
            write_hdr(&mut pkt[..8], CMD_OPEN, lcid, name_len as u32);
            pkt[8..8 + name.len()].copy_from_slice(name);
            pkt[8 + name.len()] = 0;
            pipe.tx_write(&pkt[..wire_len]);
            pipe.kick();
            self.channels[idx].local_open_sent = true;
            self.channels[idx].local_closed = false;
        }
        Ok(lcid)
    }

    /// Returns whether `lcid` has completed both local OPEN_ACK and remote OPEN.
    pub fn is_channel_open(&self, lcid: u16) -> bool {
        self.find_by_lcid(lcid).map_or(false, |i| self.channels[i].is_open())
    }

    /// Looks up a channel's `lcid` by name.
    pub fn channel_by_name(&self, name: &[u8]) -> Option<u16> {
        self.find_by_name(name).map(|i| self.channels[i].lcid)
    }

    /// Returns the name of `lcid`.
    pub fn channel_name(&self, lcid: u16) -> Option<&[u8]> {
        self.find_by_lcid(lcid).map(|i| self.channels[i].name_bytes())
    }

    /// Offers a single RX intent of `size` bytes on `lcid` (intent-based links only).
    pub fn offer_intent(&mut self, pipe: &mut impl Pipe, lcid: u16, size: u32) -> Result<u32, Error> {
        if self.intentless { return Ok(0); }
        let idx = self.find_by_lcid(lcid).ok_or(Error::UnknownChannel)?;
        if pipe.tx_avail() < 16 { return Err(Error::TxFull); }
        let slot = self.channels[idx].local_intents.iter().position(|it| !it.used).ok_or(Error::IntentTableFull)?;
        let iid = self.alloc_liid();
        self.channels[idx].local_intents[slot] = Intent { iid, size, busy: false, used: true };
        let mut pkt = [0u8; 16];
        write_hdr(&mut pkt[..8], CMD_INTENT, lcid, 1);
        pkt[8..12].copy_from_slice(&size.to_le_bytes());
        pkt[12..16].copy_from_slice(&iid.to_le_bytes());
        pipe.tx_write(&pkt);
        pipe.kick();
        Ok(iid)
    }

    /// Offers a batch of RX intents `(size, count)` (such as `JR510_IPCRTR_INTENTS`).
    pub fn offer_intents(&mut self, pipe: &mut impl Pipe, lcid: u16, spec: &[(u32, usize)]) -> Result<usize, Error> {
        let mut offered = 0;
        for &(size, count) in spec {
            for _ in 0..count {
                self.offer_intent(pipe, lcid, size)?;
                offered += 1;
            }
        }
        Ok(offered)
    }

    /// Sends `CMD_CLOSE` for `lcid`.
    pub fn close_channel(&mut self, pipe: &mut impl Pipe, lcid: u16) -> Result<(), Error> {
        let idx = self.find_by_lcid(lcid).ok_or(Error::UnknownChannel)?;
        self.send_cmd8(pipe, CMD_CLOSE, lcid, 0)?;
        self.channels[idx].local_closed = true;
        pipe.kick();
        Ok(())
    }

    /// Sends `CMD_SIGNALS` for `lcid`.
    pub fn send_signals(&mut self, pipe: &mut impl Pipe, lcid: u16, signals: u32) -> Result<(), Error> {
        let _ = self.find_by_lcid(lcid).ok_or(Error::UnknownChannel)?;
        self.send_cmd8(pipe, CMD_SIGNALS, lcid, signals)?;
        pipe.kick();
        Ok(())
    }

    /// Requests a remote RX intent of `size` bytes on `lcid`.
    pub fn request_intent(&mut self, pipe: &mut impl Pipe, lcid: u16, size: u32) -> Result<(), Error> {
        if self.intentless { return Ok(()); }
        let idx = self.find_by_lcid(lcid).ok_or(Error::UnknownChannel)?;
        self.send_cmd8(pipe, CMD_RX_INTENT_REQ, lcid, size)?;
        self.channels[idx].intent_req_pending = true;
        pipe.kick();
        Ok(())
    }

    /// Sends a payload on `lcid`. Automatically fragments across `TX_DATA` / `TX_DATA_CONT` if the FIFO is smaller
    /// than the payload; call `flush_tx` on subsequent wakeups / `READ_NOTIF` until `!tx_busy()`.
    /// On intent-based links, if no remote intent fits, automatically sends `CMD_RX_INTENT_REQ` and returns `NoRemoteIntent`.
    pub fn send(&mut self, pipe: &mut impl Pipe, lcid: u16, data: &[u8]) -> Result<(), Error> {
        if self.tx_pending.is_some() { return Err(Error::TxBusy); }
        if data.len() > BUF { return Err(Error::PayloadTooLarge); }
        let idx = self.find_by_lcid(lcid).ok_or(Error::UnknownChannel)?;
        if !self.channels[idx].is_open() { return Err(Error::ChannelNotOpen); }

        let riid = if self.intentless {
            0
        } else {
            match self.pick_remote_intent(idx, data.len() as u32) {
                Some(id) => id,
                None => {
                    if !self.channels[idx].intent_req_pending && pipe.tx_avail() >= 8 {
                        let _ = self.send_cmd8(pipe, CMD_RX_INTENT_REQ, lcid, data.len() as u32);
                        self.channels[idx].intent_req_pending = true;
                        pipe.kick();
                    }
                    return Err(Error::NoRemoteIntent);
                }
            }
        };

        self.tx_buf[..data.len()].copy_from_slice(data);
        self.tx_pending = Some(TxPending { lcid, riid, sent: 0, total: data.len() });
        self.flush_tx(pipe)?;
        Ok(())
    }

    /// Pushes as many pending TX chunks (`TX_DATA` / `TX_DATA_CONT`) as currently fit in the TX FIFO.
    /// Returns `Ok(true)` when no pending TX remains, `Ok(false)` when waiting for FIFO room (`READ_NOTIF`).
    pub fn flush_tx(&mut self, pipe: &mut impl Pipe) -> Result<bool, Error> {
        let Some(mut p) = self.tx_pending else { return Ok(true) };
        let mut wrote_any = false;
        while p.sent < p.total || (p.total == 0 && !wrote_any) {
            let avail = pipe.tx_avail();
            if avail < 24 && !(p.total == 0 && avail >= 16) { break; }
            let remaining = p.total - p.sent;
            let max_wire_data = (avail - 16) & !7;
            let chunk = remaining.min(max_wire_data);
            if chunk == 0 && remaining > 0 { break; }
            let left = remaining - chunk;
            let cmd = if p.sent == 0 { CMD_TX_DATA } else { CMD_TX_DATA_CONT };

            let mut hdr = [0u8; 16];
            write_hdr(&mut hdr[..8], cmd, p.lcid, p.riid);
            hdr[8..12].copy_from_slice(&(chunk as u32).to_le_bytes());
            hdr[12..16].copy_from_slice(&(left as u32).to_le_bytes());
            pipe.tx_write(&hdr);
            if chunk > 0 {
                let padded = align8(chunk);
                let tail_pad = padded - chunk;
                if tail_pad == 0 {
                    pipe.tx_write(&self.tx_buf[p.sent..p.sent + chunk]);
                } else {
                    let full_words = chunk & !7;
                    if full_words > 0 {
                        pipe.tx_write(&self.tx_buf[p.sent..p.sent + full_words]);
                    }
                    let mut last = [0u8; 8];
                    let rem = chunk - full_words;
                    last[..rem].copy_from_slice(&self.tx_buf[p.sent + full_words..p.sent + chunk]);
                    pipe.tx_write(&last);
                }
            }
            p.sent += chunk;
            wrote_any = true;
            if p.total == 0 { break; }
        }
        if wrote_any { pipe.kick(); }
        if p.sent >= p.total {
            self.tx_pending = None;
            Ok(true)
        } else {
            self.tx_pending = Some(p);
            Ok(false)
        }
    }

    /// Processes at most one GLINK command from `pipe`'s RX FIFO.
    /// Returns `Ok(None)` when no complete command is waiting or the command was handled internally.
    pub fn poll_one(&mut self, pipe: &mut impl Pipe) -> Result<Option<Event>, Error> {
        // Also opportunistically flush any pending fragmented TX if space opened up.
        if self.tx_pending.is_some() { let _ = self.flush_tx(pipe); }

        let avail = pipe.rx_avail();
        if avail < 8 { return Ok(None); }
        let mut hdr = [0u8; 8];
        pipe.rx_peek(0, &mut hdr);
        let cmd = u16::from_le_bytes([hdr[0], hdr[1]]);
        let param1 = u16::from_le_bytes([hdr[2], hdr[3]]);
        let param2 = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);

        // Do not consume a control request if its acknowledgement cannot be queued.
        if matches!(cmd, CMD_VERSION | CMD_CLOSE | CMD_RX_INTENT_REQ) && pipe.tx_avail() < 8 {
            return Ok(None);
        }
        match cmd {
            CMD_VERSION => {
                pipe.rx_advance(8);
                let agreed_ver = param1.min(VERSION);
                let agreed_feat = param2 & self.supported_features;
                self.negotiated_features = agreed_feat;
                self.remote_version_seen = true;
                self.send_cmd8(pipe, CMD_VERSION_ACK, agreed_ver, agreed_feat)?;
                pipe.kick();
                if self.is_ready() && !self.version_announced {
                    self.version_announced = true;
                    return Ok(Some(Event::VersionReady { version: agreed_ver, features: agreed_feat }));
                }
                Ok(None)
            }
            CMD_VERSION_ACK => {
                pipe.rx_advance(8);
                self.negotiated_features = param2 & self.supported_features;
                self.local_version_acked = true;
                if self.is_ready() && !self.version_announced {
                    self.version_announced = true;
                    return Ok(Some(Event::VersionReady { version: param1, features: self.negotiated_features }));
                }
                Ok(None)
            }
            CMD_OPEN => {
                let name_len = param2 as usize;
                let wire_len = 8usize.checked_add(align8(name_len)).ok_or(Error::Protocol(cmd))?;
                if avail < wire_len { return Ok(None); }
                let mut raw = [0u8; MAX_NAME];
                let copy_len = name_len.min(MAX_NAME);
                pipe.rx_peek(8, &mut raw[..copy_len]);

                let str_len = raw[..copy_len].iter().position(|&b| b == 0).unwrap_or(copy_len);
                let name = &raw[..str_len];
                if self.jr510_mpss {
                    if !self.permits_channel(name) {
                        pipe.rx_advance(wire_len);
                        return Ok(None);
                    }
                    if str_len + 1 != name_len || param1 == 0 || !self.is_ready() {
                        return Err(Error::Protocol(cmd));
                    }
                    if self.find_by_rcid(param1).is_some_and(|i| self.channels[i].name_bytes() != name) ||
                        self.find_by_name(name).is_some_and(|i| self.channels[i].rcid.is_some_and(|id| id != param1)) {
                        return Err(Error::Protocol(cmd));
                    }
                }
                let required = if self.jr510_mpss && name == b"glink_ssr" { 32 } else { 8 };
                if pipe.tx_avail() < required { return Ok(None); }
                pipe.rx_advance(wire_len);
                let idx = if let Some(i) = self.find_by_name(name) {
                    i
                } else {
                    self.alloc_channel(name)?
                };
                let opened = self.channels[idx].is_open();
                self.send_cmd8(pipe, CMD_OPEN_ACK, param1, 0)?;
                pipe.kick();
                self.channels[idx].rcid = Some(param1);
                self.channels[idx].remote_open = true;
                if self.jr510_mpss && name == b"glink_ssr" {
                    self.open_channel(pipe, name)?;
                }
                if !opened && self.channels[idx].is_open() {
                    return Ok(Some(Event::ChannelOpened { lcid: self.channels[idx].lcid }));
                }
                Ok(None)
            }
            CMD_OPEN_ACK => {
                pipe.rx_advance(8);
                if let Some(idx) = self.find_by_lcid(param1) {
                    if !self.channels[idx].local_open_sent || self.channels[idx].local_open_acked {
                        return Ok(None);
                    }
                    self.channels[idx].local_open_acked = true;
                    if self.channels[idx].is_open() {
                        return Ok(Some(Event::ChannelOpened { lcid: param1 }));
                    }
                }
                Ok(None)
            }
            CMD_CLOSE => {
                pipe.rx_advance(8);
                if self.jr510_mpss && self.find_by_rcid(param1).is_none() { return Ok(None); }
                self.send_cmd8(pipe, CMD_CLOSE_ACK, param1, 0)?;
                pipe.kick();
                if let Some(idx) = self.find_by_rcid(param1) {
                    self.channels[idx].remote_open = false;
                    return Ok(Some(Event::ChannelClosed { lcid: self.channels[idx].lcid }));
                }
                Ok(None)
            }
            CMD_CLOSE_ACK => {
                pipe.rx_advance(8);
                if let Some(idx) = self.find_by_lcid(param1) {
                    let lcid = self.channels[idx].lcid;
                    self.channels[idx] = Channel::EMPTY;
                    return Ok(Some(Event::ChannelClosed { lcid }));
                }
                Ok(None)
            }
            CMD_INTENT => {
                let count = param2 as usize;
                let wire_len = 8usize.checked_add(count.saturating_mul(8)).ok_or(Error::Protocol(cmd))?;
                if avail < wire_len { return Ok(None); }
                let mut last_ev = None;
                let chan_idx = self.find_by_rcid(param1);
                for k in 0..count {
                    let mut pair = [0u8; 8];
                    pipe.rx_peek(8 + k * 8, &mut pair);
                    let size = u32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
                    let iid = u32::from_le_bytes([pair[4], pair[5], pair[6], pair[7]]);
                    if let Some(idx) = chan_idx {
                        if let Some(slot) = self.channels[idx].remote_intents.iter().position(|it| !it.used) {
                            self.channels[idx].remote_intents[slot] = Intent { iid, size, busy: false, used: true };
                        }
                        self.channels[idx].intent_req_pending = false;
                        last_ev = Some(Event::RemoteIntent { lcid: self.channels[idx].lcid, iid, size });
                    }
                }
                pipe.rx_advance(wire_len);
                Ok(last_ev)
            }
            CMD_RX_DONE | CMD_RX_DONE_W_REUSE => {
                pipe.rx_advance(8);
                let reuse = cmd == CMD_RX_DONE_W_REUSE;
                if let Some(idx) = self.find_by_rcid(param1) {
                    for it in &mut self.channels[idx].remote_intents {
                        if it.used && it.iid == param2 {
                            if reuse { it.busy = false; } else { *it = Intent::EMPTY; }
                            break;
                        }
                    }
                }
                Ok(None)
            }
            CMD_RX_INTENT_REQ => {
                pipe.rx_advance(8);
                if let Some(idx) = self.find_by_rcid(param1) {
                    let lcid = self.channels[idx].lcid;
                    let can_grant = !self.intentless
                        && (param2 as usize) <= BUF
                        && self.channels[idx].local_intents.iter().any(|it| !it.used)
                        && pipe.tx_avail() >= 24;
                    self.send_cmd8(pipe, CMD_RX_INTENT_REQ_ACK, lcid, if can_grant { 1 } else { 0 })?;
                    if can_grant {
                        self.offer_intent(pipe, lcid, param2)?;
                    } else {
                        pipe.kick();
                    }
                    return Ok(Some(Event::IntentRequested { lcid, size: param2 }));
                }
                Ok(None)
            }
            CMD_RX_INTENT_REQ_ACK => {
                pipe.rx_advance(8);
                if param2 == 0 {
                    if let Some(idx) = self.find_by_rcid(param1) {
                        self.channels[idx].intent_req_pending = false;
                    }
                }
                Ok(None)
            }
            CMD_TX_DATA | CMD_TX_DATA_CONT => {
                if avail < 16 { return Ok(None); }
                let mut sizes = [0u8; 8];
                pipe.rx_peek(8, &mut sizes);
                let chunk_size = u32::from_le_bytes([sizes[0], sizes[1], sizes[2], sizes[3]]) as usize;
                let left_size = u32::from_le_bytes([sizes[4], sizes[5], sizes[6], sizes[7]]) as usize;
                let size = chunk_size.checked_add(left_size).ok_or(Error::PayloadTooLarge)?;
                if size > BUF { return Err(Error::PayloadTooLarge); }
                let wire_len = 16usize.checked_add(align8(chunk_size)).ok_or(Error::Protocol(cmd))?;
                if avail < wire_len { return Ok(None); }

                let Some(idx) = self.find_by_rcid(param1) else {
                    pipe.rx_advance(wire_len);
                    return if self.jr510_mpss { Ok(None) } else { Err(Error::UnknownChannel) };
                };
                let lcid = self.channels[idx].lcid;
                let start = match (cmd, self.rx_assembly) {
                    (CMD_TX_DATA, None) => 0,
                    (CMD_TX_DATA_CONT, Some(a)) if a.lcid == lcid && a.liid == param2 &&
                        a.remaining == size && chunk_size > 0 => a.received,
                    _ => return Err(Error::Protocol(cmd)),
                };
                if chunk_size == 0 && left_size != 0 { return Err(Error::Protocol(cmd)); }
                if self.jr510_mpss && (!self.channels[idx].is_open() ||
                    !self.channels[idx].local_intents.iter().any(|it| it.used && it.iid == param2 && it.size as usize >= start + size)) {
                    return Err(Error::Protocol(cmd));
                }
                // Keep the complete chunk in the FIFO until its acknowledgement fits.
                if (left_size > 0 || !self.intentless) && pipe.tx_avail() < 8 { return Ok(None); }
                let end = start + chunk_size;
                pipe.rx_peek(16, &mut self.rx_buf[start..end]);
                pipe.rx_advance(wire_len);
                if left_size > 0 {
                    self.send_cmd8(pipe, CMD_READ_NOTIF, 0, 0)?;
                    pipe.kick();
                }

                if left_size > 0 {
                    self.rx_assembly = Some(RxAssembly { lcid, liid: param2, received: end, remaining: left_size });
                    return Ok(None);
                }

                self.rx_assembly = None;
                self.rx_last_len = end;
                if !self.intentless {
                    let done_cmd = if self.intent_reuse() { CMD_RX_DONE_W_REUSE } else { CMD_RX_DONE };
                    self.send_cmd8(pipe, done_cmd, lcid, param2)?;
                    if !self.intent_reuse() {
                        for it in &mut self.channels[idx].local_intents {
                            if it.used && it.iid == param2 { *it = Intent::EMPTY; break; }
                        }
                    }
                    pipe.kick();
                }
                Ok(Some(Event::Data { lcid, len: end }))
            }
            CMD_READ_NOTIF => {
                pipe.rx_advance(8);
                let _ = self.flush_tx(pipe);
                Ok(None)
            }
            CMD_SIGNALS => {
                pipe.rx_advance(8);
                if let Some(idx) = self.find_by_rcid(param1) {
                    self.channels[idx].signals = param2;
                    return Ok(Some(Event::Signals { lcid: self.channels[idx].lcid, signals: param2 }));
                }
                Ok(None)
            }
            other => {
                pipe.rx_advance(8);
                Err(Error::Protocol(other))
            }
        }
    }

    fn send_cmd8(&self, pipe: &mut impl Pipe, cmd: u16, p1: u16, p2: u32) -> Result<(), Error> {
        if pipe.tx_avail() < 8 { return Err(Error::TxFull); }
        let mut buf = [0u8; 8];
        write_hdr(&mut buf, cmd, p1, p2);
        pipe.tx_write(&buf);
        Ok(())
    }

    fn alloc_channel(&mut self, name: &[u8]) -> Result<usize, Error> {
        let idx = self.channels.iter().position(|c| !c.used).ok_or(Error::ChannelTableFull)?;
        let lcid = self.next_lcid;
        self.next_lcid = self.next_lcid.wrapping_add(1).max(1);
        let mut ch = Channel::EMPTY;
        ch.used = true;
        ch.lcid = lcid;
        ch.name[..name.len()].copy_from_slice(name);
        ch.name_len = name.len();
        self.channels[idx] = ch;
        Ok(idx)
    }

    fn alloc_liid(&mut self) -> u32 {
        let id = self.next_liid;
        self.next_liid = self.next_liid.wrapping_add(1).max(1);
        id
    }

    fn find_by_name(&self, name: &[u8]) -> Option<usize> {
        self.channels.iter().position(|c| c.used && c.name_bytes() == name)
    }

    fn find_by_lcid(&self, lcid: u16) -> Option<usize> {
        self.channels.iter().position(|c| c.used && c.lcid == lcid)
    }

    fn find_by_rcid(&self, rcid: u16) -> Option<usize> {
        self.channels.iter().position(|c| c.used && c.rcid == Some(rcid))
    }

    fn pick_remote_intent(&mut self, idx: usize, need: u32) -> Option<u32> {
        let mut best: Option<(usize, u32)> = None;
        for (i, it) in self.channels[idx].remote_intents.iter().enumerate() {
            if it.used && !it.busy && it.size >= need {
                if best.map_or(true, |(_, sz)| it.size < sz) {
                    best = Some((i, it.size));
                }
            }
        }
        let (slot, _) = best?;
        self.channels[idx].remote_intents[slot].busy = true;
        Some(self.channels[idx].remote_intents[slot].iid)
    }
}

fn write_hdr(out: &mut [u8], cmd: u16, p1: u16, p2: u32) {
    out[0..2].copy_from_slice(&cmd.to_le_bytes());
    out[2..4].copy_from_slice(&p1.to_le_bytes());
    out[4..8].copy_from_slice(&p2.to_le_bytes());
}
