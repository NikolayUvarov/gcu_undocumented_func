// The station over a FullMAC radio (100004-NET-0103, idl/wlanfm.wit 1.0): the chip's firmware scans, joins and makes
// the WPA2 handshake, so the station keeps its decisions alone: the channels it may use, which access point and which
// security, the PMK for each join, what each event means, and the frames held while the radio is busy. No IPC: the
// radio is behind `Radio` and the remembered networks' PMKs behind `Pmks`; main.rs puts wlanfm and keystore there.
use alloc::vec::Vec;
use dot11::frame::{CAPABILITY_ESS, CAPABILITY_PRIVACY};
use dot11::scan::{Bss, List, Security, RSNE_MAX};
use dot11::station::{Allowed, Reason, Secret, State, REJOIN_MS};
use dot11::Error;

// A saved choice, including 00, wins. A missing keystore reply is not an empty reply.
pub fn initial_country(paired: bool, saved: Option<&str>) -> (Option<[u8; 2]>, bool) {
    if paired && saved == Some("") { return (Some(*b"UZ"), false); }
    let chosen = saved.and_then(|code| code.as_bytes().try_into().ok());
    (chosen, chosen.is_some())
}

pub fn narrow_uz8(code: [u8; 2], allowed: &mut [(u8, Allowed)], limits: &mut [(u8, u8, bool)]) {
    for (channel, cap, listen) in limits.iter_mut() {
        *cap = (*cap).min(5);
        *listen |= code != *b"UZ" || *channel != 8 || *cap == 0;
    }
    for (channel, mode) in allowed {
        if *mode == Allowed::Send && !limits.iter().any(|&(c, _, listen)| c == *channel && !listen) {
            *mode = Allowed::Listen;
        }
    }
}

/// An Ethernet frame's bounds, as wlanfm takes them.
pub const ETHERNET_MIN: usize = 14;
pub const ETHERNET_MAX: usize = 1514;
/// A scan without `scan-done` this long ends here with nothing heard (the radio's own limit is 10 s).
pub const SCAN_MS: u64 = 15_000;
/// A join neither up nor down this long is left with no answer (the firmware's own deadline comes first).
pub const JOIN_MS: u64 = 20_000;
/// A scan's results are read a page at a time, at most this many pages.
pub const PAGES: usize = 16;
/// Frames the radio answered busy, and those behind them, kept in order and offered again (801-NET-0095): at most
/// HELD_FRAMES, each for HOLD_MS, then dropped.
pub const HELD_FRAMES: usize = 16;
pub const HOLD_MS: u64 = 1000;

/// A completed send and an IPC reply reaching the caller are separate events.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct SendReplies {
    pub taken: u64,
    pub refused: u64,
    pub lost_taken: u64,
    pub lost_refused: u64,
}

impl SendReplies {
    pub fn record(&mut self, taken: bool, delivered: bool) {
        match (taken, delivered) {
            (true, true) => self.taken += 1,
            (false, true) => self.refused += 1,
            (true, false) => self.lost_taken += 1,
            (false, false) => self.lost_refused += 1,
        }
    }
}

#[derive(Default)]
pub struct SendMinutes {
    minute: u64,
    pub replies: SendReplies,
}

impl SendMinutes {
    pub fn advance(&mut self, now_ms: u64) -> Option<(u64, SendReplies)> {
        let minute = now_ms / 60_000;
        if minute == self.minute { return None; }
        let old = core::mem::replace(&mut self.minute, minute);
        let replies = core::mem::take(&mut self.replies);
        (replies != SendReplies::default()).then_some((old, replies))
    }
}

/// Why a radio call failed: wlanfm's errors, and `Gone` when the call reached no radio (no answer, or its driver ended).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault { NoDevice, Busy, Empty, Invalid, Unsupported, Failed, Gone }

/// How the radio joins (wlanfm's `security`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join { Open, Wpa2Psk, Wpa2PskTkipGroup }

