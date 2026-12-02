//! The Allwinner RTC of the H5 and the H616 (rtc/src/sunxi.rs, 100004-MOB-0016) against a model of its registers written
//! from their user manuals' RTC chapters: the time and date read and set, through each access bit; the date across a
//! month's and a year's end, the H5's leap year bit kept right; a time past what the registers hold refused; and no time
//! answered until one is set after the RTC's power came. The 32 kHz source selected at the start (100004-MOB-0021): the
//! H5's crystal under its key, the H616's RC calibrated against HOSC, the RC kept when they fail, the time kept across the
//! change. And rtc's clock in memory, for no device (rtc/src/memory.rs).
#[allow(dead_code)]
mod ipc { #[derive(Clone, Copy)] pub struct Endpoint(pub usize); impl Endpoint { pub const RTC: Endpoint = Endpoint(2); } }
// libmind/src/rtc.rs's calls to the rtc service, which these tests do not make.
#[allow(dead_code)]
mod idl {
    pub mod rtc {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Offset { pub west: bool, pub minutes: u32 }
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Error { Rights, Invalid, Unavailable }
        pub fn now(_: crate::ipc::Endpoint) -> Result<Option<u32>, ()> { Ok(None) }
        pub fn date(_: crate::ipc::Endpoint) -> Result<Option<u32>, ()> { Ok(None) }
        pub fn zone(_: crate::ipc::Endpoint) -> Result<Offset, ()> { Ok(Offset { west: false, minutes: 0 }) }
        pub fn set_zone(_: crate::ipc::Endpoint, _: &Offset) -> Result<Result<(), Error>, ()> { Ok(Ok(())) }
    }
}
#[allow(dead_code)]
mod time { pub fn monotonic_ns() -> u64 { 0 } }
#[path = "../libmind/src/wallclock.rs"]
#[allow(dead_code)]
mod wallclock;
#[path = "../libmind/src/rtc.rs"]
#[allow(dead_code)]
mod rtc;
mod civil { pub use crate::rtc::{civil_from_days, days_from_civil}; }
#[path = "../rtc/src/sunxi.rs"]
#[allow(dead_code)]
mod sunxi;
#[path = "../rtc/src/memory.rs"]
mod memory;

use sunxi::*;

const PAUSES_A_SECOND: u32 = 200; // the driver's pause is 5 ms

fn day(year: u32, month: u32, day: u32) -> u32 { rtc::days_from_civil(year, month, day).unwrap() }
fn leap(year: u32) -> bool { year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) }

// The RTC as the manuals describe it. A write to TIME or DATE sets its access bit in LOSC_CTRL, is ignored while that bit
// is set ("cannot be written"), and reaches the counter `latency` pauses later, which then clears the bit (a `deaf`
// counter never takes it, a `stuck` bit never clears). The counters
// advance once a second: the H5's day, month and year fields with February's length from the LEAP bit, which "can not
// set by hardware" and so stays as written; the H616's count of days. GP_DATA_REG7 is 0 at power-on and kept while the
// RTC's power holds, as the counters are; at power-on those are undefined ("UDF").
// The counters count 32768 cycles a second of their 32 kHz source (the H616's 1K counter of RTC_32K/32), whose rate is:
// - the internal RC /32/N, N - 1 in INTOSC_CLK_PRESCAL_REG (15 at power-on); the RC here 16.777216 MHz, so 32768 Hz
//   exactly, unless a test sets the Zero 3's;
// - the H5's crystal, once LOSC_SRC_SEL is written 1 with the key 0x16AA in the same write: 32768 Hz if one runs, none if
//   it is absent or dead; an absent one, with LOSC_AUTO_SWT_EN, sends the source back to the RC after DETECT_MS and sets
//   LOSC_AUTO_SWT_PEND (write 1 to clear), and LOSC_SRC_SEL_STA reads the source in use;
// - the H616's RC divided by K once RC CLK SRC SEL is 1: K, read only, is the RC / 32768 with 17 bits of fraction, which
//   the circuit writes 128 ms after it is turned on, if HOSC is there to count against; before, the manual's default.
// The H616's LOSC_CTRL bits but the access bits are reserved: the driver writes none of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Crystal { Absent, Runs, Dead }
const DETECT_MS: u64 = 500;
const DEFAULT_K: u32 = 0x01E8_0000 >> 5; // INTOSC_CLK_AUTO_CALI_REG's default value, as the manual gives it
struct Model {
    kind: Kind,
    date: u32, time: u32, mark: u32,
    busy: u32, pending: Vec<(usize, u32, u32)>, latency: u32, stuck: bool, deaf: bool,
    pauses: usize, writes: Vec<(usize, u32)>, reads: usize, tick_at_read: Option<usize>,
    ms: u64, phase: u64, rc_hz: u64, n1: u32, ctrl: u32,
    crystal: Crystal, fell_back: bool, pend: bool, losc_since: u64,
    cali: u32, k: u32, cal_since: Option<u64>, hosc: bool, wrong_k: Option<u32>,
}

