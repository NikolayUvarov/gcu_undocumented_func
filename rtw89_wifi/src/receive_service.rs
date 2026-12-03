//! wlanhw.wit 2.0 served receive-only on the startup session, before any channel is calibrated (213-KRN-0123's gate).
//! Every channel is tuned passively, so the station's scans hear them all. Nothing is sent until a country is applied:
//! the first `send` but a probe request on a channel it allows calibrates that channel and hands the endpoint to the data
//! service. On a channel the country keeps listen-only (radar or NO-IR), only a frame to an access point whose beacon was
//! heard on it since the tune admits it (213-DRV-0087); nothing is sent there before, not even the calibration's bursts.

use crate::{args::Platform, band, board::Board, btc_session::{DeviceIo, Inbox, Session, connection, data_mode, listen::{self, Cause, Order}},
    channel_power::Constraints, channel_rfk, country::{Limits, Refusal}, download::{self, DefaultTables}, frames, initial_phy,
    native_dma::Queues, phy::{Phy, channel::{self, Policy, Rule, calibration_policy::{PlatformInput, Resolved}}},
    phycap::Capabilities, post_mac, ppdu, rx, rxdesc, service, station::{self, Filter}};
use crate::io::{self, Fault, FaultKind};
use mind::{idl::{codec::List, wire, wlanhw}, ipc::Endpoint, sys, time};

const RECEIVE: usize = 9;
const POLL_MS: u32 = 2;
const POLLS: usize = 8;
const WAIT_MS: u64 = 1000;
const WAITERS: usize = 4;
const FRAMES: usize = 4;
const FRAME_BYTES: usize = frames::HEADER_BYTES + frames::FRAME_MAX;
/// A bench switch (213-DRV-0091, 0102, 0104): true adds the minute's detail lines to main's three and probes held frames;
/// false, for a machine in use, does neither.
pub const MINUTE_DETAIL: bool = false;

/// One path's calibration results at admission (213-DRV-0091). IQK: LOK's IDAC and VBUF words and whether they fall in
/// Linux's ranges (`_lok_finetune_check`), the one-shots' failure flags (LOK, TX and RX, NCTL's report flag), the restore;
/// DPK: TXAGC, thermal, the sync's correlation and DC (Linux's `_dpk_sync_check`: DC at most 200, correlation at least
/// 170); TSSI: the alignment words and the two reports.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CalibrationPath { pub lok_idac: u32, pub lok_vbuf: u32, pub lok_range_fail: bool, pub lok_fails: u8, pub tx_fails: u8,
    pub rx_fails: u8, pub restore_fail: bool, pub iqk_tx: u32, pub iqk_rx: u32, pub dpk_txagc: u8, pub dpk_thermal: u8,
    pub dpk_correlation: u8, pub dpk_dc: [u16; 2], pub tssi_alignment: [u32; 4], pub tssi_reports: [u16; 2] }
impl CalibrationPath {
    /// Linux's DPK sync criterion (rtw8852b_rfk.c `_dpk_sync_check`).
    pub fn dpk_ok(&self) -> bool { self.dpk_dc[0] <= 200 && self.dpk_dc[1] <= 200 && self.dpk_correlation >= 170 }
    /// Linux's IQK outcome: no one-shot failed and LOK in range.
    pub fn iqk_ok(&self) -> bool { !self.lok_range_fail && self.lok_fails == 0 && self.tx_fails == 0 && self.rx_fails == 0 && !self.restore_fail }
}
fn calibration(calibrated: &channel_rfk::Completed) -> [CalibrationPath; 2] {
    let count = |flags: [bool; 4]| flags.iter().filter(|f| **f).count() as u8;
    [0, 1].map(|path| {
        let (i, d) = (calibrated.iqk.results[path], calibrated.dpk.data.paths[path]);
        CalibrationPath { lok_idac: i.lok_idac, lok_vbuf: i.lok_vbuf, lok_range_fail: i.lok_range_fail, lok_fails: count(i.lok_fail),
            tx_fails: count(i.tx_fail), rx_fails: count(i.rx_fail), restore_fail: i.restore_fail, iqk_tx: i.tx_result, iqk_rx: i.rx_result,
            dpk_txagc: d.txagc, dpk_thermal: d.thermal, dpk_correlation: d.correlation, dpk_dc: d.dc,
            tssi_alignment: calibrated.tssi.alignment[path], tssi_reports: calibrated.tssi.reports[path] }
    })
}

