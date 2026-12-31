// The radio as a service (550-DRV-0027): idl/wlanhw.wit 2.0 served on the service endpoint, which init lends to the
// station `wlan` alone (MC-2.3). Received frames are polled from the ring every few milliseconds; `wait` answers when
// one is queued. No shared ring yet: frames go by `receive`, as the station takes them.
use crate::microcode::{Counters, Growth, TAKE_MS};
use crate::radio::{Counts, Error, Filter, Radio, Sent, FRAME_MAX, OFDM_RATES, RADIO_HEADER};
use mind::idl::codec::List;
use mind::idl::{wire, wlanhw};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use mind::ipc::Endpoint;
use mind::network::{BAND_2GHZ, BAND_2GHZ_OFDM};

// The slot a request's capability lands in; the receive timeout, which is also the polling period; deferred waits.
const RECEIVED_CAP: usize = 9;
const POLL_MS: u32 = 2;
const WAITERS: usize = 4;
// 2.4 GHz with 802.11g's rates (idl/wlanhw.wit 1.1, 550-NET-0028): OFDM is received at every rate and length since
// 2026-12-30 (550-DRV-0029).
const BANDS: u8 = BAND_2GHZ | BAND_2GHZ_OFDM;
// For a test (data/wifi-ofdm.txt), frames with a bad FCS reach bcm_wifi too, to be counted by rate and length, unless no
// good frame comes for STARVED_MS: then they are no longer kept, so the station keeps its network.
static COUNTING: AtomicBool = AtomicBool::new(false);
const STARVED_MS: u64 = 5000;
pub fn count_ofdm(on: bool) { COUNTING.store(on, Ordering::Relaxed); }
// The radio's own channels.
use crate::country::{Country, CHANNELS};

// The country's channel list for `info`, as the IDL's list.
fn channel_list(c: Option<Country>) -> List<u8, 64> {
    let mut channels = List::default();
    for ch in CHANNELS.filter(|&ch| Country::allows(c, ch)) { channels.push(ch); }
    channels
}

/// The radio's traffic over a period (550-DRV-0036), logged when unicast data went out in it and something was lost, so
/// a ping's loss can be placed: the data frames sent to the access point, acknowledged or not and after how many tries,
/// by rate; and what came in meanwhile, by modulation and outcome. Periods without a loss are summed in one line every
/// QUIET_MS: each line logged is a save of the system log to the boot disk (211-DRV-0053). The microcode's counters over the
/// same time (550-DRV-0182): in a period with beacons missed they tell whether the receiver was busy with something else.
struct Tally { start: u64, sent: u32, acked: u32, retried: u32, tries: u32, rates: [(u8, u16, u16); 8], seen: Counts, quiet: Quiet, microcode: Growth, taken: u64 }
const TALLY_MS: u64 = 10_000;
const QUIET_MS: u64 = 600_000;

// The periods with data sent and nothing lost since `since`: how many, their data frames and those retried, and the false
// starts in them, OFDM's and CCK's: what a period with a loss is compared with.
#[derive(Clone, Copy)]
struct Quiet { since: u64, periods: u32, sent: u32, retried: u32, false_starts: [u32; 2] }

impl Tally {
    fn new(radio: &Radio) -> Self {
        let now = mind::time::uptime_ms() as u64;
        Tally { start: now, sent: 0, acked: 0, retried: 0, tries: 0, rates: [(0, 0, 0); 8], seen: radio.counts, quiet: Quiet { since: now, periods: 0, sent: 0, retried: 0, false_starts: [0; 2] },
                microcode: Growth::from(radio.microcode()), taken: now }
    }

    fn sent(&mut self, frame: &[u8], rate: u8, s: &Sent) {
        // Unicast data only: a ping and its kin, not management frames or broadcasts.
        if frame.len() < 10 || frame[0] & 0x0C != 0x08 || frame[4] & 1 != 0 { return; }
        self.sent += 1;
        self.tries += s.attempts as u32;
        if s.acked { self.acked += 1; if s.attempts > 1 { self.retried += 1; } }
        if let Some(r) = self.rates.iter_mut().find(|r| r.0 == rate || r.0 == 0) {
            r.0 = rate;
            r.1 += 1;
            if s.acked { r.2 += 1; }
        }
    }

