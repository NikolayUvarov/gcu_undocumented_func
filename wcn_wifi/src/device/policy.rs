//! WCN regulatory offload on one 2.4 GHz PHY. Only the UZ station is eligible to transmit.
use super::*;

mod comparison;
mod measured;
pub use measured::b54_unit;

const COUNTRY: u32 = 0x3a001;
pub(super) const TPC: u32 = 0x4001;
const FIRST_PDEV: u32 = 1;
const VDEV_SET_PARAM: u32 = 0x5008;
const TX_PWRLIMIT: u32 = 0x38;
const VDEV_GET_POWER: u32 = 0x501e;
pub(super) const VDEV_POWER_EVENT: u32 = 0x500a;
const GET_RATE: u32 = 0x401b;
pub(super) const RATE_EVENT: u32 = 0x400e;
const REQUEST_STATS: u32 = 0x16001;
const PDEV_ONLY: u32 = 4;
const CHANNELS: usize = wmi::JR510_SURVEY.len();
const HOST_DBM: u8 = 5;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Tpc {
    #[default]
    NoReply,
    BadHeader,
    MissingRates,
    ZeroTail,
    BadArray,
    WrongTag,
    ExtraFields,
    WrongPdev,
    WrongChannel,
    WrongMode,
    NoPowerData,
    BadChains,
    BadLimit,
    BadGain,
    BadRates,
    Confirmed,
}

/// A channel statistic is neither a per-rate limit nor permission to transmit.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum PowerStats {
    #[default]
    Skipped,
    Timeout,
    Transport,
    BadReply,
    Header,
    Mask,
    Other,
    Partial,
    Trailer,
    Empty,
    HalfDbm(u32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Probe { Channel, Rate, Vdev, PdevStep, VdevStep }

/// A VDEV_GET_TX_POWER reply reports one chain. It does not acknowledge SET_PARAM.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum VdevPower {
    #[default]
    Skipped,
    Timeout,
    Transport,
    Malformed,
    WrongVdev,
    HalfDbm(u32),
}

fn vdev_power(packet: &[u8]) -> VdevPower {
    let Ok((VDEV_POWER_EVENT, mut iter)) = WmiIter::parse(packet) else { return VdevPower::Malformed; };
    let Ok(Some((641, body))) = iter.next_tlv() else { return VdevPower::Malformed; };
    if body.len() != 8 || iter.next_tlv() != Ok(None) { return VdevPower::Malformed; }
    if word(body, 4) != 0 { return VdevPower::WrongVdev; }
    VdevPower::HalfDbm(word(body, 0))
}

/// Raw firmware words for one rate. No units or permission to transmit are inferred.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum RateReport {
    #[default]
    Skipped,
    Timeout,
    Transport,
    Malformed,
    WrongPdev(u32),
    Raw { maximum: u32, minimum: u32 },
}

fn rate_report(packet: &[u8]) -> RateReport {
    let Ok((RATE_EVENT, mut iter)) = WmiIter::parse(packet) else { return RateReport::Malformed; };
    let Ok(Some((476, header))) = iter.next_tlv() else { return RateReport::Malformed; };
    let Ok(Some((wmi::TAG_ARRAY_UINT32, words))) = iter.next_tlv() else { return RateReport::Malformed; };
    if header.len() != 4 || words.len() != 8 || iter.next_tlv() != Ok(None) { return RateReport::Malformed; }
    let id = word(header, 0);
    if id != FIRST_PDEV { return RateReport::WrongPdev(id); }
    RateReport::Raw { maximum: word(words, 0), minimum: word(words, 4) }
}

// Separate from the station policy: a targeted report can never replace the failed initial check.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum FirstTable {
    #[default]
    Skipped,
    Timeout,
    Transport,
    Reply { id: Option<u32>, shape: Tpc, mhz: u32, limit: u32, rates: u32, bytes: usize },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Completion {
    #[default]
    NotSent,
    Command,
    Wait,
    Read,
    Other(u32),
    Shape { event: u32, packet: usize, tag: u16, length: u16 },
    Report { event: u32, packet: usize, descriptor: u32, status: u32 },
}

/// Only the named scalar fields, table lengths and structural diagnostics may reach the log.
#[derive(Clone, Copy, Default)]
pub struct Check {
    pub status: Option<u32>,
    pub country_matches: bool,
    pub rules_2g: u32,
    pub cap_dbm: u8,
    pub frequency: u32,
    pub mode: u32,
    pub gain_half_db: i32,
    pub regulatory_half_dbm: u32,
    pub limit: u32,
    pub chains: u32,
    pub rates: u32,
    pub tpc_length: usize,
    pub tpc: Tpc,
    pub packet_bytes: usize,
    pub pdev: Option<u32>,
    pub rate_tag: Option<u16>,
    pub rate_bytes: usize,
    pub flags: u32,
    pub stopped: bool,
    pub start_max_dbm: Option<i32>,
    pub start_tx_streams: Option<u32>,
    pub start_rx_streams: Option<u32>,
    pub start_mask: Option<u32>,
    pub start_pdev: Option<u32>,
    pub tpc_services: Option<u8>,
    pub stats: PowerStats,
    pub lower_stats: PowerStats,
    pub lower_stats_len: usize,
    pub final_stats: PowerStats,
    pub final_stats_len: usize,
    pub list_submitted: bool,
    pub vdev_limit_raw: Option<u8>,
    pub vdev_power: VdevPower,
    pub ofdm6: RateReport,
    pub first_table: FirstTable,
    pub stats_len: usize,
    pub completion: Completion,
    pub settling_ms: Option<usize>,
}