/// What the driver logs while it serves; the native entry prints them in the agreed words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// `[RTW89] SERVING WLANHW: RECEIVE ONLY UNTIL A COUNTRY IS APPLIED`, on this channel.
    Serving { channel: u8 },
    /// A well-formed `set-country` taken; `applied` unless the platform's power policy is unknown (213-KRN-0122).
    CountryTaken { code: [u8; 2], channels: usize, listen_only: usize, applied: bool },
    /// The station sent before it gave a country: the world rules (00) taken in its place (801-DRV-0071).
    NoCountry { channels: usize, listen_only: usize },
    /// A channel admitted with the country unknown (00): its maximum per NTX and the limit that holds it to 75 %, half-dBm.
    Capped { channel: u8, maximum: [i8; 2], limit: [i8; 2] },
    /// `[RTW89] DATAPATH ADMITTED ON CHANNEL n`: calibrated under the station's country, and served for data; the
    /// registers a data mode's stop reports, as they are now.
    Admitted { channel: u8, registers: crate::btc_session::Snapshot },
    /// A scan the station ended (its filter left `all-beacons`): its passive tunes, the longest, the frames kept for the
    /// station and those dropped because four were already waiting; of the PPDU status reports, those that gave a kept
    /// frame its signal, came after the station had taken it, or followed no kept frame (213-DRV-0087).
    Scanned { tunes: u32, longest_us: u64, kept: u32, dropped: u32, measured: u32, late: u32, unmatched: u32 },
    /// The data mode outlasted the firmware's n-th recovery (data_mode's OUTLAST_SER): SER_DBG_INFO and CMAC_ERR_ISR
    /// then, when the BB was out of reset, whether the driver restored the scheduler after `waited_us` or the firmware did,
    /// and whether it was found right after a coexistence reconcile.
    Recovered { count: u32, ser: u32, cmac: u32, bb_us: u64, restored: bool, waited_us: u64, after_reconcile: bool },
    /// A `set-country` in data mode: `kept` if it still lets the radio send on the admitted `channel` at no less EIRP;
    /// if not, `enforced` when sending stops, and otherwise only logged (service.rs's KEEP_SENDING).
    DataCountry { code: [u8; 2], channel: u8, kept: bool, enforced: bool },
    /// The `count`-th send that outran its time (service.rs's KEEP_LATE): its submissions finished, whether the last was
    /// fetched and released, its length and age; answered as not acknowledged, its release awaited.
    LateFrame { count: u32, finished: u8, fetched: bool, released: bool, length: u16, age_us: u64 },
    LateRelease { ms: u64, attempts: u8, acked: bool },
    /// No Wi-Fi frame for `quiet_ms` in data mode (service.rs's QUIET_MS): the frames before, the sends finished and
    /// acknowledged since; the service stops (801-DRV-0071).
    Stalled { channel: u8, quiet_ms: u64, frames: u64, sent: u32, acked: u32 },
    /// The station asked `asked`, off the admitted `channel` (213-DRV-0133), the firmware still told of a link or not:
    /// answered `no-device`, the data mode ends, and the driver restarts to listen on every channel.
    Left { channel: u8, asked: u8, linked: bool },
    /// `count` unicast sends in a row not acknowledged over `ms`; the last frame heard `heard_ms` ago. Logged once a run.
    Unheard { channel: u8, count: u32, ms: u64, heard_ms: u64 },
    /// A send refused on a listen-only channel (213-DRV-0087): no beacon of its receiver heard there since the tune, or a
    /// probe request; logged once a tune.
    ListenOnly { channel: u8, receiver: [u8; 6], heard: usize },
    /// A channel whose admission the calibration's policy refused before anything was sent there (213-DRV-0116): the
    /// station's sends there are refused until its country changes, and the radio stays up receiving.
    NotAdmitted { channel: u8, reason: &'static str },
    /// An access point first heard on a 5 GHz channel in this run (213-DRV-0087), the first HEARD_LOGGED of them.
    Heard5 { channel: u8, bssid: [u8; 6] },
    /// The receiver a send was refused for on a listen-only channel (`ListenOnly`), heard there `tune_ms` after the tune and
    /// `send_ms` after the refused send (213-DRV-0087): how long the station has to wait before it may send.
    ListenHeard { channel: u8, bssid: [u8; 6], tune_ms: u64, send_ms: u64 },
    /// In data mode, once a minute while they change (service.rs's SIGNALS_MS), since the admission: the frames kept for
    /// the station, and of the PPDU status reports those that gave one its signal, came after it was handed on, or
    /// followed no kept frame (213-DRV-0087).
    Signals { channel: u8, kept: u64, measured: u32, late: u32, unmatched: u32 },
    /// In data mode, every minute (213-DRV-0090), since the admission: the Wi-Fi frames received, those kept for the
    /// station, filtered out, invalid and dropped with the inbox full; the PPDU status reports; the beacons of the
    /// station's filter's `bssid`, and the other beacons the filter refused (and on the first minute, the first frames it
    /// refused);
    /// the sends answered, acknowledged and late; the holes and the longest. The registers on the first minute and every
    /// tenth (service.rs's PROBE_MINUTES), for a good link's.
    Traffic { channel: u8, wifi: u64, kept: u64, filtered: u64, invalid: u64, pressure: u64, ppdu: u64, beacons: u64,
        bssid: [u8; 6], other_beacons: u64, refused: Option<data_mode::Refused>, sent: u64,
        acked: u64, late: u32, holes: u32, longest_ms: u64, probe: Option<data_mode::Probe>, errors: data_mode::Errors,
        polls: [crate::rx::Polls; 2], tx: data_mode::TxMinute, floor: data_mode::FloorMinute },
    /// 213-DRV-0102: the detection floor written as Linux's DIG and EDCCA would hold it for the joined access point at
    /// `dbm` (the mean of `measured` beacons), and the registers read back; or not written on a band never joined before.
    FloorSet { channel: u8, dbm: i8, measured: u32, ofdm_pd: u8, cck_pd: u8, edcca: u8, written: bool, registers: [u32; 4] },
    FloorRefused { channel: u8 },
    /// DETECTION_FLOOR_ALTERNATES: Linux's values for the AP at `dbm` and those `found` before any write; the next whole
    /// minute holds the found ones, the one after Linux's, and so on.
    FloorAlternates { channel: u8, dbm: i8, measured: u32, ofdm_pd: u8, cck_pd: u8, edcca: u8, found: [u32; 4] },
    /// A late frame's probe while the MAC still holds it (`held`, the n-th late), or once a frame released in time beside
    /// it (213-DRV-0091): the time since its submission, where in the beacon interval it was submitted and is now, and
    /// what may hold it.
    Held { n: u32, held: bool, ms: u64, submitted: data_mode::Phase, at: data_mode::Phase, registers: data_mode::Held },
    /// The channel's calibrations at admission (213-DRV-0091), each path against Linux's criteria in rtw8852b_rfk.c.
    Calibrated { channel: u8, dpk_gain_scale: u8, paths: [CalibrationPath; 2] },
    /// The `n`-th hole (213-DRV-0090): no beacon of the joined `bssid` for `ms` (`by_beacons`), or, while none of its beacons
    /// reaches the host, no Wi-Fi frame at all; since its last one, the Wi-Fi frames, those kept, the PPDU reports and the
    /// frames dropped with the inbox full, the sends answered and acknowledged, and whether one is pending; the registers,
    /// for the first service.rs's HOLES_PROBED.
    Hole { n: u32, channel: u8, bssid: [u8; 6], by_beacons: bool, ms: u64, wifi: u64, kept: u64, ppdu: u64, pressure: u64, sent: u64, acked: u64,
        pending: bool, probe: Option<data_mode::Probe> },
    /// A station register check that met an unreadable CMAC domain (DEADBEEF) and went on (213-DRV-0091): the n-th, the
    /// register and value first read, the reads and the time until it answered, SER_DBG_INFO before and after, and
    /// whether a firmware recovery was outlasted meanwhile.
    Unreadable { count: u32, register: usize, value: u32, reads: u32, waited_us: u64, ser_before: u32, ser_after: u32, recovered: bool },
    /// The firmware's n-th error code (213-DRV-0091): HALT_C2H_CTRL and HALT_C2H as read, SER_DBG_INFO then, and the code
    /// by mac.h's name with its level and ser.c's event. Nothing is answered to the firmware.
    FirmwareError { count: u32, ctrl: u32, raw: u32, ser: u32, code: u32, name: &'static str, level: data_mode::Level, event: &'static str },
    /// The n-th check that found HISR0's halt bits (HALT_C2H, WDT_TIMEOUT) set under this driver's mask (213-DRV-0091),
    /// with HALT_C2H_CTRL and SER_DBG_INFO then, and PCI Status bit 3 (INTx asserted) if read; the bits cleared as Linux's
    /// rtw89_pci_recognize_intrs does.
    HaltStatus { count: u32, hisr: u32, ctrl: u32, ser: u32, intx: Option<bool> },
    /// The n-th step of SER_DBG_INFO a check saw (213-DRV-0091): from and to, the time since the check before, and RXQ's and
    /// RPQ's polls so far that minute (the longest gap between two, the most descriptors waiting at one).
    SerStep { count: u32, from: u32, to: u32, since_us: u64, polls: [crate::rx::Polls; 2] },
    /// The firmware told of the station's link (213-DRV-0091): connected to `bssid` as `aid` (join info and address CAM as
    /// INFRA), or no link again (None); `was`, the AID before; the registers just before and after, the first two times.
    Linked { channel: u8, bssid: [u8; 6], aid: Option<u16>, was: Option<u16>, before: Option<data_mode::Probe>, after: Option<data_mode::Probe> },
    /// Port 0 set for INFRA (`linked`) or for NO_LINK again (213-DRV-0091 step 2); the registers after, the first times.
    Port { channel: u8, linked: bool, after: Option<data_mode::Probe> },
    /// The `n`-th hole closed by a beacon, `ms` after the last one before it; the counts since it opened; the registers.
    HoleEnded { n: u32, ms: u64, wifi: u64, kept: u64, ppdu: u64, pressure: u64, sent: u64, acked: u64, probe: Option<data_mode::Probe> },
}