    fn tick(&mut self, radio: &Radio) {
        let now = mind::time::uptime_ms() as u64;
        let over = now >= self.start + TALLY_MS;
        if over || now >= self.taken + TAKE_MS { self.microcode.take(radio.microcode()); self.taken = now; }
        if !over { return; }
        let own = self.microcode.counters();
        // In the counting test the receiving side is logged even when nothing was sent.
        let test = COUNTING.load(Ordering::Relaxed);
        let (k, b) = (radio.counts, self.seen);
        // A loss: a frame not acknowledged, a DMA error, the ring full, or five beacons or more missed in a row (half a
        // second deaf). Runs of two to four come every few periods on the MacBook Pro with nothing lost (211-DRV-0053).
        let lost = self.sent > self.acked || k.dma_errors != b.dma_errors || k.ring_full != b.ring_full || k.missed_runs[2] != b.missed_runs[2];
        if self.sent > 0 && !lost && !test {
            self.quiet.periods += 1;
            self.quiet.sent += self.sent;
            self.quiet.retried += self.retried;
            for (sum, n) in self.quiet.false_starts.iter_mut().zip([own.false_ofdm, own.false_cck]) { *sum = sum.saturating_add(n); }
        } else if self.sent > 0 || test {
            let f = |kind: usize, outcome: usize| k.frames[kind][outcome].wrapping_sub(b.frames[kind][outcome]);
            let mut rates = [0u8; 96];
            let mut w = Text { buf: &mut rates, len: 0 };
            for r in self.rates.iter().filter(|r| r.0 != 0) {
                let _ = core::fmt::Write::write_fmt(&mut w, format_args!(" {}{}:{}/{}", r.0 / 2, if r.0 % 2 == 1 { ".5" } else { "" }, r.1, r.2));
            }
            let rates = core::str::from_utf8(&w.buf[..w.len]).unwrap_or("");
            // Two lines: a log record keeps 200 bytes.
            let seconds = (mind::time::uptime_ms() as u64 - self.start) / 1000;
            if self.sent > 0 {
                mind::println!("[BCM] {} S SENT: {} DATA, {} ACKED ({} RETRIED), {} LOST, {} TRIES; MBIT/S SENT/ACKED{}",
                               seconds, self.sent, self.acked, self.retried, self.sent - self.acked, self.tries, rates);
            }
            mind::println!("[BCM] {} S RECEIVED (OK/FCS/PLCP): CCK {}/{}/{} OFDM {}/{}/{} HT {}/{}/{}; QUEUED {}, FILTERED {}, BAD {}; ACKS TO US CCK {} OFDM {}; DMA ERRORS {}",
                           seconds, f(0, 0), f(0, 1), f(0, 2), f(1, 0), f(1, 1), f(1, 2), f(2, 0), f(2, 1), f(2, 2),
                           k.queued.wrapping_sub(b.queued), k.filtered.wrapping_sub(b.filtered), k.bad.wrapping_sub(b.bad),
                           k.acks_cck.wrapping_sub(b.acks_cck), k.acks_ofdm.wrapping_sub(b.acks_ofdm), k.dma_errors.wrapping_sub(b.dma_errors));
            beacon_line(seconds, (mind::time::uptime_ms() as u64 - self.start) as u32, &k, &b);
            microcode_line(seconds, &own);
            if let Some(p) = radio.power() { power_line(seconds, &p); }
            if test { ofdm_lines(seconds, &k, &b); }
        }
        if now >= self.quiet.since + QUIET_MS {
            let q = self.quiet;
            if q.periods > 0 {
                mind::println!("[BCM] {} S: {} PERIODS OF {} S WITH DATA SENT AND NOTHING LOST ({} DATA, {} RETRIED; {} OFDM AND {} CCK FALSE STARTS EACH); THEIRS NOT LOGGED ONE BY ONE",
                               (now - q.since) / 1000, q.periods, TALLY_MS / 1000, q.sent, q.retried, q.false_starts[0] / q.periods, q.false_starts[1] / q.periods);
            }
            self.quiet = Quiet { since: now, periods: 0, sent: 0, retried: 0, false_starts: [0; 2] };
        }
        *self = Tally { quiet: self.quiet, ..Tally::new(radio) };
    }
}

