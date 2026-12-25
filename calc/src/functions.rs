//! The functions of formulas (259-APP-0288), by their definitions in OpenFormula (ODF 1.3 part 4, chapter 6). CONCAT,
//! IFS, MAXIFS, MINIFS, SWITCH, TEXTJOIN and XLOOKUP are not in it: they do what they do in other spreadsheets.
use crate::dates;
use crate::eval::{compare, power, whole, Answer, Eval, Mask, Operand, Stop, Sum};
use crate::format::Format;
use crate::formula::{Area, At, Expression, COLUMNS, ROWS};
use crate::maths;
use crate::value::{floor, round, same, Error, Rounding, Value};
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// How the cell of a formula shows its value, when the user gave it no format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown { Plain, Date, Time, DateTime }

type Run = fn(&Eval, &[Expression]) -> Answer<Operand>;

pub struct Function { pub name: &'static str, /** How many arguments it takes. */ pub least: u8, pub most: u8, /** Its value is another one each time. */ pub volatile: bool, pub shown: Shown, pub run: Run }

const fn f(name: &'static str, least: u8, most: u8, run: Run) -> Function { Function { name, least, most, volatile: false, shown: Shown::Plain, run } }
const fn shown(name: &'static str, least: u8, most: u8, shown: Shown, run: Run) -> Function { Function { name, least, most, volatile: false, shown, run } }
const fn volatile(name: &'static str, least: u8, most: u8, shown: Shown, run: Run) -> Function { Function { name, least, most, volatile: true, shown, run } }

const MANY: u8 = u8::MAX;
type Arguments<'a> = &'a [Expression];

/// Other names of the same functions.
const OTHER_NAMES: [(&str, &str); 9] = [("CONCATENATE", "CONCAT"), ("MODE.SNGL", "MODE"), ("PERCENTILE.INC", "PERCENTILE"), ("QUARTILE.INC", "QUARTILE"), ("RANK.EQ", "RANK"), ("STDEV.P", "STDEVP"), ("STDEV.S", "STDEV"), ("VAR.P", "VARP"), ("VAR.S", "VAR")];

/// The function's number in [`ALL`]; `name` is in capitals.
pub fn find(name: &str) -> Option<usize> {
    let name = OTHER_NAMES.iter().find(|(other, _)| *other == name).map_or(name, |(_, name)| name);
    ALL.binary_search_by(|function| function.name.cmp(name)).ok()
}

/// By name, in order.
pub static ALL: [Function; 138] = [
    f("ABS", 1, 1, |e, a| math(e, a, maths::fabs)),
    f("ACOS", 1, 1, |e, a| math(e, a, maths::acos)),
    f("AND", 1, MANY, |e, a| { let mut all = true; e.logicals(a, &mut |logical| all &= logical)?; Ok(all.into()) }),
    f("ASIN", 1, 1, |e, a| math(e, a, maths::asin)),
    f("ATAN", 1, 1, |e, a| math(e, a, maths::atan)),
    f("ATAN2", 2, 2, |e, a| { let (x, y) = (e.number(&a[0])?, e.number(&a[1])?); if x == 0.0 && y == 0.0 { return Err(Error::Div0.into()); } Ok(maths::atan2(y, x).into()) }),
    f("AVERAGE", 1, MANY, |e, a| { let (sum, count) = added(e, a)?; mean(sum, count) }),
    f("AVERAGEIF", 2, 3, |e, a| { let (sum, count) = added_if(e, a)?; mean(sum, count) }),
    f("AVERAGEIFS", 3, MANY, |e, a| { let (sum, count) = added_where(e, Some(e.area(&a[0])?), &a[1..])?; mean(sum, count) }),
    f("CEILING", 1, 3, |e, a| to_multiple(e, a, true)),
    f("CHOOSE", 2, MANY, |e, a| { let which = e.integer(&a[0])?; match usize::try_from(which).ok().filter(|&which| which >= 1).and_then(|which| a.get(which)) { Some(argument) => e.operand(argument), None => Err(Error::Value.into()) } }),
    f("COLUMN", 0, 1, |e, a| Ok((match a { [] => e.at.column, _ => e.area(&a[0])?.columns.0 } as f64 + 1.0).into())),
    f("COLUMNS", 1, 1, |e, a| Ok((e.area(&a[0])?.width() as f64).into())),
    f("COMBIN", 2, 2, |e, a| {
        let (n, k) = (floor(e.number(&a[0])?), floor(e.number(&a[1])?));
        if k < 0.0 || n < k || n > 1e9 { return Err(Error::Num.into()); }
        let (k, mut ways) = (k.min(n - k) as u32, 1.0);
        for i in 0..k { ways = ways * (n - i as f64) / (i as f64 + 1.0); if ways > f64::MAX { break; } }
        Ok(round(ways, 0, Rounding::Nearest).into())
    }),
    f("CONCAT", 1, MANY, |e, a| { let mut text = String::new(); texts(e, a, &mut |part| e.join(&mut text, part))?; Ok((&*text).into()) }),
    f("COS", 1, 1, |e, a| math(e, a, maths::cos)),
    f("COUNT", 1, MANY, |e, a| {
        let mut count = 0u64;
        for argument in a {
            match e.operand(argument) {
                Ok(Operand::Area(area)) => e.each(area, &mut |_, _, value| { count += matches!(value, Value::Number(_)) as u64; Ok(true) })?,
                Ok(Operand::Value(value)) => count += (value != Value::Empty && e.to_number(&value).is_ok()) as u64,
                Err(Stop::Error(_)) => {}
                Err(need) => return Err(need),
            }
        }
        Ok((count as f64).into())
    }),
    f("COUNTA", 1, MANY, |e, a| {
        let mut count = 0u64;
        for argument in a {
            match e.operand(argument) {
                Ok(Operand::Area(area)) => e.each(area, &mut |_, _, _| { count += 1; Ok(true) })?,
                Ok(Operand::Value(_)) | Err(Stop::Error(_)) => count += 1,
                Err(need) => return Err(need),
            }
        }
        Ok((count as f64).into())
    }),
    f("COUNTBLANK", 1, 1, |e, a| { let area = e.area(&a[0])?; let mut full = 0u64; e.each(area, &mut |_, _, value| { full += !matches!(value, Value::Text(text) if text.is_empty()) as u64; Ok(true) })?; Ok(((area.width() as u64 * area.height() as u64 - full) as f64).into()) }),
    f("COUNTIF", 2, 2, |e, a| counted(e, a)),
    f("COUNTIFS", 2, MANY, |e, a| counted(e, a)),
    shown("DATE", 3, 3, Shown::Date, |e, a| {
        let (year, month, day) = (e.integer(&a[0])?, e.integer(&a[1])?, e.integer(&a[2])?);
        // Two digits of a year are from 1930 to 2029, as in a date that is typed.
        let year = match year { 0..=29 => year + 2000, 30..=99 => year + 1900, year => year };
        dates::day(year, month, day).map(|day| (day as f64).into()).ok_or(Error::Num.into())
    }),
    f("DATEDIF", 3, 3, |e, a| {
        let (start, end) = (e.day(&a[0])?, e.day(&a[1])?);
        if start > end { return Err(Error::Num.into()); }
        let ((y1, m1, d1), (y2, m2, d2)) = (dates::date(start), dates::date(end));
        let months = (y2 - y1) * 12 + m2 - m1 - (d2 < d1) as i64;
        let since = |months: i64| dates::months_later(start, months).map_or(0, |from| end - from);
        let unit = e.text(&a[2])?.to_lowercase();
        Ok((match unit.as_str() { "y" => months / 12, "m" => months, "d" => end - start, "ym" => months % 12, "md" => since(months), "yd" => since(months / 12 * 12), _ => return Err(Error::Num.into()) } as f64).into())
    }),
    shown("DATEVALUE", 1, 1, Shown::Date, |e, a| dates::read_date(&e.text(&a[0])?, e.locale()).map(|(number, _)| maths::floor(number).into()).ok_or(Error::Value.into())),
    f("DAY", 1, 1, |e, a| Ok((dates::date(e.day(&a[0])?).2 as f64).into())),
    f("DAYS", 2, 2, |e, a| Ok((e.number(&a[0])? - e.number(&a[1])?).into())),
    f("DEGREES", 1, 1, |e, a| math(e, a, f64::to_degrees)),
    shown("EDATE", 2, 2, Shown::Date, |e, a| dates::months_later(e.day(&a[0])?, e.integer(&a[1])?).map(|day| (day as f64).into()).ok_or(Error::Num.into())),
    shown("EOMONTH", 2, 2, Shown::Date, |e, a| {
        let (year, month, _) = dates::date(e.day(&a[0])?);
        let next = month.checked_add(e.integer(&a[1])?).and_then(|month| month.checked_add(1));
        next.and_then(|next| dates::day(year, next, 1)).map(|day| (day as f64 - 1.0).into()).ok_or(Error::Num.into())
    }),
    f("EXACT", 2, 2, |e, a| Ok((e.text(&a[0])? == e.text(&a[1])?).into())),
    f("EXP", 1, 1, |e, a| math(e, a, maths::exp)),
    f("FACT", 1, 1, |e, a| { let n = floor(e.number(&a[0])?); if !(0.0..=170.0).contains(&n) { return Err(Error::Num.into()); } Ok((1..=n as u32).fold(1.0, |all, i| all * i as f64).into()) }),
    f("FALSE", 0, 0, |_, _| Ok(false.into())),
    f("FIND", 2, 3, |e, a| {
        let (what, text, start) = (e.text(&a[0])?, e.text(&a[1])?, start(e, a, 2)?);
        let from = place(&text, start).ok_or(Error::Value)?;
        text[from..].find(&*what).map(|at| ((start + text[from..from + at].chars().count()) as f64 + 1.0).into()).ok_or(Error::Value.into())
    }),
    f("FLOOR", 1, 3, |e, a| to_multiple(e, a, false)),
    f("FV", 3, 5, |e, a| {
        let (rate, periods, payment, now, due) = money(e, a)?;
        let grown = power(1.0 + rate, periods)?;
        Ok((-(now * grown + payment * (1.0 + rate * due) * all_periods(rate, periods, grown))).into())
    }),
    f("HLOOKUP", 3, 4, |e, a| looked_up(e, a, false)),
    f("HOUR", 1, 1, |e, a| Ok((dates::clock(e.number(&a[0])?).1 as f64).into())),
    f("IF", 1, 3, |e, a| match (e.logical(&a[0])?, a) { (true, [_, then, ..]) => e.operand(then), (false, [_, _, other]) => e.operand(other), (logical, _) => Ok(logical.into()) }),
    f("IFERROR", 2, 2, |e, a| match e.value(&a[0]) { Err(Stop::Error(_)) => e.operand(&a[1]), other => other.map(Operand::Value) }),
    f("IFNA", 2, 2, |e, a| match e.value(&a[0]) { Err(Stop::Error(Error::NA)) => e.operand(&a[1]), other => other.map(Operand::Value) }),
    f("IFS", 2, MANY, |e, a| { for pair in a.chunks(2) { let [test, value] = pair else { break }; if e.logical(test)? { return e.operand(value); } } Err(Error::NA.into()) }),
    f("INDEX", 1, 3, |e, a| {
        let area = e.area(&a[0])?;
        let (mut row, mut column) = (e.integer_or(a, 1, 0)?, e.integer_or(a, 2, 0)?);
        // The only number for a row of cells is the column's.
        if a.len() == 2 && area.height() == 1 && area.width() > 1 { (row, column) = (0, row); }
        let part = |at: i64, (first, last): (u32, u32)| match at { 0 => Ok((first, last)), 1.. if at <= (last - first) as i64 + 1 => { let at = first + at as u32 - 1; Ok((at, at)) } _ => Err(Stop::Error(Error::Ref)) };
        Ok(Operand::Area(Area { sheet: area.sheet, columns: part(column, area.columns)?, rows: part(row, area.rows)? }))
    }),
    f("INT", 1, 1, |e, a| math(e, a, floor)),
    f("IRR", 1, 2, |e, a| {
        let mut flows = Vec::new();
        e.numbers(&a[..1], &mut |flow| flows.push(flow))?;
        let guess = e.number_or(a, 1, 0.1)?;
        if !flows.iter().any(|&flow| flow > 0.0) || !flows.iter().any(|&flow| flow < 0.0) { return Err(Error::Num.into()); }
        root(guess, &|rate| flows.iter().rev().fold(0.0, |sum, flow| sum / (1.0 + rate) + flow)).map(Into::into).ok_or(Error::Num.into())
    }),
    f("ISBLANK", 1, 1, |e, a| is(e, a, |value| *value == Value::Empty)),
    f("ISERROR", 1, 1, |e, a| is(e, a, |value| matches!(value, Value::Error(_)))),
    f("ISLOGICAL", 1, 1, |e, a| is(e, a, |value| matches!(value, Value::Logical(_)))),
    f("ISNA", 1, 1, |e, a| is(e, a, |value| *value == Value::Error(Error::NA))),
    f("ISNUMBER", 1, 1, |e, a| is(e, a, |value| matches!(value, Value::Number(_)))),
    f("ISOWEEKNUM", 1, 1, |e, a| Ok((dates::iso_week(e.day(&a[0])?) as f64).into())),
    f("ISTEXT", 1, 1, |e, a| is(e, a, |value| matches!(value, Value::Text(_)))),
    f("LARGE", 2, 2, |e, a| ranked(e, a, true)),
    f("LEFT", 1, 2, |e, a| { let text = e.text(&a[0])?; let end = place(&text, length(e, a, 1, 1)?).unwrap_or(text.len()); Ok((&text[..end]).into()) }),
    f("LEN", 1, 1, |e, a| Ok((e.text(&a[0])?.chars().count() as f64).into())),
    f("LN", 1, 1, |e, a| { let number = e.number(&a[0])?; if number <= 0.0 { return Err(Error::Num.into()); } Ok(maths::log(number).into()) }),
    f("LOG", 1, 2, |e, a| {
        let (number, base) = (e.number(&a[0])?, e.number_or(a, 1, 10.0)?);
        if number <= 0.0 || base <= 0.0 { return Err(Error::Num.into()); }
        if base == 1.0 { return Err(Error::Div0.into()); }
        Ok(if base == 10.0 { maths::log10(number) } else if base == 2.0 { maths::log2(number) } else { maths::log(number) / maths::log(base) }.into())
    }),
    f("LOG10", 1, 1, |e, a| { let number = e.number(&a[0])?; if number <= 0.0 { return Err(Error::Num.into()); } Ok(maths::log10(number).into()) }),
    f("LOOKUP", 2, 3, |e, a| {
        let (what, area) = (sought(e, &a[0])?, e.area(&a[1])?);
        let down = area.height() >= area.width();
        let at = e.nearest(&what, first(area, down), false)?.ok_or(Error::NA)?;
        let results = match a.get(2) { Some(results) => e.area(results)?, None if down => Area { columns: (area.columns.1, area.columns.1), ..area }, None => Area { rows: (area.rows.1, area.rows.1), ..area } };
        if results.width() > 1 && results.height() > 1 { return Err(Error::NA.into()); }
        item(results, results.width() == 1, at)
    }),
    f("LOWER", 1, 1, |e, a| Ok((&*e.text(&a[0])?.to_lowercase()).into())),
    f("MATCH", 2, 3, |e, a| {
        let (what, area) = (sought(e, &a[0])?, e.area(&a[1])?);
        if area.width() > 1 && area.height() > 1 { return Err(Error::NA.into()); }
        let at = match e.number_or(a, 2, 1.0)? { 0.0 => e.find(&what, area, true, false)?, how => e.nearest(&what, area, how < 0.0)? };
        at.map(|at| (at as f64 + 1.0).into()).ok_or(Error::NA.into())
    }),
    f("MAX", 1, MANY, |e, a| { let mut most: Option<f64> = None; e.numbers(a, &mut |number| most = Some(most.map_or(number, |most| most.max(number))))?; Ok(most.unwrap_or(0.0).into()) }),
    f("MAXIFS", 3, MANY, |e, a| extreme_where(e, a, f64::max)),
    f("MEDIAN", 1, MANY, |e, a| percentile(&e.sorted(a)?, 0.5)),
    f("MID", 3, 3, |e, a| {
        let (text, start, length) = (e.text(&a[0])?, start(e, a, 1)?, length(e, a, 2, 0)?);
        let rest = &text[place(&text, start).unwrap_or(text.len())..];
        Ok((&rest[..place(rest, length).unwrap_or(rest.len())]).into())
    }),
    f("MIN", 1, MANY, |e, a| { let mut least: Option<f64> = None; e.numbers(a, &mut |number| least = Some(least.map_or(number, |least| least.min(number))))?; Ok(least.unwrap_or(0.0).into()) }),
    f("MINIFS", 3, MANY, |e, a| extreme_where(e, a, f64::min)),
    f("MINUTE", 1, 1, |e, a| Ok((dates::clock(e.number(&a[0])?).2 as f64).into())),
    f("MOD", 2, 2, |e, a| {
        let (number, by) = (e.number(&a[0])?, e.number(&a[1])?);
        if by == 0.0 { return Err(Error::Div0.into()); }
        let rest = maths::fmod(number, by);
        let rest = if rest != 0.0 && (rest < 0.0) != (by < 0.0) { rest + by } else { rest };
        // 0.3 has 0.1 three times, whatever the last bits say; whole numbers have none lost.
        let parts = maths::trunc(number) != number || maths::trunc(by) != by;
        Ok(if parts && (same(rest, by) || same(number, number - rest)) { 0.0 } else { rest }.into())
    }),
    f("MODE", 1, MANY, |e, a| {
        let numbers = e.sorted(a)?;
        let (mut best, mut start) = ((1, 0.0), 0);
        for at in 1..numbers.len() { if numbers[at] != numbers[start] { start = at; } if at + 1 - start > best.0 { best = (at + 1 - start, numbers[at]); } }
        if best.0 < 2 { Err(Error::NA.into()) } else { Ok(best.1.into()) }
    }),
    f("MONTH", 1, 1, |e, a| Ok((dates::date(e.day(&a[0])?).1 as f64).into())),
    f("N", 1, 1, |e, a| Ok(match e.value(&a[0])? { Value::Text(_) => 0.0, value => e.to_number(&value)? }.into())),
    f("NA", 0, 0, |_, _| Err(Error::NA.into())),
    f("NETWORKDAYS", 2, 3, |e, a| {
        let (from, to) = (e.day(&a[0])?, e.day(&a[1])?);
        let (first, last) = (from.min(to), from.max(to));
        let mut free = Vec::new();
        if let Some(argument) = a.get(2).filter(|argument| **argument != Expression::Missing) { e.numbers(core::slice::from_ref(argument), &mut |day| free.push(maths::floor(day) as i64))?; }
        free.sort_unstable();
        free.dedup();
        let workday = |day: i64| dates::weekday(day) < 5;
        let weeks = (last - first + 1) / 7;
        let days = weeks * 5 + (first + weeks * 7..=last).filter(|&day| workday(day)).count() as i64 - free.iter().filter(|&&day| (first..=last).contains(&day) && workday(day)).count() as i64;
        Ok((if from <= to { days } else { -days } as f64).into())
    }),
    f("NOT", 1, 1, |e, a| Ok((!e.logical(&a[0])?).into())),
    volatile("NOW", 0, 0, Shown::DateTime, |e, _| Ok(e.book.now().into())),
    f("NPER", 3, 5, |e, a| {
        let (rate, payment, now, then, due) = money(e, a)?;
        if rate == 0.0 { if payment == 0.0 { return Err(Error::Div0.into()); } return Ok((-(now + then) / payment).into()); }
        if rate <= -1.0 { return Err(Error::Num.into()); }
        let paid = payment * (1.0 + rate * due);
        Ok((maths::log((paid - then * rate) / (paid + now * rate)) / maths::log(1.0 + rate)).into())
    }),
    f("NPV", 2, MANY, |e, a| {
        let rate = e.number(&a[0])?;
        if rate == -1.0 { return Err(Error::Div0.into()); }
        let (mut sum, mut share) = (Sum::default(), 1.0);
        e.numbers(&a[1..], &mut |flow| { share /= 1.0 + rate; sum.add(flow * share); })?;
        Ok(sum.total().into())
    }),
    f("OR", 1, MANY, |e, a| { let mut any = false; e.logicals(a, &mut |logical| any |= logical)?; Ok(any.into()) }),
    f("PERCENTILE", 2, 2, |e, a| { let part = e.number(&a[1])?; percentile(&e.sorted(&a[..1])?, part) }),
    f("PI", 0, 0, |_, _| Ok(core::f64::consts::PI.into())),
    f("PMT", 3, 5, |e, a| {
        let (rate, periods, now, then, due) = money(e, a)?;
        if periods <= 0.0 { return Err(Error::Num.into()); }
        let grown = power(1.0 + rate, periods)?;
        Ok((-(now * grown + then) / ((1.0 + rate * due) * all_periods(rate, periods, grown))).into())
    }),
    f("POWER", 2, 2, |e, a| power(e.number(&a[0])?, e.number(&a[1])?).map(Into::into)),
    f("PRODUCT", 1, MANY, |e, a| { let mut product = None; e.numbers(a, &mut |number| product = Some(product.unwrap_or(1.0) * number))?; Ok(product.unwrap_or(0.0).into()) }),
    f("PROPER", 1, 1, |e, a| {
        let (mut out, mut inside) = (String::new(), false);
        for c in e.text(&a[0])?.chars() { if inside { out.extend(c.to_lowercase()); } else { out.extend(c.to_uppercase()); } inside = c.is_alphabetic(); }
        Ok((&*out).into())
    }),
    f("PV", 3, 5, |e, a| {
        let (rate, periods, payment, then, due) = money(e, a)?;
        let grown = power(1.0 + rate, periods)?;
        Ok((-(then + payment * (1.0 + rate * due) * all_periods(rate, periods, grown)) / grown).into())
    }),
    f("QUARTILE", 2, 2, |e, a| { let quarter = maths::trunc(e.number(&a[1])?); percentile(&e.sorted(&a[..1])?, quarter / 4.0) }),
    f("RADIANS", 1, 1, |e, a| math(e, a, f64::to_radians)),
    volatile("RAND", 0, 0, Shown::Plain, |e, _| Ok(e.book.random().into())),
    volatile("RANDBETWEEN", 2, 2, Shown::Plain, |e, a| { let (least, most) = (maths::ceil(e.number(&a[0])?), floor(e.number(&a[1])?)); if least > most { return Err(Error::Num.into()); } Ok((least + maths::floor(e.book.random() * (most - least + 1.0))).into()) }),
    f("RANK", 2, 3, |e, a| {
        let (number, rising) = (e.number(&a[0])?, e.number_or(a, 2, 0.0)? != 0.0);
        let (mut before, mut there) = (0u32, false);
        e.numbers(&a[1..2], &mut |other| { there |= other == number; before += (if rising { other < number } else { other > number }) as u32; })?;
        if there { Ok((before as f64 + 1.0).into()) } else { Err(Error::NA.into()) }
    }),
    f("RATE", 3, 6, |e, a| {
        let (periods, payment, now) = (e.number(&a[0])?, e.number(&a[1])?, e.number(&a[2])?);
        let (then, due, guess) = (e.number_or(a, 3, 0.0)?, due(e, a, 4)?, e.number_or(a, 5, 0.1)?);
        if periods <= 0.0 { return Err(Error::Num.into()); }
        root(guess, &|rate| { let grown = maths::pow(1.0 + rate, periods); now * grown + payment * (1.0 + rate * due) * all_periods(rate, periods, grown) + then }).map(Into::into).ok_or(Error::Num.into())
    }),
    f("REPLACE", 4, 4, |e, a| {
        let (text, start, length, new) = (e.text(&a[0])?, start(e, a, 1)?, length(e, a, 2, 0)?, e.text(&a[3])?);
        let from = place(&text, start).unwrap_or(text.len());
        let to = from + place(&text[from..], length).unwrap_or(text.len() - from);
        let mut out = String::from(&text[..from]);
        e.join(&mut out, &new)?;
        e.join(&mut out, &text[to..])?;
        Ok((&*out).into())
    }),
    f("REPT", 2, 2, |e, a| { let (text, times) = (e.text(&a[0])?, length(e, a, 1, 0)?); let mut out = String::new(); if !text.is_empty() { for _ in 0..times { e.join(&mut out, &text)?; } } Ok((&*out).into()) }),
    f("RIGHT", 1, 2, |e, a| { let text = e.text(&a[0])?; let left_out = text.chars().count().saturating_sub(length(e, a, 1, 1)?); Ok((&text[place(&text, left_out).unwrap_or(0)..]).into()) }),
    f("ROUND", 1, 2, |e, a| rounded(e, a, Rounding::Nearest)),
    f("ROUNDDOWN", 1, 2, |e, a| rounded(e, a, Rounding::Zero)),
    f("ROUNDUP", 1, 2, |e, a| rounded(e, a, Rounding::Away)),
    f("ROW", 0, 1, |e, a| Ok((match a { [] => e.at.row, _ => e.area(&a[0])?.rows.0 } as f64 + 1.0).into())),
    f("ROWS", 1, 1, |e, a| Ok((e.area(&a[0])?.height() as f64).into())),
    f("SEARCH", 2, 3, |e, a| { let (what, text, start) = (e.text(&a[0])?, e.text(&a[1])?, start(e, a, 2)?); Mask::new(&what).find(&text, start).map(|at| (at as f64 + 1.0).into()).ok_or(Error::Value.into()) }),
    f("SECOND", 1, 1, |e, a| Ok((dates::clock(e.number(&a[0])?).3 as f64).into())),
    f("SIGN", 1, 1, |e, a| math(e, a, |number| if number > 0.0 { 1.0 } else if number < 0.0 { -1.0 } else { 0.0 })),
    f("SIN", 1, 1, |e, a| math(e, a, maths::sin)),
    f("SMALL", 2, 2, |e, a| ranked(e, a, false)),
    f("SQRT", 1, 1, |e, a| math(e, a, maths::sqrt)),
    f("STDEV", 1, MANY, |e, a| spread(e, a, 1).map(|spread| maths::sqrt(spread).into())),
    f("STDEVP", 1, MANY, |e, a| spread(e, a, 0).map(|spread| maths::sqrt(spread).into())),
    f("SUBSTITUTE", 3, 4, |e, a| {
        let (text, old, new) = (e.text(&a[0])?, e.text(&a[1])?, e.text(&a[2])?);
        let which = e.integer_or(a, 3, 0)?;
        if which < (a.len() > 3) as i64 { return Err(Error::Value.into()); }
        if old.is_empty() { return Ok((&*text).into()); }
        let (mut out, mut done) = (String::new(), 0);
        for (n, (at, _)) in text.match_indices(&*old).enumerate() {
            if which != 0 && n as i64 + 1 != which { continue; }
            e.join(&mut out, &text[done..at])?;
            e.join(&mut out, &new)?;
            done = at + old.len();
        }
        e.join(&mut out, &text[done..])?;
        Ok((&*out).into())
    }),
    f("SUBTOTAL", 2, MANY, subtotal),
    f("SUM", 1, MANY, |e, a| Ok(added(e, a)?.0.into())),
    f("SUMIF", 2, 3, |e, a| Ok(added_if(e, a)?.0.into())),
    f("SUMIFS", 3, MANY, |e, a| Ok(added_where(e, Some(e.area(&a[0])?), &a[1..])?.0.into())),
    f("SUMPRODUCT", 1, MANY, |e, a| {
        let areas = a.iter().map(|argument| e.area(argument)).collect::<Answer<Vec<Area>>>()?;
        if areas.iter().any(|area| (area.width(), area.height()) != (areas[0].width(), areas[0].height())) { return Err(Error::Value.into()); }
        for &area in &areas { e.ready(area)?; }
        let mut sum = Sum::default();
        e.each(areas[0], &mut |column, row, value| {
            let mut product = number_of(value)?;
            for &area in &areas[1..] { product *= number_of(e.cell_in(area, column, row)?)?; }
            sum.add(product);
            Ok(true)
        })?;
        Ok(sum.total().into())
    }),
    f("SUMSQ", 1, MANY, |e, a| { let mut sum = Sum::default(); e.numbers(a, &mut |number| sum.add(number * number))?; Ok(sum.total().into()) }),
    f("SWITCH", 3, MANY, |e, a| {
        let what = e.value(&a[0])?;
        for pair in a[1..].chunks(2) { match pair { [case, result] => if compare(&what, &e.value(case)?) == Ordering::Equal { return e.operand(result); }, other => return e.operand(&other[0]) } }
        Err(Error::NA.into())
    }),
    f("T", 1, 1, |e, a| Ok(match e.value(&a[0])? { Value::Text(text) => Value::Text(text), _ => Value::text("") }.into())),
    f("TAN", 1, 1, |e, a| math(e, a, maths::tan)),
    f("TEXT", 2, 2, |e, a| { let (value, format) = (e.value(&a[0])?, e.text(&a[1])?); let value = if value == Value::Empty { Value::Number(0.0) } else { value }; Ok((&*Format::new(&format)?.show(&value, e.locale()).0).into()) }),
    f("TEXTJOIN", 3, MANY, |e, a| {
        let (between, skip) = (e.text(&a[0])?, e.logical(&a[1])?);
        let (mut out, mut first) = (String::new(), true);
        let mut add = |part: &str| -> Answer<()> { if skip && part.is_empty() { return Ok(()); } if !first { e.join(&mut out, &between)?; } first = false; e.join(&mut out, part) };
        if skip { texts(e, &a[2..], &mut add)?; } else {
            for argument in &a[2..] { match e.operand(argument)? {
                // Empty cells have their place too.
                Operand::Area(area) => { e.ready(area)?; for row in 0..area.height() { for column in 0..area.width() { match e.cell_in(area, column, row)? { Value::Error(error) => return Err((*error).into()), value => add(&e.to_text(value))? } } } }
                Operand::Value(value) => add(&e.to_text(&value))?,
            } }
        }
        Ok((&*out).into())
    }),
    shown("TIME", 3, 3, Shown::Time, |e, a| Ok(((e.number(&a[0])? * 3600.0 + e.number(&a[1])? * 60.0 + e.number(&a[2])?) / 86_400.0).into())),
    shown("TIMEVALUE", 1, 1, Shown::Time, |e, a| dates::read_date(&e.text(&a[0])?, e.locale()).map(|(number, _)| (number - maths::floor(number)).into()).ok_or(Error::Value.into())),
    volatile("TODAY", 0, 0, Shown::Date, |e, _| Ok(maths::floor(e.book.now()).into())),
    f("TRIM", 1, 1, |e, a| { let text = e.text(&a[0])?; let words: Vec<&str> = text.split([' ', '\t', '\n', '\r']).filter(|word| !word.is_empty()).collect(); Ok((&*words.join(" ")).into()) }),
    f("TRUE", 0, 0, |_, _| Ok(true.into())),
    f("TRUNC", 1, 2, |e, a| rounded(e, a, Rounding::Zero)),
    f("UNICHAR", 1, 1, |e, a| u32::try_from(e.integer(&a[0])?).ok().filter(|&code| code > 0).and_then(char::from_u32).map(|c| (&*String::from(c)).into()).ok_or(Error::Value.into())),
    f("UNICODE", 1, 1, |e, a| e.text(&a[0])?.chars().next().map(|c| (c as u32 as f64).into()).ok_or(Error::Value.into())),
    f("UPPER", 1, 1, |e, a| Ok((&*e.text(&a[0])?.to_uppercase()).into())),
    f("VALUE", 1, 1, |e, a| Ok(e.number(&a[0])?.into())),
    f("VAR", 1, MANY, |e, a| spread(e, a, 1).map(Into::into)),
    f("VARP", 1, MANY, |e, a| spread(e, a, 0).map(Into::into)),
    f("VLOOKUP", 3, 4, |e, a| looked_up(e, a, true)),
    f("WEEKDAY", 1, 2, |e, a| {
        let from_monday = dates::weekday(e.day(&a[0])?);
        let first = |weekday: i64| (from_monday - weekday).rem_euclid(7) + 1;
        Ok((match e.integer_or(a, 1, 1)? { 1 => first(6), 2 => first(0), 3 => from_monday, kind @ 11..=17 => first(kind - 11), _ => return Err(Error::Num.into()) } as f64).into())
    }),
    f("WEEKNUM", 1, 2, |e, a| {
        let day = e.day(&a[0])?;
        let first = match e.integer_or(a, 1, 1)? { 1 | 17 => 6, 2 | 11 => 0, kind @ 12..=16 => kind - 11, 21 | 150 => return Ok((dates::iso_week(day) as f64).into()), _ => return Err(Error::Num.into()) };
        let january = dates::day(dates::date(day).0, 1, 1).unwrap_or(day);
        Ok((((day - january + (dates::weekday(january) - first).rem_euclid(7)) / 7 + 1) as f64).into())
    }),
    f("XLOOKUP", 3, 6, |e, a| {
        let (what, area, results) = (sought(e, &a[0])?, e.area(&a[1])?, e.area(&a[2])?);
        let (how, order) = (e.integer_or(a, 4, 0)?, e.integer_or(a, 5, 1)?);
        let down = area.width() == 1;
        if !down && area.height() != 1 || (if down { area.height() != results.height() } else { area.width() != results.width() }) { return Err(Error::Value.into()); }
        let exact = e.find(&what, area, how == 2, order < 0)?;
        let at = match how { 0 | 2 => exact, -1 | 1 if exact.is_none() => e.nearest(&what, area, how == 1)?, -1 | 1 => exact, _ => return Err(Error::Value.into()) };
        match (at, a.get(3)) {
            (Some(at), _) => Ok(Operand::Area(if down { Area { rows: (results.rows.0 + at, results.rows.0 + at), ..results } } else { Area { columns: (results.columns.0 + at, results.columns.0 + at), ..results } })),
            (None, None | Some(Expression::Missing)) => Err(Error::NA.into()),
            (None, Some(other)) => e.operand(other),
        }
    }),
    f("XOR", 1, MANY, |e, a| { let mut odd = false; e.logicals(a, &mut |logical| odd ^= logical)?; Ok(odd.into()) }),
    f("YEAR", 1, 1, |e, a| Ok((dates::date(e.day(&a[0])?).0 as f64).into())),
];

// The function the first argument names, of the cells in rows that are shown and that have no SUBTOTAL themselves; from
// 101 on, rows the user hid are passed over as those a filter left out.
fn subtotal(e: &Eval, a: Arguments) -> Answer<Operand> {
    let which = e.integer(&a[0])?;
    let (which, all_hidden) = if which > 100 { (which - 100, true) } else { (which, false) };
    if !(1..=11).contains(&which) { return Err(Error::Value.into()); }
    let (mut numbers, mut count) = (Vec::new(), 0u64);
    for argument in &a[1..] {
        let area = e.area(argument)?;
        let look = &e.book.sheet(area.sheet).ok_or(Error::Ref)?.look;
        e.each(area, &mut |column, row, value| {
            let at = At { sheet: area.sheet, column: area.columns.0 + column, row: area.rows.0 + row };
            let out = if all_hidden { look.hides(at.row) } else { look.filtered.has(at.row) };
            if out || e.book.cell(at).and_then(|cell| cell.formula.as_ref()).is_some_and(|formula| formula.sees_rows) { return Ok(true); }
            count += 1;
            match value { Value::Number(number) => numbers.push(*number), Value::Error(error) if !matches!(which, 2 | 3) => return Err((*error).into()), _ => {} }
            Ok(true)
        })?;
    }
    numbers.sort_by(f64::total_cmp);
    let sum = || { let mut sum = Sum::default(); for number in &numbers { sum.add(*number); } sum.total() };
    Ok(match which {
        1 => return mean(sum(), numbers.len() as u64),
        2 => (numbers.len() as f64).into(),
        3 => (count as f64).into(),
        4 => numbers.last().copied().unwrap_or(0.0).into(),
        5 => numbers.first().copied().unwrap_or(0.0).into(),
        6 => if numbers.is_empty() { 0.0 } else { numbers.iter().product::<f64>() }.into(),
        7 => maths::sqrt(spread_of(&numbers, 1)?).into(),
        8 => maths::sqrt(spread_of(&numbers, 0)?).into(),
        9 => sum().into(),
        10 => spread_of(&numbers, 1)?.into(),
        _ => spread_of(&numbers, 0)?.into(),
    })
}

fn math(e: &Eval, a: Arguments, of: fn(f64) -> f64) -> Answer<Operand> { Ok(of(e.number(&a[0])?).into()) }

fn rounded(e: &Eval, a: Arguments, how: Rounding) -> Answer<Operand> { let number = e.number(&a[0])?; Ok(round(number, e.integer_or(a, 1, 0)?.clamp(-400, 400) as i32, how).into()) }

// CEILING and FLOOR: the multiple of the second argument above or below; with the third, away from 0 or towards it.
fn to_multiple(e: &Eval, a: Arguments, up: bool) -> Answer<Operand> {
    let number = e.number(&a[0])?;
    let step = e.number_or(a, 1, if number < 0.0 { -1.0 } else { 1.0 })?;
    if number == 0.0 || step == 0.0 { return Ok(0.0.into()); }
    if number > 0.0 && step < 0.0 { return Err(Error::Num.into()); }
    // A step above 0 does for all numbers, as in Excel; OpenFormula wants one below 0 for those below 0.
    let step = if number < 0.0 { -maths::fabs(step) } else { step };
    let from_zero = e.number_or(a, 2, 0.0)? != 0.0;
    // How many steps, always above 0: the larger number of them is the smaller of two negative numbers.
    let steps = number / step;
    let (near, more) = (maths::round(steps), if number > 0.0 || from_zero { up } else { !up });
    let steps = if same(steps, near) { near } else if more { maths::ceil(steps) } else { maths::floor(steps) };
    Ok((steps * step).into())
}

fn added(e: &Eval, a: Arguments) -> Answer<(f64, u64)> { let (mut sum, mut count) = (Sum::default(), 0); e.numbers(a, &mut |number| { sum.add(number); count += 1; })?; Ok((sum.total(), count)) }
fn mean(sum: f64, count: u64) -> Answer<Operand> { if count == 0 { Err(Error::Div0.into()) } else { Ok((sum / count as f64).into()) } }

// SUMIF's areas: the third one is where the second begins, as large as the first.
fn added_if(e: &Eval, a: Arguments) -> Answer<(f64, u64)> {
    let tested = e.area(&a[0])?;
    let values = match a.get(2) {
        Some(values) => { let at = e.area(values)?; Area { sheet: at.sheet, columns: (at.columns.0, at.columns.0 + tested.width() - 1), rows: (at.rows.0, at.rows.0 + tested.height() - 1) } }
        None => tested,
    };
    if values.columns.1 >= COLUMNS || values.rows.1 >= ROWS { return Err(Error::Ref.into()); }
    added_where(e, Some(values), &a[..2])
}
fn added_where(e: &Eval, values: Option<Area>, tests: Arguments) -> Answer<(f64, u64)> {
    let (mut sum, mut count) = (Sum::default(), 0);
    e.passing(values, tests, &mut |value| { match value { Value::Number(number) => { sum.add(*number); count += 1; } Value::Error(error) => return Err((*error).into()), _ => {} } Ok(()) })?;
    Ok((sum.total(), count))
}
fn extreme_where(e: &Eval, a: Arguments, of: fn(f64, f64) -> f64) -> Answer<Operand> {
    let mut best: Option<f64> = None;
    e.passing(Some(e.area(&a[0])?), &a[1..], &mut |value| { match value { Value::Number(number) => best = Some(best.map_or(*number, |best| of(best, *number))), Value::Error(error) => return Err((*error).into()), _ => {} } Ok(()) })?;
    Ok(best.unwrap_or(0.0).into())
}
fn counted(e: &Eval, a: Arguments) -> Answer<Operand> { let mut count = 0u64; e.passing(None, a, &mut |_| { count += 1; Ok(()) })?; Ok((count as f64).into()) }

// The sum of the squares of the distances from the mean, by the number of values less `less` of them.
fn spread(e: &Eval, a: Arguments, less: usize) -> Answer<f64> {
    spread_of(&e.sorted(a)?, less)
}
fn spread_of(numbers: &[f64], less: usize) -> Answer<f64> {
    if numbers.len() <= less { return Err(Error::Div0.into()); }
    let (mut sum, mut squares) = (Sum::default(), Sum::default());
    for &number in numbers { sum.add(number); }
    let mean = sum.total() / numbers.len() as f64;
    for number in numbers { squares.add((number - mean) * (number - mean)); }
    Ok(squares.total() / (numbers.len() - less) as f64)
}

// The value `part` of the way through sorted numbers, between two of them when it falls there.
fn percentile(numbers: &[f64], part: f64) -> Answer<Operand> {
    if numbers.is_empty() || !(0.0..=1.0).contains(&part) { return Err(Error::Num.into()); }
    let at = part * (numbers.len() - 1) as f64;
    let (below, rest) = (maths::floor(at) as usize, at - maths::floor(at));
    let next = numbers[(below + 1).min(numbers.len() - 1)];
    Ok((numbers[below] + (next - numbers[below]) * rest).into())
}
fn ranked(e: &Eval, a: Arguments, largest: bool) -> Answer<Operand> {
    let (numbers, at) = (e.sorted(&a[..1])?, whole(e.number(&a[1])?));
    if at < 1 || at > numbers.len() as i64 { return Err(Error::Num.into()); }
    Ok(numbers[if largest { numbers.len() - at as usize } else { at as usize - 1 }].into())
}

// An error is a value here, and an area's only cell is looked at as it is.
fn is(e: &Eval, a: Arguments, test: fn(&Value) -> bool) -> Answer<Operand> {
    let value = match e.value(&a[0]) { Ok(value) => value, Err(Stop::Error(error)) => Value::Error(error), Err(need) => return Err(need) };
    Ok(test(&value).into())
}
fn number_of(value: &Value) -> Answer<f64> { match value { Value::Number(number) => Ok(*number), Value::Error(error) => Err((*error).into()), _ => Ok(0.0) } }

// --- Texts ---

// Each text of the arguments, cells row after row.
fn texts(e: &Eval, a: Arguments, f: &mut dyn FnMut(&str) -> Answer<()>) -> Answer<()> {
    for argument in a {
        match e.operand(argument)? {
            Operand::Area(area) => e.each_by_rows(area, &mut |_, _, value| { if let Value::Error(error) = value { return Err((*error).into()); } f(&e.to_text(value))?; Ok(true) })?,
            Operand::Value(value) => f(&e.to_text(&value))?,
        }
    }
    Ok(())
}
// Where the character `at` of a text begins, from 0; its end is a place too.
fn place(text: &str, at: usize) -> Option<usize> { text.char_indices().map(|(place, _)| place).chain(core::iter::once(text.len())).nth(at) }
// A place given from 1, from 0 here.
fn start(e: &Eval, a: Arguments, at: usize) -> Answer<usize> { let start = e.integer_or(a, at, 1)?; if start < 1 { Err(Error::Value.into()) } else { Ok(start as usize - 1) } }
fn length(e: &Eval, a: Arguments, at: usize, other: i64) -> Answer<usize> { usize::try_from(e.integer_or(a, at, other)?).map_err(|_| Error::Value.into()) }

// --- Looking up ---

// What is looked for: an empty cell stands for 0.
fn sought(e: &Eval, what: &Expression) -> Answer<Value> { Ok(match e.value(what)? { Value::Empty => Value::Number(0.0), value => value }) }
fn first(area: Area, column: bool) -> Area { if column { Area { columns: (area.columns.0, area.columns.0), ..area } } else { Area { rows: (area.rows.0, area.rows.0), ..area } } }
fn item(area: Area, down: bool, at: u32) -> Answer<Operand> {
    if at >= if down { area.height() } else { area.width() } { return Err(Error::Ref.into()); }
    let (column, row) = if down { (area.columns.0, area.rows.0 + at) } else { (area.columns.0 + at, area.rows.0) };
    Ok(Operand::Area(Area { sheet: area.sheet, columns: (column, column), rows: (row, row) }))
}
// VLOOKUP looks down the first column, HLOOKUP along the first row.
fn looked_up(e: &Eval, a: Arguments, down: bool) -> Answer<Operand> {
    let (what, area, which) = (sought(e, &a[0])?, e.area(&a[1])?, e.integer(&a[2])?);
    if which < 1 { return Err(Error::Value.into()); }
    if which > if down { area.width() } else { area.height() } as i64 { return Err(Error::Ref.into()); }
    let sorted = match a.get(3) { None => true, Some(Expression::Missing) => false, Some(sorted) => e.logical(sorted)? };
    let keys = first(area, down);
    let at = if sorted { e.nearest(&what, keys, false)? } else { e.find(&what, keys, true, false)? }.ok_or(Error::NA)?;
    let which = which as u32 - 1;
    let (column, row) = if down { (area.columns.0 + which, area.rows.0 + at) } else { (area.columns.0 + at, area.rows.0 + which) };
    Ok(Operand::Area(Area { sheet: area.sheet, columns: (column, column), rows: (row, row) }))
}

// --- Money ---

// Five arguments of PMT, PV, FV and NPER, the last two of which may be left out.
fn money(e: &Eval, a: Arguments) -> Answer<(f64, f64, f64, f64, f64)> { Ok((e.number(&a[0])?, e.number(&a[1])?, e.number(&a[2])?, e.number_or(a, 3, 0.0)?, due(e, a, 4)?)) }
// 1 when payments are due at a period's beginning.
fn due(e: &Eval, a: Arguments, at: usize) -> Answer<f64> { Ok((e.number_or(a, at, 0.0)? != 0.0) as u8 as f64) }
// What 1 paid each period has grown to: ((1 + rate)^periods - 1) / rate.
fn all_periods(rate: f64, periods: f64, grown: f64) -> f64 { if rate == 0.0 { periods } else { (grown - 1.0) / rate } }

// The rate at which `of` is 0: Newton's steps from the guess, and where they do not end, halving between two rates of
// which one gives more than 0 and the other less.
fn root(guess: f64, of: &dyn Fn(f64) -> f64) -> Option<f64> {
    let mut rate = guess;
    for _ in 0..50 {
        let (value, step) = (of(rate), rate.abs().max(1e-3) * 1e-6);
        let slope = (of(rate + step) - of(rate - step)) / (2.0 * step);
        let next = rate - value / slope;
        if !next.is_finite() || next <= -1.0 { break; }
        if (next - rate).abs() <= 1e-13 * next.abs().max(1e-3) { return Some(next); }
        rate = next;
    }
    let mut low = -0.999;
    let mut at_low = of(low);
    for n in 1..=400 {
        // Rates from -99.9 % to 100 000 %, the steps between them growing.
        let high = -1.0 + 0.001 * maths::pow(10.0, n as f64 / 66.0);
        let at_high = of(high);
        if at_low.is_finite() && at_high.is_finite() && (at_low < 0.0) != (at_high < 0.0) {
            let (mut low, mut high) = (low, high);
            for _ in 0..200 { let middle = (low + high) / 2.0; if (of(middle) < 0.0) == (at_low < 0.0) { low = middle; } else { high = middle; } }
            return Some((low + high) / 2.0);
        }
        (low, at_low) = (high, at_high);
    }
    None
}
