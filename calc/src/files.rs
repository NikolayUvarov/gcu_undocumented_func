//! The file a book is from or goes to (259-APP-0291): which kind it is, what of it the book has not, and what writing the
//! book as that kind loses.
use crate::book::Book;
use crate::charset::{self, Charset};
use crate::chart::Chart;
use crate::csv::{self, Manner, Reading};
use crate::formula::At;
use crate::package::{self, Left};
use crate::rules::Then;
use crate::value::Locale;
use crate::{ods, xlsx};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// The largest file that is read.
pub const LIMIT: usize = 64 << 20;
// How much of a text is looked at before it is taken for a table.
const LOOKED: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { /** An OpenDocument spreadsheet: the whole book. */ Ods, /** An Excel workbook: the whole book too. */ Xlsx(xlsx::Sort), /** The values of one sheet as text. */ Text(Manner) }

/// What the program knows of the book's file; a new book has no path.
#[derive(Clone, Debug, PartialEq)]
pub struct File { pub path: String, pub kind: Kind, /** What it has and the book has not. */ pub left: Left, pub read_only: bool, /** How many lines of what is lost it was agreed to. */ pub agreed: usize, /** How it was on the disk when it was read or written, its size and time: none if that is not known, and none in that if there was no such file. */ pub stamp: Option<Option<(u32, u32)>>, /** How a text was read. */ pub reading: Reading }

pub struct Opened { pub book: Book, pub at: At, pub file: File, /** What there is to say about it. */ pub said: String }

/// A path's last name.
pub fn name_of(path: &str) -> &str { path.rsplit(['/', ':']).next().unwrap_or(path) }

/// The kind a path's name asks for.
pub fn kind_of(path: &str, locale: Locale) -> Option<Kind> {
    let ends = |with: &str| name_of(path).rfind('.').is_some_and(|dot| name_of(path)[dot + 1..].eq_ignore_ascii_case(with));
    if ends("ods") { return Some(Kind::Ods); }
    for (name, macros, template) in [("xlsx", false, false), ("xlsm", true, false), ("xltx", false, true), ("xltm", true, true)] { if ends(name) { return Some(Kind::Xlsx(xlsx::Sort { macros, template })); } }
    if ends("csv") { return Some(Kind::Text(Manner::of(locale))); }
    (ends("tsv") || ends("tab") || ends("txt")).then(|| Kind::Text(Manner { separator: '\t', ..Manner::of(locale) }))
}

impl File {
    /// A file that is not there yet; without a path the book is new.
    pub fn new(path: &str, locale: Locale) -> Self { Self { path: String::from(path), kind: kind_of(path, locale).unwrap_or(Kind::Ods), left: Left::new(), read_only: false, agreed: 0, stamp: None, reading: Reading::default() } }

    /// What the file has and the book has not, in words.
    pub fn left_in_words(&self) -> Vec<String> { self.left.iter().map(|(what, count)| if *count > 1 { format!("{} ({})", what, count) } else { String::from(&**what) }).collect() }
}

/// What a file's bytes are, whatever its name.
pub struct Parsed { pub book: Book, pub at: At, pub kind: Kind, pub left: Left, /** How a text was read, all of it said. */ pub reading: Reading }

