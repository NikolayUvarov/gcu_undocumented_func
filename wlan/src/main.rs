#![no_std]
#![no_main]
// The 802.11 station (550-NET-0018): drives `dot11` over a radio's idl/wlanhw.wit client (slot 2) and serves its own
// endpoint, idl/net.wit to the network stack (a client without BADGE_WIFI) and idl/wifi.wit to clients with BADGE_WIFI.
// It holds the radio and nothing else that can act (MC-2.3); a passphrase becomes a PMK at once and is not kept. A
// network to remember goes to `keystore` (slot 3, BADGE_KEY_STATION, 550-NET-0024), which keeps its PMK and answers
// each handshake's keys: the station holds no PMK of a remembered network (MC-11.9). The country (wifi.wit 1.2,
// 550-NET-0035 stage B) comes from the regulatory catalogue (`regdb`): the one the user chose and `keystore` keeps;
// with none, the first scan sends nothing and the station runs under the country the access points announce, or `00`
// (the maintainer's decision of 2026-11-04: it must work, not go quiet). The radio is given the country's limits.
// At start and after a network is lost it joins a remembered one heard by itself, trying again and logging each try,
// until `wifi leave` (550-NET-0041): a boot service, so every release through the link brings it. A network a client
// joined that `keystore` does not keep is held here, its PMK too, and joined again the same way, after a loss or a
// radio's restart, until `wifi leave` (801-NET-0084). A key joins a WPA2 access point alone, never an open one.
// With the argument word `fullmac` (100004-NET-0103) the radio's client in slot 2 is a FullMAC radio's, idl/wlanfm.wit:
// its firmware scans, joins and makes the handshake (fullmac.rs), under the same policy, country and interfaces; a
// remembered network's PMK then comes from `keystore` just before each join (keystore.wit 1.9) and is not kept here.
use dot11::catalogue::{self, Source};
use dot11::scan::{Bss, Security};
use dot11::station::{Allowed, Out, Reason, Secret, State, Station, ETHERNET_MAX, FRAME_MAX};
use mind::abi::BootInfo;
use mind::deadline::Deadline;
use mind::held_wait::HeldWaits;
use mind::idl::codec::{List, Text};
use mind::idl::{keystore, net, wifi, wire, wlanfm, wlanhw};
use mind::ipc::Endpoint;
use mind::mem::Mapping;
use mind::netring::{self, Ring};
use mind::network::{BADGE_COUNTERS, BADGE_WIFI, BADGE_WIFI_CHANGE, BADGE_WIFI_LOOP};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
mod auto;
mod fullmac;
mod service_turn;
mod remember;
mod ring;
mod seen;
use remember::Held;

extern crate alloc;
use alloc::boxed::Box;
use alloc::vec::Vec;

const RADIO: Endpoint = Endpoint(2);
const KEYSTORE: Endpoint = Endpoint(3);
const RECEIVED_CAP: usize = 9;
const POLL_MS: u32 = 10;
// While frames went or came within BUSY_MS, the loop waits BUSY_POLL_MS for a client: the 10 ms is for an idle station (801-NET-0094).
const BUSY_MS: u64 = 50;
const BUSY_POLL_MS: u32 = 1;
// Radio frames a `receive` with an empty queue takes first, until one is for the stack (801-NET-0094).
const RECEIVE_FIRST: usize = 4;
// Frames the radio answered busy, and those behind them, kept in order and offered again (801-NET-0095): at most
// HELD_FRAMES, each for HOLD_MS, then dropped without a word to the rate, as no try was made on the air.
use fullmac::{HELD_FRAMES, HOLD_MS};
// A FullMAC radio's events taken in one turn, at most.
const EVENTS: usize = 8;

// `dropped`: frames held past HOLD_MS or past HELD_FRAMES; `said`: how many of them the log named, at most once a minute.
struct Backlog { frames: Vec<u8>, slots: [(usize, u8, bool, u64); HELD_FRAMES], head: usize, count: usize, dropped: u64, said: u64, said_ms: u64 }
impl Backlog {
    fn push(&mut self, frame: &[u8], rate: u8, unicast: bool, now: u64) {
        if self.count == HELD_FRAMES { self.dropped += 1; return; }
        let at = (self.head + self.count) % HELD_FRAMES;
        self.frames[at * FRAME_MAX..at * FRAME_MAX + frame.len()].copy_from_slice(frame);
        self.slots[at] = (frame.len(), rate, unicast, now);
        self.count += 1;
    }
    fn pop(&mut self) { self.head = (self.head + 1) % HELD_FRAMES; self.count -= 1; }
}
// Received Ethernet frames kept for the stack and parked `wait` calls.
const QUEUE: usize = 32;
const WAITERS: usize = 4;
// Tries of a frame the station sends: the most a radio takes, to outlast bursts of interference (550-NET-0043; 7 lost
// about 20% of the MacBook Pro's frames in a burst, 550-NET-0042).
const ATTEMPTS: u8 = 15;
const RADIO_HEADER: usize = 8;
// The radio is asked with a deadline, and again every RADIO_MS until it answers; meanwhile the station serves its
// clients as a card without a radio (550-NET-0030), so the stack does not wait on it.
const RADIO_MS: u32 = 2000;
// A radio that answered before and is asked again waits this long for each ask, so the stack's calls are answered
// between the asks and it sees a withdrawn link at once (100005-NET-0131); RADIO_MS still spaces the asks.
const ASK_MS: u32 = 500;
// How often, while not joined, the station asks a radio it tuned whether it still has a channel; also before each tune (550-NET-0061).
const RESTART_CHECK_MS: u64 = 10_000;
// A radio that answered none of the station's calls for this long is asked again as a new one, and the station starts
// anew over it (801-NET-0083); and the longest the automatic join may go without a try while it is on and a network is
// remembered: then the station starts anew and the log says why.
const RADIO_SILENT_MS: u64 = 10_000;
const STALL_MS: u64 = auto::LATER_MS + 70_000;

// The radio's last answer, and whether a call found its driver ended (801-NET-0083): each radio call goes through `radio_call`.
static ANSWERED: AtomicU64 = AtomicU64::new(0);
static DRIVER_ENDED: AtomicBool = AtomicBool::new(false);
// The PID that answered the station's last radio call, and the one before it when another answered (801-NET-0085):
// `init` starts a failed driver again behind the same endpoint, so another PID is a fresh driver, whatever it reports.
static RADIO_PID: AtomicU64 = AtomicU64::new(0);
static FRESH: AtomicU64 = AtomicU64::new(0);
fn radio_call<T>(deadline: Deadline, call: impl FnOnce() -> mind::sys::Result<T>) -> mind::sys::Result<T> {
    let result = deadline.call(call);
    match &result {
        Ok(_) => {
            ANSWERED.store(mind::time::uptime_ms() as u64, Ordering::Relaxed);
            let pid = mind::idl::wire::replied_by();
            let was = RADIO_PID.swap(pid, Ordering::Relaxed);
            if was != 0 && pid != 0 && pid != was { FRESH.store(was, Ordering::Relaxed); }
        }
        Err(mind::sys::Error::Peer) => DRIVER_ENDED.store(true, Ordering::Relaxed),
        Err(_) => {}
    }
    result
}

// Why the station set the radio up again (801-NET-0083): no channel set though it was tuned (550-NET-0061), a channel
// other than the one it took, a call that found its driver ended, another PID answering (801-NET-0085), or the
// automatic join stalled.
#[derive(Clone, Copy)]
enum Again { NoChannel, Moved(u8, u8), Ended, Fresh(u64, u64), Stalled }

fn mac(value: u64) -> [u8; 6] { let b = value.to_be_bytes(); [b[2], b[3], b[4], b[5], b[6], b[7]] }
fn mac64(m: &[u8; 6]) -> u64 { m.iter().fold(0, |v, &b| v << 8 | b as u64) }

// A remembered network's keys, one handshake at a time, from `keystore` (its SSID).
struct Kept([u8; 32], usize, Deadline);

impl wpa::handshake::Pairwise for Kept {
    fn ptk(&mut self, ap: &[u8; 6], own: &[u8; 6], anonce: &[u8; 32], snonce: &[u8; 32]) -> Option<wpa::keys::Ptk> {
        let mut keys = match self.2.call(|| keystore::wifi_keys(KEYSTORE, &self.0[..self.1], mac64(ap), mac64(own), anonce, snonce)) { Ok(Ok(keys)) => keys, _ => return None };
        let k = keys.as_slice();
        let ptk = (k.len() == 48).then(|| wpa::keys::Ptk { kck: k[..16].try_into().unwrap(), kek: k[16..32].try_into().unwrap(), tk: k[32..].try_into().unwrap() });
        unsafe { core::ptr::write_volatile(&mut keys, List::default()) };
        ptk
    }
}

// A FullMAC radio's wlanfm client (100004-NET-0103) as the station's `fullmac::Radio`, each call under the deadline.
struct Fm(Deadline);
// Set when a request went to a FullMAC radio, for the next turn to ask it what followed (100004-NET-0108).
static PASSED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
fn passed() { PASSED.store(true, core::sync::atomic::Ordering::Relaxed); }
// The radio's `wait` is held in its driver and has answered before: what follows a sent frame wakes the service, so none is asked after each (205-NET-0149).
static AWAITED: AtomicBool = AtomicBool::new(false);
// That `wait` answered for an event alone.
static EVENT: AtomicBool = AtomicBool::new(false);

// A wlanfm answer as the station takes it: no answer, or a driver that ended, is `Gone`.
fn answered<T>(answer: mind::sys::Result<Result<T, wlanfm::Error>>) -> Result<T, fullmac::Fault> {
    use fullmac::Fault;
    match answer {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(match error {
            wlanfm::Error::NoDevice => Fault::NoDevice, wlanfm::Error::Busy => Fault::Busy, wlanfm::Error::Empty => Fault::Empty,
            wlanfm::Error::Invalid => Fault::Invalid, wlanfm::Error::Unsupported => Fault::Unsupported, wlanfm::Error::Failed => Fault::Failed,
        }),
        Err(_) => Err(Fault::Gone),
    }
}

impl fullmac::Radio for Fm {
    fn scan(&mut self, channels: &[u8]) -> Result<(), fullmac::Fault> { passed(); answered(radio_call(self.0, || wlanfm::scan(RADIO, channels))) }
    fn results(&mut self, from: u16, each: &mut dyn FnMut(&fullmac::Heard)) -> Result<usize, fullmac::Fault> {
        let page = answered(radio_call(self.0, || wlanfm::results(RADIO, from)))?;
        for h in page.as_slice() {
            each(&fullmac::Heard { bssid: h.bssid, ssid: h.ssid.as_slice(), channel: h.channel, signal: h.signal, privacy: h.privacy, rsn: h.rsn.as_slice(), wpa: h.wpa.as_slice() });
        }
        Ok(page.as_slice().len())
    }
    fn join(&mut self, ssid: &[u8], bssid: u64, channel: u8, how: fullmac::Join, pmk: &[u8; 32]) -> Result<(), fullmac::Fault> {
        let security = match how { fullmac::Join::Open => wlanfm::Security::Open, fullmac::Join::Wpa2Psk => wlanfm::Security::Wpa2Psk, fullmac::Join::Wpa2PskTkipGroup => wlanfm::Security::Wpa2PskTkipGroup };
        passed();
        answered(radio_call(self.0, || wlanfm::join(RADIO, ssid, bssid, channel, security, pmk)))
    }
    fn leave(&mut self) -> Result<(), fullmac::Fault> { passed(); answered(radio_call(self.0, || wlanfm::leave(RADIO))) }
    fn send(&mut self, frame: &[u8]) -> Result<(), fullmac::Fault> { if !AWAITED.load(Ordering::Relaxed) { passed(); } answered(radio_call(self.0, || wlanfm::send(RADIO, frame))) }
}

