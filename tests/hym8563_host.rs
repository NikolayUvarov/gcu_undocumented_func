// 205-DRV-0143. Exercise the register protocol against an addressed adapter with deliberate bus faults.
#![cfg_attr(not(test), no_std)]
#![allow(dead_code)]

mod ipc {
    pub struct Endpoint;
    impl Endpoint { pub const RTC: Self = Self; }
}
mod idl {
    pub mod rtc {
        use crate::ipc::Endpoint;
        pub struct Offset { pub west: bool, pub minutes: u32 }
        pub enum Error { Unavailable }
        pub fn now(_: Endpoint) -> Result<Option<u32>, ()> { unreachable!() }
        pub fn date(_: Endpoint) -> Result<Option<u32>, ()> { unreachable!() }
        pub fn zone(_: Endpoint) -> Result<Offset, ()> { unreachable!() }
        pub fn set_zone(_: Endpoint, _: &Offset) -> Result<Result<(), Error>, ()> { unreachable!() }
    }
}
mod time { pub fn monotonic_ns() -> u64 { unreachable!() } }
#[path = "../libmind/src/wallclock.rs"]
mod wallclock;
#[path = "../libmind/src/rtc.rs"]
mod rtc;
mod civil { pub use crate::rtc::{civil_from_days, days_from_civil}; }
#[path = "../rtc/src/hym8563.rs"]
pub mod hym8563;

#[path = "../rtc/src/a733.rs"]
mod a733;
#[path = "../rtc/src/memory.rs"]
mod memory;

#[cfg(test)]
mod tests {
    use super::hym8563::{read, set, Bus, Error};
    use super::civil::days_from_civil;

    // An independent literal sample of a Thursday and a Sunday, in register order.
    const LEAP: [u8; 7] = [0x57, 0x13, 0x21, 0x29, 4, 2, 0x24];
    const NEXT: [u8; 7] = [0, 0, 0, 0x01, 0, 0x03, 0x26];
    fn day(y: u32, m: u32, d: u32) -> u32 { days_from_civil(y, m, d).unwrap() }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Fault { Nack, Timeout }

    #[derive(Default)]
    struct Model {
        reg: [u8; 16],
        transfers: usize,
        writes: Vec<Vec<u8>>,
        snapshots: Vec<[u8; 7]>,
        fail_at: usize,
        short_at: usize,
        omit_at: usize,
        next_tick: Option<[u8; 7]>,
    }

    impl Model {
        fn running() -> Self {
            let mut bus = Self::default();
            bus.reg[2..9].copy_from_slice(&LEAP);
            bus.reg[9..].fill(0xad);
            bus
        }
        fn step(&mut self, n: usize, err: Fault) -> Result<usize, Fault> {
            self.transfers += 1;
            if self.transfers == self.fail_at { return Err(err); }
            Ok(if self.transfers == self.short_at { n-1 } else { n })
        }
    }

    impl Bus for Model {
        type Error = Fault;
        fn write(&mut self, addr: u8, data: &[u8]) -> Result<usize, Fault> {
            assert_eq!(addr, 0x51);
            assert!(matches!(data, [0, 0 | 0x20] | [2, _, _, _, _, _, _, _]));
            if data[0] == 2 { assert_eq!(self.reg[0], 0x20); }
            self.writes.push(data.to_vec());
            let n = self.step(data.len(), Fault::Nack)?;
            if self.transfers != self.omit_at {
                let offset = data[0] as usize;
                self.reg[offset..offset+n-1].copy_from_slice(&data[1..n]);
                if data == [0, 0] {
                    if let Some(next) = self.next_tick.take() { self.reg[2..9].copy_from_slice(&next); }
                }
            }
            Ok(n)
        }
        fn write_read(&mut self, addr: u8, reg: u8, dst: &mut [u8]) -> Result<usize, Fault> {
            assert_eq!((addr, reg), (0x51, 0));
            assert!(matches!(dst.len(), 1 | 9));
            let n = self.step(dst.len(), Fault::Timeout)?;
            if dst.len() == 9 && !self.snapshots.is_empty() {
                self.reg[2..9].copy_from_slice(&self.snapshots.remove(0));
            }
            self.reg[1] ^= 0x0c; // Alarm and timer flags change independently.
            dst[..n].copy_from_slice(&self.reg[..n]);
            Ok(n)
        }
    }

