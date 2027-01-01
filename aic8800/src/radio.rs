//! The AIC8800D80 as a wlanfm 1.1 radio (205-DRV-0141). The firmware scans, authenticates and associates
//! (SM_CONNECT_REQ with the host's control port); its firmware has no supplicant for the station's PMK, so this host
//! driver runs the WPA2-PSK exchange with NET's `wpa` supplicant, as wlanfm 1.1 allows (100005-MOB-0057). All or nothing:
//! each answer is sent and confirmed before any key, the keys go in with MM_KEY_ADD_REQ and are confirmed, the port
//! opens with ME_SET_CONTROL_PORT_REQ, and only then is the link up. A leave, a refusal, a timeout or any failed step
//! removes the firmware's keys, disassociates where associated, and wipes the PMK and the handshake before another join;
//! a cleanup the firmware does not confirm leaves the radio refusing joins. Scans are passive: every channel asked for
//! is listen-only until the station applies a country; then the channels it may send on are probed actively with the
//! wildcard SSID. Host-tested against the chip's model (aic8800/src/radio/tests.rs); nothing here is the chip's own
//! behaviour on a board (MC-12.1).
use crate::bus::{self, Record, Sdio};
use crate::msg::{self, Channel, Control};
use crate::queue::{self, Queue};
use crate::reorder::{self, Reorder};
use crate::{data, scan};
use dot11::scan::{own_rsne, security, Security as RsnSecurity};
use wpa::handshake::{Supplicant, REPLY_MAX};
use zeroize::{Zeroize, Zeroizing};

pub const HEARD_MAX: usize = 48;
/// The RSN and WPA elements kept of a network; a longer one keeps its first bytes and its own length byte.
pub const ELEMENT_MAX: usize = 80;
pub const EVENTS_MAX: usize = 8;
/// The bytes received frames are kept in until the station takes them. While a longest read has no room there the chip is
/// not read, and keeps what it has.
pub const FRAMES_BYTES: usize = 384 * 1024;
pub const CHANNELS_MAX: usize = 64;
/// The longest EAPOL frame taken from the access point.
pub const EAPOL_MAX: usize = 512;
/// The radio's own deadline for a join (wlanfm's `timeout`), and for a scan the firmware does not end.
pub const JOIN_NS: u64 = 10_000_000_000;
pub const SCAN_NS: u64 = 10_000_000_000;
/// How long an EAPOL answer's transmit confirm is waited for.
pub const CONFIRM_NS: u64 = 1_000_000_000;
/// SM_CONNECT_IND's status where the firmware ended the join itself, with no BSS named: no access point's refusal (205-DRV-0194).
pub const NOT_ANSWERED: u16 = 1;
/// 802.11 reason 3: the station leaves.
pub const REASON_LEAVING: u16 = 3;
const EAPOL: [u8; 2] = [0x88, 0x8E];
/// The lines a join may say of its records and steps (205-KRN-0400's board trial): no key, PMK or MIC, only kinds,
/// lengths, flags and statuses.
pub const TRACE_MAX: u16 = 96;
/// Where those lines go: the driver's log on the board, nowhere in the host tests.
pub type Note = fn(core::fmt::Arguments);

/// Why a request was refused (wlanfm's error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { NoDevice, Busy, Empty, Invalid, Unsupported, Failed }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security { Open, Wpa2Psk, Wpa2PskTkipGroup }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened { ScanDone, LinkUp, LinkDown }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause { None, Left, NotFound, Refused, Handshake, Deauthenticated, Disassociated, Lost, Timeout }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Happening { pub happened: Happened, pub bssid: [u8; 6], pub channel: u8, pub cause: Cause, pub reason: u16 }

/// A network the last scan heard, as wlanfm's `heard` takes it; signal as minus dBm, 0 not measured.
#[derive(Clone, Copy, Debug)]
pub struct Bss { pub bssid: [u8; 6], pub ssid: [u8; 32], pub ssid_len: usize, pub channel: u8, pub signal: u8, pub privacy: bool, pub rsn: [u8; ELEMENT_MAX], pub rsn_len: usize, pub wpa: [u8; ELEMENT_MAX], pub wpa_len: usize }
pub const NO_BSS: Bss = Bss { bssid: [0; 6], ssid: [0; 32], ssid_len: 0, channel: 0, signal: 0, privacy: false, rsn: [0; ELEMENT_MAX], rsn_len: 0, wpa: [0; ELEMENT_MAX], wpa_len: 0 };
impl Bss {
    pub fn ssid(&self) -> &[u8] { &self.ssid[..self.ssid_len] }
    pub fn rsn(&self) -> &[u8] { &self.rsn[..self.rsn_len] }
    pub fn wpa(&self) -> &[u8] { &self.wpa[..self.wpa_len] }
}

/// The radio's facts for wlanfm's `info`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info { pub mac: [u8; 6], pub bands: u8, pub channels: [u8; CHANNELS_MAX], pub channels_len: usize, pub supported: [u8; CHANNELS_MAX], pub supported_len: usize, pub channel: u8 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    Idle,
    /// SM_CONNECT_REQ confirmed; SM_CONNECT_IND awaited.
    Joining { bssid: [u8; 6], channel: u8, wpa: bool, since: u64 },
    /// Associated; the exchange under way with the access point, station `sta` in the firmware.
    Keys { ap: [u8; 6], channel: u8, sta: u8, since: u64 },
    Up { ap: [u8; 6], channel: u8, sta: u8 },
}

