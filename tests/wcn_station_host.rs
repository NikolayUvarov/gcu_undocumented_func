//! 100005-MOB-0054: WMI beacons through the generated results format into the existing station on the host.
#![allow(dead_code)]
extern crate alloc;
extern crate self as dot11;
#[path = "../common/abi.rs"] mod abi;
#[path = "../libmind/src/arch/mod.rs"] mod arch;
#[path = "../libmind/src/sys.rs"] mod sys;
#[path = "rtw89_service_ipc.rs"] mod service_ipc;
use service_ipc::{dev, ipc, mem};
#[path = "../libmind/src/idl/codec.rs"] pub mod codec;
#[path = "../libmind/src/idl/wire.rs"] pub mod wire;
#[path = "../libmind/src/idl/wlanfm.rs"] pub mod wlanfm;
#[path = "../libmind/src/idl/wlanhw.rs"] pub mod wlanhw;
#[path = "../qcom_ipc/src/shm.rs"] pub mod shm;
mod qcom_ipc { pub use crate::shm; }
#[path = "../wcn_wifi/src/wmi_htt.rs"] mod wmi_htt;
#[path = "../dot11/src/frame.rs"] pub mod frame;
#[path = "../dot11/src/scan.rs"] pub mod scan;
#[path = "../wlan/src/fullmac.rs"] mod fullmac;

// The same station types as in wlan_fullmac_host.rs, without the WPA library or a keystore.
pub mod station {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum State { Off, Scanning, Joining, Joined, Failed }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Reason { None, WrongPassphrase, NoAnswer, Refused, NotFound, Unsupported, Lost }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Allowed { Send, Listen, Nothing }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Secret { Pmk([u8; 32]), Kept }
    pub const REJOIN_MS: u64 = 3000;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Malformed, Unexpected, Space, Busy, NoDevice, NotFound, Unsupported, Invalid, Integrity, Replay, Downgrade, NoKey }

use codec::{List, Reader, Wire, Writer};
use fullmac::{Cause, Event, Fault, Happened, Heard, Join, Note, Radio, Station};
use wmi_htt::{RadioEvent, WcnRadio, WmiWriter, MAX_HEARD};

struct Model {
    radio: WcnRadio,
    pages: Vec<u16>,
    requested: Option<(u64, u8, Join)>,
}

impl Model {
    fn new() -> Self {
        let mut radio = WcnRadio::new();
        radio.service = Some(wmi_htt::ServiceReady {
            abi_revision: 1186, rf_chains: 1, memory_requests: 0, max_scan_channels: 68,
        });
        radio.ready = true;
        Self { radio, pages: Vec::new(), requested: None }
    }

    fn beacon(&mut self, tail: u8, snr: u8, rsn: &[u8]) {
        let mut b = vec![0u8; 36];
        b[0] = 0x80;
        b[16] = 2;
        b[21] = tail;
        b[34] = if rsn.is_empty() { 1 } else { 17 };
        b.extend_from_slice(&[0, 3, b'l', b'a', b'b', 3, 1, 8]);
        b.extend_from_slice(rsn);
        let mut header = [0; 40];
        header[0] = 8;
        header[4] = snr;
        header[16..20].copy_from_slice(&(b.len() as u32).to_le_bytes());
        let mut out = [0; 768];
        let mut w = WmiWriter::new(&mut out, wmi_htt::WMI_MGMT_RX_EVENTID).unwrap();
        w.tlv(wmi_htt::TAG_STRUCT_MGMT_RX_HDR, &header).unwrap().tlv(wmi_htt::TAG_ARRAY_BYTE, &b).unwrap();
        let len = w.finish();
        self.radio.on_wmi_event(&out[..len]).unwrap();
    }

    fn complete(&mut self, station: &mut Station) -> Note {
        let mut body = [0; 24];
        body[0] = 2;
        body[12..16].copy_from_slice(&wmi_htt::SCAN_REQUEST.to_le_bytes());
        body[16..20].copy_from_slice(&self.radio.scan_id().to_le_bytes());
        let mut out = [0; 32];
        let mut w = WmiWriter::new(&mut out, wmi_htt::WMI_SCAN_EVENTID).unwrap();
        w.tlv(wmi_htt::TAG_STRUCT_SCAN_EVENT, &body).unwrap();
        let len = w.finish();
        self.radio.on_wmi_event(&out[..len]).unwrap();
        assert_eq!(self.radio.pop_event(), Some(RadioEvent::ScanDone));
        let done = Event { happened: Happened::ScanDone, bssid: 0, channel: 0, cause: Cause::None, reason: 0 };
        station.event(&done, 1, self)
    }
}

