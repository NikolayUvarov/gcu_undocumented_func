//! Tables in plain text (RFC 4180; 259-APP-0291): a line for each row, its cells parted by commas, semicolons, tabs or bars,
//! in quotes where they have one of those or an end of a line in them.
//!
//! What is read is what is there: a number is one, a formula is a text, and so are digits a number would lose some of
//! (`007`, `+7999…`, a card's twenty). What is written has all of a number's digits, whatever its format shows.
use crate::book::{Book, Content, CELLS};
use crate::charset::{self, Charset};
use crate::dates;
use crate::formula::{exact, At, COLUMNS, ROWS};
use crate::value::{read as read_number, Error, Locale, Value};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How a file's table is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manner { pub separator: char, /** 1,5 and not 1.5. */ pub comma: bool, /** The file begins with the mark of UTF-8. */ pub mark: bool, /** Lines end with CR LF. */ pub returns: bool }
impl Manner {
    /// The one a new file has: where the comma is the decimal sign, cells are parted by semicolons.
    pub fn of(locale: Locale) -> Self { Self { separator: if locale.comma { ';' } else { ',' }, comma: locale.comma, mark: false, returns: true } }
}
/// The separators that are looked for.
pub const SEPARATORS: [char; 4] = ['\t', ';', '|', ','];
/// What cells are parted by, in words.
pub fn parted_by(separator: char) -> String { String::from(match separator { ',' => "commas", ';' => "semicolons", '\t' => "tabs", '|' => "bars", ' ' => "spaces", sign => return format!("the sign {}", sign) }) }

/// How a text is to be read (259-APP-0303); what is not said is looked for in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading { pub separator: Option<char>, pub charset: Option<Charset>, /** 1,5 and not 1.5. */ pub comma: Option<bool>, /** 24/12/2026 and not 12/24/2026. */ pub day_first: Option<bool> }

/// How much of a text its manner is guessed from.
const LOOKED: usize = 64 * 1024;

pub struct Opened { pub book: Book, pub manner: Manner, /** The encoding the file is in. */ pub charset: Charset }

/// Gives `f` each cell: its row, its column, its text and whether it was in quotes. It says whether to go on.
fn cells(text: &str, separator: char, f: &mut dyn FnMut(u32, u32, &str, bool) -> bool) {
    let (mut row, mut column) = (0, 0);
    let mut left = text;
    let mut held = String::new();
    while !left.is_empty() {
        let quoted = left.starts_with('"');
        let ends = |c: char| c == separator || c == '\n' || c == '\r';
        let cell = if quoted {
            held.clear();
            left = &left[1..];
            loop {
                let Some(at) = left.find('"') else { held += left; left = ""; break };
                held += &left[..at];
                left = &left[at + 1..];
                if let Some(rest) = left.strip_prefix('"') { held.push('"'); left = rest; } else { break; }
            }
            // What comes after the quotes is the cell's all the same.
            let end = left.find(ends).unwrap_or(left.len());
            held += &left[..end];
            left = &left[end..];
            held.as_str()
        } else {
            let end = left.find(ends).unwrap_or(left.len());
            let cell = &left[..end];
            left = &left[end..];
            cell
        };
        if !f(row, column, cell, quoted) { return; }
        if let Some(rest) = left.strip_prefix(separator) {
            column += 1;
            left = rest;
            // A separator at the very end has an empty cell after it.
            if left.is_empty() { f(row, column, "", false); }
        } else { left = left.strip_prefix("\r\n").or(left.strip_prefix(['\n', '\r'])).unwrap_or(left); row += 1; column = 0; }
    }
}