/// What the radio says, in order (wlanfm's `happened`), and why a link or a join ended (its `cause`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened { ScanDone, LinkUp, LinkDown }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause { None, Left, NotFound, Refused, Handshake, Deauthenticated, Disassociated, Lost, Timeout }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event { pub happened: Happened, pub bssid: u64, pub channel: u8, pub cause: Cause, pub reason: u16 }

/// One network a scan heard (wlanfm's `heard`): the RSN and WPA elements whole, ID and length bytes included.
pub struct Heard<'a> { pub bssid: u64, pub ssid: &'a [u8], pub channel: u8, pub signal: u8, pub privacy: bool, pub rsn: &'a [u8], pub wpa: &'a [u8] }

/// The FullMAC radio's calls the station makes.
pub trait Radio {
    fn scan(&mut self, channels: &[u8]) -> Result<(), Fault>;
    /// The last scan's results from `from` on, each given to `each`; how many there were (none past the end).
    fn results(&mut self, from: u16, each: &mut dyn FnMut(&Heard)) -> Result<usize, Fault>;
    fn join(&mut self, ssid: &[u8], bssid: u64, channel: u8, how: Join, pmk: &[u8; 32]) -> Result<(), Fault>;
    fn leave(&mut self) -> Result<(), Fault>;
    fn send(&mut self, frame: &[u8]) -> Result<(), Fault>;
}

/// A remembered network's PMK (keystore.wit 1.9 `wifi-pmk`), asked just before each join; none when it is not given.
pub trait Pmks { fn pmk(&mut self, ssid: &[u8]) -> Option<[u8; 32]>; }

const RSN: u8 = 48;
const OUI: [u8; 3] = [0x00, 0x0F, 0xAC];
const TKIP: u8 = 2;
const CCMP: u8 = 4;
const AKM_8021X: u8 = 1;
const AKM_PSK: u8 = 2;
const AKM_SAE: u8 = 8;
// RSN capabilities: management frame protection required.
const MFPR: u16 = 1 << 6;

// A suite list at `at` of an RSN element's body: its suites and where the field after it begins.
fn suites(body: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let count = u16::from_le_bytes([*body.get(at)?, *body.get(at + 1)?]) as usize;
    let end = at + 2 + 4 * count;
    Some((body.get(at + 2..end)?, end))
}

/// What a whole RSN element (ID and length bytes included) offers, and whether its group cipher is TKIP. WPA2-PSK is
/// PSK with CCMP pairwise, no management frame protection required, and a CCMP or a TKIP group; a cut element, or one
/// whose length is not its bytes', is a protection the station does not join.
pub fn rsn(element: &[u8]) -> (Security, bool) {
    let parse = || -> Option<(Security, bool)> {
        if element.len() < 2 || element[0] != RSN || element[1] as usize + 2 != element.len() { return None; }
        let body = &element[2..];
        if u16::from_le_bytes([*body.first()?, *body.get(1)?]) != 1 { return None; }
        let group = body.get(2..6)?;
        let (pairwise, at) = suites(body, 6)?;
        let (akms, at) = suites(body, at)?;
        let capabilities = body.get(at..at + 2).map_or(0, |c| u16::from_le_bytes([c[0], c[1]]));
        let has = |list: &[u8], kind: u8| list.chunks_exact(4).any(|s| s == [OUI[0], OUI[1], OUI[2], kind]);
        let tkip_group = group == [OUI[0], OUI[1], OUI[2], TKIP];
        let psk = has(akms, AKM_PSK) && has(pairwise, CCMP) && capabilities & MFPR == 0 && (tkip_group || group == [OUI[0], OUI[1], OUI[2], CCMP]);
        Some(if psk { (Security::Wpa2, tkip_group) } else if has(akms, AKM_SAE) { (Security::Wpa3, false) }
             else if has(akms, AKM_8021X) { (Security::Enterprise, false) } else { (Security::Other, false) })
    };
    parse().unwrap_or((Security::Other, false))
}

/// The security of a network a scan heard: from its whole RSN element; WPA (version 1) alone is one the station does
/// not join; Privacy with neither element is WEP, which it does not join either.
pub fn security(heard: &Heard) -> Security {
    if !heard.rsn.is_empty() { return rsn(heard.rsn).0; }
    if !heard.wpa.is_empty() { return Security::Other; }
    if heard.privacy { Security::Wep } else { Security::Open }
}