/// What arrives from the chip, kept apart from the bus so that a record is taken while a request awaits its confirm.
struct State<'b> {
    mac: [u8; 6],
    heard: [Bss; HEARD_MAX],
    heard_len: usize,
    scanning: Option<u64>,
    link: Link,
    events: [Option<Happening>; EVENTS_MAX],
    /// The data frames for the station, and before them those that wait for one sent again; the clock's word at the last read.
    inbox: Inbox<'b>,
    early: Reorder<'b>,
    now: u64,
    /// The association is WPA2's: a data frame that no key protected is not taken; so many were not.
    sealed: bool,
    bare: u32,
    /// How the last data frame of the association came over the air.
    rate: Option<data::Rate>,
    eapol: [u8; EAPOL_MAX],
    eapol_len: usize,
    connected: Option<msg::Connected>,
    left: Option<u16>,
    /// The firmware associated with another BSS than the joined one: this association's keys are not that one's.
    moved: bool,
    confirmed: Option<(u32, u32)>,
    scan_end: bool,
    note: Note,
    traced: u16,
}

// The frames of the association that are for this station, in the order they are given to it.
struct Inbox<'b> { mac: [u8; 6], frames: Queue<'b>, aggregates: u32 }

impl Inbox<'_> {
    fn take(&mut self, record: &[u8]) {
        let Ok(frames) = data::receive(record) else { return };
        self.aggregates = self.aggregates.saturating_add(frames.aggregate as u32);
        // An EAPOL frame came here inside an aggregate alone: the exchange's are frames of their own.
        for rx in frames { if rx.ethertype != EAPOL && (rx.dst == self.mac || rx.dst[0] & 1 != 0) { self.frames.push(&rx); } }
    }
}

