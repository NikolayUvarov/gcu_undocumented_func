//! Host tests of the 802.11 station (550-NET-0017) against a simulated access point on one channel: a scan, joining
//! an open and a WPA2-PSK network (the access point's handshake from `wpa::authenticator`), data both ways under CCMP,
//! what makes the station refuse, fail or join again, a radio without OFDM on 2.4 GHz (550-NET-0028), a country's
//! rules: where the station probes, listens and joins, and what a change of country leaves behind (550-NET-0035), and
//! the access point a key joins: WPA2 alone, never an open one of the same name (801-NET-0084), and on 5 GHz: its access
//! point first, and a rejoin on a listen-only channel that waits for the network's beacon (550-NET-0090), and the
//! goodbye to an access point left, on its channel before the tune to another (550-NET-0102).
use dot11::frame::{self, Mac, BROADCAST, ETHERTYPE_EAPOL, FROM_DS, PROTECTED, SNAP, TO_DS, TYPE_DATA};
use dot11::scan::{self, Names, Security, NAMES};
use dot11::country::{self, Rule, Standing};
use dot11::station::{Allowed, Out, Reason, Secret, State, Station, BEACON_WAIT_MS, ETHERNET_MAX, FRAME_MAX, HANDSHAKE_MS, REJOIN_MS, SILENCE_MS};
use dot11::Error;
use wpa::authenticator::{Authenticator, FRAME_MAX as EAPOL_MAX};
use wpa::ccmp;
use wpa::eapol::Gtk;
use wpa::handshake::Pairwise;
use wpa::keys;

const OWN: Mac = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];
const BSSID: Mac = [0x02, 0xAA, 0xAA, 0xAA, 0xAA, 0x01];
const CHANNELS: [u8; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
const SSID: &[u8] = b"MIND-TEST";
const PASSPHRASE: &[u8] = b"correct horse battery";

/// A simulated access point: beacons, Open System authentication, association, the authenticator's handshake, data.
struct Ap {
    channel: u8,
    rsne: Option<Vec<u8>>,
    pmk: [u8; 32],
    authenticator: Option<Authenticator>,
    gtk: Gtk,
    tk: Option<[u8; 16]>,
    pn: u64,
    group_pn: u64,
    sequence: u16,
    silent: bool,
    refuse: bool,
    /// A hidden network: beacons with no name, an answer to a probe request that names it alone (550-NET-0125).
    hidden: bool,
    /// What the station sent through the access point (decrypted Ethernet type and payload).
    received: Vec<(u16, Vec<u8>)>,
    confirmed: bool,
    /// The EAPOL-Key frame the access point waits for, and an RSN element message 3 carries instead of the beacon's.
    expect: Expect,
    handshake_rsne: Option<Vec<u8>>,
    /// The rates an association request offered; the status and rate elements of the association response.
    offered: Vec<u8>,
    status: u8,
    rates: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Expect { Nothing, Message2, Message4, Group2 }

impl Ap {
    fn new(rsne: Option<Vec<u8>>) -> Self {
        Ap { channel: 6, rsne, pmk: keys::pmk(PASSPHRASE, SSID).unwrap(), authenticator: None, gtk: Gtk { id: 1, key: [0x77; 16] },
             // The GTK's RSC in message 3 is 5: the last group PN the access point used.
             tk: None, pn: 0, group_pn: 5, sequence: 0, silent: false, refuse: false, hidden: false, received: Vec::new(), confirmed: false,
             expect: Expect::Nothing, handshake_rsne: None, offered: Vec::new(), status: 0,
             rates: vec![1, 4, 0x82, 0x84, 0x0C, 0x18, 50, 2, 0x30, 0x6C] }
    }

    fn header(&mut self, subtype: u8, to: &Mac) -> Vec<u8> {
        self.sequence += 1;
        let mut f = vec![subtype << 4, 0, 0, 0];
        f.extend_from_slice(to);
        f.extend_from_slice(&BSSID);
        f.extend_from_slice(&BSSID);
        f.extend_from_slice(&(self.sequence << 4).to_le_bytes());
        f
    }

    fn announcement(&mut self, subtype: u8, to: &Mac) -> Vec<u8> {
        let mut f = self.header(subtype, to);
        f.extend_from_slice(&[0; 8]);
        f.extend_from_slice(&100u16.to_le_bytes());
        let privacy = if self.rsne.is_some() { frame::CAPABILITY_PRIVACY } else { 0 };
        f.extend_from_slice(&(frame::CAPABILITY_ESS | privacy | frame::CAPABILITY_SHORT_SLOT).to_le_bytes());
        let name: &[u8] = if self.hidden && subtype == frame::BEACON { b"" } else { SSID };
        f.extend_from_slice(&[0, name.len() as u8]);
        f.extend_from_slice(name);
        f.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8B, 0x96, 0x0C, 0x12, 0x18, 0x24, 3, 1, self.channel]);
        if let Some(rsne) = &self.rsne { f.extend_from_slice(rsne); }
        f.extend_from_slice(&[50, 4, 0x30, 0x48, 0x60, 0x6C]);
        f
    }

    fn beacon(&mut self) -> Vec<u8> { self.announcement(frame::BEACON, &BROADCAST) }

    fn data(&mut self, to: &Mac, source: &Mac, ethertype: u16, payload: &[u8], protect: bool) -> Vec<u8> {
        self.sequence += 1;
        let mut f = vec![TYPE_DATA << 2, FROM_DS, 0, 0];
        f.extend_from_slice(to);
        f.extend_from_slice(&BSSID);
        f.extend_from_slice(source);
        f.extend_from_slice(&(self.sequence << 4).to_le_bytes());
        f.extend_from_slice(&SNAP);
        f.extend_from_slice(&ethertype.to_be_bytes());
        f.extend_from_slice(payload);
        if !protect { return f; }
        let mut out = vec![0u8; f.len() + 16];
        let len = if frame::group(to) {
            self.group_pn += 1;
            ccmp::encrypt(&self.gtk.key, self.gtk.id, self.group_pn, &f, &mut out).unwrap()
        } else {
            self.pn += 1;
            ccmp::encrypt(&self.tk.unwrap(), 0, self.pn, &f, &mut out).unwrap()
        };
        out.truncate(len);
        out
    }

    fn eapol(&mut self, frame: &[u8]) -> Vec<u8> {
        let protect = self.tk.is_some();
        self.data(&OWN, &BSSID, ETHERTYPE_EAPOL, frame, protect)
    }

    /// The frames the access point answers a station's frame with.
    fn answer(&mut self, f: &[u8]) -> Vec<Vec<u8>> {
        if self.silent { return Vec::new(); }
        let h = frame::header(f).unwrap();
        if h.kind == frame::TYPE_MANAGEMENT {
            let body = &f[h.len..];
            return match h.subtype {
                frame::PROBE_REQUEST if self.hidden && frame::Elements::find(body, frame::SSID) != Some(SSID) => Vec::new(),
                frame::PROBE_REQUEST => vec![self.announcement(frame::PROBE_RESPONSE, &h.a2)],
                frame::AUTHENTICATION if h.a1 == BSSID => {
                    let mut r = self.header(frame::AUTHENTICATION, &h.a2);
                    r.extend_from_slice(&[0, 0, 2, 0, self.refuse as u8, 0]);
                    vec![r]
                }
                frame::ASSOCIATION_REQUEST if h.a1 == BSSID => {
                    let elements = &body[4..];
                    assert_eq!(frame::Elements::find(elements, frame::SSID), Some(SSID));
                    assert_eq!(frame::Elements::find_whole(elements, frame::RSN).map(|r| r.to_vec()),
                               self.rsne.as_ref().map(|_| scan::own_rsne().to_vec()));
                    self.offered = frame::Elements::new(elements).filter(|(id, _)| *id == frame::RATES || *id == frame::EXTENDED_RATES)
                        .flat_map(|(_, rates)| rates.iter().copied()).collect();
                    let mut r = self.header(frame::ASSOCIATION_RESPONSE, &h.a2);
                    r.extend_from_slice(&[0x01, 0x04, self.status, 0, 0x01, 0xC0]);
                    r.extend_from_slice(&self.rates);
                    if self.status != 0 { return vec![r]; }
                    let mut frames = vec![r];
                    if let Some(rsne) = self.handshake_rsne.clone().or(self.rsne.clone()) {
                        let mut a = Authenticator::new(self.pmk, BSSID, OWN, &rsne, [0xA5; 32]).unwrap();
                        self.expect = Expect::Message2;
                        let mut m = [0u8; EAPOL_MAX];
                        let len = a.message_1(&mut m).unwrap();
                        self.authenticator = Some(a);
                        frames.push(self.eapol(&m[..len]));
                    }
                    frames
                }
                frame::DEAUTHENTICATION => { self.tk = None; self.confirmed = false; self.expect = Expect::Nothing; Vec::new() }
                _ => Vec::new(),
            };
        }
        // A data frame to the distribution system.
        assert_eq!(h.flags & (TO_DS | FROM_DS), TO_DS);
        assert_eq!(h.a1, BSSID);
        let mut plain = vec![0u8; f.len()];
        let body = if h.flags & PROTECTED != 0 {
            let (len, _) = ccmp::decrypt(&self.tk.expect("a protected frame before the keys"), f, &mut plain).unwrap();
            plain[24..len].to_vec()
        } else {
            f[24..].to_vec()
        };
        assert_eq!(body[..6], SNAP);
        let ethertype = u16::from_be_bytes([body[6], body[7]]);
        let payload = body[8..].to_vec();
        if ethertype != ETHERTYPE_EAPOL {
            self.received.push((ethertype, payload));
            return Vec::new();
        }
        let a = self.authenticator.as_mut().unwrap();
        let mut m = [0u8; EAPOL_MAX];
        match self.expect {
            Expect::Message2 => {
                // A wrong passphrase: the MIC fails and nothing is answered.
                if a.message_2(&payload).is_err() { return Vec::new(); }
                let len = a.message_3(&self.gtk, [5, 0, 0, 0, 0, 0, 0, 0], &mut m).unwrap();
                self.expect = Expect::Message4;
                let reply = m[..len].to_vec();
                vec![self.eapol(&reply)]
            }
            Expect::Message4 | Expect::Group2 => {
                a.confirmation(&payload).expect("message 4 or group message 2");
                if self.expect == Expect::Message4 { self.confirmed = true; self.tk = Some(a.ptk().unwrap().tk); }
                self.expect = Expect::Nothing;
                Vec::new()
            }
            Expect::Nothing => panic!("an EAPOL-Key frame nobody asked for"),
        }
    }
}

