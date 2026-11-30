// The Allwinner RTC (100004-MOB-0016) as the H5's and the H616's user manuals give it (rev. 1.0, 4.8 and 3.13): the time in
// RTC_HH_MM_SS_REG, the date as RTC_YY_MM_DD_REG's fields (H5) or RTC_DAY_REG's days (H616). Shared with tests/sunxi_rtc_host.rs.
use crate::civil::{civil_from_days, days_from_civil};

pub const LOSC_CTRL: usize = 0x00;
pub const PRESCALER: usize = 0x08; // INTOSC_CLK_PRESCAL_REG: N - 1 of the internal oscillator's divider
pub const DATE: usize = 0x10; // RTC_YY_MM_DD_REG (H5), RTC_DAY_REG (H616)
pub const TIME: usize = 0x14; // RTC_HH_MM_SS_REG
pub const MARK: usize = 0x11C; // GP_DATA_REG7: 0 at power-on, kept while RTC-VIO holds, as the counters are
pub const TIME_BUSY: u32 = 1 << 8; // RTC_HHMMSS_ACCE: set by a write to TIME until it reaches the counter
pub const DATE_BUSY: u32 = 1 << 7; // RTC_YYMMDD_ACCE (H5), RTC_DAY_ACCE (H616)
pub const EXTERNAL: u32 = 1; // the H5's LOSC_SRC_SEL: the 32768 Hz crystal; 0 the internal 16 MHz RC /32/N
pub const LEAP: u32 = 1 << 22; // the H5's leap year bit, which software sets and the hardware never changes
/// GP_DATA_REG7 once this service has set the clock: without it the counters hold no time set since the RTC's power came.
pub const SET_MARK: u32 = 0x4D49_4E44; // "MIND"
/// The H616's day 0 is 1970-01-01, as Linux's and Allwinner's drivers count it (its manual names no epoch).
pub const UNIX_2000: u32 = 10_957;
pub const LAST_DAY: u32 = 36_524; // 2099-12-31, the last day rtc.wit takes
pub const FIELDS_LAST_DAY: u32 = 23_375; // 2063-12-31: the H5's 6 bits of year, from 2000 here (its manual names no base)
/// Pauses of 5 ms an access bit or the counters are waited for: 1.5 s, past the second the manuals give a write.
pub const WAIT: usize = 300;

// The 32 kHz source (100004-MOB-0021), as the H5's manual (4.8.3.1-3) and the H616's (3.13.2, 3.13.3.4, 3.13.6.3) give it.
pub const SWITCH_STATUS: usize = 0x04; // the H5's LOSC_AUTO_SWT_STA_REG
pub const CALIBRATION: usize = 0x0C; // the H616's INTOSC_CLK_AUTO_CALI_REG
pub const KEY: u32 = 0x16AA << 16; // the H5's KEY_FIELD, which a write of LOSC_SRC_SEL carries
pub const AUTO_SWITCH: u32 = 1 << 14; // the H5's LOSC_AUTO_SWT_EN: back to the RC when the crystal fails
pub const GSM: u32 = 3 << 2; // the H5's EXT_LOSC_GSM, the crystal's drive, kept as it is
pub const ON_CRYSTAL: u32 = 1; // SWITCH_STATUS's LOSC_SRC_SEL_STA: the source in use is the crystal
pub const SWITCHED_BACK: u32 = 1 << 1; // SWITCH_STATUS's LOSC_AUTO_SWT_PEND, written 1 to clear
pub const CALIBRATED: u32 = 1; // CALIBRATION's RC CLK SRC SEL: the RC divided by the calibrated K, not /32/N
pub const CALIBRATE: u32 = 1 << 1; // the calibration circuit on, against HOSC, the 24 MHz crystal
pub const PRECISE_128_MS: u32 = 2 << 2; // the RC counted over 128 ms of HOSC, the finest of 1, 16 and 128 ms
pub const CALIBRATION_SETTINGS: u32 = 0x1F; // bits 4:0 are written; 31:5 are K, read only
/// The RC from 11.2 to 20.8 MHz (16 MHz and the 30% Linux's driver allows), as K's integer part, its frequency / 32768.
pub const K_RANGE: core::ops::RangeInclusive<u32> = 341..=635;
/// How long a calibration is waited for: two of its 128 ms counts and some.
pub const CALIBRATION_MS: u64 = 300;
/// A second of a source's counter in milliseconds of the system's counter: within 3% (a pause's lateness at each end).
pub const SECOND_MS: core::ops::RangeInclusive<u64> = 970..=1030;
/// How long two turns of the second are waited for: past two seconds of a source as slow as the uncalibrated RC.
pub const TURNS_MS: u64 = 2600;

