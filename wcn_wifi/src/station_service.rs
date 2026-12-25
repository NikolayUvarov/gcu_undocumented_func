//! One wlanfm client. The station owns policy, the driver owns the peer and DMA.
use mind::idl::{codec::List, wire::{self, Call}, wlanfm::{self as fm, Request, Error, Cause, Happened}};
use mind::ipc::Endpoint;
use mind::time::uptime_ms;
use wcn_wifi::{station::{self, Station}, wmi_htt::{JR510_SURVEY, MAX_ETH_FRAME, RadioEvent}};
use zeroize::{Zeroize, Zeroizing};
use super::{CeDevice, startup::Startup, station_events, survey::Survey};

const RECEIVED: usize = 9;
const WAITERS: usize = 4;

pub struct Storage {
    cache: Survey,
    frame: [u8; MAX_ETH_FRAME],
}

impl Storage {
    pub const fn new() -> Self { Self { cache: Survey::new(), frame: [0; MAX_ETH_FRAME] } }
}

fn fault(e: station::Error) -> Error {
    match e {
        station::Error::Busy => Error::Busy,
        station::Error::Refused | station::Error::Left => Error::Invalid,
        station::Error::Unsupported => Error::Unsupported,
        _ => Error::Failed,
    }
}

fn event(e: RadioEvent, cause: Cause) -> fm::Event {
    match e {
        RadioEvent::ScanDone => fm::Event { happened: Happened::ScanDone, ..Default::default() },
        RadioEvent::LinkUp { bssid, channel } => fm::Event { happened: Happened::LinkUp, bssid, channel, ..Default::default() },
        RadioEvent::LinkDown { bssid, channel, reason } => fm::Event { happened: Happened::LinkDown, bssid, channel, reason, cause },
    }
}

fn histogram(minute: u64, sample: &station_events::Sample, open: station_events::Run) {
    let stats = &sample.recoveries;
    if stats.count != 0 {
        let r = stats.longest;
        mind::println!("[WCN_WIFI] W8: RECOVERIES {} COUNT {} LONGEST US {} TO {} PENDING {} NO ACK {}",
                       minute, stats.count, r.start_us, r.end_us, r.pending_us, r.missing);
        mind::println!("[WCN_WIFI] W8: LONGEST {} FIRST LOST POSTS US {:?}", minute, r.posts_us);
    }
    if open.missing != 0 {
        mind::println!("[WCN_WIFI] W8: OPEN RUN {} US {} TO {} PENDING {} NO ACK {}",
                       minute, open.start_us, open.end_us, open.pending_us, open.missing);
    }
    if sample.completed != 0 {
        mind::println!("[WCN_WIFI] W8: AFTER LOSS {} POST MS <50 <500 <=1500 REST ACK {:?} NO ACK {:?}",
                       minute, sample.next_ack, sample.next_no_ack);
        mind::println!("[WCN_WIFI] W8: AFTER REPORT {} GAP MS <50 <500 <=1500 REST ACK {:?} NO ACK {:?}",
                       minute, sample.gap_ack, sample.gap_no_ack);
        mind::println!("[WCN_WIFI] W8: LENGTH 128 512 1200 REST {} ACK {:?} NO ACK {:?}",
                       minute, sample.size_ack, sample.size_no_ack);
        mind::println!("[WCN_WIFI] W8: BINS 20 MS {} ACK {:?}", minute, sample.ack);
        mind::println!("[WCN_WIFI] W8: BINS 20 MS {} OTHER {:?}", minute, sample.other);
    }
}

struct Service<'a> {
    info: fm::Info,
    store: &'a mut Storage,
    waiters: [Option<Call>; WAITERS],
    pending: Option<fm::Event>,
    country: Option<(Request<'static>, Call)>,
    cause: Cause,
    burst: bool,
    data_gap: station_events::DataGap,
    minutes: station_events::Minutes,
    timing: station_events::Timing,
}

