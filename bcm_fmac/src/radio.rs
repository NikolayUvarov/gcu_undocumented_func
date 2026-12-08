//! The radio that `bcm_fmac` serves as `idl/wlanfm.wit` 1.0 (100004-NET-0103; 100004-MOB-0015 phase 2b):
//! what each call does to the chip, apart from the service's messages (main.rs), so that the host tests drive it against
//! the model. The station's policy stays the station's (MC-2.3): the radio scans the channels it is given, joins the
//! network it is given with the PMK it is given, says what came of it in events, and moves Ethernet frames.
//! - **The join:** infrastructure mode and the firmware's own roaming off at start; then `auth`, `wsec`, `wpa_auth`,
//!   the firmware's supplicant (`sup_wpa`) and its PMK (WLC_SET_WSEC_PMK), and `join` (WLC_SET_SSID where the firmware
//!   refuses `join`, as Linux's brcmfmac falls back). The link is up once the firmware said all of: associated
//!   (SET_SSID), the link (LINK) and, for WPA2, the keys (PSK_SUP keyed), as Infineon's own host driver waits for them.
//!   A link-down ends a join or a link once, whatever the firmware says after; a join not up within JOIN_NS is left.
//!   Its cause: `left` (the station's leave), `not-found`, `refused` (an AUTH's or ASSOC's 802.11 status), `handshake`
//!   (PSK_SUP's reason), `deauthenticated`/`disassociated` (the 802.11 reason), `lost` (LINK down alone), `timeout`.
//! - **The country:** the station's code goes to the firmware's `country` (none is set before: the maintainer, no
//!   country ties while testing); `00` has no firmware code, so it restores the firmware's own where the station set
//!   another; the limits' channels and listen-only channels are kept here. Their EIRP is not applied: the firmware's
//!   CLM keeps the power per country.
//! - **The stack's frame ring** (100004-MOB-0022): where the station passes on the ring the network stack lent it
//!   (net.wit 1.2's layout), Ethernet frames go between the chip and the ring with no call each: received frames into
//!   it while it has room (the rest wait in the chip), the frames the stack queued to the firmware while it takes them,
//!   one held back while it gives no window. Only over a link, and only frames from the radio's own address go out, as
//!   the station's `send` checks them; while a ring is served, `receive` answers empty.
//! No `mind` here: tests/bcm_fmac_host.rs drives it.
use crate::chip::{self, Chip, Error};
use crate::event::{self, Event};
use crate::host::{Bus, Clock};
use crate::join;
use crate::scan::Bss;
use crate::sdpcm;

/// Why a call failed, as wlanfm's errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { NoDevice, Busy, Empty, Invalid, Unsupported, Failed }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened { ScanDone, LinkUp, LinkDown }

/// Why a link or a join ended, as wlanfm's `cause` (None: not a link-down).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause { None, Left, NotFound, Refused, Handshake, Deauthenticated, Disassociated, Lost, Timeout }

/// An event for the station: what happened, the BSS and channel of the link, why it ended and the code behind it (an
/// 802.11 status or reason, or the firmware supplicant's; 0: none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Happening { pub happened: Happened, pub bssid: [u8; 6], pub channel: u8, pub cause: Cause, pub reason: u16 }

/// WPA2-PSK with a TKIP group: `wsec` AES and TKIP, as a WPA/WPA2 mixed network's RSN names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security { Open, Wpa2Psk, Wpa2PskTkipGroup }

impl Security {
    /// A key for the firmware's supplicant.
    pub fn keyed(self) -> bool { self != Security::Open }
}

/// The country's limit on one channel, as the station gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit { pub channel: u8, pub eirp: u8, pub listen: bool }

/// Channels, 64 at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channels { list: [u8; 64], count: usize }

impl Default for Channels { fn default() -> Self { Channels { list: [0; 64], count: 0 } } }

impl Channels {
    pub fn as_slice(&self) -> &[u8] { &self.list[..self.count] }
    pub fn contains(&self, channel: u8) -> bool { self.as_slice().contains(&channel) }
    fn push(&mut self, channel: u8) { if self.count < self.list.len() { self.list[self.count] = channel; self.count += 1; } }
    fn from(channels: &[u8]) -> Self { let mut out = Channels::default(); for &c in channels { out.push(c); } out }
}