impl Check {
    pub(super) fn start_report(&mut self, body: &[u8]) {
        self.start_mask = Some(word(body, 16));
        // This word is the MAC or PDEV identifier, separate from the TPC reply.
        self.start_pdev = Some(word(body, 24));
        self.start_tx_streams = Some(word(body, 28));
        self.start_rx_streams = Some(word(body, 32));
        // Qualcomm reserves zero for an unspecified per-connection maximum.
        let dbm = word(body, 36) as i32;
        self.start_max_dbm = (dbm != 0).then_some(dbm);
    }

    fn empty_tpc(&self, ch: u8) -> bool {
        matches!(self.tpc, Tpc::MissingRates | Tpc::NoPowerData | Tpc::ZeroTail)
            && self.pdev == Some(0) && self.frequency == 2407 + 5 * u32::from(ch) && self.mode == 1
            && self.chains == 0 && self.limit == 0 && self.rates == 0
    }
}

// Keep ordinary replies in a single 256-byte system log write, even on the Live bench.
impl core::fmt::Debug for Check {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "TPC={:?} stop={} len={}/{} tag={:?}/{} p={:?} UZ={:?}/{}/{} cap={} MHz={} m={} g={} reg={} lim={} c={} n={} f={:x} ext={:?} tx={:?} rx={:?} mask={:?} max={:?} stat={:?}/{}",
            self.tpc, self.stopped, self.packet_bytes, self.tpc_length, self.rate_tag, self.rate_bytes,
            self.pdev, self.status, self.country_matches, self.rules_2g, self.cap_dbm, self.frequency,
            self.mode, self.gain_half_db, self.regulatory_half_dbm, self.limit, self.chains, self.rates, self.flags,
            self.tpc_services, self.start_tx_streams, self.start_rx_streams, self.start_mask, self.start_max_dbm,
            self.stats, self.stats_len)
    }
}

#[derive(Default)]
pub(super) struct Policy {
    rx: [u8; CHANNELS],
    rx_len: usize,
    tx: [u8; CHANNELS],
    tx_len: usize,
    dbm: [u8; CHANNELS],
}

fn word(data: &[u8], at: usize) -> u32 { u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) }

impl Policy {
    pub fn world() -> Self {
        let mut policy = Self::default();
        policy.rx.copy_from_slice(wmi::JR510_SURVEY);
        policy.rx_len = CHANNELS;
        policy
    }

    pub fn cap(&self, channel: u8) -> Option<u8> {
        let i = self.tx[..self.tx_len].iter().position(|&ch| ch == channel)?;
        Some(self.dbm[i])
    }

    fn listen(limits: &[(u8, u8, bool)]) -> Result<Self, Error> {
        if limits.len() > 64 { return Err(Error::Unsupported); }
        let mut policy = Self::default();
        for &(ch, _, _) in limits {
            if !wmi::JR510_SURVEY.contains(&ch) { continue; }
            if policy.rx[..policy.rx_len].contains(&ch) { return Err(Error::Unsupported); }
            policy.rx[policy.rx_len] = ch;
            policy.rx_len += 1;
        }
        if policy.rx_len == 0 { return Err(Error::Unsupported); }
        Ok(policy)
    }

    fn confirm(&mut self, packet: &[u8], limits: &[(u8, u8, bool)], check: &mut Check) -> Result<(), Error> {
        let Ok((COUNTRY, mut iter)) = WmiIter::parse(packet) else { return Err(Error::Transport); };
        let Ok(Some((609, head))) = iter.next_tlv() else { return Err(Error::Transport); };
        if head.len() == 56 {
            check.status = Some(word(head, 0));
            check.country_matches = head[8..12] == *b"UZ\0\0";
            check.rules_2g = word(head, 48);
        }
        let Ok(Some((wmi::TAG_ARRAY_STRUCT, rules))) = iter.next_tlv() else { return Err(Error::Transport); };
        if iter.next_tlv() != Ok(None) || head.len() != 56 || head[..8] != [0; 8] || head[8..12] != *b"UZ\0\0"
            || word(head, 12) != 1 || word(head, 28) & 6 != 0 || word(head, 32) > 20 || word(head, 36) < 20 {
            return Err(Error::Refused);
        }
        let n2 = word(head, 48) as usize;
        let n5 = word(head, 52) as usize;
        if !(1..=32).contains(&n2) || n5 > 64 || rules.len() != (n2 + n5) * 16 { return Err(Error::Transport); }
        for rule in rules.chunks_exact(16) {
            if word(rule, 0) != (608 << 16 | 12) { return Err(Error::Transport); }
        }
        let mut permitted = Self::default();
        for &ch in &self.rx[..self.rx_len] {
            let &(_, requested, listen) = limits.iter().find(|x| x.0 == ch).ok_or(Error::Refused)?;
            let f = 2407 + 5 * u32::from(ch);
            let mut matched = false;
            let mut cap = requested.min(HOST_DBM);
            for rule in rules[..n2 * 16].chunks_exact(16) {
                let low = word(rule, 4) & 0xffff;
                let high = word(rule, 4) >> 16;
                if low < 2300 || high > 2500 || low >= high { return Err(Error::Transport); }
                if high <= f - 10 || low >= f + 10 { continue; }
                if low > f - 10 || high < f + 10 || word(rule, 8) & 0xffff < 20 || word(rule, 12) != 0 {
                    cap = 0;
                }
                if low <= f - 10 && high >= f + 10 && word(rule, 8) & 0xffff >= 20 { matched = true; }
                let power = rule[10];
                if power > 63 { return Err(Error::Refused); }
                cap = cap.min(power);
            }
            if !matched { continue; }
            permitted.rx[permitted.rx_len] = ch;
            permitted.rx_len += 1;
            if !listen && cap > 0 {
                permitted.tx[permitted.tx_len] = ch;
                permitted.dbm[permitted.tx_len] = cap;
                permitted.tx_len += 1;
            }
        }
        if permitted.rx_len == 0 { return Err(Error::Refused); }
        *self = permitted;
        Ok(())
    }
}

