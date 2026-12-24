//! Single-owner transport from a completed JR510 survey to the WCN station (100005-MOB-0057).
use crate::ce::{ce_base, CeBus, REG_CURRENT_DRRI, REG_CURRENT_SRRI, REG_DR_BA_LO, REG_DR_WR_INDEX,
    REG_SR_BA_LO, REG_SR_WR_INDEX};
use crate::htc::{self, Event, Htc};
use crate::htt_transmit::Transmitter;
use crate::station::{DataStatus, Error, Incoming, PeerIo};
use crate::wmi_htt::{self as wmi, Pool, WmiIter, WmiWriter, BUF, SURVEY_POOL_SIZE};
use zeroize::{Zeroize, Zeroizing};

mod policy;
use policy::Policy;
pub use policy::{b54_unit, Check, Completion, PowerStats, RateReport, Tpc, VdevPower};

const WAIT: usize = 500;
// Keep the payload budget of eight maximum messages, with two bytes per record for kind and length.
const DEFER_CAP: usize = 8 * (BUF + 2);
const HTT: u16 = 1 << 15;

pub struct Queue {
    bytes: [u8; DEFER_CAP],
    first: usize,
    used: usize,
    count: usize,
    claimed: bool,
}

impl Queue {
    pub const fn new() -> Self {
        Self { bytes: [0; DEFER_CAP], first: 0, used: 0, count: 0, claimed: false }
    }

    fn put(&mut self, kind: Incoming, bytes: &[u8]) -> Result<(), Error> {
        let len = bytes.len();
        if len == 0 || len > BUF || len + 2 > DEFER_CAP - self.used { return Err(Error::Transport); }
        let header = match kind {
            Incoming::Wmi(n) if n == len => n as u16,
            Incoming::Htt(n) if n == len => HTT | n as u16,
            _ => return Err(Error::Transport),
        };
        let at = (self.first + self.used) % DEFER_CAP;
        let [lo, hi] = header.to_le_bytes();
        self.bytes[at] = lo;
        self.bytes[(at + 1) % DEFER_CAP] = hi;
        let start = (at + 2) % DEFER_CAP;
        let split = len.min(DEFER_CAP - start);
        self.bytes[start..start + split].copy_from_slice(&bytes[..split]);
        self.bytes[..len - split].copy_from_slice(&bytes[split..]);
        self.used += len + 2;
        self.count += 1;
        Ok(())
    }

    fn pop(&mut self, out: &mut [u8]) -> Result<Incoming, Error> {
        if self.count == 0 { return Ok(Incoming::Idle); }
        let at = self.first;
        let hi = (at + 1) % DEFER_CAP;
        let header = u16::from_le_bytes([self.bytes[at], self.bytes[hi]]);
        let len = usize::from(header & !HTT);
        if len == 0 || len > BUF || len + 2 > self.used || len > out.len() { return Err(Error::Transport); }
        let start = (at + 2) % DEFER_CAP;
        let split = len.min(DEFER_CAP - start);
        out[..split].copy_from_slice(&self.bytes[start..start + split]);
        out[split..len].copy_from_slice(&self.bytes[..len - split]);
        self.bytes[start..start + split].zeroize();
        self.bytes[..len - split].zeroize();
        self.bytes[at] = 0;
        self.bytes[hi] = 0;
        self.first = (start + len) % DEFER_CAP;
        self.used -= len + 2;
        self.count -= 1;
        Ok(if header & HTT != 0 { Incoming::Htt(len) } else { Incoming::Wmi(len) })
    }
}

// Only transport metadata and validation results, never addresses, peer IDs or frame bytes.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ScanCheck {
    pub event: u32,
    pub reason: u32,
    pub mhz: u32,
    pub seen: usize,
    pub expected: usize,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct MapCheck {
    pub phase: &'static str,
    pub step: &'static str,
    pub pipe: u8,
    pub bytes: u16,
    pub endpoint: u8,
    pub flags: u8,
    pub kind: u8,
    pub event: u32,
    pub detail: &'static str,
    pub maps: u16,
    pub outstanding: u16,
    pub deferred: usize,
    pub passive_flow: bool,
    pub flow: bool,
}

// An idle CE1 read replaces MapCheck. Keep the whole failed wait for the active flow separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowCheck {
    pub elapsed_ms: usize,
    pub ce1_copies: usize,
    pub ce2_copies: usize,
    pub last_wmi: Option<u32>,
    pub last_htt: Option<u8>,
    pub delete_pending: bool,
    pub ce2_pending: Option<bool>,
}

// HTT RX uses 11-bit identifiers. The same AP can gain new IDs during key installation.
const PEER_IDS: usize = 1 << 11;

#[derive(Default)]
struct PeerIds([u64; PEER_IDS / 64]);

impl PeerIds {
    fn contains(&self, id: u16) -> bool {
        (id as usize) < PEER_IDS && self.0[id as usize / 64] & (1u64 << (id % 64)) != 0
    }

    fn empty(&self) -> bool { self.0.iter().all(|&word| word == 0) }

    fn insert(&mut self, id: u16) -> Result<(), Error> {
        let word = self.0.get_mut(id as usize / 64).ok_or(Error::Transport)?;
        let bit = 1u64 << (id % 64);
        if *word & bit != 0 { return Err(Error::Transport); }
        *word |= bit;
        Ok(())
    }