fn mac(value: u64) -> [u8; 6] { let b = value.to_be_bytes(); [b[2], b[3], b[4], b[5], b[6], b[7]] }
fn mac64(m: &[u8; 6]) -> u64 { m.iter().fold(0, |v, &b| v << 8 | b as u64) }

/// The station's entry for a network a scan heard at `now`; an RSN element longer than the entry keeps is not joined, as
/// over a SoftMAC radio, and a hidden network's SSID of zero bytes is an empty name.
pub fn bss(heard: &Heard, now: u64) -> Bss {
    let len = heard.ssid.len().min(32);
    let capability = CAPABILITY_ESS | if heard.privacy { CAPABILITY_PRIVACY } else { 0 };
    let mut entry = Bss { bssid: mac(heard.bssid), ssid: [0; 32], ssid_len: len, channel: heard.channel, weakness: heard.signal, capability,
                          security: security(heard), rsne: [0; RSNE_MAX], rsne_len: 0, seen: now, country: None };
    entry.ssid[..len].copy_from_slice(&heard.ssid[..len]);
    if heard.ssid.iter().all(|&b| b == 0) { entry.ssid_len = 0; }
    if heard.rsn.len() > RSNE_MAX { entry.security = Security::Other; } else {
        entry.rsne[..heard.rsn.len()].copy_from_slice(heard.rsn);
        entry.rsne_len = heard.rsn.len();
    }
    entry
}

/// How the radio joins `bss`, with a key or without: a key joins WPA2-PSK, with a TKIP group only when the network's RSN
/// names one (its pairwise CCMP all the same).
pub fn how(bss: &Bss, keyed: bool) -> Join {
    if !keyed { return Join::Open; }
    match bss.rsne().map(rsn) { Some((Security::Wpa2, true)) => Join::Wpa2PskTkipGroup, _ => Join::Wpa2Psk }
}

/// The station's reason for a join the radio ended with `cause`: an access point that did not answer, or refused, is
/// set aside by the automatic join as over a SoftMAC radio (550-NET-0097).
pub fn reason_of(cause: Cause) -> Reason {
    match cause {
        Cause::Refused | Cause::Deauthenticated | Cause::Disassociated => Reason::Refused,
        Cause::Handshake => Reason::WrongPassphrase,
        Cause::None | Cause::Left | Cause::NotFound | Cause::Lost | Cause::Timeout => Reason::NoAnswer,
    }
}

// Overwrites a copy of key material.
fn wipe(bytes: &mut [u8]) { for byte in bytes.iter_mut() { unsafe { core::ptr::write_volatile(byte, 0) }; } }

/// What a call did that the log says (main.rs words it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    None,
    /// A scan ended: how many access points the station lists.
    Scanned(usize),
    /// No `scan-done` within SCAN_MS: the scan ended with nothing heard.
    ScanSilent,
    /// Joined `bssid` on `channel`.
    Up([u8; 6], u8),
    /// A `link-up` while joined: the firmware moved from one BSS of the network to another, on `channel`.
    Moved([u8; 6], [u8; 6], u8),
    /// The link or the join ended: its cause and code, and the station's reason (`Lost`: joined again after REJOIN_MS).
    Down(Cause, u16, Reason),
    /// A `link-down` with nothing under way: the station's own leave, or a join it had given up.
    Ended(Cause, u16),
    /// A `link-up` the station was not joining: it left again.
    Unasked([u8; 6]),
    /// No `link-up` or `link-down` within JOIN_MS: the station left, no answer.
    JoinSilent,
    /// A lost network joined again, or why not.
    Rejoin(Result<(), Error>),
}

// The access point joined or being joined, its key (none: open), and when a join without an answer is given up.
#[derive(Clone, Copy)]
struct Joining { bss: Bss, secret: Option<Secret>, until: u64 }

// Frames held back while the radio is busy, oldest first: each one's length and when it was held.
struct Held { frames: Vec<u8>, slots: [(usize, u64); HELD_FRAMES], head: usize, count: usize, dropped: u64, busy_ms: Option<u64> }