fn power_reply(packet: &[u8], channel: u8, dbm: u8, check: &mut Check) -> Result<(), Error> {
    parse_table(packet, channel, dbm, check, 0)
}

fn parse_table(packet: &[u8], channel: u8, dbm: u8, check: &mut Check, target: u32) -> Result<(), Error> {
    check.tpc = Tpc::BadHeader;
    check.packet_bytes = packet.len();
    let Ok((TPC, mut iter)) = WmiIter::parse(packet) else { return Err(Error::Transport); };
    let Ok(Some((37, head))) = iter.next_tlv() else { return Err(Error::Transport); };
    check.tpc_length = head.len();
    if !matches!(head.len(), 96 | 100) { return Err(Error::Refused); }
    // Eleven words, four single-chain entries and three 4x4 tables, then the JR510 pdev word.
    check.frequency = word(head, 4);
    check.mode = word(head, 8);
    check.gain_half_db = word(head, 20) as i32;
    check.regulatory_half_dbm = word(head, 16);
    check.limit = word(head, 24);
    check.rates = word(head, 28);
    check.chains = word(head, 32);
    check.flags = word(head, 40);
    check.pdev = (head.len() == 100).then(|| word(head, 96));
    let rates = match iter.next_tlv() {
        Ok(Some((tag, values))) => {
            check.rate_tag = Some(tag);
            check.rate_bytes = values.len();
            // W8B returned a trailing zero word in place of the required rate array.
            if tag != wmi::TAG_ARRAY_BYTE {
                check.tpc = if tag == 0 && values.is_empty() && packet.len() == 112 && head.len() == 100
                    && check.regulatory_half_dbm == 0 && check.gain_half_db == 0 && check.flags == 0
                    && check.limit == 0 && check.rates == 0 && check.chains == 0 {
                    Tpc::ZeroTail
                } else { Tpc::WrongTag };
                return Err(Error::Transport);
            }
            values
        }
        Ok(None) => { check.tpc = Tpc::MissingRates; return Err(Error::Transport); }
        Err(_) => { check.tpc = Tpc::BadArray; return Err(Error::Transport); }
    };
    let limit = u32::from(dbm) * 2;
    check.tpc = if iter.next_tlv() != Ok(None) { Tpc::ExtraFields }
        else if check.pdev.unwrap_or(0) != target { Tpc::WrongPdev }
        else if check.frequency != 2407 + 5 * u32::from(channel) { Tpc::WrongChannel }
        else if check.mode != 1 { Tpc::WrongMode }
        else if check.chains == 0 && check.limit == 0 && check.rates == 0 { Tpc::NoPowerData }
        else if check.chains != 1 { Tpc::BadChains }
        else if !(1..=limit).contains(&check.limit) || check.regulatory_half_dbm > limit { Tpc::BadLimit }
        else if check.gain_half_db > 0 { Tpc::BadGain }
        else if !(1..=160).contains(&check.rates) || rates.len() < check.rates as usize || rates.len() > 160 { Tpc::BadRates }
        else { Tpc::Confirmed };
    if check.tpc != Tpc::Confirmed { return Err(Error::Refused); }
    Ok(())
}