/// A key service that keeps a network's PMK and answers each handshake's keys (550-NET-0024), or none.
struct Service { pmk: [u8; 32], asked: usize, refuse: bool }

impl Pairwise for Service {
    fn ptk(&mut self, ap: &[u8; 6], own: &[u8; 6], anonce: &[u8; 32], snonce: &[u8; 32]) -> Option<keys::Ptk> {
        self.asked += 1;
        (!self.refuse).then(|| keys::ptk(&self.pmk, ap, own, anonce, snonce))
    }
}

/// The station, the access point and the air between them, with the station's clock and its key service; `on` is the
/// channel each frame of `sent` went out on.
struct Air { station: Station, ap: Ap, now: u64, channel: u8, tx: Vec<u8>, rx: Vec<u8>, delivered: Vec<Vec<u8>>, sent: Vec<(Vec<u8>, u8)>, on: Vec<u8>, service: Service }

impl Air {
    fn new(ap: Ap) -> Self { Air::with(ap, true) }
    /// The air with a station whose radio has OFDM on 2.4 GHz or not.
    fn with(ap: Ap, ofdm: bool) -> Self {
        Air { station: Station::new(OWN, &CHANNELS, ofdm), ap, now: 1000, channel: 0, tx: vec![0; FRAME_MAX], rx: vec![0; ETHERNET_MAX],
              delivered: Vec::new(), sent: Vec::new(), on: Vec::new(), service: Service { pmk: keys::pmk(PASSPHRASE, SSID).unwrap(), asked: 0, refuse: false } }
    }
    fn apply(&mut self, out: Out) {
        // In the radio's order: the goodbye on the channel it is on, the tune, then the frame.
        if let Some(leave) = out.leave { self.air(leave.frame.to_vec(), leave.rate); }
        if let Some(channel) = out.channel { self.channel = channel; }
        if let Some(len) = out.deliver { self.delivered.push(self.rx[..len].to_vec()); }
        if let Some((len, rate)) = out.send { self.air(self.tx[..len].to_vec(), rate); }
    }
    fn air(&mut self, f: Vec<u8>, rate: u8) {
        self.sent.push((f.clone(), rate));
        self.on.push(self.channel);
        if self.channel == self.ap.channel { for reply in self.ap.answer(&f) { let _ = self.hear(&reply); } }
    }
    fn hear(&mut self, f: &[u8]) -> Result<(), Error> {
        let mut out = Out::default();
        let result = self.station.receive(f, self.channel, 48, self.now, &[0x42; 32], &mut self.service, &mut out, &mut self.tx, &mut self.rx);
        self.apply(out);
        result
    }
    fn run(&mut self, call: impl FnOnce(&mut Station, u64, &mut Out, &mut [u8]) -> Result<(), Error>) -> Result<(), Error> {
        let mut out = Out::default();
        let result = call(&mut self.station, self.now, &mut out, &mut self.tx);
        self.apply(out);
        result
    }
    fn wait(&mut self, ms: u64) {
        for _ in 0..ms / 10 {
            self.now += 10;
            let now = self.now;
            self.run(|s, _, out, tx| s.tick(now, out, tx)).unwrap();
        }
    }
    fn scan(&mut self) {
        self.run(|s, now, out, tx| s.scan(now, out, tx)).unwrap();
        self.wait(2500);
        assert_eq!(self.station.state(), State::Off);
    }
}