/// The power asked of each core, that of its last frames, and its gain entry (a higher entry is a lower gain).
fn power_line(seconds: u64, (target, sent, entries): &(u8, [Option<i8>; 3], [u16; 3])) {
    mind::println!("[BCM] {} S POWER: {} QUARTER DBM ASKED A CORE; {:?} SENT AT GAIN ENTRIES {:?}", seconds, target, sent.map(|v| v.unwrap_or(i8::MIN)), entries);
}

/// What the microcode counted over a period.
fn microcode_line(seconds: u64, c: &Counters) {
    mind::println!("[BCM] {} S MICROCODE: {} FRAMES BEGUN; FALSE STARTS {} OFDM, {} CCK; BAD PLCP {}, {}; BEACONS {} OF THE NETWORK, {} OF OTHERS; {} ACKS, {} NOT COME; {} OVERFLOWS",
                   seconds, c.begun, c.false_ofdm, c.false_cck, c.bad_plcp_ofdm, c.bad_plcp_cck, c.beacons, c.others_beacons, c.acks, c.no_answer, c.overflows);
}

/// OFDM received over a period, good and with a bad FCS, by rate and by length, and the mean powers of each by core: a
/// frame received badly is told from one not heard at all (550-DRV-0029). Frames with a bad FCS too weak to be a sender's
/// are counted apart. Two lines, as a log record keeps 200 bytes.
fn ofdm_lines(seconds: u64, k: &Counts, b: &Counts) {
    let mut buf = [0u8; 160];
    let mut w = Text { buf: &mut buf, len: 0 };
    for (i, rate) in OFDM_RATES.iter().enumerate() {
        let n = |o: usize| k.ofdm_rates[i][o].wrapping_sub(b.ofdm_rates[i][o]);
        let _ = core::fmt::Write::write_fmt(&mut w, format_args!(" {}:{}/{}", rate / 2, n(0), n(1)));
    }
    let rates = core::str::from_utf8(&w.buf[..w.len]).unwrap_or("");
    mind::println!("[BCM] {} S OFDM BY MBIT/S (OK/BAD FCS):{}; BAD FCS BELOW {} DBM ON EVERY CORE: {}", seconds, rates,
                   crate::radio::BAD_FCS_FLOOR, k.ofdm_weak.wrapping_sub(b.ofdm_weak));
    let l = |i: usize, o: usize| k.ofdm_lengths[i][o].wrapping_sub(b.ofdm_lengths[i][o]);
    // The powers of frames with a bad FCS are summed for those strong enough to be counted by length.
    let (good, bad) = (k.frames[1][0].wrapping_sub(b.frames[1][0]), (0..3).map(|i| l(i, 1)).fold(0u32, u32::wrapping_add));
    let mean = |sum: i32, base: i32, n: u32| if n == 0 { 0 } else { sum.wrapping_sub(base) / n as i32 };
    let g: [i32; 3] = core::array::from_fn(|c| mean(k.ofdm_power[c], b.ofdm_power[c], good));
    let x: [i32; 3] = core::array::from_fn(|c| mean(k.bad_fcs_power[c], b.bad_fcs_power[c], bad));
    mind::println!("[BCM] {} S OFDM BY BYTES (OK/BAD FCS): <=64 {}/{}, 65-256 {}/{}, MORE {}/{}; MEAN DBM BY CORE OK {}/{}/{}, BAD FCS {}/{}/{}; CLIPPED {}/{}",
                   seconds, l(0, 0), l(0, 1), l(1, 0), l(1, 1), l(2, 0), l(2, 1), g[0], g[1], g[2], x[0], x[1], x[2],
                   k.ofdm_clipped.wrapping_sub(b.ofdm_clipped), k.bad_fcs_clipped.wrapping_sub(b.bad_fcs_clipped));
}