    fn remove(&mut self, id: u16) -> Result<(), Error> {
        if !self.contains(id) { return Err(Error::Transport); }
        self.0[id as usize / 64] &= !(1u64 << (id % 64));
        Ok(())
    }
}

// Separate from the last ring read, which can change while releasing a failed session.
#[derive(Debug, Default, Clone, Copy)]
pub struct TxCheck {
    pub step: &'static str,
    pub attempts: u8,
    pub submitted_ms: usize,
    pub status: Option<u8>,
    pub copied: bool,
    pub polls: usize,
    pub ce1_copies: usize,
    pub ce2_copies: usize,
    pub last_wmi: Option<u32>,
    pub last_htt: Option<u8>,
    pub elapsed: usize,
    pub deferred: usize,
}

pub struct Device<'a, I, D> {
    io: &'a mut I,
    dma: &'a mut D,
    htc: &'a mut Htc,
    queue: &'a mut Queue,
    now: fn() -> usize,
    base: u64,
    rx: usize,
    htt: usize,
    sent: usize,
    tx: Transmitter,
    tx_check: TxCheck,
    data_since: Option<usize>,
    bank: bool,
    started: bool,
    up: bool,
    ap: Option<[u8; 6]>,
    peers: PeerIds,
    removing: bool,
    delete_reply: Option<[u8; 6]>,
    failed: bool,
    prefer_htt: bool,
    stage: &'static str,
    mapping: MapCheck,
    flow_pool: Option<u16>,
    flow_failure: Option<FlowCheck>,
    policy: Policy,
    channel: u8,
    narrow_list: bool,
    scan: ScanCheck,
    check: Check,
    measured: Option<fn(usize)>,
}

impl<'a, I: CeBus, D: Pool> Device<'a, I, D> {
    pub fn take(io: &'a mut I, dma: &'a mut D, htc: &'a mut Htc, queue: &'a mut Queue, now: fn() -> usize,
                rx: usize, sent: usize) -> Result<Self, Error> {
        if queue.claimed || !htc.setup_complete || htc.endpoint_for(htc::SVC_WMI_CONTROL) != Some(1)
            || htc.endpoint_for(htc::SVC_HTT_DATA) != Some(2) || !(4..=6).contains(&sent) || !(1..1024).contains(&rx)
            || dma.len() != SURVEY_POOL_SIZE || dma.base() == 0 || dma.base() & 4095 != 0
            || dma.base() > (1u64 << 32) - SURVEY_POOL_SIZE as u64 { return Err(Error::Transport); }
        let device = Self { base: dma.base(), io, dma, htc, queue, now, rx, sent, htt: 1,
            tx: Transmitter::new(), tx_check: TxCheck::default(), data_since: None, bank: false, started: false, up: false, ap: None, peers: PeerIds::default(),
            removing: false, delete_reply: None, failed: false, prefer_htt: false, stage: "IDLE", mapping: MapCheck::default(),
            flow_pool: None, flow_failure: None, policy: Policy::world(), channel: 0, narrow_list: false, scan: ScanCheck::default(), check: Check::default(), measured: None };
        device.ready(1, 1024, 32, 1)?;
        device.ready(2, 0, 64, rx % 64)?;
        device.ready(3, 5120, 32, sent)?;
        device.queue.claimed = true;
        Ok(device)
    }

    pub fn tx_check(&self) -> TxCheck { self.tx_check }

    pub fn flow_failure(&self) -> Option<FlowCheck> { self.flow_failure }

    pub fn map_check(&self) -> MapCheck {
        MapCheck { flow: self.flow_pool.is_some(), deferred: self.queue.count,
            outstanding: self.peers.0.iter().map(|w| w.count_ones() as u16).sum(), ..self.mapping }
    }

    fn ready(&self, pipe: usize, ring: usize, size: usize, slot: usize) -> Result<(), Error> {
        let ce = ce_base(pipe);
        let (reg, wr, done) = if pipe == 3 { (REG_SR_BA_LO, REG_SR_WR_INDEX, REG_CURRENT_SRRI) }
            else { (REG_DR_BA_LO, REG_DR_WR_INDEX, REG_CURRENT_DRRI) };
        let read = |r| self.io.read32(ce + r) as usize;
        if self.failed || self.dma.base() != self.base || self.dma.len() != SURVEY_POOL_SIZE
            || read(reg) != self.base as usize + ring || read(reg + 4) != 0 || read(reg + 8) != size
            || read(wr) != slot || read(done) != slot { return Err(Error::Transport); }
        Ok(())
    }

    fn wait(&self, start: usize) -> Result<(), Error> {
        if (self.now)().wrapping_sub(start) >= WAIT { return Err(Error::Timeout); }
        core::hint::spin_loop();
        Ok(())
    }