// A wlanfm event as the station takes it.
fn event_of(e: &wlanfm::Event) -> fullmac::Event {
    use fullmac::{Cause, Happened};
    let happened = match e.happened { wlanfm::Happened::ScanDone => Happened::ScanDone, wlanfm::Happened::LinkUp => Happened::LinkUp, wlanfm::Happened::LinkDown => Happened::LinkDown };
    let cause = match e.cause {
        wlanfm::Cause::None => Cause::None, wlanfm::Cause::Left => Cause::Left, wlanfm::Cause::NotFound => Cause::NotFound,
        wlanfm::Cause::Refused => Cause::Refused, wlanfm::Cause::Handshake => Cause::Handshake, wlanfm::Cause::Deauthenticated => Cause::Deauthenticated,
        wlanfm::Cause::Disassociated => Cause::Disassociated, wlanfm::Cause::Lost => Cause::Lost, wlanfm::Cause::Timeout => Cause::Timeout,
    };
    fullmac::Event { happened, bssid: e.bssid, channel: e.channel, cause, reason: e.reason }
}

// A remembered network's PMK from `keystore` (keystore.wit 1.9 `wifi-pmk`) for a FullMAC radio's join: the copy wiped
// once the station hands it on, so none is kept here.
struct KeptPmk(Deadline);

impl fullmac::Pmks for KeptPmk {
    fn pmk(&mut self, ssid: &[u8]) -> Option<[u8; 32]> {
        let mut kept = match self.0.call(|| keystore::wifi_pmk(KEYSTORE, ssid)) { Ok(Ok(pmk)) => pmk, _ => return None };
        let pmk = <[u8; 32]>::try_from(kept.as_slice()).ok();
        unsafe { core::ptr::write_volatile(&mut kept, List::default()) };
        pmk
    }
}

// What the FullMAC station did on an event or a timer, in the log; a state it enters the main loop says.
fn say(note: fullmac::Note) {
    use fullmac::Note;
    match note {
        Note::None | Note::Scanned(_) | Note::Rejoin(Ok(())) => {}
        Note::ScanSilent => mind::println!("[WLAN] THE FULLMAC RADIO ENDED NO SCAN IN {} S: THE SCAN ENDS WITH NOTHING HEARD", fullmac::SCAN_MS / 1000),
        Note::Up(b, channel) => mind::println!("[WLAN] LINK UP: {} ON CHANNEL {}", Bssid(b), channel),
        Note::Moved(from, to, channel) => mind::println!("[WLAN] LINK UP WHILE JOINED: THE FIRMWARE MOVED FROM {} TO {} ON CHANNEL {}, THE SAME NETWORK", Bssid(from), Bssid(to), channel),
        Note::Down(cause, code, Reason::Lost) => mind::println!("[WLAN] LINK DOWN: {}, CODE {}: LOST, JOINED AGAIN IN {} S", caused(cause), code, dot11::station::REJOIN_MS / 1000),
        Note::Down(cause, code, reason) => mind::println!("[WLAN] LINK DOWN: {}, CODE {}: {}", caused(cause), code, said(reason)),
        Note::Ended(cause, code) => mind::println!("[WLAN] LINK DOWN: {}, CODE {}: NOTHING UNDER WAY", caused(cause), code),
        Note::Unasked(b) => mind::println!("[WLAN] LINK UP WITH {}, WHICH THE STATION WAS NOT JOINING: LEFT AGAIN", Bssid(b)),
        Note::JoinSilent => mind::println!("[WLAN] THE FULLMAC RADIO ENDED NO JOIN IN {} S: LEFT, NO ANSWER", fullmac::JOIN_MS / 1000),
        Note::Rejoin(Err(error)) => mind::println!("[WLAN] THE LOST NETWORK NOT JOINED AGAIN: {:?}", error),
    }
}

// Why a FullMAC radio's link or join ended, for the log.
fn caused(cause: fullmac::Cause) -> &'static str {
    use fullmac::Cause;
    match cause {
        Cause::None => "NO CAUSE", Cause::Left => "LEFT", Cause::NotFound => "NOT FOUND", Cause::Refused => "REFUSED", Cause::Handshake => "HANDSHAKE FAILED",
        Cause::Deauthenticated => "DEAUTHENTICATED", Cause::Disassociated => "DISASSOCIATED", Cause::Lost => "BEACONS LOST", Cause::Timeout => "TIMED OUT",
    }
}

// A BSSID for the log.
struct Bssid([u8; 6]);
impl core::fmt::Display for Bssid {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let b = self.0;
        write!(f, "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", b[0], b[1], b[2], b[3], b[4], b[5])
    }
}

// The names `keystore` keeps networks for, or why it gave none (none without its client).
fn remembered(deadline: Deadline) -> Result<List<keystore::WifiNetwork, 16>, &'static str> {
    match deadline.call(|| keystore::wifi_networks(KEYSTORE)) {
        Ok(Ok(list)) => Ok(list),
        Ok(Err(_)) => Err("REFUSED"),
        Err(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)) => Err("DID NOT ANSWER"),
        Err(_) => Err("NOT REACHED"),
    }
}

// The frame ring the stack lent (net.wit 1.2, 205-NET-0149): its mapping, the PID that lent it and when that last kicked.
struct Lent { _mapping: Mapping, ring: Ring, owner: u64, kicked: u64 }

// An automatic try under way: its scan, then its join of a remembered network (its name), and its number.
#[derive(Clone, Copy)]
enum Try { Scanning(u32), Joining([u8; 32], usize, u32) }

struct Wlan {
    station: Station,
    backlog: Backlog,
    // When a frame last went to the radio or came from it (801-NET-0094).
    busy_ms: u64,
    // When a FullMAC radio is next asked for its events and frames (100004-NET-0108).
    asking: service_turn::Asking,
    deadline: Deadline,
    // Whether the radio has answered `info`: until then the station has no channels and answers no-device.
    radio: bool,
    own: [u8; 6],
    tx: [u8; FRAME_MAX],
    rx: [u8; ETHERNET_MAX],
    radio_frame: [u8; FRAME_MAX + RADIO_HEADER],
    // Received frames for the stack, on the heap: 48 KiB would not fit the 64 KiB stack.
    queue: ring::Queue<QUEUE>,
    lent: Option<Lent>,
    // Whether the log named a slot of the ring that cannot be sent.
    ring_said: bool,
    counters: net::Counters,
    waiters: [Option<wire::Call>; WAITERS],
    scans: [Option<wire::Call>; WAITERS],
    auto: auto::Auto,
    trying: Option<Try>,
    // The network last joined, tried first after it is lost.
    previous: ([u8; 32], usize),
    // The access point (BSSID, channel) an automatic try or a client's join is joining (550-NET-0101), and those set
    // aside (550-NET-0097).
    joining: Option<([u8; 6], u8)>,
    set_aside: auto::SetAside,
    // A client's join that came while a scan ran, answered once the scan ends (550-NET-0098).
    held_join: Option<(wire::Call, List<u8, 32>, Text<64>, bool)>,
    // The radio's channels, as its `info` gave them.
    channels: ([u8; catalogue::CHANNELS], usize),
    // The country (550-NET-0035): the user's choice and whether `keystore` keeps it, the one the station runs under and
    // why, whether the radio confirmed or refused its limits, and whether the first scan is still listening for one.
    chosen: Option<[u8; 2]>,
    kept: bool,
    running: Option<([u8; 2], Source)>,
    confirmed: bool,
    refused: bool,
    first: bool,
    // A client that only reads (BADGE_WIFI alone), minted once from the station's endpoint for `reader` (550-NET-0058).
    reader: Option<usize>,
    // Whether the radio took a channel since it answered, the last restart check, and a restart found before a tune (550-NET-0061).
    tuned: bool,
    checked: u64,
    restarted: Option<wlanhw::Info>,
    // The channel the radio last took, a reason to set it up again that needs no word from its `info`, whether it ever
    // answered, when the automatic join last began a try or the station joined, whether nothing is remembered or held, and
    // whether keystore's last answer failed (801-NET-0083).
    tuned_to: u8,
    again: Option<Again>,
    had_radio: bool,
    // What the stack was told of the link (000-NET-0134).
    seen: seen::Seen,
    try_began: u64,
    nothing_kept: bool,
    keystore_failed: bool,
    // The network a client joined this boot that keystore does not keep, and a client's join under way, held once it
    // joins (801-NET-0084).
    held: Option<Held>,
    offered: Option<Option<Held>>,
    // The station over a FullMAC radio, with the argument `fullmac` (100004-NET-0103); none: `station` over a SoftMAC one.
    full: Option<Box<fullmac::Station>>,
    // FullMAC frames held back as busy and dropped that the log named, and when it last did.
    full_said: (u64, u64),
    // The queue's room for a FullMAC radio's frames, and the counts the minute's line last named with its time (100004-NET-0109).
    room: service_turn::Room,
    minute: (u64, u64, u64, u64),
    // The access point's fragments and aggregates the log named last, and when (550-NET-0148).
    pieces: (u32, u64),
    sends: fullmac::SendMinutes,
}

impl Wlan {
    // The station's state, reason, network and the networks heard, over either kind of radio (100004-NET-0103).
    fn state(&self) -> State { self.full.as_ref().map_or_else(|| self.station.state(), |f| f.state()) }
    fn reason(&self) -> Reason { self.full.as_ref().map_or_else(|| self.station.reason(), |f| f.reason()) }
    fn network(&self) -> Option<&Bss> { match &self.full { Some(f) => f.network(), None => self.station.network() } }
    fn heard(&self) -> &dot11::scan::List { match &self.full { Some(f) => f.networks(), None => self.station.networks() } }
    // Frames held back as the radio was busy.
    fn holding(&self) -> usize { self.full.as_ref().map_or(self.backlog.count, |f| f.holding()) }

    // A scan, a leave, a join and the country's channels, over either kind of radio: a SoftMAC one's through `apply`.
    fn start_scan(&mut self, now: u64) -> Result<(), dot11::Error> {
        if let Some(full) = self.full.as_mut() { return full.scan(now, &mut Fm(self.deadline)); }
        let mut out = Out::default();
        let started = self.station.scan(now, &mut out, &mut self.tx);
        self.apply(out);
        started
    }

    fn leave_station(&mut self) {
        self.offered = None;
        if let Some(full) = self.full.as_mut() { return full.leave(&mut Fm(self.deadline)); }
        let mut out = Out::default();
        self.station.leave(&mut out);
        self.apply(out);
    }

    fn join_station(&mut self, ssid: &[u8], secret: Option<Secret>, avoid: &[[u8; 6]], now: u64) -> Result<(), dot11::Error> {
        if let Some(full) = self.full.as_mut() { return full.join_avoiding(ssid, secret, avoid, now, &mut Fm(self.deadline), &mut KeptPmk(self.deadline)); }
        let mut out = Out::default();
        let joined = self.station.join_avoiding(ssid, secret, avoid, now, &mut out, &mut self.tx);
        self.apply(out);
        joined
    }

    fn restrict_station(&mut self, allowed: &[(u8, Allowed)]) {
        self.offered = None;
        if let Some(full) = self.full.as_mut() { return full.restrict(allowed, &mut Fm(self.deadline)); }
        let mut out = Out::default();
        self.station.restrict(allowed, &mut out);
        self.apply(out);
    }

    fn relax_station(&mut self, allowed: &[(u8, Allowed)]) {
        match self.full.as_mut() { Some(full) => full.relax(allowed), None => self.station.relax(allowed) }
    }

    // The radio answered: its address, rates and own channels, over which each country is planned (550-NET-0059).
    fn radio_up(&mut self, info: &wlanhw::Info) {
        FRESH.store(0, Ordering::Relaxed);
        self.station_up(info);
        self.country_start();
    }