    #[test]
    fn late_peer_and_read_failure_each_report_once_with_independent_backoff() {
        let mut seed = super::a733::Seed::new();
        let second = 1_000_000_000;
        assert!(seed.failed(0, true));
        assert!(!seed.failed(second, true));
        assert!(seed.due(2 * second));
        assert!(seed.failed(2 * second, false));
        assert!(!seed.due(32 * second - 1));
        assert!(seed.due(32 * second));
        assert!(!seed.failed(32 * second, false));
        assert!(!seed.failed(62 * second, true));
        assert!(seed.due(63 * second));
    }

    #[test]
    fn late_bus_seeds_once_then_counts_time_without_writes() {
        let mut seed = super::a733::Seed::new();
        let mut bus = Model::running();
        assert!(seed.due(0));
        assert!(seed.failed(0, true));
        assert!(!seed.due(999_999_999));
        assert!(seed.due(1_000_000_000));
        let initial = seed.sample(&mut bus, || 1_000_000_000).unwrap();
        assert_eq!(initial, (day(2024, 2, 29), 21 * 3600 + 13 * 60 + 57));
        assert!(!seed.due(2_000_000_000));
        assert_eq!(seed.clock.read(6_000_000_000), Some((initial.0, initial.1 + 5)));
        assert_eq!(bus.transfers, 2);
        assert!(bus.writes.is_empty());
    }

    #[test]
    fn low_voltage_does_not_seed_and_operator_time_wins() {
        let mut seed = super::a733::Seed::new();
        let mut bus = Model::running();
        bus.reg[2] |= 128;
        assert_eq!(seed.sample(&mut bus, || 0), Err(Error::LowVoltage));
        assert_eq!(seed.clock.read(0), None);
        assert!(seed.failed(0, false));
        assert!(!seed.due(29_000_000_000));
        assert!(seed.due(30_000_000_000));
        assert!(!seed.set(0, 86400, 0));
        assert!(seed.set(1000, 1234, 31_000_000_000));
        assert!(!seed.due(32_000_000_000));
        assert_eq!(seed.clock.read(32_000_000_000), Some((1000, 1235)));
        assert!(bus.writes.is_empty());
    }

    #[test]
    fn reads_a_valid_calendar_without_writes() {
        let mut bus = Model::running();
        bus.reg[3] |= 0x80;
        bus.reg[4] |= 0xc0;
        bus.reg[5] |= 0xc0;
        bus.reg[6] |= 0xf8;
        bus.reg[7] |= 0x60;
        assert_eq!(read(&mut bus), Ok((day(2024, 2, 29), 76_437)));
        assert!(bus.writes.is_empty());
        assert_eq!(bus.transfers, 2);
    }

    #[test]
    fn refuses_stopped_test_or_voltage_loss_even_if_calendar_looks_valid() {
        for (offset, bit, why) in [(0, 0x20, Error::Stopped), (0, 0x80, Error::TestMode),
                                   (0, 8, Error::TestMode), (2, 0x80, Error::LowVoltage)] {
            let mut bus = Model::running();
            bus.reg[offset] |= bit;
            assert_eq!(read(&mut bus), Err(why));
            assert_eq!(bus.transfers, 1);
            assert!(bus.writes.is_empty());
        }
    }

    #[test]
    fn refuses_invalid_bcd_impossible_dates_and_the_wrong_century() {
        for (offset, value) in [(2, 0x0a), (2, 0x60), (3, 0x60), (4, 0x24), (5, 0), (5, 0x30),
                                (6, 7), (7, 0x82), (7, 0), (7, 0x13), (8, 0x23), (8, 0xfa)] {
            let mut bus = Model::running();
            bus.reg[offset] = value;
            assert_eq!(read(&mut bus), Err(Error::InvalidCalendar), "{offset} {value:02x}");
        }
    }