    fn post(&mut self, pipe: usize, ring: usize, size: usize, slot: usize, buf: usize, n: usize, since: Option<usize>) -> Result<usize, Error> {
        self.ready(pipe, ring, size, slot)?;
        let ce = ce_base(pipe);
        let (wr, rd) = if pipe == 3 { (REG_SR_WR_INDEX, REG_CURRENT_SRRI) } else { (REG_DR_WR_INDEX, REG_CURRENT_DRRI) };
        let desc = ring + slot * 16;
        let address = (self.base + buf as u64) as u32;
        self.dma.store(desc, address);
        self.dma.store(desc + 4, 0);
        self.dma.store(desc + 8, n as u32);
        self.dma.store(desc + 12, 0);
        self.dma.barrier();
        let next = (slot + 1) % size;
        if let Some(start) = since { self.wait(start)?; }
        self.io.write32(ce + wr, next as u32);
        let start = since.unwrap_or_else(|| (self.now)());
        loop {
            let done = self.io.read32(ce + rd) as usize;
            if self.io.read32(ce + wr) as usize != next { return Err(Error::Transport); }
            if done == next { break; }
            if done != slot { return Err(Error::Transport); }
            self.wait(start)?;
        }
        self.dma.barrier();
        let len = (self.dma.load(desc + 8) & 0xffff) as usize;
        if self.dma.load(desc) != address || self.dma.load(desc + 4) & 15 != 0
            || !(htc::HEADER_SIZE..=BUF).contains(&len) || pipe == 3 && len != n { return Err(Error::Transport); }
        Ok(len)
    }

    fn pending(&self, pipe: usize, size: usize, slot: usize) -> Result<bool, Error> {
        let ce = ce_base(pipe);
        let producer = self.io.read32(ce + REG_SR_WR_INDEX) as usize;
        if producer >= size || self.io.read32(ce + REG_CURRENT_SRRI) as usize != slot { return Err(Error::Transport); }
        Ok(producer != slot)
    }

    fn read(&mut self, htt: bool, out: &mut [u8; BUF]) -> Result<Incoming, Error> {
        self.read_since(htt, out, None)
    }

    fn read_since(&mut self, htt: bool, out: &mut [u8; BUF], since: Option<usize>) -> Result<Incoming, Error> {
        let (pipe, ring, size, slot, buf) = if htt { (1, 1024, 32, self.htt % 32, 49152) }
            else { (2, 0, 64, self.rx % 64, 8192 + (self.rx % 12) * BUF) };
        let mapping = self.stage.starts_with("CLEAR ") || matches!(self.stage, "MAP" | "PROBE FLOW" | "MGMT" | "ASSOC" | "UP" | "KEY" | "SURVEY" | "HTT TX");
        if mapping {
            self.mapping = MapCheck { phase: if self.stage == "MAP" || self.stage == "PROBE FLOW" { self.mapping.phase } else { self.stage },
                maps: self.mapping.maps,
                passive_flow: self.mapping.passive_flow, pipe: pipe as u8,
                step: "RING", ..MapCheck::default() };
        }
        self.ready(pipe, ring, size, slot)?;
        if !self.pending(pipe, size, slot)? { return Ok(Incoming::Idle); }
        if mapping { self.mapping.step = "DMA"; }
        let n = self.post(pipe, ring, size, slot, buf, 0, since)?;
        if mapping { self.mapping.step = "HEADER"; self.mapping.bytes = n as u16; }
        if htt { self.htt = self.htt.wrapping_add(1); } else { self.rx = self.rx.wrapping_add(1); }
        for (i, block) in out[..n].chunks_mut(4).enumerate() {
            block.copy_from_slice(&self.dma.load(buf + 4 * i).to_le_bytes()[..block.len()]);
            self.dma.store(buf + 4 * i, 0);
        }
        let header = htc::FrameHeader::decode(&out[..n]).map_err(|_| Error::Transport)?;
        if mapping { self.mapping.endpoint = header.endpoint_id; self.mapping.flags = header.flags; }
        if htc::HEADER_SIZE + header.payload_len as usize != n || if htt {
            header.endpoint_id != 2 || header.flags != 0
        } else { header.endpoint_id > 1 || header.flags & !htc::FLAG_HAS_TRAILER != 0 } { return Err(Error::Transport); }
        if mapping { self.mapping.step = "HTC"; }
        let before = self.htc.credits(1);
        let event = self.htc.on_rx(&out[..n]).map_err(|_| Error::Transport)?;
        if self.htc.credits(1) > 1 { return Err(Error::Transport); }
        let incoming = match event {
            Event::TrailerOnly if before == 0 && self.htc.credits(1) == 1 => return Ok(Incoming::Idle),
            Event::Data { endpoint_id: 1, payload } if !htt => {
                if mapping { self.mapping.step = "WMI"; }
                let (id, mut tags) = WmiIter::parse(payload).map_err(|_| Error::Transport)?;
                if mapping { self.mapping.event = id; }
                if matches!(id, 0x3a001 | 0x3a002) && (self.channel != 0 || self.stage != "COUNTRY") {
                    self.policy = Policy::default();
                    return Err(Error::Transport);
                }
                // The matching delete reply can follow STOP and arrive in the next passive survey.
                if id == 0x6007 {
                    let Some(ap) = self.delete_reply else { return Err(Error::Transport); };
                    let Ok(Some((451, body))) = tags.next_tlv() else { return Err(Error::Transport); };
                    if body.len() != 12 || body[..4] != [0; 4] || body[4..10] != ap || body[10..] != [0; 2]
                        || tags.next_tlv() != Ok(None) { return Err(Error::Transport); }
                    self.delete_reply = None;
                    return Ok(Incoming::Idle);
                }
                if id == wmi::WMI_WLAN_FREQ_AVOID_EVENTID {
                    if tags.next_tlv() != Ok(Some((wmi::TAG_STRUCT_AVOID_FREQ_RANGES, &[0; 4][..])))
                        || tags.next_tlv() != Ok(Some((wmi::TAG_ARRAY_STRUCT, &[][..])))
                        || tags.next_tlv() != Ok(None) { return Err(Error::Transport); }
                    return Ok(Incoming::Idle);
                }
                Incoming::Wmi(payload.len())
            }
            Event::Data { endpoint_id: 2, payload } if htt => {
                if mapping {
                    self.mapping.step = "HTT";
                    self.mapping.kind = payload.first().copied().unwrap_or_default();
                }
                if !self.htt_control(payload)? { return Ok(Incoming::Idle); }
                Incoming::Htt(payload.len())
            }
            _ => return Err(Error::Transport),
        };
        out.copy_within(htc::HEADER_SIZE..n, 0);
        Ok(incoming)
    }