    // A station anew over the radio's own channels.
    fn station_up(&mut self, info: &wlanhw::Info) {
        let own = mac(info.mac);
        let channels = info.supported.as_slice();
        // Without OFDM on 2.4 GHz (a 1.0 radio says nothing of it) the station keeps to 802.11b's rates there (550-NET-0028).
        let ofdm = info.bands & mind::network::BAND_2GHZ_OFDM != 0;
        mind::println!("[WLAN] RADIO {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}, {} CHANNELS OF ITS OWN, {} UNDER ITS LIMITS NOW, 2.4 GHZ {}", own[0], own[1], own[2], own[3], own[4], own[5],
                       channels.len(), info.channels.as_slice().len(), if ofdm { "802.11G" } else { "802.11B" });
        self.offered = None;
        self.station = Station::new(own, channels, ofdm);
        self.station.wipe_with(remember::wipe);
        self.took(own, channels);
    }

    // A radio answered: its address and own channels.
    fn took(&mut self, own: [u8; 6], channels: &[u8]) {
        self.own = own;
        self.radio = true;
        let n = channels.len().min(catalogue::CHANNELS);
        self.channels.0[..n].copy_from_slice(&channels[..n]);
        self.channels.1 = n;
        self.tuned = false;
        self.tuned_to = 0;
        self.had_radio = true;
    }

    // A FullMAC radio answered (100004-NET-0103), as `radio_up`.
    fn full_up(&mut self, info: &wlanfm::Info) {
        FRESH.store(0, Ordering::Relaxed);
        self.full_station(info);
        self.country_start();
    }

    // A FullMAC station anew over the radio's own channels.
    fn full_station(&mut self, info: &wlanfm::Info) {
        let own = mac(info.mac);
        let channels = info.supported.as_slice();
        mind::println!("[WLAN] FULLMAC RADIO {}, {} CHANNELS OF ITS OWN, {} UNDER ITS LIMITS NOW: ITS FIRMWARE SCANS, JOINS AND MAKES THE HANDSHAKE",
                       Bssid(own), channels.len(), info.channels.as_slice().len());
        self.offered = None;
        let mut station = Box::new(fullmac::Station::new(own, channels));
        if let Some(ended) = station.meets(info.channel, &mut Fm(self.deadline)) {
            mind::println!("[WLAN] THE RADIO WAS JOINED ON CHANNEL {} FOR A STATION THAT ENDED: {}", info.channel, if ended.is_ok() { "LEFT" } else { "IT DID NOT LEAVE" });
        }
        self.full = Some(station);
        self.full_said = (0, 0);
        self.took(own, channels);
    }

    // A radio that restarted (550-NET-0061): `init` starts a failed driver again behind the same endpoint, and the fresh
    // one has no channel and no country, so it sends nothing. Its `info` says so: no channel set, though the station tuned
    // it; or a channel other than the one it took (a fresh driver that tuned itself, 801-NET-0083). Checked joined or
    // not. A call that found the driver ended, or a stalled automatic join, sets it up again without that word. The
    // station starts anew, the radio gets the country the station ran under, and the automatic join joins again.
    fn radio_restarted(&mut self, now: u64) {
        if self.full.is_some() { return self.full_restarted(now); }
        let asked = self.restarted.is_some();
        let (info, why) = match self.restarted.take() {
            Some(info) => (info, Again::NoChannel),
            None => {
                if !self.radio || (!self.tuned && self.again.is_none()) { return; }
                if self.again.is_none() && now.saturating_sub(self.checked) < RESTART_CHECK_MS { return; }
                self.checked = now;
                let Ok(Ok(info)) = radio_call(self.deadline, || wlanhw::info(RADIO)) else { return };
                let why = match self.again.take() {
                    _ if self.tuned && info.channel == 0 => Again::NoChannel,
                    _ if self.tuned && self.tuned_to != 0 && info.channel != self.tuned_to => Again::Moved(info.channel, self.tuned_to),
                    Some(why) => why,
                    None => return,
                };
                (info, why)
            }
        };
        self.said_again(why, asked);
        self.station_up(&info);
        self.anew(now);
    }

    // A FullMAC radio set up again (100004-NET-0103): it tunes nothing, so a call that found its driver ended, another PID
    // answering, or a stalled automatic join tell its restart, which the station takes as over a SoftMAC radio.
    fn full_restarted(&mut self, now: u64) {
        if !self.radio || self.again.is_none() { return; }
        let Ok(Ok(info)) = radio_call(self.deadline, || wlanfm::info(RADIO)) else { return };
        let Some(why) = self.again.take() else { return };
        self.said_again(why, false);
        self.full_station(&info);
        self.anew(now);
    }

    // Why the station sets the radio up again, in the log; `asked`: found before a tune.
    fn said_again(&self, why: Again, asked: bool) {
        let code = self.running.map(|(code, _)| code);
        let country = code.as_ref().and_then(|c| core::str::from_utf8(c).ok()).unwrap_or("CHOSEN");
        let again = " AGAIN";
        match why {
            Again::NoChannel => mind::println!("[WLAN] THE RADIO RESTARTED (IT HAS NO CHANNEL SET{}): ITS COUNTRY {}{}", if asked { ", ASKED BEFORE A TUNE" } else { "" }, country, again),
            Again::Moved(now_on, was) => mind::println!("[WLAN] THE RADIO RESTARTED (ON CHANNEL {}, NOT THE {} IT TOOK): ITS COUNTRY {}{}", now_on, was, country, again),
            Again::Ended => mind::println!("[WLAN] THE RADIO RESTARTED (A CALL FOUND ITS DRIVER ENDED): ITS COUNTRY {}{}", country, again),
            Again::Fresh(was, now_pid) => mind::println!("[WLAN] THE RADIO RESTARTED (ANSWERED BY PID {}, NOT PID {}): ITS COUNTRY {}{}", now_pid, was, country, again),
            Again::Stalled => mind::println!("[WLAN] THE AUTOMATIC JOIN BEGAN NO TRY FOR {} S: THE STATION STARTS ANEW, ITS COUNTRY {}{}", STALL_MS / 1000, country, again),
        }
    }

    // The new station over the radio set up again: the country it ran under, and the automatic join at once.
    fn anew(&mut self, now: u64) {
        self.first = false;
        match self.running { Some((code, source)) => self.run_under(code, source), None => self.country_start() }
        // The station's calls to the fresh radio came from the new station: one restart for it.
        FRESH.store(0, Ordering::Relaxed);
        // A try under way was the old station's: the next one begins at once.
        if let Some(Try::Scanning(number) | Try::Joining(_, _, number)) = self.trying.take() {
            mind::println!("[WLAN] AUTO-JOIN: TRY {} ENDED BY THE RADIO'S RESTART, AGAIN AT ONCE", number);
            // The radio ended while it joined: it may refuse that channel, as rtw89 does channel 40 under 00 (550-NET-0097).
            self.set_aside_joining(now, "THE RADIO RESTARTED WHILE IT JOINED IT");
        }
        self.auto.next = now;
        self.try_began = now;
        // A client's scan the old station took is scanned again by the new one.
        if self.scans.iter().any(Option::is_some) && !self.first { let _ = self.start_scan(now); }
    }

    // 801-NET-0083: each turn, before the station's work. A call that found the radio's driver ended sets the radio up
    // again; a radio that answered nothing for RADIO_SILENT_MS is asked again as a new one (the main loop's ask, which
    // starts the station anew); an automatic join that began no try for STALL_MS while a network is remembered or held
    // starts the station anew. Each says so in the log: the station never waits without a word.
    fn watch(&mut self, now: u64) -> bool {
        let ended = DRIVER_ENDED.swap(false, Ordering::Relaxed);
        if !self.radio { return false; }
        if ended {
            self.withdraw(format_args!("THE RADIO'S DRIVER ENDED"));
            if self.again.is_none() { self.again = Some(Again::Ended); }
        }
        let fresh = FRESH.load(Ordering::Relaxed);
        if fresh != 0 {
            self.withdraw(format_args!("ANOTHER PID ANSWERED, A FRESH DRIVER"));
            if self.again.is_none() { self.again = Some(Again::Fresh(fresh, RADIO_PID.load(Ordering::Relaxed))); }
        }
        let answered = ANSWERED.load(Ordering::Relaxed);
        let silent = now.saturating_sub(answered) >= RADIO_SILENT_MS;
        if silent {
            self.withdraw(format_args!("THE RADIO HAS NOT ANSWERED FOR {} S", now.saturating_sub(answered) / 1000));
        }
        // Withdraw first so a lost driver cannot count as a nonresponsive access point.
        if ended || fresh != 0 || silent { self.radio_lost(); }
        if silent {
            mind::println!("[WLAN] THE RADIO HAS NOT ANSWERED FOR {} S: ASKED AGAIN AS A NEW RADIO, THE STATION STARTS ANEW", now.saturating_sub(answered) / 1000);
            self.radio = false;
            self.restarted = None;
            self.again = None;
            if let Some(Try::Scanning(number) | Try::Joining(_, _, number)) = self.trying.take() {
                mind::println!("[WLAN] AUTO-JOIN: TRY {} ENDED: THE RADIO DID NOT ANSWER", number);
            }
            self.auto.next = now;
            self.try_began = now;
            return true;
        }
        let joined = matches!(self.state(), State::Joined);
        if self.auto.on && !self.nothing_kept && !joined && now.saturating_sub(self.try_began) >= STALL_MS && self.again.is_none() {
            self.again = Some(Again::Stalled);
        }
        false
    }

    // 100005-NET-0131: a radio whose driver ended, that another PID answers, or that answered nothing for RADIO_SILENT_MS
    // sends no event that the link went down, so the station withdraws it itself and the stack finds no link at its next
    // ask. A busy answer is an answer, and one late call is not silence. Said once, when something was withdrawn.
    fn withdraw(&mut self, why: core::fmt::Arguments) {
        let was = match self.full.as_mut() { Some(full) => full.gone(), None => self.station.gone() };
        let what = match was { Some(State::Joined) => "THE LINK", Some(State::Joining) => "THE JOIN", Some(State::Scanning) => "THE SCAN", _ => return };
        mind::println!("[WLAN] {} WITHDRAWN: {}, NO EVENT OF ITS WILL SAY SO", what, why);
    }

    // Before a tune of a radio the station tuned: whether it restarted, as a tune would set a channel and hide it.
    fn restarted_before_tune(&mut self) -> bool {
        if self.restarted.is_some() { return true; }
        if !self.tuned { return false; }
        let Ok(Ok(info)) = radio_call(self.deadline, || wlanhw::info(RADIO)) else { return false };
        if info.channel != 0 { return false; }
        self.restarted = Some(info);
        true
    }

    fn radio_channels(&self) -> &[u8] { &self.channels.0[..self.channels.1] }

    // At the radio's first answer: the country `keystore` keeps, or the first scan, which only listens.
    fn country_start(&mut self) {
        self.chosen = match self.deadline.call(|| keystore::wifi_country(KEYSTORE)) {
            Ok(Ok(code)) => code.as_str().as_bytes().try_into().ok(),
            _ => None,
        };
        self.kept = self.chosen.is_some();
        if let Some(code) = self.chosen.filter(|&c| catalogue::entry(c).is_some()) { self.run_under(code, Source::Chosen); return; }
        // A FullMAC radio's scan names no access point's country (wlanfm.wit's `heard`), so none is announced: `00` at once.
        if self.full.is_some() {
            mind::println!("[WLAN] NO COUNTRY CHOSEN: A FULLMAC RADIO'S SCAN NAMES NO ACCESS POINT'S COUNTRY, SO NONE IS ANNOUNCED");
            let (code, source) = catalogue::decide(None, None);
            return self.run_under(code, source);
        }
        let plan = catalogue::listening(self.radio_channels());
        let mut out = Out::default();
        self.station.restrict(plan.allowed(), &mut out);
        self.apply(out);
        let mut out = Out::default();
        let started = self.station.scan(mind::time::uptime_ms() as u64, &mut out, &mut self.tx);
        self.apply(out);
        self.first = started.is_ok();
        mind::println!("[WLAN] NO COUNTRY CHOSEN: THE FIRST SCAN SENDS NOTHING AND LISTENS FOR THE COUNTRY THE ACCESS POINTS ANNOUNCE");
        if !self.first { let (code, source) = catalogue::decide(None, None); self.run_under(code, source); }
    }

