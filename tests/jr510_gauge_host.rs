// The SH366101 read boundary on the frost handset (100005-KRN-0408).
#![allow(dead_code)]
#[path = "../jr510_accel/src/dw_i2c.rs"]
mod dw_i2c;
#[path = "../jr510_gauge/src/reading.rs"]
mod reading;

use reading::{Gauge, Reading};

#[derive(Default)]
struct Bus {
    voltage: Option<u16>,
    level: Option<u16>,
    words: Vec<u8>,
}

impl dw_i2c::I2cBus for Bus {
    type Fault = ();
    fn transfer(&mut self, address: u8, write: &[u8], out: &mut [u8]) -> Result<(), ()> {
        assert_eq!((address, write.len(), out.len()), (0x55, 1, 2));
        self.words.push(write[0]);
        let word = match write {
            [4] => self.voltage,
            [0x1c] => self.level,
            _ => panic!("unexpected gauge command"),
        }
        .ok_or(())?;
        out.copy_from_slice(&word.to_le_bytes());
        Ok(())
    }
}

fn online() -> Bus {
    Bus {
        voltage: Some(3800),
        level: Some(69),
        ..Bus::default()
    }
}

#[test]
fn bounded_charge_and_voltage_are_little_endian() {
    for (mv, level) in [(2000, 0), (5000, 100), (3901, 69)] {
        let mut bus = Bus {
            voltage: Some(mv),
            level: Some(level),
            ..Bus::default()
        };
        assert_eq!(
            Gauge::default().poll(&mut bus, 8),
            Some(Reading {
                percent: level as u8,
                millivolts: mv,
                sampled_ms: 8
            })
        );
        assert_eq!(bus.words, [4, 0x1c]);
    }
}

#[test]
fn reject_missing_voltage_before_asking_for_a_level() {
    for voltage in [None, Some(0), Some(1999), Some(5001), Some(u16::MAX)] {
        let mut bus = Bus {
            voltage,
            ..online()
        };
        assert_eq!(Gauge::default().poll(&mut bus, 0), None);
        assert_eq!(bus.words, [4]);
    }
}

#[test]
fn reject_both_bytes_of_an_invalid_level_and_drop_old_values() {
    for level in [None, Some(101), Some(256), Some(0x0145), Some(u16::MAX)] {
        let (mut bus, mut gauge) = (online(), Gauge::default());
        assert!(gauge.poll(&mut bus, 0).is_some());
        bus.level = level;
        assert_eq!(gauge.poll(&mut bus, 5000), None);
        bus.level = Some(50);
        assert_eq!(gauge.poll(&mut bus, 9999), None);
        assert_eq!(bus.words, [4, 0x1c, 4, 0x1c]);
        assert_eq!(gauge.poll(&mut bus, 10000).unwrap().percent, 50);
    }
}

#[test]
fn polling_every_millisecond_cannot_extend_a_sample() {
    let (mut bus, mut gauge) = (online(), Gauge::default());
    let r = gauge.poll(&mut bus, 10).unwrap();
    for now in 11..5010 {
        assert_eq!(gauge.poll(&mut bus, now), Some(r));
    }
    assert_eq!(bus.words, [4, 0x1c]);
    assert_eq!(r.fresh(10009), Some(r));
    assert_eq!(r.fresh(10010), None);
    assert_eq!(r.fresh(9), None);
    assert_eq!(gauge.poll(&mut bus, 5010).unwrap().sampled_ms, 5010);
}

#[test]
fn loss_of_clock_drops_a_reading_without_rearming_the_bus() {
    let (mut bus, mut gauge) = (online(), Gauge::default());
    gauge.poll(&mut bus, 7).unwrap();
    gauge.invalidate();
    assert_eq!(gauge.poll(&mut bus, 8), None);
    assert_eq!(bus.words, [4, 0x1c]);
    gauge.poll(&mut bus, 5007).unwrap();
    assert_eq!(gauge.poll(&mut bus, 5), None);
    assert_eq!(gauge.poll(&mut bus, 5008), None);
    assert_eq!(bus.words.len(), 4);
    bus.voltage = None;
    assert_eq!(gauge.poll(&mut bus, 10007), None);
    assert_eq!(gauge.poll(&mut bus, 10008), None);
    assert_eq!(bus.words.len(), 5);
}