#[derive(Debug)]
pub enum Stop { Setup(listen::Failure), Radio(Cause), Ipc(sys::Error), Clock, Retune(Retune), Admission(Admission), Data(Data) }

// The details below are read by Debug alone: the native entry prints the stop.
/// A passive tune to `channel` that failed; `failure` is None when no policy exists for it.
#[derive(Debug)]
#[allow(dead_code)]
pub struct Retune { pub channel: u8, failure: Option<channel::Failure> }
/// The admission of `channel` that failed, at the stage `failure` names.
#[derive(Debug)]
#[allow(dead_code)]
pub struct Admission { pub channel: u8, failure: connection::Failure }
/// The data service's end: its failure, if any, the data owner's shutdown and the registers it found.
#[derive(Debug)]
#[allow(dead_code)]
pub struct Data { failure: Option<service::Fatal>, shutdown: data_mode::Shutdown, registers: Option<crate::btc_session::Snapshot>,
    changes: service::Changes }
impl Stop {
    /// The data mode ended because the station tuned elsewhere (213-DRV-0133): the admitted channel and the one asked.
    pub fn left(&self) -> Option<(u8, u8)> {
        match self { Stop::Data(Data { failure: Some(service::Fatal::Left(l)), .. }) => Some((l.channel, l.asked)), _ => None }
    }
}
/// The data service's end as `serve` returns it.
pub(crate) fn data_stop<B: DeviceIo>(stopped: service::Stopped<'_, '_, '_, '_, '_, '_, '_, B>) -> Stop {
    Stop::Data(Data { failure: stopped.failure, shutdown: stopped.shutdown, registers: stopped.owner.snapshot(), changes: stopped.changes })
}

struct Waiter { call: wire::Call, deadline: u64 }
// One scan's counts, from the filter that began it.
#[derive(Clone, Copy, Default)]
struct Tally { tunes: u32, longest_us: u64, kept: u32, dropped: u32 }

/// What a request asks of the radio beyond its reply: a passive tune, answered after it, or the admission of a channel,
/// with the access point heard there when the country keeps it listen-only.
pub(crate) enum Ask { Tune(u8, wire::Call), Admit(u8, Option<Heard>) }

/// An access point whose beacon or probe response was received on `channel` since the last tune, `at_ms` the latest.
/// Only the receive path makes one; it is the evidence a listen-only channel needs before anything is sent there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Heard { channel: u8, bssid: [u8; 6], at_ms: u64 }
// Read by the host cases.
#[allow(dead_code)]
impl Heard {
    pub(crate) fn channel(&self) -> u8 { self.channel }
    pub(crate) fn bssid(&self) -> [u8; 6] { self.bssid }
    pub(crate) fn at_ms(&self) -> u64 { self.at_ms }
}
const HEARD: usize = 16;
const HEARD_LOGGED: usize = 16;

fn address(value: u64) -> [u8; 6] { core::array::from_fn(|i| (value >> (40 - 8 * i)) as u8) }
fn packed(value: [u8; 6]) -> u64 { value.into_iter().fold(0, |word, byte| (word << 8) | u64::from(byte)) }