    fn htt_control(&mut self, p: &[u8]) -> Result<bool, Error> {
        let h = p.get(..4).ok_or(Error::Transport)?;
        let id = u16::from_le_bytes([h[2], h[3]]);
        if self.tx_check.step == "STATUS" { self.tx_check.last_htt = Some(h[0]); }
        match h[0] {
            3 => {
                let reject = if p.len() != 12 { "LENGTH" }
                    else if h[1] != 0 { "VDEV" }
                    else if id as usize >= PEER_IDS { "RANGE" }
                    else if self.removing { "REMOVING" }
                    else if !self.ap.as_ref().is_some_and(|ap| ap == &p[4..10]) { "PEER" }
                    else if !self.up && p[10..] != [0; 2] { "PADDING" }
                    else if !self.up && self.peer_id(id) { "DUPLICATE" }
                    else { "" };
                if !reject.is_empty() {
                    self.mapping.detail = reject;
                    return Err(Error::Transport);
                }
                // Once up, repeated maps for the same VDEV, AP and ID do not acquire another reference.
                if self.up && self.peer_id(id) { return Ok(false); }
                self.peers.insert(id)?;
                self.mapping.maps += 1;
            }
            4 if h[1] == 0 && p.len() == 4 && self.removing => {
                self.peers.remove(id)?;
            }
            5 if p.len() == 4 && (1..=64).contains(&h[1]) && self.peer_id(id >> 4) => {}
            6 if p.len() == 4 && h[1] == 0 && self.peer_id(id >> 4) => {}
            0x15 => {
                let reject = if p.len() != 20 { "LENGTH" }
                    else if h[1..4] != [0; 3] { "HEADER" }
                    else if p[4..8] != p[8..12] { "CENTRE" }
                    else if p[12..16] != [0; 4] { "SECOND" }
                    else if self.channel != 0 && u32::from_le_bytes(p[4..8].try_into().unwrap()) != 2407 + 5 * u32::from(self.channel) { "CHANNEL" }
                    else { "" };
                if !reject.is_empty() {
                    self.mapping.detail = reject;
                    return Err(Error::Transport);
                }
            }
            7 => {
                self.tx.complete(p).map_err(|_| Error::Transport)?;
                self.tx_check.status = Some(h[1] & 7);
            }
            0x0b if p.len() == 28 && h[1] & 0x7f == 6 && self.peer_id(id) => {}
            0x12 => return Ok(true),
            // The target can announce its descriptor budget before the first PEER_MAP.
            0x18 | 0x19 => self.flow_control(p)?,
            _ => return Err(Error::Transport),
        }
        Ok(false)
    }

    // One vdev, one flow, at most one outstanding frame in the fixed host bank.
    fn flow_control(&mut self, p: &[u8]) -> Result<(), Error> {
        let map = p.first() == Some(&0x18);
        let reject = if p.len() != if map { 24 } else { 16 } { "FLOW LENGTH" }
            else if p[1] != u8::from(map) || p[2..4] != [0; 2] { "FLOW COUNT" }
            else if p[4..8] != [0; 4] { "FLOW TYPE" }
            else if p[8..12] != [0; 4] { "FLOW VDEV" }
            else if p[14..16] != [0; 2] || map && p[18..] != [0; 6] { "FLOW RESERVED" }
            else if map && p[16..18] == [0; 2] { "FLOW EMPTY" }
            else { "" };
        if !reject.is_empty() {
            self.mapping.detail = reject;
            return Err(Error::Transport);
        }
        let pool = u16::from_le_bytes([p[12], p[13]]);
        if map {
            if !self.bank || self.flow_pool.is_some() || self.removing {
                self.mapping.detail = "FLOW STATE";
                return Err(Error::Transport);
            }
            self.flow_pool = Some(pool);
        } else {
            if self.flow_pool != Some(pool) || self.started && !self.removing {
                self.mapping.detail = if self.flow_pool != Some(pool) { "FLOW ID" } else { "ACTIVE RELEASE" };
                return Err(Error::Transport);
            }
            self.flow_pool = None;
        }
        Ok(())
    }