/// Reads a file's bytes; what `reading` says is for a text only. In the system a worker does it, which holds the bytes and
/// nothing else (259-APP-0335).
pub fn parse(bytes: &[u8], locale: Locale, reading: Reading) -> Result<Parsed, &'static str> {
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        // A workbook with a password is within a file like the old ones, under this name.
        let is_locked = bytes.windows(32).any(|part| part.iter().step_by(2).eq(b"EncryptedPackage") && part.iter().skip(1).step_by(2).all(|&b| b == 0));
        return Err(if is_locked { "the file is locked with a password" } else { "an old Excel file, .xls: calc reads .xlsx, .ods, .csv and .tsv" });
    }
    if package::is(bytes) {
        if reading != Reading::default() { return Err("this is a workbook and no text: it says itself what is in its cells"); }
        let is_xlsx = xlsx::is(bytes);
        let package::Opened { book, left, at } = if is_xlsx { xlsx::read(bytes, locale)? } else { ods::read(bytes, locale)? };
        return Ok(Parsed { book, at, kind: if is_xlsx { Kind::Xlsx(xlsx::Sort::default()) } else { Kind::Ods }, left, reading });
    }
    // A picture or a program has signs no text has.
    let (charset, skipped) = charset::mark(bytes).unwrap_or_else(|| (charset::guess(bytes), 0));
    let charset = reading.charset.unwrap_or(charset);
    if charset.decode(&bytes[skipped..bytes.len().min(skipped + LOOKED)]).contains(|c: char| c.is_ascii_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0C' | '\x1A')) { return Err("this is neither a spreadsheet nor a text"); }
    Ok(text(csv::read(bytes, "Sheet1", locale, reading)?, locale, reading))
}
/// The first rows of a text as this way to read it gives them.
pub fn first(bytes: &[u8], locale: Locale, reading: Reading, rows: u32) -> Result<Parsed, &'static str> { csv::first(bytes, locale, reading, rows).map(|opened| text(opened, locale, reading)) }

fn text(opened: csv::Opened, locale: Locale, reading: Reading) -> Parsed {
    let csv::Opened { book, manner, charset } = opened;
    // It is written in UTF-8.
    let left = match charset {
        Charset::Utf8 => Left::new(),
        Charset::Utf16Le | Charset::Utf16Be => Left::from([("the encoding UTF-16: UTF-8 is written".into(), 1)]),
        Charset::Windows1251 => Left::from([("the encoding Windows-1251: UTF-8 is written".into(), 1)]),
        Charset::Koi8R => Left::from([("the encoding KOI8-R: UTF-8 is written".into(), 1)]),
        Charset::Cp866 => Left::from([("the encoding CP866: UTF-8 is written".into(), 1)]),
        Charset::Windows1252 => Left::from([("the encoding Windows-1252: UTF-8 is written".into(), 1)]),
    };
    let at = At { sheet: book.sheets()[0], column: 0, row: 0 };
    Parsed { book, at, kind: Kind::Text(manner), left, reading: Reading { separator: Some(manner.separator), charset: Some(charset), comma: Some(manner.comma), day_first: Some(reading.day_first.unwrap_or(locale.russian)) } }
}

impl Parsed {
    /// The file it is of.
    pub fn of(self, path: &str, read_only: bool) -> Opened {
        let Self { book, at, kind, left, reading } = self;
        // Under a wrong name it is still what it is.
        let kind = if let Kind::Xlsx(_) = kind { kind_of(path, book.locale).filter(|kind| matches!(kind, Kind::Xlsx(_))).unwrap_or(kind) } else { kind };
        let file = File { path: String::from(path), kind, left, read_only, agreed: 0, stamp: None, reading };
        let said = match (kind, reading.charset) {
            (Kind::Text(manner), Some(charset)) => format!("Text parted by {}, in {}. Another way: File, How the text is read", csv::parted_by(manner.separator), charset.name()),
            _ if !file.left.is_empty() => format!("Not shown, and lost if it is saved here: {}", file.left_in_words().join(", ")),
            _ => match charts(&book).count() { 0 => String::new(), 1 => String::from("With a chart: F11 on its sheet"), charts => format!("With {} charts: F11 on their sheet", charts) },
        };
        Opened { book, at, file, said }
    }
}

/// The book in a file's bytes.
pub fn open(bytes: &[u8], path: &str, read_only: bool, locale: Locale, reading: Reading) -> Result<Opened, &'static str> { parse(bytes, locale, reading).map(|parsed| parsed.of(path, read_only)) }