/// The network's beacons over a period: heard against due by their interval, their mean signal, and those missed in runs;
/// then every good CCK frame by signal, and those with no level. A strong sender's frames missed one by one are a receiver
/// that missed them; no frame below some level is how weak a sender it still hears (550-DRV-0036). A beacon counts as
/// heard whether or not its level was read; the mean is of those whose level was.
fn beacon_line(seconds: u64, ms: u32, k: &Counts, b: &Counts) {
    let d = |x: u32, y: u32| x.wrapping_sub(y);
    let mean = |sum: i32, base: i32, n: u32| if n == 0 { 0 } else { sum.wrapping_sub(base) / n as i32 };
    let heard = d(k.beacons, b.beacons);
    let due = if k.beacon_tu == 0 { 0 } else { ms as u64 * 1000 / (k.beacon_tu as u64 * 1024) };
    let runs = |i: usize| d(k.missed_runs[i], b.missed_runs[i]);
    mind::println!("[BCM] {} S BEACONS OF THE NETWORK: {} OF {} DUE, MEAN {} DBM; MISSED {}, IN RUNS OF 1: {}, 2-4: {}, 5+: {}; RING FULL {}",
                   seconds, heard, due, mean(k.beacon_power, b.beacon_power, d(k.beacons_level, b.beacons_level)), d(k.missed, b.missed), runs(0), runs(1), runs(2),
                   d(k.ring_full, b.ring_full));
    let bin = |i: usize| d(k.cck_bins[i], b.cck_bins[i]);
    let raw = k.no_level_raw;
    mind::println!("[BCM] {} S CCK FRAMES BY DBM: >=-50 {}, -60 {}, -70 {}, -80 {}, LESS {}; MEAN {} DBM; NO LEVEL {} (LAST {:02X} {:02X} {:02X})",
                   seconds, bin(0), bin(1), bin(2), bin(3), bin(4), mean(k.cck_power, b.cck_power, d(k.cck_heard, b.cck_heard)),
                   d(k.no_level, b.no_level), raw[0], raw[1], raw[2]);
}

/// A line built without a heap.
struct Text<'a> { buf: &'a mut [u8], len: usize }
impl core::fmt::Write for Text<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

fn error(e: Error) -> wlanhw::Error {
    match e { Error::NoDevice => wlanhw::Error::NoDevice, Error::Busy => wlanhw::Error::Busy, Error::Empty => wlanhw::Error::Empty, Error::Invalid => wlanhw::Error::Invalid, Error::Failed => wlanhw::Error::Failed }
}

// An address as the interface carries it: the low 48 bits, the first byte in bits 40-47.
fn mac64(m: &[u8; 6]) -> u64 { m.iter().fold(0, |v, &b| v << 8 | b as u64) }
fn mac(v: u64) -> [u8; 6] { core::array::from_fn(|i| (v >> (40 - 8 * i)) as u8) }