fn wpa2() -> Ap { Ap::new(Some(scan::own_rsne().to_vec())) }

fn joined() -> Air {
    let mut air = Air::new(wpa2());
    air.scan();
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
    air
}

#[test]
fn scan_finds_the_network_and_probes_only_where_allowed() {
    let mut air = Air::new(wpa2());
    air.scan();
    let found: Vec<_> = air.station.networks().iter().collect();
    assert_eq!(found.len(), 1);
    let bss = found[0];
    assert_eq!((bss.ssid(), bss.bssid, bss.channel, bss.weakness, bss.security), (SSID, BSSID, 6, 48, Security::Wpa2));
    // Probe requests on channels 1 to 11 only, at 1 Mb/s; 12 and 13 are listened to.
    assert_eq!(air.sent.len(), 11);
    assert!(air.sent.iter().all(|(f, rate)| f[0] == frame::PROBE_REQUEST << 4 && *rate == 2));
    // A second scan while one runs is refused.
    air.run(|s, now, out, tx| s.scan(now, out, tx)).unwrap();
    assert_eq!(air.run(|s, now, out, tx| s.scan(now, out, tx)), Err(Error::Busy));
}

fn named(names: &[&[u8]]) -> Names {
    let mut list = Names::default();
    for name in names { list.add(name); }
    list
}

// The probe requests the station sent, each with its channel and the name it asks for.
fn probes(air: &Air) -> Vec<(u8, Vec<u8>)> {
    air.sent.iter().zip(&air.on).map(|((f, _), &on)| {
        let h = frame::header(f).unwrap();
        (on, frame::Elements::find(&f[h.len..], frame::SSID).unwrap().to_vec())
    }).collect()
}

#[test]
fn a_scan_for_names_asks_for_each_where_the_station_may_send() {
    let mut air = Air::new(wpa2());
    air.run(|s, now, out, tx| s.scan_for(named(&[b"HOME", b"WORK"]), now, out, tx)).unwrap();
    air.wait(3000);
    assert_eq!(air.station.state(), State::Off);
    let asked = probes(&air);
    // On 1 to 11 any network, then each name; on 12 and 13 nothing.
    let each: Vec<(u8, Vec<u8>)> = (1..=11).flat_map(|c| [&b""[..], b"HOME", b"WORK"].map(|n| (c, n.to_vec()))).collect();
    assert_eq!(asked, each);
    // The names are this scan's alone.
    air.sent.clear(); air.on.clear();
    air.scan();
    assert!(probes(&air).iter().all(|(_, name)| name.is_empty()));
    // No name twice, none empty or too long, NAMES at most.
    let mut list = Names::default();
    assert!(!list.add(b"") && !list.add(&[b'x'; 33]) && list.add(&[b'x'; 32]) && !list.add(&[b'x'; 32]) && list.len() == 1);
    assert!(list.add(b"a") && list.add(b"b") && !list.add(b"c") && list.len() == NAMES);
}

#[test]
fn a_hidden_network_is_joined_after_a_scan_for_its_name_and_keeps_it() {
    let mut air = Air::new(wpa2());
    air.ap.hidden = true;
    // A plain scan hears its beacon and no name: nothing to join.
    air.run(|s, now, out, tx| s.scan(now, out, tx)).unwrap();
    while air.channel != air.ap.channel { air.wait(10); }
    let beacon = air.ap.beacon();
    air.hear(&beacon).unwrap();
    air.wait(2500);
    assert_eq!(air.station.networks().iter().map(|b| b.ssid().to_vec()).collect::<Vec<_>>(), [b"".to_vec()]);
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)), Err(Error::NotFound));
    // Asked for by name it answers, and its next beacon does not take the name back.
    air.run(|s, now, out, tx| s.scan_for(named(&[SSID]), now, out, tx)).unwrap();
    while air.channel != air.ap.channel { air.wait(10); }
    air.wait(20);
    let beacon = air.ap.beacon();
    air.hear(&beacon).unwrap();
    air.wait(2500);
    assert_eq!(air.station.networks().iter().map(|b| b.ssid().to_vec()).collect::<Vec<_>>(), [SSID.to_vec()]);
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
}

#[test]
fn joins_a_wpa2_network_and_carries_data_both_ways() {
    let mut air = joined();
    assert!(air.ap.confirmed);
    // From the station: an Ethernet frame goes out under CCMP and arrives whole.
    let mut ethernet = vec![0x02, 0xAA, 0xAA, 0xAA, 0xAA, 0x01];
    ethernet.extend_from_slice(&OWN);
    ethernet.extend_from_slice(&[0x08, 0x06]);
    ethernet.extend_from_slice(b"an ARP request, say");
    air.run(|s, _, out, tx| s.send(&ethernet, out, tx)).unwrap();
    let (last, rate) = air.sent.last().unwrap();
    assert!(last[1] & PROTECTED != 0 && *rate == 48); // 24 Mb/s to start
    // The station offered 802.11b's and 802.11g's rates, DSSS and CCK basic.
    assert_eq!(air.ap.offered, [0x82, 0x84, 0x8B, 0x96, 0x0C, 0x12, 0x18, 0x24, 0x30, 0x48, 0x60, 0x6C]);
    assert_eq!(air.ap.received, vec![(0x0806, b"an ARP request, say".to_vec())]);
    // A frame claiming another source is not sent (no bridging).
    let mut other = ethernet.clone();
    other[11] = 9;
    assert_eq!(air.run(|s, _, out, tx| s.send(&other, out, tx)), Err(Error::Invalid));

    // To the station: unicast under the TK, then broadcast under the GTK, each delivered as Ethernet.
    let source = [0x02, 0x33, 0, 0, 0, 7];
    let unicast = air.ap.data(&OWN, &source, 0x0800, b"an IPv4 packet", true);
    air.hear(&unicast).unwrap();
    let mut expected = OWN.to_vec();
    expected.extend_from_slice(&source);
    expected.extend_from_slice(&[0x08, 0x00]);
    expected.extend_from_slice(b"an IPv4 packet");
    assert_eq!(air.delivered, vec![expected]);
    let broadcast = air.ap.data(&BROADCAST, &source, 0x0806, b"who has", true);
    air.hear(&broadcast).unwrap();
    assert_eq!(air.delivered.len(), 2);
    assert_eq!(air.delivered[1][..6], BROADCAST);

    // A replayed frame, a changed one, one in the clear, and the station's own broadcast coming back are dropped.
    assert_eq!(air.hear(&unicast), Err(Error::Replay));
    let mut changed = air.ap.data(&OWN, &source, 0x0800, b"another", true);
    let at = changed.len() - 12;
    changed[at] ^= 1;
    assert_eq!(air.hear(&changed), Err(Error::Integrity));
    let clear = air.ap.data(&OWN, &source, 0x0800, b"in the clear", false);
    air.hear(&clear).unwrap();
    let echo = air.ap.data(&BROADCAST, &OWN, 0x0806, b"mine", true);
    air.hear(&echo).unwrap();
    assert_eq!(air.delivered.len(), 2);
}

