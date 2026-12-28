//! The filters of tables in an OpenDocument spreadsheet (259-APP-0292): `table:database-ranges`, read into the tests of
//! [`Filter`] where they can say the same, and written from them.
use crate::book::{Book, Cell, Filter, Test};
use crate::eval::number_in;
use crate::format::Format;
use crate::formula::{exact, Area, At};
use crate::number_styles::escape;
use crate::package::{owned, said as attribute};
use crate::value::{Locale, Value};
use crate::xml::{local, Event, Reader, Tag};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// More conditions than a column's dialog has are not read.
pub(crate) const CONDITIONS: usize = 2;
/// Elements within one another in a filter.
const DEEP: usize = 16;
/// Ways of which any is enough: ten columns with two conditions each.
const WAYS: usize = 1024;

/// A filter's conditions as the file has them.
enum Part { All(Vec<Part>), Any(Vec<Part>), One { field: u32, operator: String, number: bool, value: String, texts: Vec<String> }, /** Something else. */ Other }

/// An area of data in a file.
pub struct Found { pub cells: String, pub name: String, /** It has the filter's buttons or a filter. */ pub filter: bool, test: Option<Part>, /** What a filter of the book cannot be. */ other: bool }

fn number(tag: &Tag, name: &str) -> Option<u32> { attribute(tag, name)?.parse().ok() }

/// The areas up to the end of `table:database-ranges`.
pub fn read(reader: &mut Reader) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    // The conditions that have begun, each within the one before.
    let mut open: Vec<Part> = Vec::new();
    while let Some(event) = reader.next() {
        let (name, start) = match &event { Event::Start(tag) => (local(tag.name), Some(tag)), Event::End(name) => (local(name), None), _ => continue };
        match (name, start) {
            (b"database-ranges", None) => break,
            // Conditions that have begun and not ended are of a damaged file.
            (b"database-range", None) => if !open.is_empty() { if let Some(found) = found.last_mut() { found.other = true; } },
            (b"database-range", Some(tag)) => {
                open.clear();
                let other = attribute(tag, "contains-header") == Some("false") || attribute(tag, "orientation") == Some("column");
                found.push(Found { cells: owned(tag, "target-range-address"), name: owned(tag, "name"), filter: attribute(tag, "display-filter-buttons") == Some("true"), test: None, other });
            }
            // Its result may be asked for in another place, or without rows that are alike.
            (b"filter", Some(tag)) => if let Some(found) = found.last_mut() { found.filter = true; found.other |= tag.attribute("target-range-address").is_some() || attribute(tag, "display-duplicates") == Some("false") || attribute(tag, "condition-source") == Some("cell-range"); },
            (b"filter-and" | b"filter-or", Some(tag)) if !tag.empty => open.push(if name == b"filter-and" { Part::All(Vec::new()) } else { Part::Any(Vec::new()) }),
            (b"filter-condition", Some(tag)) => {
                if attribute(tag, "case-sensitive") == Some("true") { if let Some(found) = found.last_mut() { found.other = true; } }
                let part = Part::One { field: number(tag, "field-number").unwrap_or(u32::MAX), operator: owned(tag, "operator"), number: attribute(tag, "data-type") == Some("number"), value: owned(tag, "value"), texts: Vec::new() };
                if tag.empty { ended(&mut open, &mut found, part); } else { open.push(part); }
            }
            (b"filter-set-item", Some(tag)) => if let Some(Part::One { texts, .. }) = open.last_mut() { texts.push(owned(tag, "value")); },
            (b"filter-and" | b"filter-or" | b"filter-condition", None) => if let Some(part) = open.pop() { ended(&mut open, &mut found, part); },
            _ => {}
        }
        if open.len() > DEEP { open.clear(); if let Some(found) = found.last_mut() { found.other = true; } }
    }
    found
}
// A part that has ended belongs to the one it is in, or is the filter's own.
fn ended(open: &mut [Part], found: &mut [Found], part: Part) {
    match open.last_mut() {
        Some(Part::All(parts) | Part::Any(parts)) => parts.push(part),
        Some(other) => *other = Part::Other,
        None => if let Some(found) = found.last_mut() { found.test = Some(part); },
    }
}

impl Found {
    /// The filter of the book it is for the cells of `area`; none if a filter here cannot say the same.
    pub fn filter(self, area: Area, book: &Book) -> Option<Filter> {
        if self.other || area.height() < 2 { return None; }
        let tests = match self.test { Some(part) => part.tests(area, book)?, None => Tests::new() };
        Some(Filter { columns: area.columns, rows: area.rows, tests })
    }
}

type Tests = BTreeMap<u32, Test>;