impl Service<'_> {
    fn wake(&mut self, frames: u32) {
        if self.pending.is_some() || frames != 0 {
            for call in self.waiters.iter_mut().filter_map(Option::take) { let _ = fm::reply_wait(call, frames); }
        }
    }

    fn dispatch(&mut self, call: Call, request: Request, frames: u32, mut active: Option<&mut Station>) -> bool {
        let mut keep = true;
        let _ = match request {
            Request::Info => fm::reply_info(call, Ok(&self.info)),
            Request::Results { from } => fm::reply_results(call, Ok(self.store.cache.page(from).as_slice())),
            Request::Event => station_events::deliver(&mut self.pending, |ev| fm::reply_event(call, ev.ok_or(Error::Empty))),
            Request::Wait => {
                let mut call = call;
                if frames != 0 || self.pending.is_some() { fm::reply_wait(call, frames) }
                else if let Some(w) = self.waiters.iter_mut().find(|c| c.is_none()).filter(|_| call.defer().is_ok()) {
                    *w = Some(call);
                    Ok(())
                } else { fm::reply_wait(call, 0) }
            }
            Request::Leave => {
                let result = if let Some(session) = active {
                    self.cause = Cause::Left;
                    keep = false;
                    session.leave().map_err(fault)
                } else { Ok(()) };
                fm::reply_leave(call, result)
            }
            Request::Send { frame } => {
                let result = active.as_mut().ok_or(Error::Invalid).and_then(|session| {
                    let result = session.send(frame);
                    if result == Err(station::Error::Transport) { keep = false; }
                    if result == Err(station::Error::Busy) && !self.burst && option_env!("MIND_POCO_B54_UNIT").is_some() {
                        self.burst = true;
                        mind::println!("[WCN_WIFI] W8: DATA BACKPRESSURE");
                    }
                    result.map_err(fault)
                });
                if option_env!("MIND_POCO_B54_UNIT").is_some() {
                    let us = mind::time::monotonic_ns() / 1_000;
                    if result.is_ok() { self.timing.posted(us, frame.len()); }
                    else if result == Err(Error::Busy) { self.timing.busy(us); }
                }
                let reply = fm::reply_send(call, result);
                if option_env!("MIND_POCO_B54_UNIT").is_some() {
                    let counts = &mut self.minutes.sends;
                    if result.is_ok() { counts.posted += 1; }
                    else if result == Err(Error::Busy) { counts.busy += 1; }
                    else { counts.failed += 1; }
                    if reply.is_err() { counts.reply_lost += 1; }
                }
                reply
            }
            Request::Receive => {
                let n = active.map_or(0, |session| session.receive(&mut self.store.frame));
                let r = fm::reply_receive(call, if n == 0 { Err(Error::Empty) } else { Ok(&self.store.frame[..n]) });
                self.store.frame[..n].zeroize();
                r
            }
            Request::Scan { .. } => fm::reply_scan(call, Err(Error::Busy)),
            Request::Join { .. } => fm::reply_join(call, Err(Error::Busy)),
            Request::SetCountry { code, limits } => {
                // Reuse this call before receiving another request, after the peer has released the radio.
                keep = false;
                self.cause = Cause::Left;
                self.store.cache.clear();
                if active.is_some_and(|session| session.leave().is_ok()) {
                    self.country = Some((Request::SetCountry { code, limits }, call));
                    Ok(())
                } else { fm::reply_set_country(call, Err(Error::Failed)) }
            }
        };
        keep
    }

    // Give wlan a bounded opportunity to withdraw its route. Never poll a failed DMA transport.
    fn finish_lost(&mut self, down: RadioEvent, modem: &mut impl FnMut() -> bool) {
        self.pending = Some(event(down, Cause::Lost));
        self.store.cache.clear();
        self.wake(0);
        let start = uptime_ms();
        while uptime_ms().wrapping_sub(start) < 2500 && modem() {
            let Ok(msg) = Endpoint::SERVICE.recv_timeout(RECEIVED, 10) else { continue };
            let mut buf = Zeroizing::new([0u8; fm::REQUEST_MAX]);
            let (req, call) = match fm::decode(&msg, RECEIVED, &mut *buf) {
                Ok(decoded) => decoded,
                Err(reason) => {
                    if msg.is_call { let _ = wire::reject(reason); }
                    continue;
                }
            };
            if matches!(req, Request::Event) {
                if station_events::deliver(&mut self.pending, |ev| fm::reply_event(call, ev.ok_or(Error::Empty))).is_ok() {
                    mind::println!("[WCN_WIFI] W8: LINK DOWN DELIVERED");
                    return;
                }
            } else {
                self.dispatch(call, req, 0, None);
            }
        }
    }

    fn connected(&mut self, session: &mut Station, modem: &mut impl FnMut() -> bool) -> bool {
        self.cause = Cause::Lost;
        self.burst = false;
        self.data_gap = station_events::DataGap::default();
        let mut stage = session.stage();
        let mut dropped = 0;
        let mut logged_m2_loss = false;
        mind::println!("[WCN_WIFI] W8: {}", stage);
        loop {
            if !modem() {
                mind::println!("[WCN_WIFI] W8: MODEM ENDED DURING {}", stage);
                return false;
            }
            let mut random = Zeroizing::new([0u8; 32]);
            if !mind::random::fill(&mut *random) {
                mind::println!("[WCN_WIFI] W8: NO RANDOM INPUT DURING {}", stage);
                return false;
            }
            if let Err(e) = session.pump(&random, uptime_ms() as u64) {
                self.cause = match e {
                    station::Error::Timeout => Cause::Timeout,
                    station::Error::Handshake => Cause::Handshake,
                    station::Error::Refused => Cause::Refused,
                    _ => Cause::Lost,
                };
                mind::println!("[WCN_WIFI] W8: SESSION STOPPED DURING {} {:?}", stage, e);
                if option_env!("MIND_POCO_B54_UNIT").is_some() {
                    mind::println!("[WCN_WIFI] W8: {:?}", session.join_check());
                    if let Some((minute, s)) = self.minutes.take() {
                        let sample = core::mem::take(&mut self.timing.sample);
                        histogram(minute, &sample, self.timing.open);
                        mind::println!("[WCN_WIFI] W8: PARTIAL TIMING {} BUSY SAME MS {} DONE {} SUM US {} MAX US {}",
                                       minute, sample.repeated, sample.completed, sample.sum_us, sample.max_us);
                        mind::println!("[WCN_WIFI] W8: PARTIAL COUNTS {} TX OK {} NO ACK {} BUSY {} OTHER {} LOST REPLIES {} POSTED {} DROP {} POSTPONE {}",
                                       minute, s.ok, s.no_ack, s.busy, s.failed, s.reply_lost, s.posted, s.discarded, s.postponed);
                    }
                }
                return true;
            }
            if !logged_m2_loss && session.waited_after_m2_loss() {
                logged_m2_loss = true;
                mind::println!("[WCN_WIFI] W8: M2 NO ACK WAIT, JOIN DEADLINE UNCHANGED");
            }
            if option_env!("MIND_POCO_B54_UNIT").is_some() && dropped != session.dropped_header() {
                dropped = session.dropped_header();
                mind::println!("[WCN_WIFI] W8: RX RESERVED DROPPED MASK {}", dropped);
            }
            if stage != session.stage() {
                stage = session.stage();
                mind::println!("[WCN_WIFI] W8: {}", stage);
            }
            if self.pending.is_none() {
                if let Some(e) = session.event() {
                    let ev = event(e, self.cause);
                    if ev.happened == Happened::LinkUp {
                        self.info.channel = ev.channel;
                        if option_env!("MIND_POCO_B54_UNIT").is_some() {
                            self.timing.joined(mind::time::monotonic_ns() / 1_000);
                        }
                        mind::println!("[WCN_WIFI] W8: PEER AND BOTH KEYS CONFIRMED");
                    }
                    self.pending = Some(ev);
                    if ev.happened == Happened::LinkDown { return true; }
                }
            }
            if option_env!("MIND_POCO_B54_UNIT").is_some() {
                if let Some(status) = session.take_completion() {
                    use station::DataStatus::*;
                    let ack = match status { Ack => Some(true), NoAck => Some(false), Discard | Postpone => None };
                    if let Some((n, age, delay)) = self.timing.completed(mind::time::monotonic_ns() / 1_000, ack) {
                        mind::println!("[WCN_WIFI] W8: LINK MS {} DATA {} CE4 TID 0 RATE FW {:?} US {}", age, n, status, delay);
                    }
                    let counts = &mut self.minutes.sends;
                    match status {
                        Ack => counts.ok += 1,
                        NoAck => counts.no_ack += 1,
                        Discard => counts.discarded += 1,
                        Postpone => counts.postponed += 1,
                    }
                    if matches!(status, Ack | NoAck) {
                        let (total, missing) = session.data_counts();
                        if let Some((run, ms)) = self.data_gap.completed(status == Ack, uptime_ms) {
                            mind::println!("[WCN_WIFI] W8: DATA OK AFTER {} NO ACK, {} MS SINCE FIRST", run, ms);
                        } else if total.is_power_of_two() || (status == NoAck && missing.is_power_of_two()) {
                            mind::println!("[WCN_WIFI] W8: DATA NO ACK {} OF {}", missing, total);
                        }
                    }
                }
                if let Some((minute, s)) = self.minutes.roll(mind::time::monotonic_ns() / 1_000_000) {
                    let sample = core::mem::take(&mut self.timing.sample);
                    histogram(minute, &sample, self.timing.open);
                    mind::println!("[WCN_WIFI] W8: TIMING {} BUSY SAME MS {} DONE {} SUM US {} MAX US {}",
                                   minute, sample.repeated, sample.completed, sample.sum_us, sample.max_us);
                    mind::println!("[WCN_WIFI] W8: MINUTE {} TX OK {} NO ACK {} BUSY {} OTHER {} LOST REPLIES {} POSTED {} DROP {} POSTPONE {}",
                                   minute, s.ok, s.no_ack, s.busy, s.failed, s.reply_lost, s.posted, s.discarded, s.postponed);
                }
            }
            let frames = session.waiting() as u32;
            self.wake(frames);
            let Ok(msg) = Endpoint::SERVICE.recv_timeout(RECEIVED, 1) else { continue };
            let mut buf = Zeroizing::new([0u8; fm::REQUEST_MAX]);
            match fm::decode(&msg, RECEIVED, &mut *buf) {
                Ok((req, call)) => if !self.dispatch(call, req, frames, Some(session)) { return true; },
                Err(reason) => if msg.is_call { let _ = wire::reject(reason); }
            }
        }
    }
}