impl Radio for Model {
    fn scan(&mut self, channels: &[u8]) -> Result<(), Fault> {
        self.radio.build_start_scan(channels, 0, &mut [0; 512]).map(|_| ()).map_err(|_| Fault::Busy)
    }

    fn results(&mut self, from: u16, each: &mut dyn FnMut(&Heard)) -> Result<usize, Fault> {
        self.pages.push(from);
        let mut page = List::<wlanfm::Heard, 16>::default();
        for b in self.radio.heard().iter().skip(from as usize).take(16) {
            assert!(page.push(wlanfm::Heard {
                bssid: b.bssid, ssid: List::from_slice(&b.ssid[..b.ssid_len]).unwrap(),
                channel: b.channel, signal: b.signal, privacy: b.privacy,
                rsn: List::from_slice(&b.rsn[..b.rsn_len]).unwrap(),
                wpa: List::from_slice(&b.wpa[..b.wpa_len]).unwrap(),
            }));
        }
        let mut bytes = [0; <List<wlanfm::Heard, 16> as Wire>::MAX];
        let mut writer = Writer::new(&mut bytes);
        codec::encode_slice::<_, 16>(page.as_slice(), &mut writer).unwrap();
        let n = writer.len();
        let mut reader = Reader::new(&bytes[..n]);
        let decoded = List::<wlanfm::Heard, 16>::decode(&mut reader).unwrap();
        assert!(reader.done());
        for b in decoded.as_slice() {
            each(&Heard { bssid: b.bssid, ssid: b.ssid.as_slice(), channel: b.channel, signal: b.signal,
                privacy: b.privacy, rsn: b.rsn.as_slice(), wpa: b.wpa.as_slice() });
        }
        Ok(decoded.len())
    }

    fn join(&mut self, _: &[u8], bssid: u64, ch: u8, how: Join, _: &[u8; 32]) -> Result<(), Fault> {
        self.requested = Some((bssid, ch, how));
        Err(Fault::Unsupported)
    }
    fn leave(&mut self) -> Result<(), Fault> { panic!("no joined station") }
    fn send(&mut self, _: &[u8]) -> Result<(), Fault> { panic!("no link") }
}

struct NoStore;
impl fullmac::Pmks for NoStore {
    fn pmk(&mut self, _: &[u8]) -> Option<[u8; 32]> { panic!("no credential lookup") }
}

#[test]
fn late_strong_wpa2_candidate_survives_two_pages_and_no_link_is_claimed() {
    let mut m = Model::new();
    let mut station = Station::new([2, 0, 0, 0, 0, 99], &[8]);
    station.scan(0, &mut m).unwrap();
    for i in 1..=32 { m.beacon(i, i, &[]); }
    m.beacon(33, 60, &scan::own_rsne());
    assert_eq!(m.complete(&mut station), Note::Scanned(MAX_HEARD));
    assert_eq!(m.pages, [0, 16, 32]);
    assert!(!station.networks().iter().any(|b| b.bssid[5] == 1));
    let selected = station.networks().best_of(b"lab", scan::Security::Wpa2).unwrap();
    assert_eq!((selected.bssid[5], selected.weakness), (33, 35));
    let secret = station::Secret::Pmk([0; 32]);
    assert_eq!(station.join_avoiding(b"lab", Some(secret), &[], 2, &mut m, &mut NoStore), Err(Error::Unsupported));
    assert_eq!(m.requested, Some((0x0200_0000_0021, 8, Join::Wpa2Psk)));
    assert!(!station.deliver(&[0; 64]));
    assert_eq!(m.radio.joined_bssid, 0);
}