#[path = "../common/jr510_pmic.rs"]
mod jr510_pmic;
#[path = "../jr510_gauge/src/low_charge.rs"]
mod low_charge;

use low_charge::{LowCharge, Source, State};

fn at(sampled_ms: u64, percent: u8) -> Option<Reading> {
    Some(Reading { percent, sampled_ms, millivolts: 3800 })
}

fn pending() -> LowCharge {
    let mut p = LowCharge::default();
    assert_eq!(p.observe(0, at(0, 3), Source::Battery), State::VeryLow);
    for t in (5000..35000).step_by(5000) {
        assert_eq!(p.observe(t, at(t, 2), Source::Battery), State::Countdown(35000 - t));
    }
    p
}

#[test]
fn critical_level_needs_live_distinct_samples_and_one_commit() {
    let mut p = pending();
    assert_eq!(p.observe(35000, at(30000, 2), Source::Battery), State::WaitingForSample);
    assert_eq!(p.observe(35000, at(35000, 0), Source::Battery), State::RequestShutdown);
    assert_eq!(p.observe(40000, at(40000, 0), Source::Battery), State::WaitingForSample);
}

#[test]
fn every_level_has_an_explicit_warning_and_power_cancels() {
    for n in 0..=255 {
        let expected = match n {
            0..=5 => State::VeryLow,
            6..=10 => State::Low,
            11..=100 => State::Clear,
            _ => State::Unknown,
        };
        let mut p = LowCharge::default();
        assert_eq!(p.observe(0, at(0, n), Source::Battery), expected);
        assert_eq!(p.observe(0, at(0, n), Source::External), State::Clear);
    }
}

#[test]
fn a_fault_a_plug_or_recovery_cancels_even_at_the_deadline() {
    for (charge, source, expected) in [
        (at(35000, 0), Source::External, State::Clear),
        (None, Source::Unknown, State::Unknown),
        (at(35000, 4), Source::Battery, State::VeryLow),
        (at(35000, 101), Source::Battery, State::Unknown),
        (at(25000, 2), Source::Battery, State::Unknown),
        (at(35001, 2), Source::Battery, State::Unknown),
        (at(30000, 1), Source::Battery, State::Unknown),
        (None, Source::Battery, State::Unknown),
    ] {
        let mut p = pending();
        assert_eq!(p.observe(35000, charge, source), expected);
        assert_eq!(p.observe(40000, at(40000, 1), Source::Battery), State::VeryLow);
        assert_eq!(p.observe(45000, at(45000, 1), Source::Battery), State::Countdown(30000));
    }
}

#[test]
fn never_count_cached_or_interrupted_readings() {
    let mut p = LowCharge::default();
    for t in 0..10000 {
        assert_eq!(p.observe(t, at(0, 2), Source::Battery), State::VeryLow);
    }
    assert_eq!(p.observe(10000, at(10000, 2), Source::Battery), State::VeryLow);
    assert_eq!(p.observe(14999, at(14999, 2), Source::Battery), State::Unknown);
    assert_eq!(pending().observe(40000, at(40000, 0), Source::Battery), State::VeryLow);
}

#[test]
fn unknown_supply_is_not_an_unknown_charge() {
    let mut p = LowCharge::default();
    for t in (0..35000).step_by(5000) {
        assert_ne!(p.observe(t, at(t, 2), Source::Unknown), State::RequestShutdown);
    }
    assert_eq!(p.observe(35000, at(35000, 2), Source::Unknown), State::RequestShutdown);
    assert_eq!(pending().observe(35000, None, Source::Unknown), State::Unknown);
    assert_eq!(pending().observe(35000, Some(Reading { percent: 1, millivolts: 0, sampled_ms: 35000 }), Source::Unknown), State::Unknown);
}

