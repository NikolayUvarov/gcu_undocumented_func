//! The filter of a sheet in an Office Open XML workbook (ECMA-376 part 1, 18.3.2; 259-APP-0297): `autoFilter`, read into
//! the tests of [`Filter`] where they can say the same, and written from them.
use crate::book::{Book, Cell, Filter, Test};
use crate::dates;
use crate::eval::number_in;
use crate::filters::{as_seen, plain, text_of, written, CONDITIONS};
use crate::formula::{exact, Area};
use crate::maths;
use crate::number_styles::escape;
use crate::package::{owned, said};
use crate::value::{Locale, Value};
use crate::xlsx_styles::{inner, is_true};
use crate::xml::{local, Reader, Tag};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A filter as the file has it.
pub(crate) struct Found { pub cells: String, /** By the column's number in the filter. */ columns: Vec<(u32, Raw)> }
enum Raw { /** What is ticked: empty cells, texts, and parts of dates, from the year on. */ Ticked { empty: bool, texts: BTreeSet<String>, days: Vec<Vec<u32>> }, Where { all: bool, conditions: Vec<(String, String)> }, Other }

/// The parts of a date in a group of them, from the largest on.
const PARTS: [&str; 6] = ["year", "month", "day", "hour", "minute", "second"];
const OPERATORS: [(&str, &str); 6] = [("equal", ""), ("notEqual", "<>"), ("lessThanOrEqual", "<="), ("greaterThanOrEqual", ">="), ("lessThan", "<"), ("greaterThan", ">")];

/// The element `autoFilter` that has begun.
pub(crate) fn read(reader: &mut Reader, of: &Tag) -> Found {
    let mut found = Found { cells: owned(of, "ref"), columns: Vec::new() };
    while let Some(tag) = inner(reader, of) {
        if local(tag.name) == b"filterColumn" { found.columns.push((said(&tag, "colId").and_then(|column| column.parse().ok()).unwrap_or(u32::MAX), Raw::Ticked { empty: false, texts: BTreeSet::new(), days: Vec::new() })); continue; }
        let Some((_, raw)) = found.columns.last_mut() else { continue };
        match (local(tag.name), &mut *raw) {
            (b"filters", Raw::Ticked { empty, .. }) => *empty = said(&tag, "blank").is_some_and(is_true),
            (b"filter", Raw::Ticked { texts, .. }) => { texts.insert(owned(&tag, "val")); }
            (b"dateGroupItem", Raw::Ticked { days, .. }) => {
                let count = PARTS.iter().position(|part| said(&tag, "dateTimeGrouping") == Some(part)).map_or(0, |last| last + 1);
                let parts: Vec<u32> = PARTS[..count].iter().map_while(|part| said(&tag, part)?.parse().ok()).collect();
                if parts.is_empty() || parts.len() < count { *raw = Raw::Other; } else { days.push(parts); }
            }
            (b"customFilters", _) => *raw = Raw::Where { all: said(&tag, "and").is_some_and(is_true), conditions: Vec::new() },
            (b"customFilter", Raw::Where { conditions, .. }) => conditions.push((said(&tag, "operator").unwrap_or("equal").into(), owned(&tag, "val"))),
            (b"top10" | b"dynamicFilter" | b"colorFilter" | b"iconFilter", _) => *raw = Raw::Other,
            _ => {}
        }
    }
    // A column may only say that it has no button.
    found.columns.retain(|(_, raw)| !matches!(raw, Raw::Ticked { empty: false, texts, days } if texts.is_empty() && days.is_empty()));
    found
}

impl Found {
    /// Whether it hides rows.
    pub fn has_tests(&self) -> bool { !self.columns.is_empty() }
    /// The filter of the book it is for the cells of `area`, and how many of its columns' tests are not in it.
    pub fn filter(self, area: Area, book: &Book) -> (Filter, usize) {
        let mut filter = Filter { columns: area.columns, rows: area.rows, tests: Default::default() };
        let mut lost = 0;
        for (field, raw) in self.columns {
            let column = area.columns.0.saturating_add(field);
            match raw.test(column, area, book).filter(|_| column <= area.columns.1) { Some(test) => { filter.tests.insert(column, test); } None => lost += 1 }
        }
        (filter, lost)
    }
}

// The parts of a cell's date, if it is one; its last second may be a hair away.
fn day_of(cell: &Cell, book: &Book) -> Option<[u32; 6]> {
    let Value::Number(number) = cell.value else { return None };
    if !book.styles().get(cell.style as usize)?.is_date() || !(1.0..=dates::LAST as f64).contains(&number) { return None; }
    let seconds = maths::round(number * 86_400.0) as u64;
    let (year, month, day) = dates::date((seconds / 86_400) as i64);
    Some([year.max(0) as u32, month as u32, day as u32, (seconds / 3600 % 24) as u32, (seconds / 60 % 60) as u32, (seconds % 60) as u32])
}