// The separator with which the most rows have as many cells as the first one, and more than one. Of two that do as well the
// comma is the last: in 1,5;2,5 it is in the numbers.
fn separator_of(text: &str) -> char {
    let mut best = (0, ',');
    for separator in SEPARATORS {
        let mut rows: Vec<u32> = Vec::new();
        cells(text, separator, &mut |row, column, _, _| { if rows.len() <= row as usize { rows.push(0); } if let Some(last) = rows.last_mut() { *last = column; } row < 200 });
        // The last one may be cut.
        if rows.len() > 1 { rows.pop(); }
        let first = rows.first().copied().unwrap_or(0);
        let alike = if first == 0 { 0 } else { rows.iter().filter(|&&columns| columns == first).count() * 1000 / rows.len() };
        if alike > best.0 { best = (alike, separator); }
    }
    best.1
}

// Whether numbers have a comma in them: those with one are counted against those with a point.
fn has_commas(text: &str, separator: char, locale: Locale) -> bool {
    if separator == ',' { return false; }
    let mut balance = 0i32;
    cells(text, separator, &mut |_, _, cell, _| {
        let cell = cell.trim();
        for (sign, by) in [(',', 1), ('.', -1)] {
            if let Some((whole, part)) = cell.split_once(sign) { if !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) && !whole.is_empty() && whole.trim_start_matches('-').bytes().all(|b| b.is_ascii_digit() || b == b' ') { balance += by; } }
        }
        true
    });
    if balance == 0 { locale.comma } else { balance > 0 }
}

/// The table in the file's bytes, as a sheet `name`.
pub fn read(bytes: &[u8], name: &str, locale: Locale, reading: Reading) -> Result<Opened, &'static str> { table(bytes, name, locale, reading, ROWS) }
/// Its first rows, to see what comes of a way to read it.
pub fn first(bytes: &[u8], locale: Locale, reading: Reading, rows: u32) -> Result<Opened, &'static str> { table(bytes, "", locale, reading, rows) }

fn table(bytes: &[u8], name: &str, locale: Locale, reading: Reading, rows: u32) -> Result<Opened, &'static str> {
    // A mark says nothing where another encoding is asked for.
    let marked = charset::mark(bytes).filter(|&(marked, _)| reading.charset.is_none_or(|charset| charset == marked));
    let (charset, skipped) = marked.unwrap_or_else(|| (reading.charset.unwrap_or_else(|| charset::guess(bytes)), 0));
    let text = charset.decode(&bytes[skipped..if rows < ROWS { bytes.len().min(skipped + LOOKED) } else { bytes.len() }]);
    let looked = &text[..(0..=LOOKED.min(text.len())).rev().find(|&at| text.is_char_boundary(at)).unwrap_or(0)];
    // Excel's own line, which names the separator.
    let named = text.strip_prefix("sep=").and_then(|rest| { let separator = rest.chars().next()?; Some((separator, rest[separator.len_utf8()..].trim_start_matches(['\r', '\n']))) });
    let (separator, text) = match named { Some((separator, rest)) => (Some(separator), rest), None => (None, text.as_str()) };
    let separator = reading.separator.or(separator).unwrap_or_else(|| separator_of(looked));
    let comma = reading.comma.unwrap_or_else(|| has_commas(looked, separator, locale));
    let manner = Manner { separator, comma, mark: charset == Charset::Utf8 && skipped > 0, returns: looked.contains("\r\n") || !looked.contains('\n') };
    let mut book = Book::new(name, locale);
    book.loading = true;
    let sheet = book.sheets()[0];
    let own = Locale { comma, russian: reading.day_first.unwrap_or(locale.russian) };
    let (mut wrong, mut count) = (None, 0);
    cells(text, separator, &mut |row, column, cell, _| {
        if row >= rows && rows < ROWS { return false; }
        if cell.is_empty() { return true; }
        count += 1;
        if row >= ROWS || column >= COLUMNS || count > CELLS { wrong = Some("the file has more cells than calc takes"); return false; }
        let at = At { sheet, column, row };
        let (value, format) = value_of(cell, own, &book);
        book.set(at, Content::Value(value));
        if let Some(format) = format { let _ = book.set_format(at, format); }
        true
    });
    if let Some(wrong) = wrong { return Err(wrong); }
    book.compute();
    Ok(Opened { book, manner, charset })
}