    // STOP is on CE2. The passive START and STOP can leave a pair of flow records on CE1.
    fn finish_probe_flow(&mut self, ch: u8) -> Result<(), Error> {
        if self.started || self.ap.is_some() || self.flow_pool.is_some() || !self.check.stopped {
            return Err(Error::Transport);
        }
        self.stage = "PROBE FLOW";
        self.mapping = MapCheck { phase: "STOP", ..MapCheck::default() };
        let start = (self.now)();
        let mut scratch = Zeroizing::new([0; BUF]);
        self.channel = ch;
        let result = loop {
            let slot = self.htt;
            match self.read(true, &mut scratch) {
                Ok(Incoming::Idle) => (),
                Ok(_) => break Err(Error::Transport),
                Err(e) => break Err(e),
            }
            if slot == self.htt && self.flow_pool.is_none() { break Ok(()); }
            if self.flow_pool.is_some() { self.mapping.passive_flow = true; }
            if let Err(e) = self.wait(start) { break Err(e); }
        };
        self.channel = 0;
        result
    }

    fn defer(&mut self, htt: bool) -> Result<(), Error> {
        self.defer_since(htt, None)
    }

    fn defer_since(&mut self, htt: bool, since: Option<usize>) -> Result<(), Error> {
        let mut scratch = Zeroizing::new([0; BUF]);
        let kind = self.read_since(htt, &mut scratch, since)?;
        match kind {
            Incoming::Idle => Ok(()),
            Incoming::Wmi(n) | Incoming::Htt(n) => {
                if self.queue.put(kind, &scratch[..n]).is_err() {
                    self.mapping.detail = "DEFER FULL";
                    return Err(Error::Transport);
                }
                Ok(())
            }
        }
    }

    fn command(&mut self, command: &[u8]) -> Result<(), Error> {
        let start = (self.now)();
        while self.htc.credits(1) == 0 {
            self.defer(false)?;
            self.wait(start)?;
        }
        let mut packet = Zeroizing::new([0; BUF]);
        let n = self.htc.wrap_tx(1, command, &mut *packet).map_err(|_| Error::Transport)?;
        packet[5] = self.sent as u8;
        let slot = self.sent % 32;
        self.ready(3, 5120, 32, slot)?;
        let buf = 40960 + (slot % 4) * BUF;
        for (i, word) in packet[..n].chunks_exact(4).enumerate() {
            self.dma.store(buf + i * 4, u32::from_le_bytes(word.try_into().unwrap()));
        }
        self.post(3, 5120, 32, slot, buf, n, None)?;
        // Retire the WMI copy only once CE3 releases the descriptor, independently of the firmware reply.
        for i in (0..n).step_by(4) { self.dma.store(buf + i, 0); }
        self.dma.barrier();
        self.sent = self.sent.wrapping_add(1);
        Ok(())
    }

    fn stop_notice(id: u32) -> bool {
        matches!(id, wmi::WMI_MGMT_RX_EVENTID | 0x401f | 0x4002 |
            wmi::WMI_UPDATE_STATS_EVENTID | wmi::WMI_ROAM_SCAN_CHANNEL_LIST_EVENTID)
    }

    fn vdev_ack(&mut self, starting: bool) -> Result<(), Error> {
        let start = (self.now)();
        let mut packet = [0; BUF];
        loop {
            self.wait(start)?;
            let Incoming::Wmi(n) = self.read(false, &mut packet)? else { continue; };
            let (id, mut iter) = WmiIter::parse(&packet[..n]).map_err(|_| Error::Transport)?;
            let Ok(Some((tag, rest))) = iter.next_tlv() else { return Err(Error::Transport); };
            if matches!(id, wmi::WMI_MGMT_RX_EVENTID | 0x401f | 0x4002) || !starting && Self::stop_notice(id) {
                continue;
            }
            // Late diagnostic responses cannot acknowledge STOP.
            if !starting && self.stage == "TPC STOP" && self.check.first_table == policy::FirstTable::Timeout
                && id == policy::TPC { continue; }
            if !starting && self.stage == "TPC STOP" && self.check.ofdm6 == RateReport::Timeout
                && id == policy::RATE_EVENT { continue; }
            if !starting && self.stage == "TPC STOP" && self.check.vdev_power == VdevPower::Timeout
                && id == policy::VDEV_POWER_EVENT { continue; }
            if iter.next_tlv() != Ok(None) { return Err(Error::Transport); }
            return match (starting, id, tag) {
                (true, wmi::WMI_VDEV_START_RESP_EVENTID, 40)
                    if matches!(rest.len(), 16 | 44) && rest[..16] == [0; 16] => {
                        if matches!(self.stage, "TUNE" | "MEASURED START") && rest.len() == 44 {
                            self.check.start_report(rest);
                        }
                        Ok(())
                    }
                (false, wmi::WMI_VDEV_STOPPED_EVENTID, 41) if rest == [0; 4] => Ok(()),
                _ => Err(Error::Transport),
            };
        }
    }