#[test]
fn group_rekey_and_rate_control() {
    let mut air = joined();
    // A new GTK through the group key handshake; frames under it are delivered.
    let new = Gtk { id: 2, key: [0x88; 16] };
    let mut m = [0u8; EAPOL_MAX];
    let len = air.ap.authenticator.as_mut().unwrap().group(&new, [0; 8], &mut m).unwrap();
    air.ap.expect = Expect::Group2;
    let reply = m[..len].to_vec();
    let message = air.ap.eapol(&reply);
    air.hear(&message).unwrap();
    air.ap.gtk = new;
    air.ap.group_pn = 0;
    let broadcast = air.ap.data(&BROADCAST, &BSSID, 0x0806, b"after the rekey", true);
    air.hear(&broadcast).unwrap();
    assert_eq!(air.delivered.len(), 1);

    // Rate control (550-NET-0091): it starts at 24 Mb/s; a frame no try delivered steps it down at once; frames that
    // each go at their first try climb, through the samples, to the fastest rate both support.
    assert_eq!(air.station.data_rate(), 48);
    sent(&mut air, |_| (false, 15));
    assert_eq!(air.station.data_rate(), 24); // the next rate both support: 12 Mb/s
    for _ in 0..300 { sent(&mut air, |_| (true, 1)); }
    assert_eq!(air.station.data_rate(), 108);
}

// One unicast data frame through the station, and what became of it at the rate it went at: acknowledged or not, and
// after how many tries. The rate it went at.
fn sent(air: &mut Air, outcome: impl FnOnce(u8) -> (bool, u8)) -> u8 {
    let mut ethernet = BSSID.to_vec();
    ethernet.extend_from_slice(&OWN);
    ethernet.extend_from_slice(&[0x08, 0x00]);
    ethernet.extend_from_slice(b"a data frame");
    air.run(|s, _, out, tx| s.send(&ethernet, out, tx)).unwrap();
    let rate = air.sent.last().unwrap().1;
    let (acked, attempts) = outcome(rate);
    air.station.sent(acked, attempts);
    rate
}

#[test]
fn rate_control_takes_the_least_airtime_not_the_fastest_rate() {
    // The Ryzen's 2.4 GHz channel (213-DRV-0032, 2026-11-21): a try succeeds 70 % of the time at 54 Mb/s, 84 % at 24,
    // 87 % at 12. The radio tries each frame up to 15 times, so nearly every frame is acknowledged in the end.
    let mut ap = wpa2();
    ap.rates = vec![1, 8, 0x82, 0x84, 0x8B, 0x96, 0x0C, 0x12, 0x18, 0x24, 50, 4, 0x30, 0x48, 0x60, 0x6C];
    let mut air = Air::new(ap);
    air.scan();
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
    let success = |rate: u8| match rate { 108 => 700, 96 => 750, 72 => 800, 48 => 840, 36 => 850, 24 => 860, _ => 870 };
    let mut x: u64 = 0x5EED;
    let mut at = std::collections::BTreeMap::new();
    for n in 0..4000 {
        let rate = sent(&mut air, |rate| {
            for attempt in 1..=15u8 {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                if (x >> 33) % 1000 < success(rate) { return (true, attempt); }
            }
            (false, 15)
        });
        if n >= 2000 { *at.entry(rate).or_insert(0) += 1; }
    }
    // 36 and 48 Mb/s take the least airtime per delivered frame there; 54 Mb/s, the old choice, more.
    let (good, fastest) = (at.get(&72).unwrap_or(&0) + at.get(&96).unwrap_or(&0), *at.get(&108).unwrap_or(&0));
    assert!(good >= 1400 && fastest <= 400, "{at:?}");
    assert!(dot11::station::airtime_us(96, 192) < dot11::station::airtime_us(108, 179));
}

#[test]
fn a_radio_without_ofdm_joins_as_an_802_11b_station() {
    let mut ap = wpa2();
    ap.rates = vec![1, 8, 0x82, 0x84, 0x8B, 0x96, 0x0C, 0x12, 0x18, 0x24, 50, 4, 0x30, 0x48, 0x60, 0x6C];
    let mut air = Air::with(ap, false);
    air.scan();
    // Probe requests offer 1, 2, 5.5 and 11 Mb/s alone.
    for (f, _) in &air.sent {
        assert_eq!(frame::Elements::find(&f[24..], frame::RATES), Some(&[0x82, 0x84, 0x8B, 0x96][..]));
        assert_eq!(frame::Elements::find(&f[24..], frame::EXTENDED_RATES), None);
    }
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
    assert_eq!(air.ap.offered, [0x82, 0x84, 0x8B, 0x96]);
    // The association request claims no short slot time, which is 802.11g's.
    let request = air.sent.iter().find(|(f, _)| f[0] == frame::ASSOCIATION_REQUEST << 4).unwrap();
    assert_eq!(u16::from_le_bytes([request.0[24], request.0[25]]) & frame::CAPABILITY_SHORT_SLOT, 0);
    // Data goes at 11 Mb/s, steps down to 5.5 and back, and never reaches an OFDM rate.
    assert_eq!(air.station.data_rate(), 22);
    sent(&mut air, |_| (false, 15));
    assert_eq!(air.station.data_rate(), 11);
    for _ in 0..300 { sent(&mut air, |_| (true, 1)); }
    assert_eq!(air.station.data_rate(), 22);
    let mut ethernet = BSSID.to_vec();
    ethernet.extend_from_slice(&OWN);
    ethernet.extend_from_slice(&[0x08, 0x00]);
    ethernet.extend_from_slice(b"at 11 Mb/s");
    air.run(|s, _, out, tx| s.send(&ethernet, out, tx)).unwrap();
    assert!(air.sent.iter().all(|(_, rate)| *rate <= 22));
    assert_eq!(air.ap.received.last().map(|(t, p)| (*t, p.as_slice())), Some((0x0800, &b"at 11 Mb/s"[..])));
}

#[test]
fn an_access_point_that_wants_ofdm_refuses_an_802_11b_station() {
    let mut ap = wpa2();
    ap.status = frame::STATUS_BASIC_RATES as u8;
    let mut air = Air::with(ap, false);
    air.scan();
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::Unsupported));
}

