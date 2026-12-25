//! What cells hold (259-APP-0288): numbers, texts, logical values and errors; how numbers are read, rounded and written.
use crate::maths;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Null, Div0, Value, Ref, Name, Num, NA, /** The cell depends on itself. */ Circ }

impl Error {
    const ALL: [(Error, &'static str); 8] = [(Error::Null, "#NULL!"), (Error::Div0, "#DIV/0!"), (Error::Value, "#VALUE!"), (Error::Ref, "#REF!"), (Error::Name, "#NAME?"), (Error::Num, "#NUM!"), (Error::NA, "#N/A"), (Error::Circ, "#CIRC!")];
    pub fn name(self) -> &'static str { Self::ALL[self as usize].1 }
    /// The error whose name `text` begins with.
    pub fn at_start(text: &str) -> Option<Self> { Self::ALL.iter().find(|(_, name)| text.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name))).map(|&(error, _)| error) }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value { Empty, Number(f64), Text(Rc<str>), Logical(bool), Error(Error) }

impl Value {
    pub fn text(text: &str) -> Self { Value::Text(Rc::from(text)) }
    /// A computed number; what is none (an overflow, a root of a negative number) is an error.
    pub fn number(number: f64) -> Self { if number.is_finite() { Value::Number(number) } else { Value::Error(Error::Num) } }
    // Numbers come before texts, texts before logical values, then errors; empty cells are last.
    fn rank(&self) -> u8 { match self { Value::Number(_) => 0, Value::Text(_) => 1, Value::Logical(_) => 2, Value::Error(_) => 3, Value::Empty => 4 } }
    /// The order values are sorted in: capitals and small letters are the same.
    pub fn order(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Value::Number(a), Value::Number(b)) => if same(*a, *b) { Ordering::Equal } else { a.total_cmp(b) },
            (Value::Text(a), Value::Text(b)) => letters(a).cmp(letters(b)),
            (Value::Logical(a), Value::Logical(b)) => a.cmp(b),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

// Letters as they are compared: small ones, and ё right after е.
fn letters(text: &str) -> impl Iterator<Item = (u32, bool)> + '_ { text.chars().flat_map(char::to_lowercase).map(|c| if c == 'ё' { ('е' as u32, true) } else { (c as u32, false) }) }

/// Whether two numbers are the same but for the last bits that decimal fractions lose: 0.1 + 0.2 and 0.3.
pub fn same(a: f64, b: f64) -> bool { a == b || (a - b).abs() < a.abs() * (1.0 / (1u64 << 48) as f64) }
/// The sum, 0 where only those last bits are left of it.
pub fn sum(a: f64, b: f64) -> f64 { let sum = a + b; if (a < 0.0) != (b < 0.0) && same(a, -b) { 0.0 } else { sum } }

/// How a user's numbers are written: the decimal sign, and the names of months and days.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Locale { /** 1,5 and not 1.5; a function's arguments are then parted by `;` only. */ pub comma: bool, /** The names of months and days in Russian. */ pub russian: bool }

impl Locale {
    /// The same with a point in numbers: how a filter's texts are kept.
    pub fn neutral(self) -> Self { Self { comma: false, ..self } }
    pub fn point(self) -> char { if self.comma { ',' } else { '.' } }
    /// Between groups of three digits.
    pub fn group(self) -> char { if self.comma { '\u{A0}' } else { ',' } }
    fn groups(self, c: char) -> bool { if self.comma { matches!(c, ' ' | '\u{A0}' | '\u{202F}') } else { c == ',' } }
}

/// The number `text` is, if it is one: a sign, groups of three digits, an exponent and % are understood.
pub fn read(text: &str, locale: Locale) -> Option<f64> {
    let text = text.trim();
    let (text, percent) = match text.strip_suffix('%') { Some(text) => (text.trim_end(), true), None => (text, false) };
    let mut plain = String::with_capacity(text.len());
    let characters: Vec<char> = text.chars().collect();
    let (mut at, mut digits, mut point, mut run) = (0, 0, false, 0);
    if let Some('+' | '-' | '\u{2212}') = characters.first() { plain.push(if characters[0] == '+' { '+' } else { '-' }); at = 1; }
    while let Some(&c) = characters.get(at) {
        if c.is_ascii_digit() { plain.push(c); digits += 1; run += 1; }
        else if c == locale.point() && !point { plain.push('.'); point = true; }
        else if locale.groups(c) && !point && (1..=3).contains(&run) && characters.len() >= at + 4 && characters[at + 1..at + 4].iter().all(char::is_ascii_digit) && !characters.get(at + 4).is_some_and(char::is_ascii_digit) { run = 0; }
        else { break; }
        at += 1;
    }
    if digits == 0 { return None; }
    if let Some('e' | 'E') = characters.get(at) {
        plain.push('e');
        at += 1;
        if let Some(&sign @ ('+' | '-')) = characters.get(at) { plain.push(sign); at += 1; }
        if !characters.get(at).is_some_and(char::is_ascii_digit) { return None; }
        while let Some(c) = characters.get(at).filter(|c| c.is_ascii_digit()) { plain.push(*c); at += 1; }
    }
    if at < characters.len() { return None; }
    let number: f64 = plain.parse().ok()?;
    let number = if percent { number / 100.0 } else { number };
    number.is_finite().then_some(number)
}

/// A number in decimal digits, 15 of them: what a double keeps of any decimal fraction. Rounding is done on these, so
/// that 2.675 rounds to 2.68 as it does on paper, though the double nearest to it is a little less.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal { pub negative: bool, /** The digits, none 0 at the start. */ digits: Vec<u8>, /** How many of them are before the decimal sign; below 0, zeros after it. */ point: i32 }

pub const DIGITS: usize = 15;

impl Decimal {
    pub fn new(number: f64) -> Self {
        if number == 0.0 || !number.is_finite() { return Self { negative: false, digits: Vec::new(), point: 0 }; }
        let text = format!("{:.*e}", DIGITS - 1, number);
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mut decimal = Self { negative: number < 0.0, digits: mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect(), point: exponent.parse::<i32>().unwrap_or(0) + 1 };
        decimal.trim();
        decimal
    }
    fn trim(&mut self) {
        while self.digits.last() == Some(&0) { self.digits.pop(); }
        if self.digits.is_empty() { (self.negative, self.point) = (false, 0); }
    }
    pub fn is_zero(&self) -> bool { self.digits.is_empty() }
    /// The digits after the decimal sign that are not 0 at the end.
    pub fn places(&self) -> usize { (self.digits.len() as i32 - self.point).max(0) as usize }
    /// The digits before the decimal sign.
    pub fn whole(&self) -> usize { self.point.max(0) as usize }
    /// The digit at `place` after the decimal sign, from 0; below 0 before it.
    pub fn digit(&self, place: i32) -> u8 { let at = self.point + place; if at < 0 { 0 } else { self.digits.get(at as usize).copied().unwrap_or(0) } }
    /// The power of ten of the first digit.
    pub fn exponent(&self) -> i32 { if self.is_zero() { 0 } else { self.point - 1 } }
    /// Times ten to the power `by`.
    pub fn shifted(mut self, by: i32) -> Self { if !self.is_zero() { self.point += by; } self }