impl Part {
    fn tests(self, area: Area, book: &Book) -> Option<Tests> {
        match self {
            Part::All(parts) => {
                let mut tests = Tests::new();
                for part in parts { for (column, test) in part.tests(area, book)? { let test = match tests.remove(&column) { None => test, Some(before) => both(before, test, false)? }; tests.insert(column, test); } }
                Some(tests)
            }
            Part::Any(parts) => {
                let mut ways: Vec<Tests> = Vec::new();
                for part in parts { let way = part.tests(area, book)?; if !ways.contains(&way) { ways.push(way); } if ways.len() > WAYS { return None; } }
                // The filter here is one test of each column: the ways have to be all there are of taking one from each column.
                let mut columns: BTreeMap<u32, Vec<Test>> = ways.first()?.keys().map(|&column| (column, Vec::new())).collect();
                for way in &ways {
                    if way.len() != columns.len() { return None; }
                    for (column, test) in way { let tests = columns.get_mut(column)?; if !tests.contains(test) { tests.push(test.clone()); } }
                }
                if columns.values().try_fold(1usize, |all, tests| all.checked_mul(tests.len())) != Some(ways.len()) { return None; }
                columns.into_iter().map(|(column, tests)| { let mut tests = tests.into_iter(); let first = tests.next()?; Some((column, tests.try_fold(first, |before, test| both(before, test, true))?)) }).collect()
            }
            Part::One { .. } => self.one(area, book).map(|one| [one].into()),
            Part::Other => None,
        }
    }

    // The test of one condition, with its column.
    fn one(self, area: Area, book: &Book) -> Option<(u32, Test)> {
        let Part::One { field, operator, number, value, texts } = self else { return None };
        let column = area.columns.0.checked_add(field).filter(|column| *column <= area.columns.1)?;
        if !texts.is_empty() {
            if operator != "=" { return None; }
            // Those no cell has now are kept too.
            let texts: BTreeSet<String> = texts.into_iter().collect();
            let seen = as_seen(&texts, column, area, book, true);
            return Some((column, Test::Among(texts.into_iter().map(|text| match seen.get(&text) { Some(other) => other.clone(), None => text }).collect())));
        }
        // One text the user has ticked is as a cell has it; one typed may not be.
        if operator == "=" && !number { if let Some(text) = as_seen(&[value.clone()].into(), column, area, book, true).remove(&value) { return Some((column, Test::Among([text].into()))); } }
        let mask = |sign: &str, before: &str, after: &str| Some(format!("{}{}{}{}", sign, before, plain(&value), after));
        let condition = match (&*operator, number) {
            ("empty", _) => Some(String::from("=")),
            ("!empty", _) => Some(String::from("<>")),
            ("=" | "!=" | "<" | ">" | "<=" | ">=", true) => value.parse().ok().filter(|number: &f64| number.is_finite()).map(|number| format!("{}{}", match &*operator { "=" => "", "!=" => "<>", other => other }, written(number, column, area, book))),
            ("=", _) if value.is_empty() => Some(String::from("=")),
            ("=", _) => mask("", "", ""), ("!=", _) => mask("<>", "", ""),
            ("<" | ">" | "<=" | ">=", _) => Some(format!("{}{}", operator, value)),
            // The names of ODF, and those LibreOffice writes and reads.
            ("begins" | "begins-with", _) => mask("", "", "*"), ("!begins" | "does-not-begin-with", _) => mask("<>", "", "*"),
            ("ends" | "ends-with", _) => mask("", "*", ""), ("!ends" | "does-not-end-with", _) => mask("<>", "*", ""),
            ("contains", _) => mask("", "*", "*"), ("!contains" | "does-not-contain", _) => mask("<>", "*", "*"),
            ("match", _) => of_expression(&value), ("!match", _) => of_expression(&value).map(|mask| format!("<>{}", mask)),
            _ => None,
        };
        Some((column, Test::Where { tests: [condition?].into(), any: false }))
    }
}

// Two tests of one column as one.
pub(crate) fn both(before: Test, test: Test, any: bool) -> Option<Test> {
    match (before, test) {
        (Test::Among(mut texts), Test::Among(more)) if any => { texts.extend(more); Some(Test::Among(texts)) }
        (before, test) => {
            let mut all = Vec::new();
            for test in [before, test] {
                match test {
                    Test::Where { tests, any: one } if tests.len() == 1 || one == any => all.extend(tests),
                    Test::Among(texts) if texts.len() == 1 => all.extend(texts.into_iter().map(|text| if text.is_empty() { String::from("=") } else { plain(&text) })),
                    _ => return None,
                }
            }
            if all.len() <= CONDITIONS { Some(Test::Where { tests: all, any }) } else { None }
        }
    }
}

