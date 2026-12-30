//! The station (550-NET-0017): scanning, Open System authentication, association, the WPA2-PSK handshakes through
//! `wpa`, and data frames to and from Ethernet. It does no I/O: each call says what the radio is to do (`Out`) with the
//! frame to send in `tx`, and hands a received Ethernet frame back in `rx`.
use crate::frame::{self, Header, Mac, ASSOCIATION_RESPONSE, AUTHENTICATION, BEACON, DEAUTHENTICATION, DISASSOCIATION, ETHERTYPE_EAPOL,
                   FROM_DS, PROBE_RESPONSE, PROTECTED, TO_DS, TYPE_DATA, TYPE_MANAGEMENT};
use crate::scan::{self, Bss, List, Names, Security};
use crate::Error;
use wpa::ccmp::{self, Replay};
use wpa::eapol::Gtk;
use wpa::handshake::{Pairwise, Supplicant, REPLY_MAX};

pub const FRAME_MAX: usize = 2346;
pub const ETHERNET_MAX: usize = 1514;
/// How long a channel is listened to in a scan: with a probe request where the station may send, without elsewhere.
pub const DWELL_ACTIVE_MS: u64 = 100;
pub const DWELL_PASSIVE_MS: u64 = 150;
/// The pause between two probe requests on a channel; each has DWELL_ACTIVE_MS for its answers (550-NET-0125).
pub const PROBE_GAP_MS: u64 = 10;
/// Authentication and association: tries, each waited for this long.
pub const TRIES: u8 = 3;
pub const ANSWER_MS: u64 = 300;
/// The handshake must end this long after association.
pub const HANDSHAKE_MS: u64 = 4000;
/// A joined network not heard from for this long is lost.
pub const SILENCE_MS: u64 = 10_000;
/// A lost network is joined again after this long.
pub const REJOIN_MS: u64 = 3000;
/// How long a rejoin on a listen-only channel waits for the network's beacon before it sends anything (550-NET-0090).
pub const BEACON_WAIT_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Off, Scanning, Joining, Joined, Failed }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason { None, WrongPassphrase, NoAnswer, Refused, NotFound, Unsupported, Lost }

/// What the radio is to do after a call, in this order: send `leave` on the channel it is on, tune, filter, send
/// `tx[..len]` at `rate` (500 kb/s units); and whether `rx` holds a received Ethernet frame of that length.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Out { pub leave: Option<Leave>, pub channel: Option<u8>, pub filter: Option<Filter>, pub send: Option<(usize, u8)>, pub deliver: Option<usize> }

/// The length of a deauthentication: the management header and the reason.
pub const LEAVE_LEN: usize = 26;

/// The deauthentication of a network the station left, at `rate`: sent before the tune that may follow, so the access
/// point hears it on its own channel (550-NET-0102).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leave { pub frame: [u8; LEAVE_LEN], pub rate: u8 }

/// The radio's receive filter: every beacon (a scan), and the frames of `bssid` (zero: none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter { pub all_beacons: bool, pub bssid: Mac }

/// What the station may send on a channel (550-NET-0035).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allowed {
    /// Probe requests, and joining an access point there.
    Send,
    /// Nothing but joining an access point heard there (NO-IR, DFS): no probe request.
    Listen,
    /// Nothing: no country is applied, so the station listens and joins nothing.
    Nothing,
}

// Before a country is known (a station built without the catalogue, 550-NET-0035 stage A): probe requests on 1 to 11,
// which every regulatory domain allows; elsewhere it only listens, and sends only to an access point it heard there.
fn unrestricted(channel: u8) -> Allowed { if (1..=11).contains(&channel) { Allowed::Send } else { Allowed::Listen } }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step { Authenticating, Associating, Handshake }

#[derive(Clone, Copy)]
struct Join { bss: Bss, secret: Option<Secret>, step: Step, tries: u8, deadline: u64, answered: bool }

/// The key of a WPA2-PSK network (550-NET-0024): a PMK the station holds, or one a key service keeps, which answers
/// each handshake's keys through the `Pairwise` the caller passes to `receive`.
#[derive(Clone, Copy)]
pub enum Secret { Pmk([u8; 32]), Kept }

struct Keys { tk: [u8; 16], pn: u64, replay: Replay, groups: [Option<(Gtk, Replay)>; 4] }