// What a cell's text is, and the format it asks for.
fn value_of(text: &str, locale: Locale, book: &Book) -> (Value, Option<&'static str>) {
    let trimmed = text.trim();
    let digits = trimmed.trim_start_matches('-');
    // A code or a telephone's number, not a count of something.
    let code = digits.starts_with('+') || digits.len() > 1 && digits.starts_with('0') && digits.as_bytes()[1].is_ascii_digit() || digits.bytes().filter(u8::is_ascii_digit).count() > 15 && digits.bytes().all(|b| b.is_ascii_digit());
    if !code { if let Some(number) = read_number(trimmed, locale) { return (Value::Number(number), trimmed.ends_with('%').then_some(if trimmed.contains(locale.point()) { "0.00%" } else { "0%" })); } }
    if let Some((number, kind)) = dates::read_date(trimmed, locale) { return (Value::Number(number), Some(book.format_for(number, kind))); }
    if trimmed.eq_ignore_ascii_case("true") { return (Value::Logical(true), None); }
    if trimmed.eq_ignore_ascii_case("false") { return (Value::Logical(false), None); }
    if let Some(error) = Error::at_start(trimmed).filter(|error| error.name().len() == trimmed.len()) { return (Value::Error(error), None); }
    (Value::text(text), None)
}

/// The values of a sheet as such a file; formulas are their values.
pub fn write(book: &Book, sheet: u32, manner: Manner) -> Vec<u8> {
    let mut out = String::new();
    if manner.mark { out.push('\u{FEFF}'); }
    let Some(held) = book.sheet(sheet) else { return out.into_bytes() };
    let (_, rows) = held.used();
    let mut columns: Vec<_> = held.columns_in((0, COLUMNS - 1)).map(|(column, cells)| (column, cells.iter().peekable())).collect();
    let locale = Locale { comma: manner.comma, russian: false };
    for row in 0..rows {
        let mut written = 0;
        for (column, cells) in &mut columns {
            let Some((_, cell)) = cells.next_if(|(&at, _)| at == row) else { continue };
            if cell.value == Value::Empty { continue; }
            let text = plain(&cell.value, book.style(At { sheet, column: *column, row }).is_date(), locale);
            while written < *column { out.push(manner.separator); written += 1; }
            if text.contains([manner.separator, '"', '\n', '\r']) || text.starts_with(' ') || text.ends_with(' ') { out.push('"'); out += &text.replace('"', "\"\""); out.push('"'); } else { out += &text; }
        }
        out += if manner.returns { "\r\n" } else { "\n" };
    }
    out.into_bytes()
}

/// A value for another program: all of a number's digits, whatever its format shows, and a date as `2026-12-24`.
pub fn plain(value: &Value, is_date: bool, locale: Locale) -> String {
    match value {
        Value::Empty => String::new(),
        Value::Number(number) => if is_date { iso(*number) } else { exact(*number, locale) },
        Value::Text(text) => String::from(&**text),
        Value::Logical(value) => String::from(if *value { "TRUE" } else { "FALSE" }),
        Value::Error(error) => String::from(error.name()),
    }
}

// A date, a time or both, the same for every reader.
fn iso(number: f64) -> String {
    let (day, hours, minutes, seconds) = dates::clock(number);
    let time = |hours: i64| if seconds == 0 { format!("{:02}:{:02}", hours, minutes) } else { format!("{:02}:{:02}:{:02}", hours, minutes, seconds) };
    if (0.0..1.0).contains(&number) { return time(day * 24 + hours); }
    if !(dates::FIRST..=dates::LAST).contains(&day) { return exact(number, Locale::default()); }
    let (year, month, of_month) = dates::date(day);
    let date = format!("{:04}-{:02}-{:02}", year, month, of_month);
    if (hours, minutes, seconds) == (0, 0, 0) { date } else { format!("{} {}", date, time(hours)) }
}
