// idl/wlanfm.wit 1.1 served on SLOT_SERVICE by the AIC8800's radio (205-DRV-0141), for the station service `wlan`
// alone: the chip read when its interrupt comes (line.rs, 205-DRV-0192), or by the period without one, `wait` answered
// once an event or a frame waits, the PMK's copy a join left in the scratch buffer wiped after it. The SSID and the PMK
// are never said; a join says its BSSID and channel.
use crate::bus::Sdio;
use crate::data;
use crate::line::{Line, Woken};
use crate::radio::{self, Radio};
use crate::say;
use mind::dev::Irq;
use mind::idl::codec::List;
use mind::idl::{wire, wlanfm};
use mind::ipc::Endpoint;

const RECEIVED_CAP: usize = 9;
/// The waits deferred at most.
const WAITERS: usize = 4;
/// Reads of the chip at most between two requests, so a busy radio still answers.
const PUMPS: usize = 8;

// An address as the interface carries it: the low 48 bits, the first byte in bits 40-47.
fn mac64(m: &[u8; 6]) -> u64 { m.iter().fold(0, |v, &b| v << 8 | b as u64) }
fn mac6(v: u64) -> [u8; 6] { core::array::from_fn(|i| (v >> (40 - 8 * i)) as u8) }

fn error(refusal: radio::Refusal) -> wlanfm::Error {
    match refusal {
        radio::Refusal::NoDevice => wlanfm::Error::NoDevice, radio::Refusal::Busy => wlanfm::Error::Busy, radio::Refusal::Empty => wlanfm::Error::Empty,
        radio::Refusal::Invalid => wlanfm::Error::Invalid, radio::Refusal::Unsupported => wlanfm::Error::Unsupported, radio::Refusal::Failed => wlanfm::Error::Failed,
    }
}

fn info(i: &radio::Info) -> wlanfm::Info {
    wlanfm::Info {
        mac: mac64(&i.mac), bands: i.bands, channels: List::from_slice(&i.channels[..i.channels_len]).unwrap_or_default(),
        supported: List::from_slice(&i.supported[..i.supported_len]).unwrap_or_default(), channel: i.channel,
    }
}

fn heard(b: &radio::Bss) -> wlanfm::Heard {
    wlanfm::Heard {
        bssid: mac64(&b.bssid), ssid: List::from_slice(b.ssid()).unwrap_or_default(), channel: b.channel, signal: b.signal, privacy: b.privacy,
        rsn: List::from_slice(b.rsn()).unwrap_or_default(), wpa: List::from_slice(b.wpa()).unwrap_or_default(),
    }
}

fn happening(h: &radio::Happening) -> wlanfm::Event {
    let happened = match h.happened { radio::Happened::ScanDone => wlanfm::Happened::ScanDone, radio::Happened::LinkUp => wlanfm::Happened::LinkUp, radio::Happened::LinkDown => wlanfm::Happened::LinkDown };
    let cause = match h.cause {
        radio::Cause::None => wlanfm::Cause::None, radio::Cause::Left => wlanfm::Cause::Left, radio::Cause::NotFound => wlanfm::Cause::NotFound,
        radio::Cause::Refused => wlanfm::Cause::Refused, radio::Cause::Handshake => wlanfm::Cause::Handshake,
        radio::Cause::Deauthenticated => wlanfm::Cause::Deauthenticated, radio::Cause::Disassociated => wlanfm::Cause::Disassociated,
        radio::Cause::Lost => wlanfm::Cause::Lost, radio::Cause::Timeout => wlanfm::Cause::Timeout,
    };
    wlanfm::Event { happened, bssid: mac64(&h.bssid), channel: h.channel, cause, reason: h.reason }
}

fn wipe(bytes: &mut [u8]) {
    use zeroize::Zeroize;
    bytes.zeroize();
}