impl Held {
    fn push(&mut self, frame: &[u8], now: u64) -> Result<(), Error> {
        if self.count == HELD_FRAMES { self.dropped += 1; return Err(Error::Busy); }
        let at = (self.head + self.count) % HELD_FRAMES;
        self.frames[at * ETHERNET_MAX..at * ETHERNET_MAX + frame.len()].copy_from_slice(frame);
        self.slots[at] = (frame.len(), now);
        self.count += 1;
        Ok(())
    }
    fn pop(&mut self) { self.head = (self.head + 1) % HELD_FRAMES; self.count -= 1; }
}

/// The station over a FullMAC radio, with the same states and reasons as `dot11`'s over a SoftMAC one.
pub struct Station {
    own: [u8; 6],
    channels: [(u8, Allowed); 64],
    paired_send: Option<bool>,
    count: usize,
    state: State,
    reason: Reason,
    list: List,
    // Until when the scan under way waits for its `scan-done`.
    scanning: Option<u64>,
    join: Option<Joining>,
    // When a lost network is joined again.
    rejoin: Option<u64>,
    this_link_only: bool,
    held: Held,
}

impl Drop for Station {
    fn drop(&mut self) { self.clear_pmk(); }
}

impl Station {
    /// A station with address `own` on a radio of `channels`: until a country restricts it, it may send on 1 to 11 alone.
    pub fn new(own: [u8; 6], channels: &[u8]) -> Self {
        let mut list = [(0, Allowed::Nothing); 64];
        let count = channels.len().min(64);
        for (to, &channel) in list.iter_mut().zip(&channels[..count]) { *to = (channel, if (1..=11).contains(&channel) { Allowed::Send } else { Allowed::Listen }); }
        let held = Held { frames: alloc::vec![0; HELD_FRAMES * ETHERNET_MAX], slots: [(0, 0); HELD_FRAMES], head: 0, count: 0, dropped: 0, busy_ms: None };
        Station { own, paired_send: None, channels: list, count, state: State::Off, reason: Reason::None, list: List::default(), scanning: None, join: None, rejoin: None, this_link_only: false, held }
    }

    pub fn state(&self) -> State { self.state }
    pub fn reason(&self) -> Reason { self.reason }
    pub fn networks(&self) -> &List { &self.list }
    /// The network joined or being joined.
    pub fn network(&self) -> Option<&Bss> { self.join.as_ref().map(|j| &j.bss) }
    /// Frames held back now, and those dropped or refused from the queue in all.
    pub fn holding(&self) -> usize { self.held.count }
    pub fn dropped(&self) -> u64 { self.held.dropped }

    /// Puts the station under a country's channels (550-NET-0035): nothing chosen before stays, so it leaves the network
    /// and drops the networks heard.
    pub fn restrict(&mut self, channels: &[(u8, Allowed)], radio: &mut dyn Radio) {
        self.leave(radio);
        self.list.clear();
        self.relax(channels);
    }

    /// The first country after a scan that only listened: the channels change, the networks heard stay.
    pub fn relax(&mut self, channels: &[(u8, Allowed)]) {
        self.count = channels.len().min(64);
        self.channels[..self.count].copy_from_slice(&channels[..self.count]);
    }

    // Keep passive results visible while selecting a peer only on the measured channel.
    pub fn paired_channel(&mut self, send: bool) { self.paired_send = Some(send); }

    // Whether the station may join an access point on `channel`.
    fn may_join(&self, channel: u8) -> bool { self.channels[..self.count].iter().any(|&(c, a)| c == channel && a != Allowed::Nothing) }

    // Retire the join's PMK when the key service takes it, or at the end of this link if it refuses.
    pub fn remembered(&mut self, kept: bool) {
        if kept { self.clear_pmk(); } else { self.this_link_only = true; }
    }

    // A dead radio cannot receive a leave. Drop an in-flight or link-only PMK locally.
    pub fn radio_lost(&mut self) {
        self.held.busy_ms = None;
        if self.state == State::Joining || self.this_link_only { self.fail(Reason::NoAnswer); }
    }