// Only the common PDEV prefix is used. Trailing firmware counters stay opaque.
fn stats_reply(packet: &[u8], len: &mut usize) -> PowerStats {
    let Ok((wmi::WMI_UPDATE_STATS_EVENTID, mut iter)) = WmiIter::parse(packet) else { return PowerStats::BadReply; };
    let Ok(Some((70, head))) = iter.next_tlv() else { return PowerStats::BadReply; };
    let Ok(Some((wmi::TAG_ARRAY_BYTE, data))) = iter.next_tlv() else { return PowerStats::BadReply; };
    *len = data.len();
    if head.len() != 56 { return PowerStats::Header; }
    if word(head, 0) != PDEV_ONLY { return PowerStats::Mask; }
    if head[8..44].iter().any(|&x| x != 0) || word(head, 48) != 0 { return PowerStats::Other; }
    if !matches!(word(head, 44), 0 | 0x80000001) { return PowerStats::Partial; }
    if iter.next_tlv() != Ok(Some((544, &[0; 4][..]))) { return PowerStats::Trailer; }
    for _ in 0..3 {
        if iter.next_tlv() != Ok(Some((wmi::TAG_ARRAY_STRUCT, &[][..]))) { return PowerStats::Trailer; }
    }
    if iter.next_tlv() != Ok(None) { return PowerStats::Trailer; }
    match word(head, 4) {
        0 if data.is_empty() => PowerStats::Empty,
        1 if data.len() >= 28 => PowerStats::HalfDbm(word(data, 24)),
        _ => PowerStats::BadReply,
    }
}