#[test]
fn unknown_strength_ties_duplicates_and_fresh_scan() {
    let mut m = Model::new();
    let mut station = Station::new([2, 0, 0, 0, 0, 99], &[8]);
    station.scan(0, &mut m).unwrap();
    for i in 1..=31 { m.beacon(i, 42, &[]); }
    m.beacon(32, 95, &[]);
    m.beacon(33, 10, &[]);
    m.beacon(34, 10, &[]);
    m.beacon(35, 95, &[]);
    m.beacon(36, 9, &[]);
    assert_eq!(m.radio.heard().last().unwrap().bssid as u8, 33);
    m.beacon(33, 58, &scan::own_rsne());
    m.beacon(33, 30, &[]);
    m.beacon(33, 95, &[]);
    assert_eq!(m.complete(&mut station), Note::Scanned(MAX_HEARD));
    assert!(station.networks().iter().all(|b| b.bssid[5] <= 31 || b.bssid[5] == 33));
    let selected = station.networks().best_of(b"lab", scan::Security::Wpa2).unwrap();
    assert_eq!((selected.bssid[5], selected.weakness), (33, 37));
    m.pages.clear();
    station.scan(2, &mut m).unwrap();
    assert_eq!(m.complete(&mut station), Note::Scanned(0));
    assert_eq!(m.pages, [0]);
    assert!(station.networks().best(b"lab").is_none());
}

#[path = "../wcn_wifi/src/survey.rs"]
mod survey;

#[test]
fn station_only_uses_a_recent_completed_scan_and_allowed_peer() {
    let mut cache = survey::Survey::new();
    let mut cells = [wmi_htt::HeardBss::EMPTY; 19];
    for (i, b) in cells.iter_mut().enumerate() {
        b.channel = 8;
        b.bssid = 2 + 2 * i as u64;
        b.ssid[..3].copy_from_slice(b"lab");
        b.ssid_len = 3;
        b.signal = 80 - i as u8;
    }
    cells[0].signal = 0;
    cells[1].channel = 11;
    cache.record(&cells, &[8], 100).unwrap();
    assert_eq!(cache.page(0).as_slice().len(), 16);
    assert_eq!(cache.page(16).as_slice().len(), 2);
    assert!(cache.page(u16::MAX).as_slice().is_empty());
    assert_eq!(cache.select(b"lab", 0, 8, &[8], 105, |_| true), Ok(38));
    assert_eq!(cache.select(b"lab", 0, 8, &[8], 105, |b| b.bssid != 38), Ok(36));
    for (b, channel, now) in [(4, 8, 105), (2, 11, 105), (38, 8, 15_101), (38, 8, 99)] {
        assert!(cache.select(b"lab", b, channel, &[8, 11], now, |_| true).is_err());
    }
    assert!(cache.select(b"lab", 38, 8, &[], 105, |_| true).is_err());
    cells[12].rsn_len = 258;
    assert!(cache.record(&cells, &[8], 200).is_err());
    assert!(cache.page(0).as_slice().is_empty());
    assert!(cache.select(b"lab", 38, 8, &[8], 205, |_| true).is_err());
}

#[test]
fn station_country_rejects_duplicates_and_never_converts_listen_to_send() {
    let mut limits = [wlanfm::Limit { channel: 8, eirp: 10, listen: false }; 3];
    let mut out = [(0, 0, false); 64];
    assert!(survey::limits(b"UZ", &limits, &mut out).is_err());
    limits[1].channel = 1;
    limits[1].listen = true;
    limits[2].channel = 6;
    limits[2].eirp = 0;
    assert_eq!(survey::limits(b"UZ", &limits, &mut out), Ok(*b"UZ"));
    assert_eq!(out[..3], [(8,10,false), (1,10,true), (6,0,true)]);
    assert!(survey::limits(b"uz", &limits, &mut out).is_err());
    assert!(survey::limits(b"U", &limits, &mut out).is_err());
    assert!(survey::limits(b"00", &limits, &mut out).is_ok());
    assert!(out[..3].iter().all(|l| l.2));
}

fn local_cell() -> wmi_htt::HeardBss {
    let mut cell = wmi_htt::HeardBss::EMPTY;
    cell.channel = 8;
    cell.ssid[..3].copy_from_slice(b"lab");
    cell.ssid_len = 3;
    cell.bssid = 2;
    cell
}