    fn clear_pmk(&mut self) {
        self.this_link_only = false;
        if let Some(join) = self.join.as_mut() {
            if let Some(Secret::Pmk(pmk)) = &mut join.secret {
                wipe(pmk);
                join.secret = Some(Secret::Kept);
            }
        }
    }

    fn fail(&mut self, reason: Reason) {
        self.clear_pmk();
        self.state = State::Failed;
        self.reason = reason;
        self.scanning = None;
        self.rejoin = None;
    }

    /// Starts a scan of the channels the country leaves (not while joining or joined), passive where it only listens.
    pub fn scan(&mut self, now: u64, radio: &mut dyn Radio) -> Result<(), Error> {
        if matches!(self.state, State::Joined | State::Joining | State::Scanning) { return Err(Error::Busy); }
        if self.count == 0 { return Err(Error::NoDevice); }
        let mut channels = [0u8; 64];
        let mut n = 0;
        for &(channel, _) in self.channels[..self.count].iter().filter(|(_, a)| *a != Allowed::Nothing) { channels[n] = channel; n += 1; }
        if n == 0 { return Err(Error::Unsupported); }
        radio.scan(&channels[..n]).map_err(|fault| match fault { Fault::Busy => Error::Busy, Fault::Invalid | Fault::Unsupported => Error::Unsupported, _ => Error::NoDevice })?;
        self.list.clear();
        self.state = State::Scanning;
        self.scanning = Some(now + SCAN_MS);
        Ok(())
    }

    // The scan's results, page by page until an empty one or PAGES of them.
    fn read_results(&mut self, now: u64, radio: &mut dyn Radio) {
        let mut from = 0usize;
        for _ in 0..PAGES {
            let list = &mut self.list;
            match radio.results(from.min(u16::MAX as usize) as u16, &mut |heard| list.insert(bss(heard, now))) {
                Ok(0) | Err(_) => break,
                Ok(n) => from += n,
            }
        }
    }

    /// Starts joining the access point of `ssid` from the last scan that the station joins first, another before any in
    /// `avoid` (550-NET-0097): with a key a WPA2 one alone, with none an open one alone (801-NET-0084), as `dot11` does.
    /// A remembered network's PMK comes from `pmks` just before the join and is not kept.
    pub fn join_avoiding(&mut self, ssid: &[u8], secret: Option<Secret>, avoid: &[[u8; 6]], now: u64, radio: &mut dyn Radio, pmks: &mut dyn Pmks) -> Result<(), Error> {
        if self.state == State::Scanning { return Err(Error::Busy); }
        let named = self.list.iter().any(|b| b.ssid() == ssid);
        let security = if secret.is_some() { Security::Wpa2 } else { Security::Open };
        let selected = match self.paired_send {
            None => self.list.best_avoiding(ssid, security, avoid),
            Some(true) => self.list.iter().filter(|b| b.ssid() == ssid && b.security == security && b.channel == 8)
                .min_by_key(|b| (avoid.contains(&b.bssid), if b.weakness == 0 { u8::MAX } else { b.weakness })),
            Some(false) => None,
        };
        let Some(bss) = selected.copied() else {
            if secret.is_none() && self.list.best_of(ssid, Security::Wpa2).is_some() { return Err(Error::Invalid); }
            let (reason, error) = if named { (Reason::Unsupported, Error::Unsupported) } else { (Reason::NotFound, Error::NotFound) };
            self.fail(reason);
            return Err(error);
        };
        if !self.may_join(bss.channel) { self.fail(Reason::Unsupported); return Err(Error::Unsupported); }
        if matches!(self.state, State::Joined | State::Joining) { self.leave(radio); }
        self.start(bss, secret, now, radio, pmks)
    }