/// The radio as `info` says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info { pub mac: [u8; 6], pub bands: u8, pub channels: Channels, pub supported: Channels, pub channel: u8 }

/// Bands: 2.4 GHz alone (the BCM43430).
pub const BAND_2GHZ: u8 = 1;
/// The BCM43430's own channels whatever the country: 2.4 GHz's 1 to 13.
pub const SUPPORTED: core::ops::RangeInclusive<u8> = 1..=13;
/// The events kept for the station; those that found it full counted.
pub const EVENTS: usize = 16;
/// Results given at a time.
pub const RESULTS: usize = 16;
/// A join not up within this is left; a leave waits this long at most for the firmware's own end of the link.
pub const JOIN_NS: u64 = 15_000_000_000;
pub const LEAVE_NS: u64 = 1_000_000_000;
/// PSK_SUP's status once the firmware's supplicant has the keys in place (WLC_SUP_KEYED).
pub const SUP_KEYED: u32 = 6;
/// LINK's flag: the link is up.
pub const LINK_UP: u16 = 1;

/// The stack's frame ring as the radio uses it (net.wit 1.2's, passed on by the station): received frames go into it,
/// and the frames the stack queued come out of it.
pub trait Ring {
    /// Queues a received frame; false while the ring is full.
    fn deliver(&mut self, frame: &[u8]) -> bool;
    /// The oldest frame the stack queued, into `out`: its length; 0 for a slot that holds no frame the radio sends.
    fn take(&mut self, out: &mut [u8; chip::FRAME_MAX]) -> Option<usize>;
}

/// What one pass of the ring moved: frames delivered into it, sent from it, and those dropped (taken with no link, of
/// another source address, or of no Ethernet frame's size); whether a frame is held back for the firmware's window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved { pub delivered: u32, pub sent: u32, pub dropped: u32, pub held: bool }

/// The chip's polls one pass of the ring makes at most while frames wait in it and the ring has room.
pub const RING_POLLS: usize = 8;
/// Attempts per pass, including invalid frames and a held frame; a concurrent producer cannot postpone receiving.
pub const RING_TX: usize = 32;

/// A join under way: its BSS and channel, whether WPA2's keys are awaited, what the firmware said of it so far, when it
/// began, and whether an authentication or association was refused, with its 802.11 status (0: none yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joining { pub bssid: [u8; 6], pub channel: u8, pub secure: bool, pub associated: bool, pub linked: bool, pub keyed: bool, pub started: u64, pub refused: bool, pub reason: u16 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link { Idle, Joining(Joining), Up { bssid: [u8; 6], channel: u8 } }

/// The station's limits: its code, the channels they leave and those to listen on only (bit n: channel n).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits { pub code: [u8; 2], pub allowed: u64, pub listen: u64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Scanning { started: u64, stopped: Option<u64> }

/// What the radio's start found, for the log: `sup_wpa` (read: the firmware has its supplicant), infrastructure mode
/// and roaming off set, the firmware's glomming to the host off (read back), the firmware's country read, its channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start { pub supplicant: Result<u32, Error>, pub infra: Result<u32, Error>, pub roam_off: Result<u32, Error>, pub glom: Result<u32, Error>, pub country: Option<[u8; join::COUNTRY_VALUE]>, pub channels: Result<usize, Error> }

const NONE: Happening = Happening { happened: Happened::ScanDone, bssid: [0; 6], channel: 0, cause: Cause::None, reason: 0 };

fn bit(channel: u8) -> u64 { if channel < 64 { 1 << channel } else { 0 } }

/// A signal as wlanfm gives it: minus dBm (60 is -60 dBm), 0 where not measured.
pub fn signal(rssi: i16) -> u8 { if rssi >= 0 { 0 } else { (-(rssi as i32)).min(255) as u8 } }