/// The registers, a pause while a write reaches the RTC's 32 kHz domain, and the system's monotonic clock.
pub trait Registers {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    fn pause(&mut self);
    fn now_ms(&mut self) -> u64;
}

/// How the date is kept: the H5's year, month and day fields, or the H616's count of days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Fields, Days }

impl Kind {
    /// The kind of the node's first compatible string, as init passes it.
    pub fn of(compatible: &str) -> Option<Kind> {
        match compatible { "allwinner,sun50i-h5-rtc" => Some(Kind::Fields), "allwinner,sun50i-h616-rtc" => Some(Kind::Days), _ => None }
    }
    pub fn last_day(self) -> u32 { match self { Kind::Fields => FIELDS_LAST_DAY, Kind::Days => LAST_DAY } }
}

/// Why the clock was not set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { Range, Busy, Unchanged }

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Refused::Range => "A TIME PAST WHAT ITS REGISTERS HOLD",
            Refused::Busy => "ITS ACCESS BIT STAYED SET",
            Refused::Unchanged => "ITS COUNTERS DID NOT TAKE THE TIME",
        }
    }
}

fn leap(year: u32) -> bool { year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) }

/// The date register for `days` since 2000-01-01; none past what it holds.
pub fn encode_date(kind: Kind, days: u32) -> Option<u32> {
    if days > kind.last_day() { return None; }
    Some(match kind {
        Kind::Days => days + UNIX_2000,
        Kind::Fields => { let (year, month, day) = civil_from_days(days); leap(year) as u32 * LEAP | (year - 2000) << 16 | month << 8 | day }
    })
}

/// The time register for `seconds` since midnight of day `days`, with the H5's week number (Monday 0).
pub fn encode_time(kind: Kind, days: u32, seconds: u32) -> Option<u32> {
    if seconds >= 86_400 { return None; }
    let week = match kind { Kind::Fields => (days % 7 + 5) % 7, Kind::Days => 0 }; // 2000-01-01 was a Saturday
    Some(week << 29 | (seconds / 3600) << 16 | (seconds / 60 % 60) << 8 | seconds % 60)
}

/// Days since 2000-01-01 from the date register; none for a value no date has (undefined after a loss of power).
pub fn decode_date(kind: Kind, value: u32) -> Option<u32> {
    match kind {
        Kind::Days => (value & 0xFFFF).checked_sub(UNIX_2000).filter(|&days| days <= LAST_DAY),
        Kind::Fields => days_from_civil(2000 + (value >> 16 & 0x3F), value >> 8 & 0xF, value & 0x1F),
    }
}

/// Seconds since midnight from the time register's hour, minute and second; none out of their ranges.
pub fn decode_time(value: u32) -> Option<u32> {
    let (hour, minute, second) = (value >> 16 & 0x1F, value >> 8 & 0x3F, value & 0x3F);
    (hour < 24 && minute < 60 && second < 60).then_some(hour * 3600 + minute * 60 + second)
}

fn wait_clear(regs: &mut impl Registers, bits: u32) -> bool {
    for _ in 0..WAIT {
        if regs.read(LOSC_CTRL) & bits == 0 { return true; }
        regs.pause();
    }
    false
}

// The date and time of one second: the date read on both sides of the time.
fn counters(kind: Kind, regs: &mut impl Registers) -> Option<(u32, u32, u32)> {
    for _ in 0..3 {
        let (date, time, again) = (regs.read(DATE), regs.read(TIME), regs.read(DATE));
        if date == again { return Some((decode_date(kind, date)?, decode_time(time)?, date)); }
    }
    None
}

/// The day since 2000-01-01 and its second; none without the mark or for a value no date has. The H5's LEAP bit, which
/// its hardware never changes, is written right for the year read, before 29 February, outside the day's last minute,
/// when DATE's access bit is clear: a read never waits.
pub fn read(kind: Kind, regs: &mut impl Registers) -> Option<(u32, u32)> {
    if regs.read(MARK) != SET_MARK { return None; }
    let (days, seconds, date) = counters(kind, regs)?;
    if kind == Kind::Fields {
        let (year, month, day) = civil_from_days(days);
        if (date & LEAP != 0) != leap(year) && (month == 1 || (month == 2 && day <= 28)) && seconds < 86_400 - 60 && regs.read(LOSC_CTRL) & DATE_BUSY == 0 {
            regs.write(DATE, encode_date(kind, days)?);
        }
    }
    Some((days, seconds))
}

