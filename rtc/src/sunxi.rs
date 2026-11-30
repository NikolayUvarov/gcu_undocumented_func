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

/// The registers, and a pause while a write reaches the RTC's 32 kHz domain.
pub trait Registers {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    fn pause(&mut self);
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