#[test]
fn an_unconfirmed_replacement_never_changes_the_service_and_its_pmk_is_wiped() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WIPES: AtomicUsize = AtomicUsize::new(0);
    for reason in ["wrong", "leave", "replace", "timeout", "radio silence", "withdraw", "restart"] {
        let mut air = Air::new(wpa2());
        air.scan();
        let original = air.service.pmk;
        air.station.wipe_with(|bytes| {
            assert_eq!(bytes, &[0x87; 32]);
            bytes.fill(0);
            WIPES.fetch_add(1, Ordering::Relaxed);
        });
        WIPES.store(0, Ordering::Relaxed);
        let wrong = Some(Secret::Pmk([0x87; 32]));
        if reason == "wrong" {
            air.run(|s, now, out, tx| s.join(SSID, wrong, now, out, tx)).unwrap();
        } else {
            air.station.join(SSID, wrong, air.now, &mut Out::default(), &mut air.tx).unwrap();
        }
        assert_eq!(air.station.state(), State::Joining);
        assert!(!air.station.both_keys());
        assert_eq!(WIPES.load(Ordering::Relaxed), 0);
        match reason {
            "wrong" => {
                air.wait(HANDSHAKE_MS + 20);
                assert_eq!(air.station.reason(), Reason::WrongPassphrase);
            }
            "leave" => air.station.leave(&mut Out::default()),
            "replace" => air.station.join(SSID, Some(Secret::Kept), air.now, &mut Out::default(), &mut air.tx).unwrap(),
            "timeout" => {
                for _ in 0..10 {
                    air.now += 1000;
                    air.station.tick(air.now, &mut Out::default(), &mut air.tx).unwrap();
                }
                assert_eq!(air.station.reason(), Reason::NoAnswer);
            }
            "radio silence" => air.station.radio_lost(),
            "withdraw" => {
                assert_eq!(air.station.gone(), Some(State::Joining));
                air.station.radio_lost();
                assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::Lost));
                assert_eq!(air.station.gone(), None);
            }
            _ => air.station = Station::new(OWN, &CHANNELS, true),
        }
        assert_eq!(WIPES.load(Ordering::Relaxed), 1, "{reason}");
        assert_eq!(air.service.asked, 0);
        assert_eq!(air.service.pmk, original);
    }
}

#[test]
fn a_confirmed_pmk_is_replaced_by_the_service_or_lives_only_until_link_loss() {
    for accepted in [true, false] {
        let mut air = joined();
        assert!(air.station.both_keys());
        assert_eq!(air.service.asked, 0);
        air.station.remembered(accepted);
        assert_eq!(air.station.state(), State::Joined);
        let mut deauth = air.ap.header(frame::DEAUTHENTICATION, &OWN);
        deauth.extend_from_slice(&[7, 0]);
        air.ap.tk = None;
        air.ap.confirmed = false;
        air.hear(&deauth).unwrap();
        air.wait(REJOIN_MS + 20);
        assert_eq!(air.service.asked, usize::from(accepted));
        assert_eq!(air.station.state(), if accepted { State::Joined } else { State::Failed });
    }
}

#[test]
fn a_wrong_passphrase_fails_the_handshake() {
    let mut air = Air::new(wpa2());
    air.scan();
    let wrong = keys::pmk(b"incorrect horse", SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, wrong, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joining);
    air.wait(HANDSHAKE_MS + 20);
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::WrongPassphrase));
    // It left with a deauthentication.
    assert_eq!(air.sent.last().unwrap().0[0], frame::DEAUTHENTICATION << 4);
    // Without a key a WPA2 network is not tried.
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, None, now, out, tx)), Err(Error::Invalid));
}

#[test]
fn silence_refusal_and_a_downgrade_fail_the_join() {
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    let mut air = Air::new(wpa2());
    air.scan();
    air.ap.silent = true;
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    air.wait(1000);
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::NoAnswer));
    assert_eq!(air.sent.iter().filter(|(f, _)| f[0] == frame::AUTHENTICATION << 4).count(), 3);

    air.ap.silent = false;
    air.ap.refuse = true;
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::Refused));

    // The beacon says CCMP; message 3 carries a TKIP element: the station leaves.
    let mut air = Air::new(wpa2());
    let mut weaker = scan::own_rsne().to_vec();
    weaker[13] = 2;
    air.ap.handshake_rsne = Some(weaker);
    air.scan();
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::Refused));
    assert_eq!(air.sent.last().unwrap().0[0], frame::DEAUTHENTICATION << 4);
    assert!(!air.ap.confirmed);
}

// An open access point's beacon named as the WPA2 network, from another BSSID and stronger than it (801-NET-0084).
const TWIN: Mac = [0x02, 0xBB, 0xBB, 0xBB, 0xBB, 0x02];
fn hear_open_twin(air: &mut Air) {
    let mut f = Ap::new(None).beacon();
    f[10..16].copy_from_slice(&TWIN);
    f[16..22].copy_from_slice(&TWIN);
    let mut out = Out::default();
    air.station.receive(&f, 6, 30, air.now, &[0x42; 32], &mut air.service, &mut out, &mut air.tx, &mut air.rx).unwrap();
    air.apply(out);
}

#[test]
fn a_key_joins_only_a_wpa2_access_point_and_no_key_only_an_open_one() {
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    // The open twin is the strongest of the name, yet a key, held or kept, joins the WPA2 one.
    for secret in [pmk, Some(Secret::Kept)] {
        let mut air = Air::new(wpa2());
        air.scan();
        hear_open_twin(&mut air);
        assert_eq!(air.station.networks().best(SSID).unwrap().bssid, TWIN);
        air.run(|s, now, out, tx| s.join(SSID, secret, now, out, tx)).unwrap();
        assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
        assert_eq!(air.station.network().unwrap().bssid, BSSID);
        assert!(air.ap.confirmed);
    }
    // No key: the open one alone, never the WPA2 one.
    let mut air = Air::new(wpa2());
    air.scan();
    hear_open_twin(&mut air);
    air.run(|s, now, out, tx| s.join(SSID, None, now, out, tx)).unwrap();
    assert_eq!((air.station.state(), air.station.network().map(|b| (b.bssid, b.security))), (State::Joining, Some((TWIN, Security::Open))));
    // A key and only an open access point of the name: nothing to join, nothing sent to it.
    let mut air = Air::new(Ap::new(None));
    air.scan();
    let sent = air.sent.len();
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)), Err(Error::Unsupported));
    assert_eq!((air.station.state(), air.station.reason(), air.sent.len()), (State::Failed, Reason::Unsupported, sent));
    // No key and only a WPA2 one: refused as before, the station as it was.
    let mut air = Air::new(wpa2());
    air.scan();
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, None, now, out, tx)), Err(Error::Invalid));
    assert_eq!(air.station.state(), State::Off);
}