impl State<'_> {
    // One line of the join's trace, up to TRACE_MAX a join.
    fn trace(&mut self, args: core::fmt::Arguments) {
        if self.traced < TRACE_MAX { self.traced += 1; (self.note)(args); }
    }

    fn push(&mut self, h: Happening) {
        if let Some(slot) = self.events.iter_mut().find(|e| e.is_none()) { *slot = Some(h); }
        else { self.events.rotate_left(1); self.events[EVENTS_MAX - 1] = Some(h); }
    }

    // One record from the chip.
    fn take(&mut self, record: Record<'_>) {
        let joining = matches!(self.link, Link::Joining { .. } | Link::Keys { .. });
        match record {
            Record::Message(bytes) => {
                let Ok(m) = msg::message(bytes) else { return };
                if joining { self.trace(format_args!("JOIN TRACE: MESSAGE {:#06x}, {} BYTES", m.id, m.param.len())); }
                match m.id {
                    msg::SCANU_RESULT_IND if self.scanning.is_some() => { if let Ok(h) = scan::result(m.param) { self.heard(&h); } }
                    msg::SCANU_START_CFM if self.scanning.is_some() => self.scan_end = true,
                    msg::SM_CONNECT_IND => match msg::connect_ind(m.param) { Ok(c) => self.connect_ind(c), Err(e) => (self.note)(format_args!("SM_CONNECT_IND NOT READ: {:?}", e)) },
                    msg::SM_DISCONNECT_IND => self.left = Some(msg::disconnect_ind(m.param).map_or(0, |(reason, _)| reason)),
                    _ => {}
                }
            }
            Record::DataConfirm(body) => {
                self.confirmed = data::confirm(body).ok();
                if joining { let c = self.confirmed; self.trace(format_args!("JOIN TRACE: TRANSMIT CONFIRM {:x?}", c)); }
            }
            Record::Data(bytes) => {
                if joining {
                    let word = |at: usize| bytes.get(at..at + 4).map_or(0, |w| u32::from_le_bytes(w.try_into().unwrap()));
                    let fc = bytes.get(bus::RX_HW_HEADER..bus::RX_HW_HEADER + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
                    let parsed = data::receive(bytes);
                    let what = match parsed.map(|mut frames| frames.next()) { Ok(Some(rx)) => (1u8, rx.ethertype, rx.payload.len(), rx.transmitter == rx.src), Ok(None) => (0, [0; 2], 0, false), Err(_) => (2, [0; 2], 0, false) };
                    // The first records' RX headers whole: PHY metadata, no payload.
                    if self.traced < 24 { let n = bytes.len().min(bus::RX_HW_HEADER); self.trace(format_args!("JOIN TRACE: RX HEADER {:02x?}", &bytes[..n])); }
                    self.trace(format_args!("JOIN TRACE: DATA {} BYTES, LENGTH {}, FLAGS {:#010x}, STATUS {:#010x}, FC {:#06x}: {} TYPE {:02x}{:02x}, {} BYTES, FROM THE AP {}",
                        bytes.len(), word(0) & 0xFFFF, word(data::RX_FLAGS_AT), word(data::RX_STATUS_AT), fc, ["NOT TAKEN", "TAKEN", "REFUSED"][what.0 as usize], what.1[0], what.1[1], what.2, what.3));
                }
                let Ok(frames) = data::receive(bytes) else { return };
                let (ap, up) = match self.link { Link::Keys { ap, .. } => (ap, false), Link::Up { ap, .. } => (ap, true), _ => return };
                if frames.transmitter != ap { return; }
                if let Some(rx) = frames.clone().next().filter(|rx| rx.ethertype == EAPOL && !frames.aggregate) { return self.eapol(&rx, ap); }
                if !up { return; }
                if self.sealed && !frames.protected { self.bare = self.bare.saturating_add(1); return; }
                self.rate = data::rate(bytes);
                let (early, inbox) = (&mut self.early, &mut self.inbox);
                match frames.tid.filter(|_| !frames.group()) {
                    Some(tid) if frames.ordered => early.take(bytes, tid, frames.number, self.now, &mut |record| inbox.take(record)),
                    Some(tid) => { early.close(tid, &mut |record| inbox.take(record)); inbox.take(bytes); }
                    None => inbox.take(bytes),
                }
            }
            _ => {}
        }
    }

    // An EAPOL frame from `ap`: only the access point's own exchange with this station reaches the supplicant.
    fn eapol(&mut self, rx: &data::Received<'_>, ap: [u8; 6]) {
        // An EAPOL-Key's key information word, no key material.
        let info = rx.payload.get(5..7).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
        self.trace(format_args!("JOIN TRACE: EAPOL FROM {:02x?} TO {:02x?}, {} BYTES, KEY INFORMATION {:#06x}", rx.src, rx.dst, rx.payload.len(), info));
        if rx.src != ap || rx.dst != self.mac || rx.payload.len() > EAPOL_MAX { return; }
        self.eapol[..rx.payload.len()].copy_from_slice(rx.payload);
        self.eapol_len = rx.payload.len();
    }

    // The association is over or another begins: nothing received in it goes to the station.
    fn forget(&mut self) { self.inbox.frames.clear(); self.early.clear(); }

    // The join's outcome: associated, the exchange starts (WPA2) or the link is up (open), at once, so that the access
    // point's first EAPOL frame in the same read is taken; a refusal waits for `settle`, which cleans up. Any later one is
    // logged, past the trace's limit too; one that names another BSS ends the association (`settle`, NET's review of 1.1).
    fn connect_ind(&mut self, c: msg::Connected) {
        if let Link::Keys { ap, .. } | Link::Up { ap, .. } = self.link {
            let other = c.bssid != [0; 6] && c.bssid != ap;
            (self.note)(format_args!("SM_CONNECT_IND WHILE JOINED: STATUS {}, ROAMED {}, CHANNEL {}: {}", c.status, c.roamed, c.ch,
                if other { "ANOTHER BSS, SO THE LINK ENDS" } else { "THE SAME BSS, THE LINK KEPT" }));
            self.moved |= other;
            // The access point begins its Block Ack sessions anew.
            if c.status == 0 { self.early.clear(); }
            return;
        }
        if self.link == Link::Idle { return (self.note)(format_args!("SM_CONNECT_IND WITH NO JOIN: STATUS {}, CHANNEL {}: NOT TAKEN", c.status, c.ch)); }
        self.trace(format_args!("JOIN TRACE: SM_CONNECT_IND STATUS {}, BSSID {:02x?}, VIF {}, STA {}, CH {}, QOS {}, AID {}, BAND {}, FREQ {}, WIDTH {}",
            c.status, c.bssid, c.vif, c.ap, c.ch, c.qos, c.aid, c.band, c.freq, c.width));
        let Link::Joining { bssid, channel, wpa, since } = self.link else { return };
        let ap = if c.bssid == [0; 6] { bssid } else { c.bssid };
        if c.status != 0 { self.connected = Some(c); }
        else if wpa { self.link = Link::Keys { ap, channel, sta: c.ap, since }; }
        else {
            self.link = Link::Up { ap, channel, sta: c.ap };
            self.push(Happening { happened: Happened::LinkUp, bssid: ap, channel, cause: Cause::None, reason: 0 });
        }
    }

    // A network heard: each BSSID once, at its strongest.
    fn heard(&mut self, h: &scan::Heard<'_>) {
        let signal = h.signal();
        let k = match self.heard[..self.heard_len].iter().position(|b| b.bssid == h.bssid) {
            Some(k) if self.heard[k].signal != 0 && (signal == 0 || signal >= self.heard[k].signal) => return,
            Some(k) => k,
            None if self.heard_len < HEARD_MAX => { self.heard_len += 1; self.heard_len - 1 }
            None => return,
        };
        let mut b = NO_BSS;
        b.bssid = h.bssid;
        b.ssid_len = h.ssid.len().min(32);
        b.ssid[..b.ssid_len].copy_from_slice(&h.ssid[..b.ssid_len]);
        (b.channel, b.signal, b.privacy) = (h.channel, signal, h.privacy());
        b.rsn_len = h.rsn.len().min(ELEMENT_MAX);
        b.rsn[..b.rsn_len].copy_from_slice(&h.rsn[..b.rsn_len]);
        b.wpa_len = h.wpa.len().min(ELEMENT_MAX);
        b.wpa[..b.wpa_len].copy_from_slice(&h.wpa[..b.wpa_len]);
        self.heard[k] = b;
    }
}

/// The radio over the chip's message channel `ctl`, after the firmware's load and the radio's start (fw::start).
pub struct Radio<'b, S: Sdio> {
    pub ctl: Control<'b, S>,
    st: State<'b>,
    vif: u8,
    five: bool,
    channels: [u8; CHANNELS_MAX],
    channels_len: usize,
    supported: [u8; CHANNELS_MAX],
    supported_len: usize,
    /// The channels the country lets the station send on, with their EIRP: scanned actively (a wildcard probe), the
    /// others passively. None before the station applies a country (205-DRV-0141: a passive scan missed networks).
    sendable: [(u8, u8); CHANNELS_MAX],
    sendable_len: usize,
    handshake: Option<Supplicant>,
    /// The join's request, kept until it is repeated or the join is over: it holds no key.
    request: Option<[u8; msg::CONNECT_PARAM]>,
    pmk: Zeroizing<[u8; 32]>,
    /// The firmware's indexes of the keys installed for this association: the pairwise one, then the group ones by id.
    keys: [Option<u8>; 5],
    /// A cleanup the firmware did not confirm, or a key it may hold at an index it did not give: no join until the driver
    /// starts again.
    broken: bool,
    random: fn(&mut [u8; 32]) -> bool,
    next_id: u32,
    tx: [u8; 2048],
}