    // A scan ended: the first decides the country; a later one, while the station is not joined, may move a country
    // the user did not choose to another one the access points announce.
    fn scanned(&mut self) {
        let announced = self.heard().announced();
        if core::mem::replace(&mut self.first, false) {
            let (code, source) = catalogue::decide(None, announced);
            self.run_under_first(code, source);
        } else if let Some((code, source)) = self.running.and_then(|r| catalogue::moves(r, announced)) {
            if !matches!(self.state(), State::Joining | State::Joined) { self.run_under(code, source); }
        }
    }

    // The first country, after the scan that only listened: the networks it heard stay (`relax`), so a network listed
    // then is joined with no new scan.
    fn run_under_first(&mut self, code: [u8; 2], source: Source) { self.run_country(code, source, true) }

    // Runs the station under country `code`: its channels restricted, the radio given the limits, and the log says why.
    fn run_under(&mut self, code: [u8; 2], source: Source) { self.run_country(code, source, false) }

    fn run_country(&mut self, code: [u8; 2], source: Source, first: bool) {
        let Some(country) = catalogue::entry(code) else { return };
        let plan = catalogue::plan(country, self.radio_channels());
        let text = core::str::from_utf8(&code).unwrap_or("00");
        // The same limits to either kind of radio; a FullMAC one takes no DFS region (wlanfm.wit's `set-country`).
        (self.confirmed, self.refused) = if self.full.is_some() {
            let mut limits = List::<wlanfm::Limit, 64>::default();
            for &(channel, eirp, listen) in plan.limits() { limits.push(wlanfm::Limit { channel, eirp, listen }); }
            match radio_call(self.deadline, || wlanfm::set_country(RADIO, text, limits.as_slice())) { Ok(Ok(_)) => (true, false), Ok(Err(wlanfm::Error::Failed)) => (false, true), _ => (false, false) }
        } else {
            let mut limits = List::<wlanhw::Limit, 64>::default();
            for &(channel, eirp, listen) in plan.limits() { limits.push(wlanhw::Limit { channel, eirp, listen }); }
            let dfs = match country.dfs_region() { regdb::DfsRegion::Unspecified => 0, regdb::DfsRegion::Fcc => 1, regdb::DfsRegion::Etsi => 2, regdb::DfsRegion::Jp => 3 };
            match radio_call(self.deadline, || wlanhw::set_country(RADIO, text, dfs, limits.as_slice())) { Ok(Ok(_)) => (true, false), Ok(Err(wlanhw::Error::Failed)) => (false, true), _ => (false, false) }
        };
        // A radio that refuses the limits sends nothing: the station only listens, and does not fall back.
        let allowed = if self.refused { catalogue::listening(self.radio_channels()) } else { plan };
        if first { self.relax_station(allowed.allowed()); } else { self.restrict_station(allowed.allowed()); }
        self.running = Some((code, source));
        let (send, listen) = plan.counts();
        let why = match source {
            Source::Chosen if code == *b"00" => alloc::format!("THE RULES EVERY COUNTRY ALLOWS, CHOSEN BY THE USER{}", if self.kept { ", KEPT BY KEYSTORE" } else { "" }),
            Source::Chosen => alloc::format!("CHOSEN BY THE USER{}", if self.kept { ", KEPT BY KEYSTORE" } else { "" }),
            Source::Detected { announced, heard } => alloc::format!("NONE CHOSEN; ANNOUNCED BY {} OF THE {} ACCESS POINTS THAT NAMED A COUNTRY", announced, heard),
            Source::World => alloc::format!("NONE CHOSEN, NONE ANNOUNCED: THE RULES EVERY COUNTRY ALLOWS"),
        };
        let radio = if self.refused { "THE RADIO REFUSED ITS LIMITS: LISTENING ONLY" } else if self.confirmed { "THE RADIO APPLIED ITS LIMITS" } else { "THE RADIO DID NOT CONFIRM: THE STATION KEEPS TO THE CHANNELS" };
        mind::println!("[WLAN] COUNTRY {} ({}): {} CHANNELS TO SEND ON, {} TO LISTEN ON; {}", text, why, send, listen, radio);
    }

    fn country_status(&self) -> wifi::CountryStatus {
        let text = |code: Option<[u8; 2]>| code.and_then(|c| core::str::from_utf8(&c).ok().and_then(wire_text)).unwrap_or_default();
        let state = match (self.running, self.refused) { (None, _) => wifi::CountryState::None, (Some(_), true) => wifi::CountryState::Failed, _ => wifi::CountryState::Applied };
        wifi::CountryStatus { asked: text(self.chosen), applied: text(self.running.map(|r| r.0)), state, radio: self.confirmed, kept: self.kept,
                              catalogue: mind::idl::codec::Text::new(&regdb::SOURCE_SHA256[..16]).unwrap_or_default() }
    }

    fn country_origin(&self) -> wifi::CountryOrigin {
        match self.running.map(|r| r.1) {
            None => wifi::CountryOrigin::default(),
            Some(Source::Chosen) => wifi::CountryOrigin { origin: wifi::Origin::Chosen, announced: 0, heard: 0 },
            Some(Source::Detected { announced, heard }) => wifi::CountryOrigin { origin: wifi::Origin::Detected, announced, heard },
            Some(Source::World) => wifi::CountryOrigin { origin: wifi::Origin::World, announced: 0, heard: 0 },
        }
    }

    // A page of the catalogue, `00` left out, each country with its channels to send and listen on.
    fn countries(&self, from: u16) -> wifi::Countries {
        let all = regdb::countries().iter().filter(|c| !c.is_world());
        let total = all.clone().count().min(u16::MAX as usize) as u16;
        let mut page = List::default();
        for country in all.skip(from as usize).take(32) {
            let (send, listen) = catalogue::plan(country, self.radio_channels()).counts();
            let code = country.alpha2();
            page.push(wifi::Country { code: core::str::from_utf8(&code).ok().and_then(wire_text).unwrap_or_default(), send, listen });
        }
        wifi::Countries { total, page }
    }

    // The radio's channels under `code` (`00` too).
    fn channels_under(&self, code: &str) -> Result<List<wifi::Channel, 64>, wifi::Error> {
        let code = code_of(code, true)?;
        let country = catalogue::entry(code).ok_or(wifi::Error::NotFound)?;
        if !self.radio { return Err(wifi::Error::NoDevice); }
        let plan = catalogue::plan(country, self.radio_channels());
        let mut list = List::default();
        for &(number, allowed) in plan.allowed() {
            let eirp = plan.limits().iter().find(|l| l.0 == number).map_or(0, |l| l.1);
            let standing = match allowed { Allowed::Send => wifi::Standing::Send, Allowed::Listen => wifi::Standing::Listen, Allowed::Nothing => wifi::Standing::Barred };
            list.push(wifi::Channel { number, standing, eirp });
        }
        Ok(list)
    }

    // The user's country, `00` too (the world rules, kept against the access points' announcements: 550-NET-0096): the
    // station leaves the network and drops the scan (`restrict`), runs under it, and `keystore` keeps it.
    fn set_country(&mut self, code: &str) -> Result<wifi::CountryStatus, wifi::Error> {
        let code = code_of(code, true)?;
        catalogue::entry(code).ok_or(wifi::Error::NotFound)?;
        if !self.radio { return Err(wifi::Error::NoDevice); }
        self.first = false;
        self.chosen = Some(code);
        let text = core::str::from_utf8(&code).unwrap_or("");
        self.kept = matches!(self.deadline.call(|| keystore::wifi_keep_country(KEYSTORE, text)), Ok(Ok(())));
        self.run_under(code, Source::Chosen);
        Ok(self.country_status())
    }

    // What the station asked of the radio: tune, filter, send; a received Ethernet frame for the stack.
    fn apply(&mut self, out: Out) {
        // A radio found restarted gets nothing of the old station's: the next turn starts a new one (550-NET-0061), also
        // once another PID answered (801-NET-0085), so the old station sends nothing to a fresh driver it never tuned.
        let restarted = self.restarted.is_some() || (out.channel.is_some() && self.restarted_before_tune());
        if restarted || FRESH.load(Ordering::Relaxed) != 0 { return; }
        // The goodbye to a network left, on its channel before any tune (550-NET-0102). It carries no packet number, so
        // it goes ahead of frames held back; held when the radio is busy only if no tune follows.
        if let Some(leave) = out.leave {
            self.busy_ms = mind::time::uptime_ms() as u64;
            if !self.transmit(&leave.frame, leave.rate, false) && out.channel.is_none() {
                self.backlog.push(&leave.frame, leave.rate, false, mind::time::uptime_ms() as u64);
            }
        }
        if let Some(channel) = out.channel {
            match radio_call(self.deadline, || wlanhw::set_channel(RADIO, channel)) {
                Ok(Ok(())) => { self.tuned = true; self.tuned_to = channel; }
                _ => {}
            }
        }
        if let Some(f) = out.filter {
            let _ = radio_call(self.deadline, || wlanhw::set_filter(RADIO, &wlanhw::Filter { all_beacons: f.all_beacons, bssid: mac64(&f.bssid), own: 0 }));
        }
        if out.send.is_some() || out.deliver.is_some() { self.busy_ms = mind::time::uptime_ms() as u64; }
        if let Some((len, rate)) = out.send {
            let unicast_data = self.tx[0] & 0x0C == 0x08 && self.tx[4] & 1 == 0;
            let mut frame = [0u8; FRAME_MAX];
            frame[..len].copy_from_slice(&self.tx[..len]);
            // Behind frames held back, in order: one sent ahead of them would carry a later packet number.
            if self.backlog.count > 0 || !self.transmit(&frame[..len], rate, unicast_data) {
                self.backlog.push(&frame[..len], rate, unicast_data, mind::time::uptime_ms() as u64);
            }
            self.flush();
        }
        if let Some(len) = out.deliver {
            self.counters.received += 1;
            if !self.queue.push(&self.rx[..len]) { self.counters.dropped += 1; }
        }
    }

    // One frame to the radio: false when it answered busy (its queue full, nothing tried on the air); else its outcome
    // counted for the rate of a unicast data frame.
    fn transmit(&mut self, frame: &[u8], rate: u8, unicast_data: bool) -> bool {
        match radio_call(self.deadline, || wlanhw::send(RADIO, frame, rate, ATTEMPTS)) {
            Ok(Ok(sent)) => { if unicast_data { self.station.sent_rate(rate, sent.acked, sent.attempts); } true }
            Ok(Err(wlanhw::Error::Busy)) => false,
            _ => { if unicast_data { self.station.sent_rate(rate, false, ATTEMPTS); } true }
        }
    }

    // The frames held back, oldest first, until the radio is busy again (801-NET-0095); one past HOLD_MS is dropped.
    fn flush(&mut self) {
        if self.restarted.is_some() || FRESH.load(Ordering::Relaxed) != 0 { return; }
        while self.backlog.count > 0 {
            let (len, rate, unicast_data, since) = self.backlog.slots[self.backlog.head];
            if (mind::time::uptime_ms() as u64).saturating_sub(since) > HOLD_MS { self.backlog.pop(); self.backlog.dropped += 1; continue; }
            let mut frame = [0u8; FRAME_MAX];
            frame[..len].copy_from_slice(&self.backlog.frames[self.backlog.head * FRAME_MAX..self.backlog.head * FRAME_MAX + len]);
            if !self.transmit(&frame[..len], rate, unicast_data) { break; }
            self.backlog.pop();
            self.busy_ms = mind::time::uptime_ms() as u64;
        }
        let (now, b) = (mind::time::uptime_ms() as u64, &mut self.backlog);
        if b.dropped != b.said && (b.said_ms == 0 || now.saturating_sub(b.said_ms) >= 60_000) {
            mind::println!("[WLAN] {} FRAMES THE RADIO HELD BACK AS BUSY DROPPED UNSENT IN ALL ({} MORE): PAST {} MS, OR BEHIND {} WAITING", b.dropped, b.dropped - b.said, HOLD_MS, HELD_FRAMES);
            (b.said, b.said_ms) = (b.dropped, now);
        }
    }