#[test]
fn slow_entry_refreshes_only_the_selected_peer() {
    let mut cache = survey::Survey::new();
    let old = local_cell();
    cache.record(&[old], &[8], 100).unwrap();
    assert_eq!(cache.for_join(b"lab", 2, 8, &[8], |_| true, || 15_100, |_| panic!()), Ok(2));
    assert_eq!(cache.for_join(b"lab", 2, 8, &[8], |_| true, || 15_101, |cache| {
        assert!(cache.page(0).as_slice().is_empty());
        cache.record(&[old], &[8], 15_101)
    }), Ok(2));
    for (i, mut other) in [old; 4].into_iter().enumerate() {
        match i {
            0 => other.bssid = 4,
            1 => other.channel = 6,
            2 => other.ssid[1] = b'o',
            _ => other.wpa_len = 1,
        }
        cache.record(&[old], &[8], 0).unwrap();
        assert!(cache.for_join(b"lab", 2, 8, &[8], |b| b.wpa_len == 0, || 50_000,
            |c| c.record(&[other], &[8], 50_000)).is_err());
    }
}

#[test]
fn stale_join_never_probes_for_unknown_or_disallowed_peers() {
    let mut cache = survey::Survey::new();
    cache.record(&[local_cell()], &[8], 100).unwrap();
    for (bssid, channel, now) in [(0, 8, 25_000), (4, 8, 25_000), (2, 6, 25_000), (2, 8, 99)] {
        assert!(cache.for_join(b"lab", bssid, channel, &[8], |_| true, || now, |_| panic!()).is_err());
    }
    assert!(cache.for_join(b"lab", 2, 8, &[], |_| true, || 25_000, |_| panic!()).is_err());
    assert!(cache.for_join(b"lab", 2, 8, &[8], |_| false, || 25_000, |_| panic!()).is_err());
    cache.clear();
    assert!(cache.for_join(b"lab", 2, 8, &[8], |_| true, || 25_000, |_| panic!()).is_err());
}

#[test]
fn stale_join_failed_or_unconfirmed_refresh_has_no_fallback() {
    for mode in 0..4 {
        let mut cache = survey::Survey::new();
        cache.record(&[local_cell()], &[8], 100).unwrap();
        assert!(cache.for_join(b"lab", 2, 8, &[8], |_| true, || 25_000, |c| match mode {
            0 => Err(wlanfm::Error::Failed),
            1 => Ok(()),
            2 => c.record(&[local_cell()], &[8], 24_999),
            _ => {
                c.record(&[local_cell()], &[8], 25_000)?;
                Err(wlanfm::Error::Busy)
            }
        }).is_err());
        assert!(cache.page(0).as_slice().is_empty());
    }
}

#[path = "../wcn_wifi/src/station_events.rs"] mod station_events;

#[test]
fn first_success_after_a_long_no_ack_run_is_reported_once_per_session() {
    for (count, first, success, elapsed) in [(8, 12, 100_012, 100_000), (4, usize::MAX - 2, 5, 8)] {
        let mut gap = station_events::DataGap::default();
        for _ in 0..2 {
            for _ in 0..3 { assert_eq!(gap.completed(false, || 1), None); }
            assert_eq!(gap.completed(true, || 10), None);
        }
        for i in 0..count { assert_eq!(gap.completed(false, || first.wrapping_add(i as usize)), None); }
        assert_eq!(gap.completed(true, || success), Some((count, elapsed)));
        for success in [true, false, false, false, false, true] {
            assert_eq!(gap.completed(success, || panic!("already reported")), None);
        }
    }
}

#[test]
fn expired_call_keeps_the_event_for_the_next_receiver() {
    use wlanfm::{Cause, Event, Happened::*};
    for happened in [ScanDone, LinkUp, LinkDown] {
        let event = Event { happened, cause: Cause::Lost, channel: 8, reason: 7, bssid: 1 };
        let mut pending = Some(event);
        assert_eq!(station_events::deliver(&mut pending, |e| {
            assert_eq!(e, Some(&event));
            Err(42)
        }), Err(42));
        station_events::deliver(&mut pending, |e| {
            assert_eq!(e, Some(&event));
            Ok::<_, ()>(())
        }).unwrap();
        station_events::deliver(&mut pending, |e| {
            assert!(e.is_none());
            Ok::<_, ()>(())
        }).unwrap();
    }
}