impl<'b, S: Sdio> Radio<'b, S> {
    /// `mac` and `vif` from the radio's start; `channels` those it may use (each 2.4 GHz channel 1-14 or a 5 GHz one);
    /// `random` fills a fresh value for each handshake's SNonce, or says it cannot.
    /// `frames`: FRAMES_BYTES for the received ones, and reorder::BYTES for those that wait for their turn.
    pub fn new(ctl: Control<'b, S>, (frames, early): (&'b mut [u8], &'b mut [u8]), vif: u8, mac: [u8; 6], five: bool, channels: &[u8], random: fn(&mut [u8; 32]) -> bool, note: Note) -> Self {
        let mut supported = [0u8; CHANNELS_MAX];
        let n = channels.len().min(CHANNELS_MAX);
        supported[..n].copy_from_slice(&channels[..n]);
        let st = State {
            mac, heard: [NO_BSS; HEARD_MAX], heard_len: 0, scanning: None, link: Link::Idle, events: [None; EVENTS_MAX],
            inbox: Inbox { mac, frames: Queue::new(frames), aggregates: 0 }, early: Reorder::new(early), now: 0, sealed: false, bare: 0, rate: None,
            eapol: [0; EAPOL_MAX], eapol_len: 0, connected: None, left: None, moved: false, confirmed: None, scan_end: false, note, traced: 0,
        };
        Radio { ctl, st, vif, five, channels: supported, channels_len: n, supported, supported_len: n, sendable: [(0, 0); CHANNELS_MAX], sendable_len: 0, handshake: None, request: None,
                pmk: Zeroizing::new([0; 32]), keys: [None; 5], broken: false, random, next_id: 1, tx: [0; 2048] }
    }

    pub fn mac(&self) -> [u8; 6] { self.st.mac }
    pub fn linked(&self) -> bool { matches!(self.st.link, Link::Up { .. }) }
    /// Whether the radio holds anything of an association: a handshake, a PMK, a key in the firmware.
    pub fn holds_keys(&self) -> bool { self.handshake.is_some() || *self.pmk != [0; 32] || self.keys.iter().any(Option::is_some) }
    /// For the log: the most frames kept at once, those dropped, those without protection not taken, the aggregates.
    pub fn received(&self) -> (usize, u32, u32, u32) { (self.st.inbox.frames.most, self.st.inbox.frames.dropped, self.st.bare, self.st.inbox.aggregates) }
    /// The same of the frames whose order was kept, and how the last frame came.
    pub fn order(&self) -> (reorder::Counts, Option<data::Rate>) { (self.st.early.counts, self.st.rate) }
    /// How long, in ms, until a frame waited for is given up, if any is: `pump` is due then.
    pub fn due_ms(&mut self) -> Option<u32> { let now = self.ctl.sdio.now_ns(); self.st.early.left(now).map(|ns| ns.div_ceil(1_000_000).max(1) as u32) }
    /// Whether the frames of a longest read, and those that wait for their turn, would find room: the chip is read only then.
    pub fn room(&self) -> bool { self.st.inbox.frames.free() >= msg::RX_MAX + self.st.early.bytes() + queue::ONE }

    pub fn info(&self) -> Info {
        let channel = match self.st.link { Link::Up { channel, .. } => channel, _ => 0 };
        Info { mac: self.st.mac, bands: 1 | if self.five { 2 } else { 0 }, channels: self.channels, channels_len: self.channels_len,
               supported: self.supported, supported_len: self.supported_len, channel }
    }

    fn allowed(&self, channel: u8) -> bool { self.channels[..self.channels_len].contains(&channel) }

    /// A passive scan of `channels` (empty: every channel allowed); its end is a ScanDone event.
    pub fn scan(&mut self, channels: &[u8]) -> Result<(), Refusal> {
        if self.st.scanning.is_some() || matches!(self.st.link, Link::Joining { .. } | Link::Keys { .. }) { return Err(Refusal::Busy); }
        let asked = if channels.is_empty() { &self.channels[..self.channels_len] } else { channels };
        if asked.is_empty() || asked.len() > scan::CHANNELS_MAX || asked.iter().any(|&c| !self.allowed(c)) { return Err(Refusal::Invalid); }
        let mut list = [Channel { freq: 0, band: 0, flags: 0, tx_power: 0 }; scan::CHANNELS_MAX];
        let mut active = false;
        for (slot, &number) in list.iter_mut().zip(asked) {
            let freq = msg::frequency(number);
            let band = if freq < 3000 { msg::BAND_2G4 } else { msg::BAND_5G };
            *slot = match self.sendable[..self.sendable_len].iter().find(|(c, _)| *c == number) {
                // A channel the country allows sending on: probed with the wildcard SSID, as Linux's wpa_supplicant asks.
                Some(&(_, eirp)) => { active = true; Channel { freq, band, flags: 0, tx_power: eirp.min(20) as i8 } }
                None => Channel { freq, band, flags: msg::CHAN_NO_IR, tx_power: 0 },
            };
        }
        let wildcard: [&[u8]; 1] = [&[]];
        let param = scan::start(self.vif, &list[..asked.len()], if active { &wildcard } else { &[] }, false).map_err(|_| Refusal::Invalid)?;
        self.st.heard_len = 0;
        self.st.scan_end = false;
        self.st.scanning = Some(self.ctl.sdio.now_ns());
        let mut cfm = [0u8; 4];
        match self.ask(msg::SCANU_START_REQ, &param, &mut cfm) {
            Ok(n) if n >= 1 && cfm[0] == 0 => Ok(()),
            _ => { self.st.scanning = None; Err(Refusal::Failed) }
        }
    }

    /// The last scan's networks from `from` on, at most `out.len()`.
    pub fn results(&self, from: u16, out: &mut [Bss]) -> Result<usize, Refusal> {
        if self.st.scanning.is_some() { return Err(Refusal::Busy); }
        let from = (from as usize).min(self.st.heard_len);
        let n = (self.st.heard_len - from).min(out.len());
        out[..n].copy_from_slice(&self.st.heard[from..from + n]);
        Ok(n)
    }