#[test]
fn an_open_network_passes_frames_in_the_clear() {
    let mut air = Air::new(Ap::new(None));
    air.scan();
    assert_eq!(air.station.networks().iter().next().unwrap().security, Security::Open);
    air.run(|s, now, out, tx| s.join(SSID, None, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined);
    let f = air.ap.data(&OWN, &BSSID, 0x0800, b"open", false);
    air.hear(&f).unwrap();
    assert_eq!(air.delivered.len(), 1);
}

#[test]
fn a_lost_network_is_joined_again() {
    let mut air = joined();
    // A deauthentication from the access point.
    let mut deauth = air.ap.header(frame::DEAUTHENTICATION, &OWN);
    deauth.extend_from_slice(&[7, 0]);
    air.ap.tk = None;
    air.ap.confirmed = false;
    air.hear(&deauth).unwrap();
    assert_eq!((air.station.state(), air.station.reason()), (State::Joining, Reason::Lost));
    air.wait(REJOIN_MS + 20);
    assert_eq!(air.station.state(), State::Joined);
    assert!(air.ap.confirmed);
    // Silence for SILENCE_MS is a loss too; beacons keep the link.
    for _ in 0..3 { air.wait(SILENCE_MS / 2); let b = air.ap.beacon(); air.hear(&b).unwrap(); }
    assert_eq!(air.station.state(), State::Joined);
    air.wait(SILENCE_MS + 20);
    assert_eq!(air.station.reason(), Reason::Lost);
}

#[test]
fn a_kept_network_takes_its_keys_from_the_key_service() {
    let mut air = Air::new(wpa2());
    air.scan();
    air.run(|s, now, out, tx| s.join(SSID, Some(Secret::Kept), now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
    assert_eq!(air.service.asked, 1);
    // Data under the keys it was given.
    let echo = air.ap.data(&OWN, &BSSID, 0x0800, b"kept", true);
    air.hear(&echo).unwrap();
    assert_eq!(air.delivered.len(), 1);

    // A handshake frame in the clear once the keys are installed is a forgery: dropped, the service not asked.
    let mut m = [0u8; EAPOL_MAX];
    let len = Authenticator::new(air.ap.pmk, BSSID, OWN, &scan::own_rsne(), [0x5A; 32]).unwrap().message_1(&mut m).unwrap();
    let forged = air.ap.data(&OWN, &BSSID, ETHERTYPE_EAPOL, &m[..len], false);
    assert_eq!(air.hear(&forged), Err(Error::Unexpected));
    assert_eq!((air.station.state(), air.service.asked), (State::Joined, 1));

    // Joining again after a loss asks again; a service that gives no keys ends the join.
    let mut deauth = air.ap.header(frame::DEAUTHENTICATION, &OWN);
    deauth.extend_from_slice(&[7, 0]);
    air.ap.tk = None;
    air.ap.confirmed = false;
    air.hear(&deauth).unwrap();
    air.service.refuse = true;
    air.wait(REJOIN_MS + 20);
    assert_eq!((air.station.state(), air.station.reason(), air.service.asked), (State::Failed, Reason::Refused, 2));
    assert_eq!(air.sent.last().unwrap().0[0], frame::DEAUTHENTICATION << 4);
    assert!(!air.ap.confirmed);
}

#[test]
fn networks_it_does_not_join() {
    let mut air = Air::new(Ap::new(Some(vec![0x30, 20, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 8, 0x80, 0])));
    air.scan();
    assert_eq!(air.station.networks().iter().next().unwrap().security, Security::Wpa3);
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, None, now, out, tx)), Err(Error::Unsupported));
    assert_eq!(air.run(|s, now, out, tx| s.join(b"elsewhere", None, now, out, tx)), Err(Error::NotFound));
    assert_eq!(air.station.reason(), Reason::NotFound);
    // The security of a few elements.
    assert_eq!(scan::security(&[0x30, 20, 1, 0, 0x00, 0x0F, 0xAC, 2, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 2, 0, 0]), Security::Other);
    assert_eq!(scan::security(&[0x30, 20, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 1, 0, 0]), Security::Enterprise);
    assert_eq!(scan::security(&[0x30, 20, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 2, 0x40, 0]), Security::Other);
    assert_eq!(scan::security(&[0x30, 3, 1, 0, 0]), Security::Other);
}

#[test]
fn frames_are_read_carefully() {
    assert_eq!(frame::header(&[0x80, 0]), Err(Error::Malformed));
    assert_eq!(frame::header(&[0xD4, 0, 0, 0, 1, 2, 3, 4, 5, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), Err(Error::Malformed)); // control
    let mut qos = vec![0x88, 0x03];
    qos.extend_from_slice(&[0; 28]);
    assert_eq!(frame::header(&qos), Err(Error::Malformed)); // four addresses and QoS control need 32 bytes
    qos.extend_from_slice(&[5, 0]);
    let h = frame::header(&qos).unwrap();
    assert_eq!((h.len, h.tid, h.a4.is_some()), (32, Some(5), true));
    let elements = [0, 3, b'a', b'b', b'c', 1, 9, 1];
    assert_eq!(frame::Elements::new(&elements).count(), 1);
    assert_eq!(frame::Elements::find_whole(&elements, 1), None);
}

// The air's channels, each with what a country lets the station send there.
fn rules(allowed: impl Fn(u8) -> Allowed) -> Vec<(u8, Allowed)> { CHANNELS.iter().map(|&c| (c, allowed(c))).collect() }

fn restrict(air: &mut Air, channels: &[(u8, Allowed)]) {
    let mut out = Out::default();
    air.station.restrict(channels, &mut out);
    air.apply(out);
}

// The access point's beacon, heard on its channel.
fn beacon(air: &mut Air) {
    air.channel = air.ap.channel;
    let b = air.ap.beacon();
    air.hear(&b).unwrap();
}

#[test]
fn with_no_country_applied_the_station_probes_nowhere_and_joins_nothing() {
    let mut air = Air::new(wpa2());
    restrict(&mut air, &rules(|_| Allowed::Nothing));
    air.scan();
    assert!(air.sent.is_empty(), "no probe request without a country");
    // A beacon heard is listed, and still not joined.
    beacon(&mut air);
    assert_eq!(air.station.networks().iter().count(), 1);
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)), Err(Error::Unsupported));
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::Unsupported));
    assert!(air.sent.is_empty(), "nothing sent to the access point");
}

#[test]
fn a_country_lets_the_station_probe_where_it_may_and_join_where_it_listens() {
    let mut air = Air::new(wpa2());
    // Channel 6, the access point's, is NO-IR: listened to only; 13 is barred and not handed in.
    let channels: Vec<_> = rules(|c| if c == 6 { Allowed::Listen } else { Allowed::Send }).into_iter().filter(|&(c, _)| c != 13).collect();
    restrict(&mut air, &channels);
    air.scan();
    let probed: Vec<u8> = air.sent.iter().map(|(f, _)| f[0]).collect();
    assert_eq!(probed.len(), 11, "probe requests on the 11 channels it may send on, not 6");
    assert!(probed.iter().all(|&k| k == frame::PROBE_REQUEST << 4));
    assert_eq!(air.station.networks().iter().count(), 0, "the access point on 6 was not asked");
    // Heard there, it is joined: the station sends only to an access point it heard.
    beacon(&mut air);
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
}

#[test]
fn the_first_country_after_a_listening_scan_keeps_what_it_heard() {
    let mut air = Air::new(wpa2());
    // The first scan only listens: no probe request, and the access point's beacon heard.
    restrict(&mut air, &rules(|_| Allowed::Listen));
    air.scan();
    assert!(air.sent.is_empty(), "the first scan sends nothing");
    beacon(&mut air);
    assert_eq!(air.station.networks().iter().count(), 1);
    // The country the beacon announced: the network heard stays, and is joined with no new scan.
    air.station.relax(&rules(|_| Allowed::Send));
    assert_eq!(air.station.networks().iter().count(), 1);
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
}