/// `irq`: the controller's line, bound to SLOT_SERVICE, so that a request and the chip's interrupt end the same wait.
pub fn run<S: Sdio>(mut radio: Radio<S>, irq: Option<Irq>) -> ! {
    say(format_args!("SERVING idl/wlanfm.wit {}.{}.{} ON SLOT_SERVICE, THE WPA2 EXCHANGE ON THE HOST", wlanfm::VERSION.0, wlanfm::VERSION.1, wlanfm::VERSION.2));
    let mut scratch = [0u8; wlanfm::REQUEST_MAX];
    let mut frame = [0u8; data::FRAME_MAX];
    let mut waiters: [Option<wire::Call>; WAITERS] = [const { None }; WAITERS];
    let mut failures = 0u32;
    let mut line = Line::new(irq.is_some());
    let mut said = 0u64;
    loop {
        // With no room for another read the chip keeps what it has, and its line would ring for nothing.
        let listening = line.listening() && radio.room();
        if listening { radio.listen(true); }
        let received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, if listening { line.wait_ms() } else { crate::line::POLL_MS }.min(radio.due_ms().unwrap_or(u32::MAX)));
        // Kept back before the line is acknowledged: the chip holds it until what it has is read.
        if listening { radio.listen(false); }
        let rang = received.as_ref().is_ok_and(|r| r.irq.is_some());
        if rang { if let Some(irq) = &irq { let _ = irq.ack(); } }
        let mut read = 0;
        for _ in 0..PUMPS {
            match radio.pump() {
                Ok(true) => read += 1,
                Ok(false) => break,
                Err(refusal) => {
                    failures += 1;
                    if failures.is_power_of_two() { say(format_args!("THE CHIP NOT READ ({} SO FAR): {:?}", failures, refusal)); }
                    break;
                }
            }
        }
        line.after(if rang { Woken::Rang } else if received.is_ok() { Woken::Asked } else { Woken::Period }, read);
        let minute = mind::time::monotonic_ns() / 60_000_000_000;
        if irq.is_some() && minute > said && minute.is_power_of_two() {
            said = minute;
            say(format_args!("THE CHIP'S LINE BY MINUTE {}: {} INTERRUPTS, {} WITH NOTHING TO READ, {} TIMES THE PERIOD FOUND SOMETHING WITHOUT ONE, {} TIMES NOT LISTENED TO", minute, line.rang, line.empty, line.missed, line.deaf));
            let (most, dropped, bare, aggregates) = radio.received();
            say(format_args!("RECEIVED BY MINUTE {}: AT MOST {} FRAMES WAITED FOR THE STATION, {} DROPPED, {} AGGREGATES TAKEN APART, {} FRAMES WITHOUT PROTECTION NOT TAKEN", minute, most, dropped, aggregates, bare));
            let (order, rate) = radio.order();
            say(format_args!("ORDER BY MINUTE {}: {} FRAMES WAITED FOR ONE BEFORE THEM, {} GIVEN UP, {} CAME LATE, {} TWICE; THE LAST ONE CAME AS {:?}", minute, order.waited, order.missing, order.late, order.twice, rate));
        }
        let (events, frames) = radio.waiting();
        if events + frames > 0 { for call in waiters.iter_mut().filter_map(Option::take) { let _ = wlanfm::reply_wait(call, frames as u32); } }
        let Ok(request) = received else { continue };
        if rang { continue; }
        let (request, call) = match wlanfm::decode(&request, RECEIVED_CAP, &mut scratch) {
            Ok(decoded) => decoded,
            Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; }
        };
        let _ = match request {
            wlanfm::Request::Info => wlanfm::reply_info(call, Ok(&info(&radio.info()))),
            wlanfm::Request::Scan { channels } => {
                let started = radio.scan(channels.as_slice());
                if let Err(refusal) = started { say(format_args!("SCAN OF {} CHANNELS REFUSED: {:?}", channels.as_slice().len(), refusal)); }
                wlanfm::reply_scan(call, started.map_err(error))
            }
            wlanfm::Request::Results { from } => {
                let mut found = [radio::NO_BSS; 16];
                match radio.results(from, &mut found) {
                    Ok(n) => {
                        let mut out: List<wlanfm::Heard, 16> = List::default();
                        for b in &found[..n] { out.push(heard(b)); }
                        wlanfm::reply_results(call, Ok(out.as_slice()))
                    }
                    Err(refusal) => wlanfm::reply_results(call, Err(error(refusal))),
                }
            }
            wlanfm::Request::Join { ssid, bssid, channel, security, pmk } => {
                let kind = match security {
                    wlanfm::Security::Open => radio::Security::Open, wlanfm::Security::Wpa2Psk => radio::Security::Wpa2Psk,
                    wlanfm::Security::Wpa2PskTkipGroup => radio::Security::Wpa2PskTkipGroup,
                };
                let mut key = zeroize::Zeroizing::new([0u8; 32]);
                let joined = match (kind, pmk.len()) {
                    (radio::Security::Open, _) => radio.join(ssid.as_slice(), mac6(bssid), channel, kind, &key),
                    (_, 32) => { key.copy_from_slice(pmk); radio.join(ssid.as_slice(), mac6(bssid), channel, kind, &key) }
                    _ => Err(radio::Refusal::Invalid),
                };
                say(format_args!("JOIN AT {:012x} ON CHANNEL {}, {:?}: {:?}", bssid, channel, kind, joined));
                wipe(&mut scratch);
                wlanfm::reply_join(call, joined.map_err(error))
            }
            wlanfm::Request::Leave => wlanfm::reply_leave(call, radio.leave().map_err(error)),
            wlanfm::Request::Event => match radio.event() {
                Ok(h) => {
                    say(format_args!("TO THE STATION: {:?} {:012x} ON CHANNEL {}, CAUSE {:?}, REASON {}", h.happened, mac64(&h.bssid), h.channel, h.cause, h.reason));
                    wlanfm::reply_event(call, Ok(&happening(&h)))
                }
                Err(refusal) => wlanfm::reply_event(call, Err(error(refusal))),
            },
            wlanfm::Request::Send { frame } => wlanfm::reply_send(call, radio.send(frame).map_err(error)),
            wlanfm::Request::Receive => match radio.receive(&mut frame) {
                Ok(n) => wlanfm::reply_receive(call, Ok(&frame[..n])),
                Err(refusal) => wlanfm::reply_receive(call, Err(error(refusal))),
            },
            wlanfm::Request::Wait => {
                let (events, frames) = radio.waiting();
                if events + frames > 0 { wlanfm::reply_wait(call, frames as u32) } else {
                    let mut call = call;
                    match waiters.iter_mut().find(|w| w.is_none()) {
                        Some(slot) if call.defer().is_ok() => { *slot = Some(call); Ok(()) }
                        _ => wlanfm::reply_wait(call, 0),
                    }
                }
            }
            wlanfm::Request::SetCountry { code, limits } => {
                let mut list = [(0u8, 0u8, false); 64];
                for (k, l) in limits.as_slice().iter().enumerate() { list[k] = (l.channel, l.eirp, l.listen); }
                let applied = radio.set_country(&list[..limits.as_slice().len()]);
                say(format_args!("COUNTRY {} FROM THE STATION: {} LIMITS, {} LISTEN-ONLY: {}", code.as_str(), limits.as_slice().len(),
                    limits.as_slice().iter().filter(|l| l.listen).count(), if applied.is_ok() { "CHANNELS SET" } else { "REFUSED" }));
                wlanfm::reply_set_country(call, applied.map(|now| info(&now)).as_ref().map_err(|&refusal| error(refusal)))
            }
        };
    }
}