pub fn run(radio: &mut Radio) -> ! {
    HOLDING.store(false, Ordering::Relaxed);
    mind::println!("[BCM] SERVING idl/wlanhw.wit {}.{}.{}: MAC {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}, CHANNELS 1-13", wlanhw::VERSION.0, wlanhw::VERSION.1,
                   wlanhw::VERSION.2, radio.mac[0], radio.mac[1], radio.mac[2], radio.mac[3], radio.mac[4], radio.mac[5]);
    let mut scratch = [0u8; wlanhw::REQUEST_MAX];
    let mut out = [0u8; RADIO_HEADER + FRAME_MAX];
    let mut waiters: [Option<wire::Call>; WAITERS] = [const { None }; WAITERS];
    let mut country: Option<Country> = None;
    let mut keeping = COUNTING.load(Ordering::Relaxed);
    if keeping { radio.keep(false, true); mind::println!("[BCM] FRAMES WITH A BAD FCS KEPT, TO COUNT OFDM BY RATE AND LENGTH; NOT IF NO GOOD FRAME COMES FOR {} S", STARVED_MS / 1000); }
    let good = |r: &Radio| r.counts.frames.iter().map(|k| k[0]).fold(0u32, u32::wrapping_add);
    let mut last_good = (good(radio), mind::time::uptime_ms() as u64);
    let mut tally = Tally::new(radio);
    let say_lna_at = mind::time::uptime_ms() as u64 + 2000;
    loop {
        let received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, POLL_MS);
        radio.poll();
        if keeping {
            let (now, g) = (mind::time::uptime_ms() as u64, good(radio));
            if g != last_good.0 { last_good = (g, now); }
            else if now > last_good.1 + STARVED_MS {
                radio.keep(false, false);
                keeping = false;
                let k = radio.counts;
                mind::println!("[BCM] NO GOOD FRAME IN {} S WITH BAD FRAMES KEPT ({} OFDM AND {} CCK WITH A BAD FCS IN ALL): NO LONGER KEPT",
                               STARVED_MS / 1000, k.frames[1][1], k.frames[0][1]);
            }
        }
        radio.hold_power();
        tally.tick(radio);
        if radio.lna_was.is_some() && mind::time::uptime_ms() as u64 >= say_lna_at { radio.say_lna(); }
        if radio.waiting() != 0 {
            for call in waiters.iter_mut().filter_map(Option::take) { let _ = wlanhw::reply_wait(call, radio.waiting() as u32); }
        }
        let Ok(request) = received else { continue };
        let (request, call) = match wlanhw::decode(&request, RECEIVED_CAP, &mut scratch) {
            Ok(decoded) => decoded,
            Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; }
        };
        let _ = match request {
            wlanhw::Request::Info => wlanhw::reply_info(call, Ok(&info(radio, country))),
            wlanhw::Request::SetChannel { channel } if !Country::allows(country, channel) => wlanhw::reply_set_channel(call, Err(wlanhw::Error::Invalid)),
            wlanhw::Request::SetChannel { channel } => wlanhw::reply_set_channel(call, radio.set_channel(channel, Country::limit(country, channel)).map_err(error)),
            wlanhw::Request::SetFilter { filter } => {
                let f = Filter { all_beacons: filter.all_beacons, bssid: mac(filter.bssid), own: mac(filter.own) };
                wlanhw::reply_set_filter(call, radio.set_filter(f).map_err(error))
            }
            wlanhw::Request::Send { frame, .. } if !Country::may_send(country, radio.channel(), frame) => {
                mind::println!("[BCM] FRAME REFUSED ON CHANNEL {}: THE COUNTRY'S LIMITS DO NOT LET IT GO OUT", radio.channel());
                wlanhw::reply_send(call, Err(wlanhw::Error::Invalid))
            }
            wlanhw::Request::Send { frame, rate, attempts } => {
                let sent = radio.send(frame, rate, attempts);
                if let Ok(s) = &sent { tally.sent(frame, rate, s); }
                let sent = sent.map(|s| wlanhw::Sent { acked: s.acked, attempts: s.attempts });
                wlanhw::reply_send(call, sent.as_ref().map_err(|&e| error(e)))
            }
            wlanhw::Request::Receive => match radio.take(&mut out) {
                Ok(n) => wlanhw::reply_receive(call, Ok(&out[..n])),
                Err(e) => wlanhw::reply_receive(call, Err(error(e))),
            },
            wlanhw::Request::Wait => {
                if radio.waiting() != 0 { wlanhw::reply_wait(call, radio.waiting() as u32) } else {
                    let mut call = call;
                    match waiters.iter_mut().find(|w| w.is_none()) {
                        Some(slot) if call.defer().is_ok() => { *slot = Some(call); Ok(()) }
                        _ => wlanhw::reply_wait(call, 0),
                    }
                }
            }
            // No shared ring yet: frames go by `receive`.
            wlanhw::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); wlanhw::reply_attach(call, Err(wlanhw::Error::Invalid)) }
            wlanhw::Request::Kick => wlanhw::reply_kick(call, Err(wlanhw::Error::Invalid)),
            wlanhw::Request::SetCountry { code, limits, .. } => match Country::from(code.as_str(), limits.as_slice().iter().map(|l| (l.channel, l.eirp, l.listen))) {
                None => wlanhw::reply_set_country(call, Err(wlanhw::Error::Invalid)),
                Some(c) => {
                    country = Some(c);
                    let list = limits.as_slice();
                    let power = radio.limit_power(Country::limit(country, radio.channel()));
                    mind::println!("[BCM] COUNTRY {}: {} CHANNELS, {} TO LISTEN ON ONLY", code.as_str(), list.len(), list.iter().filter(|l| l.listen).count());
                    match power {
                        Some(p) => mind::println!("[BCM] TRANSMIT POWER ON CHANNEL {}: {}.{:02} DBM A CORE{}", radio.channel(), p / 4, p % 4 * 25,
                                                  if code.as_str() == "00" { " (NO COUNTRY KNOWN: 75 % OF THE SPROM'S)" } else { "" }),
                        None => mind::println!("[BCM] THE COUNTRY'S EIRP IS NOT APPLIED: THE TRANSMIT GAIN IS A FIXED TABLE ENTRY ({}), ITS POWER NOT KNOWN", crate::power::START),
                    }
                    // Off a channel the country does not allow, to its first one.
                    if !Country::allows(country, radio.channel()) {
                        if let Some(&first) = channel_list(country).as_slice().first() { let _ = radio.set_channel(first, Country::limit(country, first)); }
                    }
                    wlanhw::reply_set_country(call, Ok(&info(radio, country)))
                }
            },
        };
    }
}

