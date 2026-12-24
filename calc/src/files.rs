//! The file a book is from or goes to (259-APP-0291): which kind it is, what of it the book has not, and what writing the
//! book as that kind loses.
use crate::book::Book;
use crate::charset::{self, Charset};
use crate::csv::{self, Manner};
use crate::formula::At;
use crate::ods::{self, Left};
use crate::value::Locale;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The largest file that is read.
pub const LIMIT: usize = 64 << 20;
// How much of a text is looked at before it is taken for a table.
const LOOKED: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { /** An OpenDocument spreadsheet: the whole book. */ Ods, /** The values of one sheet as text. */ Text(Manner) }

/// What the program knows of the book's file; a new book has no path.
#[derive(Clone, Debug, PartialEq)]
pub struct File { pub path: String, pub kind: Kind, /** What it has and the book has not. */ pub left: Left, pub read_only: bool, /** How many lines of what is lost it was agreed to. */ pub agreed: usize }

pub struct Opened { pub book: Book, pub at: At, pub file: File, /** What there is to say about it. */ pub said: String }

/// A path's last name.
pub fn name_of(path: &str) -> &str { path.rsplit(['/', ':']).next().unwrap_or(path) }

/// The kind a path's name asks for.
pub fn kind_of(path: &str, locale: Locale) -> Option<Kind> {
    let ends = |with: &str| name_of(path).rfind('.').is_some_and(|dot| name_of(path)[dot + 1..].eq_ignore_ascii_case(with));
    if ends("ods") { return Some(Kind::Ods); }
    if ends("csv") { return Some(Kind::Text(Manner::of(locale))); }
    (ends("tsv") || ends("tab") || ends("txt")).then(|| Kind::Text(Manner { separator: '\t', ..Manner::of(locale) }))
}

impl File {
    /// A file that is not there yet; without a path the book is new.
    pub fn new(path: &str, locale: Locale) -> Self { Self { path: String::from(path), kind: kind_of(path, locale).unwrap_or(Kind::Ods), left: Left::new(), read_only: false, agreed: 0 } }

    /// What the file has and the book has not, in words.
    pub fn left_in_words(&self) -> Vec<String> { self.left.iter().map(|(what, count)| if *count > 1 { format!("{} ({})", what, count) } else { String::from(*what) }).collect() }
}

/// The book in a file's bytes.
pub fn open(bytes: &[u8], path: &str, read_only: bool, locale: Locale) -> Result<Opened, &'static str> {
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) { return Err("an old Excel file: calc reads .ods, .csv and .tsv"); }
    let file = |kind, left| File { path: String::from(path), kind, left, read_only, agreed: 0 };
    if ods::is(bytes) {
        let opened = ods::read(bytes, locale)?;
        let file = file(Kind::Ods, opened.left);
        let said = if file.left.is_empty() { String::new() } else { format!("Not shown, and lost if it is saved here: {}", file.left_in_words().join(", ")) };
        return Ok(Opened { book: opened.book, at: opened.at, file, said });
    }
    // A picture or a program has signs no text has.
    let (charset, skipped) = charset::mark(bytes).unwrap_or_else(|| (charset::guess(bytes), 0));
    if charset.decode(&bytes[skipped..bytes.len().min(skipped + LOOKED)]).contains(|c: char| c.is_ascii_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0C' | '\x1A')) { return Err("this is neither a spreadsheet nor a text"); }
    let opened = csv::read(bytes, "Sheet1", locale)?;
    let at = At { sheet: opened.book.sheets()[0], column: 0, row: 0 };
    let said = format!("Text parted by {}, in {}", opened.manner.name(), opened.charset.name());
    // It is written in UTF-8.
    let left = match opened.charset {
        Charset::Utf8 => Left::new(),
        Charset::Utf16Le | Charset::Utf16Be => Left::from([("the encoding UTF-16: UTF-8 is written", 1)]),
        Charset::Windows1251 => Left::from([("the encoding Windows-1251: UTF-8 is written", 1)]),
        Charset::Koi8R => Left::from([("the encoding KOI8-R: UTF-8 is written", 1)]),
        Charset::Cp866 => Left::from([("the encoding CP866: UTF-8 is written", 1)]),
    };
    Ok(Opened { book: opened.book, at, file: file(Kind::Text(opened.manner), left), said })
}

/// What a book has that a file of this kind does not hold.
pub fn lost(book: &Book, sheet: u32, kind: Kind) -> Vec<String> {
    let mut lost = Vec::new();
    if kind == Kind::Ods {
        if book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)?.look.filter.as_ref()).any(|filter| !crate::filters::fits(filter)) { lost.push(String::from("a filter with two conditions in more than ten columns: the rows it shows are written")); }
        return lost;
    }
    let others = book.sheets().len() - 1;
    if others > 0 { lost.push(format!("{} other sheet{}", others, if others == 1 { "" } else { "s" })); }
    let formulas = book.sheet(sheet).map_or(0, |sheet| sheet.columns_in((0, crate::formula::COLUMNS - 1)).flat_map(|(_, column)| column.values()).filter(|cell| cell.formula.is_some()).count());
    if formulas > 0 { lost.push(format!("{} formula{}, written as {} value{}", formulas, if formulas == 1 { "" } else { "s" }, if formulas == 1 { "its" } else { "their" }, if formulas == 1 { "" } else { "s" })); }
    if book.sheet(sheet).is_some_and(|sheet| sheet.columns_in((0, crate::formula::COLUMNS - 1)).any(|(_, column)| column.values().any(|cell| book.face(cell.style) != book.face(0))) || sheet.look.columns.runs().iter().chain(sheet.look.rows.runs()).any(|run| book.face(run.2) != book.face(0))) { lost.push(String::from("how cells look: colours, bold letters, places")); }
    if book.sheet(sheet).is_some_and(|sheet| !sheet.look.rules.is_empty()) { lost.push(String::from("formats by conditions")); }
    if book.sheet(sheet).is_some_and(|sheet| sheet.look.filter.is_some()) { lost.push(String::from("the filter: all rows are written")); }
    lost
}

/// The bytes of the file; `sheet` is the one a file of one sheet gets, `when` the time put into an archive.
pub fn write(book: &Book, at: At, kind: Kind, when: Option<((u32, u32, u32), u32)>) -> Vec<u8> {
    match kind { Kind::Ods => ods::write(book, at, when), Kind::Text(manner) => csv::write(book, at.sheet, manner) }
}