#[test]
fn a_dead_peer_cannot_become_joined_from_either_queue() {
    use wlanfm::{Cause, Event, Happened::*};
    let up = Event { happened: LinkUp, bssid: 7, channel: 8, ..Default::default() };
    let down = Event { happened: LinkDown, cause: Cause::Lost, reason: 3, ..up };
    for pending in [None, Some(up)] {
        let mut queue = [up, down, Event::default()].into_iter();
        assert_eq!(station_events::idle(pending, || queue.next()), Some(down));
        assert_eq!(queue.next().unwrap().happened, ScanDone);
        assert_eq!(station_events::idle(pending, || None), None);
    }
    for event in [down, Event::default()] {
        assert_eq!(station_events::idle(Some(event), || panic!("consumed a second event")), Some(event));
    }
}

#[test]
fn paired_radio_counts_each_interval_once_even_with_an_idle_gap() {
    use station_events::{Minutes, Sends};
    let mut m = Minutes::default();
    assert_eq!(m.roll(59_999), None);
    m.sends = Sends { posted: 161, ok: 110, no_ack: 48, discarded: 1, postponed: 2, busy: 2, failed: 1, reply_lost: 4 };
    assert_eq!(m.roll(60_000), Some((0, Sends { posted: 161, ok: 110, no_ack: 48, discarded: 1, postponed: 2, busy: 2, failed: 1, reply_lost: 4 })));
    assert_eq!(m.roll(60_000), None);
    assert_eq!(m.roll(120_000), None);
    m.sends.no_ack = 3;
    assert_eq!(m.roll(360_000), Some((2, Sends { no_ack: 3, ..Default::default() })));
    assert_eq!(m.sends, Sends::default());
}

#[test]
fn failed_radio_preserves_the_incomplete_interval_once() {
    use station_events::{Minutes, Sends};
    let mut m = Minutes::default();
    assert_eq!(m.roll(120_000), None);
    m.sends.posted = 26;
    m.sends.ok = 25;
    assert_eq!(m.take(), Some((2, Sends { posted: 26, ok: 25, ..Default::default() })));
    assert_eq!(m.take(), None);
    assert_eq!(m.roll(180_000), None);
    m.sends.busy = 2;
    assert_eq!(m.roll(240_000), Some((3, Sends { busy: 2, ..Default::default() })));
}

#[test]
fn busy_repeats_and_latency_follow_the_descriptor_across_minutes() {
    use station_events::{Sample, Timing};
    let mut t = Timing::default();
    t.joined(59_998_000);
    t.posted(59_998_900, 64);
    for us in [59_999_000, 59_999_999, 60_000_000] { t.busy(us); }
    assert_eq!(std::mem::take(&mut t.sample), Sample { repeated: 1, ..Sample::default() });
    t.busy(60_000_001);
    assert_eq!(t.completed(60_001_000, Some(true)), Some((1, 3, 2_100)));
    assert_eq!(t.completed(60_001_010, Some(false)), None);
    t.posted(60_001_100, 64);
    t.busy(60_001_101);
    assert_eq!(t.completed(60_001_200, Some(false)), Some((2, 3, 100)));
    let mut bins = [0; 26];
    bins[0] = 1;
    assert_eq!(t.sample, Sample { repeated: 1, completed: 2, sum_us: 2_200, max_us: 2_100, ack: bins, other: bins, size_ack: [1, 0, 0, 0],
                                 size_no_ack: [1, 0, 0, 0], next_ack: [0; 4], next_no_ack: [0; 4], gap_ack: [0; 4], gap_no_ack: [0; 4], recoveries: Default::default() });
}

#[test]
fn latency_bins_split_status_at_exact_boundaries_and_count_after_twenty() {
    let mut t = station_events::Timing::default();
    t.joined(1);
    for i in 0..25 {
        t.posted(1, 64);
        t.completed(1 + i * 20_000, Some(true));
        t.posted(1, 64);
        t.completed((i + 1) * 20_000, Some(false));
    }
    for age in [500_000, 900_000] {
        t.posted(1, 64);
        assert_eq!(t.completed(1 + age, Some(false)), None);
    }
    let s = std::mem::take(&mut t.sample);
    assert_eq!(&s.ack[..25], &[1; 25]);
    assert_eq!(&s.other[..25], &[1; 25]);
    assert_eq!((s.ack[25], s.other[25], s.completed), (0, 2, 52));
    assert_eq!(t.sample, station_events::Sample::default());
}