fn info(radio: &Radio, country: Option<Country>) -> wlanhw::Info {
    wlanhw::Info { mac: mac64(&radio.mac), bands: BANDS, channels: channel_list(country), supported: supported(), frame_max: FRAME_MAX as u16, channel: radio.channel() }
}

// The radio's own channels, whatever the limits (wlanhw.wit 2.0, 550-NET-0059).
fn supported() -> List<u8, 64> {
    let mut channels = List::default();
    for ch in CHANNELS { channels.push(ch); }
    channels
}

// No radio to serve (it did not come up): every request answered no-device, `wait` with none, so the station is not
// left waiting.
pub fn absent() -> ! {
    mind::println!("[BCM] THE RADIO DID NOT COME UP: idl/wlanhw.wit ANSWERED NO-DEVICE");
    let mut scratch = [0u8; wlanhw::REQUEST_MAX];
    loop {
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, 1000) else { continue };
        let (request, call) = match wlanhw::decode(&request, RECEIVED_CAP, &mut scratch) {
            Ok(decoded) => decoded,
            Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; }
        };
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
}

// While the test runs before the station is served (550-DRV-0029): its requests are answered at once, so that it and
// the stack waiting on it are not held up. `info` is answered as it is, the rest as if the radio were busy.
static HOLDING: AtomicBool = AtomicBool::new(false);
static HOLD_MAC: AtomicU64 = AtomicU64::new(0);

pub fn hold(own: [u8; 6]) { HOLD_MAC.store(mac64(&own), Ordering::Relaxed); HOLDING.store(true, Ordering::Relaxed); }

// Waits `ms`, answering the station's requests meanwhile when they are held.
pub fn pause(ms: usize) {
    if !HOLDING.load(Ordering::Relaxed) { if ms != 0 { mind::time::sleep(ms); } return; }
    let end = mind::time::uptime_ms() + ms;
    let mut scratch = [0u8; wlanhw::REQUEST_MAX];
    loop {
        let wait = end.saturating_sub(mind::time::uptime_ms()).clamp(1, 50) as u32;
        if let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, wait) { busy(&request, &mut scratch); }
        if mind::time::uptime_ms() >= end { return; }
    }
}

fn busy(request: &mind::ipc::Received, scratch: &mut [u8; wlanhw::REQUEST_MAX]) {
    let (request, call) = match wlanhw::decode(request, RECEIVED_CAP, scratch) {
        Ok(decoded) => decoded,
        Err(reason) => { if request.is_call { let _ = wire::reject(reason); } return; }
    };
    let busy = wlanhw::Error::Busy;
    let _ = match request {
        wlanhw::Request::Info => {
            wlanhw::reply_info(call, Ok(&wlanhw::Info { mac: HOLD_MAC.load(Ordering::Relaxed), bands: BANDS, channels: supported(), supported: supported(), frame_max: FRAME_MAX as u16, channel: 0 }))
        }
        wlanhw::Request::SetChannel { .. } => wlanhw::reply_set_channel(call, Err(busy)),
        wlanhw::Request::SetFilter { .. } => wlanhw::reply_set_filter(call, Err(busy)),
        wlanhw::Request::Send { .. } => wlanhw::reply_send(call, Err(busy)),
        wlanhw::Request::Receive => wlanhw::reply_receive(call, Err(wlanhw::Error::Empty)),
        wlanhw::Request::Wait => wlanhw::reply_wait(call, 0),
        wlanhw::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); wlanhw::reply_attach(call, Err(wlanhw::Error::Invalid)) }
        wlanhw::Request::Kick => wlanhw::reply_kick(call, Err(wlanhw::Error::Invalid)),
        wlanhw::Request::SetCountry { .. } => wlanhw::reply_set_country(call, Err(busy)),
    };
}