// A text in which nothing stands for others.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() { if matches!(c, '*' | '?' | '~') { out.push('~'); } out.push(c); }
    out
}
// A number as the cells of its column have it: a day in a column of days.
pub(crate) fn written(number: f64, column: u32, area: Area, book: &Book) -> String {
    let day = book.style(At { sheet: area.sheet, column, row: area.rows.0 + 1 }).parsed().is_date();
    let format = if crate::maths::floor(number) == number { "yyyy-mm-dd" } else { "yyyy-mm-dd hh:mm:ss" };
    match Format::new(format) { Ok(format) if day => format.show(&Value::Number(number), Locale::default()).0, _ => exact(number, Locale::default()) }
}
// The texts of cells as a file has them, which are what its user saw, by those with a point in numbers, or the other way.
pub(crate) fn as_seen(texts: &BTreeSet<String>, column: u32, area: Area, book: &Book, reading: bool) -> BTreeMap<String, String> {
    let point = book.locale.neutral();
    let ways = [point, Locale { comma: true, ..point }];
    let mut seen = BTreeMap::new();
    let Some(sheet) = book.sheet(area.sheet) else { return seen };
    let mut look = |cell: Option<&Cell>| {
        let neutral = book.shown_as(cell, point);
        // A file of a user with a comma may be opened by one without, so both are looked for.
        for way in if reading { &ways[..] } else if book.locale.comma { &ways[1..] } else { &ways[..1] } {
            let shown = book.shown_as(cell, *way);
            let (from, to) = if reading { (shown, neutral.clone()) } else { (neutral.clone(), shown) };
            if texts.contains(&from) { seen.entry(from).or_insert(to); }
        }
    };
    let mut cells = 0;
    for (_, held) in sheet.columns_in((column, column)) { for (_, cell) in held.range(area.rows.0 + 1..=area.rows.1) { cells += 1; look(Some(cell)); } }
    if cells < area.height() - 1 { look(None); }
    seen
}

// --- Writing ---

// A condition to write: the field, the operator, the value, and whether it is a number; the texts of a set.
struct Said<'a> { field: u32, operator: &'static str, value: String, number: bool, texts: Vec<&'a str> }

/// Whether a file can hold the filter.
pub fn fits(filter: &Filter) -> bool { filter.tests.values().filter(|test| matches!(test, Test::Where { tests, any: true } if tests.len() > 1)).count() <= WAYS.ilog2() as usize }

/// The filter's element, or nothing for a filter without conditions or with too many.
pub fn write(filter: &Filter, sheet: u32, book: &Book) -> String {
    if filter.tests.is_empty() || !fits(filter) { return String::new(); }
    let locale = book.locale.neutral();
    let area = Area { sheet, columns: filter.columns, rows: filter.rows };
    // LibreOffice reads all texts of a filter as regular expressions if its last condition is one.
    let masks = filter.tests.values().any(|test| matches!(test, Test::Where { tests, .. } if tests.iter().any(|test| said(test, 0, locale, false).operator.ends_with("match"))));
    let mut seen = BTreeMap::new();
    for (&column, test) in &filter.tests { if let Test::Among(texts) = test { seen.insert(column, as_seen(texts, column, area, book, false)); } }
    // Each column: the ways it has, any of which is enough, with what has to be so in each.
    let mut ways: Vec<Vec<Said>> = [Vec::new()].into();
    for (&column, test) in &filter.tests {
        let field = column - filter.columns.0;
        let column: Vec<Vec<Said>> = match test {
            Test::Among(texts) => {
                let shown = |text| seen[&column].get(text).map_or(text, |shown| shown.as_str());
                let texts: Vec<&str> = texts.iter().map(|text| shown(text.as_str())).collect();
                [[Said { field, operator: "=", value: texts.first().map_or(String::new(), |&text| text.into()), number: false, texts }].into()].into()
            }
            Test::Where { tests, any: true } => tests.iter().map(|test| [said(test, field, locale, masks)].into()).collect(),
            Test::Where { tests, .. } => [tests.iter().map(|test| said(test, field, locale, masks)).collect()].into(),
        };
        // LibreOffice takes conditions of which all have to be so inside those of which any is enough, never the other way.
        ways = ways.iter().flat_map(|way| column.iter().map(move |more| way.iter().chain(more).map(|said| Said { field: said.field, operator: said.operator, value: said.value.clone(), number: said.number, texts: said.texts.clone() }).collect())).collect();
    }
    let is_mask = |said: &Said| said.operator.ends_with("match");
    for way in &mut ways { way.sort_by_key(is_mask); }
    ways.sort_by_key(|way| way.last().is_some_and(is_mask));
    let mut out = String::from("<table:filter>");
    let several = ways.len() > 1;
    if several { out += "<table:filter-or>"; }
    for way in &ways {
        let all = way.len() > 1 || !several;
        if all { out += "<table:filter-and>"; }
        for said in way {
            let _ = write!(out, "<table:filter-condition table:field-number=\"{}\"{} table:value=\"{}\" table:operator=\"{}\"", said.field, if said.number { " table:data-type=\"number\"" } else { "" }, escape(&said.value), escape(said.operator));
            if said.texts.len() < 2 { out += "/>"; continue; }
            out.push('>');
            for text in &said.texts { let _ = write!(out, "<table:filter-set-item table:value=\"{}\"/>", escape(text)); }
            out += "</table:filter-condition>";
        }
        if all { out += "</table:filter-and>"; }
    }
    if several { out += "</table:filter-or>"; }
    out += "</table:filter>";
    out
}