#[test]
fn a_bus_error_during_countdown_invalidates_the_decision() {
    let (mut bus, mut gauge, mut p) = (online(), Gauge::default(), LowCharge::default());
    bus.level = Some(3);
    for t in (0..35000).step_by(5000) {
        p.observe(t, gauge.poll(&mut bus, t), Source::Battery);
    }
    bus.voltage = None;
    assert_eq!(p.observe(35000, gauge.poll(&mut bus, 35000), Source::Battery), State::Unknown);
    bus.voltage = Some(3690);
    assert_eq!(p.observe(40000, gauge.poll(&mut bus, 40000), Source::Battery), State::VeryLow);
}

#[test]
fn no_timer_wrap_or_backwards_clock_can_trigger_shutdown() {
    let mut p = pending();
    assert_eq!(p.observe(34000, at(30000, 2), Source::Battery), State::Countdown(1000));
    assert_eq!(p.observe(33000, at(30000, 2), Source::Battery), State::Unknown);
    assert_eq!(p.observe(35000, at(35000, 0), Source::Battery), State::VeryLow);
    let mut p = LowCharge::default();
    let t = u64::MAX - 5000;
    assert_eq!(p.observe(t, at(t, 0), Source::Battery), State::VeryLow);
    assert_eq!(p.observe(u64::MAX, at(u64::MAX, 0), Source::Battery), State::Unknown);
}

#[test]
fn every_plug_interrupts_the_grace_even_without_a_new_reading() {
    for time in (5000..35000).step_by(1000) {
        let mut p = LowCharge::default();
        let prev = time / 5000 * 5000;
        for t in (0..=prev).step_by(5000) {
            p.observe(t, at(t, 3), Source::Battery);
        }
        assert_eq!(p.observe(time, at(prev, 3), Source::External), State::Clear);
        assert_eq!(p.observe(time, at(prev, 3), Source::Battery), State::VeryLow);
        for t in ((prev + 5000)..=35000).step_by(5000) {
            assert_ne!(p.observe(t, at(t, 2), Source::Battery), State::RequestShutdown);
        }
    }
}

#[test]
fn failed_second_check_rearms_only_after_two_new_samples_and_another_grace() {
    for supply in [Source::Battery, Source::External, Source::Unknown] {
        let mut p = pending();
        assert_eq!(p.observe(35000, at(35000, 1), Source::Battery), State::RequestShutdown);
        p.declined();
        assert_ne!(p.observe(35100, at(35000, 1), supply), State::RequestShutdown);
        assert_eq!(p.observe(40000, at(40000, 1), Source::Battery), State::VeryLow);
        for t in (45000..75000).step_by(5000) {
            assert_eq!(p.observe(t, at(t, 1), Source::Battery), State::Countdown(75000 - t));
        }
        assert_eq!(p.observe(75000, at(75000, 1), Source::Battery), State::RequestShutdown);
    }
}

#[path = "../init/src/power.rs"]
mod power;

#[test]
fn plugging_in_during_the_last_second_or_at_inits_supply_check_prevents_prepare() {
    for percent in 0..=3 {
        for plug in 34000..=35600 {
            let mut p = LowCharge::default();
            let mut attempted = false;
            let mut requests = 0;
            for t in (0..=40000).step_by(1000) {
                let source = if t >= plug { Source::External } else { Source::Battery };
                let sampled = t / 5000 * 5000;
                if p.observe(t, at(sampled, percent), source) != State::RequestShutdown {
                    continue;
                }
                assert_eq!(t, 35000);
                requests += 1;
                // Model a supply read at the end of init's 600 ms sample budget.
                let now = t + 600;
                if power::critical(now, sampled, sampled, percent, 3500, plug <= now) {
                    power::begin_prepare(true, &mut attempted);
                } else {
                    p.declined();
                }
            }
            assert_eq!(requests, usize::from(plug > 35000));
            assert!(!attempted);
        }
    }
}