    // Complete a started frame and its actions under the existing aggregate radio deadline.
    fn pump_frame(&mut self) -> bool {
        if self.full.is_some() { return self.full_frame(); }
        let len = match radio_call(self.deadline, || wlanhw::receive(RADIO, &mut self.radio_frame)) { Ok(Ok(len)) => len.min(self.radio_frame.len()), _ => return false };
        if len < RADIO_HEADER { return true; }
        let header = &self.radio_frame[..RADIO_HEADER];
        let frame_len = u16::from_le_bytes([header[0], header[1]]) as usize;
        let (weakness, channel) = (header[2], header[3]);
        if RADIO_HEADER + frame_len > len { return true; }
        let mut frame = [0u8; FRAME_MAX];
        frame[..frame_len].copy_from_slice(&self.radio_frame[RADIO_HEADER..RADIO_HEADER + frame_len]);
        // A fresh SNonce is drawn only for data frames, where message 1 may be; without RDRAND they are dropped.
        let mut random = [0u8; 32];
        if frame_len > 0 && frame[0] & 0x0C == 0x08 && !mind::random::fill(&mut random) { return true; }
        let mut out = Out::default();
        let mut kept = Kept([0; 32], 0, self.deadline);
        if let Some(bss) = self.station.network() { kept.1 = bss.ssid().len(); kept.0[..kept.1].copy_from_slice(bss.ssid()); }
        let now = mind::time::uptime_ms() as u64;
        let _ = self.station.receive(&frame[..frame_len], channel, weakness, now, &random, &mut kept, &mut out, &mut self.tx, &mut self.rx);
        self.say_pieces(now);
        self.apply(out);
        if self.offered.is_some() && self.station.state() == State::Joined && self.station.both_keys() {
            if let Some(bss) = self.station.network() { self.remember_link(bss.bssid); }
        }
        true
    }

    // Fragments and aggregates refused: a line when there are more, once a minute at most (550-NET-0148).
    fn say_pieces(&mut self, now: u64) {
        let (count, (mut said, at)) = (self.station.pieces(), self.pieces);
        if count < said { said = 0; } // The station started anew.
        if count == said || (at != 0 && now.saturating_sub(at) < 60_000) { return; }
        mind::println!("[WLAN] {} FRAGMENTS AND AGGREGATES FROM THE ACCESS POINT NOT TAKEN SINCE THE STATION STARTED ({} MORE)", count, count - said);
        self.pieces = (count, now.max(1));
    }

    // One frame a FullMAC radio received (100004-NET-0103), for the stack once joined; false when none was waiting.
    fn full_frame(&mut self) -> bool {
        // No frame is taken that the queue has no room for: it waits in the radio until the stack takes one (100004-NET-0109).
        if !self.room.take(self.queue.count(), QUEUE) { return false; }
        let deadline = self.deadline;
        let len = match radio_call(deadline, || wlanfm::receive(RADIO, &mut self.rx)) { Ok(Ok(len)) => len.min(ETHERNET_MAX), _ => return false };
        self.busy_ms = mind::time::uptime_ms() as u64;
        if self.full.as_ref().is_some_and(|full| full.deliver(&self.rx[..len])) {
            self.counters.received += 1;
            if !self.queue.push(&self.rx[..len]) { self.counters.dropped += 1; }
        }
        true
    }

    // A FullMAC radio's turn (100004-NET-0103): frames held back offered again, its events in order, its received
    // frames, the station's timers, each step the log names; then the clients waiting, as over a SoftMAC radio.
    fn pump_full(&mut self) {
        if let Some((minute, r)) = self.sends.advance(mind::time::monotonic_ns() / 1_000_000) {
            mind::println!("[WLAN] FULLMAC MINUTE {} REPLIED TAKEN {} REFUSED {} LOST TAKEN {} REFUSED {}",
                           minute, r.taken, r.refused, r.lost_taken, r.lost_refused);
        }
        let now = mind::time::uptime_ms() as u64;
        let mut radio = Fm(self.deadline);
        if PASSED.swap(false, core::sync::atomic::Ordering::Relaxed) { self.asking.passed(); }
        let due = self.asking.due(now, POLL_MS as u64);
        let mut brought = false;
        if let Some(full) = self.full.as_mut() {
            if full.holding() > 0 {
                self.busy_ms = now;
                if full.flush(now, &mut radio) { return; }
            }
        }
        if self.ring_out(now) { return; }
        let events = due && { let joined = self.state() == State::Joined; self.asking.events(joined, now, POLL_MS as u64) };
        for _ in 0..if events { EVENTS } else { 0 } {
            let Ok(Ok(event)) = radio_call(self.deadline, || wlanfm::event(RADIO)) else { break };
            brought = true;
            self.asking.event_came();
            let Some(full) = self.full.as_mut() else { break };
            let note = full.event(&event_of(&event), now, &mut radio);
            let up = matches!(note, fullmac::Note::Up(_, _));
            say(note);
            if up { if let Some(lent) = &self.lent { self.counters.dropped += ring::forget(&lent.ring) as u64; } self.remember_link(mac(event.bssid)); }
        }
        if let Some(full) = self.full.as_mut() {
            let dropped = full.dropped();
            let (said, said_ms) = self.full_said;
            if dropped != said && (said_ms == 0 || now.saturating_sub(said_ms) >= 60_000) {
                mind::println!("[WLAN] {} FRAMES DROPPED FROM THE FULLMAC QUEUE IN ALL ({} MORE): PAST {} MS, BEHIND {} WAITING, LINK DOWN OR SEND FAILED", dropped, dropped - said, HOLD_MS, HELD_FRAMES);
                self.full_said = (dropped, now);
            }
        }
        if due {
            service_turn::receive_batch(self, || mind::time::monotonic_ns() / 1_000_000, |wlan| { let came = wlan.pump_frame(); brought |= came; came });
            // A full queue stopped the ask, not an empty radio: it is due again as soon as the stack takes a frame.
            self.asking.asked(brought || self.queue.count() == QUEUE, now);
        }
        self.ring_in(now);
        self.say_minute(now);
        if self.deadline.remaining(mind::time::monotonic_ns() / 1_000_000).is_none() { return; }
        let now = mind::time::uptime_ms() as u64;
        if let Some(full) = self.full.as_mut() { say(full.tick(now, &mut Fm(self.deadline), &mut KeptPmk(self.deadline))); }
        self.waiting(now);
    }

    // The ring the stack still uses: one whose lender ended is let go before it is read again.
    fn ring(&mut self, now: u64) -> Option<Ring> {
        if self.lent.as_ref().is_some_and(|l| !mind::process::alive(l.owner)) { self.lent = None; mind::println!("[WLAN] FRAME RING DROPPED: ITS CLIENT ENDED"); }
        self.lent.as_ref().filter(|l| now.saturating_sub(l.kicked) < ring::IDLE_MS).map(|l| l.ring)
    }

    // The stack's frames from its ring to the radio; true once the radio did not answer.
    fn ring_out(&mut self, now: u64) -> bool {
        let Some(shared) = self.ring(now) else { return false };
        let deadline = self.deadline;
        let Some(full) = self.full.as_mut() else { return false };
        let out = ring::send(&shared, full, now, &mut Fm(deadline));
        self.counters.sent += out.sent as u64;
        self.counters.dropped += out.dropped as u64;
        if out.sent > 0 { self.busy_ms = now; }
        if out.dropped > 0 && !core::mem::replace(&mut self.ring_said, true) { mind::println!("[WLAN] {} FRAMES OF THE STACK'S RING NOT SENT: NO LINK, OR NOT A FRAME OF OURS", out.dropped); }
        out.gone
    }

    // The frames received for the stack into its ring.
    fn ring_in(&mut self, now: u64) { if let Some(shared) = self.ring(now) { self.queue.deliver(&shared); } }

    // Frames waiting for the stack: those held here, and one for a ring that holds some, as the wired drivers count (205-NET-0146).
    fn arrived(&self) -> u32 { self.queue.count() as u32 + self.lent.as_ref().is_some_and(|l| l.ring.receiving()) as u32 }

    // A FullMAC station's minute, when frames came: received, dropped, stops for a full queue, highest fill (100004-NET-0109).
    fn say_minute(&mut self, now: u64) {
        let (at, received, dropped, stops) = self.minute;
        if at != 0 && now.saturating_sub(at) < 60_000 { return; }
        let (r, d, s) = (self.counters.received - received, self.counters.dropped - dropped, self.room.stops - stops);
        if at != 0 && (r, d, s) != (0, 0, 0) {
            mind::println!("[WLAN] A MINUTE OF THE STATION'S FRAMES: {} RECEIVED, {} DROPPED, {} STOPS FOR A FULL QUEUE, AT MOST {} OF {} QUEUED", r, d, s, self.room.highest, QUEUE);
        }
        self.minute = (now.max(1), self.counters.received, self.counters.dropped, self.room.stops);
        self.room.highest = self.queue.count();
    }

    // Yield between radio frames; the time slice never shortens a started frame's radio/key-store calls.
    fn pump(&mut self) {
        if self.full.is_some() { return self.pump_full(); }
        if self.backlog.count > 0 { self.flush(); }
        service_turn::receive_batch(self, || mind::time::monotonic_ns() / 1_000_000, |wlan| wlan.pump_frame());
        // Do not advance the station and produce another action when no aggregate radio time remains.
        if self.deadline.remaining(mind::time::monotonic_ns() / 1_000_000).is_none() { return; }
        let now = mind::time::uptime_ms() as u64;
        let mut out = Out::default();
        let _ = self.station.tick(now, &mut out, &mut self.tx);
        self.apply(out);
        self.waiting(now);
    }

    // The clients waiting: for frames, for the scan's end, and a join held for it.
    fn waiting(&mut self, now: u64) {
        let arrived = self.arrived();
        if arrived > 0 {
            for waiter in self.waiters.iter_mut() { if let Some(call) = waiter.take() { let _ = net::reply_wait(call, arrived); } }
        }
        if self.state() != State::Scanning {
            for scan in 0..WAITERS { if let Some(call) = self.scans[scan].take() { let _ = wifi::reply_scan(call, Ok(self.networks().as_slice())); } }
            // The scan ended: a client's join held for it joins from the whole list (550-NET-0098).
            if let Some((call, ssid, passphrase, remember)) = self.held_join.take() {
                let result = self.join(ssid.as_slice(), passphrase.as_str(), remember, now);
                let _ = wifi::reply_join(call, result);
            }
        }
    }

    fn networks(&self) -> List<wifi::Network, 32> {
        let kept = remembered(self.deadline).unwrap_or_default();
        let mut list = List::default();
        for bss in self.heard().iter() {
            let mut n = network(bss);
            n.remembered = kept.as_slice().iter().any(|k| k.ssid.as_slice() == bss.ssid());
            list.push(n);
        }
        list
    }