#[test]
fn a_country_that_bars_the_heard_channel_still_joins_nothing_there() {
    let mut air = Air::new(wpa2());
    restrict(&mut air, &rules(|_| Allowed::Listen));
    beacon(&mut air);
    air.station.relax(&rules(|c| if c == 6 { Allowed::Nothing } else { Allowed::Send }));
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)), Err(Error::Unsupported));
    assert!(air.sent.is_empty());
}

#[test]
fn a_channel_the_country_leaves_out_is_not_joined() {
    let mut air = Air::new(wpa2());
    let channels: Vec<_> = rules(|_| Allowed::Send).into_iter().filter(|&(c, _)| c != 6).collect();
    restrict(&mut air, &channels);
    beacon(&mut air);
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)), Err(Error::Unsupported));
    assert!(air.sent.is_empty());
}

#[test]
fn joining_another_access_point_says_goodbye_on_the_old_channel_before_the_tune() {
    // 550-NET-0102: the network's other access point, on channel 11, joined from the one on channel 6.
    let mut air = joined();
    let mut other = wpa2();
    other.channel = 11;
    let mut f = other.beacon();
    f[10..16].copy_from_slice(&TWIN);
    f[16..22].copy_from_slice(&TWIN);
    let mut out = Out::default();
    air.station.receive(&f, 11, 40, air.now, &[0x42; 32], &mut air.service, &mut out, &mut air.tx, &mut air.rx).unwrap();
    air.apply(out);
    let before = air.sent.len();
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join_avoiding(SSID, pmk, &[BSSID], now, out, tx)).unwrap();
    let (sent, on) = (&air.sent[before..], &air.on[before..]);
    assert_eq!(sent.len(), 2);
    // The deauthentication of the access point left, reason 3, on its own channel.
    assert_eq!((sent[0].0[0], &sent[0].0[4..10], &sent[0].0[24..26], on[0]), (frame::DEAUTHENTICATION << 4, &BSSID[..], &3u16.to_le_bytes()[..], 6));
    // Then the other's authentication, on its channel.
    assert_eq!((sent[1].0[0], &sent[1].0[4..10], on[1]), (frame::AUTHENTICATION << 4, &TWIN[..], 11));
    assert_eq!(air.station.state(), State::Joining);
}

#[test]
fn a_change_of_country_leaves_the_network_and_drops_the_scan() {
    let mut air = joined();
    let before = air.sent.len();
    restrict(&mut air, &rules(|_| Allowed::Send));
    // The station said goodbye under the old rules, and kept nothing chosen under them.
    assert_eq!(air.sent.len(), before + 1);
    assert_eq!(air.sent.last().unwrap().0[0], frame::DEAUTHENTICATION << 4);
    assert_eq!((air.station.state(), air.station.reason()), (State::Off, Reason::None));
    assert_eq!(air.station.networks().iter().count(), 0);
    assert!(air.station.network().is_none());
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    assert_eq!(air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)), Err(Error::NotFound));
    // A scan in progress ends too, and the radio's filter is back to the station's own frames.
    air.run(|s, now, out, tx| s.scan(now, out, tx)).unwrap();
    let mut out = Out::default();
    air.station.restrict(&rules(|_| Allowed::Nothing), &mut out);
    assert_eq!(air.station.state(), State::Off);
    assert_eq!(out.filter.map(|f| f.all_beacons), Some(false));
}

#[test]
fn country_rules_give_each_channel_its_standing() {
    let rule = |start, end, eirp| Rule { start_khz: start, end_khz: end, bandwidth_khz: 40_000, eirp_mbm: eirp, ..Rule::default() };
    let rules = [
        rule(2_402_000, 2_482_000, 2000),
        Rule { no_ir: true, ..rule(5_170_000, 5_250_000, 2301) },
        Rule { dfs: true, ..rule(5_250_000, 5_330_000, 2000) },
        Rule { one_environment: true, ..rule(5_490_000, 5_710_000, 2698) },
        Rule { one_modulation: true, ..rule(5_735_000, 5_775_000, 1397) },
        rule(5_755_000, 5_835_000, 1397),
    ];
    assert_eq!(country::standing(&rules, 1, true), (Standing::Send, 20));
    assert_eq!(country::standing(&rules, 13, true), (Standing::Send, 20));
    // Channel 14 (2474 to 2494 MHz) is not held whole by the 2.4 GHz rule.
    assert_eq!(country::standing(&rules, 14, true), (Standing::Barred, 0));
    assert_eq!(country::standing(&rules, 36, true), (Standing::Listen, 23));
    assert_eq!(country::standing(&rules, 52, true), (Standing::Listen, 20));
    assert_eq!(country::standing(&rules, 100, true), (Standing::Barred, 0));
    // 153 (5755 to 5775 MHz) lies in two rules: ambiguous, so barred; 161 in one.
    assert_eq!(country::standing(&rules, 153, true), (Standing::Barred, 0));
    assert_eq!(country::standing(&rules, 161, true), (Standing::Send, 13));
    // Allowed by the rules, not by the radio.
    assert_eq!(country::standing(&rules, 6, false), (Standing::Radio, 20));
    // Numbers that name no channel the station uses, and no rules at all.
    for channel in [0, 15, 31, 184, 196] { assert_eq!(country::standing(&rules, channel, true), (Standing::Barred, 0)); }
    assert_eq!(country::standing(&[], 6, true), (Standing::Barred, 0));
    // A rule narrower than 20 MHz holds no channel.
    assert_eq!(country::standing(&[Rule { bandwidth_khz: 10_000, ..rule(2_402_000, 2_482_000, 2000) }], 6, true), (Standing::Barred, 0));
}

#[test]
fn a_5_ghz_access_point_of_the_network_goes_before_a_stronger_2_4_ghz_one() {
    // One network on channel 8 and on channel 100, as the Ryzen hears CoolNet2 (213-DRV-0087); weakness is minus dBm.
    let mut ap = wpa2();
    let mut heard = |last: u8, channel: u8, weakness: u8| {
        ap.channel = channel;
        let mut f = ap.beacon();
        (f[15], f[21]) = (last, last); // a BSSID of its own
        let h = frame::header(&f).unwrap();
        scan::describe(&f, &h, channel, weakness, 0).unwrap()
    };
    let (two, five, faint, other) = (heard(1, 8, 45), heard(2, 100, 65), heard(3, 36, scan::FIVE_GHZ_FLOOR + 5), heard(4, 149, 55));
    let mut list = scan::List::default();
    list.insert(two);
    list.insert(five);
    assert_eq!(list.best_of(SSID, Security::Wpa2).map(|b| b.channel), Some(100), "5 GHz above the floor first, though weaker");
    assert_eq!(list.best(SSID).map(|b| b.channel), Some(100));
    // Below the floor, the strongest wins whatever its band.
    let mut list = scan::List::default();
    list.insert(two);
    list.insert(faint);
    assert_eq!(list.best_of(SSID, Security::Wpa2).map(|b| b.channel), Some(8));
    // Among 5 GHz access points above the floor, the strongest.
    list.insert(five);
    list.insert(other);
    assert_eq!(list.best_of(SSID, Security::Wpa2).map(|b| b.channel), Some(149));
}