pub(crate) struct ReceiveOnly {
    mac: [u8; 6], channel: u8, filter: Filter, limits: Option<Limits>, settings: u64, admits: bool, ask: Option<Ask>,
    frames: [[u8; FRAME_BYTES]; FRAMES], lengths: [usize; FRAMES], head: usize, count: usize, dropped: u64,
    waiters: [Option<Waiter>; WAITERS], last_ms: u64, failure: Option<Stop>, tally: Tally,
    // The hardware filter: narrowed for a network's filter once a send admits its channel (`narrow`), and a change the
    // serving loop has to apply.
    narrow: bool, narrowing: Option<bool>,
    // A channel the client set: until then `info` says 0, how wlan tells a restarted radio (550-NET-0061).
    set: bool,
    // The access points heard on `channel` since its tune (213-DRV-0087), and whether a refusal was logged since.
    heard: [Option<Heard>; HEARD], told: bool,
    // When the last tune ended, the receiver of a send refused on this listen-only channel since and when, and its
    // first beacon after, to be logged (213-DRV-0087).
    tuned_ms: u64, refused: Option<([u8; 6], u64)>, refused_heard: Option<(u8, [u8; 6], u64, u64)>,
    // The 5 GHz access points logged so far (Event::Heard5), and those heard since the last step, not yet logged.
    logged: [(u8, [u8; 6]); HEARD_LOGGED], logged_count: usize, fresh: [Option<(u8, [u8; 6])>; 4],
    // The frame kept last, for the report that follows it (213-DRV-0087).
    signal: ppdu::Matcher,
    // Channels whose admission the policy refused under the limits now (213-DRV-0116), a bit each.
    not_admitted: [u64; 3],
}

impl ReceiveOnly {
    /// `admits`: the platform's power policy is known (213-KRN-0122), so a country can be applied.
    pub(crate) fn new(mac: [u8; 6], channel: u8, admits: bool) -> Self {
        Self { mac, channel, filter: Filter::new(mac, true, [0; 6], [0; 6]), limits: None, settings: 0, admits, ask: None,
            frames: [[0; FRAME_BYTES]; FRAMES], lengths: [0; FRAMES], head: 0, count: 0, dropped: 0,
            waiters: [const { None }; WAITERS], last_ms: time::monotonic_ns() / 1_000_000, failure: None, tally: Tally::default(),
            narrow: false, narrowing: None, set: false, heard: [None; HEARD], told: false, tuned_ms: 0, refused: None, refused_heard: None,
            logged: [(0, [0; 6]); HEARD_LOGGED], logged_count: 0, fresh: [None; 4], signal: ppdu::Matcher::default(),
            not_admitted: [0; 3] }
    }
    pub(crate) fn limits(&self) -> Option<&Limits> { self.limits.as_ref() }
    /// The `set-country` requests taken so far, which number the next.
    pub(crate) fn settings(&self) -> u64 { self.settings }
    /// The station's filter, which the admitted channel keeps.
    pub(crate) fn filter(&self) -> Filter { self.filter }
    /// A hardware filter change to apply: true narrows it to the station's (SCAN_OPEN set), false opens it for a scan.
    pub(crate) fn take_narrowing(&mut self) -> Option<bool> { self.narrowing.take() }
    #[cfg(test)]
    pub(crate) fn dropped(&self) -> u64 { self.dropped }
    pub(crate) fn take_ask(&mut self) -> Option<Ask> { self.ask.take() }
    /// The passive tune `Ask::Tune` asked for is done, in `took_us`: frames heard before it are of another channel.
    pub(crate) fn tuned(&mut self, channel: u8, took_us: u64) {
        self.channel = channel; self.set = true; self.head = 0; self.count = 0; self.heard = [None; HEARD]; self.told = false;
        self.tuned_ms = time::monotonic_ns() / 1_000_000; self.refused = None;
        self.signal.forget();
        self.tally.tunes = self.tally.tunes.saturating_add(1); self.tally.longest_us = self.tally.longest_us.max(took_us);
    }
    /// The admission of `channel` refused by the policy (213-DRV-0116): its sends refused from now on under these limits,
    /// the filter opened again as before the send that asked it, the refusal logged.
    pub(crate) fn not_admitted(&mut self, channel: u8, reason: &'static str, events: &mut impl FnMut(Event)) {
        if let Some(word) = self.not_admitted.get_mut(usize::from(channel) / 64) { *word |= 1 << (channel % 64); }
        if self.narrow { self.narrow = false; self.narrowing = Some(false); }
        events(Event::NotAdmitted { channel, reason });
    }
    fn refused_here(&self, channel: u8) -> bool {
        self.not_admitted.get(usize::from(channel) / 64).is_some_and(|word| word >> (channel % 64) & 1 == 1)
    }
    /// Before the data service takes the endpoint: every waiter answered, no frame kept.
    pub(crate) fn hand_over(&mut self) {
        for waiter in &mut self.waiters { if let Some(waiter) = waiter.take() { let _ = wlanhw::reply_wait(waiter.call, 0); } }
        self.head = 0; self.count = 0; self.signal.forget();
    }
    // A country is applied and lets this radio send on `channel`: freely, or on a listen-only channel to `receiver` alone,
    // an access point heard there since the tune (wlanhw 1.2: no probe request). Ok carries that access point, if needed.
    fn sends_on(&self, channel: u8, receiver: [u8; 6]) -> Result<Option<Heard>, ()> {
        let applied = self.limits.as_ref().filter(|_| self.admits).and_then(|l| l.applied(channel)).ok_or(())?;
        if !applied.listen { return Ok(None); }
        self.heard.iter().flatten().find(|h| h.channel == channel && h.bssid == receiver).copied().map(Some).ok_or(())
    }
    #[cfg(test)]
    pub(crate) fn heard(&self) -> impl Iterator<Item = &Heard> { self.heard.iter().flatten() }
    // A beacon or probe response of a BSS (its source is the BSSID) is evidence that its access point is on this channel.
    fn hear(&mut self, mpdu: &[u8]) {
        if mpdu.len() < 24 || !matches!(mpdu[0], 0x80 | 0x50) || mpdu[10..16] != mpdu[16..22] { return; }
        let bssid: [u8; 6] = mpdu[16..22].try_into().unwrap();
        let at_ms = time::monotonic_ns() / 1_000_000;
        let heard = Heard { channel: self.channel, bssid, at_ms };
        if let Some((receiver, sent_ms)) = self.refused.filter(|(r, _)| *r == bssid) {
            self.refused = None;
            self.refused_heard = Some((self.channel, receiver, at_ms.saturating_sub(self.tuned_ms), at_ms.saturating_sub(sent_ms)));
        }
        if let Some(slot) = self.heard.iter_mut().find(|h| h.is_some_and(|h| h.bssid == bssid) || h.is_none()) { *slot = Some(heard); }
        let new = (self.channel, bssid);
        if self.channel > 14 && self.logged_count < HEARD_LOGGED && !self.logged[..self.logged_count].contains(&new)
            && !self.fresh.contains(&Some(new)) {
            if let Some(slot) = self.fresh.iter_mut().find(|f| f.is_none()) { *slot = Some(new); }
        }
    }