pub struct Radio<B: Bus, C: Clock> {
    pub chip: Chip<B, C>,
    pub mac: [u8; 6],
    /// The firmware has its own supplicant: `sup_wpa` answered at start.
    pub supplicant: bool,
    firmware: Channels,
    /// The firmware's own country at start, and whether the station set another since.
    original: Option<[u8; join::COUNTRY_VALUE]>,
    country_set: bool,
    pub limits: Option<Limits>,
    /// The firmware refused the station's country: nothing is sent until one it takes is set.
    pub refused: bool,
    pub link: Link,
    queue: [Happening; EVENTS],
    head: usize,
    count: usize,
    pub lost: u32,
    scanning: Option<Scanning>,
    /// A leave awaits the firmware's own end of the link.
    leaving: bool,
    /// The firmware's events as taken, for the log.
    pub said: chip::Events,
    /// Frames that came while no link was up, dropped.
    pub idle_frames: u32,
    /// The stack's ring is served (frames go through it, not `receive`); a frame from it the firmware did not take yet.
    pub ring: bool,
    held: Option<([u8; chip::FRAME_MAX], usize)>,
}

impl<B: Bus, C: Clock> Radio<B, C> {
    /// The radio over a chip brought up with its events asked for and its radio up: the firmware's supplicant asked
    /// about (`sup_wpa` read, which is how Linux's brcmfmac finds it), infrastructure mode (the firmware starts in
    /// none: WLC_GET_INFRA 0 on the board), its own roaming off (which BSS to join is the station's), its country and
    /// channels read.
    pub fn start(mut chip: Chip<B, C>, mac: [u8; 6]) -> (Self, Start) {
        let supplicant = chip.get_u32("sup_wpa");
        let infra = chip.command_u32(sdpcm::SET_INFRA, true, join::INFRA).and_then(|_| chip.command_u32(sdpcm::GET_INFRA, false, 0));
        let roam_off = chip.set_u32("roam_off", 1).and_then(|()| chip.get_u32("roam_off"));
        // The firmware's glomming to the host off: on the H5 its default ("bus:txglom" 7) sent two frames in one
        // superframe, which the chip's reading takes for one too long and drops (100004-MOB-0022).
        let glom = chip.set_u32("bus:txglom", 0).and_then(|()| chip.get_u32("bus:txglom"));
        let mut value = [0u8; join::COUNTRY_VALUE];
        let original = chip.get_variable("country", &mut value).ok().map(|_| value);
        let mut radio = Radio {
            chip, mac, supplicant: supplicant.is_ok(), firmware: Channels::default(), original, country_set: false, limits: None, refused: false,
            link: Link::Idle, queue: [NONE; EVENTS], head: 0, count: 0, lost: 0, scanning: None, leaving: false, said: chip::Events::default(), idle_frames: 0,
            ring: false, held: None,
        };
        let channels = radio.read_channels();
        (radio, Start { supplicant, infra, roam_off, glom, country: original, channels })
    }

    // The firmware's channels now (WLC_GET_VALID_CHANNELS).
    fn read_channels(&mut self) -> Result<usize, Error> {
        let mut list = [0u8; chip::CHANNELS];
        let count = self.chip.valid_channels(&mut list)?;
        self.firmware = Channels::from(&list[..count]);
        Ok(count)
    }

    fn now(&mut self) -> u64 { self.chip.host.clock.now_ns() }

    /// The channels the radio may use now: the firmware's, less those the station's limits leave out; none while the
    /// firmware refused the station's country.
    pub fn channels(&self) -> Channels {
        let mut out = Channels::default();
        if self.refused { return out; }
        for &c in self.firmware.as_slice() { if self.limits.map_or(true, |l| l.allowed & bit(c) != 0) { out.push(c); } }
        out
    }

    fn listen_only(&self, channel: u8) -> bool { self.limits.is_some_and(|l| l.listen & bit(channel) != 0) }

    pub fn info(&self) -> Info {
        let mut supported = Channels::default();
        for c in SUPPORTED { supported.push(c); }
        let channel = match self.link { Link::Up { channel, .. } => channel, _ => 0 };
        Info { mac: self.mac, bands: BAND_2GHZ, channels: self.channels(), supported, channel }
    }

    fn push(&mut self, happening: Happening) {
        if self.count == EVENTS { self.lost += 1; return; }
        self.queue[(self.head + self.count) % EVENTS] = happening;
        self.count += 1;
    }