    /// Joins `ssid` at `bssid` (zero: the strongest BSS of the SSID) on `channel` (0: any), a network the last scan
    /// heard; WPA2-PSK with CCMP pairwise and group, or open. The outcome is a LinkUp or a LinkDown event; a link that
    /// stood ends first, with its own LinkDown.
    pub fn join(&mut self, ssid: &[u8], bssid: [u8; 6], channel: u8, kind: Security, pmk: &[u8; 32]) -> Result<(), Refusal> {
        if self.broken { return Err(Refusal::Failed); }
        if self.st.scanning.is_some() || !matches!(self.st.link, Link::Idle | Link::Up { .. }) { return Err(Refusal::Busy); }
        let wpa = match kind { Security::Open => false, Security::Wpa2Psk => true, Security::Wpa2PskTkipGroup => return Err(Refusal::Unsupported) };
        if ssid.is_empty() || ssid.len() > 32 || (channel != 0 && !self.allowed(channel)) || (wpa && pmk == &[0; 32]) { return Err(Refusal::Invalid); }
        let k = self.st.heard[..self.st.heard_len].iter().enumerate()
            .filter(|(_, b)| b.ssid() == ssid && (bssid == [0; 6] || b.bssid == bssid) && (channel == 0 || b.channel == channel) && self.allowed(b.channel))
            .max_by_key(|(_, b)| if b.signal == 0 { 0 } else { 256 - b.signal as u16 }).map(|(k, _)| k).ok_or(Refusal::Invalid)?;
        let b = self.st.heard[k];
        if b.bssid == self.st.mac || b.bssid[0] & 1 != 0 { return Err(Refusal::Invalid); }
        let rsne = own_rsne();
        let handshake = if wpa {
            if b.rsn_len < 2 || b.rsn_len != 2 + b.rsn[1] as usize || security(b.rsn()) != RsnSecurity::Wpa2 { return Err(Refusal::Unsupported); }
            Some(Supplicant::new(self.st.mac, b.bssid, &rsne, b.rsn()).map_err(|_| Refusal::Unsupported)?)
        } else {
            if b.privacy { return Err(Refusal::Unsupported); }
            None
        };
        let freq = msg::frequency(b.channel);
        let connect = msg::Connect {
            ssid, bssid: b.bssid, channel: Channel { freq, band: if freq < 3000 { msg::BAND_2G4 } else { msg::BAND_5G }, flags: 0, tx_power: 0 },
            flags: if wpa { msg::CONTROL_PORT_HOST | msg::WPA_WPA2_IN_USE } else { 0 }, ethertype: msg::ETHERTYPE_EAPOL,
            ies: if wpa { &rsne } else { &[] }, listen_interval: 0, dont_wait_bcmc: false, auth: msg::AUTH_OPEN, uapsd_queues: 1, vif: self.vif,
        };
        let param = msg::connect(&connect).map_err(|_| Refusal::Invalid)?;
        // `busy` is for a scan or a join under way: a link that stands ends first, as in `bcm_fmac` (205-DRV-0200).
        if matches!(self.st.link, Link::Up { .. }) { self.leave()?; }
        (self.st.connected, self.st.left, self.st.moved, self.st.eapol_len) = (None, None, false, 0);
        self.st.forget();
        self.st.sealed = wpa;
        // Joining before the request: its indication may come with its confirm.
        self.handshake = handshake;
        if wpa { *self.pmk = *pmk; }
        self.st.link = Link::Joining { bssid: b.bssid, channel: b.channel, wpa, since: self.ctl.sdio.now_ns() };
        self.st.traced = 0;
        self.st.trace(format_args!("JOIN TRACE: SM_CONNECT_REQ TO {:02x?} AT {} MHZ, WPA2 {}, {} PARAMETER BYTES", b.bssid, freq, wpa, param.len()));
        let mut cfm = [0u8; 4];
        let asked = self.ask(msg::SM_CONNECT_REQ, &param, &mut cfm);
        self.st.trace(format_args!("JOIN TRACE: SM_CONNECT_CFM {:?} {:02x?}", asked.as_ref().map(|n| *n).map_err(|_| ()), cfm));
        match asked {
            Ok(n) if n >= 1 && cfm[0] == 0 => { self.request = Some(param); Ok(()) }
            _ => {
                (self.st.link, self.st.connected) = (Link::Idle, None);
                self.wipe();
                Err(Refusal::Failed)
            }
        }
    }

    /// Leaves; a LinkDown follows only if a link or a join was under way.
    pub fn leave(&mut self) -> Result<(), Refusal> {
        self.end(Cause::Left, 0, true);
        if self.broken { Err(Refusal::Failed) } else { Ok(()) }
    }

    pub fn event(&mut self) -> Result<Happening, Refusal> {
        let h = self.st.events[0].take().ok_or(Refusal::Empty)?;
        self.st.events.rotate_left(1);
        Ok(h)
    }

    /// Events and received frames waiting.
    pub fn waiting(&self) -> (usize, usize) { (self.st.events.iter().filter(|e| e.is_some()).count(), self.st.inbox.frames.count()) }

