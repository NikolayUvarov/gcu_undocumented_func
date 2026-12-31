// The gauge and policy run in different processes with disjoint grants.
use crate::dw_i2c::{DwI2c, RegBus};
use crate::low_charge::{LowCharge, Source, State};
use crate::reading::{Gauge, Reading, POLL_MS};
use crate::{api, jr510_pmic, wire, Endpoint, RECEIVED};
use mind::abi::{CAP_KIND_MMIO, SLOT_BATTERY, SLOT_DEV0, SLOT_DEV1, SLOT_LIFECYCLE};
use mind::dev::{cap_info, Mmio};

struct Registers(Mmio);
impl RegBus for Registers {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value); }
}

fn now() -> u64 { mind::time::uptime_ms() as u64 }

fn supply(previous: &mut Option<api::Supply>) -> api::Supply {
    let rt = wire::with_timeout(120, || mind::idl::pmic::read(Endpoint(SLOT_DEV1), 0, jr510_pmic::PON_RT));
    let raw = rt.ok().and_then(Result::ok);
    let source = match raw.and_then(jr510_pmic::cable) {
        None => api::Supply::Unknown,
        Some(true) => api::Supply::External,
        Some(false) => api::Supply::Battery,
    };
    if *previous != Some(source) {
        mind::println!("[BATTERY] SUPPLY {:?}, PON_RT 0x810 {:?}", source, raw);
        *previous = Some(source);
    }
    source
}

pub fn reader() {
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { return; }
    let Ok(mmio) = Mmio::map(SLOT_DEV0) else { return };
    if mmio.len() != 4096 { return; }
    let mut bus = match DwI2c::start_gauge(Registers(mmio)) {
        Ok(bus) => bus,
        Err(e) => { mind::println!("[BATTERY] I2C6 REFUSED {:?}", e); return; }
    };
    let mut gauge = Gauge::default();
    let mut shown = None;
    let mut previous_supply = None;
    let mut due = 0;
    loop {
        let t = now();
        let value = gauge.poll(&mut bus, t);
        if t >= due {
            due = t.saturating_add(POLL_MS);
            let percent = value.map(|r| r.percent);
            if percent != shown || shown.is_none() && t < POLL_MS {
                match value {
                    Some(r) => mind::println!("[BATTERY] SH366101 {}% {} MV", r.percent, r.millivolts),
                    None => mind::println!("[BATTERY] SH366101 UNAVAILABLE"),
                }
                shown = percent;
            }
        }
        let wait = due.saturating_sub(now()).clamp(1, POLL_MS) as u32;
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED, wait) else { continue };
        if !request.is_call { continue; }
        let _ = match api::decode(&request, RECEIVED) {
            Err(reason) => wire::reject(reason),
            Ok((api::Request::Status, call)) => api::reply_status(call, Err(api::Error::SampleOnly)),
            Ok((api::Request::Sample, call)) => {
                // A call arriving at the poll boundary must see the new result, including errors.
                let t = now();
                let sample = gauge.poll(&mut bus, t);
                if t >= due { due = t.saturating_add(POLL_MS); }
                let source = supply(&mut previous_supply);
                let data = sample.and_then(|r| r.fresh(now())).map(|r| api::SampleData {
                    sampled_ms: r.sampled_ms, percent: r.percent, millivolts: r.millivolts,
                    supply: source, filling: api::Filling::Unknown,
                });
                api::reply_sample(call, data.as_ref().ok_or(api::Error::Unavailable))
            }
        };
    }
}

pub fn supervise() {
    let mut policy = LowCharge::default();
    let mut prior = State::Clear;
    loop {
        let sample = wire::with_timeout(600, || api::sample(Endpoint(SLOT_BATTERY))).ok().and_then(Result::ok);
        let source = match sample.as_ref().map(|s| s.supply) {
            Some(api::Supply::External) => Source::External,
            Some(api::Supply::Battery) => Source::Battery,
            _ => Source::Unknown,
        };
        let level = sample.map(|s| Reading { sampled_ms: s.sampled_ms, percent: s.percent, millivolts: s.millivolts });
        let state = policy.observe(now(), level, source);
        if state != prior {
            match state {
                State::Countdown(ms) if matches!(prior, State::Countdown(_)) && ms > 1000 => {}
                State::Countdown(ms) => mind::println!("[BATTERY] CRITICAL: PLUG IN WITHIN {} S", ms.div_ceil(1000)),
                _ => mind::println!("[BATTERY] LOW CHARGE {:?}", state),
            }
            prior = state;
        }
        if let (State::RequestShutdown, Some(r)) = (state, level) {
            let sent = wire::with_timeout(8000, || mind::idl::init::power_off_low_charge(Endpoint(SLOT_LIFECYCLE), r.sampled_ms));
            mind::println!("[BATTERY] LOW CHARGE REQUEST {:?}", sent);
            match sent {
                Ok(Ok(())) | Ok(Err(mind::idl::init::Error::Stopped)) => loop { mind::time::sleep(60_000); },
                _ => policy.declined(),
            }
        }
        mind::time::sleep(1000);
    }
}
