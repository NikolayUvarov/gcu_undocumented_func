//! 100004-NET-0103: the station over a FullMAC radio (`wlan/src/fullmac.rs`) against a fake `wlanfm` radio: a scan's
//! results become the station's list with their security (RSN with and without a TKIP group, open, WEP refused, WPA alone,
//! a cut element), the join's security and PMK (a remembered network's from the key service just before each join, a held
//! one's, none for an open network), the radio's events (link up, another BSS while joined, link down with each cause,
//! the rejoin of a lost network, a join without an answer), and Ethernet frames both ways, those the radio answered busy
//! held in order and sent again. A run is evidence of the cases it ran on the host, not of a radio (MC-12.1, MC-12.2).
#![allow(dead_code)]
extern crate alloc;
// fullmac.rs names `dot11`'s items; here this crate is `dot11`, with its frame and scan modules and the station's types.
extern crate self as dot11;

#[path = "../dot11/src/frame.rs"]
pub mod frame;
#[path = "../dot11/src/scan.rs"]
pub mod scan;
/// The types of `dot11/src/station.rs` the FullMAC station shares; that file needs `wpa`, which a host test does not build.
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
    pub const ETHERNET_MAX: usize = 1514;
}
/// `dot11::Error`, as `dot11/src/lib.rs` has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Malformed, Unexpected, Space, Busy, NoDevice, NotFound, Unsupported, Invalid, Integrity, Replay, Downgrade, NoKey }

#[path = "../wlan/src/fullmac.rs"]
mod fullmac;
#[path = "../libmind/src/netring.rs"]
mod netring;
#[path = "../wlan/src/ring.rs"]
mod ring;

use fullmac::{Cause, Event, Fault, Happened, Heard, Join, Note, Pmks, Radio, Station, HELD_FRAMES, HOLD_MS, JOIN_MS, SCAN_MS};
use scan::Security;
use station::{Allowed, Reason, Secret, State, REJOIN_MS};

const OWN: [u8; 6] = [0x02, 0, 0, 0, 0, 0x01];
const KEPT_PMK: [u8; 32] = [0x5A; 32];
const HELD_PMK: [u8; 32] = [0xC3; 32];

// An RSN element whole: version 1, the group, pairwise and AKM suites (00-0F-AC), and the capabilities.
fn rsn(group: u8, pairwise: &[u8], akms: &[u8], capabilities: u16) -> Vec<u8> {
    let mut body = vec![1, 0, 0x00, 0x0F, 0xAC, group, pairwise.len() as u8, 0];
    for &p in pairwise { body.extend_from_slice(&[0x00, 0x0F, 0xAC, p]); }
    body.extend_from_slice(&[akms.len() as u8, 0]);
    for &a in akms { body.extend_from_slice(&[0x00, 0x0F, 0xAC, a]); }
    body.extend_from_slice(&capabilities.to_le_bytes());
    let mut element = vec![48, body.len() as u8];
    element.extend_from_slice(&body);
    element
}
const TKIP: u8 = 2;
const CCMP: u8 = 4;
const PSK: u8 = 2;
const SAE: u8 = 8;
const DOT1X: u8 = 1;
fn wpa2() -> Vec<u8> { rsn(CCMP, &[CCMP], &[PSK], 0) }
fn mixed() -> Vec<u8> { rsn(TKIP, &[CCMP, TKIP], &[PSK], 0) }
// A WPA (version 1) vendor element: Microsoft's OUI, type 1.
fn wpa1() -> Vec<u8> { vec![221, 22, 0x00, 0x50, 0xF2, 1, 1, 0, 0x00, 0x50, 0xF2, 2, 1, 0, 0x00, 0x50, 0xF2, 2, 1, 0, 0x00, 0x50, 0xF2, 2] }

fn mac64(m: [u8; 6]) -> u64 { m.iter().fold(0, |v, &b| v << 8 | b as u64) }
fn ap(n: u8) -> [u8; 6] { [0x02, 0xAA, 0, 0, 0, n] }

// A network the fake radio heard.
#[derive(Clone)]
struct Owned { bssid: [u8; 6], ssid: Vec<u8>, channel: u8, signal: u8, privacy: bool, rsn: Vec<u8>, wpa: Vec<u8> }
fn heard(n: u8, ssid: &[u8], channel: u8, signal: u8, rsn: Vec<u8>) -> Owned {
    Owned { bssid: ap(n), ssid: ssid.to_vec(), channel, signal, privacy: !rsn.is_empty(), rsn, wpa: Vec::new() }
}

// A fake wlanfm radio: what the station asked of it, and how it answers.
#[derive(Default)]
struct Fake {
    scans: Vec<Vec<u8>>,
    results: Vec<Owned>,
    asked_from: Vec<u16>,
    joins: Vec<(Vec<u8>, [u8; 6], u8, Join, [u8; 32])>,
    join_fault: Option<Fault>,
    leaves: usize,
    sent: Vec<Vec<u8>>,
    // Sends answered busy before the radio takes one again.
    busy: usize,
    send_fault: Option<Fault>,
    attempted: usize,
}

impl Radio for Fake {
    fn scan(&mut self, channels: &[u8]) -> Result<(), Fault> { self.scans.push(channels.to_vec()); Ok(()) }
    fn results(&mut self, from: u16, each: &mut dyn FnMut(&Heard)) -> Result<usize, Fault> {
        self.asked_from.push(from);
        let page: Vec<Owned> = self.results.iter().skip(from as usize).take(16).cloned().collect();
        for o in &page {
            each(&Heard { bssid: mac64(o.bssid), ssid: &o.ssid, channel: o.channel, signal: o.signal, privacy: o.privacy, rsn: &o.rsn, wpa: &o.wpa });
        }
        Ok(page.len())
    }
    fn join(&mut self, ssid: &[u8], bssid: u64, channel: u8, how: Join, pmk: &[u8; 32]) -> Result<(), Fault> {
        if let Some(fault) = self.join_fault { return Err(fault); }
        let b = bssid.to_be_bytes();
        self.joins.push((ssid.to_vec(), [b[2], b[3], b[4], b[5], b[6], b[7]], channel, how, *pmk));
        Ok(())
    }
    fn leave(&mut self) -> Result<(), Fault> { self.leaves += 1; Ok(()) }
    fn send(&mut self, frame: &[u8]) -> Result<(), Fault> {
        self.attempted += 1;
        if self.busy > 0 { self.busy -= 1; return Err(Fault::Busy); }
        if let Some(fault) = self.send_fault.take() { return Err(fault); }
        self.sent.push(frame.to_vec());
        Ok(())
    }
}