/// Sets day `days` since 2000-01-01, second `seconds`: the mark cleared, the time, the date, each after its access bit
/// clears; the mark once the counters read it (the manuals: within a second).
pub fn set(kind: Kind, regs: &mut impl Registers, days: u32, seconds: u32) -> Result<(), Refused> {
    let (Some(date), Some(time)) = (encode_date(kind, days), encode_time(kind, days, seconds)) else { return Err(Refused::Range) };
    regs.write(MARK, 0);
    for (offset, busy, value) in [(TIME, TIME_BUSY, time), (DATE, DATE_BUSY, date)] {
        if !wait_clear(regs, busy) { return Err(Refused::Busy); }
        regs.write(offset, value);
    }
    if !wait_clear(regs, TIME_BUSY | DATE_BUSY) { return Err(Refused::Busy); }
    let wanted = days as u64 * 86_400 + seconds as u64;
    for _ in 0..WAIT {
        if let Some((d, s, _)) = counters(kind, regs) {
            let now = d as u64 * 86_400 + s as u64;
            if (wanted..=wanted + 3).contains(&now) { regs.write(MARK, SET_MARK); return Ok(()); }
        }
        regs.pause();
    }
    Err(Refused::Unchanged)
}

/// The 32 kHz source the counters run from (100004-MOB-0021).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The H5's external 32768 Hz crystal.
    Crystal,
    /// The H616's RC divided by K, which its circuit counts against HOSC: INTOSC_CLK_AUTO_CALI_REG's value.
    Calibrated(u32),
    /// The internal 16 MHz RC /32/N, with N - 1 from INTOSC_CLK_PRESCAL_REG: not accurate.
    Rc(u32),
}

/// Why the more accurate source was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The H5's auto switch went back to the RC: LOSC_AUTO_SWT_STA_REG's value.
    SwitchedBack(u32),
    /// The calibration gave no K in range: INTOSC_CLK_AUTO_CALI_REG's value.
    NoK(u32),
    /// Its counter did not turn twice in TURNS_MS.
    NoTurn,
    /// A second of its counter took this many milliseconds of the system's.
    Second(u64),
}

/// How the source came to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// An earlier start selected it: the RTC's domain keeps its registers across a restart.
    Kept,
    /// Selected now: a second of its counter took this many milliseconds of the system's.
    Selected(u64),
    /// The more accurate source failed: back on the RC.
    Refused(Why),
}

/// The clock's time across a change of source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Time { NoneHeld, Counted, SetAgain, Lost(Refused) }

/// The source selected at the start, and what happened to the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice { pub kind: Kind, pub source: Source, pub how: How, pub time: Time }

// A second of the counter in milliseconds of the system's clock, from one turn of RTC_HH_MM_SS_REG to the next.
fn second_ms(regs: &mut impl Registers) -> Option<u64> {
    let start = regs.now_ms();
    let (mut last, mut turned) = (regs.read(TIME), None);
    while regs.now_ms() - start < TURNS_MS {
        regs.pause();
        let now = regs.read(TIME);
        if now == last { continue; }
        let at = regs.now_ms();
        if let Some(first) = turned { return Some(at - first); }
        (last, turned) = (now, Some(at));
    }
    None
}

fn measured(second: Option<u64>) -> How {
    match second {
        Some(ms) if SECOND_MS.contains(&ms) => How::Selected(ms),
        Some(ms) => How::Refused(Why::Second(ms)),
        None => How::Refused(Why::NoTurn),
    }
}

// The H5's crystal under the key, the auto switch on: taken if in use and its second is the system's, else the RC again.
fn crystal(regs: &mut impl Registers) -> How {
    let ctrl = regs.read(LOSC_CTRL) & GSM | AUTO_SWITCH;
    regs.write(SWITCH_STATUS, SWITCHED_BACK);
    regs.write(LOSC_CTRL, KEY | ctrl | EXTERNAL);
    let second = second_ms(regs);
    let status = regs.read(SWITCH_STATUS);
    let how = if status & (ON_CRYSTAL | SWITCHED_BACK) != ON_CRYSTAL { How::Refused(Why::SwitchedBack(status)) } else { measured(second) };
    if !matches!(how, How::Selected(_)) {
        regs.write(LOSC_CTRL, KEY | ctrl);
        regs.write(SWITCH_STATUS, SWITCHED_BACK);
    }
    how
}

// The H616's RC calibrated at the 128 ms count: taken if K is in range and its second is the system's, else as it was.
fn calibrated(regs: &mut impl Registers) -> How {
    let old = regs.read(CALIBRATION) & CALIBRATION_SETTINGS;
    let on = old & !(CALIBRATED | CALIBRATE | 3 << 2) | PRECISE_128_MS | CALIBRATE;
    regs.write(CALIBRATION, on);
    let start = regs.now_ms();
    while regs.now_ms() - start < CALIBRATION_MS { regs.pause(); }
    let value = regs.read(CALIBRATION);
    let how = if !K_RANGE.contains(&(value >> 22)) { How::Refused(Why::NoK(value)) } else {
        regs.write(CALIBRATION, on | CALIBRATED);
        measured(second_ms(regs))
    };
    if !matches!(how, How::Selected(_)) { regs.write(CALIBRATION, old); }
    how
}