#[test]
fn first_twenty_timings_restart_at_link_up_without_carrying_a_stale_post() {
    let mut t = station_events::Timing::default();
    t.joined(1_000);
    for n in 1..=22 {
        t.posted(1_000 + n * 100, 64);
        let r = t.completed(1_020 + n * 100, Some(true));
        assert_eq!(r.is_some(), n <= 20);
    }
    t.posted(3_500, 64);
    t.busy(3_600);
    t.joined(3_650);
    t.busy(3_700);
    assert_eq!(t.completed(3_800, Some(false)), None);
    t.posted(4_000, 64);
    assert_eq!(t.completed(5_000, Some(true)), Some((1, 1, 1_000)));
    assert_eq!((t.sample.completed, t.sample.repeated), (23, 0));
}

#[test]
fn recovered_runs_include_the_final_ack_and_separate_idle_time_across_minutes() {
    use station_events::{Run, Timing};
    let mut t = Timing::default();
    t.joined(0);
    for i in 0..21 {
        t.posted(i * 100, 64);
        t.completed(i * 100 + 50, Some(true));
    }
    t.posted(59_800_000, 64);
    t.completed(59_950_000, Some(false));
    let previous = std::mem::take(&mut t.sample);
    assert_eq!(previous.recoveries.count, 0);
    assert_eq!(t.open.missing, 1);
    t.posted(60_100_000, 64);
    t.completed(60_300_000, Some(false));
    t.posted(67_000_000, 64);
    t.completed(67_010_000, Some(true));
    let expected = Run { start_us: 59_800_000, end_us: 67_010_000, pending_us: 360_000, missing: 2, posts_us: [59_800_000, 60_100_000, 0, 0] };
    assert_eq!(t.open, Run::default());
    assert_eq!(t.sample.recoveries.longest, expected);
    t.posted(68_000_000, 64);
    t.completed(68_100_000, Some(false));
    t.posted(68_200_000, 64);
    t.completed(68_300_000, Some(true));
    let sample = std::mem::take(&mut t.sample);
    assert_eq!((sample.recoveries.count, sample.recoveries.longest), (2, expected));
    assert_eq!(t.sample.recoveries.count, 0);
}

#[test]
fn non_ack_outcomes_and_a_new_link_do_not_create_false_recoveries() {
    use station_events::{Run, Timing};
    let mut t = Timing::default();
    t.posted(10, 64);
    t.completed(20, Some(false));
    t.posted(30, 64);
    t.completed(40, None);
    assert_eq!(t.open, Run::default());
    t.posted(50, 64);
    t.completed(60, Some(true));
    t.posted(70, 64);
    t.completed(80, Some(false));
    t.joined(90);
    t.posted(100, 64);
    t.completed(110, Some(true));
    assert_eq!(t.sample.recoveries.count, 0);
    assert_eq!(t.sample.other[0], 3);
    assert_eq!(t.sample.ack[0], 2);
}

#[test]
fn length_classes_follow_the_completed_descriptor_only() {
    use station_events::Timing;
    let mut t = Timing::default();
    for len in [64, 128, 129, 512, 513, 1200, 1201, 1514] {
        t.posted(1, len);
        t.completed(2, Some(true));
    }
    for len in [128, 512, 512, 1200, 1500] {
        t.posted(3, len);
        t.completed(4, Some(false));
        t.completed(5, Some(true));
    }
    t.posted(6, 1514);
    t.completed(7, None);
    t.posted(8, 1514);
    t.joined(9);
    t.completed(10, Some(false));
    assert_eq!(t.sample.size_ack, [2; 4]);
    assert_eq!(t.sample.size_no_ack, [1, 2, 1, 1]);
    assert_eq!(t.sample.completed, 14);
}

#[test]
fn loss_trace_is_bounded_and_preserves_the_oldest_posts_across_a_roll() {
    use station_events::Timing;
    let mut t = Timing::default();
    for n in 1..=6 {
        t.posted(n * 10, 513);
        if n == 3 {
            let old = std::mem::take(&mut t.sample);
            assert_eq!(old.size_no_ack, [0, 0, 2, 0]);
        }
        t.completed(n * 10 + 1, Some(false));
    }
    t.posted(100, 63);
    t.completed(105, Some(true));
    let run = t.sample.recoveries.longest;
    assert_eq!((run.posts_us, run.missing), ([10, 20, 30, 40], 6));
    assert_eq!(t.sample.size_no_ack, [0, 0, 4, 0]);
    assert_eq!(t.sample.size_ack, [1, 0, 0, 0]);
}