    fn setup(&mut self, ap: [u8; 6], channel: u8) -> Result<(), Error> {
        if self.failed || self.started || self.ap.is_some() || self.queue.count != 0
            || !wmi::JR510_SURVEY.contains(&channel) || ap == [0; 6] || ap[0] & 1 != 0 { return Err(Error::Transport); }
        let cap = self.policy.cap(channel).ok_or(Error::Refused)?;
        self.tx_check = TxCheck::default();
        self.stage = "BANK";
        if !self.bank {
            self.tx.configure(self.io, self.dma).map_err(|_| Error::Transport)?;
            let start = (self.now)();
            while !self.tx.reap(self.io, self.dma).map_err(|_| Error::Transport)? { self.wait(start)?; }
            self.bank = true;
        }
        let mut buf = [0; 128];
        self.tune(channel, cap)?;
        self.stage = "MAP";
        self.mapping = MapCheck { phase: "CREATE", step: "WMI", passive_flow: self.mapping.passive_flow, ..MapCheck::default() };
        self.started = true;
        self.delete_reply = None;
        self.ap = Some(ap);
        let n = wmi::station_peer(ap, true, &mut buf).map_err(|_| Error::Transport)?;
        self.command(&buf[..n])?;
        let start = (self.now)();
        self.mapping.phase = "FIRST";
        while self.peers.empty() { self.defer(true)?; self.wait(start)?; }
        self.mapping.phase = "SECOND";
        // A second map can arrive for the same AP. The same check in read handles a later one.
        self.defer(true)?;
        if self.mapping.passive_flow && self.flow_pool.is_none() {
            self.mapping.detail = "NO ACTIVE FLOW";
            return Err(Error::Transport);
        }
        Ok(())
    }

    fn teardown(&mut self, linked_rx: Option<&mut wmi::WcnRadio>) -> Result<(), Error> {
        if self.failed { return Err(Error::Transport); }
        // A leaving peer must retire both DMA references before DOWN or reuse.
        while self.data_since.is_some() { self.poll_data()?; }
        self.stage = "CLEAR DOWN";
        let ap = self.ap.ok_or(Error::Transport)?;
        let mut buf = [0; 128];
        if self.up {
            WmiWriter::new(&mut buf, wmi::WMI_VDEV_DOWN_CMDID).unwrap().tlv(94, &[0; 4]).unwrap();
            self.command(&buf[..12])?;
            self.up = false;
        }
        self.stage = "CLEAR DELETE";
        let n = wmi::station_peer(ap, false, &mut buf).map_err(|_| Error::Transport)?;
        self.removing = true;
        self.delete_reply = Some(ap);
        self.command(&buf[..n])?;
        self.stage = "CLEAR UNMAP";
        let start = (self.now)();
        while !self.peers.empty() { self.defer(true)?; self.wait(start)?; }
        self.stage = "CLEAR STOP";
        let n = wmi::station_stop(&mut buf).map_err(|_| Error::Transport)?;
        self.command(&buf[..n])?;
        self.stage = "CLEAR STOP ACK";
        self.vdev_ack(false)?;
        self.check.stopped = true;
        self.ap = None;
        self.removing = false;
        self.started = false;
        // The next measured probe must not inherit the live pool or its delayed release.
        if self.measured.is_some() && self.flow_pool.is_some() {
            self.stage = "CLEAR FLOW";
            self.clear_flow()?;
        }
        self.channel = 0;
        self.stage = "CLEAR RX";
        self.retire_rx(linked_rx).map_err(|why| {
            self.mapping.detail = why;
            Error::Transport
        })?;
        self.stage = "CLEARED";
        Ok(())
    }

    fn clear_flow(&mut self) -> Result<(), Error> {
        let start = (self.now)();
        let first = self.htt;
        let first_rx = self.rx;
        let mut last_htt = None;
        let mut last_wmi = None;
        while self.flow_pool.is_some() {
            let before = self.htt;
            let mut read = self.defer_since(true, Some(start));
            if self.htt != before && self.mapping.step == "HTT" { last_htt = Some(self.mapping.kind); }
            // STOP may precede both the delete reply and other notifications. Only CE1 releases a pool.
            if read.is_ok() && self.htt == before && self.flow_pool.is_some() {
                let rx = self.rx;
                read = self.pending(2, 64, rx % 64).and_then(|pending| {
                    if !pending { return Ok(()); }
                    let mut out = Zeroizing::new([0; BUF]);
                    match self.read_since(false, &mut out, Some(start))? {
                        Incoming::Idle => Ok(()),
                        Incoming::Wmi(n) if Self::stop_notice(self.mapping.event) => {
                            let (_, mut tags) = WmiIter::parse(&out[..n]).map_err(|_| Error::Transport)?;
                            if tags.next_tlv().map_err(|_| Error::Transport)?.is_none() { return Err(Error::Transport); }
                            while tags.next_tlv().map_err(|_| Error::Transport)?.is_some() {}
                            Ok(())
                        }
                        _ => {
                            self.mapping.detail = "LATE WMI";
                            Err(Error::Transport)
                        }
                    }
                });
                if self.rx != rx && self.mapping.step == "WMI" { last_wmi = Some(self.mapping.event); }
            }
            if let Err(e) = read.and_then(|_| self.wait(start)) {
                let elapsed_ms = (self.now)().wrapping_sub(start);
                // Only sample CE2 indices on the outer deadline. Never post a descriptor or poll after a CE error.
                let slot = self.rx % 64;
                let ce2_pending = if read.is_ok() {
                    self.ready(2, 0, 64, slot).and_then(|_| self.pending(2, 64, slot)).ok()
                } else { None };
                self.flow_failure = Some(FlowCheck { elapsed_ms, ce1_copies: self.htt.wrapping_sub(first),
                    ce2_copies: self.rx.wrapping_sub(first_rx), last_wmi, last_htt, delete_pending: self.delete_reply.is_some(), ce2_pending });
                return Err(e);
            }
        }
        Ok(())
    }