#[test]
fn a_rejoin_on_a_listen_only_channel_waits_for_the_networks_beacon() {
    // Channel 6, the access point's, is listen-only, as a radar channel is (52 to 144 on 5 GHz).
    let mut air = Air::new(wpa2());
    restrict(&mut air, &rules(|c| if c == 6 { Allowed::Listen } else { Allowed::Send }));
    air.scan();
    beacon(&mut air);
    let pmk = keys::pmk(PASSPHRASE, SSID).map(Secret::Pmk);
    air.run(|s, now, out, tx| s.join(SSID, pmk, now, out, tx)).unwrap();
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
    let lose = |air: &mut Air| {
        let mut deauth = air.ap.header(frame::DEAUTHENTICATION, &OWN);
        deauth.extend_from_slice(&[7, 0]);
        (air.ap.tk, air.ap.confirmed) = (None, false);
        air.hear(&deauth).unwrap();
        assert_eq!((air.station.state(), air.station.reason()), (State::Joining, Reason::Lost));
        air.sent.clear();
    };
    // Lost: past the rejoin's wait nothing is sent there until the network's beacon is heard; then the join goes on.
    lose(&mut air);
    air.wait(REJOIN_MS + BEACON_WAIT_MS / 2);
    assert!(air.sent.is_empty(), "nothing sent on a listen-only channel before a beacon: {:?}", air.sent);
    assert_eq!((air.station.state(), air.channel), (State::Joining, 6));
    beacon(&mut air);
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
    assert!(air.ap.confirmed);
    // The same with a beacon that hides the name: the network keeps the one it was joined by (550-NET-0125).
    air.ap.hidden = true;
    lose(&mut air);
    air.wait(REJOIN_MS + BEACON_WAIT_MS / 2);
    beacon(&mut air);
    assert_eq!(air.station.state(), State::Joined, "{:?}", air.station.reason());
    // Lost again, and no beacon: the rejoin gives up having sent nothing, and the search is the station service's.
    lose(&mut air);
    air.wait(REJOIN_MS + BEACON_WAIT_MS + 20);
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::Lost));
    assert!(air.sent.is_empty(), "{:?}", air.sent);
    // On a channel it may send on, the rejoin goes at once, as before.
    let mut air = joined();
    lose(&mut air);
    air.wait(REJOIN_MS + 20);
    assert_eq!(air.station.state(), State::Joined);
}

#[test]
fn a_frame_sent_later_counts_at_the_rate_it_went_at() {
    // 801-NET-0095: a frame the radio held back goes after others; its outcome counts for its own rate. A loss at a
    // rate that is not the chosen one does not step the chosen rate down; at the chosen one it does.
    let mut air = joined();
    assert_eq!(air.station.data_rate(), 48);
    let mut ethernet = BSSID.to_vec();
    ethernet.extend_from_slice(&OWN);
    ethernet.extend_from_slice(&[0x08, 0x00]);
    ethernet.extend_from_slice(b"a data frame");
    air.run(|s, _, out, tx| s.send(&ethernet, out, tx)).unwrap();
    let held = air.sent.last().unwrap().1;
    assert_eq!(held, 48);
    air.station.sent_rate(108, false, 15); // a rate the station does not run at now
    assert_eq!(air.station.data_rate(), 48);
    air.station.sent_rate(held, false, 15);
    assert_eq!(air.station.data_rate(), 24);
}

#[test]
fn an_access_point_set_aside_goes_after_the_networks_others() {
    // CoolNet2 on channel 40 (refused by the radio under 00) and on channel 8, as the Ryzen heard it on 2026-11-27 (550-NET-0097).
    let mut ap = wpa2();
    let mut heard = |last: u8, channel: u8, weakness: u8| {
        ap.channel = channel;
        let mut f = ap.beacon();
        (f[15], f[21]) = (last, last);
        let h = frame::header(&f).unwrap();
        scan::describe(&f, &h, channel, weakness, 0).unwrap()
    };
    let (forty, eight) = (heard(1, 40, 50), heard(2, 8, 45));
    let mut list = scan::List::default();
    list.insert(forty);
    list.insert(eight);
    assert_eq!(list.best_of(SSID, Security::Wpa2).map(|b| b.channel), Some(40), "5 GHz first while nothing is set aside");
    assert_eq!(list.best_avoiding(SSID, Security::Wpa2, &[forty.bssid]).map(|b| b.channel), Some(8));
    // Both set aside: the usual order again, so a network is never left untried.
    assert_eq!(list.best_avoiding(SSID, Security::Wpa2, &[forty.bssid, eight.bssid]).map(|b| b.channel), Some(40));
    // A network with one access point: that one, set aside or not.
    let mut one = scan::List::default();
    one.insert(forty);
    assert_eq!(one.best_avoiding(SSID, Security::Wpa2, &[forty.bssid]).map(|b| b.channel), Some(40));
}

#[test]
fn a_gone_radio_withdraws_the_link_without_a_word_to_the_network() {
    // 100005-NET-0131: the radio's driver ended or stayed silent; nothing goes through it, so the station sends no
    // goodbye, forgets the keys and joins nothing again by itself.
    let mut air = joined();
    let sent = air.sent.len();
    assert_eq!(air.station.gone(), Some(State::Joined));
    assert_eq!((air.station.state(), air.station.reason(), air.station.network().is_none()), (State::Failed, Reason::Lost, true));
    air.wait(REJOIN_MS + SILENCE_MS);
    assert_eq!((air.sent.len(), air.station.state()), (sent, State::Failed), "no goodbye and no rejoin");
    assert_eq!(air.station.gone(), None, "withdrawn once");
    // A lost network waiting for its rejoin.
    let mut air = joined();
    air.wait(SILENCE_MS + 20);
    assert_eq!((air.station.state(), air.station.reason()), (State::Joining, Reason::Lost));
    assert_eq!(air.station.gone(), Some(State::Joining));
    let sent = air.sent.len();
    air.wait(REJOIN_MS + 20);
    assert_eq!((air.sent.len(), air.station.state()), (sent, State::Failed));
    // A scan: ended with no answer.
    let mut air = Air::new(wpa2());
    air.run(|s, now, out, tx| s.scan(now, out, tx)).unwrap();
    assert_eq!(air.station.gone(), Some(State::Scanning));
    assert_eq!((air.station.state(), air.station.reason()), (State::Failed, Reason::NoAnswer));
    assert_eq!(Air::new(wpa2()).station.gone(), None);
}