// The key service: the PMK it keeps for its networks, and each name it was asked for.
struct Keys { kept: Vec<Vec<u8>>, asked: Vec<Vec<u8>> }
impl Pmks for Keys {
    fn pmk(&mut self, ssid: &[u8]) -> Option<[u8; 32]> {
        self.asked.push(ssid.to_vec());
        self.kept.iter().any(|k| k == ssid).then_some(KEPT_PMK)
    }
}
fn keys(kept: &[&[u8]]) -> Keys { Keys { kept: kept.iter().map(|k| k.to_vec()).collect(), asked: Vec::new() } }

// Channels 1 to 11 to send on, 12 and 13 to listen on, 36 barred.
fn country() -> Vec<(u8, Allowed)> {
    let mut c: Vec<(u8, Allowed)> = (1..=11).map(|n| (n, Allowed::Send)).collect();
    c.extend([(12, Allowed::Listen), (13, Allowed::Listen), (36, Allowed::Nothing)]);
    c
}

fn station(radio: &mut Fake) -> Station {
    let mut s = Station::new(OWN, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 36]);
    s.restrict(&country(), radio);
    s
}

fn event(happened: Happened, bssid: [u8; 6], channel: u8, cause: Cause, reason: u16) -> Event {
    Event { happened, bssid: if bssid == [0; 6] { 0 } else { mac64(bssid) }, channel, cause, reason }
}

// A station that scanned `networks`, at time 0.
fn scanned(radio: &mut Fake, networks: Vec<Owned>) -> Station {
    let mut s = station(radio);
    radio.results = networks;
    s.scan(0, radio).unwrap();
    assert_eq!(s.event(&event(Happened::ScanDone, [0; 6], 0, Cause::None, 0), 10, radio), Note::Scanned(radio.results.len().min(32)));
    s
}

// A station joined to the WPA2 network `HOME` at ap(1) on channel 6, with keystore's PMK.
fn joined(radio: &mut Fake, keys: &mut Keys) -> Station {
    let mut s = scanned(radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, radio, keys).unwrap();
    assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 200, radio), Note::Up(ap(1), 6));
    s
}

fn ethernet(from: [u8; 6], len: usize, tag: u8) -> Vec<u8> {
    let mut f = vec![tag; len];
    f[..6].copy_from_slice(&[0xFF; 6]);
    f[6..12].copy_from_slice(&from);
    f
}

#[test]
fn rsn_names_wpa2_and_a_tkip_group_and_refuses_the_rest() {
    assert_eq!(fullmac::rsn(&wpa2()), (Security::Wpa2, false));
    // WPA/WPA2 mixed: CCMP pairwise beside TKIP, a TKIP group.
    assert_eq!(fullmac::rsn(&mixed()), (Security::Wpa2, true));
    // TKIP alone as pairwise: not joined.
    assert_eq!(fullmac::rsn(&rsn(TKIP, &[TKIP], &[PSK], 0)), (Security::Other, false));
    assert_eq!(fullmac::rsn(&rsn(CCMP, &[CCMP], &[SAE], 0)), (Security::Wpa3, false));
    assert_eq!(fullmac::rsn(&rsn(CCMP, &[CCMP], &[DOT1X], 0)), (Security::Enterprise, false));
    // Management frame protection required.
    assert_eq!(fullmac::rsn(&rsn(CCMP, &[CCMP], &[PSK], 1 << 6)), (Security::Other, false));
    // Capabilities absent: none required.
    let mut short = wpa2();
    short.truncate(short.len() - 2);
    short[1] -= 2;
    assert_eq!(fullmac::rsn(&short), (Security::Wpa2, false));
    // A cut element: its own length byte names more than its bytes; or fewer.
    let mut cut = wpa2();
    cut.truncate(10);
    assert_eq!(fullmac::rsn(&cut), (Security::Other, false));
    let mut long = wpa2();
    long.push(0);
    assert_eq!(fullmac::rsn(&long), (Security::Other, false));
    // A suite count past the element's end, another version, another element.
    let mut count = wpa2();
    count[8] = 9;
    assert_eq!(fullmac::rsn(&count), (Security::Other, false));
    let mut version = wpa2();
    version[2] = 2;
    assert_eq!(fullmac::rsn(&version), (Security::Other, false));
    let mut other = wpa2();
    other[0] = 221;
    assert_eq!(fullmac::rsn(&other), (Security::Other, false));
}

#[test]
fn a_scan_lists_what_the_radio_heard_with_its_security() {
    let mut radio = Fake::default();
    let mut s = station(&mut radio);
    assert_eq!(radio.leaves, 0, "nothing to leave at start");
    let mut networks = vec![
        heard(1, b"HOME", 6, 50, wpa2()),
        heard(2, b"MIXED", 1, 60, mixed()),
        heard(3, b"CAFE", 11, 70, Vec::new()),
        Owned { privacy: true, ..heard(4, b"OLD", 3, 70, Vec::new()) },
        Owned { wpa: wpa1(), privacy: true, ..heard(5, b"WPA1", 3, 70, Vec::new()) },
        heard(6, b"CUT", 3, 70, { let mut c = wpa2(); c.truncate(12); c }),
        heard(7, b"SAE", 3, 70, rsn(CCMP, &[CCMP], &[SAE], 0)),
        // RSN beside a WPA element: the RSN decides.
        Owned { wpa: wpa1(), ..heard(8, b"BOTH", 3, 70, wpa2()) },
        heard(9, &[0; 5], 3, 70, wpa2()),
        // An RSN longer than the station's entry keeps: not joined.
        heard(10, b"LONG", 3, 70, { let mut l = rsn(CCMP, &[CCMP; 20], &[PSK], 0); l[1] = (l.len() - 2) as u8; l }),
    ];
    for n in 11..=20 { networks.push(heard(n, format!("FAR{n}").as_bytes(), 1, 90, wpa2())); }
    radio.results = networks;
    s.scan(0, &mut radio).unwrap();
    // The country's channels, the barred one left out.
    assert_eq!(radio.scans, vec![vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]]);
    assert_eq!(s.state(), State::Scanning);
    assert_eq!(s.scan(1, &mut radio), Err(Error::Busy));
    // Nothing is read before `scan-done`; then page by page, 16 at a time, to an empty one.
    assert!(radio.asked_from.is_empty());
    assert_eq!(s.event(&event(Happened::ScanDone, [0; 6], 0, Cause::None, 0), 500, &mut radio), Note::Scanned(20));
    assert_eq!(radio.asked_from, vec![0, 16, 20]);
    assert_eq!(s.state(), State::Off);
    let of = |name: &[u8]| s.networks().iter().find(|b| b.ssid() == name).map(|b| b.security);
    assert_eq!(of(b"HOME"), Some(Security::Wpa2));
    assert_eq!(of(b"MIXED"), Some(Security::Wpa2));
    assert_eq!(of(b"CAFE"), Some(Security::Open));
    assert_eq!(of(b"OLD"), Some(Security::Wep));
    assert_eq!(of(b"WPA1"), Some(Security::Other));
    assert_eq!(of(b"CUT"), Some(Security::Other));
    assert_eq!(of(b"SAE"), Some(Security::Wpa3));
    assert_eq!(of(b"BOTH"), Some(Security::Wpa2));
    assert_eq!(of(b"LONG"), Some(Security::Other));
    // A hidden network's zero bytes are an empty name.
    assert_eq!(s.networks().iter().find(|b| b.bssid == ap(9)).map(|b| b.ssid_len), Some(0));
    let home = s.networks().iter().find(|b| b.ssid() == b"HOME").unwrap();
    assert_eq!((home.bssid, home.channel, home.weakness, home.rsne()), (ap(1), 6, 50, Some(&wpa2()[..])));
    // A `scan-done` with no scan under way reads nothing.
    assert_eq!(s.event(&event(Happened::ScanDone, [0; 6], 0, Cause::None, 0), 600, &mut radio), Note::None);
    assert_eq!(radio.asked_from.len(), 3);
    // A new scan drops the last one's networks.
    radio.results = vec![heard(3, b"CAFE", 11, 70, Vec::new())];
    s.scan(700, &mut radio).unwrap();
    assert_eq!(s.networks().iter().count(), 0);
    assert_eq!(s.event(&event(Happened::ScanDone, [0; 6], 0, Cause::None, 0), 800, &mut radio), Note::Scanned(1));
    assert_eq!(s.networks().iter().map(|b| b.bssid).collect::<Vec<_>>(), vec![ap(3)]);
}