    // After STOP, validate all deferred ownership together. Never deliver frames into a new session.
    fn retire_rx(&mut self, linked_rx: Option<&mut wmi::WcnRadio>) -> Result<(), &'static str> {
        let mut out = Zeroizing::new([0; BUF]);
        let mut taken = 0;
        while self.queue.count != 0 {
            if let Incoming::Htt(n) = self.queue.pop(&mut *out).map_err(|_| "RX QUEUE")? {
                if linked_rx.is_none() || self.flow_pool.is_some() { return Err("RX PENDING"); }
                let (items, _) = wmi::rx_ring::station_items(&out[..n], true)?;
                for item in items { wmi::rx_ring::checked_slot(self.dma, item, &mut taken)?; }
            }
        }
        if taken != 0 {
            wmi::rx_ring::repost(linked_rx.ok_or("RX STATE")?, self.dma, taken)?;
        }
        Ok(())
    }

    fn tx_progress(&mut self, start: usize) -> Result<Option<bool>, Error> {
        self.tx_check.polls += 1;
        self.tx_check.step = "COPY";
        self.tx_check.copied = self.tx.reap(self.io, self.dma).map_err(|_| Error::Transport)?;
        self.tx_notices(start)?;
        self.tx.finish(self.dma).map_err(|_| Error::Transport)
    }

    fn tx_notices(&mut self, start: usize) -> Result<(), Error> {
        self.tx_check.step = "STATUS";
        let before = self.htt;
        self.defer_since(true, Some(start))?;
        if self.htt != before {
            self.tx_check.ce1_copies += 1;
        } else if self.tx_check.status.is_none() && self.pending(2, 64, self.rx % 64)? {
            // Keep CE2 moving during a slow TX. Deliver management only after the descriptor retires.
            let rx = self.rx;
            let result = self.defer_since(false, Some(start));
            if self.rx != rx {
                self.tx_check.ce2_copies += 1;
                if self.mapping.step == "WMI" { self.tx_check.last_wmi = Some(self.mapping.event); }
            }
            result?;
        }
        Ok(())
    }

    // Only the paired bench observes one more window. Never finish or reuse an expired descriptor.
    fn expired_data(&mut self, start: usize) -> Result<Option<DataStatus>, Error> {
        let mut step = "TIMEOUT";
        if self.measured.is_some() && self.tx_check.copied && self.tx_check.status.is_none()
            && self.tx_check.elapsed < WAIT * 2 {
            self.tx_check.polls += 1;
            let notices = self.tx_notices(start.wrapping_add(WAIT));
            self.tx_check.deferred = self.queue.count;
            self.tx_check.elapsed = (self.now)().wrapping_sub(start);
            match notices {
                Err(_) => step = "LATE INVALID",
                Ok(()) if self.tx_check.status.is_some() => step = "LATE STATUS",
                Ok(()) if self.tx_check.elapsed < WAIT * 2 => return Ok(None),
                Ok(()) => {}
            }
        }
        self.tx_check.step = step;
        self.poison();
        Err(Error::Transport)
    }

    fn transmit(&mut self, eth: &[u8], no_encrypt: bool) -> Result<bool, Error> {
        if self.failed || !self.up || self.peers.empty() || self.policy.cap(self.channel).is_none() {
            return Err(Error::Transport);
        }
        self.stage = "HTT TX";
        let start = (self.now)();
        let result = self.send_attempts(eth, no_encrypt, start);
        if result.is_err() && self.tx_check.step == "STATUS" { self.tx_check.step = "INVALID"; }
        self.tx_check.deferred = self.queue.count;
        self.tx_check.elapsed = (self.now)().wrapping_sub(start);
        result
    }

    fn send_attempts(&mut self, eth: &[u8], no_encrypt: bool, start: usize) -> Result<bool, Error> {
        let eapol = eth.get(12..14) == Some(&[0x88, 0x8e]);
        for attempts in 1..=3 {
            let submitted_ms = if attempts == 1 { 0 } else { (self.now)().wrapping_sub(start) };
            // Allow at least as much time as the last completed attempt used, with a quarter-window floor.
            if attempts > 1 {
                let prior = submitted_ms.saturating_sub(self.tx_check.submitted_ms);
                if WAIT.saturating_sub(submitted_ms) < prior.max(WAIT / 4) { return Ok(false); }
            }
            self.tx_check = TxCheck { step: "SUBMIT", attempts, submitted_ms, ..TxCheck::default() };
            self.tx.submit(self.io, self.dma, eth, no_encrypt).map_err(|_| Error::Transport)?;
            loop {
                if let Some(ok) = self.tx_progress(start)? {
                    self.tx_check.step = "DONE";
                    // Only an explicitly unacknowledged EAPOL reply may reuse its bytes with a fresh descriptor.
                    if ok || !eapol || self.tx_check.status != Some(2) || attempts == 3 { return Ok(ok); }
                    break;
                }
                if let Err(e) = self.wait(start) {
                    self.tx_check.step = "TIMEOUT";
                    return Err(e);
                }
            }
        }
        Ok(false)
    }

    fn get(&mut self, out: &mut [u8]) -> Result<Incoming, Error> {
        if self.failed { return Err(Error::Transport); }
        if self.queue.count > 0 { return self.queue.pop(out); }
        let packet: &mut [u8; BUF] = out.try_into().map_err(|_| Error::Transport)?;
        self.prefer_htt = !self.prefer_htt;
        let event = self.read(self.prefer_htt, packet)?;
        if event != Incoming::Idle { return Ok(event); }
        self.read(!self.prefer_htt, packet)
    }

    fn poison(&mut self) {
        self.policy = Policy::default();
        self.failed = true;
        self.tx.fail();
    }
}

