//! Dates and times as numbers (259-APP-0288): whole days since 1899-12-30, as other spreadsheets count them, and the
//! part of a day after them. The calendar is the Gregorian one for all years, 1 to 9999.
use crate::maths;
use crate::value::{read, Locale};
use alloc::vec::Vec;

/// The days from 1970-01-01 back to day 0.
const EPOCH: i64 = 25569;
/// The day 2000-01-01, which the clock's days are counted from (`mind::rtc::local_now`).
pub const YEAR_2000: i64 = 36_526;
/// The first day of the year 1 and the last of 9999.
pub const FIRST: i64 = -693593;
pub const LAST: i64 = 2958465;

/// The day's number; a month above 12 or a day past its month's end goes on into the next.
pub fn day(year: i64, month: i64, day: i64) -> Option<i64> {
    let months = year.checked_mul(12)?.checked_add(month.checked_sub(1)?)?;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    if !(0..=10_000).contains(&year) { return None; }
    // Years counted from March, so that February's end is the year's.
    let shifted = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (shifted.div_euclid(400), shifted.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5;
    let first = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468 + EPOCH;
    let number = first.checked_add(day)?.checked_sub(1)?;
    (FIRST..=LAST).contains(&number).then_some(number)
}

/// The year, month and day of a day's number.
pub fn date(number: i64) -> (i64, i64, i64) {
    let days = number - EPOCH + 719_468;
    let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + (month <= 2) as i64, month, day)
}

pub fn leap(year: i64) -> bool { year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) }
pub fn month_length(year: i64, month: i64) -> i64 { match month { 2 => 28 + leap(year) as i64, 4 | 6 | 9 | 11 => 30, _ => 31 } }
/// 0 for Monday to 6 for Sunday.
pub fn weekday(number: i64) -> i64 { (number + 5).rem_euclid(7) }

/// The same day `months` later, or that month's last where it is shorter.
pub fn months_later(number: i64, months: i64) -> Option<i64> {
    let (year, month, of_month) = date(number);
    let first = day(year, month.checked_add(months)?, 1)?;
    let (year, month, _) = date(first);
    Some(first + of_month.min(month_length(year, month)) - 1)
}

/// The number of the week by ISO 8601: the first is the one with the year's first Thursday.
pub fn iso_week(number: i64) -> i64 {
    let thursday = number - weekday(number) + 3;
    let (year, ..) = date(thursday);
    (thursday - day(year, 1, 1).unwrap_or(thursday)) / 7 + 1
}

/// Hours, minutes and seconds of a number's part of a day, to the nearest second: (the day it falls on, h, m, s).
pub fn clock(number: f64) -> (i64, i64, i64, i64) {
    let whole = maths::floor(number);
    let seconds = maths::round((number - whole) * 86_400.0) as i64;
    let (day, seconds) = (whole as i64 + seconds / 86_400, seconds % 86_400);
    (day, seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// What a text read as a date or a time has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Date, Time, Both }

/// The date, the time or both that `text` is: 2026-12-24, 24.12.2026, 12/24/2026 (24/12/2026 with Russian names),
/// 14:30, 14:30:05, and a date with a time after a space or a T.
pub fn read_date(text: &str, locale: Locale) -> Option<(f64, Kind)> {
    let text = text.trim();
    let (first, second) = match text.find([' ', 'T']) { Some(at) => (&text[..at], Some(text[at + 1..].trim_start())), None => (text, None) };
    match (first.contains(':'), second) {
        (true, None) => time(first).map(|time| (time, Kind::Time)),
        (false, None) => calendar(first, locale).map(|day| (day as f64, Kind::Date)),
        (false, Some(second)) => Some((calendar(first, locale)? as f64 + time(second)?, Kind::Both)),
        _ => None,
    }
}

fn calendar(text: &str, locale: Locale) -> Option<i64> {
    let sign = text.chars().find(|c| !c.is_ascii_digit())?;
    let parts: Vec<&str> = text.split(sign).collect();
    let [a, b, c] = parts[..] else { return None };
    if [a, b, c].iter().any(|part| part.is_empty() || part.len() > 4 || !part.bytes().all(|b| b.is_ascii_digit())) { return None; }
    let number = |part: &str| part.parse::<i64>().ok();
    let (year, month, of_month) = match sign {
        '-' if a.len() == 4 => (a, b, c),
        '.' => (c, b, a),
        '/' => if locale.russian { (c, b, a) } else { (c, a, b) },
        _ => return None,
    };
    // Two digits of a year are from 1930 to 2029.
    let year = match (year.len(), number(year)?) { (4, year) => year, (2, year) => if year < 30 { 2000 + year } else { 1900 + year }, _ => return None };
    let (month, of_month) = (number(month)?, number(of_month)?);
    if !(1..=12).contains(&month) || !(1..=month_length(year, month)).contains(&of_month) { return None; }
    day(year, month, of_month)
}

/// The part of a day: one division, so that every way to say a time gives the same number.
pub fn of_day(hours: f64, minutes: f64, seconds: f64) -> f64 { (hours * 3600.0 + minutes * 60.0 + seconds) / 86_400.0 }

fn time(text: &str) -> Option<f64> {
    let mut parts = text.split(':');
    let mut whole = |most: i64| { let part = parts.next()?; let n: i64 = part.parse().ok().filter(|_| part.bytes().all(|b| b.is_ascii_digit()) && part.len() <= 4)?; (n <= most).then_some(n) };
    // Hours may be more than a day's: a length of time.
    let (hours, minutes) = (whole(9999)?, whole(59)?);
    let seconds = match parts.next() { Some(part) => { let plain = Locale::default(); read(part, plain).filter(|&s| (0.0..60.0).contains(&s) && part.starts_with(|c: char| c.is_ascii_digit()) && !part.ends_with('%'))? } None => 0.0 };
    if parts.next().is_some() { return None; }
    Some(of_day(hours as f64, minutes as f64, seconds))
}

pub const MONTHS: [[&str; 12]; 2] = [
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["январь", "февраль", "март", "апрель", "май", "июнь", "июль", "август", "сентябрь", "октябрь", "ноябрь", "декабрь"],
];
/// The Russian months after a day: 24 декабря.
pub const OF_MONTHS: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
pub const SHORT_MONTHS: [[&str; 12]; 2] = [
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    ["янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"],
];
/// From Monday.
pub const DAYS: [[&str; 7]; 2] = [
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    ["понедельник", "вторник", "среда", "четверг", "пятница", "суббота", "воскресенье"],
];
pub const SHORT_DAYS: [[&str; 7]; 2] = [["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], ["пн", "вт", "ср", "чт", "пт", "сб", "вс"]];