#[test]
fn a_scan_without_its_end_ends_with_nothing_heard() {
    let mut radio = Fake::default();
    let mut s = station(&mut radio);
    let mut k = keys(&[]);
    s.scan(1000, &mut radio).unwrap();
    assert_eq!(s.tick(1000 + SCAN_MS - 1, &mut radio, &mut k), Note::None);
    assert_eq!(s.state(), State::Scanning);
    assert_eq!(s.tick(1000 + SCAN_MS, &mut radio, &mut k), Note::ScanSilent);
    assert_eq!(s.state(), State::Off);
    // A late `scan-done` changes nothing.
    assert_eq!(s.event(&event(Happened::ScanDone, [0; 6], 0, Cause::None, 0), 1000 + SCAN_MS + 1, &mut radio), Note::None);
}

#[test]
fn a_join_takes_the_security_and_the_pmk_it_needs() {
    let mut radio = Fake::default();
    let mut s = scanned(&mut radio, vec![
        heard(1, b"HOME", 6, 50, wpa2()),
        heard(2, b"MIXED", 1, 60, mixed()),
        heard(3, b"CAFE", 11, 70, Vec::new()),
        Owned { privacy: true, ..heard(4, b"OLD", 3, 70, Vec::new()) },
        // An open access point that takes HOME's name, stronger: a key never joins it.
        heard(5, b"HOME", 1, 30, Vec::new()),
        heard(6, b"RADAR", 36, 40, wpa2()),
    ]);
    let mut k = keys(&[b"HOME", b"MIXED"]);
    // A remembered network: keystore's PMK, asked just before the join; CCMP group.
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut k).unwrap();
    assert_eq!(radio.joins.last().unwrap(), &(b"HOME".to_vec(), ap(1), 6, Join::Wpa2Psk, KEPT_PMK));
    assert_eq!(k.asked, vec![b"HOME".to_vec()]);
    assert_eq!(s.state(), State::Joining);
    // Another join while joining leaves first.
    s.join_avoiding(b"MIXED", Some(Secret::Kept), &[], 200, &mut radio, &mut k).unwrap();
    assert_eq!(radio.leaves, 1);
    assert_eq!(radio.joins.last().unwrap(), &(b"MIXED".to_vec(), ap(2), 1, Join::Wpa2PskTkipGroup, KEPT_PMK));
    assert_eq!(k.asked.len(), 2, "the PMK is asked for at each join, not kept");
    // A held network's PMK: keystore not asked.
    s.join_avoiding(b"HOME", Some(Secret::Pmk(HELD_PMK)), &[], 300, &mut radio, &mut k).unwrap();
    assert_eq!(radio.joins.last().unwrap(), &(b"HOME".to_vec(), ap(1), 6, Join::Wpa2Psk, HELD_PMK));
    assert_eq!(k.asked.len(), 2);
    // No key: an open access point alone, the PMK zero: HOME's open namesake; MIXED, WPA2 alone, wants a key.
    s.join_avoiding(b"CAFE", None, &[], 400, &mut radio, &mut k).unwrap();
    assert_eq!(radio.joins.last().unwrap(), &(b"CAFE".to_vec(), ap(3), 11, Join::Open, [0; 32]));
    s.join_avoiding(b"HOME", None, &[], 450, &mut radio, &mut k).unwrap();
    assert_eq!(radio.joins.last().unwrap(), &(b"HOME".to_vec(), ap(5), 1, Join::Open, [0; 32]));
    let joins = radio.joins.len();
    assert_eq!(s.join_avoiding(b"MIXED", None, &[], 500, &mut radio, &mut k), Err(Error::Invalid));
    // WEP is refused with a key or without; an unknown name is not found; a barred channel is not joined.
    assert_eq!(s.join_avoiding(b"OLD", Some(Secret::Kept), &[], 600, &mut radio, &mut k), Err(Error::Unsupported));
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::Unsupported));
    assert_eq!(s.join_avoiding(b"OLD", None, &[], 600, &mut radio, &mut k), Err(Error::Unsupported));
    assert_eq!(s.join_avoiding(b"NONE", None, &[], 600, &mut radio, &mut k), Err(Error::NotFound));
    assert_eq!(s.reason(), Reason::NotFound);
    assert_eq!(s.join_avoiding(b"RADAR", Some(Secret::Pmk(HELD_PMK)), &[], 600, &mut radio, &mut k), Err(Error::Unsupported));
    assert_eq!(radio.joins.len(), joins, "none of those reached the radio");
}

#[test]
fn a_join_without_a_pmk_or_refused_by_the_radio_fails() {
    let mut radio = Fake::default();
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2()), heard(2, b"AWAY", 1, 50, wpa2())]);
    let mut k = keys(&[b"HOME"]);
    // keystore keeps no PMK for AWAY: nothing reaches the radio.
    assert_eq!(s.join_avoiding(b"AWAY", Some(Secret::Kept), &[], 100, &mut radio, &mut k), Err(Error::NoKey));
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::Refused));
    assert!(radio.joins.is_empty());
    // The radio busy: the join is not made and the station waits as it was.
    radio.join_fault = Some(Fault::Busy);
    assert_eq!(s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 200, &mut radio, &mut k), Err(Error::Busy));
    assert_eq!(s.state(), State::Failed);
    radio.join_fault = Some(Fault::Unsupported);
    assert_eq!(s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 300, &mut radio, &mut k), Err(Error::Unsupported));
    assert_eq!(s.reason(), Reason::Unsupported);
    radio.join_fault = Some(Fault::Gone);
    assert_eq!(s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 400, &mut radio, &mut k), Err(Error::NoDevice));
    assert_eq!(s.reason(), Reason::NoAnswer);
    // Not while a scan is under way.
    radio.join_fault = None;
    s.scan(500, &mut radio).unwrap();
    assert_eq!(s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 500, &mut radio, &mut k), Err(Error::Busy));
}