#[test]
fn after_loss_uses_adjacent_posts_not_time_after_completion() {
    use station_events::Timing;
    for (delay, bin) in [(0, 0), (49_999, 0), (50_000, 1), (499_999, 1), (500_000, 2),
                         (1_500_000, 2), (1_500_001, 3), (9_000_000, 3)] {
        for success in [true, false] {
            let mut t = Timing::default();
            t.posted(100, 64);
            t.completed(100 + delay, Some(false));
            t.busy(100 + delay);
            t.posted(100 + delay, 1500);
            t.completed(200 + delay, Some(success));
            let mut expected = [0; 4];
            expected[bin] = 1;
            assert_eq!(t.sample.next_ack, if success { expected } else { [0; 4] });
            assert_eq!(t.sample.next_no_ack, if success { [0; 4] } else { expected });
        }
    }
}

#[test]
fn after_loss_crosses_minutes_but_breaks_on_rejoin_or_unknown_outcome() {
    use station_events::Timing;
    let mut t = Timing::default();
    t.posted(59_700_000, 64);
    t.completed(59_900_000, Some(false));
    t.posted(59_999_900, 64);
    let old = std::mem::take(&mut t.sample);
    assert_eq!(old.next_no_ack, [0; 4]);
    t.completed(60_110_000, Some(false));
    t.completed(60_111_000, Some(true));
    t.posted(61_000_000, 64);
    t.completed(61_001_000, Some(true));
    for start in [62_000_000, 63_000_000, 64_000_000] {
        t.posted(start, 128);
        t.completed(start + 1, Some(false));
        let time = match start {
            62_000_000 => { t.joined(start + 2); start + 3 }
            63_000_000 => { t.posted(start + 2, 128); t.completed(start + 3, None); start + 4 }
            _ => start - 1,
        };
        t.posted(time, 128);
        t.completed(time + 1, Some(true));
    }
    assert_eq!(t.sample.next_no_ack, [0, 1, 0, 0]);
    assert_eq!(t.sample.next_ack, [0, 0, 1, 0]);
    assert_eq!(t.sample.gap_no_ack, [0, 1, 0, 0]);
    assert_eq!(t.sample.gap_ack, [0, 0, 1, 0]);
}

#[test]
fn after_report_excludes_the_wait_for_the_first_frame_and_the_following_completion() {
    use station_events::Timing;
    for (gap, bin) in [(0, 0), (49_999, 0), (50_000, 1), (499_999, 1), (500_000, 2),
                       (1_500_000, 2), (1_500_001, 3)] {
        for success in [true, false] {
            let mut t = Timing::default();
            t.posted(59_800_000, 64);
            t.busy(59_900_000);
            t.completed(59_990_000, Some(false));
            let old = std::mem::take(&mut t.sample);
            assert_eq!(old.gap_ack, [0; 4]);
            assert_eq!(old.gap_no_ack, [0; 4]);
            t.posted(59_990_000 + gap, 1500);
            t.completed(60_220_000 + gap, Some(success));
            let mut expected = [0; 4];
            expected[bin] = 1;
            assert_eq!(t.sample.gap_ack, if success { expected } else { [0; 4] });
            assert_eq!(t.sample.gap_no_ack, if success { [0; 4] } else { expected });
            if gap == 0 && success { assert_eq!(t.sample.next_ack, [0, 1, 0, 0]); }
        }
    }
}

#[test]
fn after_report_never_turns_reversed_time_into_an_immediate_success() {
    for (first, done, next) in [(20, 10, 30), (10, 30, 20)] {
        let mut t = station_events::Timing::default();
        t.posted(first, 64);
        t.completed(done, Some(false));
        t.posted(next, 64);
        t.completed(40, Some(true));
        assert_eq!(t.sample.gap_ack, [0; 4]);
        assert_eq!(t.sample.gap_no_ack, [0; 4]);
    }
}