impl Raw {
    fn test(self, column: u32, area: Area, book: &Book) -> Option<Test> {
        match self {
            Self::Ticked { empty, texts, days } => {
                // Those no cell has now are kept too.
                let seen = as_seen(&texts, column, area, book, true);
                let mut all: BTreeSet<String> = texts.into_iter().map(|text| match seen.get(&text) { Some(other) => other.clone(), None => text }).collect();
                if empty { all.insert(String::new()); }
                if !days.is_empty() {
                    for (_, cells) in book.sheet(area.sheet)?.columns_in((column, column)) {
                        for (_, cell) in cells.range(area.rows.0 + 1..=area.rows.1) { if day_of(cell, book).is_some_and(|day| days.iter().any(|parts| day.starts_with(parts))) { all.insert(book.shown_as(Some(cell), book.locale.neutral())); } }
                    }
                }
                Some(Test::Among(all))
            }
            Self::Where { all, conditions } => {
                if conditions.is_empty() || conditions.len() > CONDITIONS { return None; }
                let tests = conditions.iter().map(|(operator, value)| {
                    let sign = OPERATORS.iter().find(|(name, _)| name == operator)?.1;
                    Some(match value.trim().parse::<f64>().ok().filter(|number| number.is_finite()) {
                        Some(number) => format!("{}{}", sign, written(number, column, area, book)),
                        // Nothing, or a space, is an empty cell.
                        None if value.trim().is_empty() => String::from(if sign.is_empty() { "=" } else { sign }),
                        None => format!("{}{}", sign, value),
                    })
                }).collect::<Option<Vec<String>>>()?;
                Some(Test::Where { any: !all && tests.len() > 1, tests })
            }
            Self::Other => None,
        }
    }
}

// --- Writing ---

/// The filter's element, `cells` its place on the sheet.
pub(crate) fn write(filter: &Filter, cells: &str, sheet: u32, book: &Book) -> String {
    let mut out = format!("<autoFilter ref=\"{}\"", cells);
    if filter.tests.is_empty() { return out + "/>"; }
    out.push('>');
    let area = Area { sheet, columns: filter.columns, rows: filter.rows };
    for (&column, test) in &filter.tests {
        out += &format!("<filterColumn colId=\"{}\">", column - filter.columns.0);
        match test {
            Test::Among(texts) => ticked(texts, column, area, book, &mut out),
            Test::Where { tests, any } => {
                out += if *any || tests.len() < 2 { "<customFilters>" } else { "<customFilters and=\"1\">" };
                for test in tests {
                    let (operator, value) = condition(test, book.locale.neutral());
                    out += &format!("<customFilter{} val=\"{}\"/>", if operator == "equal" { String::new() } else { format!(" operator=\"{}\"", operator) }, escape(&value));
                }
                out += "</customFilters>";
            }
        }
        out += "</filterColumn>";
    }
    out + "</autoFilter>"
}

// Dates are told by their parts, other cells by their texts as the user sees them.
fn ticked(texts: &BTreeSet<String>, column: u32, area: Area, book: &Book, out: &mut String) {
    let (mut days, mut others): (BTreeSet<[u32; 6]>, BTreeSet<&str>) = (BTreeSet::new(), BTreeSet::new());
    let mut found: BTreeSet<&str> = BTreeSet::new();
    for (_, cells) in book.sheet(area.sheet).into_iter().flat_map(|sheet| sheet.columns_in((column, column))) {
        for (_, cell) in cells.range(area.rows.0 + 1..=area.rows.1) {
            let Some(text) = texts.get(&book.shown_as(Some(cell), book.locale.neutral())) else { continue };
            found.insert(text);
            match day_of(cell, book) { Some(day) => { days.insert(day); } None => { others.insert(text); } }
        }
    }
    others.extend(texts.iter().map(String::as_str).filter(|text| !found.contains(text)));
    let seen = as_seen(texts, column, area, book, false);
    *out += if texts.contains("") { "<filters blank=\"1\">" } else { "<filters>" };
    for text in others { if !text.is_empty() { *out += &format!("<filter val=\"{}\"/>", escape(seen.get(text).map_or(text, String::as_str))); } }
    for day in days {
        // As far as it says something.
        let count = if day[3..] == [0, 0, 0] { 3 } else { 6 };
        *out += "<dateGroupItem";
        for (part, value) in PARTS[..count].iter().zip(day) { *out += &format!(" {}=\"{}\"", part, value); }
        *out += &format!(" dateTimeGrouping=\"{}\"/>", PARTS[count - 1]);
    }
    *out += "</filters>";
}

fn condition(test: &str, locale: Locale) -> (&'static str, String) {
    // The longer signs come first; an equal sign may be said or not.
    let (name, sign) = OPERATORS.iter().filter(|(_, sign)| !sign.is_empty()).find(|(_, sign)| test.starts_with(sign)).copied().unwrap_or(("equal", if test.starts_with('=') { "=" } else { "" }));
    let rest = &test[sign.len()..];
    if rest.is_empty() { return (name, String::from(if matches!(name, "equal" | "notEqual") { " " } else { "" })); }
    if let Some(number) = number_in(rest, locale) { return (name, exact(number, Locale::default())); }
    // Only equal and other texts have signs that stand for others.
    (name, match text_of(rest) { Some(text) if !matches!(name, "equal" | "notEqual") => text, Some(text) => plain(&text), None => rest.into() })
}