    #[test]
    fn discards_a_torn_sample_at_midnight_and_limits_retries() {
        let mut bus = Model::running();
        bus.snapshots = vec![[0x59, 0, 0, 1, 0, 3, 0x26], NEXT, NEXT];
        assert_eq!(read(&mut bus), Ok((day(2026, 3, 1), 0)));
        assert_eq!(bus.transfers, 3);
        let mut bus = Model::running();
        bus.snapshots = vec![LEAP, NEXT, LEAP];
        assert_eq!(read(&mut bus), Err(Error::Unstable));
        assert_eq!(bus.transfers, 3);
    }

    #[test]
    fn refuses_an_out_of_range_set_before_any_transfer() {
        let mut bus = Model::running();
        for (date, time) in [(36_525, 0), (0, 86_400), (u32::MAX, 1), (1, u32::MAX)] {
            assert_eq!(set(&mut bus, date, time), Err(Error::Range));
        }
        assert_eq!(bus.transfers, 0);
    }

    #[test]
    fn reinitialises_a_reset_calendar_without_writing_alarms_or_clock_output() {
        let mut bus = Model::running();
        bus.reg[0] = 8;
        bus.reg[2] |= 0x80;
        assert_eq!(set(&mut bus, 0, 0), Ok(()));
        assert_eq!(bus.writes, [vec![0, 0x20], vec![2, 0, 0, 0, 1, 6, 1, 0], vec![0, 0]]);
        assert_eq!(&bus.reg[9..], &[0xad; 7]);
        assert_eq!(set(&mut bus, 36_524, 86_399), Ok(()));
        assert_eq!(&bus.reg[2..9], &[0x59, 0x59, 0x23, 0x31, 4, 0x12, 0x99]);
    }

    #[test]
    fn allows_one_forward_tick_including_the_next_day() {
        let mut bus = Model::running();
        bus.next_tick = Some(NEXT);
        assert_eq!(set(&mut bus, day(2026, 2, 28), 86_399), Ok(()));
        for time in [86_398, 86_397] {
            bus.next_tick = Some(NEXT);
            assert_eq!(set(&mut bus, day(2026, 2, 28), time), Err(Error::Verify));
        }
        bus.next_tick = Some(LEAP);
        assert_eq!(set(&mut bus, day(2026, 2, 28), 0), Err(Error::Verify));
    }

    #[test]
    fn propagates_bus_and_short_transfers_at_every_stage() {
        for i in 1..=7 {
            let mut bus = Model::running();
            bus.fail_at = i;
            let fault = if matches!(i, 1 | 3 | 5) { Fault::Nack } else { Fault::Timeout };
            assert_eq!(set(&mut bus, 1, 0), Err(Error::Bus(fault)));
            assert_eq!(bus.transfers, i);
            let mut bus = Model::running();
            bus.short_at = i;
            assert_eq!(set(&mut bus, 1, 0), Err(Error::ShortTransfer));
            assert_eq!(bus.transfers, i);
            if i == 3 {
                assert_eq!(read(&mut bus), Err(Error::Stopped));
                assert_eq!(set(&mut bus, 1, 0), Ok(()));
            }
        }
    }

    #[test]
    fn an_ack_without_the_requested_change_is_insufficient() {
        for (i, why) in [(1, Error::Verify), (3, Error::Verify), (5, Error::Stopped)] {
            let mut bus = Model::running();
            bus.omit_at = i;
            assert_eq!(set(&mut bus, 1, 0), Err(why));
            if i != 5 { assert!(!bus.writes.contains(&vec![0, 0])); }
        }
    }

    #[test]
    fn all_dates_in_the_service_century_round_trip() {
        let mut bus = Model::running();
        for date in 0..=36_524 {
            let time = (date * 7001) % 86_400;
            bus.writes.clear();
            assert_eq!(set(&mut bus, date, time), Ok(()));
            assert_eq!(read(&mut bus), Ok((date, time)));
        }
    }
}