fn charts(book: &Book) -> impl Iterator<Item = &Rc<Chart>> { book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).flat_map(|sheet| &sheet.look.charts) }

/// What a book has that a file of this kind does not hold.
pub fn lost(book: &Book, sheet: u32, kind: Kind) -> Vec<String> {
    let mut lost = Vec::new();
    let holds = !matches!(kind, Kind::Text(_));
    let without = charts(book).filter(|chart| !holds || chart.is_lost(book)).count();
    let end = if holds { " whose cells are gone" } else { "" };
    if without > 0 { lost.push(if without == 1 { format!("a chart{}", end) } else { format!("{} charts{}", without, end) }); }
    // What is kept of a chart is for files of its own kind.
    let mut more: Vec<&str> = Vec::new();
    for chart in charts(book).filter(|_| holds) { for what in chart.kept.as_ref().filter(|kept| kept.office != matches!(kind, Kind::Xlsx(_))).map_or(&[][..], |kept| &kept.more) { let what: &str = what; if !more.contains(&what) { more.push(what); } } }
    if !more.is_empty() { lost.push(format!("of charts: {}", more.join(", "))); }
    if kind == Kind::Ods {
        if book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)?.look.filter.as_ref()).any(|filter| !crate::filters::fits(filter)) { lost.push(String::from("a filter with two conditions in more than ten columns: the rows it shows are written")); }
        if book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).any(|sheet| (0..sheet.look.rules.len()).any(|at| sheet.look.rules[at].differs(&sheet.look.rules[at + 1..], Then::default()))) { lost.push(String::from("formats by conditions that go for a cell together, or stop all after them: the first of them goes, and the scales, bars and signs")); }
        if book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).any(|sheet| sheet.look.rules.iter().any(|rule| matches!(rule.kind, crate::rules::Kind::Signs { reversed: true, .. }))) { lost.push(String::from("the other way round of signs before numbers: the largest get the last sign")); }
        return lost;
    }
    if let Kind::Xlsx(_) = kind { lost.append(&mut xlsx::lost(book)); return lost; }
    let others = book.sheets().len() - 1;
    if others > 0 { lost.push(format!("{} other sheet{}", others, if others == 1 { "" } else { "s" })); }
    let formulas = book.sheet(sheet).map_or(0, |sheet| sheet.columns_in((0, crate::formula::COLUMNS - 1)).flat_map(|(_, column)| column.values()).filter(|cell| cell.formula.is_some()).count());
    if formulas > 0 { lost.push(format!("{} formula{}, written as {} value{}", formulas, if formulas == 1 { "" } else { "s" }, if formulas == 1 { "its" } else { "their" }, if formulas == 1 { "" } else { "s" })); }
    if book.sheet(sheet).is_some_and(|sheet| sheet.columns_in((0, crate::formula::COLUMNS - 1)).any(|(_, column)| column.values().any(|cell| book.face(cell.style) != book.face(0))) || sheet.look.columns.runs().iter().chain(sheet.look.rows.runs()).any(|run| book.face(run.2) != book.face(0))) { lost.push(String::from("how cells look: colours, bold letters, places, lines")); }
    if book.sheet(sheet).is_some_and(|sheet| !sheet.look.rules.is_empty()) { lost.push(String::from("formats by conditions")); }
    if book.sheet(sheet).is_some_and(|sheet| sheet.look.filter.is_some()) { lost.push(String::from("the filter: all rows are written")); }
    lost
}

/// The bytes of the file; `sheet` is the one a file of one sheet gets, `when` the time put into an archive.
pub fn write(book: &Book, at: At, kind: Kind, when: Option<((u32, u32, u32), u32)>) -> Vec<u8> {
    match kind { Kind::Ods => ods::write(book, at, when), Kind::Xlsx(sort) => xlsx::write(book, at, sort, when), Kind::Text(manner) => csv::write(book, at.sheet, manner) }
}