    fn take(&mut self, order: Order, channel: rx::Channel, packet: rxdesc::Packet, buffer: &[u8]) {
        // A report's signal goes on the frame just before it, while the station has not taken that frame yet.
        if let Order::Report(frame) = order {
            if let Some((at, signal)) = self.signal.report(frame, packet, buffer) { self.frames[at][frames::SIGNAL] = signal; }
            return;
        }
        let Order::Frame(number) = order else { return };
        if channel != rx::Channel::Rxq || packet.kind != rxdesc::TYPE_WIFI { return; }
        let Ok(frame) = frames::from_packet(packet, buffer) else { return };
        if self.set { self.hear(frame.mpdu()); }
        if !self.filter.accepts(frame.mpdu()) { return; }
        if self.count == FRAMES {
            self.dropped = self.dropped.saturating_add(1); self.tally.dropped = self.tally.dropped.saturating_add(1); return;
        }
        let at = (self.head + self.count) % FRAMES;
        if let Ok(length) = frame.write(self.channel, self.filter.all_beacons(), &mut self.frames[at]) {
            self.lengths[at] = length; self.count += 1; self.tally.kept = self.tally.kept.saturating_add(1);
            self.signal.kept(number, at, buffer);
        }
    }
    fn progress<B: DeviceIo>(&mut self, session: &mut Session<'_, '_, '_, B>, now: u64) -> Result<(), Stop> {
        for _ in 0..POLLS {
            let (received, _) = session.poll_frames(|o, c, p, b| self.take(o, c, p, b)).map_err(Stop::Radio)?;
            if received == [false, false] { break; }
        }
        let waiting = self.count as u32;
        for waiter in &mut self.waiters {
            if waiter.as_ref().is_some_and(|w| waiting != 0 || now >= w.deadline) {
                let _ = wlanhw::reply_wait(waiter.take().unwrap().call, waiting);
            }
        }
        Ok(())
    }
    fn fail(&mut self, stop: Stop) {
        if self.failure.is_none() { self.failure = Some(stop); }
        for waiter in &mut self.waiters { if let Some(waiter) = waiter.take() { let _ = wlanhw::reply_wait(waiter.call, 0); } }
    }
    // No country from the station: the world rules in its place, so a radio that sent before is not silenced (801-DRV-0071).
    fn world(&mut self, events: &mut impl FnMut(Event)) {
        self.settings = self.settings.saturating_add(1);
        let Ok(taken) = Limits::world(self.settings) else { return };
        let listen_only = taken.channels().filter(|&ch| taken.applied(ch).is_some_and(|a| a.listen)).count();
        events(Event::NoCountry { channels: taken.channels().count(), listen_only });
        self.limits = Some(taken); self.not_admitted = [0; 3];
    }
    fn info(&self) -> wlanhw::Info {
        // Its own channels are 1 to 13 and the 5 GHz ones at 20 MHz (wlanhw.wit 2.0, 213-DRV-0087), each tuned passively;
        // an applied country leaves its own.
        let mut channels = List::default();
        match &self.limits { Some(limits) if self.admits => for ch in limits.channels() { channels.push(ch); },
            _ => for ch in band::SUPPORTED { channels.push(ch); } }
        let mut supported = List::default(); for ch in band::SUPPORTED { supported.push(ch); }
        let bands = mind::network::BAND_2GHZ | mind::network::BAND_2GHZ_OFDM | mind::network::BAND_5GHZ;
        wlanhw::Info { mac: packed(self.mac), bands,
            channels, supported, frame_max: frames::FRAME_MAX as u16, channel: if self.set { self.channel } else { 0 } }
    }