    fn net(&mut self, request: net::Request, call: wire::Call, badge: u16, sender: u64) {
        let reader = badge & BADGE_COUNTERS != 0;
        let joined = self.state() == State::Joined;
        let info = net::Info { mac: mac64(&self.own), mtu: 1500, link: joined };
        let _ = match request {
            // Until joined the card is absent, so the stack starts DHCP once the link is up.
            net::Request::Info if reader => net::reply_info(call, if joined { Ok(&info) } else { Err(net::Error::NoDevice) }),
            // A link that fell since the stack last looked is told down once, though it is up again (000-NET-0134).
            net::Request::Info => self.seen.look(joined, |up| net::reply_info(call, if up { Ok(&info) } else { Err(net::Error::NoDevice) })),
            net::Request::Counters => net::reply_counters(call, &self.counters),
            net::Request::Offloads => net::reply_offloads(call, 0),
            _ if reader => match request {
                net::Request::Send { .. } => net::reply_send(call, Err(net::Error::Denied)),
                net::Request::Receive => net::reply_receive(call, Err(net::Error::Denied)),
                net::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); net::reply_attach(call, Err(net::Error::Denied)) }
                net::Request::SendPartial { .. } => net::reply_send_partial(call, Err(net::Error::Denied)),
                net::Request::Kick => net::reply_kick(call, Err(net::Error::Denied)),
                _ => wire::reject(wire::Reject::Invalid),
            },
            net::Request::Send { frame } => {
                // Over a FullMAC radio, the Ethernet frame itself, held while the radio is busy (100004-NET-0103).
                let sent = if let Some(full) = self.full.as_mut() {
                    let now = mind::time::uptime_ms() as u64;
                    let sent = full.send(frame, now, &mut Fm(self.deadline));
                    if sent.is_ok() { self.busy_ms = now; }
                    sent
                } else {
                    let mut out = Out::default();
                    let sent = self.station.send(frame, &mut out, &mut self.tx);
                    self.apply(out);
                    sent
                };
                let taken = sent.is_ok();
                if taken { self.counters.sent += 1; }
                let reply = net::reply_send(call, sent.map_err(|e| match e {
                    dot11::Error::NoDevice => net::Error::NoDevice,
                    dot11::Error::Busy if self.full.is_some() => net::Error::Busy,
                    _ => net::Error::Invalid,
                }));
                if self.full.is_some() { self.sends.replies.record(taken, reply.is_ok()); }
                reply
            }
            net::Request::Receive => {
                // Frames the radio holds first, so one that came since the last turn is answered now, not at the next ask.
                // A FullMAC radio only when it is due to be asked (100004-NET-0108): else the stack's ask is answered at once.
                let now = mind::time::uptime_ms() as u64;
                if self.full.is_some() && PASSED.swap(false, core::sync::atomic::Ordering::Relaxed) { self.asking.passed(); }
                let ask = self.full.is_none() || self.asking.due(now, POLL_MS as u64);
                if self.queue.count() == 0 && self.radio && ask && self.deadline.remaining(mind::time::monotonic_ns() / 1_000_000).is_some() {
                    let mut brought = false;
                    for _ in 0..RECEIVE_FIRST { let came = self.pump_frame(); brought |= came; if !came || self.queue.count() > 0 { break; } }
                    if self.full.is_some() { self.asking.asked(brought, now); }
                }
                let mut frame = [0u8; ETHERNET_MAX];
                match self.queue.pop(&mut frame) { Some(len) => net::reply_receive(call, Ok(&frame[..len])), None => net::reply_receive(call, Err(net::Error::Empty)) }
            }
            net::Request::Wait => {
                let arrived = self.arrived();
                if arrived > 0 { net::reply_wait(call, arrived) } else {
                    let mut call = call;
                    match (self.waiters.iter().position(Option::is_none), call.defer()) {
                        (Some(index), Ok(())) => { self.waiters[index] = Some(call); Ok(()) }
                        _ => net::reply_wait(call, 0),
                    }
                }
            }
            // No checksum offload (net.wit 1.0).
            net::Request::SendPartial { .. } => net::reply_send_partial(call, Err(net::Error::Invalid)),
            // The frame ring over a FullMAC radio alone (205-NET-0149); a new one replaces the old, whose mapping goes with it.
            net::Request::Attach { ring } if self.full.is_some() => {
                let result = match Mapping::new(ring) {
                    Ok(mapping) if mapping.len() >= netring::BYTES && mapping.address() % 64 == 0 => {
                        let shared = unsafe { Ring::new(mapping.as_ptr::<u8>()) };
                        self.lent = Some(Lent { _mapping: mapping, ring: shared, owner: sender, kicked: mind::time::uptime_ms() as u64 });
                        mind::println!("[WLAN] FRAME RING ATTACHED: {} SLOTS EACH WAY", netring::SLOTS);
                        Ok(netring::SLOTS as u32)
                    }
                    _ => Err(net::Error::Invalid),
                };
                net::reply_attach(call, result)
            }
            net::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); net::reply_attach(call, Err(net::Error::Invalid)) }
            net::Request::Kick => match self.lent.as_mut() {
                None => net::reply_kick(call, Err(net::Error::Invalid)),
                Some(lent) if lent.owner != sender => net::reply_kick(call, Err(net::Error::Denied)),
                Some(lent) => { lent.kicked = mind::time::uptime_ms() as u64; net::reply_kick(call, Ok(())) }
            },
        };
    }

    fn wifi(&mut self, request: wifi::Request, call: wire::Call, badge: u16) {
        let may_change = badge & BADGE_WIFI_CHANGE == BADGE_WIFI_CHANGE;
        let now = mind::time::uptime_ms() as u64;
        let _ = match request {
            wifi::Request::Scan => {
                let started = self.start_scan(now);
                match started {
                    Err(dot11::Error::NoDevice) => wifi::reply_scan(call, Err(wifi::Error::NoDevice)),
                    // Joining or joined: the list as it stands, without leaving the channel.
                    Err(_) if self.state() != State::Scanning => wifi::reply_scan(call, Ok(self.networks().as_slice())),
                    _ => {
                        let mut call = call;
                        match (self.scans.iter().position(Option::is_none), call.defer()) {
                            (Some(index), Ok(())) => { self.scans[index] = Some(call); Ok(()) }
                            _ => wifi::reply_scan(call, Err(wifi::Error::Busy)),
                        }
                    }
                }
            }
            wifi::Request::Status => wifi::reply_status(call, &self.status()),
            // The catalogue (550-NET-0035, stage B).
            wifi::Request::Countries { from } => wifi::reply_countries(call, Ok(&self.countries(from))),
            wifi::Request::Channels { code } => {
                let result = self.channels_under(code.as_str());
                wifi::reply_channels(call, result.as_ref().map(|l| l.as_slice()).map_err(|e| *e))
            }
            wifi::Request::Country => wifi::reply_country(call, &self.country_status()),
            wifi::Request::CountryOrigin => wifi::reply_country_origin(call, &self.country_origin()),
            wifi::Request::Reader => wifi::reply_reader(call, self.reader.ok_or(wifi::Error::Unsupported)),
            _ if !may_change => match request {
                wifi::Request::Forget { .. } => wifi::reply_forget(call, Err(wifi::Error::Denied)),
                wifi::Request::Leave => wifi::reply_leave(call, Err(wifi::Error::Denied)),
                wifi::Request::SetCountry { .. } => wifi::reply_set_country(call, Err(wifi::Error::Denied)),
                _ => wifi::reply_join(call, Err(wifi::Error::Denied)),
            },
            wifi::Request::SetCountry { code } => {
                let result = self.set_country(code.as_str());
                wifi::reply_set_country(call, result.as_ref().map_err(|e| *e))
            }
            // A join from half a scan takes what it heard first: on the Ryzen the 2.4 GHz access point, before the scan
            // reached channel 100 (550-NET-0098). So it waits for the scan's end; an automatic try's scan becomes its own.
            wifi::Request::Join { ssid, passphrase, remember } if self.radio && self.state() == State::Scanning => {
                let mut call = call;
                if self.held_join.is_some() || call.defer().is_err() { wifi::reply_join(call, Err(wifi::Error::Busy)) } else {
                    if let Some(Try::Scanning(number)) = self.trying.take() { mind::println!("[WLAN] AUTO-JOIN: TRY {} ENDED BY A CLIENT'S JOIN", number); }
                    self.auto.idle(now);
                    mind::println!("[WLAN] A CLIENT'S JOIN OF {} WAITS FOR THE SCAN UNDER WAY TO END", Name(ssid.as_slice()));
                    self.held_join = Some((call, ssid, passphrase, remember));
                    Ok(())
                }
            }
            wifi::Request::Join { ssid, passphrase, remember } => wifi::reply_join(call, self.join(ssid.as_slice(), passphrase.as_str(), remember, now)),
            wifi::Request::Leave => {
                self.leave_station();
                // The user's word: no automatic join until the station next joins a network, and nothing held.
                self.auto.left();
                self.trying = None;
                self.held = None;
                if let Some((waiting, ..)) = self.held_join.take() { let _ = wifi::reply_join(waiting, Err(wifi::Error::Busy)); }
                mind::println!("[WLAN] LEFT THE NETWORK: NO AUTOMATIC JOIN UNTIL THE NEXT ONE");
                wifi::reply_leave(call, Ok(()))
            }
            wifi::Request::Forget { ssid } => {
                let forgotten = match self.deadline.call(|| keystore::wifi_forget(KEYSTORE, ssid.as_slice())) { Ok(Ok(found)) => Ok(found), _ => Err(wifi::Error::Unsupported) };
                // A network held since a client's join is forgotten too (801-NET-0084).
                let dropped = self.held.as_ref().is_some_and(|h| h.ssid() == ssid.as_slice());
                if dropped { self.held = None; }
                let pending = self.offered.as_ref().and_then(Option::as_ref).is_some_and(|h| h.ssid() == ssid.as_slice());
                if pending { self.leave_station(); }
                let waiting = self.held_join.as_ref().is_some_and(|(_, name, ..)| name.as_slice() == ssid.as_slice());
                if waiting {
                    if let Some((call, ..)) = self.held_join.take() { let _ = wifi::reply_join(call, Err(wifi::Error::Busy)); }
                }
                let forgotten = forgotten.map(|found| found || dropped || pending || waiting);
                if forgotten == Ok(true) { mind::println!("[WLAN] FORGOT {}", Name(ssid.as_slice())); }
                wifi::reply_forget(call, forgotten)
            }
        };
    }

    // Check room without replacing a working key. The candidate remains local through the handshake.
    fn secret(&self, ssid: &[u8], passphrase: &str, remember: bool) -> Result<Secret, wifi::Error> {
        if passphrase.is_empty() { return Err(wifi::Error::Invalid); }
        if remember {
            let names = remembered(self.deadline).map_err(|_| wifi::Error::Unsupported)?;
            if !remember::room(ssid, names.as_slice().iter().map(|n| n.ssid.as_slice())) {
                return Err(wifi::Error::Unsupported);
            }
        }
        let bytes = passphrase.as_bytes();
        wpa::keys::psk_hex(bytes).or_else(|| wpa::keys::pmk(bytes, ssid)).map(Secret::Pmk).ok_or(wifi::Error::Invalid)
    }

    fn radio_lost(&mut self) {
        self.offered = None;
        if let Some((waiting, ..)) = self.held_join.take() { let _ = wifi::reply_join(waiting, Err(wifi::Error::NoDevice)); }
        if let Some(full) = self.full.as_mut() { full.radio_lost(); } else { self.station.radio_lost(); }
    }

    // Consume a pending request exactly once, before another radio event can change the BSS.
    fn remember_link(&mut self, bssid: [u8; 6]) {
        let Some(Some(held)) = self.offered.as_ref() else { return };
        if !held.pending() { return; }
        if DRIVER_ENDED.load(Ordering::Relaxed) || FRESH.load(Ordering::Relaxed) != 0 || self.restarted.is_some() || self.again.is_some() {
            if let Some(full) = self.full.as_mut() { full.remembered(false); } else { self.station.remembered(false); }
            self.radio_lost();
            return;
        }
        let mut why = "DIFFERENT OR MISSING BSSID";
        let kept = self.network().is_some_and(|bss| held.confirm(bss.ssid(), bssid, |ssid, pmk| {
            match self.deadline.call(|| keystore::wifi_remember(KEYSTORE, ssid, pmk)) {
                Ok(Ok(())) => true,
                // It has the network, and could not write it: a boot on trial, say (550-NET-0153).
                Ok(Err(keystore::Error::NoKey)) => { why = "KEYSTORE KEEPS IT FOR THIS BOOT ONLY"; false }
                Ok(Err(_)) => { why = "KEYSTORE REFUSED"; false }
                Err(_) => { why = "KEYSTORE DID NOT ANSWER"; false }
            }
        }));
        if kept { mind::println!("[WLAN] {} REMEMBERED BY KEYSTORE AFTER ITS HANDSHAKE", Name(held.ssid())); }
        else { mind::println!("[WLAN] {} NOT REMEMBERED: {}", Name(held.ssid()), why); }
        self.offered = None;
        self.held = None;
        if let Some(full) = self.full.as_mut() { full.remembered(kept); } else { self.station.remembered(kept); }
    }

    fn join(&mut self, ssid: &[u8], passphrase: &str, remember: bool, now: u64) -> Result<(), wifi::Error> {
        if !self.radio { return Err(wifi::Error::NoDevice); }
        // A client's join ends an automatic try, and the next try waits a first wait, so the client's outcome is the
        // station's for a while. A join that came during a scan waited for its end (550-NET-0098), so none runs now.
        if let Some(Try::Scanning(_)) = self.trying.take() {
            if self.state() == State::Scanning { self.leave_station(); }
        }
        self.auto.idle(now);
        let secret = match self.join_kept(ssid, passphrase, remember, now) {
            Ok(secret) => secret,
            Err(error) => {
                if self.state() != State::Joining { self.offered = None; }
                return Err(error);
            }
        };
        // One keystore does not keep is held once it joins (801-NET-0084).
        let target = if remember { Some(self.network().map_or([0; 6], |b| b.bssid)) } else { None };
        self.offered = Some(Held::new(ssid, secret, target));
        self.joining = self.network().map(|b| (b.bssid, b.channel));
        Ok(())
    }

    // A client's join: a passphrase, or a network keystore keeps, over WPA2 alone; neither, an open network alone
    // (801-NET-0084). The key it joins with comes back.
    fn join_kept(&mut self, ssid: &[u8], passphrase: &str, remember: bool, now: u64) -> Result<Option<Secret>, wifi::Error> {
        let kept = passphrase.is_empty() && !remember && self.kept(ssid);
        let secret = if !passphrase.is_empty() || remember || kept {
            if self.heard().best_of(ssid, Security::Wpa2).is_none() {
                let named = self.heard().iter().any(|b| b.ssid() == ssid);
                return Err(if named { wifi::Error::Unsupported } else { wifi::Error::NotFound });
            }
            // Without RDRAND there is no SNonce to trust: fail closed (issue 103).
            if self.no_random() { mind::println!("[WLAN] NO {}: WPA2 REFUSED", mind::random::source()); return Err(wifi::Error::Unsupported); }
            Some(if kept { Secret::Kept } else { self.secret(ssid, passphrase, remember)? })
        } else {
            // An open network has no key to remember.
            None
        };
        self.join_with(ssid, secret, &[], now)?;
        Ok(secret)
    }

    // The station joins `ssid` with `secret`, none for an open network.
    fn join_with(&mut self, ssid: &[u8], secret: Option<Secret>, avoid: &[[u8; 6]], now: u64) -> Result<(), wifi::Error> {
        if secret.is_some() && self.no_random() { mind::println!("[WLAN] NO {}: WPA2 REFUSED", mind::random::source()); return Err(wifi::Error::Unsupported); }
        match self.join_station(ssid, secret, avoid, now) {
            Ok(()) => { mind::println!("[WLAN] JOINING {} ON CHANNEL {}", Name(ssid), self.network().map_or(0, |b| b.channel)); Ok(()) }
            Err(dot11::Error::NotFound) => Err(wifi::Error::NotFound),
            Err(dot11::Error::Unsupported) => Err(wifi::Error::Unsupported),
            Err(dot11::Error::Busy) => Err(wifi::Error::Busy),
            // A FullMAC radio's join (100004-NET-0103): keystore gave no PMK, or the radio is not there.
            Err(dot11::Error::NoKey) => { mind::println!("[WLAN] KEYSTORE GAVE NO PMK FOR {}: NOT JOINED", Name(ssid)); Err(wifi::Error::Unsupported) }
            Err(dot11::Error::NoDevice) => Err(wifi::Error::NoDevice),
            Err(_) => Err(wifi::Error::Invalid),
        }
    }

    // Whether WPA2 is refused for want of a random source (issue 103): the station's SNonce needs one; over a FullMAC radio
    // the firmware's supplicant draws its own, so the station needs none (100004-NET-0103).
    fn no_random(&self) -> bool { self.full.is_none() && !mind::random::available() }

    // The access point a try or a client's join was joining set aside for auto::SET_ASIDE_MS, so that the next try takes
    // another of the same network first (550-NET-0097); `why` goes into the log.
    fn set_aside_joining(&mut self, now: u64, why: &str) {
        let Some((b, channel)) = self.joining.take() else { return };
        self.set_aside.add(b, now);
        mind::println!("[WLAN] AUTO-JOIN: THE ACCESS POINT {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} ON CHANNEL {} TRIED LAST FOR {} MIN ({}): THE NETWORK'S OTHERS GO FIRST",
                       b[0], b[1], b[2], b[3], b[4], b[5], channel, auto::SET_ASIDE_MS / 60_000, why);
    }

    // Whether keystore keeps `ssid` (no when it does not answer).
    fn kept(&self, ssid: &[u8]) -> bool { remembered(self.deadline).unwrap_or_default().as_slice().iter().any(|k| k.ssid.as_slice() == ssid) }

    // The networks keystore keeps; a failure is logged once until it answers again, and the automatic join waits its
    // first wait, as with none kept (801-NET-0083).
    fn remembered(&mut self) -> List<keystore::WifiNetwork, 16> {
        match remembered(self.deadline) {
            Ok(list) => { if core::mem::replace(&mut self.keystore_failed, false) { mind::println!("[WLAN] AUTO-JOIN: KEYSTORE ANSWERS AGAIN, {} NETWORKS KEPT", list.as_slice().len()); } list }
            Err(why) => {
                if !core::mem::replace(&mut self.keystore_failed, true) { mind::println!("[WLAN] AUTO-JOIN WAITS: KEYSTORE {} FOR THE REMEMBERED NETWORKS, ASKED AGAIN IN {} S", why, auto::FIRST_MS / 1000); }
                List::default()
            }
        }
    }

    // The automatic join (550-NET-0041): when the station is not joined, a scan, then the remembered network heard, or
    // the one a client joined this boot (801-NET-0084), the one last joined first, else the strongest; the held key
    // first, else the kept one. Each try ends in one line of the log.
    fn auto_join(&mut self, now: u64) {
        // The first scan decides the country before anything is joined.
        if self.first { return; }
        let state = self.state();
        if state == State::Joined {
            // A client's join that joined: its network is held from now on, unless keystore keeps it (801-NET-0084).
            if !self.offered.as_ref().and_then(Option::as_ref).is_some_and(Held::pending) {
                if let Some(next) = self.offered.take() { self.held = next; }
            }
            if let Some(Try::Joining(name, len, number)) = self.trying.take() {
                mind::println!("[WLAN] AUTO-JOIN {}: JOINED (TRY {})", Name(&name[..len]), number);
            }
            if let Some(bss) = self.network().copied() { let s = bss.ssid(); self.previous.0[..s.len()].copy_from_slice(s); self.previous.1 = s.len(); }
            self.joining = None;
            self.set_aside.clear();
            self.auto.joined();
            self.try_began = now;
            self.nothing_kept = false;
            return;
        }
        // A client's join that ended without joining: nothing of it is held, and an access point that never answered it, or
        // refused it, waits behind the network's others in the tries after it (550-NET-0101).
        if state != State::Joining && self.offered.take().is_some() {
            match self.reason() {
                Reason::NoAnswer => self.set_aside_joining(now, "A CLIENT'S JOIN GOT NO ANSWER"),
                Reason::Refused => self.set_aside_joining(now, "A CLIENT'S JOIN WAS REFUSED"),
                _ => self.joining = None,
            }
        }
        match self.trying {
            Some(Try::Scanning(number)) if state != State::Scanning => {
                self.trying = None;
                let kept = self.remembered();
                let heard = self.heard().iter().filter(|b| matches!(b.security, Security::Wpa2 | Security::Open)).map(|b| (b.ssid(), b.weakness));
                let held = self.held.as_ref().map_or(&[][..], Held::ssid);
                let mut name = ([0u8; 32], 0);
                if let Some(ssid) = auto::choose(heard, |s| s == held || kept.as_slice().iter().any(|k| k.ssid.as_slice() == s), &self.previous.0[..self.previous.1]) {
                    name.0[..ssid.len()].copy_from_slice(ssid);
                    name.1 = ssid.len();
                }
                if name.1 == 0 {
                    let wait = self.auto.ended(now) / 1000;
                    let joined = if self.held.is_some() { " OR JOINED THIS BOOT" } else { "" };
                    mind::println!("[WLAN] AUTO-JOIN: NO REMEMBERED NETWORK{} HEARD, {} KEPT (TRY {}), AGAIN IN {} S", joined, kept.as_slice().len(), number, wait);
                    return;
                }
                // The held key of the network a client joined, else keystore's: a key joins a WPA2 access point alone.
                let secret = match self.held.as_ref().filter(|h| h.ssid() == &name.0[..name.1]) {
                    Some(held) => { mind::println!("[WLAN] AUTO-JOIN {}: THE NETWORK A CLIENT JOINED THIS BOOT, NOT REMEMBERED (TRY {})", Name(&name.0[..name.1]), number); held.secret() }
                    None => Some(Secret::Kept),
                };
                let mut avoid = [[0u8; 6]; auto::SET_ASIDE];
                let set = self.set_aside.at(now, &mut avoid);
                match self.join_with(&name.0[..name.1], secret, &avoid[..set], now) {
                    Ok(()) => {
                        self.joining = self.network().map(|b| (b.bssid, b.channel));
                        self.trying = Some(Try::Joining(name.0, name.1, number));
                    }
                    Err(error) => {
                        let wait = self.auto.ended(now) / 1000;
                        mind::println!("[WLAN] AUTO-JOIN {}: {:?} (TRY {}), AGAIN IN {} S", Name(&name.0[..name.1]), error, number, wait);
                    }
                }
            }
            Some(Try::Joining(name, len, number)) if state != State::Joining => {
                self.trying = None;
                let reason = self.reason();
                let wait = self.auto.ended(now) / 1000;
                mind::println!("[WLAN] AUTO-JOIN {}: {} (TRY {}), AGAIN IN {} S", Name(&name[..len]), said(reason), number, wait);
                // An access point that never answered, or refused the station, waits behind the network's others.
                if matches!(reason, Reason::NoAnswer | Reason::Refused) { self.set_aside_joining(now, said(reason)); } else { self.joining = None; }
            }
            Some(_) => {}
            // A client's scan, or the station's own rejoin of a network just lost, goes first.
            None if !self.radio || !self.auto.due(now) || matches!(state, State::Scanning | State::Joining) => {}
            None => {
                let kept = self.remembered();
                let nothing = kept.is_empty() && self.held.is_none();
                let told = core::mem::replace(&mut self.nothing_kept, nothing && !self.keystore_failed);
                if nothing {
                    // Said once a loss (DRV, 2026-11-14): the Ryzen was silent three hours with nothing kept.
                    if self.nothing_kept && !told { mind::println!("[WLAN] AUTO-JOIN: NO REMEMBERED NETWORK; A JOIN NEEDS THE USER"); }
                    self.auto.idle(now);
                    return;
                }
                // A remembered network is WPA2's: without a random source its handshake is refused (issue 103), so no try.
                if self.no_random() && self.held.as_ref().is_none_or(|h| h.pmk.is_some()) {
                    mind::println!("[WLAN] AUTO-JOIN OFF: NO {}, WHICH A REMEMBERED NETWORK'S HANDSHAKE NEEDS", mind::random::source());
                    self.auto.left();
                    return;
                }
                let number = self.auto.begin(now);
                self.try_began = now;
                match self.start_scan(now) {
                    Ok(()) => self.trying = Some(Try::Scanning(number)),
                    Err(error) => {
                        let wait = self.auto.ended(now) / 1000;
                        mind::println!("[WLAN] AUTO-JOIN: NO SCAN, {:?} (TRY {}), AGAIN IN {} S", error, number, wait);
                    }
                }
            }
        }
    }

    fn status(&self) -> wifi::Status {
        let state = match self.state() {
            State::Off => wifi::State::Off, State::Scanning => wifi::State::Scanning, State::Joining => wifi::State::Joining,
            State::Joined => wifi::State::Joined, State::Failed => wifi::State::Failed,
        };
        let reason = match self.reason() {
            Reason::None => wifi::Reason::None, Reason::WrongPassphrase => wifi::Reason::WrongPassphrase, Reason::NoAnswer => wifi::Reason::NoAnswer,
            Reason::Refused => wifi::Reason::Refused, Reason::NotFound => wifi::Reason::NotFound, Reason::Unsupported => wifi::Reason::Unsupported,
            Reason::Lost => wifi::Reason::Lost,
        };
        let mut status = wifi::Status { state, reason, ..Default::default() };
        if let Some(bss) = self.network() {
            let n = network(bss);
            (status.ssid, status.bssid, status.channel, status.weakness) = (n.ssid, n.bssid, n.channel, n.weakness);
            // A FullMAC radio does not say its rate (wlanfm.wit 1.0): 0, unknown.
            if state == wifi::State::Joined && self.full.is_none() { status.rate = self.station.data_rate(); }
        }
        status
    }
}