#[test]
fn a_join_takes_another_access_point_before_one_set_aside() {
    let mut radio = Fake::default();
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 40, wpa2()), heard(2, b"HOME", 11, 70, wpa2())]);
    let mut k = keys(&[b"HOME"]);
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut k).unwrap();
    assert_eq!(radio.joins.last().unwrap().1, ap(1), "the strongest first");
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[ap(1)], 200, &mut radio, &mut k).unwrap();
    assert_eq!(radio.joins.last().unwrap().1, ap(2), "the one set aside after the network's other");
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[ap(1), ap(2)], 300, &mut radio, &mut k).unwrap();
    assert_eq!(radio.joins.last().unwrap().1, ap(1), "all set aside: the usual order");
}

#[path = "../wlan/src/remember.rs"]
mod remember;

#[test]
fn room_for_a_replacement_even_at_the_limit() {
    let names = (0..16).map(|n| [n]).collect::<Vec<_>>();
    assert!(remember::room(&[16], names[..15].iter().map(|s| s.as_slice())));
    assert!(remember::room(&[15], names.iter().map(|s| s.as_slice())));
    assert!(!remember::room(&[16], names.iter().map(|s| s.as_slice())));
}

#[test]
fn a_replacement_key_needs_the_first_link_up_for_the_selected_bss() {
    for (bssid, accepts) in [(ap(1), true), (ap(2), true), ([0; 6], true), (ap(1), false)] {
        let mut radio = Fake::default();
        let mut k = keys(&[b"HOME"]);
        let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2()), heard(2, b"HOME", 11, 60, wpa2())]);
        let secret = Some(Secret::Pmk(HELD_PMK));
        s.join_avoiding(b"HOME", secret, &[], 100, &mut radio, &mut k).unwrap();
        let offered = remember::Held::new(b"HOME", secret, s.network().map(|b| b.bssid)).unwrap();
        assert_eq!(s.state(), State::Joining);
        assert!(k.asked.is_empty());
        assert!(!offered.confirm(b"OTHER", ap(1), |_, _| panic!("another name")));
        let mut saved = KEPT_PMK;
        let mut calls = 0;
        let up = event(Happened::LinkUp, bssid, 6, Cause::None, 0);
        assert!(matches!(s.event(&up, 200, &mut radio), Note::Up(..)));
        let kept = offered.confirm(s.network().unwrap().ssid(), bssid, |ssid, pmk| {
            assert_eq!(ssid, b"HOME");
            calls += 1;
            if accepts { saved = *pmk; }
            accepts
        });
        s.remembered(kept);
        drop(offered);
        assert_eq!(calls, usize::from(bssid == ap(1)));
        assert_eq!(kept, accepts && bssid == ap(1));
        assert_eq!(saved, if kept { HELD_PMK } else { KEPT_PMK });
        assert_eq!(s.state(), State::Joined);
        s.event(&event(Happened::LinkDown, bssid, 6, Cause::Lost, 0), 300, &mut radio);
        s.tick(300 + REJOIN_MS, &mut radio, &mut k);
        assert_eq!(radio.joins.len(), if kept { 2 } else { 1 });
        assert_eq!(k.asked.len(), usize::from(kept));
    }
}

#[test]
fn a_withdrawn_replacement_does_not_blame_the_access_point() {
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
    s.join_avoiding(b"HOME", Some(Secret::Pmk(HELD_PMK)), &[], 100, &mut radio, &mut k).unwrap();
    assert_eq!(s.gone(), Some(State::Joining));
    s.radio_lost();
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::Lost));
    assert_eq!(s.gone(), None);
    assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 200, &mut radio), Note::Unasked(ap(1)));
    assert!(k.asked.is_empty());
}

#[test]
fn a_late_link_up_after_radio_loss_cannot_confirm_the_candidate() {
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
    s.join_avoiding(b"HOME", Some(Secret::Pmk(HELD_PMK)), &[], 100, &mut radio, &mut k).unwrap();
    s.radio_lost();
    assert_eq!(s.state(), State::Failed);
    assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 200, &mut radio), Note::Unasked(ap(1)));
    assert!(k.asked.is_empty());
}

#[test]
fn link_up_joins_and_a_link_up_while_joined_is_another_bss() {
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2()), heard(2, b"HOME", 11, 60, wpa2())]);
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut k).unwrap();
    assert!(!s.deliver(&ethernet(OWN, 60, 1)));
    assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 200, &mut radio), Note::Up(ap(1), 6));
    assert_eq!((s.state(), s.reason()), (State::Joined, Reason::None));
    // The firmware moved to the network's other BSS: still joined, the network is that one.
    assert_eq!(s.event(&event(Happened::LinkUp, ap(2), 11, Cause::None, 0), 300, &mut radio), Note::Moved(ap(1), ap(2), 11));
    assert_eq!(s.state(), State::Joined);
    let now = s.network().unwrap();
    assert_eq!((now.bssid, now.channel, now.ssid()), (ap(2), 11, &b"HOME"[..]));
    assert_eq!(radio.leaves, 0);
    // A link-up the station was not joining: it leaves again.
    s.leave(&mut radio);
    assert_eq!(radio.leaves, 1);
    assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 400, &mut radio), Note::Unasked(ap(1)));
    assert_eq!((radio.leaves, s.state()), (2, State::Off));
}

#[test]
fn link_down_while_joined_rejoins_with_the_pmk_asked_again() {
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = joined(&mut radio, &mut k);
    assert_eq!(k.asked.len(), 1);
    for cause in [Cause::Deauthenticated, Cause::Disassociated, Cause::Lost, Cause::Handshake, Cause::Timeout, Cause::NotFound, Cause::Refused, Cause::None] {
        assert_eq!(s.state(), State::Joined, "{cause:?}");
        let joins = radio.joins.len();
        let at = 10_000 * joins as u64;
        assert_eq!(s.event(&event(Happened::LinkDown, ap(1), 6, cause, 7), at, &mut radio), Note::Down(cause, 7, Reason::Lost), "{cause:?}");
        assert_eq!((s.state(), s.reason()), (State::Joining, Reason::Lost));
        assert!(!s.deliver(&ethernet(OWN, 60, 1)));
        // The rejoin waits REJOIN_MS, as over a SoftMAC radio.
        assert_eq!(s.tick(at + REJOIN_MS - 1, &mut radio, &mut k), Note::None);
        assert_eq!(radio.joins.len(), joins);
        assert_eq!(s.tick(at + REJOIN_MS, &mut radio, &mut k), Note::Rejoin(Ok(())));
        assert_eq!(radio.joins.last().unwrap(), &(b"HOME".to_vec(), ap(1), 6, Join::Wpa2Psk, KEPT_PMK));
        assert_eq!(k.asked.len(), joins + 1, "{cause:?}: the PMK asked again");
        assert_eq!((s.state(), s.reason()), (State::Joining, Reason::Lost));
        assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), at + REJOIN_MS + 1, &mut radio), Note::Up(ap(1), 6));
    }
}