pub struct Station {
    own: Mac,
    channels: [u8; 64],
    allowed: [Allowed; 64],
    channel_count: usize,
    state: State,
    reason: Reason,
    list: List,
    scanning: Option<(usize, u64)>,
    // The networks this scan asks for by name, how many of them it has on this channel, and when the next one is due.
    names: Names,
    named: usize,
    name_at: u64,
    join: Option<Join>,
    supplicant: Option<Supplicant>,
    keys: Option<Keys>,
    heard: u64,
    rejoin: Option<u64>,
    this_link_only: bool,
    wipe: fn(&mut [u8]),
    // A rejoin on a listen-only channel, until when it waits for the network's beacon: nothing is sent there before it.
    beacon_wait: Option<u64>,
    sequence: u16,
    // Whether the radio receives and sends OFDM on 2.4 GHz (802.11g); without it the station is 802.11b there.
    ofdm: bool,
    rates: [u8; 12],
    rate_count: usize,
    rate: usize,
    // Rate control (550-NET-0091): each rate's tries and acknowledgements this window and their average; the rate the
    // last unicast data frame went at; the frames since the window began, and in all.
    stats: [RateStat; 12],
    sent_at: usize,
    window: u16,
    frames: u16,
}

// One rate's tries and acknowledgements this window, and the success of one try averaged over windows (in 1/256).
#[derive(Clone, Copy, Default)]
struct RateStat { tries: u16, acked: u16, success: Option<u16> }

/// Unicast data frames between two choices of the rate (550-NET-0091).
pub const RATE_WINDOW: u16 = 20;
/// Every this many frames one goes at a neighbour of the rate, faster and slower in turn, to keep both measured.
pub const SAMPLE_EVERY: u16 = 8;
// A rate's tries join its average once there are this many; fewer wait for the next window.
const MIN_TRIES: u16 = 4;
// The time of a try beside its data (preamble, SIFS, the acknowledgement, a backoff), and what a failed try costs more:
// the radio tries its RTS up to its own limit before it gives a frame back (213-DRV-0032's runs, 2026-11-21).
const OVERHEAD_US: u32 = 200;
const FAILED_TRY_US: u32 = 1000;

/// The airtime of a delivered 1500-byte frame at `rate` (500 kb/s units) whose tries succeed `success`/256 of the time.
pub fn airtime_us(rate: u8, success: u16) -> u32 {
    24_000 / rate.max(1) as u32 + OVERHEAD_US + (256 - success.min(256) as u32) * FAILED_TRY_US / success.max(1) as u32
}

impl Drop for Station {
    fn drop(&mut self) { self.clear_pmk(); }
}

impl Station {
    /// A station with address `own` on a radio that can use `channels`, and OFDM on 2.4 GHz when `ofdm` (5 GHz is OFDM
    /// alone): it offers, and sends at, only the rates the radio has. Until `restrict` it probes on 1 to 11 alone.
    pub fn new(own: Mac, channels: &[u8], ofdm: bool) -> Self {
        let mut list = [0u8; 64];
        let count = channels.len().min(64);
        list[..count].copy_from_slice(&channels[..count]);
        Station { own, channels: list, allowed: list.map(unrestricted), channel_count: count, state: State::Off, reason: Reason::None, list: List::default(), scanning: None, names: Names::default(), named: 0, name_at: 0,
                  join: None, supplicant: None, keys: None, heard: 0, rejoin: None, this_link_only: false, wipe: |bytes| bytes.fill(0), beacon_wait: None, sequence: 0, ofdm, rates: [0; 12], rate_count: 0, rate: 0,
                  stats: [RateStat::default(); 12], sent_at: 0, window: 0, frames: 0 }
    }

    /// Puts the station under a country's rules (550-NET-0035): `channels` are the only ones it uses from now on, each
    /// with what it may send there. Nothing chosen under the rules before stays: it leaves the network, ends a scan and
    /// drops the networks it heard.
    pub fn restrict(&mut self, channels: &[(u8, Allowed)], out: &mut Out) {
        self.leave(out);
        self.list.clear();
        out.filter = Some(Filter { all_beacons: false, bssid: [0; 6] });
        let count = channels.len().min(64);
        for (i, &(channel, allowed)) in channels[..count].iter().enumerate() { (self.channels[i], self.allowed[i]) = (channel, allowed); }
        self.channel_count = count;
    }

    /// The first country after a scan that only listened (550-NET-0035): the channels' allowances change, and the
    /// networks heard stay, as nothing was sent under the rules before. Only from listening to a country: any other
    /// change goes through `restrict`. A network heard on a channel the country bars is still not joined.
    pub fn relax(&mut self, channels: &[(u8, Allowed)]) {
        let count = channels.len().min(64);
        for (i, &(channel, allowed)) in channels[..count].iter().enumerate() { (self.channels[i], self.allowed[i]) = (channel, allowed); }
        self.channel_count = count;
    }