    /// One Ethernet frame (14 to 1514 bytes) over the link.
    pub fn send(&mut self, frame: &[u8]) -> Result<(), Refusal> {
        // Nothing goes out once the firmware has moved to another BSS (`settle` ends the link).
        let Link::Up { sta, .. } = self.st.link else { return Err(Refusal::Invalid) };
        if self.st.moved { return Err(Refusal::Invalid); }
        if !(data::FRAME_MIN..=data::FRAME_MAX).contains(&frame.len()) { return Err(Refusal::Invalid); }
        let n = data::encode(&mut self.tx, frame, self.vif, sta, 0, data::HWQ_BE, 0).map_err(|_| Refusal::Invalid)?;
        match bus::send_data(&mut self.ctl.sdio, &mut self.tx, n, bus::FRAME_CREDIT_NS) {
            Ok(_) => Ok(()),
            Err(bus::Error::NoCredit(..)) => Err(Refusal::Busy),
            Err(_) => Err(Refusal::Failed),
        }
    }

    /// The oldest received Ethernet frame into `out`: its length.
    pub fn receive(&mut self, out: &mut [u8]) -> Result<usize, Refusal> {
        let frame = self.st.inbox.frames.first().ok_or(Refusal::Empty)?;
        let n = frame.len();
        out.get_mut(..n).ok_or(Refusal::Invalid)?.copy_from_slice(frame);
        self.st.inbox.frames.drop_first();
        Ok(n)
    }

    /// Country limits as wlanfm's `set-country`: the channels it may use become those of `limits` it supports, each
    /// listen-only where its limit says so (the firmware's channel list, ME_CHAN_CONFIG_REQ); the country code itself
    /// is not given to the firmware. A refusal leaves the radio on the channels it had. A link or a join under way ends
    /// first: a station started anew sets its limits before anything else and knows of no link (205-DRV-0200).
    pub fn set_country(&mut self, limits: &[(u8, u8, bool)]) -> Result<Info, Refusal> {
        if self.st.scanning.is_some() { return Err(Refusal::Busy); }
        self.leave()?;
        let mut two = [Channel { freq: 0, band: 0, flags: 0, tx_power: 0 }; 14];
        let mut five = [Channel { freq: 0, band: 0, flags: 0, tx_power: 0 }; 28];
        let (mut n2, mut n5, mut kept, mut kept_len) = (0, 0, [0u8; CHANNELS_MAX], 0);
        for &(number, eirp, listen) in limits {
            if !self.supported[..self.supported_len].contains(&number) || kept[..kept_len].contains(&number) || kept_len == CHANNELS_MAX { continue; }
            let freq = msg::frequency(number);
            let c = Channel { freq, band: if freq < 3000 { msg::BAND_2G4 } else { msg::BAND_5G }, flags: if listen { msg::CHAN_NO_IR } else { 0 }, tx_power: eirp.min(20) as i8 };
            if freq < 3000 && n2 < two.len() { two[n2] = c; n2 += 1; } else if freq >= 3000 && n5 < five.len() { five[n5] = c; n5 += 1; } else { continue; }
            kept[kept_len] = number;
            kept_len += 1;
        }
        let param = msg::chan_config(&two[..n2], &five[..n5]).map_err(|_| Refusal::Invalid)?;
        let mut cfm = [0u8; 4];
        self.ask(msg::ME_CHAN_CONFIG_REQ, &param, &mut cfm).map_err(|_| Refusal::Failed)?;
        (self.channels, self.channels_len) = (kept, kept_len);
        self.sendable_len = 0;
        for &(number, eirp, listen) in limits {
            if !listen && kept[..kept_len].contains(&number) && self.sendable_len < CHANNELS_MAX && !self.sendable[..self.sendable_len].iter().any(|(c, _)| *c == number) {
                self.sendable[self.sendable_len] = (number, eirp);
                self.sendable_len += 1;
            }
        }
        Ok(self.info())
    }

    /// The chip's interrupt let through to the CPU's line, or kept back.
    pub fn listen(&mut self, on: bool) { self.ctl.sdio.card_interrupt(on) }

    /// One read of the chip if its frames have room, what it brought handled, and the deadlines: whether anything was read.
    pub fn pump(&mut self) -> Result<bool, Refusal> {
        let room = self.room();
        self.st.now = self.ctl.sdio.now_ns();
        let st = &mut self.st;
        let read = room && self.ctl.poll(&mut |r| st.take(r)).map_err(|_| Refusal::Failed)?;
        self.st.early.due(self.st.now, &mut |record| self.st.inbox.take(record));
        self.settle();
        Ok(read)
    }

    // A request and its confirm, the records meanwhile taken.
    fn ask(&mut self, id: u16, param: &[u8], cfm: &mut [u8]) -> Result<usize, bus::Error<S::Fault>> {
        self.st.now = self.ctl.sdio.now_ns();
        let st = &mut self.st;
        self.ctl.call(id, param, cfm, &mut |r| st.take(r))
    }