    /// One receive and one bounded RX step; continuous traffic on either side cannot starve the other.
    pub(crate) fn step<B: DeviceIo>(&mut self, session: &mut Session<'_, '_, '_, B>, events: &mut impl FnMut(Event)) -> bool {
        if self.failure.is_some() { return false; }
        let received = Endpoint::SERVICE.recv_timeout(RECEIVE, POLL_MS);
        let now = time::monotonic_ns() / 1_000_000;
        if now < self.last_ms { self.fail(Stop::Clock) } else { self.last_ms = now; if let Err(e) = self.progress(session, now) { self.fail(e) } }
        for fresh in &mut self.fresh {
            let Some((channel, bssid)) = fresh.take() else { continue };
            if self.logged_count < HEARD_LOGGED { self.logged[self.logged_count] = (channel, bssid); self.logged_count += 1; }
            events(Event::Heard5 { channel, bssid });
        }
        if let Some((channel, bssid, tune_ms, send_ms)) = self.refused_heard.take() { events(Event::ListenHeard { channel, bssid, tune_ms, send_ms }); }
        match received {
            Ok(request) => self.dispatch(request, now, events),
            Err(sys::Error::Other(code)) if code == mind::abi::ERR_TIMEOUT => {}
            Err(error) => self.fail(Stop::Ipc(error)),
        }
        self.failure.is_none()
    }
    fn dispatch(&mut self, received: mind::ipc::Received, now: u64, events: &mut impl FnMut(Event)) {
        let mut scratch = [0; wlanhw::REQUEST_MAX];
        let (request, call) = match wlanhw::decode(&received, RECEIVE, &mut scratch) {
            Ok(decoded) => decoded,
            Err(reason) => { if received.is_call { let _ = wire::reject(reason); } return }
        };
        if self.failure.is_some() { absent(request, call); return }
        match request {
            wlanhw::Request::Info => { let _ = wlanhw::reply_info(call, Ok(&self.info())); }
            wlanhw::Request::SetChannel { channel } => {
                if channel == self.channel { self.set = true; let _ = wlanhw::reply_set_channel(call, Ok(())); return }
                let left = self.limits.as_ref().filter(|_| self.admits).is_none_or(|l| l.applied(channel).is_some());
                if band::band(channel).is_none() || !left || self.ask.is_some() {
                    let _ = wlanhw::reply_set_channel(call, Err(wlanhw::Error::Invalid)); return
                }
                // Answered after the passive tune, which the serving loop runs.
                let mut call = call;
                if call.defer().is_err() { let _ = wlanhw::reply_set_channel(call, Err(wlanhw::Error::Busy)); return }
                self.ask = Some(Ask::Tune(channel, call));
            }
            wlanhw::Request::SetFilter { filter } => {
                let (tally, signals) = (core::mem::take(&mut self.tally), core::mem::take(&mut self.signal.signals));
                if self.filter.all_beacons() && !filter.all_beacons {
                    let (Tally { tunes, longest_us, kept, dropped }, ppdu::Signals { measured, late, unmatched }) = (tally, signals);
                    events(Event::Scanned { tunes, longest_us, kept, dropped, measured, late, unmatched });
                }
                self.filter = Filter::new(self.mac, filter.all_beacons, address(filter.bssid), address(filter.own));
                self.head = 0; self.count = 0; self.signal.forget();
                // A scan's filter opens the hardware's at once. A network's narrows it only when a send admits the channel
                // (`Request::Send`): narrowed, the hardware checks beacons against a BSSID this mode never sets and drops
                // them all, the very ones a listen-only channel waits for (the Ryzen on channel 100, 2026-11-26).
                if filter.all_beacons && self.narrow { self.narrow = false; self.narrowing = Some(false); }
                let _ = wlanhw::reply_set_filter(call, Ok(()));
            }
            // No calibrated channel, so nothing is sent. Under a country that lets it send here, the first `send` admits this
            // channel: `busy` now, and the station's next try goes out through the data service. A probe request admits
            // nothing: a scan visits every channel, and Linux too calibrates a channel when the station joins there
            // (rtw89_core_sta_add), not on each scan hop; the scan stays receive-only.
            // A send before the station tuned this driver is refused: the fresh driver of a restart keeps channel 0 in `info`,
            // so the station sees the restart, and no channel or rules are taken that it never set (801-DRV-0071).
            wlanhw::Request::Send { frame, .. } => {
                let probe = frame.first().is_some_and(|control| control & 0xfc == 0x40);
                if !probe && self.set && self.limits.is_none() && self.admits { self.world(events); }
                let receiver: [u8; 6] = frame.get(4..10).and_then(|r| r.try_into().ok()).unwrap_or([0xff; 6]);
                let refused_here = self.refused_here(self.channel);
                let allowed = if probe || !self.set || refused_here { Err(()) } else { self.sends_on(self.channel, receiver) };
                let admit = allowed.is_ok() && self.ask.is_none();
                let _ = wlanhw::reply_send(call, Err(if admit { wlanhw::Error::Busy } else { wlanhw::Error::Failed }));
                if let (true, Ok(heard)) = (admit, allowed) {
                    self.ask = Some(Ask::Admit(self.channel, heard));
                    // Narrowed before the calibration, as Linux's outside a scan: a scan's filter let the whole busy channel
                    // through, and the firmware's recovery then reset the BB under the calibration (the Ryzen, 2026-11-08).
                    if !self.filter.all_beacons() && !self.narrow { self.narrow = true; self.narrowing = Some(true); }
                }
                let listen = self.limits.as_ref().filter(|_| self.admits).and_then(|l| l.applied(self.channel)).is_some_and(|a| a.listen);
                if allowed.is_err() && listen && self.set && !self.told && !refused_here {
                    self.told = true; events(Event::ListenOnly { channel: self.channel, receiver, heard: self.heard.iter().flatten().count() });
                    self.refused = Some((receiver, now));
                }
            }
            wlanhw::Request::Receive => {
                if self.count == 0 { let _ = wlanhw::reply_receive(call, Err(wlanhw::Error::Empty)); return }
                let at = self.head;
                let _ = wlanhw::reply_receive(call, Ok(&self.frames[at][..self.lengths[at]]));
                self.head = (at + 1) % FRAMES; self.count -= 1; self.signal.handed(at);
            }
            wlanhw::Request::Wait => {
                let count = self.count as u32;
                if count != 0 { let _ = wlanhw::reply_wait(call, count); return }
                let Some(deadline) = now.checked_add(WAIT_MS) else { let _ = wlanhw::reply_wait(call, 0); self.fail(Stop::Clock); return };
                let mut call = call;
                match self.waiters.iter_mut().find(|entry| entry.is_none()) {
                    Some(entry) if call.defer().is_ok() => *entry = Some(Waiter { call, deadline }),
                    _ => { let _ = wlanhw::reply_wait(call, 0); }
                }
            }
            wlanhw::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); let _ = wlanhw::reply_attach(call, Err(wlanhw::Error::Invalid)); }
            wlanhw::Request::Kick => { let _ = wlanhw::reply_kick(call, Err(wlanhw::Error::Invalid)); }
            wlanhw::Request::SetCountry { code, limits, .. } => {
                self.settings = self.settings.saturating_add(1);
                let pairs = limits.as_slice().iter().map(|l| (l.channel, l.eirp, l.listen));
                let reply = match Limits::accept(code.as_str(), self.settings, pairs) {
                    Ok(taken) => {
                        let listen_only = taken.channels().filter(|&ch| taken.applied(ch).is_some_and(|a| a.listen)).count();
                        events(Event::CountryTaken { code: taken.code(), channels: taken.channels().count(), listen_only,
                            applied: self.admits });
                        self.limits = Some(taken); self.not_admitted = [0; 3];
                        // Applied: each channel is calibrated when the station first sends there. With the platform's power
                        // policy unknown, 1.2's `failed` keeps the station listening.
                        if self.admits { Ok(()) } else { Err(wlanhw::Error::Failed) }
                    }
                    Err(Refusal::Invalid) => Err(wlanhw::Error::Invalid),
                    Err(Refusal::Failed) => Err(wlanhw::Error::Failed),
                };
                let info = self.info();
                let _ = wlanhw::reply_set_country(call, reply.map(|()| &info));
            }
        }
    }
}