    /// The oldest event.
    pub fn event(&mut self) -> Result<Happening, Refusal> {
        if self.count == 0 { return Err(Refusal::Empty); }
        let happening = self.queue[self.head];
        (self.head, self.count) = ((self.head + 1) % EVENTS, self.count - 1);
        Ok(happening)
    }

    /// Whether `event` (else `receive`) would answer empty now: no event waits for the station, or no frame (none goes
    /// by `receive` while the ring is served).
    pub fn nothing_for(&self, event: bool) -> bool { if event { self.count == 0 } else { self.waiting().1 == 0 } }

    /// Whether an event or a received frame waits, and how many frames do; frames that go to the ring are not counted.
    pub fn waiting(&self) -> (bool, u32) {
        let frames = if self.ring { 0 } else { self.chip.frames.len() as u32 };
        (self.count > 0 || frames > 0, frames)
    }

    /// A scan of `channels` (none: every channel the radio may use now), started; its end is a ScanDone. Passive where
    /// the limits leave any of them to listen on only (the firmware's escan has one type for all its channels), and
    /// over the firmware's channels, passive, while it refused the station's country. A channel of the chip's that the
    /// limits leave but the firmware's own country does not (12 and 13 under its `US`) is not scanned: invalid only a
    /// channel not the chip's, one the limits leave out, one twice, or none the firmware takes.
    pub fn scan(&mut self, channels: &[u8]) -> Result<(), Refusal> {
        if self.scanning.is_some() || matches!(self.link, Link::Joining(_)) { return Err(Refusal::Busy); }
        let allowed = if self.refused { self.firmware } else { self.channels() };
        let (mut seen, mut asked) = (0u64, Channels::default());
        for &c in channels {
            if !SUPPORTED.contains(&c) || seen & bit(c) != 0 { return Err(Refusal::Invalid); }
            if !self.refused && self.limits.is_some_and(|l| l.allowed & bit(c) == 0) { return Err(Refusal::Invalid); }
            seen |= bit(c);
            if allowed.contains(c) { asked.push(c); }
        }
        let list = if channels.is_empty() { allowed } else { asked };
        if list.count == 0 { return Err(Refusal::Invalid); }
        let passive = self.refused || list.as_slice().iter().any(|&c| self.listen_only(c));
        let mut chanspecs = [0u16; 64];
        for (k, &c) in list.as_slice().iter().enumerate() { chanspecs[k] = join::chanspec(c, self.chip.io_type); }
        self.chip.start_scan(passive, &chanspecs[..list.count]).map_err(|_| Refusal::Failed)?;
        let started = self.now();
        self.scanning = Some(Scanning { started, stopped: None });
        Ok(())
    }

    /// The last scan's networks from `from` on, RESULTS at most; busy while a scan runs.
    pub fn results(&self, from: u16) -> Result<&[Bss], Refusal> {
        if self.scanning.is_some() { return Err(Refusal::Busy); }
        let all = self.chip.scan.table.all();
        let from = (from as usize).min(all.len());
        Ok(&all[from..(from + RESULTS).min(all.len())])
    }

    /// A join of `ssid` at `bssid` (none: any of that SSID) on `channel`, open or WPA2-PSK (a CCMP or a TKIP group) with
    /// `pmk` for the firmware's supplicant, exactly 32 bytes (ignored for open); its outcome a LinkUp or a LinkDown. A link
    /// up is left first.
    pub fn join(&mut self, ssid: &[u8], bssid: [u8; 6], channel: u8, security: Security, pmk: &[u8]) -> Result<(), Refusal> {
        if self.scanning.is_some() || matches!(self.link, Link::Joining(_)) { return Err(Refusal::Busy); }
        if self.refused { return Err(Refusal::Failed); }
        if ssid.is_empty() || ssid.len() > 32 || bssid[0] & 1 != 0 || !self.channels().contains(channel) { return Err(Refusal::Invalid); }
        if security.keyed() && pmk.len() != join::PMK { return Err(Refusal::Invalid); }
        if security.keyed() && !self.supplicant { return Err(Refusal::Unsupported); }
        if matches!(self.link, Link::Up { .. }) { self.leave()?; }
        self.secure(security, pmk).map_err(|_| Refusal::Failed)?;
        let target = if bssid == [0; 6] { [0xFF; 6] } else { bssid };
        let chanspec = join::chanspec(channel, self.chip.io_type);
        match self.chip.set_variable("join", &join::join_params(ssid, target, chanspec, self.listen_only(channel))) {
            Ok(()) => {}
            Err(Error::Status(_)) => self.chip.command(sdpcm::SET_SSID, &join::ssid_params(ssid, target, chanspec)).map_err(|_| Refusal::Failed)?,
            Err(_) => return Err(Refusal::Failed),
        }
        let started = self.now();
        self.link = Link::Joining(Joining { bssid, channel, secure: security.keyed(), associated: false, linked: false, keyed: false, started, refused: false, reason: 0 });
        Ok(())
    }