impl<I: CeBus, D: Pool> Device<'_, I, D> {
    pub fn check(&self) -> Check { self.check }
    pub fn scan_check(&self) -> ScanCheck { self.scan }

    pub fn stage(&self) -> &'static str { self.stage }

    pub fn allowed(&self) -> &[u8] { &self.policy.tx[..self.policy.tx_len] }

    pub fn listening(&self) -> &[u8] { &self.policy.rx[..self.policy.rx_len] }

    fn response(&mut self, id: u32, out: &mut [u8; BUF]) -> Result<usize, Error> {
        let start = (self.now)();
        loop {
            self.wait(start)?;
            let Incoming::Wmi(n) = self.read(false, out)? else { continue; };
            let (event, _) = WmiIter::parse(&out[..n]).map_err(|_| Error::Transport)?;
            if event == id { return Ok(n); }
            if !matches!(event, 0x401f | 0x4002 | wmi::WMI_MGMT_RX_EVENTID) { return Err(Error::Transport); }
        }
    }

    pub fn set_country(&mut self, radio: &mut wmi::WcnRadio, code: [u8; 2], limits: &[(u8, u8, bool)]) -> Result<(), Error> {
        if self.started || radio.joined_bssid != 0 || radio.scanning { return Err(Error::Busy); }
        self.stage = "COUNTRY";
        self.check = Check::default();
        self.policy = Policy::default();
        radio.country = *b"00";
        if self.failed || !radio.ready || !radio.station_pool(self.dma) { return Err(Error::Transport); }
        self.policy = Policy::listen(limits)?;
        if code == *b"00" { self.stage = "LISTEN"; return Ok(()); }
        if code != *b"UZ" || !radio.station_services.regulatory_db { return Err(Error::Unsupported); }
        let mut cmd = [0; 16];
        WmiWriter::new(&mut cmd, COUNTRY).unwrap().tlv(607, b"\0\0\0\0UZ\0\0").unwrap();
        let mut packet = [0; BUF];
        let response = self.command(&cmd).and_then(|_| self.response(COUNTRY, &mut packet));
        let n = match response {
            Ok(n) => n,
            Err(e) => {
                // Do not let a late country reply confirm a subsequent request.
                self.poison();
                radio.transport_failed();
                return Err(e);
            }
        };
        self.policy.confirm(&packet[..n], limits, &mut self.check)?;
        if self.measured.is_some() {
            let recorded = self.policy.cap(8) == Some(5);
            self.policy.tx_len = usize::from(recorded);
            if recorded { self.policy.tx[0] = 8; self.policy.dbm[0] = 5; }
        }
        radio.country = code;
        self.stage = "UZ";
        Ok(())
    }

    /// Query only. The station repeats the check on join, even on the same channel.
    pub fn check_power(&mut self, radio: &wmi::WcnRadio, channel: u8, sleep: fn(usize)) -> Result<(), Error> {
        self.probe_power(radio, channel, sleep, Probe::Channel)
    }

    // Only the explicitly selected passive channel-8 bench can ask for this additional report.
    pub fn check_rate(&mut self, radio: &wmi::WcnRadio, sleep: fn(usize)) -> Result<(), Error> {
        self.probe_power(radio, 8, sleep, Probe::Rate)
    }

    /// One passive START and one per-chain read on the isolated POCO bench.
    pub fn check_vdev(&mut self, radio: &wmi::WcnRadio, sleep: fn(usize)) -> Result<(), Error> {
        self.probe_power(radio, 8, sleep, Probe::Vdev)
    }

    /// Hold the passive channel description fixed and lower only the PDEV request once.
    pub fn check_pdev_step(&mut self, radio: &wmi::WcnRadio, sleep: fn(usize)) -> Result<(), Error> {
        self.probe_power(radio, 8, sleep, Probe::PdevStep)
    }

    /// Keep PDEV, START and the list at 5 dBm while comparing two raw VDEV values on receive only.
    pub fn check_vdev_step(&mut self, radio: &wmi::WcnRadio, sleep: fn(usize)) -> Result<(), Error> {
        self.probe_power(radio, 8, sleep, Probe::VdevStep)
    }

    fn probe_power(&mut self, radio: &wmi::WcnRadio, channel: u8, sleep: fn(usize), probe: Probe) -> Result<(), Error> {
        if self.failed || !radio.station_pool(self.dma) || !radio.ready { return Err(Error::Transport); }
        if self.started || self.ap.is_some() || self.queue.count != 0 || radio.scanning
            || radio.joined_bssid != 0 { return Err(Error::Busy); }
        if radio.country != *b"UZ" { return Err(Error::Refused); }
        let cap = self.policy.cap(channel).ok_or(Error::Refused)?;
        if matches!(probe, Probe::PdevStep | Probe::VdevStep) && cap != 5 { return Err(Error::Refused); }
        if probe == Probe::Vdev && !matches!(cap, 2 | 5) { return Err(Error::Refused); }
        self.check.tpc_services = radio.tpc_services;
        let result = self.query_power(channel, cap, Some((sleep, probe)));
        // A diagnostic change during a tune never leaves a station available for a join.
        if matches!(probe, Probe::PdevStep | Probe::VdevStep) {
            self.poison();
            return result.and(Err(Error::Refused));
        }
        if result.is_err() { self.poison(); } else { self.stage = "TPC STOPPED"; }
        result
    }

    fn sample_channel(&mut self, packet: &mut [u8; BUF], len: &mut usize) -> PowerStats {
        let mut cmd = [0; 28];
        let mut fields = [0; 20];
        fields[..4].copy_from_slice(&PDEV_ONLY.to_le_bytes());
        WmiWriter::new(&mut cmd, REQUEST_STATS).unwrap().tlv(143, &fields).unwrap();
        match self.command(&cmd).and_then(|_| self.response(wmi::WMI_UPDATE_STATS_EVENTID, packet)) {
            Ok(n) => stats_reply(&packet[..n], len),
            Err(Error::Timeout) => PowerStats::Timeout,
            Err(_) => PowerStats::Transport,
        }
    }

    fn sample_vdev(&mut self, packet: &mut [u8; BUF]) -> VdevPower {
        let mut cmd = [0; 12];
        WmiWriter::new(&mut cmd, VDEV_GET_POWER).unwrap().tlv(640, &[0; 4]).unwrap();
        match self.command(&cmd).and_then(|_| self.response(VDEV_POWER_EVENT, packet)) {
            Ok(n) => vdev_power(&packet[..n]),
            Err(Error::Timeout) => VdevPower::Timeout,
            Err(_) => VdevPower::Transport,
        }
    }

    fn sample_rate(&mut self, packet: &mut [u8; BUF]) -> RateReport {
        // First physical PDEV, one chain, 20 MHz, NSS index zero, OFDM, hardware rate 3 (6 Mbps).
        let mut cmd = [0; 28];
        let mut fields = [0; 20];
        fields[..4].copy_from_slice(&FIRST_PDEV.to_le_bytes());
        fields[4] = 1;
        fields[16] = 3;
        WmiWriter::new(&mut cmd, GET_RATE).unwrap().tlv(482, &fields).unwrap();
        if self.command(&cmd).is_err() { return RateReport::Transport; }
        match self.response(RATE_EVENT, packet) {
            Ok(n) => rate_report(&packet[..n]),
            Err(Error::Timeout) => RateReport::Timeout,
            Err(_) => RateReport::Transport,
        }
    }

    fn sample_first_table(&mut self, packet: &mut [u8; BUF], ch: u8, cap: u8) -> FirstTable {
        // WMI_PDEV_ID_SOC addresses all radios. WMI_PDEV_ID_1ST names the first one.
        let mut cmd = [0; 16];
        WmiWriter::new(&mut cmd, 0x400c).unwrap().tlv(171, &[1, 0, 0, 0, 1, 0, 0, 0]).unwrap();
        if self.command(&cmd).is_err() { return FirstTable::Transport; }
        let n = match self.response(TPC, packet) {
            Ok(n) => n,
            Err(Error::Timeout) => return FirstTable::Timeout,
            Err(_) => return FirstTable::Transport,
        };
        let mut probe = Check::default();
        let _ = parse_table(&packet[..n], ch, cap, &mut probe, FIRST_PDEV);
        FirstTable::Reply { id: probe.pdev, shape: probe.tpc, mhz: probe.frequency,
            limit: probe.limit, rates: probe.rates, bytes: probe.rate_bytes }
    }

    // JR510 B42: VDEV uses whole dBm, PDEV and the channel statistic use half-dBm.
    fn set_vdev_limit(&mut self, dbm: u8) -> Result<(), Error> {
        if dbm == 0 || dbm > self.check.cap_dbm || dbm > HOST_DBM { return Err(Error::Refused); }
        let mut fields = [0; 12];
        fields[4..8].copy_from_slice(&TX_PWRLIMIT.to_le_bytes());
        fields[8] = dbm;
        let mut cmd = [0; 20];
        WmiWriter::new(&mut cmd, VDEV_SET_PARAM).unwrap().tlv(95, &fields).unwrap();
        self.command(&cmd)?;
        self.check.vdev_limit_raw = Some(dbm);
        Ok(())
    }

    // Both the receiver trial and a measured join require the same START, VDEV and statistics.
    fn report_limit(&mut self, cap: u8, sleep: fn(usize)) -> Result<(), Error> {
        if self.check.start_pdev != Some(0) || self.check.start_mask != Some(1)
            || self.check.start_max_dbm != Some(i32::from(cap)) || !self.check.list_submitted {
            return Err(Error::Refused);
        }
        self.set_vdev_limit(cap)?;
        // Management frames have a separate whole-dBm ceiling on this firmware.
        let mut fields = [0; 12];
        fields[4] = 0x65;
        fields[8] = cap;
        let mut cmd = [0; 20];
        WmiWriter::new(&mut cmd, VDEV_SET_PARAM).unwrap().tlv(95, &fields).unwrap();
        self.command(&cmd)?;
        sleep(120);
        let mut packet = [0; BUF];
        let mut len = 0;
        self.check.stats = self.sample_channel(&mut packet, &mut len);
        self.check.stats_len = len;
        if len != 240 || self.check.stats != PowerStats::HalfDbm(2 * u32::from(cap)) {
            return Err(Error::Refused);
        }
        Ok(())
    }

    fn lower_vdev(&mut self, dbm: u8, packet: &mut [u8; BUF], sleep: fn(usize)) -> (PowerStats, usize) {
        if self.set_vdev_limit(dbm).is_err() { return (PowerStats::Transport, 0); }
        sleep(120);
        let mut len = 0;
        let value = self.sample_channel(packet, &mut len);
        (value, len)
    }

    // Set the half-dBm PDEV limit and query the operational channel with hardware ACK still disabled.
    fn tune_for_report(&mut self, ch: u8, cap: u8, replace_list: bool) -> Result<(), Error> {
        self.check = Check { cap_dbm: cap, status: self.check.status, country_matches: self.check.country_matches,
            rules_2g: self.check.rules_2g, tpc_services: self.check.tpc_services, ..Check::default() };
        self.stage = "POWER";
        let mut cmd = [0; 128];
        let mut fields = [0; 12];
        fields[4] = 3;
        fields[8] = 2 * cap;
        WmiWriter::new(&mut cmd, 0x4003).unwrap().tlv(82, &fields).unwrap();
        self.command(&cmd[..20])?;
        if replace_list {
            self.stage = "UZ PASSIVE LIST";
            let n = wmi::passive_power_list(ch, cap, &mut cmd).map_err(|_| Error::Unsupported)?;
            self.command(&cmd[..n])?;
            self.check.list_submitted = true;
            self.narrow_list = true;
        }
        self.channel = ch;
        self.stage = "TUNE";
        let n = wmi::station_start(ch, false, cap, &mut cmd).map_err(|_| Error::Unsupported)?;
        self.command(&cmd[..n])?;
        self.vdev_ack(true)?;
        Ok(())
    }

    fn query_power(&mut self, ch: u8, cap: u8, diagnostic: Option<(fn(usize), Probe)>) -> Result<(), Error> {
        self.tune_for_report(ch, cap, matches!(diagnostic, Some((_, Probe::Rate | Probe::Vdev | Probe::PdevStep | Probe::VdevStep))))?;
        let mut cmd = [0; 128];
        let vdev = matches!(diagnostic, Some((_, Probe::Vdev)));
        let start_matches = self.check.start_pdev == Some(0) && self.check.start_mask == Some(1)
            && self.check.start_max_dbm == Some(i32::from(cap));
        if vdev && start_matches {
            self.stage = "VDEV LIMIT";
            if let Err(e) = self.set_vdev_limit(cap) {
                self.check.vdev_power = VdevPower::Transport;
                self.stop_power_probe()?;
                return Err(e);
            }
        }
        // Allow one beacon interval after START only on the passive SD probe (100005-MOB-0069).
        if let Some((sleep, _)) = diagnostic {
            let start = (self.now)();
            sleep(120);
            self.check.settling_ms = Some((self.now)().wrapping_sub(start));
        }
        self.stage = "TPC";
        WmiWriter::new(&mut cmd, 0x400c).unwrap().tlv(171, &[0, 0, 0, 0, 1, 0, 0, 0]).unwrap();
        self.command(&cmd[..16])?;
        let mut packet = [0; BUF];
        let result = self.response(TPC, &mut packet).and_then(|len| power_reply(&packet[..len], ch, cap, &mut self.check));
        // A passive probe may sample a second source after refusal, never in the join path.
        if diagnostic.is_some() && result.is_err() && self.check.empty_tpc(ch) {
            self.stage = "PDEV STATS";
            let mut len = 0;
            self.check.stats = self.sample_channel(&mut packet, &mut len);
            self.check.stats_len = len;
            // Reproduce the observed JR510 zero tail only. Never use this in tune or change the rejection.
            let matched = ch == 8 && self.check.tpc == Tpc::ZeroTail && start_matches
                && self.check.stats == PowerStats::HalfDbm(2 * u32::from(cap));
            if let Some((sleep, Probe::PdevStep)) = diagnostic {
                if matched && cap == 5 && self.check.list_submitted {
                    self.stage = "PDEV STEP";
                    let mut fields = [0; 12];
                    fields[4] = 3;
                    fields[8] = 4; // 2 dBm in half-dBm units, below the confirmed channel ceiling.
                    WmiWriter::new(&mut cmd, 0x4003).unwrap().tlv(82, &fields).unwrap();
                    if let Err(e) = self.command(&cmd[..20]) {
                        self.check.lower_stats = PowerStats::Transport;
                        self.stop_power_probe()?;
                        return Err(e);
                    }
                    sleep(120);
                    let mut lower_len = 0;
                    self.check.lower_stats = self.sample_channel(&mut packet, &mut lower_len);
                    self.check.lower_stats_len = lower_len;
                }
            }
            if let Some((sleep, Probe::VdevStep)) = diagnostic {
                if matched && cap == 5 && self.check.list_submitted {
                    self.stage = "VDEV STEP";
                    (self.check.lower_stats, self.check.lower_stats_len) = self.lower_vdev(4, &mut packet, sleep);
                    if matches!(self.check.lower_stats, PowerStats::HalfDbm(4 | 8 | 10))
                        && self.check.lower_stats_len == self.check.stats_len {
                        (self.check.final_stats, self.check.final_stats_len) = self.lower_vdev(2, &mut packet, sleep);
                    }
                }
            }
            if matched && vdev && self.check.vdev_limit_raw == Some(cap) {
                self.stage = "VDEV POWER";
                self.check.vdev_power = self.sample_vdev(&mut packet);
            }
            if matched && matches!(diagnostic, Some((_, Probe::Rate))) {
                self.stage = "OFDM6";
                self.check.ofdm6 = self.sample_rate(&mut packet);
                if matches!(self.check.ofdm6, RateReport::Raw { .. }) {
                    self.stage = "PDEV1 TPC";
                    self.check.first_table = self.sample_first_table(&mut packet, ch, cap);
                }
            }
        }
        self.stop_power_probe()?;
        result
    }

    fn stop_power_probe(&mut self) -> Result<(), Error> {
        let mut cmd = [0; 12];
        let n = wmi::station_stop(&mut cmd).map_err(|_| Error::Transport)?;
        self.command(&cmd[..n])?;
        self.stage = "TPC STOP";
        self.vdev_ack(false)?;
        self.check.stopped = true;
        self.stage = "TPC";
        self.channel = 0;
        Ok(())
    }

    pub(super) fn tune(&mut self, ch: u8, cap: u8) -> Result<(), Error> {
        if let Some(sleep) = self.measured { return self.tune_measured(ch, cap, sleep); }
        self.query_power(ch, cap, None)?;
        let mut cmd = [0; 128];
        self.channel = ch;
        self.stage = "START";
        let n = wmi::station_start(ch, true, cap, &mut cmd).map_err(|_| Error::Unsupported)?;
        self.command(&cmd[..n])?;
        self.vdev_ack(true)
    }
}