#[test]
fn link_down_during_a_join_fails_with_its_cause() {
    let expected = [(Cause::NotFound, Reason::NoAnswer), (Cause::Refused, Reason::Refused), (Cause::Handshake, Reason::WrongPassphrase),
                    (Cause::Deauthenticated, Reason::Refused), (Cause::Disassociated, Reason::Refused), (Cause::Lost, Reason::NoAnswer),
                    (Cause::Timeout, Reason::NoAnswer), (Cause::None, Reason::NoAnswer)];
    for (cause, reason) in expected {
        let mut radio = Fake::default();
        let mut k = keys(&[b"HOME"]);
        let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
        s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut k).unwrap();
        // The echo of a leave changes nothing.
        assert_eq!(s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Left, 0), 150, &mut radio), Note::Ended(Cause::Left, 0));
        assert_eq!(s.state(), State::Joining);
        assert_eq!(s.event(&event(Happened::LinkDown, ap(1), 6, cause, 15), 200, &mut radio), Note::Down(cause, 15, reason), "{cause:?}");
        assert_eq!((s.state(), s.reason()), (State::Failed, reason), "{cause:?}");
        // Not joined again by the station itself: the automatic join decides.
        assert_eq!(s.tick(200 + REJOIN_MS, &mut radio, &mut k), Note::None);
        assert_eq!(radio.joins.len(), 1);
    }
}

#[test]
fn a_rejoin_that_fails_and_a_join_without_an_answer() {
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = joined(&mut radio, &mut k);
    s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Lost, 0), 1000, &mut radio);
    // A link-down while the rejoin waits changes nothing; the firmware's own reconnection is a join.
    assert_eq!(s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Lost, 0), 1100, &mut radio), Note::Ended(Cause::Lost, 0));
    assert_eq!((s.state(), s.reason()), (State::Joining, Reason::Lost));
    assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 1200, &mut radio), Note::Up(ap(1), 6));
    assert_eq!(s.tick(1000 + REJOIN_MS, &mut radio, &mut k), Note::None, "no rejoin once up");
    assert_eq!(radio.joins.len(), 1);
    // Lost again; the rejoin's join ends down: failed with its reason.
    s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Deauthenticated, 3), 2000, &mut radio);
    assert_eq!(s.tick(2000 + REJOIN_MS, &mut radio, &mut k), Note::Rejoin(Ok(())));
    assert_eq!(s.event(&event(Happened::LinkDown, ap(1), 6, Cause::NotFound, 0), 2000 + REJOIN_MS + 5, &mut radio),
               Note::Down(Cause::NotFound, 0, Reason::NoAnswer));
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::NoAnswer));
    // A rejoin keystore refuses fails refused.
    let mut s = joined(&mut radio, &mut k);
    s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Lost, 0), 5000, &mut radio);
    let mut none = keys(&[]);
    assert_eq!(s.tick(5000 + REJOIN_MS, &mut radio, &mut none), Note::Rejoin(Err(Error::NoKey)));
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::Refused));
    // A rejoin the radio answers busy fails with no answer, so the automatic join takes over.
    let mut s = joined(&mut radio, &mut k);
    s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Lost, 0), 6000, &mut radio);
    radio.join_fault = Some(Fault::Busy);
    assert_eq!(s.tick(6000 + REJOIN_MS, &mut radio, &mut k), Note::Rejoin(Err(Error::Busy)));
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::NoAnswer));
    radio.join_fault = None;
    // A join neither up nor down: left after JOIN_MS, no answer.
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 10_000, &mut radio, &mut k).unwrap();
    let leaves = radio.leaves;
    assert_eq!(s.tick(10_000 + JOIN_MS - 1, &mut radio, &mut k), Note::None);
    assert_eq!(s.tick(10_000 + JOIN_MS, &mut radio, &mut k), Note::JoinSilent);
    assert_eq!((s.state(), s.reason(), radio.leaves), (State::Failed, Reason::NoAnswer, leaves + 1));
}

#[test]
fn leave_and_a_new_country_drop_the_link_and_the_list() {
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = joined(&mut radio, &mut k);
    s.leave(&mut radio);
    assert_eq!((s.state(), s.reason(), radio.leaves), (State::Off, Reason::None, 1));
    assert!(s.network().is_none());
    // Its echo changes nothing; a leave with nothing under way tells the radio nothing.
    assert_eq!(s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Left, 0), 300, &mut radio), Note::Ended(Cause::Left, 0));
    s.leave(&mut radio);
    assert_eq!(radio.leaves, 1);
    // A country: the network left and the list dropped, so nothing chosen under the old one is joined.
    let mut s = joined(&mut radio, &mut k);
    s.restrict(&[(1, Allowed::Send), (6, Allowed::Nothing)], &mut radio);
    assert_eq!((s.state(), radio.leaves), (State::Off, 2));
    assert_eq!(s.networks().iter().count(), 0);
    radio.results = vec![heard(1, b"HOME", 6, 50, wpa2())];
    s.scan(400, &mut radio).unwrap();
    assert_eq!(radio.scans.last().unwrap(), &vec![1]);
    s.event(&event(Happened::ScanDone, [0; 6], 0, Cause::None, 0), 500, &mut radio);
    assert_eq!(s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 600, &mut radio, &mut k), Err(Error::Unsupported));
}