    // The radio joins `bss` with the PMK of `secret`, wiped here once the call is made.
    fn start(&mut self, bss: Bss, secret: Option<Secret>, now: u64, radio: &mut dyn Radio, pmks: &mut dyn Pmks) -> Result<(), Error> {
        self.rejoin = None;
        let mut pmk = match secret {
            None => [0; 32],
            Some(Secret::Pmk(pmk)) => pmk,
            Some(Secret::Kept) => match pmks.pmk(bss.ssid()) {
                Some(pmk) => pmk,
                None => { self.join = Some(Joining { bss, secret, until: now }); self.fail(Reason::Refused); return Err(Error::NoKey); }
            },
        };
        let joined = radio.join(bss.ssid(), mac64(&bss.bssid), bss.channel, how(&bss, secret.is_some()), &pmk);
        wipe(&mut pmk);
        match joined {
            Ok(()) => {
                self.state = State::Joining;
                self.join = Some(Joining { bss, secret, until: now + JOIN_MS });
                Ok(())
            }
            Err(Fault::Busy) => Err(Error::Busy),
            Err(Fault::Invalid | Fault::Unsupported) => { self.join = Some(Joining { bss, secret, until: now }); self.fail(Reason::Unsupported); Err(Error::Unsupported) }
            Err(_) => { self.join = Some(Joining { bss, secret, until: now }); self.fail(Reason::NoAnswer); Err(Error::NoDevice) }
        }
    }

    /// Leaves the network (the radio told only when a link or a join is under way) and drops the frames held for it.
    pub fn leave(&mut self, radio: &mut dyn Radio) {
        self.held.busy_ms = None;
        if matches!(self.state, State::Joined | State::Joining) { let _ = radio.leave(); }
        self.fail(Reason::None);
        self.join = None;
        self.state = State::Off;
        self.held.dropped += self.held.count as u64;
        (self.held.head, self.held.count) = (0, 0);
    }

    /// The radio's driver ended, or it answered nothing for long (100005-NET-0131): no event of its will say the link
    /// went down, so the station withdraws the link, a join or a scan itself and drops the frames held for it. The state
    /// it withdrew, if any; the radio is not called.
    pub fn gone(&mut self) -> Option<State> {
        self.held.busy_ms = None;
        let was = self.state;
        let reason = match was { State::Joined | State::Joining => Reason::Lost, State::Scanning => Reason::NoAnswer, State::Off | State::Failed => return None };
        // The failure first, then the join: the shared failure path may retire what the join holds.
        self.fail(reason);
        self.join = None;
        self.held.dropped += self.held.count as u64;
        (self.held.head, self.held.count) = (0, 0);
        Some(was)
    }

    // The network went away: joined again after REJOIN_MS, as over a SoftMAC radio.
    fn lost(&mut self, now: u64) {
        self.held.busy_ms = None;
        if self.this_link_only { return self.fail(Reason::Lost); }
        self.state = State::Joining;
        self.reason = Reason::Lost;
        self.rejoin = Some(now + REJOIN_MS);
    }

    /// One event of the radio's, in order.
    pub fn event(&mut self, event: &Event, now: u64, radio: &mut dyn Radio) -> Note {
        match event.happened {
            Happened::ScanDone => {
                if self.scanning.take().is_none() { return Note::None; }
                self.read_results(now, radio);
                self.state = if self.reason == Reason::None { State::Off } else { State::Failed };
                Note::Scanned(self.list.iter().count())
            }
            Happened::LinkUp => {
                let to = mac(event.bssid);
                let (state, Some(join)) = (self.state, self.join.as_mut()) else { let _ = radio.leave(); return Note::Unasked(to) };
                // The firmware names the BSS it joined: the one listed under that BSSID, else the one asked for there.
                let from = join.bss.bssid;
                if event.bssid != 0 && to != from {
                    join.bss = self.list.iter().find(|b| b.bssid == to).copied().unwrap_or(Bss { bssid: to, ..join.bss });
                }
                if event.channel != 0 { join.bss.channel = event.channel; }
                let channel = join.bss.channel;
                match state {
                    // Joining, or waiting to join a lost network again, which the firmware did by itself.
                    State::Joining => { self.state = State::Joined; self.reason = Reason::None; self.rejoin = None; Note::Up(join.bss.bssid, channel) }
                    State::Joined => Note::Moved(from, join.bss.bssid, channel),
                    _ => { self.join = None; let _ = radio.leave(); Note::Unasked(to) }
                }
            }
            Happened::LinkDown => match self.state {
                _ if event.cause == Cause::Left => Note::Ended(event.cause, event.reason),
                State::Joined => { self.lost(now); Note::Down(event.cause, event.reason, Reason::Lost) }
                State::Joining if self.join.is_some() && self.rejoin.is_none() => {
                    let reason = reason_of(event.cause);
                    self.fail(reason);
                    Note::Down(event.cause, event.reason, reason)
                }
                _ => Note::Ended(event.cause, event.reason),
            },
        }
    }