impl<I: CeBus, D: Pool> Device<'_, I, D> {
    /// Reuse the passive survey without changing the selected country or allowing a scan to send probes.
    pub fn rescan(&mut self, radio: &mut wmi::WcnRadio, channels: &[u8]) -> Result<(), Error> {
        if self.failed || !radio.station_pool(self.dma) { return Err(Error::Transport); }
        if self.started || !radio.can_rescan() || self.queue.count != 0 { return Err(Error::Busy); }
        let mut selected = [0; CHANNELS];
        let channels = if channels.is_empty() { self.listening() } else { channels };
        let count = channels.len();
        if count == 0 || count > CHANNELS || channels.iter().enumerate()
            .any(|(i,ch)| !self.listening().contains(ch) || channels[..i].contains(ch)) { return Err(Error::Unsupported); }
        selected[..count].copy_from_slice(channels);
        self.stage = "SURVEY";
        let result = self.survey(radio, &selected[..count]);
        if result.is_err() { self.poison(); radio.transport_failed(); } else { self.stage = "IDLE"; }
        result
    }

    fn survey(&mut self, radio: &mut wmi::WcnRadio, channels: &[u8]) -> Result<(), Error> {
        let start = (self.now)();
        let mut cmd = [0; 256];
        self.scan = ScanCheck { expected: (1 << channels.len()) - 1, ..ScanCheck::default() };
        // The paired tune replaced the firmware list with one channel. Restore only passive channels at zero.
        if self.narrow_list {
            let n = wmi::passive_channels(self.listening(), &mut cmd).map_err(|_| Error::Transport)?;
            self.command(&cmd[..n])?;
            self.narrow_list = false;
        }
        let n = radio.repeat_survey(channels, start, &mut cmd).map_err(|_| Error::Transport)?;
        self.command(&cmd[..n])?;
        let mut buf = [0; BUF];
        let mut running = false;
        let mut events = 0;
        loop {
            if (self.now)().wrapping_sub(start) >= 1000 || events >= 256 { return Err(Error::Timeout); }
            let Incoming::Wmi(n) = self.read(false, &mut buf)? else { core::hint::spin_loop(); continue; };
            events += 1;
            let raw = &buf[..n];
            let (id, mut iter) = WmiIter::parse(raw).map_err(|_| Error::Transport)?;
            match id {
                wmi::WMI_SCAN_EVENTID => {
                    let Ok(Some((wmi::TAG_STRUCT_SCAN_EVENT, head))) = iter.next_tlv() else { return Err(Error::Transport); };
                    if head.len() < 24 || word(head, 12) != wmi::SCAN_REQUEST || word(head, 20) != 0 {
                        return Err(Error::Transport);
                    }
                    if word(head, 16) != radio.scan_id() { continue; }
                    self.scan.event = word(head, 0);
                    self.scan.reason = word(head, 4);
                    self.scan.mhz = word(head, 8);
                    match self.scan.event {
                        1 if !running => running = true,
                        8 if running => {
                            let pos = channels.iter().position(|&ch| word(head, 8) == 2407 + 5 * u32::from(ch))
                                .ok_or(Error::Transport)?;
                            self.scan.seen |= 1 << pos;
                        }
                        2 if running && self.scan.reason == 0 && self.scan.seen == self.scan.expected => {
                            radio.on_wmi_event(raw).map_err(|_| Error::Transport)?;
                            return if radio.scanning { Err(Error::Transport) } else { Ok(()) };
                        }
                        _ => return Err(Error::Transport),
                    }
                }
                wmi::WMI_MGMT_RX_EVENTID if running && self.scan.seen != 0 => {
                    radio.on_wmi_event(raw).map_err(|_| Error::Transport)?;
                }
                0x4002 | 0x401f => {}
                _ => return Err(Error::Transport),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_rate_report_has_two_words_and_no_trailer() {
        let mut packet = [0; 28];
        let mut w = WmiWriter::new(&mut packet, RATE_EVENT).unwrap();
        w.tlv(476, &FIRST_PDEV.to_le_bytes()).unwrap().tlv(16, &[10, 0, 0, 0, 2, 0, 0, 0]).unwrap();
        let n = w.finish();
        assert_eq!(rate_report(&packet[..n]), RateReport::Raw { maximum: 10, minimum: 2 });
        for id in [0u32, 2, u32::MAX] {
            let mut other = packet;
            other[8..12].copy_from_slice(&id.to_le_bytes());
            assert_eq!(rate_report(&other[..n]), RateReport::WrongPdev(id));
        }
        for len in 0..=packet.len() {
            if len != n { assert_eq!(rate_report(&packet[..len]), RateReport::Malformed); }
        }
        for at in [0, 4, 6, 12, 14] {
            let mut changed = packet;
            changed[at] ^= 1;
            assert_eq!(rate_report(&changed[..n]), RateReport::Malformed);
        }
    }

    #[test]
    fn tpc_100_places_pdev_after_the_tables_and_never_accepts_damaged_tails() {
        let mut packet = [0; 160];
        let mut head = [0; 100];
        head[4..8].copy_from_slice(&2447u32.to_le_bytes());
        head[8] = 1;
        head[16] = 10;
        head[24] = 10;
        head[28] = 12;
        head[32] = 1;
        head[40] = 7;
        head[44..96].fill(0x5b);
        let mut w = WmiWriter::new(&mut packet, TPC).unwrap();
        w.tlv(37, &head).unwrap().tlv(17, &[0x5a; 12]).unwrap().tlv(17, &[]).unwrap();
        let n = w.finish();
        let mut check = Check::default();
        power_reply(&packet[..n-4], 8, 5, &mut check).unwrap();
        assert_eq!((check.flags, check.pdev, check.tpc), (7, Some(0), Tpc::Confirmed));
        for len in 0..n-4 {
            let mut report = Check::default();
            assert!(power_reply(&packet[..len], 8, 5, &mut report).is_err());
            assert_ne!(report.tpc, Tpc::Confirmed);
        }
        assert_eq!(power_reply(&packet, 8, 5, &mut check), Err(Error::Refused));
        assert_eq!(check.tpc, Tpc::ExtraFields);
        packet[104] = 1;
        assert_eq!(power_reply(&packet[..n-4], 8, 5, &mut check), Err(Error::Refused));
        assert_eq!(check.tpc, Tpc::WrongPdev);
        packet[104] = 0;
        packet[108] = 16;
        assert_eq!(power_reply(&packet[..n-4], 8, 5, &mut check), Err(Error::Transport));
        assert_eq!(check.tpc, Tpc::BadArray);
    }

    #[test]
    fn zero_tag_never_confirms_power_or_masks_an_unexpected_shape() {
        let mut packet = [0; 120];
        let mut head = [0; 100];
        head[4..8].copy_from_slice(&2447u32.to_le_bytes());
        head[8] = 1;
        let mut w = WmiWriter::new(&mut packet, TPC).unwrap();
        w.tlv(37, &head).unwrap().tlv(0, &[]).unwrap().tlv(17, &[]).unwrap();
        for (len, pos, value) in [(116, 0, 1), (112, 104, 1), (112, 12, 1), (112, 16, 2),
            (112, 24, 1), (112, 28, 1), (112, 32, 1), (112, 36, 1), (112, 40, 1), (112, 48, 1),
            (112, 110, 1), (116, 108, 4)] {
            let mut altered = packet;
            altered[pos] = value;
            let mut check = Check::default();
            assert!(power_reply(&altered[..len], 8, 5, &mut check).is_err());
            assert!(!check.empty_tpc(8));
            assert_ne!(check.tpc, Tpc::Confirmed);
        }
    }
}