pub fn run(startup: &mut Startup, ce: &mut CeDevice, store: &mut Storage, paired: bool, mut modem: impl FnMut() -> bool) {
    let Ok((radio, mut dev)) = startup.station_parts(&mut ce.io, &mut ce.memory, uptime_ms) else {
        mind::println!("[WCN_WIFI] W8: INCOMPLETE TRANSPORT, NO STATION");
        return;
    };
    if radio.pop_event() != Some(RadioEvent::ScanDone) || !radio.can_rescan() { return; }
    if let Some(pin) = option_env!("MIND_POCO_B54_UNIT") {
        if !paired || !wcn_wifi::device::b54_unit(pin, radio.mac, mind::sha256::digest)
            || dev.bind_b54(radio, |ms| { mind::time::sleep(ms); }).is_err() {
            mind::println!("[WCN_WIFI] W8: B54 UNIT OR RADIO MISMATCH, NO STATION");
            return;
        }
        mind::println!("[WCN_WIFI] W8: B54 PAIRED, UZ 2447 ONLY, WAITING FOR COUNTRY");
    }
    let info = fm::Info { mac: radio.mac, bands: 1, supported: List::from_slice(JR510_SURVEY).unwrap(),
        channels: List::from_slice(dev.listening()).unwrap_or_default(), channel: 0 };
    let mut service = Service { info, store, waiters: [const { None }; WAITERS], pending: None, country: None,
        cause: Cause::Lost, burst: false, data_gap: station_events::DataGap::default(), minutes: station_events::Minutes::default(),
        timing: station_events::Timing::default() };
    mind::println!("[WCN_WIFI] W8: WLANFM 1.1 READY, WAITING FOR STATION POLICY");
    loop {
        let mut buf = Zeroizing::new([0u8; fm::REQUEST_MAX]);
        let (req, call) = if let Some(change) = service.country.take() {
            change
        } else {
            if !modem() { return; }
            service.pending = station_events::idle(service.pending, || radio.pop_event().map(|e| event(e, service.cause)));
            service.wake(0);
            let Ok(msg) = Endpoint::SERVICE.recv_timeout(RECEIVED, 1) else { continue };
            match fm::decode(&msg, RECEIVED, &mut *buf) {
                Ok(decoded) => decoded,
                Err(reason) => { if msg.is_call { let _ = wire::reject(reason); } continue; }
            }
        };
        match req {
            Request::SetCountry { code, limits } => {
                service.store.cache.clear();
                let mut values = [(0, 0, true); 64];
                let list = limits.as_slice();
                let country = super::survey::limits(code.as_str().as_bytes(), list, &mut values);
                let result = match country {
                    Ok(country) => dev.set_country(radio, country, &values[..list.len()]),
                    Err(_) => { let _ = dev.set_country(radio, *b"00", &[]); Err(station::Error::Unsupported) }
                };
                service.info.channels = List::from_slice(dev.listening()).unwrap_or_default();
                mind::println!("[WCN_WIFI] W8: {} RX {} TX {} ACCEPTED {}", dev.stage(), dev.listening().len(), dev.allowed().len(), result.is_ok());
                let _ = fm::reply_set_country(call, result.map(|_| &service.info).map_err(|_| Error::Failed));
                if !radio.ready { return; }
            }
            Request::Scan { channels } if service.pending.is_none() => {
                service.store.cache.clear();
                let began = uptime_ms();
                let result = dev.rescan(radio, channels.as_slice()).map_err(fault).and_then(|_| {
                    let selected = if channels.as_slice().is_empty() { dev.listening() } else { channels.as_slice() };
                    service.store.cache.record(radio.heard(), selected, uptime_ms() as u64)
                });
                mind::println!("[WCN_WIFI] W8: RESCAN OK {} MS {}", result.is_ok(), uptime_ms().wrapping_sub(began));
                if result.is_err() && option_env!("MIND_POCO_B54_UNIT").is_some() {
                    mind::println!("[WCN_WIFI] W8: {:?}", dev.scan_check());
                    mind::println!("[WCN_WIFI] W8: SCAN FAILED {:?} READY {} {:?}", result.err(), radio.ready, dev.map_check());
                }
                let _ = fm::reply_scan(call, result);
                if !radio.ready { return; }
            }
            Request::Join { ssid, bssid, channel, security, pmk } if service.pending.is_none() => {
                if security != fm::Security::Wpa2Psk { let _ = fm::reply_join(call, Err(Error::Unsupported)); continue; }
                let Ok(key) = <&[u8; 32]>::try_from(pmk) else { let _ = fm::reply_join(call, Err(Error::Invalid)); continue; };
                if !dev.allowed().contains(&channel) {
                    mind::println!("[WCN_WIFI] W8: JOIN CHANNEL {} NOT IN TX POLICY, TX {}", channel, dev.allowed().len());
                    let _ = fm::reply_join(call, Err(Error::Unsupported));
                    continue;
                }
                let permitted = &[channel][..];
                let selected = service.store.cache.for_join(ssid.as_slice(), bssid, channel, permitted,
                    station::supported, || uptime_ms() as u64, |cache| {
                        let began = uptime_ms();
                        let result = dev.rescan(radio, &[channel]).map_err(fault).and_then(|_| {
                            if radio.pop_event() != Some(RadioEvent::ScanDone) || !radio.can_rescan() {
                                radio.transport_failed();
                                return Err(Error::Failed);
                            }
                            cache.record(radio.heard(), &[channel], uptime_ms() as u64)
                        });
                        mind::println!("[WCN_WIFI] W8: JOIN RESCAN OK {} MS {}", result.is_ok(), uptime_ms().wrapping_sub(began));
                        result
                    });
                let target = match selected {
                    Ok(b) if dev.allowed().contains(&channel) => b,
                    other => {
                        let e = other.err().unwrap_or(Error::Invalid);
                        mind::println!("[WCN_WIFI] W8: JOIN SELECTION FAILED {:?}", e);
                        let _ = fm::reply_join(call, Err(e));
                        if !radio.ready { return; }
                        continue;
                    }
                };
                let now = uptime_ms() as u64;
                let mut failure = None;
                let returning = {
                    let session = Station::join(radio, &mut dev, &[channel], ssid.as_slice(), target, channel, key, now);
                    buf.zeroize();
                    match session {
                        Err(e) => { failure = Some(e); let _ = fm::reply_join(call, Err(fault(e))); true }
                        Ok(mut session) => {
                            let returning = if fm::reply_join(call, Ok(())).is_err() { let _ = session.leave(); true }
                                else { service.connected(&mut session, &mut modem) };
                            if option_env!("MIND_POCO_B54_UNIT").is_some() {
                                let (total, missing) = session.data_counts();
                                if total != 0 { mind::println!("[WCN_WIFI] W8: FINAL DATA NO ACK {} OF {}", missing, total); }
                            }
                            returning
                        }
                    }
                };
                if option_env!("MIND_POCO_B54_UNIT").is_some() {
                    let check = dev.check();
                    if let Some(flow) = dev.flow_failure() { mind::println!("[WCN_WIFI] W8: {:?}", flow); }
                    if dev.tx_check().attempts != 0 { mind::println!("[WCN_WIFI] W8: {:?}", dev.tx_check()); }
                    mind::println!("[WCN_WIFI] W8: B54 JOIN TPC {:?} START {:?} VDEV {:?} STATS {:?}/{} STOP {}",
                        check.tpc, check.start_max_dbm, check.vdev_limit_raw, check.stats, check.stats_len, check.stopped);
                }
                if let Some(e) = failure {
                    mind::println!("[WCN_WIFI] W8: JOIN FAILED {:?} MS {}", e, (uptime_ms() as u64).wrapping_sub(now));
                    if e == station::Error::Transport {
                        let check = dev.check();
                        if matches!(dev.stage(), "MAP" | "PROBE FLOW") { mind::println!("[WCN_WIFI] W8: {:?}", dev.map_check()); }
                        mind::println!("[WCN_WIFI] W8: DEVICE {} TPC {:?} CAP {} STOP {}", dev.stage(), check.tpc, check.cap_dbm, check.stopped);
                    }
                }
                service.info.channel = 0;
                if !returning { return; }
                if !radio.ready {
                    if let Some((_, call)) = service.country.take() { let _ = fm::reply_set_country(call, Err(Error::Failed)); }
                    if failure.is_none() && option_env!("MIND_POCO_B54_UNIT").is_some() {
                        mind::println!("[WCN_WIFI] W8: {:?}", dev.map_check());
                    }
                    mind::println!("[WCN_WIFI] W8: {} FAILED, RESET REQUIRED", dev.stage());
                    if let Some(down) = radio.terminal_event() { service.finish_lost(down, &mut modem); }
                    return;
                }
            }
            _ => { service.dispatch(call, req, 0, None); }
        }
    }
}