/// Every request answered `no-device`: a radio that stopped still answers its station.
fn absent(request: wlanhw::Request<'_>, call: wire::Call) {
    let no = wlanhw::Error::NoDevice;
    let _ = match request {
        wlanhw::Request::Info => wlanhw::reply_info(call, Err(no)),
        wlanhw::Request::SetChannel { .. } => wlanhw::reply_set_channel(call, Err(no)),
        wlanhw::Request::SetFilter { .. } => wlanhw::reply_set_filter(call, Err(no)),
        wlanhw::Request::Send { .. } => wlanhw::reply_send(call, Err(no)),
        wlanhw::Request::Receive => wlanhw::reply_receive(call, Err(no)),
        wlanhw::Request::Wait => wlanhw::reply_wait(call, 0),
        wlanhw::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); wlanhw::reply_attach(call, Err(no)) }
        wlanhw::Request::Kick => wlanhw::reply_kick(call, Err(no)),
        wlanhw::Request::SetCountry { .. } => wlanhw::reply_set_country(call, Err(no)),
    };
}

/// After a stop: answer `no-device` for as long as the process lives.
pub fn absent_forever() -> ! {
    loop {
        let Ok(received) = Endpoint::SERVICE.recv_timeout(RECEIVE, 60_000) else { continue };
        let mut scratch = [0; wlanhw::REQUEST_MAX];
        match wlanhw::decode(&received, RECEIVE, &mut scratch) {
            Ok((request, call)) => absent(request, call),
            Err(reason) => { if received.is_call { let _ = wire::reject(reason); } }
        }
    }
}

// 213-KRN-0122's word as the calibration policy takes it; an unknown one is held back, not enforced (801 S5).
pub(crate) fn platform_input(platform: Platform<'_>) -> PlatformInput {
    match platform {
        Platform::Absent => PlatformInput::CheckedAbsent,
        Platform::Limits { per_ntx, per_path } => PlatformInput::Limits(Constraints { per_ntx, per_path }),
        Platform::Unknown(_) => PlatformInput::HeldBack,
    }
}

/// Admission up to the data mode, on the live PHY of `prepare_receive`, as connection::run's order: the station's country
/// on `channel`, tuned to initiate radiation, granted, calibrated (IQK, TSSI, DPK) and its station prepared with the
/// station's `filter`. A listen-only channel needs `heard`, an access point heard on it, before any of that transmits.
pub(crate) fn calibrate<B: DeviceIo>(phy: &mut Phy<'_, Session<'_, '_, '_, B>>, board: &Board, caps: &Capabilities,
    tables: &DefaultTables, prepared: &initial_phy::Prepared, limits: &Limits, channel: u8, heard: Option<&Heard>,
    platform: PlatformInput, filter: Filter) -> Result<(channel::Tuned, channel_rfk::Completed, station::Prepared), connection::Failure> {
    use connection::Failure as F;
    let resolved = admission(board, limits, channel, heard, platform).map_err(F::Admission)?;
    let mut tuned = channel::run(phy, board, &prepared.prefix, &prepared.paths, tables, resolved.policy()).map_err(F::Channel)?;
    let [iqk, tssi, dpk] = resolved.grant(phy, board, tables, &mut tuned, &prepared.owner).map_err(F::Admission)?;
    let calibrated = channel_rfk::run(phy, board, &prepared.prefix, &tuned, &prepared.owner,
        channel_rfk::Authorities { iqk, tssi, dpk }).map_err(F::Calibration)?;
    let mut station = station::prepare(phy, board, &tuned, &calibrated, &prepared.owner, caps).map_err(F::Station)?;
    let filter = station.filter(filter.all_beacons(), filter.bssid(), filter.own());
    station.configure_filter(phy, board, &tuned, &prepared.owner, filter).map_err(F::Station)?;
    Ok((tuned, calibrated, station))
}

/// The policy's answer for admitting `channel` under `limits`, before any RF write: the country's power there, a listen-only
/// channel's access point heard, and the calibration's TSSI bursts within the channel's maximum (213-DRV-0087).
pub(crate) fn admission(board: &Board, limits: &Limits, channel: u8, heard: Option<&Heard>, platform: PlatformInput)
    -> Result<Resolved, channel::calibration_policy::Error> {
    let applied = limits.applied(channel).filter(|a| !a.listen || heard.is_some_and(|h| h.channel == channel))
        .ok_or(channel::calibration_policy::Error::Passive)?;
    let rule = Rule::station(limits.code(), limits.version(), channel, applied.eirp_half_dbm, false);
    Resolved::resolve(board, rule, platform)
}