// The time held before the change, counted on by the system's clock: kept if read within a second, else set again.
fn keep(kind: Kind, regs: &mut impl Registers, held: Option<(u32, u32)>, start: u64) -> Time {
    let Some((days, seconds)) = held else { return Time::NoneHeld };
    let want = days as u64 * 86_400 + seconds as u64 + (regs.now_ms() - start + 500) / 1000;
    if let Some((d, s)) = read(kind, regs) {
        if (d as u64 * 86_400 + s as u64).abs_diff(want) <= 1 { return Time::Counted; }
    }
    match set(kind, regs, (want / 86_400) as u32, (want % 86_400) as u32) { Ok(()) => Time::SetAgain, Err(why) => Time::Lost(why) }
}

/// The most accurate 32 kHz source: the H5's crystal if one runs, the H616's calibrated RC (no crystal input), else the RC.
pub fn select(kind: Kind, regs: &mut impl Registers) -> Choice {
    let kept = match kind {
        Kind::Fields => regs.read(LOSC_CTRL) & EXTERNAL != 0 && regs.read(SWITCH_STATUS) & ON_CRYSTAL != 0,
        Kind::Days => { let value = regs.read(CALIBRATION); value & (CALIBRATED | CALIBRATE) == CALIBRATED | CALIBRATE && K_RANGE.contains(&(value >> 22)) }
    };
    let (how, time) = if kept { (How::Kept, Time::NoneHeld) } else {
        let held = read(kind, regs);
        let start = regs.now_ms();
        let how = match kind { Kind::Fields => crystal(regs), Kind::Days => calibrated(regs) };
        (how, keep(kind, regs, held, start))
    };
    let source = match (how, kind) {
        (How::Refused(_), _) => Source::Rc(regs.read(PRESCALER) & 0x1F),
        (_, Kind::Fields) => Source::Crystal,
        (_, Kind::Days) => Source::Calibrated(regs.read(CALIBRATION)),
    };
    Choice { kind, source, how, time }
}

impl core::fmt::Display for Choice {
    /// The source and how it came, for the log: "ITS 32 KHZ FROM …".
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.source {
            Source::Crystal => write!(f, "ITS 32 KHZ FROM THE 32768 HZ CRYSTAL")?,
            // K's 17 bits of fraction; the RC's frequency is K * 32768, so value >> 7 in Hz.
            Source::Calibrated(value) => write!(f, "ITS 32 KHZ FROM THE RC CALIBRATED AGAINST THE 24 MHZ CRYSTAL (K {}.{:03}: THE RC AT {} KHZ)",
                value >> 22, (value >> 5 & 0x1FFFF) * 1000 >> 17, (value >> 7) / 1000)?,
            Source::Rc(n) => write!(f, "ITS 32 KHZ FROM THE INTERNAL 16 MHZ RC /32/{}, NOT ACCURATE", n + 1)?,
        }
        let better = match self.kind { Kind::Fields => "NO 32768 HZ CRYSTAL RUNS", Kind::Days => "THE CALIBRATED RC FAILED" };
        match self.how {
            How::Kept => write!(f, ", AS AN EARLIER START SELECTED IT"),
            How::Selected(ms) => write!(f, ", SELECTED NOW: A SECOND OF ITS COUNTER TOOK {} MS OF THE SYSTEM'S", ms),
            How::Refused(Why::SwitchedBack(status)) => write!(f, ": {}, ITS AUTO SWITCH WENT BACK (LOSC_AUTO_SWT_STA {:#x})", better, status),
            How::Refused(Why::NoK(value)) => write!(f, ": {}, NO K IN RANGE (INTOSC_CLK_AUTO_CALI {:#010x})", better, value),
            How::Refused(Why::NoTurn) => write!(f, ": {}, ITS COUNTER DID NOT TURN TWICE IN {} MS", better, TURNS_MS),
            How::Refused(Why::Second(ms)) => write!(f, ": {}, A SECOND OF ITS COUNTER TOOK {} MS OF THE SYSTEM'S", better, ms),
        }
    }
}

impl Time {
    /// The log's line for a time held across the change; none if no time was held.
    pub fn text(self) -> Option<&'static str> {
        match self {
            Time::NoneHeld => None,
            Time::Counted => Some("ITS TIME KEPT ACROSS THE CHANGE OF SOURCE"),
            Time::SetAgain => Some("ITS TIME SET AGAIN AFTER THE CHANGE OF SOURCE, FROM THE TIME BEFORE AND THE SYSTEM'S CLOCK"),
            Time::Lost(_) => Some("ITS TIME LOST IN THE CHANGE OF SOURCE: EVERY READING NONE UNTIL TIMED OR DATE SET SETS IT"),
        }
    }
}