// A country's code as a client gave it: two capital letters, or `00` where `world` allows it.
fn code_of(code: &str, world: bool) -> Result<[u8; 2], wifi::Error> {
    let bytes: [u8; 2] = code.as_bytes().try_into().map_err(|_| wifi::Error::Invalid)?;
    if bytes == *b"00" { return if world { Ok(bytes) } else { Err(wifi::Error::Invalid) }; }
    if !bytes.iter().all(u8::is_ascii_uppercase) { return Err(wifi::Error::Invalid); }
    Ok(bytes)
}

fn wire_text<const N: usize>(text: &str) -> Option<mind::idl::codec::Text<N>> { mind::idl::codec::Text::new(text) }

// Why the station failed or lost its network, for the log.
fn said(reason: Reason) -> &'static str {
    match reason {
        Reason::WrongPassphrase => "WRONG PASSPHRASE", Reason::NoAnswer => "NO ANSWER", Reason::Refused => "REFUSED",
        Reason::NotFound => "NOT FOUND", Reason::Unsupported => "UNSUPPORTED", Reason::Lost => "LOST", Reason::None => "LEFT",
    }
}

fn network(bss: &Bss) -> wifi::Network {
    let mut ssid = List::default();
    for &b in bss.ssid() { ssid.push(b); }
    let security = match bss.security {
        Security::Open => wifi::Security::Open, Security::Wep => wifi::Security::Wep, Security::Wpa2 => wifi::Security::Wpa2,
        Security::Wpa3 => wifi::Security::Wpa3, Security::Enterprise => wifi::Security::Enterprise, Security::Other => wifi::Security::Other,
    };
    wifi::Network { ssid, bssid: mac64(&bss.bssid), channel: bss.channel, weakness: bss.weakness, security, remembered: false }
}