/// What a refused admission is said as (213-DRV-0116).
pub(crate) fn refusal(error: &channel::calibration_policy::Error) -> &'static str {
    use channel::calibration_policy::Error as E;
    match error {
        E::TssiPower => "THE CALIBRATION'S 12 DBM IS ABOVE THE CHANNEL'S MAXIMUM UNDER THIS COUNTRY",
        E::Passive => "THE COUNTRY KEEPS IT LISTEN-ONLY",
        E::Policy(_) => "THE COUNTRY'S POLICY",
        E::Board => "THIS BOARD IS NOT ONE THE CALIBRATION KNOWS",
        _ => "THE PLATFORM'S POWER POLICY",
    }
}

/// Consume this successful firmware startup: initial PHY, a receive-only channel tuned passively wherever the station
/// asks, then, once its country lets it send, one admitted channel served for data until a stop.
/// Slot 9 must be empty; the endpoint is the station's alone. `inbox` holds the data mode's packets. The caller stops
/// RX/WCPU and retains DMA afterwards.
pub fn serve<B: DeviceIo>(bus: &mut B, queues: &mut Queues<'_>, receiving: &post_mac::Receiving,
    firmware: download::Ready, board: &Board, caps: &Capabilities, scratch: &mut [u8], inbox: &mut Inbox, center_mhz: u16,
    platform: Platform<'_>, mut events: impl FnMut(Event)) -> Stop {
    if mind::dev::cap_info(RECEIVE).0 != mind::abi::CAP_KIND_NONE { return Stop::Ipc(sys::Error::NoSlot); }
    let platform = platform_input(platform);
    let Queues { command, receive, transmit, .. } = queues;
    let (mut session, tables, policy) = match listen::open(bus, command, receive, receiving, firmware, board, caps, scratch, center_mhz) {
        Ok(opened) => opened, Err(failure) => return Stop::Setup(failure),
    };
    let mut phy = Phy::new(&mut session, board.identity);
    let listen::Receiving { channel, prepared } = match listen::prepare_receive(&mut phy, board, caps, &tables, &policy) {
        Ok(ready) => ready, Err(failure) => return Stop::Setup(failure),
    };
    let mut service = ReceiveOnly::new(board.identity.mac, channel, platform != PlatformInput::Unknown);
    events(Event::Serving { channel });
    let admit = loop {
        if !service.step(phy.bus_between_stages(), &mut events) { return service.failure.take().unwrap_or(Stop::Clock) }
        if let Some(narrow) = service.take_narrowing() {
            let session = phy.bus_between_stages();
            let wanted = if narrow { listen::SCAN_OPEN } else { 0 };
            let applied = session.clock().and_then(|now| session.registers(now + 10_000, |window| {
                io::modify32(window, listen::RX_FILTER, listen::SCAN_OPEN, wanted)?;
                let value = io::read32(window, listen::RX_FILTER)?;
                if value & listen::SCAN_OPEN != wanted { return Err(Fault::new(FaultKind::PowerState, listen::RX_FILTER, value)); }
                Ok(())
            }));
            if let Err(error) = applied { service.hand_over(); return Stop::Radio(Cause::Filter(error)) }
        }
        match service.take_ask() {
            None => {}
            Some(Ask::Tune(channel, call)) => {
                let start = time::monotonic_ns();
                let tuned = Policy::passive(board, band::center_mhz(channel).unwrap_or(0)).map_err(|_| None)
                    .and_then(|policy| channel::run(&mut phy, board, &prepared.prefix, &prepared.paths, &tables, &policy).map_err(Some));
                match tuned {
                    Ok(_) => {
                        service.tuned(channel, time::monotonic_ns().saturating_sub(start) / 1000);
                        let _ = wlanhw::reply_set_channel(call, Ok(()));
                    }
                    Err(failure) => {
                        let _ = wlanhw::reply_set_channel(call, Err(wlanhw::Error::Failed));
                        service.hand_over();
                        return Stop::Retune(Retune { channel, failure });
                    }
                }
            }
            // 213-DRV-0116: a channel the policy refuses is refused to the station, the radio left receiving; before, the
            // driver ended and init quarantined it after three starts (the Ryzen, channel 40 under 00, 2026-11-27).
            Some(Ask::Admit(channel, heard)) => match service.limits().map(|l| admission(board, l, channel, heard.as_ref(), platform)) {
                Some(Err(error)) => service.not_admitted(channel, refusal(&error), &mut events),
                _ => break (channel, heard),
            },
        }
    };
    let (admit, heard) = admit;
    service.hand_over();
    let failed = |failure| Stop::Admission(Admission { channel: admit, failure });
    let Some(limits) = service.limits() else { return Stop::Clock };
    let Some(admitted) = limits.applied(admit) else { return Stop::Clock };
    let (tuned, calibrated, station) = match calibrate(&mut phy, board, caps, &tables, &prepared, limits, admit, heard.as_ref(),
        platform, service.filter()) {
        Ok(done) => done, Err(failure) => return failed(failure),
    };
    events(Event::Calibrated { channel: admit, dpk_gain_scale: calibrated.dpk.data.gain_scale, paths: calibration(&calibrated) });
    if let Some(cap) = tuned.cap() { events(Event::Capped { channel: admit, maximum: cap.maximum, limit: cap.limit }); }
    if let Err(error) = phy.bus_between_stages().attach_inbox(inbox) { return Stop::Radio(Cause::Session(error)) }
    let activation = match data_mode::prepare(&mut phy, board, &tuned, &calibrated, &prepared.owner, station, transmit) {
        Ok(activation) => activation, Err(failure) => return failed(connection::Failure::Station(failure)),
    };
    drop(phy);
    let mut data = match connection::activate(session, transmit, activation) { Ok((data, _)) => data, Err(failure) => return failed(failure) };
    events(Event::Admitted { channel: admit, registers: data.registers() });
    let stop = match service::Service::new(&mut data) {
        Ok(served) => {
            let served = served.under(admitted.eirp_half_dbm, service.settings());
            let served = match heard { Some(h) if admitted.listen => served.listening_to(h.bssid, h.at_ms), _ => served };
            data_stop(served.run(&mut events))
        }
        Err(error) => Stop::Ipc(error),
    };
    if matches!(stop, Stop::Ipc(_)) { data.shutdown(); }
    stop
}