    // What the records brought, then the deadlines.
    fn settle(&mut self) {
        let now = self.ctl.sdio.now_ns();
        if self.st.scan_end || self.st.scanning.is_some_and(|since| now.saturating_sub(since) >= SCAN_NS) {
            (self.st.scanning, self.st.scan_end) = (None, false);
            // What the scan heard, by band and channel, without names or addresses (205-DRV-0141's board runs).
            let heard = &self.st.heard[..self.st.heard_len];
            let (low, high) = (heard.iter().filter(|b| b.channel <= 14).count(), heard.iter().filter(|b| b.channel > 14).count());
            let mut per = [0u8; 15];
            for b in heard.iter().filter(|b| b.channel <= 14) { per[b.channel as usize] = per[b.channel as usize].saturating_add(1); }
            let wpa2 = heard.iter().filter(|b| b.rsn_len > 0).count();
            (self.st.note)(format_args!("SCAN ENDED: {} NETWORKS, {} AT 2.4 GHZ (CHANNELS 1-14: {:?}), {} AT 5 GHZ, {} WITH AN RSN ELEMENT", heard.len(), low, &per[1..], high, wpa2));
            // The 2.4 GHz ones each: channel, minus dBm, the RSN class the station would see, the name's length.
            for b in heard.iter().filter(|b| b.channel <= 14) {
                let class = if b.rsn_len > 0 { security(b.rsn()) } else if b.privacy { RsnSecurity::Wep } else { RsnSecurity::Open };
                (self.st.note)(format_args!("SCAN HEARD AT 2.4 GHZ: CHANNEL {}, -{} DBM, {:?}, A NAME OF {} BYTES", b.channel, b.signal, class, b.ssid_len));
            }
            self.st.push(Happening { happened: Happened::ScanDone, bssid: [0; 6], channel: 0, cause: Cause::None, reason: 0 });
        }
        if let Some(c) = self.st.connected.take() {
            if matches!(self.st.link, Link::Joining { .. }) && !self.asked_again(&c) { self.end(Cause::Refused, c.status, false); }
        }
        if let Some(reason) = self.st.left.take() {
            if self.st.link != Link::Idle { self.end(Cause::Deauthenticated, reason, false); }
        }
        // The firmware is on another BSS, which the keys here are not for: they go, and it leaves that BSS too.
        if self.st.moved { self.end(Cause::Lost, 0, true); }
        if self.st.eapol_len > 0 { self.exchange(); }
        if let Link::Joining { since, .. } | Link::Keys { since, .. } = self.st.link {
            if now.saturating_sub(since) >= JOIN_NS { self.end(Cause::Timeout, 0, true); }
        }
    }

    // A join the firmware ended itself, with no access point's word, is asked for once more, under the same deadline: whether it
    // was. At 5 GHz one join in four ended so 0.41 s after its start, and the next one went (hwdocs/aic8800.md, 205-DRV-0194).
    fn asked_again(&mut self, c: &msg::Connected) -> bool {
        if c.status != NOT_ANSWERED || c.bssid != [0; 6] { return false; }
        let Some(param) = self.request.take() else { return false };
        let mut cfm = [0u8; 4];
        let asked = self.ask(msg::SM_CONNECT_REQ, &param, &mut cfm);
        self.st.trace(format_args!("JOIN TRACE: NOT ANSWERED: SM_CONNECT_REQ ONCE MORE, SM_CONNECT_CFM {:?} {:02x?}", asked.as_ref().map(|n| *n).map_err(|_| ()), cfm));
        matches!(asked, Ok(n) if n >= 1 && cfm[0] == 0)
    }

    fn up(&mut self, ap: [u8; 6], channel: u8, sta: u8) {
        self.st.link = Link::Up { ap, channel, sta };
        self.st.push(Happening { happened: Happened::LinkUp, bssid: ap, channel, cause: Cause::None, reason: 0 });
    }

    // One EAPOL frame from the access point through the supplicant: its answer sent and confirmed first, then its keys,
    // then, for the first exchange, the port and the link.
    fn exchange(&mut self) {
        let (ap, channel, sta, first) = match self.st.link {
            Link::Keys { ap, channel, sta, .. } => (ap, channel, sta, true),
            Link::Up { ap, channel, sta } => (ap, channel, sta, false),
            _ => { self.st.eapol_len = 0; return; }
        };
        let mut frame = Zeroizing::new([0u8; EAPOL_MAX]);
        let len = self.st.eapol_len;
        frame[..len].copy_from_slice(&self.st.eapol[..len]);
        self.st.eapol[..len].zeroize();
        self.st.eapol_len = 0;
        let mut random = Zeroizing::new([0u8; 32]);
        if !(self.random)(&mut random) || *random == [0; 32] { return self.end(Cause::Handshake, 0, true); }
        let Some(handshake) = self.handshake.as_mut() else { return };
        let mut reply = Zeroizing::new([0u8; REPLY_MAX]);
        let mut step = match handshake.receive(&frame[..len], &random, &mut *self.pmk, &mut reply) {
            Ok(step) => step,
            Err(e @ (wpa::Error::Unexpected | wpa::Error::Replay | wpa::Error::Malformed)) => { self.st.trace(format_args!("JOIN TRACE: THE SUPPLICANT PASSED OVER A FRAME: {:?}", e)); return }
            Err(e) => { self.st.trace(format_args!("JOIN TRACE: THE SUPPLICANT FAILED: {:?}", e)); return self.end(Cause::Handshake, 0, true) }
        };
        self.st.trace(format_args!("JOIN TRACE: THE SUPPLICANT ANSWERS {} BYTES, PAIRWISE KEY {}, GROUP KEY {}", step.reply, step.pairwise.is_some(), step.group.is_some()));
        let initial = first && step.pairwise.is_some() && step.group.is_some();
        // The answer goes out before any key, so message 4 leaves in the clear.
        let mut done = step.reply == 0 || self.send_eapol(ap, &reply[..step.reply]);
        if let Some(tk) = step.pairwise.as_mut() {
            done = done && self.install(sta, true, 0, &tk[..]);
            tk.zeroize();
        }
        if let Some((gtk, rsc)) = step.group.as_mut() {
            done = done && self.install(0xFF, false, gtk.id, &gtk.key);
            gtk.key.zeroize();
            rsc.zeroize();
        }
        if !done { self.st.trace(format_args!("JOIN TRACE: THE ANSWER OR A KEY NOT DONE")); return self.end(Cause::Handshake, 0, true); }
        // An answer awaited above may have brought the move: no link comes up over it.
        if self.st.moved { return self.end(Cause::Lost, 0, true); }
        if initial {
            let mut cfm = [0u8; 4];
            let opened = self.ask(msg::ME_SET_CONTROL_PORT_REQ, &msg::control_port(sta, true), &mut cfm);
            self.st.trace(format_args!("JOIN TRACE: ME_SET_CONTROL_PORT {:?} {:02x?}", opened.as_ref().map(|n| *n).map_err(|_| ()), cfm));
            if opened.is_err() { return self.end(Cause::Handshake, 0, true); }
            if self.st.moved { return self.end(Cause::Lost, 0, true); }
            self.up(ap, channel, sta);
        }
    }

