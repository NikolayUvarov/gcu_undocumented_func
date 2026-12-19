//! Device-independent limits and scan results for the POCO station.
use crate::wmi_htt::{HeardBss, JR510_SURVEY, MAX_HEARD};
#[cfg(not(test))]
use mind::idl::{codec::List, wlanfm::{self as fm, Error}};
#[cfg(test)]
use crate::{codec::List, wlanfm::{self as fm, Error}};

const FRESH_MS: u64 = 15_000;

pub struct Survey {
    heard: [HeardBss; MAX_HEARD],
    count: usize,
    completed: Option<u64>,
}

impl Survey {
    pub const fn new() -> Self {
        Self { heard: [HeardBss::EMPTY; MAX_HEARD], count: 0, completed: None }
    }

    pub fn clear(&mut self) { self.count = 0; self.completed = None; }

    pub fn record(&mut self, data: &[HeardBss], channels: &[u8], now: u64) -> Result<(), Error> {
        self.clear();
        if data.len() > MAX_HEARD { return Err(Error::Failed); }
        for b in data {
            if b.ssid_len > b.ssid.len() || b.rsn_len > b.rsn.len() || b.wpa_len > b.wpa.len() {
                self.clear();
                return Err(Error::Failed);
            }
            if !channels.contains(&b.channel) || !JR510_SURVEY.contains(&b.channel) { continue; }
            self.heard[self.count] = *b;
            self.count += 1;
        }
        self.completed = Some(now);
        Ok(())
    }

    pub fn page(&self, from: u16) -> List<fm::Heard, 16> {
        let mut page = List::default();
        for b in self.heard[..self.count].iter().skip(usize::from(from)).take(16) {
            page.push(fm::Heard {
                bssid: b.bssid, channel: b.channel, signal: b.signal, privacy: b.privacy,
                ssid: List::from_slice(&b.ssid[..b.ssid_len]).unwrap(),
                rsn: List::from_slice(&b.rsn[..b.rsn_len]).unwrap(),
                wpa: List::from_slice(&b.wpa[..b.wpa_len]).unwrap(),
            });
        }
        page
    }

    // A slow password entry may outlive the survey. Never join on stale evidence or switch peers.
    pub fn for_join(&mut self, ssid: &[u8], bssid: u64, channel: u8, allowed: &[u8],
                    supported: impl Fn(&HeardBss) -> bool, now: impl Fn() -> u64,
                    refresh: impl FnOnce(&mut Self) -> Result<(), Error>) -> Result<u64, Error> {
        let at = now();
        let Some(completed) = self.completed else { return Err(Error::Invalid); };
        if at.checked_sub(completed).ok_or(Error::Invalid)? <= FRESH_MS {
            return self.select(ssid, bssid, channel, allowed, at, supported);
        }
        if bssid == 0 { return Err(Error::Invalid); }
        self.candidate(ssid, bssid, channel, allowed, &supported)?;
        self.clear();
        if let Err(e) = refresh(self) { self.clear(); return Err(e); }
        if !self.completed.is_some_and(|t| t >= at) { self.clear(); return Err(Error::Invalid); }
        self.select(ssid, bssid, channel, allowed, now(), supported)
    }

    pub fn select(&self, ssid: &[u8], bssid: u64, channel: u8, allowed: &[u8], now: u64,
                  supported: impl Fn(&HeardBss) -> bool) -> Result<u64, Error> {
        if !self.completed.is_some_and(|t| now.checked_sub(t).is_some_and(|age| age <= FRESH_MS)) { return Err(Error::Invalid); }
        self.candidate(ssid, bssid, channel, allowed, supported)
    }

    fn candidate(&self, ssid: &[u8], bssid: u64, channel: u8, allowed: &[u8],
                 supported: impl Fn(&HeardBss) -> bool) -> Result<u64, Error> {
        if ssid.is_empty() || ssid.len() > 32 || !allowed.contains(&channel) { return Err(Error::Invalid); }
        self.heard[..self.count].iter().filter(|b| b.channel == channel && (bssid == 0 || bssid == b.bssid)
            && &b.ssid[..b.ssid_len] == ssid && supported(b))
            .min_by_key(|b| if b.signal == 0 { 256 } else { u16::from(b.signal) }).map(|b| b.bssid).ok_or(Error::Unsupported)
    }
}

pub fn limits(code: &[u8], given: &[fm::Limit], out: &mut [(u8, u8, bool); 64]) -> Result<[u8; 2], Error> {
    let code: [u8; 2] = code.try_into().map_err(|_| Error::Invalid)?;
    if (code != *b"00" && !code.iter().all(u8::is_ascii_uppercase)) || given.len() > 64 { return Err(Error::Invalid); }
    for (i, l) in given.iter().enumerate() {
        if l.channel == 0 || given[..i].iter().any(|other| other.channel == l.channel) { return Err(Error::Invalid); }
        out[i] = (l.channel, l.eirp, l.listen || code == *b"00" || l.eirp == 0);
    }
    Ok(code)
}