    // The security the firmware is told before a join; the PMK's copies here wiped once sent.
    fn secure(&mut self, security: Security, pmk: &[u8]) -> Result<(), Error> {
        self.chip.set_u32("auth", join::AUTH_OPEN)?;
        match security {
            Security::Open => {
                self.chip.set_u32("wsec", join::WSEC_NONE)?;
                self.chip.set_u32("wpa_auth", join::WPA_AUTH_NONE)?;
                if self.supplicant { self.chip.set_u32("sup_wpa", 0)?; }
                Ok(())
            }
            Security::Wpa2Psk | Security::Wpa2PskTkipGroup => {
                self.chip.set_u32("wsec", if security == Security::Wpa2Psk { join::WSEC_AES } else { join::WSEC_AES | join::WSEC_TKIP })?;
                self.chip.set_u32("wpa_auth", join::WPA2_AUTH_PSK)?;
                self.chip.set_u32("sup_wpa", 1)?;
                let mut key = [0u8; join::PMK];
                key.copy_from_slice(pmk);
                let mut value = join::pmk_hex(&key);
                let set = self.chip.command(sdpcm::SET_WSEC_PMK, &value);
                join::wipe(&mut value);
                join::wipe(&mut key);
                set
            }
        }
    }

    /// The link or the join under way left (WLC_DISASSOC, the station leaving): a LinkDown at once, cause `left` with
    /// the reason sent, then the firmware's own end of the link awaited LEAVE_NS at most and taken silently. Nothing
    /// joined: nothing done, no event.
    pub fn leave(&mut self) -> Result<(), Refusal> {
        let (bssid, channel) = match self.link {
            Link::Idle => return Ok(()),
            Link::Joining(j) => (j.bssid, j.channel),
            Link::Up { bssid, channel } => (bssid, channel),
        };
        self.chip.command(sdpcm::DISASSOC, &join::disassoc(join::REASON_LEAVING, bssid)).map_err(|_| Refusal::Failed)?;
        self.down(bssid, channel, Cause::Left, join::REASON_LEAVING as u16);
        self.leaving = true;
        let start = self.now();
        while self.leaving && self.now().saturating_sub(start) < LEAVE_NS {
            if self.chip.poll().is_err() { break; }
            self.take_events();
            if self.leaving { self.chip.host.clock.sleep(); }
        }
        self.leaving = false;
        Ok(())
    }

    // The link ended: a LinkDown with its cause, the frames kept for it dropped.
    fn down(&mut self, bssid: [u8; 6], channel: u8, cause: Cause, reason: u16) {
        self.link = Link::Idle;
        self.chip.frames.clear();
        self.push(Happening { happened: Happened::LinkDown, bssid, channel, cause, reason });
    }

    /// One Ethernet frame sent over the link; busy while the firmware gives no window or holds data back.
    pub fn send(&mut self, frame: &[u8]) -> Result<(), Refusal> {
        if !matches!(self.link, Link::Up { .. }) || frame.len() < chip::ETHERNET_MIN || frame.len() > chip::FRAME_MAX { return Err(Refusal::Invalid); }
        match self.chip.send_frame(frame) {
            Ok(()) => Ok(()),
            Err(Error::NoCredit | Error::Flow(_)) => Err(Refusal::Busy),
            Err(_) => Err(Refusal::Failed),
        }
    }

