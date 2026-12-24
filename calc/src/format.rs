//! Formats of numbers, dates and texts (259-APP-0288), written as other spreadsheets write them:
//!
//! - `0 # ? . ,` a number's digits: always shown, shown if there is one, a space if there is none; the decimal sign; groups
//!   of three, or after the last digit thousands left out; `%` hundredths; `E+00` a power of ten;
//! - `yyyy yy mmmm mmm mm m dddd ddd dd d hh h mm ss ss.00 AM/PM` dates and times, `[h] [m] [s]` a length of time;
//! - `"text"`, `\x` and the signs `$ - + / ( ) :` and a space as they are, `_x` a space as wide as x, `*x` nothing;
//! - `@` the text; `General` the number as it is without a format;
//! - up to four parts between `;`: numbers above 0, below 0, 0, and texts; `[Red]` and the other colours, and conditions such
//!   as `[>=100]`, before a part.
use crate::dates;
use crate::maths;
use crate::value::{general, Decimal, Error, Locale, Rounding, Value, DIGITS};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The colours a part may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour { Black, Blue, Cyan, Green, Magenta, Red, White, Yellow }

pub(crate) const COLOURS: [(&str, Colour); 8] = [("black", Colour::Black), ("blue", Colour::Blue), ("cyan", Colour::Cyan), ("green", Colour::Green), ("magenta", Colour::Magenta), ("red", Colour::Red), ("white", Colour::White), ("yellow", Colour::Yellow)];

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    Text(String),
    /// `0`, `#` or `?`.
    Digit(char),
    Point,
    Percent,
    /// `E+` or `E-`, and the digits its power has at least.
    Power(bool, usize),
    General,
    Whole, // @
    Year(usize), Month(usize), Day(usize), Hour(usize), Minute(usize), Second(usize),
    /// Digits of a second's part.
    Part(usize),
    /// Hours, minutes or seconds in all, and their digits.
    Length(char, usize),
    Half,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Condition { pub sign: Sign, pub than: f64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign { Less, LessOrSame, More, MoreOrSame, Same, Other }

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Part { pub pieces: Vec<Piece>, pub colour: Option<Colour>, pub condition: Option<Condition>, /** Digits in groups of three. */ pub groups: bool, /** Thousands left out. */ pub thousands: u32 }

/// A format taken apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Format { pub(crate) parts: Vec<Part> }

impl Format {
    /// `General`.
    pub fn plain() -> Self { Self { parts: vec![Part { pieces: vec![Piece::General], ..Part::default() }] } }

    pub fn new(text: &str) -> Result<Self, Error> {
        let characters: Vec<char> = text.chars().collect();
        let (mut parts, mut at) = (Vec::new(), 0);
        loop {
            let part = Self::part(&characters, &mut at)?;
            parts.push(part);
            if at >= characters.len() { break; }
            at += 1;
        }
        if parts.len() > 4 { return Err(Error::Value); }
        Ok(Self { parts })
    }

    fn part(text: &[char], at: &mut usize) -> Result<Part, Error> {
        let mut part = Part::default();
        let mut commas = 0; // since the last digit
        let said = |part: &mut Part, c: char| if let Some(Piece::Text(text)) = part.pieces.last_mut() { text.push(c) } else { part.pieces.push(Piece::Text(String::from(c))) };
        while let Some(&c) = text.get(*at).filter(|&&c| c != ';') {
            let run = text[*at..].iter().take_while(|other| other.eq_ignore_ascii_case(&c)).count();
            let is = |word: &str| word.chars().enumerate().all(|(n, w)| text.get(*at + n).is_some_and(|t| t.eq_ignore_ascii_case(&w)));
            let mut took = 1;
            match c.to_ascii_lowercase() {
                '0' | '#' | '?' => {
                    if commas > 0 { part.groups = true; commas = 0; }
                    // Digits after the seconds' sign are a second's part.
                    let seconds = matches!(part.pieces.as_slice(), [.., Piece::Second(_) | Piece::Length('s', _), Piece::Point]);
                    if seconds && c == '0' { took = run; part.pieces.pop(); part.pieces.push(Piece::Part(run)); } else { part.pieces.push(Piece::Digit(c)); }
                }
                '.' => part.pieces.push(Piece::Point),
                ',' => if part.pieces.iter().any(|piece| matches!(piece, Piece::Digit(_))) { commas += 1; } else { said(&mut part, c) },
                '%' => part.pieces.push(Piece::Percent),
                'e' if matches!(text.get(*at + 1), Some('+' | '-')) => {
                    let digits = text[*at + 2..].iter().take_while(|c| matches!(c, '0' | '#' | '?')).count();
                    if digits == 0 { return Err(Error::Value); }
                    took = 2 + digits;
                    part.pieces.push(Piece::Power(text[*at + 1] == '+', digits));
                }
                'g' if is("general") => { took = 7; part.pieces.push(Piece::General); }
                'a' if is("am/pm") => { took = 5; part.pieces.push(Piece::Half); }
                'a' if is("a/p") => { took = 3; part.pieces.push(Piece::Half); }
                '@' => part.pieces.push(Piece::Whole),
                'y' => { took = run; part.pieces.push(Piece::Year(run)); }
                'm' => {
                    took = run;
                    // After hours m is minutes; before seconds as well, which is seen when they come.
                    let clock = part.pieces.iter().rev().find(|piece| !matches!(piece, Piece::Text(_)));
                    part.pieces.push(if run <= 2 && matches!(clock, Some(Piece::Hour(_) | Piece::Length('h', _))) { Piece::Minute(run) } else { Piece::Month(run) });
                }
                'd' => { took = run; part.pieces.push(Piece::Day(run)); }
                'h' => { took = run; part.pieces.push(Piece::Hour(run)); }
                's' => { took = run; Self::minutes(&mut part.pieces); part.pieces.push(Piece::Second(run)); }
                '[' => {
                    let end = text[*at..].iter().position(|&c| c == ']').ok_or(Error::Value)?;
                    let inside: String = text[*at + 1..*at + end].iter().collect::<String>().to_lowercase();
                    took = end + 1;
                    let mut letters = inside.chars();
                    match letters.next() {
                        Some(unit @ ('h' | 'm' | 's')) if letters.clone().all(|c| c == unit) => { if unit == 's' { Self::minutes(&mut part.pieces); } part.pieces.push(Piece::Length(unit, inside.len())); }
                        Some('<' | '>' | '=') => part.condition = Some(Condition::new(&inside).ok_or(Error::Value)?),
                        // A currency and a language: [$€-407].
                        Some('$') => for c in letters.take_while(|&c| c != '-') { said(&mut part, c); },
                        _ => part.colour = Some(COLOURS.iter().find(|(name, _)| *name == inside).ok_or(Error::Value)?.1),
                    }
                }
                '"' => {
                    let end = text[*at + 1..].iter().position(|&c| c == '"').ok_or(Error::Value)?;
                    for &c in &text[*at + 1..*at + 1 + end] { said(&mut part, c); }
                    took = end + 2;
                }
                '\\' => { said(&mut part, *text.get(*at + 1).ok_or(Error::Value)?); took = 2; }
                '_' => { text.get(*at + 1).ok_or(Error::Value)?; said(&mut part, ' '); took = 2; }
                '*' => { text.get(*at + 1).ok_or(Error::Value)?; took = 2; }
                letter if letter.is_ascii_alphabetic() => return Err(Error::Value),
                _ => said(&mut part, c),
            }
            *at += took;
        }
        part.thousands = commas;
        Ok(part)
    }

    // The m right before seconds is minutes.
    fn minutes(pieces: &mut [Piece]) { if let Some(piece) = pieces.iter_mut().rev().find(|piece| !matches!(piece, Piece::Text(_))) { if let Piece::Month(run @ 1..=2) = *piece { *piece = Piece::Minute(run); } } }

    /// Whether it shows dates or times.
    pub fn is_date(&self) -> bool { self.parts.iter().any(Part::is_date) }

    /// The value as the format shows it, and the colour it asks for.
    pub fn show(&self, value: &Value, locale: Locale) -> (String, Option<Colour>) {
        let number = match value {
            Value::Number(number) => *number,
            Value::Empty => return (String::new(), None),
            Value::Error(error) => return (String::from(error.name()), None),
            Value::Logical(logical) => return (String::from(if *logical { "TRUE" } else { "FALSE" }), None),
            Value::Text(text) => {
                // The fourth part, or the only one that has the text.
                let part = self.parts.get(3).or(self.parts.iter().find(|part| part.pieces.contains(&Piece::Whole)));
                let Some(part) = part else { return (String::from(&**text), None) };
                let mut out = String::new();
                for piece in &part.pieces { match piece { Piece::Text(text) => out += text, Piece::Whole => out += text, _ => {} } }
                return (out, part.colour);
            }
        };
        let numbers = &self.parts[..self.parts.len().min(3)];
        let conditions = numbers.iter().any(|part| part.condition.is_some());
        let (part, bare) = if conditions {
            // The first whose condition holds; one without a condition takes the rest.
            match numbers.iter().find(|part| part.condition.is_none_or(|condition| condition.holds(number))) { Some(part) => (part, false), None => return (general(number, 10, locale), None) }
        } else {
            match (numbers.len(), number) { (1, _) => (&numbers[0], false), (_, n) if n < 0.0 => (&numbers[1], true), (3, n) if n == 0.0 => (&numbers[2], false), _ => (&numbers[0], false) }
        };
        // A part of its own for numbers below 0 says so itself.
        (part.number(if bare { -number } else { number }, locale), part.colour)
    }
}

impl Condition {
    pub(crate) fn new(text: &str) -> Option<Self> {
        let (sign, rest) = [("<=", Sign::LessOrSame), (">=", Sign::MoreOrSame), ("<>", Sign::Other), ("<", Sign::Less), (">", Sign::More), ("=", Sign::Same)].iter().find_map(|&(name, sign)| text.strip_prefix(name).map(|rest| (sign, rest)))?;
        Some(Self { sign, than: crate::value::read(rest, Locale::default())? })
    }
    fn holds(&self, number: f64) -> bool { match self.sign { Sign::Less => number < self.than, Sign::LessOrSame => number <= self.than, Sign::More => number > self.than, Sign::MoreOrSame => number >= self.than, Sign::Same => number == self.than, Sign::Other => number != self.than } }
}

impl Part {
    pub(crate) fn is_date(&self) -> bool { self.pieces.iter().any(|piece| matches!(piece, Piece::Year(_) | Piece::Month(_) | Piece::Day(_) | Piece::Hour(_) | Piece::Minute(_) | Piece::Second(_) | Piece::Length(..) | Piece::Half)) }

    fn number(&self, number: f64, locale: Locale) -> String {
        if self.is_date() { return self.date(number, locale); }
        if !self.pieces.iter().any(|piece| matches!(piece, Piece::Digit(_))) {
            let mut out = String::new();
            for piece in &self.pieces { match piece { Piece::Text(text) => out += text, Piece::General | Piece::Whole => out += &general(number, 10, locale), Piece::Percent => out.push('%'), Piece::Point => out.push(locale.point()), _ => {} } }
            return out;
        }
        let percent = self.pieces.iter().filter(|piece| **piece == Piece::Percent).count() as i32;
        let point = self.pieces.iter().position(|piece| *piece == Piece::Point);
        let power = self.pieces.iter().position(|piece| matches!(piece, Piece::Power(..)));
        let count = |from: usize, to: usize| self.pieces[from.min(to)..to].iter().filter(|piece| matches!(piece, Piece::Digit(_))).count();
        let end = power.unwrap_or(self.pieces.len());
        let (before, after) = (count(0, point.unwrap_or(end).min(end)), point.map_or(0, |point| count(point, end)));
        let mut decimal = Decimal::new(number).shifted(2 * percent - 3 * self.thousands as i32);
        let mut exponent = 0;
        if power.is_some() && !decimal.is_zero() {
            // As many digits before the decimal sign as there are places for them, the power a multiple of their number.
            let step = before.max(1) as i32;
            for _ in 0..2 {
                exponent = decimal.exponent().div_euclid(step) * step;
                let rounded = decimal.clone().shifted(-exponent).round(after as i32, Rounding::Nearest);
                if rounded.exponent() < step || rounded.is_zero() { decimal = rounded; break; }
                decimal = rounded.shifted(exponent); // rounded up to one digit more
            }
        } else { decimal = decimal.round(after as i32, Rounding::Nearest); }

        let mut out = String::new();
        if decimal.negative { out.push('-'); }
        let (whole, mut place) = (decimal.whole().max(before), 0);
        let mut left = whole; // digits still to come before the decimal sign
        let mut shown = false;
        let mut digit = |out: &mut String, left: &mut usize, sign: char| {
            let value = decimal.digit(-(*left as i32));
            shown |= *left <= decimal.whole() && !decimal.is_zero() || sign == '0';
            if shown { out.push((value + b'0') as char); if self.groups && *left > 1 && (*left - 1) % 3 == 0 { out.push(locale.group()); } } else if sign == '?' { out.push(' '); }
            *left -= 1;
        };
        let mut fraction = false;
        // Digits after the last one that is not 0 are shown for `0` only, and those before such a `0`.
        let last = self.pieces[point.unwrap_or(end)..end].iter().filter(|piece| matches!(piece, Piece::Digit(_))).enumerate().filter(|(_, piece)| **piece == Piece::Digit('0')).map(|(n, _)| n + 1).last().unwrap_or(0).max(decimal.places());
        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => out += text,
                Piece::Digit(sign) if !fraction => {
                    // The first place takes the digits there is no other place for.
                    if left == whole { while left > before { digit(&mut out, &mut left, '0'); } }
                    digit(&mut out, &mut left, *sign);
                }
                Piece::Digit(sign) => {
                    if (place as usize) < last { out.push((decimal.digit(place) + b'0') as char); } else if *sign == '?' { out.push(' '); }
                    place += 1;
                }
                Piece::Point => {
                    if before == 0 { while left > 0 { digit(&mut out, &mut left, '0'); } }
                    if !fraction { out.push(locale.point()); }
                    fraction = true;
                }
                Piece::Percent => out.push('%'),
                Piece::Power(plus, digits) => {
                    out.push('E');
                    if exponent < 0 { out.push('-'); } else if *plus { out.push('+'); }
                    let power = alloc::format!("{:0width$}", exponent.unsigned_abs(), width = *digits);
                    out += &power;
                }
                _ => {}
            }
        }
        out
    }

    fn date(&self, number: f64, locale: Locale) -> String {
        use core::fmt::Write;
        let parts = self.pieces.iter().map(|piece| if let Piece::Part(digits) = piece { *digits } else { 0 }).max().unwrap_or(0).min(9);
        // Rounded to the smallest unit shown of a second, so that 14:59:59.9996 is 15:00:00.
        let scale = maths::pow(10.0, parts as f64);
        let length = self.pieces.iter().any(|piece| matches!(piece, Piece::Length(..)));
        let whole = if length { 0.0 } else { maths::floor(number) };
        let mut ticks = maths::round((number - whole).abs() * 86_400.0 * scale) as u64;
        let mut day = whole as i64;
        let of_day = 86_400 * scale as u64;
        if !length && ticks >= of_day { day += 1; ticks -= of_day; }
        // A date before the year 1 or after 9999 has no name.
        if !length && !(dates::FIRST..=dates::LAST).contains(&day) || length && number.abs() > 1e7 { return String::from("###"); }
        let (part, seconds) = (ticks % scale as u64, ticks / scale as u64);
        let (year, month, of_month) = dates::date(day);
        let names = locale.russian as usize;
        let half = self.pieces.contains(&Piece::Half);
        let mut out = String::new();
        if length && number < 0.0 && ticks > 0 { out.push('-'); }
        for (at, piece) in self.pieces.iter().enumerate() {
            let hour = seconds / 3600 % 24;
            let _ = match piece {
                Piece::Text(text) => { out += text; Ok(()) }
                Piece::Year(1 | 2) => write!(out, "{:02}", year % 100),
                Piece::Year(_) => write!(out, "{:04}", year),
                Piece::Month(1) => write!(out, "{}", month),
                Piece::Month(2) => write!(out, "{:02}", month),
                Piece::Month(3) => { out += dates::SHORT_MONTHS[names][month as usize - 1]; Ok(()) }
                Piece::Month(4) => {
                    // A Russian month after a day: 24 декабря.
                    let after_day = self.pieces[..at].iter().any(|piece| matches!(piece, Piece::Day(1 | 2)));
                    out += if locale.russian && after_day { dates::OF_MONTHS[month as usize - 1] } else { dates::MONTHS[names][month as usize - 1] };
                    Ok(())
                }
                Piece::Month(_) => { out.extend(dates::MONTHS[names][month as usize - 1].chars().take(1)); Ok(()) }
                Piece::Day(1) => write!(out, "{}", of_month),
                Piece::Day(2) => write!(out, "{:02}", of_month),
                Piece::Day(3) => { out += dates::SHORT_DAYS[names][dates::weekday(day) as usize]; Ok(()) }
                Piece::Day(_) => { out += dates::DAYS[names][dates::weekday(day) as usize]; Ok(()) }
                Piece::Hour(digits) => { let hour = if half { (hour + 11) % 12 + 1 } else { hour }; write!(out, "{:0width$}", hour, width = (*digits).min(2)) }
                Piece::Minute(digits) => write!(out, "{:0width$}", seconds / 60 % 60, width = (*digits).min(2)),
                Piece::Second(digits) => write!(out, "{:0width$}", seconds % 60, width = (*digits).min(2)),
                Piece::Part(digits) => { let digits = (*digits).min(9); write!(out, "{}{:0width$}", locale.point(), part / 10u64.pow((parts - digits) as u32), width = digits) }
                Piece::Length(unit, digits) => write!(out, "{:0width$}", seconds / match unit { 'h' => 3600, 'm' => 60, _ => 1 }, width = (*digits).min(9)),
                Piece::Half => { out += if hour < 12 { "AM" } else { "PM" }; Ok(()) }
                Piece::Point => { out.push('.'); Ok(()) }
                Piece::Digit(digit) => { out.push(*digit); Ok(()) }
                Piece::Percent => { out.push('%'); Ok(()) }
                Piece::General | Piece::Whole => { out += &general(number, DIGITS, locale); Ok(()) }
                Piece::Power(..) => Ok(()),
            };
        }
        out
    }
}