// An SSID for the log: printable ASCII as it is, any other byte as '?'.
struct Name<'a>(&'a [u8]);
impl core::fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for &b in self.0 { write!(f, "{}", if (0x20..0x7F).contains(&b) { b as char } else { '?' })?; }
        Ok(())
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("wlan — the 802.11 station (a service): joins Wi-Fi networks through a radio's wlanhw.wit client, or a FullMAC radio's wlanfm.wit client (argument `fullmac`), and is the network stack's card for them.");
    // Without a radio's client (started by hand, not by init with a radio) there is nothing to drive.
    if mind::dev::cap_info(RADIO.0).0 != mind::abi::CAP_KIND_ENDPOINT { mind::println!("[WLAN] NO RADIO: NOTHING TO DRIVE"); mind::process::exit_with(1) }
    // `init` names a FullMAC radio (`bcm_fmac`) with the word `fullmac` (100004-NET-0103); without it the radio is SoftMAC.
    let fullmac = mind::process::args_str().split_whitespace().any(|word| word == "fullmac");
    let mut wlan = Wlan { station: Station::new([0; 6], &[], false), busy_ms: 0, asking: service_turn::Asking::default(),
                          backlog: Backlog { frames: alloc::vec![0; HELD_FRAMES * FRAME_MAX], slots: [(0, 0, false, 0); HELD_FRAMES], head: 0, count: 0, dropped: 0, said: 0, said_ms: 0 }, deadline: Deadline::after(0, 0), radio: false, own: [0; 6], tx: [0; FRAME_MAX], rx: [0; ETHERNET_MAX],
                          radio_frame: [0; FRAME_MAX + RADIO_HEADER],
                          queue: ring::Queue::new(), lent: None, ring_said: false, counters: net::Counters::default(),
                          waiters: [const { None }; WAITERS], scans: [const { None }; WAITERS], auto: auto::Auto::new(), trying: None, previous: ([0; 32], 0), joining: None, set_aside: auto::SetAside::new(), held_join: None,
                          channels: ([0; catalogue::CHANNELS], 0), chosen: None, kept: false, running: None, confirmed: false, refused: false, first: false,
                          reader: mind::ipc::mint_badged(Endpoint::SERVICE.0, mind::abi::CAP_WRITE | mind::abi::CAP_GRANT, BADGE_WIFI).ok(), tuned: false, checked: 0, restarted: None,
                          tuned_to: 0, again: None, had_radio: false, seen: seen::Seen::default(), try_began: 0, nothing_kept: false, keystore_failed: false,
                          held: None, offered: None, full: fullmac.then(|| Box::new(fullmac::Station::new([0; 6], &[]))), full_said: (0, 0), room: service_turn::Room::default(), minute: (0, 0, 0, 0), pieces: (0, 0),
                          sends: fullmac::SendMinutes::default() };
    if wlan.reader.is_none() { mind::println!("[WLAN] NO READING CLIENT: THE STATION'S ENDPOINT HAS NO RIGHT TO BADGE (wifi.wit's reader answers unsupported)"); }
    let mut scratch = [0u8; net::REQUEST_MAX];
    let mut last = State::Off;
    let (mut asked, mut waited) = (0u64, false);
    // A FullMAC radio's `wait` is held by a thread, so that an event or a frame is read when it comes (205-NET-0146); an event alone
    // answers it with no frames.
    let mut waits = HeldWaits::<1>::new(Endpoint::SERVICE, BADGE_WIFI_LOOP, |_| wlanfm::wait(RADIO).map(|frames| if frames == 0 { EVENT.store(true, Ordering::Release) }).is_ok());
    let mut woken = false;
    loop {
        let now = mind::time::uptime_ms() as u64;
        // Pump and client dispatch share the remaining time, including radio and key-store calls.
        wlan.deadline = Deadline::after(mind::time::monotonic_ns() / 1_000_000, RADIO_MS);
        if wlan.watch(now) { (asked, waited) = (0, false); }
        let joined = wlan.state() == State::Joined; wlan.seen.turn(joined);
        if !wlan.radio && (asked == 0 || now - asked >= RADIO_MS as u64) {
            asked = now.max(1);
            // The radio's `info` over the interface it serves: whether it answered one.
            let ask = Deadline::after(mind::time::monotonic_ns() / 1_000_000, if wlan.had_radio { ASK_MS } else { RADIO_MS });
            let answer = if wlan.full.is_some() { radio_call(ask, || wlanfm::info(RADIO)).map(|info| info.map(|info| wlan.full_up(&info)).is_ok()) }
                         else { radio_call(ask, || wlanhw::info(RADIO)).map(|info| info.map(|info| wlan.radio_up(&info)).is_ok()) };
            match answer {
                Ok(true) => {}
                Err(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)) => if !core::mem::replace(&mut waited, true) {
                    if wlan.had_radio {
                        mind::println!("[WLAN] THE RADIO HAS NOT ANSWERED AGAIN IN {} MS: SERVING WITHOUT IT, ASKING EVERY {} S", ASK_MS, RADIO_MS / 1000);
                    } else {
                        mind::println!("[WLAN] THE RADIO HAS NOT ANSWERED IN {} S: SERVING WITHOUT IT, ASKING AGAIN", RADIO_MS / 1000);
                    }
                },
                // A radio that answered before, whose driver init starts again: asked again, as one that does not answer (801-NET-0083).
                Err(mind::sys::Error::Peer) if wlan.had_radio => if !core::mem::replace(&mut waited, true) {
                    mind::println!("[WLAN] THE RADIO'S DRIVER IS NOT THERE: SERVING WITHOUT IT, ASKING AGAIN");
                },
                // No device, another major version of wlanhw.wit (wlanfm.wit), or a client that fails: nothing to drive.
                _ => {
                    let (name, major) = if wlan.full.is_some() { ("WLANFM", wlanfm::VERSION.0) } else { ("WLANHW", wlanhw::VERSION.0) };
                    mind::println!("[WLAN] NO RADIO: NOTHING TO DRIVE (NO DEVICE, OR NOT A {} {}.X RADIO)", name, major);
                    mind::process::exit_with(1)
                }
            }
        }
        let busy = now.saturating_sub(wlan.busy_ms) < BUSY_MS || wlan.holding() > 0 || wlan.lent.as_ref().is_some_and(|l| l.ring.sending());
        if waits.want(0, wlan.radio && wlan.full.is_some()).is_err() { mind::println!("[WLAN] NO THREAD FOR THE RADIO'S WAIT: ASKED EVERY {} MS", POLL_MS); }
        AWAITED.store(woken && !waits.held(0), Ordering::Relaxed);
        let mut received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, if busy { BUSY_POLL_MS } else { POLL_MS });
        if received.as_ref().is_ok_and(|request| waits.take(request)) { wlan.asking.woken(EVENT.swap(false, Ordering::Acquire)); wlan.asking.told(); received = Err(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)); }
        // Dispatch accepted calls before bulk work; a long handler cannot renew the shared two-second deadline.
        service_turn::run(&mut wlan, received, |wlan, received| {
            let Ok(request) = received else { return };
            let (badge, sender) = (request.badge, request.sender);
            if badge & BADGE_WIFI != 0 {
                match wifi::decode(&request, RECEIVED_CAP) {
                    Ok((request, call)) => wlan.wifi(request, call, badge),
                    Err(reason) => if request.is_call { let _ = wire::reject(reason); },
                }
            } else {
                match net::decode(&request, RECEIVED_CAP, &mut scratch) {
                    Ok((request, call)) => wlan.net(request, call, badge, sender),
                    Err(reason) => if request.is_call { let _ = wire::reject(reason); },
                }
            }
        }, |wlan| wlan.radio && wlan.deadline.remaining(mind::time::monotonic_ns() / 1_000_000).is_some(), Wlan::pump);
        // Answered once the radio was asked and while there is room: a full queue leaves its frames in the radio, and the thread here.
        if waits.held(0) && wlan.queue.count() < QUEUE { if let Some(brought) = wlan.asking.told() {
            if brought && !core::mem::replace(&mut woken, true) { mind::println!("[WLAN] WOKEN BY THE RADIO WHEN AN EVENT OR A FRAME COMES"); }
            waits.read(0, brought);
        } }
        // Each with a deadline of its own: a turn whose radio calls spent theirs still checks the radio and the automatic
        // join, which a hung radio would otherwise starve for ever without a line (801-NET-0083).
        wlan.deadline = Deadline::after(mind::time::monotonic_ns() / 1_000_000, RADIO_MS);
        wlan.radio_restarted(mind::time::uptime_ms() as u64);
        wlan.deadline = Deadline::after(mind::time::monotonic_ns() / 1_000_000, RADIO_MS);
        wlan.auto_join(mind::time::uptime_ms() as u64);
        let state = wlan.state();
        if last == State::Scanning && state != State::Scanning { wlan.scanned(); }
        let state = wlan.state();
        if state != last {
            let reason = wlan.reason();
            let shown = (state == State::Failed && reason != Reason::None) || reason == Reason::Lost;
            mind::println!("[WLAN] {:?}{}{}", state, if shown { ": " } else { "" }, if shown { said(reason) } else { "" });
            last = state;
        }
    }
}