    // What the station may send on `channel`.
    fn allowed_on(&self, channel: u8) -> Allowed {
        self.channels[..self.channel_count].iter().zip(&self.allowed).find(|(&c, _)| c == channel).map_or(Allowed::Nothing, |(_, &a)| a)
    }

    // Whether the station may join an access point on `channel`.
    fn may_join(&self, channel: u8) -> bool {
        self.channels[..self.channel_count].iter().zip(&self.allowed).any(|(&c, &a)| c == channel && a != Allowed::Nothing)
    }

    pub fn state(&self) -> State { self.state }
    pub fn reason(&self) -> Reason { self.reason }
    pub fn networks(&self) -> &List { &self.list }
    /// The caller supplies a non-elidable wipe without unsafe code in this crate.
    pub fn wipe_with(&mut self, wipe: fn(&mut [u8])) { self.wipe = wipe; }

    /// Confirmation needs the pairwise key and a group key for this link.
    pub fn both_keys(&self) -> bool { self.keys.as_ref().is_some_and(|k| k.groups.iter().any(Option::is_some)) }

    /// The network joined or being joined.
    pub fn network(&self) -> Option<&Bss> { self.join.as_ref().map(|j| &j.bss) }

    fn next_sequence(&mut self) -> u16 { self.sequence = (self.sequence + 1) & 0x0FFF; self.sequence }

    // The lowest basic rate of the band, for management frames.
    fn basic_rate(channel: u8) -> u8 { if channel <= 14 { 2 } else { 12 } }

    // A unicast frame's duration: SIFS and an acknowledgement at the lowest rate of its modulation.
    fn duration(rate: u8) -> u16 { if rate <= 22 { 314 } else { 44 } }