    // An EAPOL frame to the access point, sent and its transmit confirmed done.
    fn send_eapol(&mut self, ap: [u8; 6], body: &[u8]) -> bool {
        let mut frame = Zeroizing::new([0u8; data::ETHERNET_HEADER + REPLY_MAX]);
        frame[0..6].copy_from_slice(&ap);
        frame[6..12].copy_from_slice(&self.st.mac);
        frame[12..14].copy_from_slice(&EAPOL);
        frame[14..14 + body.len()].copy_from_slice(body);
        let sta = match self.st.link { Link::Keys { sta, .. } | Link::Up { sta, .. } => sta, _ => return false };
        let id = self.next_id;
        self.next_id = self.next_id % 0x7FFF + 1;
        let Ok(n) = data::encode(&mut self.tx, &frame[..14 + body.len()], self.vif, sta, 7, data::HWQ_VO, data::NEED_CONFIRM | id) else { return false };
        self.st.confirmed = None;
        let sent = bus::send_data(&mut self.ctl.sdio, &mut self.tx, n, bus::CREDIT_NS).is_ok();
        self.tx.zeroize();
        self.st.trace(format_args!("JOIN TRACE: EAPOL ANSWER OF {} BYTES TO STA {}, ID {}: {} RECORD BYTES, SENT {}", body.len(), sta, id, n, sent));
        if !sent { return false; }
        let start = self.ctl.sdio.now_ns();
        loop {
            if let Some((status, index)) = self.st.confirmed.take() {
                if index & !data::NEED_CONFIRM == id { self.st.trace(format_args!("JOIN TRACE: ITS CONFIRM {:#010x}", status)); return status & data::TX_DONE != 0; }
            }
            if self.ctl.sdio.now_ns().saturating_sub(start) >= CONFIRM_NS { self.st.trace(format_args!("JOIN TRACE: NO CONFIRM IN 1 S")); return false; }
            let st = &mut self.st;
            match self.ctl.poll(&mut |r| st.take(r)) {
                Ok(true) => {}
                Ok(false) => self.ctl.sdio.pause(1_000_000),
                Err(_) => return false,
            }
        }
    }

    // A key into the firmware, its confirm's status 0; its index kept for the cleanup. A key it takes the place of, where
    // the firmware put it elsewhere, goes out of the firmware.
    fn install(&mut self, sta: u8, pairwise: bool, index: u8, key: &[u8]) -> bool {
        let Ok(mut param) = msg::key_add(self.vif, sta, pairwise, index, msg::CIPHER_CCMP, key) else { return false };
        let mut cfm = [0u8; 4];
        let answered = self.ask(msg::MM_KEY_ADD_REQ, &param, &mut cfm);
        param.zeroize();
        if answered.is_err() { self.broken = true; }
        let got = answered.ok().and_then(|n| msg::key_add_cfm(&cfm[..n.min(4)]).ok());
        self.st.trace(format_args!("JOIN TRACE: MM_KEY_ADD PAIRWISE {} INDEX {}: {:?}", pairwise, index, got));
        match got {
            Some((0, hw)) => {
                let slot = if pairwise { 0 } else { 1 + (index & 3) as usize };
                for k in self.keys.iter_mut().filter(|k| **k == Some(hw)) { *k = None; }
                match self.keys[slot].replace(hw) {
                    Some(old) => {
                        let gone = self.ask(msg::MM_KEY_DEL_REQ, &msg::key_del(old), &mut cfm).is_ok();
                        self.broken |= !gone;
                        gone
                    }
                    None => true,
                }
            }
            _ => false,
        }
    }

    // The association's end: its keys out of the firmware, the station disassociated where `disassociate` and it was
    // joined, the PMK and the handshake wiped, and a LinkDown with `cause` and `reason`.
    fn end(&mut self, cause: Cause, reason: u16, disassociate: bool) {
        let (bssid, channel) = match self.st.link {
            Link::Idle => { self.wipe(); return; }
            Link::Joining { bssid, channel, .. } => (bssid, channel),
            Link::Keys { ap, channel, .. } | Link::Up { ap, channel, .. } => (ap, channel),
        };
        self.st.trace(format_args!("JOIN TRACE: THE ASSOCIATION ENDS: {:?}, REASON {}, DISASSOCIATE {}", cause, reason, disassociate));
        self.st.link = Link::Idle;
        let mut clean = true;
        for k in 0..self.keys.len() {
            if let Some(hw) = self.keys[k].take() {
                let mut cfm = [0u8; 4];
                clean &= self.ask(msg::MM_KEY_DEL_REQ, &msg::key_del(hw), &mut cfm).is_ok();
            }
        }
        if disassociate {
            let mut cfm = [0u8; 4];
            clean &= self.ask(msg::SM_DISCONNECT_REQ, &msg::disconnect(REASON_LEAVING, self.vif), &mut cfm).is_ok();
        }
        self.wipe();
        if !clean { self.broken = true; }
        // What the chip said of the ended association no longer applies.
        (self.st.connected, self.st.left, self.st.moved, self.st.eapol_len) = (None, None, false, 0);
        self.st.forget();
        self.st.push(Happening { happened: Happened::LinkDown, bssid, channel, cause, reason });
    }

    fn wipe(&mut self) {
        self.pmk.zeroize();
        (self.handshake, self.request) = (None, None);
        self.st.eapol.zeroize();
    }
}

#[cfg(test)]
mod tests;