    /// Timers: a scan without its end, a lost network's rejoin, a join without an answer.
    pub fn tick(&mut self, now: u64, radio: &mut dyn Radio, pmks: &mut dyn Pmks) -> Note {
        if let Some(until) = self.scanning {
            if now < until { return Note::None; }
            self.scanning = None;
            self.state = if self.reason == Reason::None { State::Off } else { State::Failed };
            return Note::ScanSilent;
        }
        if let Some(at) = self.rejoin {
            if now < at { return Note::None; }
            self.rejoin = None;
            let Some(join) = self.join else { return Note::None };
            let started = self.start(join.bss, join.secret, now, radio, pmks);
            // A rejoin keeps its reason, `Lost`, until it joins; a radio still busy has it fail.
            match started { Ok(()) => self.reason = Reason::Lost, Err(Error::Busy) => self.fail(Reason::NoAnswer), Err(_) => {} }
            return Note::Rejoin(started);
        }
        match self.join {
            Some(join) if self.state == State::Joining && now >= join.until => { let _ = radio.leave(); self.fail(Reason::NoAnswer); Note::JoinSilent }
            _ => Note::None,
        }
    }

    /// An Ethernet frame from the stack, once joined and from the station's own address: to the radio, or held behind
    /// the frames it answered busy (801-NET-0095). `Ok` once sent or held.
    pub fn send(&mut self, frame: &[u8], now: u64, radio: &mut dyn Radio) -> Result<(), Error> {
        if self.state != State::Joined { return Err(Error::NoDevice); }
        if !(ETHERNET_MIN..=ETHERNET_MAX).contains(&frame.len()) || frame[6..12] != self.own { return Err(Error::Invalid); }
        // Drain older frames first. Only Busy says the radio took nothing and may be asked again.
        if self.flush(now, radio) { return Err(Error::NoDevice); }
        if self.held.count > 0 { return self.held.push(frame, now); }
        let result = match radio.send(frame) {
            Err(Fault::Busy) => radio.send(frame),
            other => other,
        };
        match result {
            Ok(()) => Ok(()),
            Err(Fault::Busy) => {
                self.held.busy_ms = Some(now);
                self.held.push(frame, now)
            }
            Err(Fault::Gone | Fault::NoDevice) => Err(Error::NoDevice),
            Err(_) => Err(Error::Invalid),
        }
    }

    /// The frames held back, oldest first, until the radio is busy again; one past HOLD_MS, or any once the link is
    /// down, is dropped.
    /// Return true on an unanswered send. Do not wait on the same radio again in this turn.
    pub fn flush(&mut self, now: u64, radio: &mut dyn Radio) -> bool {
        while self.held.count > 0 {
            let (len, since) = self.held.slots[self.held.head];
            if self.state != State::Joined || now.saturating_sub(since) > HOLD_MS { self.held.pop(); self.held.dropped += 1; continue; }
            // After both immediate tries, offer the held head at most once per millisecond.
            if self.held.busy_ms == Some(now) { break; }
            let at = self.held.head * ETHERNET_MAX;
            let result = radio.send(&self.held.frames[at..at + len]);
            if result == Err(Fault::Busy) { self.held.busy_ms = Some(now); break; }
            self.held.pop();
            if result.is_err() { self.held.dropped += 1; }
            if result == Err(Fault::Gone) { return true; }
        }
        false
    }

    /// Whether a frame the radio received goes to the stack: joined, and an Ethernet frame's length.
    pub fn deliver(&self, frame: &[u8]) -> bool { self.state == State::Joined && (ETHERNET_MIN..=ETHERNET_MAX).contains(&frame.len()) }
}