    /// The oldest received Ethernet frame into `out`; its length. Empty while the ring is served.
    pub fn receive(&mut self, out: &mut [u8]) -> Result<usize, Refusal> {
        if self.ring { return Err(Refusal::Empty); }
        self.chip.frames.pop(out).ok_or(Refusal::Empty)
    }

    /// Serving a ring starts or ends; a frame held back from the last one is dropped.
    pub fn serve_ring(&mut self, on: bool) { self.ring = on; self.held = None; }

    /// One pass between the chip and `ring`: the frames the stack queued sent while the firmware takes them (one it
    /// answers busy held for the next pass, RING_TX attempts at most), then the received frames delivered while the ring has room, the chip polled
    /// again while more wait there (RING_POLLS at most). Frames taken with no link up, from another source address, or
    /// of no Ethernet frame's size are dropped, as the station's `send` refuses them.
    pub fn pump(&mut self, ring: &mut dyn Ring) -> Result<Moved, Error> {
        let mut moved = Moved::default();
        let mut frame = [0u8; chip::FRAME_MAX];
        for _ in 0..RING_TX {
            let length = match self.held.take() {
                Some((held, length)) => { frame[..length].copy_from_slice(&held[..length]); length }
                None => match ring.take(&mut frame) { Some(length) => length, None => break },
            };
            let up = matches!(self.link, Link::Up { .. });
            if !up || !(chip::ETHERNET_MIN..=chip::FRAME_MAX).contains(&length) || frame[6..12] != self.mac { moved.dropped += 1; continue; }
            match self.chip.send_frame(&frame[..length]) {
                Ok(()) => moved.sent += 1,
                Err(Error::NoCredit | Error::Flow(_)) => { self.held = Some((frame, length)); moved.held = true; break; }
                Err(error) => return Err(error),
            }
        }
        for polls in 0..=RING_POLLS {
            while let Some(oldest) = self.chip.frames.first() {
                if !ring.deliver(oldest) { return Ok(moved); }
                self.chip.frames.skip();
                moved.delivered += 1;
            }
            if polls == RING_POLLS || !self.chip.pending() { break; }
            self.poll()?;
        }
        Ok(moved)
    }

    /// Country `code`'s limits applied: a code to the firmware's `country` (`00`: the firmware's own again, where the
    /// station set another); the radio's info after. Invalid: a code that is not two capital letters nor `00`, a
    /// channel not the radio's or twice. Failed: the firmware refused the code, a link is left and nothing is sent
    /// until a code it takes is set.
    pub fn set_country(&mut self, code: &[u8], limits: &[Limit]) -> Result<Info, Refusal> {
        let world = code == b"00";
        if code.len() != 2 || !(world || code.iter().all(u8::is_ascii_uppercase)) { return Err(Refusal::Invalid); }
        let (mut allowed, mut listen) = (0u64, 0u64);
        for limit in limits {
            if !SUPPORTED.contains(&limit.channel) || allowed & bit(limit.channel) != 0 { return Err(Refusal::Invalid); }
            allowed |= bit(limit.channel);
            if limit.listen { listen |= bit(limit.channel); }
        }
        let value = if !world { Some(join::country([code[0], code[1]])) } else if self.country_set { self.original } else { None };
        if let Some(value) = value {
            if self.chip.set_variable("country", &value).is_err() {
                let _ = self.leave();
                (self.refused, self.limits) = (true, None);
                return Err(Refusal::Failed);
            }
            self.country_set = !world;
        }
        self.refused = false;
        self.limits = Some(Limits { code: [code[0], code[1]], allowed, listen });
        let _ = self.read_channels();
        if let Link::Up { channel, .. } | Link::Joining(Joining { channel, .. }) = self.link {
            if !self.channels().contains(channel) { let _ = self.leave(); }
        }
        Ok(self.info())
    }

    /// The firmware's frames read and its events taken (a join's steps, a link's end, a scan's end); a scan or a join
    /// past its deadline ended; frames that came with no link up dropped. The chip's error is the caller's to say.
    pub fn poll(&mut self) -> Result<(), Error> {
        let polled = self.chip.poll();
        self.take_events();
        self.deadlines();
        polled.map(drop)
    }