#[test]
fn frames_go_both_ways_and_busy_ones_are_held_in_order() {
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
    assert_eq!(s.send(&ethernet(OWN, 60, 1), 0, &mut radio), Err(Error::NoDevice), "not joined");
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut k).unwrap();
    s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 200, &mut radio);
    // From the stack to the radio, as it is.
    s.send(&ethernet(OWN, 60, 1), 1000, &mut radio).unwrap();
    assert_eq!(radio.sent, vec![ethernet(OWN, 60, 1)]);
    assert_eq!(s.send(&ethernet([9; 6], 60, 2), 1000, &mut radio), Err(Error::Invalid), "another source");
    assert_eq!(s.send(&ethernet(OWN, 13, 2)[..13], 1000, &mut radio), Err(Error::Invalid), "too short");
    assert_eq!(s.send(&vec![0; 1515], 1000, &mut radio), Err(Error::Invalid), "too long");
    // Busy: held, the next one behind it, both sent in order once the radio takes frames.
    radio.busy = 2;
    s.send(&ethernet(OWN, 60, 3), 1000, &mut radio).unwrap();
    assert_eq!((s.holding(), radio.sent.len()), (1, 1));
    s.send(&ethernet(OWN, 60, 4), 1001, &mut radio).unwrap();
    assert_eq!(s.holding(), 0);
    assert_eq!(radio.sent, vec![ethernet(OWN, 60, 1), ethernet(OWN, 60, 3), ethernet(OWN, 60, 4)]);
    // Held (the send's own flush busy too), then offered again by the turn's flush.
    radio.busy = 2;
    s.send(&ethernet(OWN, 60, 5), 2000, &mut radio).unwrap();
    assert_eq!(s.holding(), 1);
    s.flush(2001, &mut radio);
    assert_eq!((s.holding(), radio.sent.last().unwrap()), (0, &ethernet(OWN, 60, 5)));
    // One held past HOLD_MS is dropped unsent.
    radio.busy = 10;
    s.send(&ethernet(OWN, 60, 6), 3000, &mut radio).unwrap();
    radio.busy = 0;
    s.flush(3000 + HOLD_MS + 1, &mut radio);
    assert_eq!((s.holding(), s.dropped()), (0, 1));
    assert_ne!(radio.sent.last().unwrap(), &ethernet(OWN, 60, 6));
    // At most HELD_FRAMES are held.
    radio.busy = 1000;
    for n in 0..HELD_FRAMES { s.send(&ethernet(OWN, 60, n as u8), 4000, &mut radio).unwrap(); }
    assert_eq!(s.send(&ethernet(OWN, 60, HELD_FRAMES as u8), 4000, &mut radio), Err(Error::Busy));
    assert_eq!((s.holding(), s.dropped()), (HELD_FRAMES, 2));
    // The link down: those held are dropped, none sent.
    radio.busy = 0;
    let sent = radio.sent.len();
    s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Lost, 0), 4001, &mut radio);
    s.flush(4002, &mut radio);
    assert_eq!((s.holding(), s.dropped(), radio.sent.len()), (0, 2 + HELD_FRAMES as u64, sent));
    // From the radio to the stack: joined, and an Ethernet frame's length.
    assert!(!s.deliver(&ethernet(OWN, 60, 1)), "the link down");
    s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 4003, &mut radio);
    assert!(s.deliver(&ethernet([7; 6], 60, 1)));
    assert!(s.deliver(&vec![0; 14]) && s.deliver(&vec![0; 1514]));
    assert!(!s.deliver(&vec![0; 13]) && !s.deliver(&vec![0; 1515]));
}

#[test]
fn fullmac_refusal_is_not_acceptance_or_permission_to_replay() {
    for fault in [Fault::Failed, Fault::Invalid, Fault::Empty, Fault::Unsupported, Fault::NoDevice, Fault::Gone] {
        let mut radio = Fake::default();
        let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
        s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut keys(&[b"HOME"])).unwrap();
        s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 200, &mut radio);
        let error = if matches!(fault, Fault::NoDevice | Fault::Gone) { Error::NoDevice } else { Error::Invalid };
        for busy in [0, 1] {
            radio.busy = busy;
            radio.send_fault = Some(fault);
            let start = radio.attempted;
            assert_eq!(s.send(&ethernet(OWN, 60, 1), 210, &mut radio), Err(error));
            assert_eq!((radio.attempted - start, s.holding(), radio.sent.len()), (busy + 1, 0, 0));
        }
        radio.busy = 3;
        s.send(&ethernet(OWN, 60, 2), 220, &mut radio).unwrap();
        s.send(&ethernet(OWN, 60, 3), 221, &mut radio).unwrap();
        assert_eq!(s.holding(), 2);
        radio.send_fault = Some(fault);
        assert_eq!(s.flush(222, &mut radio), fault == Fault::Gone);
        assert_eq!(s.holding(), usize::from(fault == Fault::Gone));
        assert!(!s.flush(223, &mut radio));
        assert_eq!((s.holding(), s.dropped()), (0, 1));
        assert_eq!(radio.sent, vec![ethernet(OWN, 60, 3)]);
        s.send(&ethernet(OWN, 60, 4), 224, &mut radio).unwrap();
        assert_eq!(radio.sent, vec![ethernet(OWN, 60, 3), ethernet(OWN, 60, 4)]);
    }
}

#[test]
fn unanswered_held_send_ends_this_turn_without_replaying_the_frame() {
    let mut radio = Fake::default();
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut keys(&[b"HOME"])).unwrap();
    s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 200, &mut radio);
    radio.busy = HELD_FRAMES + 1;
    let before = radio.attempted;
    for n in 0..HELD_FRAMES { s.send(&ethernet(OWN, 60, n as u8), 210, &mut radio).unwrap(); }
    assert_eq!(radio.attempted - before, 2, "only the empty queue has an immediate retry");
    radio.busy = 0;
    radio.send_fault = Some(Fault::Gone);
    let attempts = radio.attempted;
    assert_eq!(s.send(&ethernet(OWN, 60, 99), 211, &mut radio), Err(Error::NoDevice));
    assert_eq!((radio.attempted - attempts, s.holding(), s.dropped()), (1, HELD_FRAMES - 1, 1));
    assert!(!s.flush(212, &mut radio));
    assert_eq!(radio.sent, (1..HELD_FRAMES).map(|n| ethernet(OWN, 60, n as u8)).collect::<Vec<_>>());
}

#[test]
fn fullmac_reply_loss_keeps_the_original_send_outcome() {
    let mut m = fullmac::SendMinutes::default();
    assert_eq!(m.advance(59_999), None);
    m.replies.record(true, true);
    m.replies.record(true, false);
    m.replies.record(false, false);
    m.replies.record(false, false);
    assert_eq!(m.advance(60_000), Some((0, fullmac::SendReplies {
        taken: 1, refused: 0, lost_taken: 1, lost_refused: 2,
    })));
    m.replies.record(false, true);
    assert_eq!(m.advance(60_001), None);
    assert_eq!(m.advance(120_004), Some((1, fullmac::SendReplies { refused: 1, ..Default::default() })));
    assert_eq!(m.advance(240_000), None);
}