impl<I: CeBus, D: Pool> PeerIo for Device<'_, I, D> {
    fn pool(&mut self) -> &mut dyn Pool { self.dma }

    fn peer_id(&self, id: u16) -> bool { self.peers.contains(id) }

    fn wait_after_m2_loss(&self) -> bool { self.measured.is_some() }

    fn prepare(&mut self, ap: [u8; 6], channel: u8) -> bool {
        if self.setup(ap, channel).is_ok() { return true; }
        self.poison();
        false
    }

    fn submit_wmi(&mut self, command: &[u8]) -> bool {
        let Ok((id, _)) = WmiIter::parse(command) else { return false; };
        if self.failed || self.peers.empty() || command.len() % 4 != 0
            || self.policy.cap(self.channel).is_none() { return false; }
        self.stage = match id {
            wmi::WMI_MGMT_TX_SEND_CMDID => "MGMT",
            wmi::WMI_PEER_ASSOC_CMDID => "ASSOC",
            wmi::WMI_VDEV_UP_CMDID => "UP",
            wmi::WMI_VDEV_INSTALL_KEY_CMDID => "KEY",
            _ => return false,
        };
        if self.command(command).is_err() { self.poison(); return false; }
        if id == wmi::WMI_VDEV_UP_CMDID { self.up = true; }
        true
    }

    fn data(&mut self, frame: &[u8]) -> Result<(), Error> {
        if self.failed || !self.up || self.peers.empty() || self.policy.cap(self.channel).is_none() {
            return Err(Error::Transport);
        }
        if self.data_since.is_some() || self.queue.count >= 8 { return Err(Error::Busy); }
        self.stage = "HTT TX";
        self.tx_check = TxCheck { step: "SUBMIT", attempts: 1, ..TxCheck::default() };
        let start = (self.now)();
        if self.tx.submit(self.io, self.dma, frame, false).is_err() {
            self.poison();
            return Err(Error::Transport);
        }
        self.data_since = Some(start);
        Ok(())
    }

    fn poll_data(&mut self) -> Result<Option<DataStatus>, Error> {
        if self.failed { return Err(Error::Transport); }
        let Some(start) = self.data_since else { return Ok(None); };
        self.tx_check.elapsed = (self.now)().wrapping_sub(start);
        if self.tx_check.elapsed >= WAIT { return self.expired_data(start); }
        let result = self.tx_progress(start);
        self.tx_check.deferred = self.queue.count;
        let status = match (result, self.tx_check.status) {
            (Ok(None), _) => return Ok(None),
            (Ok(Some(true)), Some(0)) => DataStatus::Ack,
            (Ok(Some(false)), Some(1)) => DataStatus::Discard,
            (Ok(Some(false)), Some(2)) => DataStatus::NoAck,
            (Ok(Some(false)), Some(3)) => DataStatus::Postpone,
            _ => {
                self.tx_check.step = "INVALID";
                self.poison();
                return Err(Error::Transport);
            }
        };
        self.tx_check.step = "DONE";
        self.data_since = None;
        Ok(Some(status))
    }

    fn ethernet(&mut self, frame: &[u8], no_encrypt: bool) -> Result<(), Error> {
        match self.transmit(frame, no_encrypt) {
            Ok(true) => Ok(()),
            // A rejected submission must never inherit the status of a prior successful copy.
            Ok(false) if self.tx_check.copied && self.tx_check.step == "DONE"
                && self.tx_check.status == Some(2) => Err(Error::NoAck),
            Ok(false) => Err(Error::Transport),
            Err(_) => { self.poison(); Err(Error::Transport) }
        }
    }

    fn next(&mut self, out: &mut [u8]) -> Result<Incoming, Error> {
        // A queued rekey must not overwrite an outstanding data descriptor.
        if !self.failed && self.data_since.is_some() { return Ok(Incoming::Idle); }
        let result = self.get(out);
        if result.is_err() { self.poison(); }
        result
    }

    fn clear(&mut self, linked_rx: Option<&mut wmi::WcnRadio>) -> bool {
        match self.teardown(linked_rx) {
            Ok(()) => return true,
            Err(Error::Timeout) => self.mapping.detail = "TIMEOUT",
            Err(_) => {}
        }
        self.poison();
        false
    }
}

#[cfg(test)]
mod tests;