impl Model {
    fn powered(kind: Kind, date: u32, time: u32) -> Model {
        Model { kind, date, time, mark: 0, busy: 0, pending: Vec::new(), latency: 40, stuck: false, deaf: false, pauses: 0, writes: Vec::new(), reads: 0, tick_at_read: None,
                ms: 0, phase: 0, rc_hz: 16_777_216, n1: 15, ctrl: if kind == Kind::Days { 0x4010 } else { 0x4000 },
                crystal: Crystal::Absent, fell_back: false, pend: false, losc_since: 0,
                cali: 0, k: DEFAULT_K, cal_since: None, hosc: true, wrong_k: None }
    }
    // The 32 kHz source's rate in Hz.
    fn source_hz(&self) -> u64 {
        let rc = self.rc_hz / 32 / (self.n1 as u64 + 1);
        match self.kind {
            Kind::Fields if self.ctrl & EXTERNAL != 0 && !self.fell_back => if self.crystal == Crystal::Runs { 32_768 } else { 0 },
            Kind::Days if self.cali & CALIBRATED != 0 => (self.rc_hz << 17) / self.k as u64,
            _ => rc,
        }
    }
    fn month_length(&self) -> u32 {
        let month = (self.date >> 8 & 0xF).clamp(1, 12);
        [31, if self.date & LEAP != 0 { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month as usize - 1]
    }
    // One second of the counters.
    fn tick(&mut self) {
        let (mut hour, mut minute, mut second) = (self.time >> 16 & 0x1F, self.time >> 8 & 0x3F, self.time & 0x3F);
        let mut week = self.time >> 29;
        second += 1;
        if second == 60 { second = 0; minute += 1; }
        if minute == 60 { minute = 0; hour += 1; }
        if hour == 24 {
            hour = 0;
            match self.kind {
                Kind::Days => self.date = (self.date + 1) & 0xFFFF,
                Kind::Fields => {
                    week = (week + 1) % 7;
                    let (mut year, mut month, mut d) = (self.date >> 16 & 0x3F, self.date >> 8 & 0xF, (self.date & 0x1F) + 1);
                    if d > self.month_length() { d = 1; month += 1; }
                    if month > 12 { month = 1; year = (year + 1) & 0x3F; }
                    self.date = self.date & LEAP | year << 16 | month << 8 | d;
                }
            }
        }
        self.time = if self.kind == Kind::Fields { week << 29 } else { 0 } | hour << 16 | minute << 8 | second;
    }
    fn seconds(&mut self, n: u32) { for _ in 0..n { self.tick(); } }
    // A system restart: the RTC's domain keeps its counters and registers.
    fn restart(&mut self) { self.writes.clear(); }
    // Power off and on with no battery: GP_DATA_REG7 back to 0, the counters undefined.
    fn power_cycle(&mut self, date: u32, time: u32) { *self = Model::powered(self.kind, date, time); }
    fn civil(&self) -> Option<((u32, u32, u32), u32)> {
        let days = decode_date(self.kind, self.date)?;
        Some((rtc::civil_from_days(days), decode_time(self.time)?))
    }
}

impl Registers for Model {
    fn read(&mut self, offset: usize) -> u32 {
        self.reads += 1;
        if self.tick_at_read == Some(self.reads) { self.tick(); }
        match offset {
            LOSC_CTRL => self.ctrl | self.busy, PRESCALER => self.n1, DATE => self.date, TIME => self.time, MARK => self.mark,
            SWITCH_STATUS if self.kind == Kind::Fields => (self.ctrl & EXTERNAL != 0 && !self.fell_back) as u32 | (self.pend as u32) << 1,
            CALIBRATION if self.kind == Kind::Days => self.k << 5 | self.cali,
            _ => panic!("read {offset:#x}"),
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.writes.push((offset, value));
        let bit = match offset {
            TIME => TIME_BUSY, DATE => DATE_BUSY, MARK => { self.mark = value; return; }
            LOSC_CTRL => {
                assert_eq!(self.kind, Kind::Fields, "the H616's LOSC_CTRL bits are reserved");
                assert_eq!(value & 0x3F0, 0, "an access bit or a reserved one written: {value:#x}");
                // LOSC_SRC_SEL only under the key; a write of it starts the crystal again.
                let source = if value >> 16 == 0x16AA { self.losc_since = self.ms; self.fell_back = false; value & EXTERNAL } else { self.ctrl & EXTERNAL };
                self.ctrl = value & (AUTO_SWITCH | GSM) | source;
                return;
            }
            SWITCH_STATUS if self.kind == Kind::Fields => { if value & SWITCHED_BACK != 0 { self.pend = false; } return; }
            CALIBRATION if self.kind == Kind::Days => {
                self.cali = value & CALIBRATION_SETTINGS;
                self.cal_since = if value & CALIBRATE == 0 { None } else { self.cal_since.or(Some(self.ms)) };
                return;
            }
            _ => panic!("write {offset:#x}"),
        };
        if self.busy & bit != 0 { return; } // the manuals: not written while its access bit is set
        // Values out of range turn into the field's largest (the H5's note): the driver never writes one.
        if offset == TIME { assert!(decode_time(value).is_some(), "time {value:#x}"); }
        if offset == DATE { assert!(decode_date(self.kind, value).is_some(), "date {value:#x}"); }
        self.busy |= bit;
        self.pending.push((offset, value, self.latency));
    }
    fn pause(&mut self) {
        for (_, _, left) in self.pending.iter_mut() { *left = left.saturating_sub(1); }
        for (offset, value, _) in self.pending.iter().filter(|p| p.2 == 0) {
            if !self.deaf { if *offset == TIME { self.time = *value } else { self.date = *value } }
            if !self.stuck { self.busy &= if *offset == TIME { !TIME_BUSY } else { !DATE_BUSY }; }
        }
        self.pending.retain(|p| p.2 != 0);
        self.pauses += 1;
        self.ms += 5;
        if self.kind == Kind::Fields && self.ctrl & (EXTERNAL | AUTO_SWITCH) == EXTERNAL | AUTO_SWITCH && !self.fell_back
            && self.crystal == Crystal::Absent && self.ms - self.losc_since >= DETECT_MS {
            (self.fell_back, self.pend) = (true, true);
        }
        if let Some(since) = self.cal_since {
            if self.hosc && self.ms - since >= 128 { self.k = self.wrong_k.unwrap_or((self.rc_hz * 4) as u32); } // RC * 2^17 / 32768
        }
        // A second is 32768 cycles of the source: counted in thousandths of a cycle, 5 ms at a time.
        self.phase += 5 * self.source_hz();
        while self.phase >= 32_768_000 { self.phase -= 32_768_000; self.tick(); }
    }
    fn now_ms(&mut self) -> u64 { self.ms }
}

#[test]
fn the_registers_as_the_manuals_encode_them() {
    // The H616's own example (3.13.4.1): day 21, 07:08:09 is RTC_HH_MM_SS_REG 0x00070809.
    assert_eq!(decode_time(0x0007_0809), Some(7 * 3600 + 8 * 60 + 9));
    assert_eq!(decode_date(Kind::Days, 0x15), None, "day 21 since 1970 is before 2000");
    let monday = day(2026, 11, 30); // 2026-11-30, a Monday, 20787 days since 1970
    assert_eq!(encode_date(Kind::Days, monday), Some(20_787));
    assert_eq!(encode_date(Kind::Fields, monday), Some(26 << 16 | 11 << 8 | 30), "no LEAP in 2026");
    assert_eq!(encode_date(Kind::Fields, day(2028, 3, 1)), Some(LEAP | 28 << 16 | 3 << 8 | 1));
    let noon = 12 * 3600 + 34 * 60 + 56;
    assert_eq!(encode_time(Kind::Fields, monday, noon), Some(12 << 16 | 34 << 8 | 56), "WK_NO 0: Monday");
    assert_eq!(encode_time(Kind::Fields, day(2000, 1, 1), 0), Some(5 << 29), "2000-01-01 was a Saturday");
    assert_eq!(encode_time(Kind::Fields, monday + 6, 0), Some(6 << 29), "Sunday");
    assert_eq!(encode_time(Kind::Days, monday + 6, noon), Some(12 << 16 | 34 << 8 | 56), "the H616 has no week field");
    for kind in [Kind::Fields, Kind::Days] {
        for days in (0..=kind.last_day()).step_by(97).chain([kind.last_day()]) {
            assert_eq!(decode_date(kind, encode_date(kind, days).unwrap()), Some(days), "{kind:?} {days}");
        }
        for seconds in (0..86_400).step_by(61).chain([86_399]) {
            assert_eq!(decode_time(encode_time(kind, monday, seconds).unwrap()), Some(seconds));
        }
    }
    assert_eq!((FIELDS_LAST_DAY, LAST_DAY, UNIX_2000), (day(2063, 12, 31), day(2099, 12, 31), 10_957));
    assert_eq!((Kind::of("allwinner,sun50i-h5-rtc"), Kind::of("allwinner,sun50i-h616-rtc")), (Some(Kind::Fields), Some(Kind::Days)));
    for other in ["arm,pl031", "allwinner,sun6i-a31-rtc", "allwinner,sun50i-h5-rtc ", ""] { assert_eq!(Kind::of(other), None, "{other:?}"); }
}

#[test]
fn set_through_each_access_bit_then_read() {
    for kind in [Kind::Fields, Kind::Days] {
        let mut m = Model::powered(kind, 0, 0);
        let (date, seconds) = (day(2026, 11, 30), 12 * 3600 + 34 * 60 + 56);
        assert_eq!(read(kind, &mut m), None, "{kind:?}: no time before it is set");
        set(kind, &mut m, date, seconds).unwrap();
        // The mark cleared first, the time, then the date, then the mark once the counters read the time.
        let order: Vec<usize> = m.writes.iter().map(|&(offset, _)| offset).collect();
        assert_eq!(order, [MARK, TIME, DATE, MARK], "{kind:?}");
        assert_eq!((m.writes[0].1, m.writes[3].1), (0, SET_MARK));
        assert_eq!(m.writes[1].1, encode_time(kind, date, seconds).unwrap());
        assert_eq!(m.writes[2].1, encode_date(kind, date).unwrap());
        let (d, s) = read(kind, &mut m).unwrap();
        assert_eq!(d, date);
        assert!((seconds..=seconds + 1).contains(&s), "{kind:?}: {s}");
        m.seconds(3600);
        assert_eq!(read(kind, &mut m).map(|(d, s)| (d, s / 60)), Some((date, (seconds + 3600) / 60)));
    }
}

#[test]
fn a_write_waits_for_its_access_bit() {
    // A bit that never clears: nothing written but the mark, cleared, and the set refused.
    let mut m = Model::powered(Kind::Days, 0, 0);
    m.busy = TIME_BUSY;
    m.stuck = true;
    assert_eq!(set(Kind::Days, &mut m, day(2026, 11, 30), 0), Err(Refused::Busy));
    assert_eq!(m.writes, [(MARK, 0)], "nothing written while TIME's bit stays set");
    // DATE waits for its own bit: written only after the bit TIME's write left on it has cleared.
    let mut m = Model::powered(Kind::Fields, 0, 0);
    m.busy = DATE_BUSY;
    m.pending.push((DATE, encode_date(Kind::Fields, 0).unwrap(), 100));
    set(Kind::Fields, &mut m, day(2026, 11, 30), 0).unwrap();
    assert_eq!(read(Kind::Fields, &mut m).map(|(d, _)| d), Some(day(2026, 11, 30)), "the earlier write landed first, then this one");
    // A counter that never takes the time, holding another: refused, and the mark not written.
    let mut m = Model::powered(Kind::Fields, encode_date(Kind::Fields, day(2001, 1, 1)).unwrap(), 0);
    m.deaf = true;
    assert_eq!(set(Kind::Fields, &mut m, day(2026, 11, 30), 0), Err(Refused::Unchanged));
    assert_eq!(m.mark, 0);
    assert_eq!(read(Kind::Fields, &mut m), None);
}

#[test]
fn the_date_across_a_month_and_a_year() {
    for kind in [Kind::Fields, Kind::Days] {
        for (from, to) in [((2026, 11, 30), (2026, 12, 1)), ((2026, 12, 31), (2027, 1, 1)), ((2027, 2, 28), (2027, 3, 1)),
                           ((2028, 2, 28), (2028, 2, 29)), ((2028, 2, 29), (2028, 3, 1)), ((2000, 2, 28), (2000, 2, 29)), ((2062, 12, 31), (2063, 1, 1))] {
            let mut m = Model::powered(kind, 0, 0);
            set(kind, &mut m, day(from.0, from.1, from.2), 86_399).unwrap();
            for _ in 0..3 * PAUSES_A_SECOND { m.pause(); }
            let (d, s) = read(kind, &mut m).unwrap();
            assert_eq!((rtc::civil_from_days(d), s / 60), (to, 0), "{kind:?} from {from:?}");
            assert_eq!(m.date & LEAP != 0, kind == Kind::Fields && leap(from.0), "{kind:?} {from:?}: the bit as set, the hardware keeps it");
            if kind == Kind::Fields { assert_eq!(m.time >> 29, (d + 5) % 7, "the week number follows"); }
        }
    }
}

#[test]
fn the_h5s_leap_bit_is_set_right_after_a_year_ends() {
    // Set in 2027, LEAP clear; the hardware counts into 2028 and keeps it clear, which would end February on the 28th.
    let mut kept = Model::powered(Kind::Fields, 0, 0);
    set(Kind::Fields, &mut kept, day(2027, 12, 31), 86_399).unwrap();
    for _ in 0..2 * PAUSES_A_SECOND { kept.pause(); }
    assert_eq!(kept.date & LEAP, 0);
    let mut alone = Model::powered(Kind::Fields, kept.date, kept.time);
    alone.mark = SET_MARK;
    // A read in January sets the bit again for 2028 (as a write, landing within a second).
    assert_eq!(read(Kind::Fields, &mut kept).map(|(d, _)| rtc::civil_from_days(d)), Some((2028, 1, 1)));
    for _ in 0..PAUSES_A_SECOND { kept.pause(); }
    assert_ne!(kept.date & LEAP, 0);
    for m in [&mut kept, &mut alone] { m.seconds((31 + 28) * 86_400); }
    assert_eq!(kept.civil().map(|(date, _)| date), Some((2028, 2, 29)), "the bit set: 29 February");
    assert_eq!(alone.civil().map(|(date, _)| date), Some((2028, 3, 1)), "a clock no read set right skips 29 February, as the manual's bit implies");
    // And cleared again in 2029, so that February 2029 ends on the 28th.
    kept.seconds(307 * 86_400);
    assert_eq!(kept.civil().map(|(date, _)| date), Some((2029, 1, 1)));
    read(Kind::Fields, &mut kept).unwrap();
    for _ in 0..PAUSES_A_SECOND { kept.pause(); }
    assert_eq!(kept.date & LEAP, 0);
    // Not in the day's last minute, when the date could turn before the write lands; nor on the H616, which has no bit.
    let mut late = Model::powered(Kind::Fields, 28 << 16 | 1 << 8 | 5, 23 << 16 | 59 << 8 | 30);
    late.mark = SET_MARK;
    read(Kind::Fields, &mut late).unwrap();
    assert!(late.writes.is_empty());
    // Nor while a write to DATE is on its way: a read does not wait for it, and the next read writes it.
    let mut busy = Model::powered(Kind::Fields, 28 << 16 | 1 << 8 | 5, 10 << 16);
    busy.mark = SET_MARK;
    busy.busy = DATE_BUSY;
    busy.stuck = true;
    assert_eq!(read(Kind::Fields, &mut busy).map(|(d, _)| d), Some(day(2028, 1, 5)));
    assert!(busy.writes.is_empty());
    assert_eq!(busy.pauses, 0, "the read did not wait");
    busy.busy = 0;
    read(Kind::Fields, &mut busy).unwrap();
    assert_eq!(busy.writes, [(DATE, LEAP | 28 << 16 | 1 << 8 | 5)]);
    assert!(leap(2028) && !leap(2029) && leap(2000) && !leap(2100));
}

#[test]
fn a_time_past_what_the_registers_hold_is_refused() {
    for (kind, last) in [(Kind::Fields, (2063, 12, 31)), (Kind::Days, (2099, 12, 31))] {
        let mut m = Model::powered(kind, 0, 0);
        set(kind, &mut m, day(last.0, last.1, last.2), 86_399).unwrap();
        let mut m = Model::powered(kind, 0, 0);
        assert_eq!(set(kind, &mut m, day(last.0, last.1, last.2) + 1, 0), Err(Refused::Range), "{kind:?}");
        assert_eq!(set(kind, &mut m, day(2026, 11, 30), 86_400), Err(Refused::Range));
        assert_eq!(set(kind, &mut m, u32::MAX, 0), Err(Refused::Range));
        assert!(m.writes.is_empty(), "{kind:?}: nothing written for a refused time");
    }
}

#[test]
fn no_time_until_one_is_set_after_the_power_came() {
    for kind in [Kind::Fields, Kind::Days] {
        // At power-on the counters are undefined: even a value that reads as a date is not a time without the mark.
        let valid = encode_date(kind, day(2026, 11, 30)).unwrap();
        let mut m = Model::powered(kind, valid, 10 << 16);
        assert_eq!(read(kind, &mut m), None, "{kind:?}");
        set(kind, &mut m, day(2026, 11, 30), 3600).unwrap();
        // A restart keeps it.
        m.restart();
        assert_eq!(read(kind, &mut m).map(|(d, s)| (d, s / 60)), Some((day(2026, 11, 30), 60)));
        // Power off and on with no battery: none again.
        m.power_cycle(valid, 10 << 16);
        assert_eq!(read(kind, &mut m), None);
        // With the mark, values no date or time has are none still.
        m.mark = SET_MARK;
        let bad_dates: &[u32] = match kind {
            Kind::Fields => &[0, 26 << 16 | 1 << 8, 26 << 16 | 13 << 8 | 1, 26 << 16 | 2 << 8 | 29, 26 << 16 | 4 << 8 | 31, 26 << 16 | 15 << 8 | 31],
            Kind::Days => &[0, UNIX_2000 - 1, UNIX_2000 + LAST_DAY + 1, 0xFFFF],
        };
        for &date in bad_dates { m.date = date; assert_eq!(read(kind, &mut m), None, "{kind:?} date {date:#x}"); }
        m.date = valid;
        for time in [24 << 16, 60 << 8, 60, 0x1F << 16 | 0x3F << 8 | 0x3F] { m.time = time; assert_eq!(read(kind, &mut m), None, "{kind:?} time {time:#x}"); }
        m.time = 23 << 16 | 59 << 8 | 59;
        assert_eq!(read(kind, &mut m), Some((day(2026, 11, 30), 86_399)));
    }
}

#[test]
fn a_read_at_midnight_is_of_one_second() {
    // The second turns between the reads of the date and the time, or after the time: never the old date with the new time.
    for kind in [Kind::Fields, Kind::Days] {
        for at in 1..=4 {
            let mut m = Model::powered(kind, encode_date(kind, day(2026, 12, 31)).unwrap(), encode_time(kind, day(2026, 12, 31), 86_399).unwrap());
            m.mark = SET_MARK;
            m.tick_at_read = Some(at + 1); // the mark's read comes first
            let got = read(kind, &mut m).unwrap();
            assert!(got == (day(2026, 12, 31), 86_399) || got == (day(2027, 1, 1), 0), "{kind:?}, tick at read {at}: {got:?}");
        }
    }
}

#[test]
fn a_clock_in_memory_without_a_device() {
    // None until set; then the time set, counted on by the monotonic clock, across midnight; nothing past 2099.
    const S: u64 = 1_000_000_000;
    let mut clock = memory::Memory::new();
    assert_eq!(clock.read(5 * S), None);
    assert!(clock.set(day(2026, 12, 31), 86_398, 7 * S + S / 2));
    assert_eq!(clock.read(7 * S + S / 2), Some((day(2026, 12, 31), 86_398)));
    assert_eq!(clock.read(8 * S + S / 2 - 1), Some((day(2026, 12, 31), 86_398)), "a second is whole before it counts");
    assert_eq!(clock.read(9 * S + S / 2), Some((day(2027, 1, 1), 0)));
    assert_eq!(clock.read(9 * S + S / 2 + 86_400 * 365 * S), Some((day(2028, 1, 1), 0)));
    assert_eq!(clock.read(S), Some((day(2026, 12, 31), 86_398)), "a reading from before the set is the set");
    for (days, seconds) in [(day(2026, 1, 1), 86_400), (LAST_DAY + 1, 0), (u32::MAX, 0)] { assert!(!clock.set(days, seconds, 0), "{days} {seconds}"); }
    assert_eq!(clock.read(9 * S + S / 2), Some((day(2027, 1, 1), 0)), "a refused set keeps the time");
    assert!(clock.set(LAST_DAY, 86_399, 0));
    assert_eq!(clock.read(0), Some((LAST_DAY, 86_399)));
    assert_eq!(clock.read(S), None, "past 2099-12-31");
}

// The Zero 3's RC, as rtc measured it there (100004-MOB-0021: K 431.909): at N 16 its counter loses about 15%.
const ZERO3_RC: u64 = 14_152_000;
const NOON: u32 = 12 * 3600;

fn run_ms(m: &mut Model, ms: u64) { for _ in 0..ms / 5 { m.pause(); } }
fn clock(m: &mut Model) -> u64 { let (d, s) = read(m.kind, m).unwrap(); d as u64 * 86_400 + s as u64 }
fn set_at_noon(m: &mut Model) -> (u64, u64) {
    let kind = m.kind;
    set(kind, m, day(2026, 11, 30), NOON).unwrap();
    m.writes.clear();
    (clock(m), m.ms)
}
// The clock against the time it was set to, counted on by the system's: its error in whole seconds.
fn error(m: &mut Model, (set, at): (u64, u64)) -> i64 { clock(m) as i64 - (set + (m.ms - at) / 1000) as i64 }

#[test]
fn the_h616_counts_from_its_rc_calibrated_against_hosc() {
    let mut m = Model::powered(Kind::Days, 0, 0);
    m.rc_hz = ZERO3_RC;
    let start = set_at_noon(&mut m);
    // On the RC /32/16, as U-Boot leaves it: ten minutes lose about 94 s.
    run_ms(&mut m, 600_000);
    assert!((-96..=-92).contains(&error(&mut m, start)), "{}", error(&mut m, start));
    let before = (clock(&mut m), m.ms);
    let choice = select(Kind::Days, &mut m);
    // The circuit on at its 128 ms count, K waited for, then the calibrated RC; nothing else written.
    assert_eq!(m.writes, [(CALIBRATION, PRECISE_128_MS | CALIBRATE), (CALIBRATION, PRECISE_128_MS | CALIBRATE | CALIBRATED)]);
    assert!(matches!(choice.how, How::Selected(ms) if SECOND_MS.contains(&ms)), "{choice:?}");
    assert_eq!(choice.source, Source::Calibrated((ZERO3_RC as u32 * 4) << 5 | PRECISE_128_MS | CALIBRATE | CALIBRATED));
    assert!(m.ms - before.1 <= CALIBRATION_MS + TURNS_MS, "it waited {} ms", m.ms - before.1);
    // The time kept across the change, and an hour then loses no second.
    assert_eq!(choice.time, Time::Counted);
    assert!(error(&mut m, before).abs() <= 1);
    let after = (clock(&mut m), m.ms);
    run_ms(&mut m, 3_600_000);
    assert!(error(&mut m, after).abs() <= 1, "{}", error(&mut m, after));
}

#[test]
fn a_calibration_without_a_right_k_leaves_the_rc() {
    // No K: HOSC not counted, K stays the manual's default. The settings as they were (bit 4 kept), the RC.
    let mut m = Model::powered(Kind::Days, 0, 0);
    (m.rc_hz, m.hosc, m.cali) = (ZERO3_RC, false, 1 << 4);
    let choice = select(Kind::Days, &mut m);
    assert_eq!(choice.how, How::Refused(Why::NoK(DEFAULT_K << 5 | 1 << 4 | PRECISE_128_MS | CALIBRATE)));
    assert_eq!((choice.source, choice.time), (Source::Rc(15), Time::NoneHeld));
    assert_eq!(m.writes, [(CALIBRATION, 1 << 4 | PRECISE_128_MS | CALIBRATE), (CALIBRATION, 1 << 4)]);
    // A K in range but wrong (the RC taken as 16 MHz): a second of the counter takes 1130 ms, refused, the RC again.
    let mut m = Model::powered(Kind::Days, 0, 0);
    (m.rc_hz, m.wrong_k) = (ZERO3_RC, Some(488 << 17));
    let start = set_at_noon(&mut m);
    let choice = select(Kind::Days, &mut m);
    assert!(matches!(choice.how, How::Refused(Why::Second(ms)) if (1110..=1150).contains(&ms)), "{choice:?}");
    assert_eq!((choice.source, m.cali), (Source::Rc(15), 0));
    assert!(error(&mut m, start).abs() <= 1, "the time kept: {}", error(&mut m, start));
}

#[test]
fn a_source_an_earlier_start_selected_is_kept() {
    // The RTC's domain keeps its registers across a restart: nothing written, nothing waited.
    let mut m = Model::powered(Kind::Days, 0, 0);
    (m.rc_hz, m.cali, m.k) = (ZERO3_RC, PRECISE_128_MS | CALIBRATE | CALIBRATED, ZERO3_RC as u32 * 4);
    let choice = select(Kind::Days, &mut m);
    assert_eq!((choice.how, choice.time), (How::Kept, Time::NoneHeld));
    assert!(m.writes.is_empty() && m.pauses == 0);
    let mut m = Model::powered(Kind::Fields, 0, 0);
    (m.crystal, m.ctrl) = (Crystal::Runs, AUTO_SWITCH | EXTERNAL);
    let choice = select(Kind::Fields, &mut m);
    assert_eq!((choice.source, choice.how), (Source::Crystal, How::Kept));
    assert!(m.writes.is_empty() && m.pauses == 0);
    // But not a crystal the auto switch left: it is tried again.
    let mut m = Model::powered(Kind::Fields, 0, 0);
    (m.crystal, m.ctrl, m.fell_back, m.pend) = (Crystal::Runs, AUTO_SWITCH | EXTERNAL, true, true);
    let choice = select(Kind::Fields, &mut m);
    assert!(matches!(choice.how, How::Selected(_)), "{choice:?}");
    assert!(!m.pend && !m.fell_back);
}

#[test]
fn the_h5_selects_its_crystal_under_the_key() {
    // Without the key LOSC_SRC_SEL keeps its value (the manual): the model holds to it.
    let mut m = Model::powered(Kind::Fields, 0, 0);
    m.write(LOSC_CTRL, AUTO_SWITCH | EXTERNAL);
    assert_eq!(m.ctrl & EXTERNAL, 0);
    // A crystal that runs: the pending bit cleared, then the crystal selected under the key, the auto switch and the
    // drive kept; a second of its counter is the system's, and an hour loses no second.
    let mut m = Model::powered(Kind::Fields, 0, 0);
    (m.crystal, m.rc_hz, m.ctrl) = (Crystal::Runs, ZERO3_RC, 0x4000 | 2 << 2);
    let start = set_at_noon(&mut m);
    run_ms(&mut m, 60_000);
    assert!(error(&mut m, start) <= -7, "the RC loses: {}", error(&mut m, start));
    let before = (clock(&mut m), m.ms);
    let choice = select(Kind::Fields, &mut m);
    assert_eq!(m.writes, [(SWITCH_STATUS, SWITCHED_BACK), (LOSC_CTRL, KEY | AUTO_SWITCH | 2 << 2 | EXTERNAL)]);
    assert_eq!(choice.source, Source::Crystal);
    assert!(matches!(choice.how, How::Selected(ms) if SECOND_MS.contains(&ms)), "{choice:?}");
    assert_eq!(choice.time, Time::Counted);
    assert!(error(&mut m, before).abs() <= 1);
    let after = (clock(&mut m), m.ms);
    run_ms(&mut m, 3_600_000);
    assert!(error(&mut m, after).abs() <= 1);
}

#[test]
fn the_h5_without_a_crystal_stays_on_its_rc() {
    // None fitted: the auto switch goes back to the RC; LOSC_SRC_SEL written back to it under the key, the bit cleared.
    let mut m = Model::powered(Kind::Fields, 0, 0);
    m.rc_hz = ZERO3_RC;
    let start = set_at_noon(&mut m);
    let choice = select(Kind::Fields, &mut m);
    assert_eq!(choice.how, How::Refused(Why::SwitchedBack(SWITCHED_BACK)));
    assert_eq!(choice.source, Source::Rc(15));
    assert_eq!(&m.writes[..4], [(SWITCH_STATUS, SWITCHED_BACK), (LOSC_CTRL, KEY | AUTO_SWITCH | EXTERNAL), (LOSC_CTRL, KEY | AUTO_SWITCH), (SWITCH_STATUS, SWITCHED_BACK)]);
    assert_eq!((m.ctrl & EXTERNAL, m.pend), (0, false));
    assert!(error(&mut m, start).abs() <= 1, "{}", error(&mut m, start));
    // One that never starts, which the auto switch does not catch: the counter stands, no turn in 2.6 s, back to the RC,
    // and the time set again from the time before and the system's clock.
    let mut m = Model::powered(Kind::Fields, 0, 0);
    m.crystal = Crystal::Dead;
    let start = set_at_noon(&mut m);
    let choice = select(Kind::Fields, &mut m);
    assert_eq!((choice.how, choice.source, choice.time), (How::Refused(Why::NoTurn), Source::Rc(15), Time::SetAgain));
    assert_eq!(m.ctrl & EXTERNAL, 0);
    assert!((-2..=1).contains(&error(&mut m, start)), "{}", error(&mut m, start));
    assert_eq!(m.mark, SET_MARK);
}

#[test]
fn no_time_is_made_up_across_the_change() {
    // Without the mark the counters hold no time: none is set, and readings stay none until timed sets one.
    for kind in [Kind::Fields, Kind::Days] {
        let mut m = Model::powered(kind, 0, 0);
        (m.crystal, m.rc_hz) = (Crystal::Dead, ZERO3_RC);
        let choice = select(kind, &mut m);
        assert_eq!(choice.time, Time::NoneHeld, "{kind:?}");
        assert!(m.writes.iter().all(|&(offset, _)| ![TIME, DATE, MARK].contains(&offset)), "{kind:?}: {:?}", m.writes);
        assert_eq!(read(kind, &mut m), None);
    }
}

#[test]
fn the_log_says_which_source_and_why() {
    let line = |kind, source, how| format!("{}", Choice { kind, source, how, time: Time::Counted });
    let k = (ZERO3_RC as u32 * 4) << 5 | PRECISE_128_MS | CALIBRATE | CALIBRATED;
    assert_eq!(line(Kind::Days, Source::Calibrated(k), How::Selected(1000)),
        "ITS 32 KHZ FROM THE RC CALIBRATED AGAINST THE 24 MHZ CRYSTAL (K 431.884: THE RC AT 14152 KHZ), SELECTED NOW: A SECOND OF ITS COUNTER TOOK 1000 MS OF THE SYSTEM'S");
    assert_eq!(line(Kind::Days, Source::Calibrated(k), How::Kept),
        "ITS 32 KHZ FROM THE RC CALIBRATED AGAINST THE 24 MHZ CRYSTAL (K 431.884: THE RC AT 14152 KHZ), AS AN EARLIER START SELECTED IT");
    assert_eq!(line(Kind::Days, Source::Rc(15), How::Refused(Why::NoK(0x01E8_000A))),
        "ITS 32 KHZ FROM THE INTERNAL 16 MHZ RC /32/16, NOT ACCURATE: THE CALIBRATED RC FAILED, NO K IN RANGE (INTOSC_CLK_AUTO_CALI 0x01e8000a)");
    assert_eq!(line(Kind::Days, Source::Rc(15), How::Refused(Why::Second(1131))),
        "ITS 32 KHZ FROM THE INTERNAL 16 MHZ RC /32/16, NOT ACCURATE: THE CALIBRATED RC FAILED, A SECOND OF ITS COUNTER TOOK 1131 MS OF THE SYSTEM'S");
    assert_eq!(line(Kind::Fields, Source::Crystal, How::Selected(1005)),
        "ITS 32 KHZ FROM THE 32768 HZ CRYSTAL, SELECTED NOW: A SECOND OF ITS COUNTER TOOK 1005 MS OF THE SYSTEM'S");
    assert_eq!(line(Kind::Fields, Source::Rc(15), How::Refused(Why::SwitchedBack(2))),
        "ITS 32 KHZ FROM THE INTERNAL 16 MHZ RC /32/16, NOT ACCURATE: NO 32768 HZ CRYSTAL RUNS, ITS AUTO SWITCH WENT BACK (LOSC_AUTO_SWT_STA 0x2)");
    assert_eq!(line(Kind::Fields, Source::Rc(15), How::Refused(Why::NoTurn)),
        "ITS 32 KHZ FROM THE INTERNAL 16 MHZ RC /32/16, NOT ACCURATE: NO 32768 HZ CRYSTAL RUNS, ITS COUNTER DID NOT TURN TWICE IN 2600 MS");
    assert_eq!(Time::NoneHeld.text(), None);
    assert_eq!(Time::Counted.text(), Some("ITS TIME KEPT ACROSS THE CHANGE OF SOURCE"));
    assert!(Time::Lost(Refused::Busy).text().unwrap().contains("EVERY READING NONE"));
}