    // The chip's events through the link's states, each kept for the log; a scan's end; frames with no link up dropped.
    fn take_events(&mut self) {
        while let Some(e) = self.chip.events.pop() {
            self.on_event(&e);
            self.said.push(e);
        }
        if self.scanning.is_some() && !self.chip.scan.running {
            self.scanning = None;
            self.push(Happening { happened: Happened::ScanDone, bssid: [0; 6], channel: 0, cause: Cause::None, reason: 0 });
        }
        if !matches!(self.link, Link::Up { .. }) && !self.chip.frames.is_empty() {
            self.idle_frames += self.chip.frames.len() as u32;
            self.chip.frames.clear();
        }
    }

    fn on_event(&mut self, e: &Event) {
        let reason = e.reason.min(u16::MAX as u32) as u16;
        // What ends a link or a join, and its cause: the AP's or the firmware's deauthentication or disassociation, or
        // the link down alone (beacons lost).
        let ends = match e.kind {
            event::DEAUTH | event::DEAUTH_IND => Some(Cause::Deauthenticated),
            event::DISASSOC | event::DISASSOC_IND => Some(Cause::Disassociated),
            event::LINK if e.flags & LINK_UP == 0 => Some(Cause::Lost),
            _ => None,
        };
        match self.link {
            Link::Idle => { if self.leaving && (ends.is_some() || e.kind == event::SET_SSID) { self.leaving = false; } }
            Link::Joining(mut j) => {
                match e.kind {
                    event::AUTH | event::ASSOC | event::REASSOC if e.status == event::FAIL => { j.refused = true; j.reason = reason; }
                    event::SET_SSID if e.status == event::SUCCESS => { j.associated = true; if e.address != [0; 6] { j.bssid = e.address; } }
                    event::SET_SSID if j.refused => return self.down(j.bssid, j.channel, Cause::Refused, j.reason),
                    event::SET_SSID => return self.down(j.bssid, j.channel, Cause::NotFound, 0),
                    event::LINK if e.flags & LINK_UP != 0 => j.linked = true,
                    event::PSK_SUP if e.status == SUP_KEYED => j.keyed = true,
                    event::PSK_SUP => return self.down(j.bssid, j.channel, Cause::Handshake, reason),
                    _ => if let Some(cause) = ends {
                        return if j.refused { self.down(j.bssid, j.channel, Cause::Refused, j.reason) } else { self.down(j.bssid, j.channel, cause, reason) };
                    },
                }
                self.link = if j.associated && j.linked && (!j.secure || j.keyed) {
                    self.push(Happening { happened: Happened::LinkUp, bssid: j.bssid, channel: j.channel, cause: Cause::None, reason: 0 });
                    Link::Up { bssid: j.bssid, channel: j.channel }
                } else { Link::Joining(j) };
            }
            Link::Up { bssid, channel } => {
                if let Some(cause) = ends { return self.down(bssid, channel, cause, reason); }
                // Roaming is off; should the firmware still move to another BSS, the station hears of it as a new link.
                if e.kind == event::ROAM && e.status == event::SUCCESS && e.address != bssid && e.address != [0; 6] {
                    self.link = Link::Up { bssid: e.address, channel };
                    self.push(Happening { happened: Happened::LinkUp, bssid: e.address, channel, cause: Cause::None, reason: 0 });
                }
            }
        }
    }

    // A scan past SCAN_NS stopped, and ended ABORT_NS after its stop if its last event never came; a join past JOIN_NS
    // left.
    fn deadlines(&mut self) {
        let now = self.now();
        if let Some(s) = self.scanning {
            match s.stopped {
                None if now.saturating_sub(s.started) >= chip::SCAN_NS => {
                    let _ = self.chip.stop_scan();
                    self.scanning = Some(Scanning { stopped: Some(now), ..s });
                    self.take_events();
                }
                Some(at) if now.saturating_sub(at) >= chip::ABORT_NS => {
                    self.chip.scan.running = false;
                    self.take_events();
                }
                _ => {}
            }
        }
        if let Link::Joining(j) = self.link {
            if now.saturating_sub(j.started) >= JOIN_NS {
                let _ = self.chip.command(sdpcm::DISASSOC, &join::disassoc(join::REASON_LEAVING, j.bssid));
                self.down(j.bssid, j.channel, Cause::Timeout, 0);
            }
        }
    }
}