#[test]
fn a_new_station_sends_on_1_to_11_alone_until_a_country() {
    let mut radio = Fake::default();
    let mut s = Station::new(OWN, &[1, 6, 12, 36]);
    s.scan(0, &mut radio).unwrap();
    assert_eq!(radio.scans, vec![vec![1, 6, 12, 36]]);
    let mut none = Station::new(OWN, &[]);
    assert_eq!(none.scan(0, &mut radio), Err(Error::NoDevice));
    let mut barred = Station::new(OWN, &[1]);
    barred.relax(&[(1, Allowed::Nothing)]);
    assert_eq!(barred.scan(0, &mut radio), Err(Error::Unsupported));
}

// 550-NET-0153: `wlan` was killed while joined, and the radio's firmware keeps the link.
#[test]
fn a_fresh_station_ends_the_link_of_one_that_ended() {
    let mut radio = Fake::default();
    let mut station = Station::new(OWN, &[1, 6, 36]);
    assert_eq!(station.meets(0, &mut radio), None);
    assert_eq!(radio.leaves, 0, "a radio that is not joined is not asked");
    assert_eq!(station.meets(36, &mut radio), Some(Ok(())));
    assert_eq!((radio.leaves, station.state()), (1, State::Off));
    // The radio's word of it changes nothing.
    let note = station.event(&Event { happened: Happened::LinkDown, bssid: 0, channel: 0, cause: Cause::Left, reason: 0 }, 0, &mut radio);
    assert_eq!((note, radio.leaves, station.state()), (Note::Ended(Cause::Left, 0), 1, State::Off));
}

#[test]
fn a_gone_radio_withdraws_the_link_a_join_and_a_scan_without_calling_it() {
    // 100005-NET-0131 (MOB's A110): the driver ended after the lease and no link-down came; the station withdraws it.
    let mut radio = Fake::default();
    let mut k = keys(&[b"HOME"]);
    let mut s = joined(&mut radio, &mut k);
    radio.busy = 3;
    s.send(&ethernet(OWN, 60, 1), 300, &mut radio).unwrap();
    assert_eq!(s.holding(), 1);
    let (leaves, sent) = (radio.leaves, radio.sent.len());
    assert_eq!(s.gone(), Some(State::Joined));
    assert_eq!((s.state(), s.reason(), s.network().is_none()), (State::Failed, Reason::Lost, true));
    assert_eq!((s.holding(), s.dropped()), (0, 1), "the frame held for the gone radio is dropped");
    assert_eq!((radio.leaves, radio.sent.len()), (leaves, sent), "the gone radio is not called");
    assert_eq!(s.send(&ethernet(OWN, 60, 2), 301, &mut radio), Err(Error::NoDevice));
    assert!(!s.deliver(&ethernet([7; 6], 60, 1)));
    assert_eq!(s.gone(), None, "withdrawn once");
    // No rejoin of its own over the gone radio, and a late link-up is not the station's.
    assert_eq!(s.tick(300 + REJOIN_MS + 1, &mut radio, &mut k), Note::None);
    assert_eq!(s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 400, &mut radio), Note::Unasked(ap(1)));
    // A join under way.
    let mut s = scanned(&mut radio, vec![heard(1, b"HOME", 6, 50, wpa2())]);
    s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 100, &mut radio, &mut k).unwrap();
    assert_eq!(s.gone(), Some(State::Joining));
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::Lost));
    assert_eq!(s.tick(100 + JOIN_MS + 1, &mut radio, &mut k), Note::None, "no join without an answer left to give up");
    // A lost network waiting for its rejoin.
    let mut s = joined(&mut radio, &mut k);
    s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Lost, 0), 300, &mut radio);
    assert_eq!(s.gone(), Some(State::Joining));
    let joins = radio.joins.len();
    assert_eq!(s.tick(300 + REJOIN_MS + 1, &mut radio, &mut k), Note::None);
    assert_eq!(radio.joins.len(), joins, "no rejoin over the gone radio");
    // A scan: ended with no answer.
    let mut s = station(&mut radio);
    s.scan(0, &mut radio).unwrap();
    assert_eq!(s.gone(), Some(State::Scanning));
    assert_eq!((s.state(), s.reason()), (State::Failed, Reason::NoAnswer));
    assert_eq!(s.tick(SCAN_MS + 1, &mut radio, &mut k), Note::None);
    // Nothing under way: nothing to withdraw.
    assert_eq!(station(&mut radio).gone(), None);
}

#[test]
fn busy_head_waits_for_the_next_millisecond_even_with_new_sends() {
    let mut radio = Fake::default();
    let mut s = joined(&mut radio, &mut keys(&[b"HOME"]));
    radio.busy = 3;
    let frame = |tag| ethernet(OWN, 60, tag);
    s.send(&frame(1), 300, &mut radio).unwrap();
    assert!(!s.flush(300, &mut radio));
    s.send(&frame(2), 300, &mut radio).unwrap();
    assert_eq!((radio.attempted, s.holding()), (2, 2));
    assert!(!s.flush(301, &mut radio));
    assert!(!s.flush(301, &mut radio));
    s.send(&frame(3), 301, &mut radio).unwrap();
    assert_eq!((radio.attempted, s.holding()), (3, 3));
    assert!(!s.flush(302, &mut radio));
    assert_eq!(radio.sent, vec![frame(1), frame(2), frame(3)]);
    assert_eq!((radio.attempted, s.holding(), s.dropped()), (6, 0, 0));
}

#[test]
fn age_and_link_checks_precede_a_busy_head_retry() {
    let mut radio = Fake::default();
    let mut s = joined(&mut radio, &mut keys(&[b"HOME"]));
    radio.busy = 5;
    s.send(&ethernet(OWN, 60, 1), 300, &mut radio).unwrap();
    let limit = 300 + HOLD_MS;
    assert!(!s.flush(limit, &mut radio));
    s.send(&ethernet(OWN, 60, 2), limit, &mut radio).unwrap();
    assert_eq!((radio.attempted, s.holding(), s.dropped()), (3, 2, 0));
    assert!(!s.flush(limit + 1, &mut radio));
    assert_eq!((radio.attempted, s.holding(), s.dropped()), (4, 1, 1));
    s.event(&event(Happened::LinkDown, ap(1), 6, Cause::Lost, 0), limit + 1, &mut radio);
    assert!(!s.flush(limit + 1, &mut radio));
    assert_eq!((radio.attempted, s.holding(), s.dropped()), (4, 0, 2));
    assert!(radio.sent.is_empty());
}

