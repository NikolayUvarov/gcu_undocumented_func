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