    /// Rounded to `places` digits after the decimal sign (below 0: before it).
    pub fn round(mut self, places: i32, how: Rounding) -> Self {
        let keep = self.point.saturating_add(places);
        if keep >= self.digits.len() as i32 { return self; }
        let up = match how { Rounding::Nearest => keep >= 0 && self.digits[keep as usize] >= 5, Rounding::Away => !self.digits.is_empty(), Rounding::Zero => false };
        self.digits.truncate(keep.max(0) as usize);
        if up {
            // One more in the last place kept, which may be before the first digit there was.
            if keep < 0 { self.point -= keep; }
            let mut at = self.digits.len();
            loop {
                if at == 0 { self.digits.insert(0, 1); self.point += 1; break; }
                at -= 1;
                if self.digits[at] < 9 { self.digits[at] += 1; self.digits.truncate(at + 1); break; }
                self.digits[at] = 0;
            }
        }
        self.trim();
        self
    }

    pub fn number(&self) -> f64 {
        let mut text = String::from(if self.negative { "-0." } else { "0." });
        text.extend(self.digits.iter().map(|digit| (digit + b'0') as char));
        text += &format!("e{}", self.point);
        text.parse().unwrap_or(0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding { Nearest, /** Away from 0. */ Away, /** Towards 0. */ Zero }

/// A number rounded to `places` digits after the decimal sign, half of the last one away from 0.
pub fn round(number: f64, places: i32, how: Rounding) -> f64 {
    // A number this large has no fraction.
    if places >= 0 && number.abs() >= (1u64 << 52) as f64 { return number; }
    Decimal::new(number).round(places, how).number()
}

/// The next whole number below, or the one it is but for its last bits.
pub fn floor(number: f64) -> f64 { let near = maths::round(number); if same(number, near) { near } else { maths::floor(number) } }

/// A number as it is written without a format, `digits` of it at most: 0.1, 1200000, 1.5E+20.
pub fn general(number: f64, digits: usize, locale: Locale) -> String { written(number, digits, false, locale) }
/// The same in at most `width` characters: with fewer digits, or with an exponent where all its digits before the point
/// have no room; None where that has none either.
pub fn general_within(number: f64, width: usize, locale: Locale) -> Option<String> {
    [false, true].into_iter().find_map(|exponent| (1..=width.min(DIGITS)).rev().map(|digits| written(number, digits, exponent, locale)).find(|text| text.chars().count() <= width))
}
fn written(number: f64, digits: usize, with_exponent: bool, locale: Locale) -> String {
    let mut decimal = Decimal::new(number);
    if decimal.is_zero() { return String::from("0"); }
    let digits = digits.clamp(1, DIGITS);
    let scientific = |decimal: &Decimal| with_exponent || !(-5..DIGITS as i32).contains(&decimal.exponent());
    let places = digits as i32 - 1 - decimal.exponent();
    decimal = decimal.round(places, Rounding::Nearest);
    let mut out = String::new();
    if decimal.negative { out.push('-'); }
    let exponent = decimal.exponent();
    if scientific(&decimal) { decimal = decimal.shifted(-exponent); }
    let shown = decimal.exponent() == exponent && !with_exponent;
    for place in -(decimal.whole().max(1) as i32)..0 { out.push((decimal.digit(place) + b'0') as char); }
    if decimal.places() > 0 { out.push(locale.point()); for place in 0..decimal.places() as i32 { out.push((decimal.digit(place) + b'0') as char); } }
    if !shown { out += &format!("E{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.unsigned_abs()); }
    out
}