#[test]
fn an_old_busy_mark_cannot_delay_a_fresh_link_or_a_new_radio() {
    for gone in [true, false] {
        let mut radio = Fake::default();
        let mut k = keys(&[b"HOME"]);
        let mut s = joined(&mut radio, &mut k);
        radio.busy = 2;
        s.send(&ethernet(OWN, 60, 1), 300, &mut radio).unwrap();
        if gone { assert_eq!(s.gone(), Some(State::Joined)); } else { s.leave(&mut radio); }
        assert_eq!((s.holding(), s.dropped()), (0, 1));
        s.join_avoiding(b"HOME", Some(Secret::Kept), &[], 300, &mut radio, &mut k).unwrap();
        s.event(&event(Happened::LinkUp, ap(1), 6, Cause::None, 0), 300, &mut radio);
        s.send(&ethernet(OWN, 60, 2), 300, &mut radio).unwrap();
        assert_eq!(radio.sent, vec![ethernet(OWN, 60, 2)]);
        radio.busy = 2;
        s.send(&ethernet(OWN, 60, 3), 301, &mut radio).unwrap();
        s.radio_lost();
        assert!(!s.flush(301, &mut radio));
        assert_eq!(radio.sent.last(), Some(&ethernet(OWN, 60, 3)));
        assert_eq!(s.holding(), 0);
    }
}

// The stack's frame ring in a region of the test's own (205-NET-0149).
#[repr(align(4096))]
struct Region([u8; netring::BYTES]);
fn region() -> Box<Region> { Box::new(Region([0; netring::BYTES])) }
fn shared(region: &mut Region) -> netring::Ring { unsafe { netring::Ring::new(region.0.as_mut_ptr()) } }

#[test]
fn the_rings_frames_go_in_order_and_wait_there_while_the_radio_is_busy() {
    let (mut radio, mut region) = (Fake::default(), region());
    let mut s = joined(&mut radio, &mut keys(&[b"HOME"]));
    let r = shared(&mut region);
    let frame = |tag| ethernet(OWN, 60, tag);
    for tag in 0..20 { assert!(r.send(&frame(tag), 0, 0)); }
    // A turn takes a bounded number of them.
    assert_eq!(ring::send(&r, &mut s, 300, &mut radio), ring::Sent { sent: ring::SEND_FRAMES, ..Default::default() });
    // Busy at the ninth: it is held, and nothing overtakes it from the ring, not even once the radio takes frames again.
    radio.busy = 2;
    assert_eq!(ring::send(&r, &mut s, 301, &mut radio), ring::Sent { sent: 1, ..Default::default() });
    assert_eq!((s.holding(), radio.sent.len()), (1, ring::SEND_FRAMES));
    assert_eq!(ring::send(&r, &mut s, 301, &mut radio), ring::Sent::default());
    assert!(!s.flush(302, &mut radio));
    while r.sending() { ring::send(&r, &mut s, 303, &mut radio); }
    assert_eq!(radio.sent, (0..20).map(frame).collect::<Vec<_>>());
    // A radio that does not answer ends the turn at once.
    for tag in 0..3 { assert!(r.send(&frame(tag), 0, 0)); }
    radio.send_fault = Some(Fault::Gone);
    assert_eq!(ring::send(&r, &mut s, 304, &mut radio), ring::Sent { sent: 0, dropped: 1, gone: true });
    assert!(r.sending());
}

#[test]
fn a_ring_written_with_nonsense_sends_nothing_but_the_stations_own_frames() {
    let (mut radio, mut region) = (Fake::default(), region());
    let mut s = joined(&mut radio, &mut keys(&[b"HOME"]));
    let r = shared(&mut region);
    // Another's address, a checksum asked for, and lengths no frame has.
    assert!(r.send(&ethernet([9; 6], 60, 1), 0, 0) && r.send(&ethernet(OWN, 60, 2), 34, 16));
    for _ in 0..3 { assert!(r.send(&ethernet(OWN, 60, 3), 0, 0)); }
    for (slot, len) in [(2, 0u16), (3, 13), (4, u16::MAX)] { region.0[4096 + slot * netring::SLOT..][..2].copy_from_slice(&len.to_le_bytes()); }
    assert_eq!(ring::send(&r, &mut s, 300, &mut radio), ring::Sent { sent: 0, dropped: 5, gone: false });
    assert!(radio.sent.is_empty());
    // Every byte of it at random, the counters too: a turn stays bounded, and what goes out has the station's address and a frame's length.
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    for round in 0..200u64 {
        for bytes in region.0.chunks_exact_mut(8) { bytes.copy_from_slice(&random().to_le_bytes()); }
        // Half of the rounds with a head the ring takes, and some slots with a length and an address it takes.
        if round % 2 == 0 { let tail = random() as u32; region.0[64..68].copy_from_slice(&tail.to_le_bytes()); region.0[..4].copy_from_slice(&tail.wrapping_add(1 + random() as u32 % 32).to_le_bytes()); }
        for slot in 0..netring::SLOTS { if random() % 2 == 0 {
            let at = 4096 + slot * netring::SLOT;
            region.0[at..at + 2].copy_from_slice(&(random() as u16 % 1600).to_le_bytes());
            region.0[at + 2..at + 6].fill(0);
            region.0[at + 14..at + 20].copy_from_slice(&OWN);
        } }
        radio.sent.clear();
        let turn = ring::send(&r, &mut s, 400 + round, &mut radio);
        assert!(turn.sent + turn.dropped <= ring::SEND_FRAMES && radio.sent.len() == turn.sent);
        assert!(radio.sent.iter().all(|f| (14..=1514).contains(&f.len()) && f[6..12] == OWN));
        assert!(ring::forget(&r) <= netring::SLOTS);
    }
    assert!(s.state() == State::Joined && s.holding() == 0);
}

#[test]
fn frames_left_in_the_ring_do_not_go_to_the_next_network() {
    let (mut radio, mut region) = (Fake::default(), region());
    let mut s = joined(&mut radio, &mut keys(&[b"HOME"]));
    let r = shared(&mut region);
    for tag in 0..netring::SLOTS as u8 { assert!(r.send(&ethernet(OWN, 60, tag), 0, 0)); }
    s.leave(&mut radio);
    assert_eq!(ring::send(&r, &mut s, 300, &mut radio), ring::Sent { sent: 0, dropped: netring::SLOTS, gone: false });
    assert!(!r.sending() && radio.sent.is_empty());
}

#[test]
fn received_frames_reach_the_ring_in_order_and_wait_for_room() {
    let mut region = region();
    let r = shared(&mut region);
    let mut queue = ring::Queue::<40>::new();
    let frame = |tag| ethernet(OWN, 60 + tag as usize, tag);
    for tag in 0..40 { assert!(queue.push(&frame(tag))); }
    assert!(!queue.push(&frame(40)));
    assert_eq!((queue.deliver(&r), queue.count()), (netring::SLOTS, 40 - netring::SLOTS));
    let mut out = [0u8; 1514];
    for tag in 0..40 {
        if tag == 5 { assert_eq!(queue.deliver(&r), 5); }
        if tag == 20 { assert_eq!(queue.deliver(&r), 3); }
        let got = r.receive(&mut out).unwrap();
        assert_eq!(&out[..got.len], &frame(tag)[..]);
    }
    assert!(queue.count() == 0 && r.receive(&mut out).is_none());
}
