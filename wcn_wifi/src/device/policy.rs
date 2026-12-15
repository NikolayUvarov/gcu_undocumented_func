//! WCN regulatory offload on one 2.4 GHz PHY. Only the UZ station is eligible to transmit.
use super::*;

const COUNTRY: u32 = 0x3a001;
const TPC: u32 = 0x4001;
const CHANNELS: usize = wmi::JR510_SURVEY.len();
const HOST_DBM: u8 = 5;

/// Non-identifying fields of the most recent country and power check, for the passive bench.
#[derive(Clone, Copy, Default, Debug)]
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
    let Ok((TPC, mut iter)) = WmiIter::parse(packet) else { return Err(Error::Transport); };
    let Ok(Some((37, head))) = iter.next_tlv() else { return Err(Error::Transport); };
    check.tpc_length = head.len();
    if head.len() >= 36 {
        check.frequency = word(head, 4);
        check.mode = word(head, 8);
        check.gain_half_db = word(head, 20) as i32;
        check.regulatory_half_dbm = word(head, 16);
        check.limit = word(head, 24);
        check.rates = word(head, 28);
        check.chains = word(head, 32);
    }
    let Ok(Some((wmi::TAG_ARRAY_BYTE, rates))) = iter.next_tlv() else { return Err(Error::Transport); };
    let limit = u32::from(dbm) * 2;
    if !matches!(head.len(), 96 | 100) || iter.next_tlv() != Ok(None)
        || head[96..].iter().any(|&x| x != 0) || word(head, 4) != 2407 + 5 * u32::from(channel)
        || word(head, 8) != 1 || word(head, 32) != 1
        || !(1..=limit).contains(&word(head, 24)) || word(head, 16) > limit
        || (word(head, 20) as i32) > 0 || !(1..=160).contains(&word(head, 28))
        || rates.len() < word(head, 28) as usize || rates.len() > 160 {
        return Err(Error::Refused);
    }
    Ok(())
}

impl<I: CeBus, D: Pool> Device<'_, I, D> {
    pub fn check(&self) -> Check { self.check }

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
        radio.country = code;
        self.stage = "UZ";
        Ok(())
    }

    /// Query only. The station repeats the check on join, even on the same channel.
    pub fn check_power(&mut self, radio: &wmi::WcnRadio, channel: u8) -> Result<(), Error> {
        if self.failed || !radio.station_pool(self.dma) || !radio.ready { return Err(Error::Transport); }
        if self.started || self.ap.is_some() || self.queue.count != 0 || radio.scanning
            || radio.joined_bssid != 0 { return Err(Error::Busy); }
        if radio.country != *b"UZ" { return Err(Error::Refused); }
        let cap = self.policy.cap(channel).ok_or(Error::Refused)?;
        let result = self.query_power(channel, cap);
        if result.is_err() { self.poison(); } else { self.stage = "TPC STOPPED"; }
        result
    }

    // Configure half-dBm units and query the operational channel with hardware ACK still disabled.
    fn query_power(&mut self, ch: u8, cap: u8) -> Result<(), Error> {
        self.check = Check { cap_dbm: cap, status: self.check.status, country_matches: self.check.country_matches,
            rules_2g: self.check.rules_2g, ..Check::default() };
        self.stage = "POWER";
        let mut cmd = [0; 128];
        let mut fields = [0; 12];
        fields[4] = 3;
        fields[8] = 2 * cap;
        WmiWriter::new(&mut cmd, 0x4003).unwrap().tlv(82, &fields).unwrap();
        self.command(&cmd[..20])?;
        self.channel = ch;
        self.stage = "TUNE";
        let n = wmi::station_start(ch, false, cap, &mut cmd).map_err(|_| Error::Unsupported)?;
        self.command(&cmd[..n])?;
        self.vdev_ack(true)?;
        self.stage = "TPC";
        WmiWriter::new(&mut cmd, 0x400c).unwrap().tlv(171, &[0, 0, 0, 0, 1, 0, 0, 0]).unwrap();
        self.command(&cmd[..16])?;
        let mut packet = [0; BUF];
        let result = self.response(TPC, &mut packet).and_then(|len| power_reply(&packet[..len], ch, cap, &mut self.check));
        let n = wmi::station_stop(&mut cmd).map_err(|_| Error::Transport)?;
        self.command(&cmd[..n])?;
        self.vdev_ack(false)?;
        self.channel = 0;
        result
    }

    pub(super) fn tune(&mut self, ch: u8, cap: u8) -> Result<(), Error> {
        self.query_power(ch, cap)?;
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
        let n = radio.repeat_survey(channels, start, &mut cmd).map_err(|_| Error::Transport)?;
        self.command(&cmd[..n])?;
        let mut buf = [0; BUF];
        let mut seen = 0usize;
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
                    match word(head, 0) {
                        1 if !running => running = true,
                        8 if running => {
                            let pos = channels.iter().position(|&ch| word(head, 8) == 2407 + 5 * u32::from(ch))
                                .ok_or(Error::Transport)?;
                            seen |= 1 << pos;
                        }
                        2 if running && word(head, 4) == 0 && seen == (1 << channels.len()) - 1 => {
                            radio.on_wmi_event(raw).map_err(|_| Error::Transport)?;
                            return if radio.scanning { Err(Error::Transport) } else { Ok(()) };
                        }
                        _ => return Err(Error::Transport),
                    }
                }
                wmi::WMI_MGMT_RX_EVENTID if running && seen != 0 => {
                    radio.on_wmi_event(raw).map_err(|_| Error::Transport)?;
                }
                0x4002 | 0x401f => {}
                _ => return Err(Error::Transport),
            }
        }
    }
}