    /// Starts a scan of every channel (not while joining or joined: the list then follows the network's channel).
    pub fn scan(&mut self, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> { self.scan_for(Names::default(), now, out, tx) }

    /// A scan that asks for `names` too, each in a probe request of its own, sent in clear, on the channels where the
    /// station may send: a hidden network answers nothing else (550-NET-0125).
    pub fn scan_for(&mut self, names: Names, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        if matches!(self.state, State::Joined | State::Joining | State::Scanning) { return Err(Error::Busy); }
        if self.channel_count == 0 { return Err(Error::NoDevice); }
        self.list.clear();
        self.names = names;
        self.state = State::Scanning;
        out.filter = Some(Filter { all_beacons: true, bssid: [0; 6] });
        self.scan_channel(0, now, out, tx)
    }

    fn scan_channel(&mut self, index: usize, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        let channel = self.channels[index];
        out.channel = Some(channel);
        let active = self.allowed[index] == Allowed::Send;
        if active {
            let sequence = self.next_sequence();
            let len = frame::probe_request(tx, &self.own, &[], channel, self.ofdm, sequence)?;
            out.send = Some((len, Self::basic_rate(channel)));
        }
        self.scanning = Some((index, now + if active { DWELL_ACTIVE_MS } else { DWELL_PASSIVE_MS }));
        (self.named, self.name_at) = (if active { 0 } else { self.names.len() }, now + PROBE_GAP_MS);
        Ok(())
    }

    // The scan's next probe request by name on its channel, once due; its answers have a whole dwell.
    fn name_due(&mut self, index: usize, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<bool, Error> {
        let names = self.names;
        let Some(name) = names.get(self.named).filter(|_| now >= self.name_at) else { return Ok(false) };
        let channel = self.channels[index];
        let sequence = self.next_sequence();
        let len = frame::probe_request(tx, &self.own, name, channel, self.ofdm, sequence)?;
        out.send = Some((len, Self::basic_rate(channel)));
        (self.named, self.name_at) = (self.named + 1, now + PROBE_GAP_MS);
        self.scanning = Some((index, now + DWELL_ACTIVE_MS));
        Ok(true)
    }

    /// Starts joining the strongest access point of `ssid` from the last scan whose security fits `secret`: with a key,
    /// a WPA2 one alone; with none, an open one alone (801-NET-0084), so an open one of the same name is never taken
    /// for a WPA2 network. A WPA2 network heard and no key is `Invalid`.
    pub fn join(&mut self, ssid: &[u8], secret: Option<Secret>, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        self.join_avoiding(ssid, secret, &[], now, out, tx)
    }

    /// As `join`, but another access point of the network before any in `avoid`, one of those only when it has no other
    /// (550-NET-0097: one the radio refused, or that never answered).
    pub fn join_avoiding(&mut self, ssid: &[u8], secret: Option<Secret>, avoid: &[Mac], now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        if self.state == State::Scanning { return Err(Error::Busy); }
        let named = self.list.iter().any(|b| b.ssid() == ssid);
        let security = if secret.is_some() { Security::Wpa2 } else { Security::Open };
        let Some(bss) = self.list.best_avoiding(ssid, security, avoid).copied() else {
            if secret.is_none() && self.list.best_of(ssid, Security::Wpa2).is_some() { return Err(Error::Invalid); }
            let (reason, error) = if named { (Reason::Unsupported, Error::Unsupported) } else { (Reason::NotFound, Error::NotFound) };
            self.fail(reason);
            return Err(error);
        };
        // No country applied, or one whose rules leave the station nothing to send there (550-NET-0035).
        if !self.may_join(bss.channel) { self.fail(Reason::Unsupported); return Err(Error::Unsupported); }
        if matches!(self.state, State::Joined | State::Joining) { self.leave(out); }
        self.start(bss, secret, now, out, tx)
    }

    fn start(&mut self, bss: Bss, secret: Option<Secret>, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        self.supplicant = None;
        self.keys = None;
        self.rejoin = None;
        self.beacon_wait = None;
        self.state = State::Joining;
        out.channel = Some(bss.channel);
        out.filter = Some(Filter { all_beacons: false, bssid: bss.bssid });
        self.join = Some(Join { bss, secret: secret.filter(|_| bss.security == Security::Wpa2), step: Step::Authenticating, tries: 0,
                                deadline: 0, answered: false });
        self.retry(now, out, tx)
    }

    // Sends the frame of the current step again, or gives up after TRIES.
    fn retry(&mut self, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        let Some(join) = self.join else { return Ok(()) };
        if join.step == Step::Handshake { return Ok(()); }
        if join.tries >= TRIES { self.fail(Reason::NoAnswer); return Ok(()); }
        let sequence = self.next_sequence();
        let (bss, rate) = (join.bss, Self::basic_rate(join.bss.channel));
        let len = if join.step == Step::Authenticating {
            frame::authentication(tx, &self.own, &bss.bssid, sequence, Self::duration(rate))?
        } else {
            let rsne = scan::own_rsne();
            // Short slot time is 802.11g's: an 802.11b station does not claim it.
            let slot = if self.ofdm || bss.channel > 14 { frame::CAPABILITY_SHORT_SLOT } else { 0 };
            let capability = frame::CAPABILITY_ESS | (bss.capability & (frame::CAPABILITY_PRIVACY | frame::CAPABILITY_SHORT_PREAMBLE | slot));
            frame::association_request(tx, &self.own, &bss.bssid, capability, bss.ssid(), bss.channel, self.ofdm,
                                       (bss.security == Security::Wpa2).then_some(&rsne[..]), sequence, Self::duration(rate))?
        };
        if let Some(j) = self.join.as_mut() { j.tries += 1; j.deadline = now + ANSWER_MS; }
        out.send = Some((len, rate));
        Ok(())
    }

    // Retire the join's PMK when the key service takes it, or at the end of this link if it refuses.
    pub fn remembered(&mut self, kept: bool) {
        if kept { self.clear_pmk(); } else { self.this_link_only = true; }
    }

    // A dead radio cannot receive a leave. Drop an in-flight or link-only PMK locally.
    pub fn radio_lost(&mut self) {
        if self.state == State::Joining || self.this_link_only { self.fail(Reason::NoAnswer); }
    }

    fn clear_pmk(&mut self) {
        self.this_link_only = false;
        if let Some(join) = self.join.as_mut() {
            if let Some(Secret::Pmk(pmk)) = &mut join.secret {
                (self.wipe)(pmk);
                join.secret = Some(Secret::Kept);
            }
        }
    }

    fn fail(&mut self, reason: Reason) {
        self.clear_pmk();
        self.state = State::Failed;
        self.reason = reason;
        self.supplicant = None;
        self.keys = None;
        self.scanning = None;
        self.rejoin = None;
        self.beacon_wait = None;
    }

    /// Leaves the network (deauthentication, reason 3, in `out.leave`) and forgets its keys; nothing is sent while a
    /// rejoin still waits for the network's beacon on a listen-only channel.
    pub fn leave(&mut self, out: &mut Out) {
        if let (Some(join), State::Joined | State::Joining, None) = (self.join, self.state, self.beacon_wait) {
            let sequence = self.next_sequence();
            let mut frame = [0u8; LEAVE_LEN];
            if let Ok(LEAVE_LEN) = frame::deauthentication(&mut frame, &self.own, &join.bss.bssid, 3, sequence) {
                out.leave = Some(Leave { frame, rate: Self::basic_rate(join.bss.channel) });
            }
        }
        self.fail(Reason::None);
        self.join = None;
        self.state = State::Off;
    }

    /// The radio's driver ended, or it answered nothing for long (100005-NET-0131): nothing the station sends or hears
    /// comes through, so it withdraws the link, a join or a scan without a word to the network and forgets the keys. The
    /// state it withdrew, if any.
    pub fn gone(&mut self) -> Option<State> {
        let was = self.state;
        let reason = match was { State::Joined | State::Joining => Reason::Lost, State::Scanning => Reason::NoAnswer, State::Off | State::Failed => return None };
        // The failure first, then the join: the shared failure path may retire what the join holds.
        self.fail(reason);
        self.join = None;
        Some(was)
    }

    /// Timers: the next channel of a scan, an unanswered step, a silent network, a rejoin.
    pub fn tick(&mut self, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        if let Some((index, until)) = self.scanning {
            if self.name_due(index, now, out, tx)? || now < until { return Ok(()); }
            if index + 1 < self.channel_count { return self.scan_channel(index + 1, now, out, tx); }
            self.scanning = None;
            self.state = if self.reason == Reason::None { State::Off } else { State::Failed };
            out.filter = Some(Filter { all_beacons: false, bssid: [0; 6] });
            return Ok(());
        }
        if let Some(until) = self.beacon_wait {
            // No beacon: the network may have left the channel (radar, a channel switch), so nothing is sent there.
            if now >= until { self.beacon_wait = None; self.fail(Reason::Lost); }
            return Ok(());
        }
        if let Some(at) = self.rejoin {
            if now < at { return Ok(()); }
            let Some(join) = self.join else { self.rejoin = None; return Ok(()) };
            // On a listen-only channel (radar rules, NO-IR) the station first hears the network's beacon there.
            if self.allowed_on(join.bss.channel) == Allowed::Listen {
                self.rejoin = None;
                self.beacon_wait = Some(now + BEACON_WAIT_MS);
                out.channel = Some(join.bss.channel);
                out.filter = Some(Filter { all_beacons: false, bssid: join.bss.bssid });
                return Ok(());
            }
            let reason = self.reason;
            self.start(join.bss, join.secret, now, out, tx)?;
            self.reason = reason;
            return Ok(());
        }
        let Some(join) = self.join else { return Ok(()) };
        match self.state {
            State::Joining if now >= join.deadline && join.step == Step::Handshake => {
                let reason = if join.answered { Reason::WrongPassphrase } else { Reason::NoAnswer };
                self.leave(out);
                self.fail(reason);
                Ok(())
            }
            State::Joining if now >= join.deadline => self.retry(now, out, tx),
            State::Joined if now >= self.heard + SILENCE_MS => { self.lost(now); Ok(()) }
            _ => Ok(()),
        }
    }

    // The network went away: its keys are dropped, and it is joined again after a while.
    fn lost(&mut self, now: u64) {
        if self.this_link_only { return self.fail(Reason::Lost); }
        self.state = State::Joining;
        self.reason = Reason::Lost;
        self.supplicant = None;
        self.keys = None;
        self.rejoin = Some(now + REJOIN_MS);
    }

    /// Takes a received frame (FCS already checked), heard on `channel` with `weakness` (minus dBm). `random` is fresh
    /// for a new SNonce; `kept` answers the handshake's keys of a network joined with `Secret::Kept`. A data frame for
    /// the system comes back in `rx` (`out.deliver`).
    pub fn receive(&mut self, frame: &[u8], channel: u8, weakness: u8, now: u64, random: &[u8; 32], kept: &mut dyn Pairwise, out: &mut Out,
                   tx: &mut [u8], rx: &mut [u8]) -> Result<(), Error> {
        let h = frame::header(frame)?;
        if h.kind == TYPE_MANAGEMENT && (h.subtype == BEACON || h.subtype == PROBE_RESPONSE) {
            if let Some(mut bss) = scan::describe(frame, &h, channel, weakness, now) {
                let ours = self.join.filter(|j| j.bss.bssid == bss.bssid);
                // A hidden network's beacon names nothing: the network joined keeps the name it was joined by (550-NET-0125).
                if let Some(join) = ours.filter(|_| bss.ssid_len == 0) { bss.name_from(&join.bss); }
                if ours.is_some() { self.heard = now; }
                self.list.insert(bss);
                // The beacon a rejoin on a listen-only channel waited for, heard on that channel: the join starts.
                if let Some(join) = ours.filter(|j| self.beacon_wait.is_some() && h.subtype == BEACON && j.bss.channel == channel) {
                    self.beacon_wait = None;
                    let reason = self.reason;
                    self.start(bss, join.secret, now, out, tx)?;
                    self.reason = reason;
                }
            }
            return Ok(());
        }
        let Some(join) = self.join else { return Err(Error::Unexpected) };
        if h.a2 != join.bss.bssid || (h.a1 != self.own && !(h.kind == TYPE_DATA && frame::group(&h.a1))) { return Err(Error::Unexpected); }
        self.heard = now;
        if h.kind == TYPE_MANAGEMENT { self.management(frame, &h, join, now, out, tx) } else { self.data(frame, &h, random, kept, out, tx, rx) }
    }

    fn management(&mut self, frame: &[u8], h: &Header, join: Join, now: u64, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        let body = &frame[h.len..];
        let field = |at: usize| body.get(at..at + 2).map(|f| u16::from_le_bytes([f[0], f[1]])).ok_or(Error::Malformed);
        match h.subtype {
            AUTHENTICATION if self.state == State::Joining && join.step == Step::Authenticating => {
                if field(0)? != 0 || field(2)? != 2 { return Err(Error::Unexpected); }
                if field(4)? != 0 { self.fail(Reason::Refused); return Ok(()); }
                if let Some(j) = self.join.as_mut() { j.step = Step::Associating; j.tries = 0; }
                self.retry(now, out, tx)
            }
            ASSOCIATION_RESPONSE if self.state == State::Joining && join.step == Step::Associating => {
                match field(2)? {
                    0 => {}
                    frame::STATUS_BASIC_RATES => { self.fail(Reason::Unsupported); return Ok(()); }
                    _ => { self.fail(Reason::Refused); return Ok(()); }
                }
                self.take_rates(&body[6..]);
                match join.secret {
                    None => { self.state = State::Joined; self.reason = Reason::None; }
                    Some(_) => {
                        let rsne = scan::own_rsne();
                        let theirs = join.bss.rsne().ok_or(Error::Malformed)?;
                        self.supplicant = Some(Supplicant::new(self.own, join.bss.bssid, &rsne, theirs).map_err(|_| Error::Malformed)?);
                        if let Some(j) = self.join.as_mut() { j.step = Step::Handshake; j.deadline = now + HANDSHAKE_MS; }
                    }
                }
                Ok(())
            }
            DEAUTHENTICATION | DISASSOCIATION => {
                match self.state {
                    State::Joining if join.step == Step::Handshake && join.answered => self.fail(Reason::WrongPassphrase),
                    State::Joining if self.rejoin.is_none() => self.fail(Reason::Refused),
                    State::Joined => self.lost(now),
                    _ => {}
                }
                Ok(())
            }
            _ => Err(Error::Unexpected),
        }
    }

    // The data rates both sides support, fastest first, from the association response's rate elements.
    fn take_rates(&mut self, elements: &[u8]) {
        let channel = self.join.map_or(1, |j| j.bss.channel);
        let mut theirs = [0u8; 16];
        let mut n = 0;
        for (id, body) in frame::Elements::new(elements) {
            if id == frame::RATES || id == frame::EXTENDED_RATES {
                for &rate in body { if n < theirs.len() { theirs[n] = rate & 0x7F; n += 1; } }
            }
        }
        let (ours, extended) = frame::rates(channel, self.ofdm);
        self.rate_count = 0;
        for rate in ours.iter().chain(extended.iter()).map(|r| r & 0x7F) {
            if theirs[..n].contains(&rate) && self.rate_count < self.rates.len() { self.rates[self.rate_count] = rate; self.rate_count += 1; }
        }
        self.rates[..self.rate_count].sort_unstable_by(|a, b| b.cmp(a));
        if self.rate_count == 0 { self.rates[0] = Self::basic_rate(channel); self.rate_count = 1; }
        // Start at 24 Mb/s or the fastest below it, nothing measured.
        self.rate = self.rates[..self.rate_count].iter().position(|&r| r <= 48).unwrap_or(self.rate_count - 1);
        (self.stats, self.sent_at, self.window, self.frames) = ([RateStat::default(); 12], self.rate, 0, 0);
    }

    /// The rate for data frames now, in 500 kb/s units.
    pub fn data_rate(&self) -> u8 { if self.rate_count == 0 { 2 } else { self.rates[self.rate] } }

    // The rate of the next unicast data frame: the chosen one, or every SAMPLE_EVERY frames a neighbour of it.
    fn pick_rate(&mut self) -> u8 {
        if self.rate_count == 0 { return 2; }
        self.frames = self.frames.wrapping_add(1);
        let mut at = self.rate;
        if self.frames % SAMPLE_EVERY == 0 && self.rate_count > 1 {
            let faster = (self.frames / SAMPLE_EVERY) % 2 == 0 && self.rate > 0;
            at = if faster { self.rate - 1 } else if self.rate + 1 < self.rate_count { self.rate + 1 } else { self.rate - 1 };
        }
        self.sent_at = at;
        self.rates[at]
    }

    /// What became of a unicast data frame sent at `rate` (801-NET-0095): as `sent`, for a frame the radio held back
    /// while busy and that went later, when other frames may have had other rates meanwhile.
    pub fn sent_rate(&mut self, rate: u8, acked: bool, attempts: u8) {
        if let Some(at) = self.rates[..self.rate_count].iter().position(|&r| r == rate) { self.sent_at = at; }
        self.sent(acked, attempts);
    }

    /// What became of the last unicast data frame: acknowledged or not, after `attempts` tries (550-NET-0091). A frame
    /// no try delivered steps the rate down at once. Every RATE_WINDOW frames each rate's success per try joins its
    /// average, and the rate whose delivered frame takes the least airtime is chosen.
    pub fn sent(&mut self, acked: bool, attempts: u8) {
        if self.rate_count == 0 { return; }
        let at = self.sent_at.min(self.rate_count - 1);
        let s = &mut self.stats[at];
        s.tries = s.tries.saturating_add(attempts.max(1) as u16);
        s.acked = s.acked.saturating_add(acked as u16);
        if !acked && at == self.rate && self.rate + 1 < self.rate_count { self.rate += 1; }
        self.window += 1;
        if self.window < RATE_WINDOW { return; }
        self.window = 0;
        for s in &mut self.stats[..self.rate_count] {
            if s.tries < MIN_TRIES { continue; }
            let now = (s.acked as u32 * 256 / s.tries as u32) as u16;
            s.success = Some(s.success.map_or(now, |was| ((was as u32 + now as u32) / 2) as u16));
            (s.tries, s.acked) = (0, 0);
        }
        // Rates whose tries nearly never succeed are not chosen; another rate only when it saves a sixteenth or more.
        let airtime = |i: usize| self.stats[i].success.filter(|&p| p >= 13).map(|p| airtime_us(self.rates[i], p));
        let Some((best, time)) = (0..self.rate_count).filter_map(|i| airtime(i).map(|t| (i, t))).min_by_key(|&(_, t)| t) else { return };
        if airtime(self.rate).is_none_or(|now| time + now / 16 < now) { self.rate = best; }
    }

    fn data(&mut self, frame: &[u8], h: &Header, random: &[u8; 32], kept: &mut dyn Pairwise, out: &mut Out, tx: &mut [u8], rx: &mut [u8]) -> Result<(), Error> {
        // Only frames from the distribution system, with a body (not null frames), and not the station's own group frames
        // that the access point sends back.
        if h.flags & (TO_DS | FROM_DS) != FROM_DS || h.subtype & 4 != 0 || h.a3 == self.own { return Ok(()); }
        let protected = h.flags & PROTECTED != 0;
        let mut plain = [0u8; FRAME_MAX];
        let (len, ethertype) = if protected {
            let keys = self.keys.as_mut().ok_or(Error::Unexpected)?;
            let tid = ccmp::tid(frame).map_err(|_| Error::Malformed)?;
            let (key, replay) = if frame::group(&h.a1) {
                let (id, _) = ccmp::peek(frame).map_err(|_| Error::Malformed)?;
                let (gtk, replay) = keys.groups[id as usize].as_mut().ok_or(Error::Unexpected)?;
                (gtk.key, replay)
            } else {
                (keys.tk, &mut keys.replay)
            };
            let (n, pn) = ccmp::decrypt(&key, frame, &mut plain).map_err(|_| Error::Integrity)?;
            replay.accept(tid, pn).map_err(|_| Error::Replay)?;
            let inner = frame::header(&plain[..n])?;
            frame::to_ethernet(&plain[..n], &inner, rx)?
        } else {
            frame::to_ethernet(frame, h, rx)?
        };
        if ethertype == ETHERTYPE_EAPOL {
            // Once the keys are installed, handshake frames come under them: one in the clear is a forgery.
            if self.keys.is_some() && !protected { return Err(Error::Unexpected); }
            let mut key = [0u8; ETHERNET_MAX];
            key[..len - 14].copy_from_slice(&rx[14..len]);
            return self.eapol(&key[..len - 14], random, kept, out, tx);
        }
        // A protected network passes nothing in the clear, and nothing before its keys.
        let open = self.join.is_some_and(|j| j.secret.is_none());
        if self.state != State::Joined || (!open && !protected) { return Ok(()); }
        out.deliver = Some(len);
        Ok(())
    }

    fn eapol(&mut self, key: &[u8], random: &[u8; 32], kept: &mut dyn Pairwise, out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        let supplicant = self.supplicant.as_mut().ok_or(Error::Unexpected)?;
        let mut reply = [0u8; REPLY_MAX];
        let keys: &mut dyn Pairwise = match self.join.as_mut().and_then(|j| j.secret.as_mut()) {
            Some(Secret::Pmk(pmk)) => pmk,
            _ => kept,
        };
        let step = match supplicant.receive(key, random, keys, &mut reply) {
            Ok(step) => step,
            // The key service gave no keys (it no longer keeps the network, or its budget is spent): the join ends.
            Err(wpa::Error::NoKey) => { self.leave(out); self.fail(Reason::Refused); return Err(Error::NoKey); }
            Err(wpa::Error::Downgrade) => { self.leave(out); self.fail(Reason::Refused); return Err(Error::Downgrade); }
            Err(wpa::Error::Replay) => return Err(Error::Replay),
            Err(wpa::Error::Mic) => return Err(Error::Integrity),
            Err(_) => return Err(Error::Malformed),
        };
        if let Some(j) = self.join.as_mut() { j.answered = true; }
        let bssid = self.join.ok_or(Error::Unexpected)?.bss.bssid;
        // The answer goes out under the keys installed before this message: message 4 of the first handshake in the
        // clear, a group answer or a rekey's message 4 under the TK in use.
        self.send_frame(&bssid, ETHERTYPE_EAPOL, &reply[..step.reply], out, tx)?;
        if let Some(tk) = step.pairwise {
            let groups = self.keys.take().map_or([None; 4], |k| k.groups);
            self.keys = Some(Keys { tk, pn: 0, replay: Replay::default(), groups });
        }
        if let (Some((gtk, rsc)), Some(keys)) = (step.group, self.keys.as_mut()) {
            let start = u64::from_le_bytes([rsc[0], rsc[1], rsc[2], rsc[3], rsc[4], rsc[5], 0, 0]);
            keys.groups[gtk.id as usize] = Some((gtk, Replay::starting(start)));
        }
        if step.pairwise.is_some() && self.state == State::Joining {
            self.state = State::Joined;
            self.reason = Reason::None;
        }
        Ok(())
    }

    // A data frame to `destination` through the access point, protected once the keys are installed.
    fn send_frame(&mut self, destination: &Mac, ethertype: u16, payload: &[u8], out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        let bssid = self.join.ok_or(Error::Unexpected)?.bss.bssid;
        let rate = if frame::group(destination) { self.data_rate() } else { self.pick_rate() };
        let duration = if frame::group(destination) { 0 } else { Self::duration(rate) };
        let sequence = self.next_sequence();
        let len = match self.keys.as_mut() {
            None => frame::data(tx, &self.own, &bssid, destination, ethertype, payload, sequence, duration)?,
            Some(keys) => {
                let mut plain = [0u8; FRAME_MAX];
                let len = frame::data(&mut plain, &self.own, &bssid, destination, ethertype, payload, sequence, duration)?;
                keys.pn += 1;
                ccmp::encrypt(&keys.tk, 0, keys.pn, &plain[..len], tx).map_err(|_| Error::Space)?
            }
        };
        out.send = Some((len, rate));
        Ok(())
    }

    /// Sends an Ethernet frame from the system (destination, source, type, payload) once joined.
    pub fn send(&mut self, ethernet: &[u8], out: &mut Out, tx: &mut [u8]) -> Result<(), Error> {
        if self.state != State::Joined { return Err(Error::NoDevice); }
        if ethernet.len() < 14 || ethernet.len() > ETHERNET_MAX || ethernet[6..12] != self.own { return Err(Error::Invalid); }
        let mut destination = [0u8; 6];
        destination.copy_from_slice(&ethernet[..6]);
        self.send_frame(&destination, u16::from_be_bytes([ethernet[12], ethernet[13]]), &ethernet[14..], out, tx)
    }
}