// One condition, as COUNTIF reads it; with `masks`, a text with signs of regular expressions is written as one.
fn said(test: &str, field: u32, locale: Locale, masks: bool) -> Said<'static> {
    let signs = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|sign| test.starts_with(sign)).unwrap_or("");
    let rest = &test[signs.len()..];
    let not = signs == "<>";
    let (mut number, mut value, mut operator) = (false, String::from(rest), match signs { "<=" => "<=", ">=" => ">=", "<" => "<", ">" => ">", "<>" => "!=", _ => "=" });
    // LibreOffice 24.2 reads `!empty`, which it writes itself, as empty; that a text is not "" it reads.
    if rest.is_empty() { if operator == "=" { (operator, number) = ("empty", true); } }
    else if let Some(read) = number_in(rest, locale) { (number, value) = (true, exact(read, Locale::default())); }
    else if matches!(operator, "=" | "!=") {
        // A text with signs for others before it, after it or on both sides has an operator of its own.
        let (before, middle) = match rest.strip_prefix('*') { Some(rest) => (true, rest), None => (false, rest) };
        let (after, middle) = match middle.strip_suffix('*').filter(|middle| (middle.len() - middle.trim_end_matches('~').len()) % 2 == 0) { Some(middle) => (true, middle), None => (false, middle) };
        match text_of(middle) {
            Some(text) if !text.is_empty() && !(masks && text.contains(SIGNS)) => {
                value = text;
                // LibreOffice's names: it does not read those of ODF, `begins`, `ends` and `!contains`.
                operator = match (before, after, not) { (false, false, _) => operator, (false, true, false) => "begins-with", (false, true, true) => "does-not-begin-with", (true, false, false) => "ends-with", (true, false, true) => "does-not-end-with", (true, true, false) => "contains", (true, true, true) => "does-not-contain" };
            }
            _ => (operator, value) = (if not { "!match" } else { "match" }, expression(rest)),
        }
    }
    Said { field, operator, value, number, texts: Vec::new() }
}
// A text without the `~` before what stands for itself; none if there is something that stands for others.
pub(crate) fn text_of(mask: &str) -> Option<String> {
    let (mut out, mut letters) = (String::new(), mask.chars().peekable());
    while let Some(c) = letters.next() {
        match c { '*' | '?' => return None, '~' => out.push(letters.next_if(|c| matches!(c, '*' | '?' | '~')).unwrap_or('~')), c => out.push(c) }
    }
    Some(out)
}

/// What means something in a regular expression.
const SIGNS: [char; 14] = ['\\', '^', '$', '.', '|', '?', '*', '+', '(', ')', '[', ']', '{', '}'];

// The mask as a regular expression of the whole text.
fn expression(mask: &str) -> String {
    let (mut out, mut letters) = (String::from("^"), mask.chars().peekable());
    while let Some(c) = letters.next() {
        let c = match c { '*' => { out += ".*"; continue; } '?' => { out.push('.'); continue; } '~' => letters.next_if(|c| matches!(c, '*' | '?' | '~')).unwrap_or('~'), c => c };
        if SIGNS.contains(&c) { out.push('\\'); }
        out.push(c);
    }
    out.push('$');
    out
}
// A mask of a regular expression that is no more than one.
fn of_expression(text: &str) -> Option<String> {
    let (mut out, mut letters) = (String::new(), text.strip_prefix('^')?.chars().peekable());
    loop {
        match letters.next()? {
            '$' => return if letters.next().is_none() { Some(out) } else { None },
            '.' => out.push(if letters.next_if_eq(&'*').is_some() { '*' } else { '?' }),
            '\\' => { let c = letters.next().filter(|c| SIGNS.contains(c))?; out += &plain(c.encode_utf8(&mut [0; 4])); }
            c if SIGNS.contains(&c) => return None,
            c => out += &plain(c.encode_utf8(&mut [0; 4])),
        }
        // A sign of how many times after anything else.
        if matches!(letters.peek(), Some('*' | '+' | '?' | '{')) { return None; }
    }
}
