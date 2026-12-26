//! OpenDocument spreadsheets, `.ods` (ODF 1.3; 259-APP-0291): a book read from one and written as one.
//!
//! What `calc` has no place for is counted and told, never left out in silence: the caller asks before it writes over a
//! file that has more than the book. Formulas are read in ODF's own grammar and computed again.
use crate::book::{Book, Content, Look, CELLS, GENERAL, SHEETS, WIDTH};
use crate::cell_styles::{self, Fonts, Says};
use crate::chart::{Place, CHARTS};
use crate::conditions;
use crate::face::{Face, Kept};
use crate::filters::{self, Found};
use crate::dates;
use crate::format::{Format, Piece};
use crate::formula::{file_prefix, read_address, Area, At, Expression, Formula, Names, Way, COLUMNS, ROWS};
use crate::number_styles::{self, escape, Styles};
use crate::ods_charts::{self, Framed};
use crate::package::{note, owned, said, Files, Left};
use crate::rules::{self, Kind as Ruled, Paint, Rule, AREAS};
use crate::value::{Error, Locale, Value};
use crate::xml::{local, unescape, Event, Reader, Tag};
use crate::maths;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

pub const KIND: &str = "application/vnd.oasis.opendocument.spreadsheet";
/// Empty cells one element gives a look to at most, but for whole rows and columns: more are told as left out.
const EMPTY: u64 = 10_000;
/// An inch of a column has so many characters: LibreOffice's usual column, 0.889 in, is `WIDTH` wide.
const PER_INCH: f64 = 1.0 / 0.0889;

pub use crate::package::Opened;

// --- Reading ---

fn count(tag: &Tag, name: &str) -> u32 { said(tag, name).and_then(|count| count.parse().ok()).unwrap_or(1).max(1) }

/// A length such as `0.889in` in inches.
fn inches(text: &str) -> Option<f64> {
    let end = text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len());
    let number: f64 = text[..end].trim().parse().ok()?;
    Some(number / match &text[end..] { "in" => 1.0, "cm" => 2.54, "mm" => 25.4, "pt" => 72.0, "pc" => 6.0, "px" => 96.0, _ => return None })
}

/// `parent`: what it is made from; `maps`: conditions, each with the style that then goes and the cell it is written for.
#[derive(Default)]
struct CellStyle { parent: Option<String>, data: Option<String>, says: Says, maps: Vec<(String, String, String)> }
/// What the file's styles say.
#[derive(Default)]
struct Sheets { /** By name; without one the look all others begin from. */ cells: BTreeMap<String, CellStyle>, /** The names of those that are shown by another one. */ titles: BTreeMap<String, String>, fonts: Fonts, columns: BTreeMap<String, u16>, rows: BTreeMap<String, bool>, hidden: Vec<String>, numbers: Styles, now: Option<(String, Family)> }
enum Family { Cell(CellStyle), Column, Row, Table, Other }

impl Sheets {
    fn start(&mut self, tag: &Tag) {
        if self.now.is_none() && self.numbers.start(tag) { return; }
        match (local(tag.name), &mut self.now) {
            (b"default-style", _) if said(tag, "family") == Some("table-cell") && !tag.empty => self.now = Some((String::new(), Family::Cell(CellStyle::default()))),
            (b"font-face", _) => self.fonts.add(tag),
            (b"style", _) => {
                // Without a name in the file for what it is made from it is made from the usual one.
                let parent = |tag: &Tag| match owned(tag, "parent-style-name") { parent if !parent.is_empty() => parent, _ if said(tag, "name") == Some(USUAL) => String::new(), _ => String::from(USUAL) };
                let family = match said(tag, "family") { Some("table-cell") => Family::Cell(CellStyle { parent: Some(parent(tag)), data: tag.attribute("data-style-name").map(|_| owned(tag, "data-style-name")), ..CellStyle::default() }), Some("table-column") => Family::Column, Some("table-row") => Family::Row, Some("table") => Family::Table, _ => Family::Other };
                if matches!(family, Family::Cell(_)) && tag.attribute("display-name").is_some() { self.titles.insert(owned(tag, "display-name"), owned(tag, "name")); }
                self.now = Some((owned(tag, "name"), family));
                if tag.empty { self.end(tag.name); }
            }
            (b"table-cell-properties" | b"text-properties" | b"paragraph-properties", Some((name, Family::Cell(style)))) => {
                style.says.add(tag, &self.fonts);
                if name.is_empty() { self.country(tag); }
            }
            (b"map", Some((_, Family::Cell(style)))) => style.maps.push((owned(tag, "condition"), owned(tag, "apply-style-name"), owned(tag, "base-cell-address"))),
            (b"table-column-properties", Some((name, Family::Column))) => if let Some(width) = said(tag, "column-width").and_then(inches) { self.columns.insert(name.clone(), maths::round(width * PER_INCH).clamp(1.0, 255.0) as u16); },
            (b"table-row-properties", Some((name, Family::Row))) => { self.rows.insert(name.clone(), said(tag, "use-optimal-row-height") == Some("false")); }
            (b"table-properties", Some((name, Family::Table))) => if said(tag, "display") == Some("false") { self.hidden.push(name.clone()); },
            (b"text-properties", None) => self.country(tag),
            _ => {}
        }
    }
    // The country whose currency a sign without text is.
    fn country(&mut self, tag: &Tag) { if let Some(sign) = said(tag, "country").and_then(number_styles::currency_of) { self.numbers.currency.get_or_insert(sign); } }
    fn end(&mut self, name: &[u8]) {
        if self.now.is_none() { self.numbers.end(name); } else if matches!(local(name), b"style" | b"default-style") { if let Some((name, Family::Cell(style))) = self.now.take() { self.cells.insert(name, style); } }
    }
    // Of the style and those it is made from: what they say, its number style, and the one that has conditions.
    fn of<'a>(&'a self, name: &'a str) -> (Says, Option<&'a str>, Option<&'a str>) {
        let (mut name, mut says, mut data, mut mapped) = (Some(name), Says::default(), None, None);
        for _ in 0..16 {
            let Some(style) = name.and_then(|name| self.cells.get(name)) else { break };
            says.after(&style.says);
            data = data.or(style.data.as_deref());
            if !style.maps.is_empty() { mapped = mapped.or(name); }
            name = style.parent.as_deref();
        }
        (says, data, mapped)
    }
    // What a style gives to cells by a condition, by either of its names.
    fn paint(&self, title: &str) -> Paint {
        let mut says = Says::default();
        let (mut name, mut format) = (self.titles.get(title).map(String::as_str).or(Some(title)), None);
        for _ in 0..16 {
            let Some(style) = name.and_then(|name| self.cells.get(name)) else { break };
            says.after(&style.says);
            // The usual cell's is no format of its own.
            if name != Some(USUAL) { format = format.or_else(|| self.numbers.format(style.data.as_deref()?)); }
            // What all begin from says nothing here.
            name = style.parent.as_deref().filter(|parent| !parent.is_empty());
        }
        says.paint(title, format.map(Rc::from))
    }
}

/// A cell's style as the book has it.
#[derive(Clone)]
struct Known { style: u16, lost: bool, /** The style whose conditions it has. */ mapped: Option<Rc<str>> }
/// The style cells have that name no other.
pub(crate) const USUAL: &str = "Default";

/// The book in the file's bytes.
pub fn read(bytes: &[u8], locale: Locale) -> Result<Opened, &'static str> {
    let files = Files::open(bytes, "this is no whole .ods file")?;
    if !files.has("content.xml") { return Err("this is no .ods file"); }
    if files.read("META-INF/manifest.xml")?.is_some_and(|manifest| manifest.windows(15).any(|part| part == b"encryption-data")) { return Err("the file is locked with a password"); }
    let mut left = Left::new();
    if files.archive.entries().any(|entry| entry.name.starts_with("Basic/") || entry.name.starts_with("Scripts/")) { note(&mut left, "macros"); }
    let mut sheets = Sheets::default();
    if let Some(styles) = files.read("styles.xml")? { styles_of(&styles, &mut sheets); }
    // Twice: a formula may name a sheet that comes after it.
    let mut names = SheetNames::default();
    files.parts("content.xml", b"table-row", &mut |part| { names.look(part); Ok(()) })?;
    let names = names.names;
    if names.len() > SHEETS { return Err("the file has more sheets than calc takes"); }
    let mut names = names.into_iter();
    let mut book = Book::new(&names.next().ok_or("the file has no sheets")?, locale);
    for name in names { book.add_read_sheet(&name); }
    let kept = sheets.of(USUAL).0.kept(None);
    book.set_usual(Face { kept: Kept::new(), ..sheets.of(USUAL).0.face(&kept) }, kept);
    book.loading = true;
    let mut read = Read { book, sheets, left, known: BTreeMap::new(), cells: 0, hidden: 0, names: Vec::new(), areas: Vec::new(), begun: 0, table: None, frames: Vec::new(), cell: None };
    files.parts("content.xml", b"table-row", &mut |part| read.content(part))?;
    read.finish();
    let Read { mut book, mut left, frames, .. } = read;
    for frame in frames {
        let part = |name: &str| files.read(&format!("{}/{}", frame.object, name));
        let chart = match part("content.xml")? { Some(document) => ods_charts::read(&document, part("styles.xml")?, &frame, &book), None => None };
        match (chart, book.sheet_mut(frame.sheet)) {
            (Some(Ok((chart, lost))), Some(sheet)) if sheet.look.charts.len() < CHARTS => { sheet.look.charts.push(Rc::new(chart)); for what in lost { note(&mut left, what); } }
            (Some(Ok(_)), _) => note(&mut left, TOO_MANY),
            (Some(Err(why)), _) => note(&mut left, why),
            (None, _) => note(&mut left, SHAPES),
        }
    }
    let at = match files.read("settings.xml")? { Some(settings) => settings_of(&settings, &mut book), None => At { sheet: 0, column: 0, row: 0 } };
    book.compute();
    Ok(Opened { book, left, at })
}

fn styles_of(bytes: &[u8], sheets: &mut Sheets) {
    let mut reader = Reader::new(bytes);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) if matches!(local(tag.name), b"master-styles") && !tag.empty => skip(&mut reader, tag.name),
            Event::Start(tag) => sheets.start(&tag),
            Event::End(name) => sheets.end(name),
            Event::Text(text) => { let mut out = String::new(); unescape(core::str::from_utf8(text).unwrap_or(""), &mut out); sheets.numbers.text(&out); }
            Event::Data(_) => {}
        }
    }
}

// Goes on to the end of the element `name` that has begun.
fn skip(reader: &mut Reader, name: &[u8]) {
    let mut depth = 1;
    while let Some(event) = reader.next() {
        match event { Event::Start(tag) if tag.name == name && !tag.empty => depth += 1, Event::End(other) if other == name => { depth -= 1; if depth == 0 { return; } } _ => {} }
    }
}
const CONDITIONS: &str = "formats by conditions";
pub(crate) const SHAPES: &str = "pictures and shapes";
pub(crate) const TOO_MANY: &str = "charts: there are too many";
/// What is passed over whole: its tables and cells are not the book's.
fn is_other(name: &[u8]) -> bool { matches!(name, b"tracked-changes" | b"dde-links" | b"shapes" | b"frame" | b"annotation" | b"data-pilot-tables" | b"database-ranges" | b"content-validations" | b"forms" | b"consolidation" | b"scenario" | b"conditional-formats" | b"sparkline-groups" | b"detective" | b"scripts" | b"label-ranges" | b"table-source") }

/// The sheets' names, looked for in all parts of the document.
#[derive(Default)]
struct SheetNames { names: Vec<String>, /** The element passed over, and how many of its name have begun. */ within: Option<(Vec<u8>, usize)> }
impl SheetNames {
    fn look(&mut self, part: &[u8]) {
        let mut reader = Reader::new(part);
        while let Some(event) = reader.next() {
            match (event, &mut self.within) {
                (Event::Start(tag), Some((name, depth))) => if tag.name == &**name && !tag.empty { *depth += 1; },
                (Event::End(ended), Some((name, depth))) => if ended == &**name { *depth -= 1; if *depth == 0 { self.within = None; } },
                (Event::Start(tag), None) => {
                    // A table in a cell of another is no sheet.
                    let table = tag.name == b"table:table";
                    if table { self.names.push(owned(&tag, "name")); }
                    if !tag.empty && (table || is_other(local(tag.name))) { self.within = Some((tag.name.to_vec(), 1)); }
                }
                _ => {}
            }
        }
    }
}

/// A sheet being read: each column's own style, for cells that name none, up to which column; the next column and row.
struct Table { sheet: u32, /** But for its columns' and rows' styles, which the book has at once. */ look: Look, column: u32, row: u32,
    /** Cells whose styles have conditions, by the style. */ mapped: BTreeMap<Rc<str>, Vec<Area>>, /** Columns whose usual style does. */ by_column: Vec<((u32, u32), Rc<str>)>, /** The sheet has LibreOffice's rules, which say the same. */ ruled: bool }

struct Read { book: Book, sheets: Sheets, left: Left, known: BTreeMap<String, Known>, cells: usize, hidden: usize, names: Vec<(String, String)>, areas: Vec<Found>, /** Sheets that have begun. */ begun: usize, table: Option<Table>, /** Objects over the sheets, and the cell a frame that begins now is in. */ frames: Vec<Framed>, cell: Option<(u32, u32)> }

/// A cell's text as its paragraphs give it.
#[derive(Default)]
struct Text { text: String, paragraphs: usize, /** Inside a paragraph. */ within: bool }
impl Text {
    // Ends of lines and tabs of the document are no text; spaces are kept as LibreOffice keeps them, though a document need
    // not mean more than one.
    fn push(&mut self, text: &str) {
        if !self.within { return; }
        let from = self.text.len();
        unescape(text, &mut self.text);
        if text.contains(['\n', '\t', '\r']) {
            let tail = self.text.split_off(from);
            let mut parts = tail.split(['\n', '\t', '\r']).map(|part| part.trim_matches(' ')).filter(|part| !part.is_empty());
            if let Some(first) = parts.next() { self.text += first; }
            for part in parts { self.text.push(' '); self.text += part; }
        }
    }
    fn paragraph(&mut self) { if self.paragraphs > 0 { self.text.push('\n'); } self.paragraphs += 1; self.within = true; }
}

impl Read {
    // A part of the document: a sheet may have begun in the one before and go on in the next.
    fn content(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        let mut reader = Reader::new(bytes);
        if self.table.is_some() { self.sheet(&mut reader)?; }
        while let Some(event) = reader.next() {
            match event {
                Event::Start(tag) if tag.name == b"table:table" => {
                    let Some(&sheet) = self.book.sheets().get(self.begun) else { break };
                    self.begun += 1;
                    if self.sheets.hidden.iter().any(|name| *name == owned(&tag, "style-name")) { note(&mut self.left, "hidden sheets, which are shown"); }
                    if said(&tag, "protected") == Some("true") { note(&mut self.left, "protection of sheets"); }
                    if tag.attribute("print-ranges").is_some() { note(&mut self.left, "areas to print"); }
                    if !tag.empty { self.table = Some(Table { sheet, look: Look::default(), column: 0, row: 0, mapped: BTreeMap::new(), by_column: Vec::new(), ruled: false }); self.sheet(&mut reader)?; }
                }
                // All versions there are begin so, and 1.0 and 1.1 need not say theirs.
                Event::Start(tag) if tag.name == b"office:document-content" => if said(&tag, "version").is_some_and(|version| version.split('.').next() != Some("1")) { note(&mut self.left, "what is new in its version of OpenDocument"); },
                Event::Start(tag) if tag.name == b"table:database-ranges" => if !tag.empty { self.areas = filters::read(&mut reader); },
                Event::Start(tag) => if !self.other(&mut reader, &tag) { self.sheets.start(&tag); self.named(&tag); },
                Event::End(name) => self.sheets.end(name),
                Event::Text(text) => if self.sheets.now.is_none() { let mut out = String::new(); unescape(core::str::from_utf8(text).unwrap_or(""), &mut out); self.sheets.numbers.text(&out); },
                Event::Data(_) => {}
            }
        }
        Ok(())
    }
    // Names and filters after all sheets are known; a sheet a damaged file does not end.
    fn finish(&mut self) {
        if let Some(table) = self.table.take() { self.laid(table); }
        for (name, cells) in core::mem::take(&mut self.names) {
            match read_address(&cells, &self.book) { Some(area) if self.book.name(&name, Some(area)).is_ok() => {} _ => note(&mut self.left, "names of what is no area of cells") }
        }
        for found in core::mem::take(&mut self.areas) {
            // LibreOffice gives such names itself, to the last cells sorted.
            if !found.filter { if !found.name.starts_with("__Anonymous") { note(&mut self.left, "areas of data"); } continue; }
            let filter = read_address(&found.cells, &self.book).filter(|area| self.book.sheet(area.sheet).is_some_and(|sheet| sheet.look.filter.is_none())).and_then(|area| Some((area.sheet, found.filter(area, &self.book)?)));
            match filter { Some((sheet, filter)) => if let Some(sheet) = self.book.sheet_mut(sheet) { sheet.look.filter = Some(filter); }, None => note(&mut self.left, "filters of other kinds: the rows they hide are hidden") }
        }
        // Rows hidden by a filter the book has not.
        for sheet in self.book.sheets().to_vec() {
            let Some(look) = self.book.sheet_mut(sheet).map(|sheet| &mut sheet.look).filter(|look| !look.filtered.is_empty()) else { continue };
            let within = look.filter.as_ref().map_or((1, 0), |filter| (filter.rows.0 + 1, filter.rows.1));
            let rows = core::mem::take(&mut look.filtered);
            for row in rows.runs().iter().flat_map(|&(first, last)| first..=last) { if (within.0..=within.1).contains(&row) { look.filtered.add((row, row)); } else { look.hidden.insert(row); } }
        }
    }

    fn named(&mut self, tag: &Tag) {
        match local(tag.name) {
            // LibreOffice keeps what Excel's own names were for (`_xlnm.Print_Area` and others) beside.
            b"named-range" if owned(tag, "name").starts_with("_xlnm") => {}
            b"named-range" => self.names.push((owned(tag, "name"), owned(tag, "cell-range-address"))),
            b"named-expression" => note(&mut self.left, "names of what is no area of cells"),
            _ => {}
        }
    }

    // An element that is passed over whole, and told.
    fn other(&mut self, reader: &mut Reader, tag: &Tag) -> bool {
        let name = local(tag.name);
        let drawn = tag.name.starts_with(b"draw:");
        if !drawn && !is_other(name) { return false; }
        if tag.name == b"draw:frame" && !tag.empty { self.frame(reader, tag); return true; }
        if tag.empty && !drawn { return true; }
        let what = match name {
            b"annotation" => "notes", b"tracked-changes" => "changes kept", b"data-pilot-tables" => "pivot tables", b"database-ranges" => "areas of data", b"content-validations" => "checks of what is typed",
            b"shapes" => "", b"forms" | b"scripts" | b"detective" | b"label-ranges" => "", b"scenario" => "scenarios", _ if drawn => SHAPES, _ => "data from other files",
        };
        if !what.is_empty() { note(&mut self.left, what); }
        if tag.empty { return true; }
        if name == b"shapes" || matches!(name, b"forms" | b"scripts") { self.inside(reader, tag.name); } else { skip(reader, tag.name); }
        true
    }
    // The shapes over a sheet, each told; forms and scripts that have something in them.
    fn inside(&mut self, reader: &mut Reader, name: &[u8]) {
        while let Some(event) = reader.next() {
            match event {
                Event::End(other) if other == name => return,
                Event::Start(tag) if tag.name == b"draw:frame" && !tag.empty => self.frame(reader, &tag),
                Event::Start(tag) => {
                    note(&mut self.left, if tag.name.starts_with(b"draw:") { SHAPES } else if local(name) == b"scripts" { "macros" } else { "forms" });
                    if !tag.empty { skip(reader, tag.name); }
                }
                _ => {}
            }
        }
    }

    // A frame that has begun: an object may be a chart, which is seen when all sheets are read; a picture is told.
    fn frame(&mut self, reader: &mut Reader, tag: &Tag) {
        let length = |name: &str| said(tag, name).and_then(inches).unwrap_or(0.0);
        let place = Place { cell: self.cell, offset: (length("x"), length("y")), size: (length("width"), length("height")) };
        let mut object = None;
        while let Some(event) = reader.next() {
            match event {
                Event::End(name) if name == tag.name => break,
                Event::Start(within) if local(within.name) == b"object" && object.is_none() => object = Some(owned(&within, "href")),
                _ => {}
            }
        }
        let object = object.map(|object| String::from(object.trim_start_matches("./").trim_end_matches('/'))).filter(|object| !object.is_empty());
        let (Some(object), Some(sheet)) = (object, self.begun.checked_sub(1).and_then(|at| self.book.sheets().get(at)).copied()) else { note(&mut self.left, SHAPES); return };
        let name = match owned(tag, "name") { name if name.is_empty() => object.clone(), name => name };
        self.frames.push(Framed { sheet, object, name, place });
    }

    fn known(&mut self, name: &str) -> Known {
        if let Some(known) = self.known.get(name) { return known.clone(); }
        // A cell that names no style is a usual one.
        if name.is_empty() { return Known { style: 0, lost: false, mapped: None }; }
        let (says, data, mapped) = self.sheets.of(name);
        let mapped = mapped.map(Rc::from);
        let format = data.map(|data| self.sheets.numbers.format(data));
        let face = says.face(&self.book.usual);
        let with_format = format.as_ref().and_then(|format| self.book.style_of(format.as_deref()?, face.clone()).ok());
        let style = with_format.or_else(|| self.book.style_of(GENERAL, face).ok()).unwrap_or(0);
        let known = Known { style, lost: data.is_some() && with_format.is_none(), mapped };
        self.known.insert(name.into(), known.clone());
        known
    }

    // The cells' own conditions as rules, where the sheet has no others.
    fn mapped(&mut self, table: &mut Table) {
        for (name, areas) in core::mem::take(&mut table.mapped) {
            let areas = rules::apart(areas);
            let Some(style) = self.sheets.cells.get(&*name) else { continue };
            let first = areas.first().map_or(At { sheet: table.sheet, column: 0, row: 0 }, |area| At { sheet: area.sheet, column: area.columns.0, row: area.rows.0 });
            for (condition, look, base) in &style.maps {
                let base = read_address(base, &self.book).map_or(first, |area| At { sheet: area.sheet, column: area.columns.0, row: area.rows.0 });
                match conditions::test(condition, base, &self.book) { Some(test) => table.look.rules.push(Rc::new(Rule { areas: areas.clone(), kind: Ruled::When(test, Rc::new(self.sheets.paint(look))) })), None => note(&mut self.left, CONDITIONS) }
            }
        }
    }

    fn laid(&mut self, mut table: Table) {
        if !table.ruled { self.mapped(&mut table); }
        if table.look.rules.iter().map(|rule| rule.areas.len()).sum::<usize>() > AREAS { table.look.rules.clear(); note(&mut self.left, CONDITIONS); }
        if let Some(sheet) = self.book.sheet_mut(table.sheet) { (table.look.columns, table.look.rows) = (core::mem::take(&mut sheet.look.columns), core::mem::take(&mut sheet.look.rows)); }
        self.book.set_look(table.sheet, table.look);
    }

    // Goes on with the sheet that has begun, to its end or the part's.
    fn sheet(&mut self, reader: &mut Reader) -> Result<(), &'static str> {
        let Some(mut table) = self.table.take() else { return Ok(()) };
        while let Some(event) = reader.next() {
            let tag = match event { Event::End(b"table:table") => { self.laid(table); return Ok(()); } Event::Start(tag) => tag, _ => continue };
            match local(tag.name) {
                b"table-column" => {
                    let repeated = count(&tag, "number-columns-repeated").min(COLUMNS - table.column.min(COLUMNS));
                    let hidden = matches!(said(&tag, "visibility"), Some("collapse" | "filter"));
                    let width = if hidden { 0 } else { said(&tag, "style-name").and_then(|name| self.sheets.columns.get(name)).copied().unwrap_or(WIDTH) };
                    if width != WIDTH { for at in table.column..table.column + repeated { table.look.widths.insert(at, width); } }
                    let known = self.known(&owned(&tag, "default-cell-style-name"));
                    if repeated > 0 { if let Some(sheet) = self.book.sheet_mut(table.sheet) { sheet.look.line_columns((table.column, table.column + repeated - 1), known.style); } }
                    if known.lost { note(&mut self.left, "formats of numbers"); }
                    if let Some(mapped) = known.mapped.filter(|_| repeated > 0) { table.by_column.push(((table.column, table.column + repeated - 1), mapped)); }
                    table.column += repeated;
                }
                b"table-column-group" | b"table-row-group" => note(&mut self.left, "groups of rows and columns"),
                b"table-row" => {
                    let row = table.row;
                    let repeated = count(&tag, "number-rows-repeated").min(ROWS - row.min(ROWS));
                    let visibility = said(&tag, "visibility");
                    if matches!(visibility, Some("collapse" | "filter")) && repeated > 0 {
                        self.hidden += repeated as usize;
                        if self.hidden > 4 * ROWS as usize { return Err("the file has more cells than calc takes"); }
                        if visibility == Some("filter") { table.look.filtered.add((row, row + repeated - 1)); } else { table.look.hidden.extend(row..row + repeated); }
                    }
                    if said(&tag, "style-name").and_then(|name| self.sheets.rows.get(name)) == Some(&true) { note(&mut self.left, "heights of rows"); }
                    let style = owned(&tag, "default-cell-style-name");
                    let mut by_row = None;
                    if !style.is_empty() && repeated > 0 { let known = self.known(&style); let style = known.style; by_row = Some(known); if let Some(sheet) = self.book.sheet_mut(table.sheet) { sheet.look.line_rows((row, row + repeated - 1), style); } }
                    if !tag.empty { self.row(reader, At { sheet: table.sheet, column: 0, row }, repeated, by_row.as_ref(), &mut table)?; }
                    table.row += repeated;
                }
                b"conditional-formats" => if !tag.empty {
                    let (sheets, mut paints) = (&self.sheets, BTreeMap::<String, Rc<Paint>>::new());
                    let mut paint = |name: &str| paints.entry(name.into()).or_insert_with(|| Rc::new(sheets.paint(name))).clone();
                    let (rules, lost) = conditions::read(reader, table.sheet, &self.book, &mut paint);
                    for _ in 0..lost { note(&mut self.left, CONDITIONS); }
                    table.look.rules = rules.into_iter().map(Rc::new).collect();
                    table.ruled = true;
                },
                _ => if !self.other(reader, &tag) { self.named(&tag); },
            }
        }
        self.table = Some(table);
        Ok(())
    }

    fn row(&mut self, reader: &mut Reader, mut at: At, rows: u32, by_row: Option<&Known>, table: &mut Table) -> Result<(), &'static str> {
        while let Some(event) = reader.next() {
            let tag = match event { Event::End(b"table:table-row") => break, Event::Start(tag) => tag, _ => continue };
            let name = local(tag.name);
            if !matches!(name, b"table-cell" | b"covered-table-cell") { self.other(reader, &tag); continue; }
            let repeated = count(&tag, "number-columns-repeated").min(COLUMNS - at.column.min(COLUMNS));
            if name == b"table-cell" && (count(&tag, "number-columns-spanned") > 1 || count(&tag, "number-rows-spanned") > 1) { note(&mut self.left, "merged cells"); }
            if tag.attribute("number-matrix-columns-spanned").is_some() { note(&mut self.left, "formulas over several cells"); }
            // A cell that names no style has its row's or its column's.
            let own = Some(owned(&tag, "style-name")).filter(|name| !name.is_empty()).map(|name| self.known(&name));
            let mut text = Text::default();
            if !tag.empty { self.cell = Some((at.column, at.row)); self.text(reader, tag.name, &mut text); self.cell = None; }
            let (content, kind) = self.cell(&tag, text, at);
            if repeated == 0 || rows == 0 { continue; }
            let cells = Area { sheet: at.sheet, columns: (at.column, at.column + repeated - 1), rows: (at.row, at.row + rows - 1) };
            match own.as_ref().or(by_row) {
                Some(known) => if let Some(name) = &known.mapped { map(&mut table.mapped, name, cells); },
                None => for ((first, last), name) in &table.by_column { let columns = (cells.columns.0.max(*first), cells.columns.1.min(*last)); if columns.0 <= columns.1 { map(&mut table.mapped, name, Area { columns, ..cells }); } },
            }
            if matches!(content, Content::Value(Value::Empty)) {
                if let Some(known) = own { self.empty(at, repeated, rows, known.style)?; }
            } else {
                if own.as_ref().is_some_and(|known| known.lost) { note(&mut self.left, "formats of numbers"); }
                self.fill(at, repeated, rows, Some((content, kind)), own.map(|known| known.style))?;
            }
            at.column += repeated;
        }
        Ok(())
    }

    // Cells without anything in them that have a style.
    fn empty(&mut self, at: At, columns: u32, rows: u32, style: u16) -> Result<(), &'static str> {
        let Some(sheet) = self.book.sheet(at.sheet) else { return Ok(()) };
        if !sheet.look.is_lined() && style == 0 { return Ok(()); }
        let cells = columns as u64 * rows as u64;
        let before = at.column as u64 * rows as u64;
        // To the sheet's end: the whole row looks so, but for the cells before.
        if at.column + columns == COLUMNS && before <= EMPTY && at.column < columns {
            if !sheet.look.is_all((at.column, COLUMNS - 1), at.row, style) {
                let those: Vec<(At, u16)> = (at.row..at.row + rows).flat_map(|row| (0..at.column).map(move |column| At { column, row, ..at })).map(|at| (at, self.book.style_number(at))).collect();
                if let Some(sheet) = self.book.sheet_mut(at.sheet) { sheet.look.line_rows((at.row, at.row + rows - 1), style); }
                self.cells = self.cells.saturating_add(those.len());
                for (at, style) in those { self.book.set_style(at, style); }
            }
            return Ok(());
        }
        if sheet.look.is_all((at.column, at.column + columns - 1), at.row, style) { return Ok(()); }
        if cells <= EMPTY { self.fill(at, columns, rows, None, Some(style)) } else { note(&mut self.left, "looks of many empty cells"); Ok(()) }
    }

    // Cells with this in them, and what kind of value it is; none has a style of its own if `style` is none.
    fn fill(&mut self, at: At, columns: u32, rows: u32, content: Option<(Content, Option<&str>)>, style: Option<u16>) -> Result<(), &'static str> {
        self.cells = self.cells.saturating_add(columns as usize * rows as usize);
        if self.cells > CELLS { return Err("the file has more cells than calc takes"); }
        let kind = content.as_ref().and_then(|(_, kind)| *kind);
        // What became of the last style by the kind of value.
        let mut last: Option<(u16, u16)> = None;
        for row in at.row..at.row + rows {
            for column in at.column..at.column + columns {
                let at = At { sheet: at.sheet, column, row };
                if let Some((content, _)) = &content { self.book.set(at, content.clone()); }
                if style.is_none() && kind.is_none() { continue; }
                let is = style.unwrap_or_else(|| self.book.style_number(at));
                let to = match last { Some((from, to)) if from == is => to, _ => self.of_kind(is, kind) };
                last = Some((is, to));
                self.book.set_style(at, to);
            }
        }
        Ok(())
    }
    // A date, a time or a share is one by its cell, even if no format says so.
    fn of_kind(&mut self, style: u16, kind: Option<&str>) -> u16 {
        let its = &self.book.styles()[style as usize];
        let format = match kind { Some("date") if !its.is_date() => self.book.date_format(), Some("time") if !its.is_date() => "[h]:mm:ss", Some("percentage") if &*its.format == GENERAL => "0.00%", _ => return style };
        self.book.with_format(style, format).unwrap_or(style)
    }

    fn text(&mut self, reader: &mut Reader, cell: &[u8], text: &mut Text) {
        while let Some(event) = reader.next() {
            match event {
                Event::End(name) if name == cell => return,
                Event::End(b"text:p") => text.within = false,
                Event::End(_) => {}
                Event::Text(said) => text.push(core::str::from_utf8(said).unwrap_or("\u{FFFD}")),
                Event::Data(said) => if text.within { text.text += core::str::from_utf8(said).unwrap_or("\u{FFFD}"); },
                Event::Start(tag) => match tag.name {
                    b"text:p" => { text.paragraph(); if tag.empty { text.within = false; } }
                    b"text:s" => for _ in 0..count(&tag, "c").min(1024) { text.text.push(' '); },
                    b"text:tab" => text.text.push('\t'),
                    b"text:line-break" => text.text.push('\n'),
                    b"text:a" => note(&mut self.left, "links"),
                    b"table:table" => { note(&mut self.left, "tables in cells"); if !tag.empty { skip(reader, tag.name); } }
                    b"text:span" => if tag.attribute("style-name").is_some() { note(&mut self.left, "texts of several looks"); },
                    _ => { self.other(reader, &tag); }
                },
            }
        }
    }

    // What the cell has, and the kind of its value.
    fn cell<'a>(&mut self, tag: &Tag<'a>, text: Text, at: At) -> (Content, Option<&'a str>) {
        let kind = said(tag, "value-type");
        let wrong = tag.attributes().any(|(name, value)| name == b"calcext:value-type" && value == b"error");
        let number = |name: &str| said(tag, name).and_then(|value| value.trim().parse::<f64>().ok()).map(Value::number);
        let value = match kind {
            _ if wrong => Error::at_start(text.text.trim()).map(Value::Error),
            Some("float" | "percentage" | "currency") => number("value"),
            Some("date") => said(tag, "date-value").and_then(read_date).map(Value::Number),
            Some("time") => said(tag, "time-value").and_then(read_time).map(Value::Number),
            Some("boolean") => said(tag, "boolean-value").map(|value| Value::Logical(value == "true")),
            Some("string") => tag.attribute("string-value").map(|_| Value::text(&owned(tag, "string-value"))),
            _ => None,
        };
        let value = value.unwrap_or(if text.paragraphs > 0 || kind == Some("string") { Value::text(&text.text) } else { Value::Empty });
        let Some(_) = tag.attribute("formula") else { return (Content::Value(value), kind) };
        let line = owned(tag, "formula");
        // The formula's grammar is named before it; one without a name is of an older ODF, nearly the same.
        let formula = match line.split_once('=') { Some((grammar, formula)) if matches!(grammar, "of:" | "oooc:" | "") => Formula::read(formula, at, &self.book, Way::File).ok(), _ => None };
        match formula {
            Some(Formula { expression: Expression::Error(error), .. }) => (Content::Value(Value::Error(error)), None),
            // LibreOffice's way to keep a truth.
            Some(Formula { expression: Expression::Logical(value), .. }) => (Content::Value(Value::Logical(value)), None),
            Some(formula) => {
                if formula.expression.has_unknown() { note(&mut self.left, "values of formulas with functions calc has not"); }
                (Content::Formula(Rc::new(formula)), kind)
            }
            None => { note(&mut self.left, "formulas calc cannot read, kept as their values"); (Content::Value(value), kind) }
        }
    }
}

// One more area for a style with conditions; files name them from the left to the right, row by row.
fn map(all: &mut BTreeMap<Rc<str>, Vec<Area>>, name: &Rc<str>, area: Area) {
    if !all.contains_key(name) { all.insert(name.clone(), Vec::new()); }
    let Some(areas) = all.get_mut(name) else { return };
    match areas.last_mut() {
        Some(last) if last.rows == area.rows && last.columns.1 + 1 == area.columns.0 => last.columns.1 = area.columns.1,
        Some(last) if last.columns == area.columns && last.rows.1 + 1 == area.rows.0 => last.rows.1 = area.rows.1,
        _ => areas.push(area),
    }
}

/// `2026-12-24`, `2026-12-24T18:30:00.5` as a number.
pub(crate) fn read_date(text: &str) -> Option<f64> {
    let (date, time) = match text.trim().trim_end_matches('Z').split_once('T') { Some((date, time)) => (date, Some(time)), None => (text.trim(), None) };
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let day = dates::day(parts.next()??, parts.next()??, parts.next()??)?;
    let Some(time) = time else { return Some(day as f64) };
    let mut parts = time.splitn(3, ':').map(|part| part.parse::<f64>().ok());
    let (hours, minutes, seconds) = (parts.next()??, parts.next()??, parts.next().flatten().unwrap_or(0.0));
    Some(day as f64 + dates::of_day(hours, minutes, seconds))
}
/// `PT18H30M00S` as a part of a day.
fn read_time(text: &str) -> Option<f64> {
    let (minus, mut left) = match text.trim().strip_prefix('-') { Some(rest) => (true, rest), None => (false, text.trim()) };
    left = left.strip_prefix('P')?;
    let (mut seconds, mut of_day) = (0.0, false);
    while !left.is_empty() {
        if let Some(rest) = left.strip_prefix('T') { of_day = true; left = rest; continue; }
        let end = left.find(|c: char| c.is_ascii_alphabetic())?;
        let number: f64 = left[..end].replace(',', ".").parse().ok()?;
        seconds += number * match (&left[end..end + 1], of_day) { ("D", false) => 86_400.0, ("H", true) => 3600.0, ("M", true) => 60.0, ("S", true) => 1.0, _ => return None };
        left = &left[end + 1..];
    }
    Some(if minus { -seconds } else { seconds } / 86_400.0)
}

// The columns and rows that stay on the screen, and where the cursor was.
fn settings_of(bytes: &[u8], book: &mut Book) -> At {
    let mut reader = Reader::new(bytes);
    let (mut tables, mut sheet, mut item) = (false, None::<u32>, String::new());
    let mut all: BTreeMap<u32, BTreeMap<String, u32>> = BTreeMap::new();
    let mut active = String::new();
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match (local(tag.name), said(&tag, "name")) {
                (b"config-item-map-named", Some(name)) => tables = name == "Tables",
                (b"config-item-map-entry", Some(_)) if tables => sheet = Names::sheet(book, &owned(&tag, "name")),
                (b"config-item", Some(name)) => item = name.into(),
                _ => {}
            },
            Event::End(name) => match local(name) { b"config-item-map-named" => tables = false, b"config-item-map-entry" => sheet = None, b"config-item" => item.clear(), _ => {} },
            Event::Text(text) => {
                let Ok(text) = core::str::from_utf8(text) else { continue };
                if item == "ActiveTable" { unescape(text, &mut active); } else if let (Some(sheet), Ok(number), false) = (sheet, text.trim().parse(), item.is_empty()) { all.entry(sheet).or_default().insert(item.clone(), number); }
            }
            Event::Data(_) => {}
        }
    }
    for (&sheet, items) in &all {
        // 2: they stay where they are; 1: two parts that scroll each on its own.
        let frozen = |side: &str, size: u32| if items.get(&format!("{}SplitMode", side)) == Some(&2) { items.get(&format!("{}SplitPosition", side)).map_or(0, |&at| at.min(size - 1)) } else { 0 };
        let frozen = (frozen("Horizontal", COLUMNS), frozen("Vertical", ROWS));
        if frozen != (0, 0) { let mut look = book.sheet(sheet).map(|sheet| sheet.look.clone()).unwrap_or_default(); look.frozen = frozen; book.set_look(sheet, look); }
    }
    let sheet = Names::sheet(book, &active).unwrap_or(book.sheets()[0]);
    let place = |item: &str, size: u32| all.get(&sheet).and_then(|items| items.get(item)).map_or(0, |&at| at.min(size - 1));
    At { sheet, column: place("CursorPositionX", COLUMNS), row: place("CursorPositionY", ROWS) }
}

// --- Writing ---

const SPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\" xmlns:calcext=\"urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.3\"";
const FIRST: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

type Out = crate::deflate::Archive;

/// The book as a file; `at` is the cursor's cell, `when` the time its parts are given.
pub fn write(book: &Book, at: At, when: Option<((u32, u32, u32), u32)>) -> Vec<u8> {
    let mut out = Out::new(when);
    // First and not packed, so that the kind of the file is at a known place of it.
    out.file("mimetype", false);
    out.write(KIND.as_bytes());
    out.file("META-INF/manifest.xml", true);
    let charts = Charts::of(book);
    let _ = write!(out, "{}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"{}\"/>", FIRST, KIND);
    for name in ["content.xml", "styles.xml", "settings.xml", "meta.xml"] { let _ = write!(out, "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"text/xml\"/>", name); }
    for (object, _, parts) in &charts.0 {
        let _ = write!(out, "<manifest:file-entry manifest:full-path=\"{}/\" manifest:version=\"1.3\" manifest:media-type=\"{}\"/>", object, ods_charts::KIND);
        for (name, _) in parts { let _ = write!(out, "<manifest:file-entry manifest:full-path=\"{}/{}\" manifest:media-type=\"text/xml\"/>", object, name); }
    }
    out.write(b"</manifest:manifest>");
    out.file("meta.xml", true);
    let _ = write!(out, "{}<office:document-meta {}><office:meta><meta:generator>MIND Core calc</meta:generator></office:meta></office:document-meta>", FIRST, SPACES);
    out.file("styles.xml", true);
    let (language, country) = if book.locale.russian { ("ru", "RU") } else { ("en", "US") };
    let mut usual = String::new();
    cell_styles::write(book.face(0), &book.usual, &Face::default(), &mut usual);
    let looks = conditions::Names::of(book);
    let _ = write!(out, "{}<office:document-styles {}><office:styles><style:default-style style:family=\"table-cell\"><style:text-properties fo:language=\"{}\" fo:country=\"{}\"/></style:default-style><number:number-style style:name=\"N0\"><number:number number:min-integer-digits=\"1\"/></number:number-style><style:style style:name=\"Default\" style:family=\"table-cell\">{}</style:style>{}</office:styles></office:document-styles>", FIRST, SPACES, language, country, usual, looks.styles(book));
    out.file("settings.xml", true);
    settings(book, at, &mut out);
    out.file("content.xml", true);
    content(book, &looks, &charts, &mut out);
    for (object, _, parts) in &charts.0 { for (name, bytes) in parts { out.file(&format!("{}/{}", object, name), true); out.write(bytes); } }
    out.finish()
}

/// The charts' objects: the directory of each, the chart by its number, and its parts.
struct Charts(Vec<(String, u32, Vec<(&'static str, Vec<u8>)>)>);
impl Charts {
    fn of(book: &Book) -> Self {
        let charts = book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).flat_map(|sheet| &sheet.look.charts);
        Self(charts.filter_map(|chart| Some((chart.id, ods_charts::write(chart, book)?))).zip(1..).map(|((id, parts), number)| (format!("Object {}", number), id, parts)).collect())
    }
    // The frames over a sheet: those in a cell with its row and column, by rows, and those in none.
    fn frames(&self, sheet: &crate::book::Sheet) -> (Vec<((u32, u32), String)>, String) {
        let (mut within, mut over) = (Vec::new(), String::new());
        for chart in &sheet.look.charts {
            let Some((object, ..)) = self.0.iter().find(|(_, id, _)| *id == chart.id) else { continue };
            let Place { cell, offset, size } = chart.place;
            let frame = format!("<draw:frame draw:style-name=\"chart\" draw:name=\"{}\" svg:x=\"{:.4}in\" svg:y=\"{:.4}in\" svg:width=\"{:.4}in\" svg:height=\"{:.4}in\"><draw:object xlink:href=\"./{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>", escape(&chart.name), offset.0, offset.1, size.0, size.1, object);
            match cell { Some((column, row)) => within.push(((row, column), frame)), None => over += &frame }
        }
        within.sort_by_key(|(at, _)| *at);
        (within, over)
    }
}

fn settings(book: &Book, at: At, out: &mut Out) {
    let _ = write!(out, "{}<office:document-settings {}><office:settings><config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item config:name=\"ViewId\" config:type=\"string\">view1</config:config-item><config:config-item-map-named config:name=\"Tables\">", FIRST, SPACES);
    for &sheet in book.sheets() {
        let Some(held) = book.sheet(sheet) else { continue };
        let (columns, rows) = held.look.frozen;
        let cursor = if sheet == at.sheet { (at.column, at.row) } else { (0, 0) };
        let mut items = Vec::from([("CursorPositionX", "int", cursor.0), ("CursorPositionY", "int", cursor.1)]);
        if (columns, rows) != (0, 0) {
            // The part the cursor is in: 0 and 1 above the line, 2 and 3 under it.
            let part = 2 + (columns > 0) as u32;
            items.extend([("HorizontalSplitMode", "short", if columns > 0 { 2 } else { 0 }), ("VerticalSplitMode", "short", if rows > 0 { 2 } else { 0 }), ("HorizontalSplitPosition", "int", columns), ("VerticalSplitPosition", "int", rows), ("ActiveSplitRange", "short", part), ("PositionLeft", "int", 0), ("PositionRight", "int", columns), ("PositionTop", "int", 0), ("PositionBottom", "int", rows)]);
        }
        let _ = write!(out, "<config:config-item-map-entry config:name=\"{}\">", escape(&held.name));
        for (name, kind, value) in items { let _ = write!(out, "<config:config-item config:name=\"{}\" config:type=\"{}\">{}</config:config-item>", name, kind, value); }
        out.write(b"</config:config-item-map-entry>");
    }
    let _ = write!(out, "</config:config-item-map-named><config:config-item config:name=\"ActiveTable\" config:type=\"string\">{}</config:config-item></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>", escape(book.sheet(at.sheet).map_or("", |sheet| &sheet.name)));
}

/// What a style's numbers are in a file.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Number, Share, Date, Time }

fn content(book: &Book, looks: &conditions::Names, charts: &Charts, out: &mut Out) {
    let _ = write!(out, "{}<office:document-content {}><office:automatic-styles>", FIRST, SPACES);
    // The widths columns have, each a style.
    let mut widths: Vec<u16> = book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).flat_map(|sheet| sheet.look.widths.values().copied()).filter(|&width| width != 0).chain([WIDTH]).collect();
    widths.sort_unstable();
    widths.dedup();
    for width in widths { let _ = write!(out, "<style:style style:name=\"co{}\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{:.4}in\"/></style:style>", width, width as f64 / PER_INCH); }
    let mut kinds = Vec::new();
    // Each format once, by the number of the first style that has it.
    let mut formats: BTreeMap<&str, usize> = BTreeMap::from([(GENERAL, 0)]);
    for (number, style) in book.styles().iter().enumerate() {
        let format = style.parsed();
        kinds.push(kind_of(format));
        if number == 0 { continue; }
        let mut text = String::new();
        let first = *formats.entry(&*style.format).or_insert(number);
        if first == number { number_styles::write(format, &format!("N{}", number), &mut text); }
        text += &format!("<style:style style:name=\"ce{}\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"N{}\">", number, first);
        cell_styles::write(&style.face, &style.face.kept, book.face(0), &mut text);
        let _ = write!(out, "{}</style:style>", text);
    }
    if !charts.0.is_empty() { out.write(b"<style:style style:name=\"chart\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"/></style:style>"); }
    out.write(b"</office:automatic-styles><office:body><office:spreadsheet><table:calculation-settings table:case-sensitive=\"false\" table:automatic-find-labels=\"false\" table:use-regular-expressions=\"false\" table:use-wildcards=\"true\"/>");
    for &sheet in book.sheets() { table(book, sheet, &kinds, looks, charts, out); }
    let mut names = book.names().peekable();
    if names.peek().is_some() {
        out.write(b"<table:named-expressions>");
        let first = book.sheet(book.sheets()[0]).map_or(String::new(), |sheet| escape(&file_prefix(&sheet.name)));
        for (name, area) in names {
            let cells = area.ok().and_then(|area| address(book, area));
            let _ = match cells {
                Some(cells) => write!(out, "<table:named-range table:name=\"{}\" table:base-cell-address=\"{}.$A$1\" table:cell-range-address=\"{}\"/>", escape(name), first, escape(&cells)),
                None => write!(out, "<table:named-expression table:name=\"{}\" table:base-cell-address=\"{}.$A$1\" table:expression=\"of:=#REF!\"/>", escape(name), first),
            };
        }
        out.write(b"</table:named-expressions>");
    }
    let filters: Vec<_> = book.sheets().iter().enumerate().filter_map(|(index, &number)| { let filter = book.sheet(number)?.look.filter.as_ref()?; Some((index, number, filter, address(book, Area { sheet: number, columns: filter.columns, rows: filter.rows })?)) }).collect();
    if !filters.is_empty() {
        out.write(b"<table:database-ranges>");
        // The names LibreOffice gives to a sheet's own filter.
        for (index, sheet_number, filter, cells) in filters { let _ = write!(out, "<table:database-range table:name=\"__Anonymous_Sheet_DB__{}\" table:target-range-address=\"{}\" table:display-filter-buttons=\"true\">{}</table:database-range>", index, escape(&cells), filters::write(filter, sheet_number, book)); }
        out.write(b"</table:database-ranges>");
    }
    out.write(b"</office:spreadsheet></office:body></office:document-content>");
}

fn kind_of(format: &Format) -> Kind {
    let has = |what: fn(&Piece) -> bool| format.parts.iter().any(|part| part.pieces.iter().any(what));
    if format.is_date() { if has(|piece| matches!(piece, Piece::Year(_) | Piece::Month(_) | Piece::Day(_))) { Kind::Date } else { Kind::Time } } else if has(|piece| *piece == Piece::Percent) { Kind::Share } else { Kind::Number }
}

/// `$Sheet2.$A$1:.$C$3`.
fn address(book: &Book, area: Area) -> Option<String> {
    let mut out = file_prefix(book.sheet_name(area.sheet)?);
    let corner = |column: u32, row: u32| format!(".${}${}", crate::formula::column_name(column), row + 1);
    out += &corner(area.columns.0, area.rows.0);
    if area.single().is_none() { out.push(':'); out += &corner(area.columns.1, area.rows.1); }
    Some(out)
}

fn repeated(what: &str, times: u32) -> String { if times > 1 { format!(" table:number-{}-repeated=\"{}\"", what, times) } else { String::new() } }

fn table(book: &Book, number: u32, kinds: &[Kind], looks: &conditions::Names, charts: &Charts, out: &mut Out) {
    let Some(sheet) = book.sheet(number) else { return };
    let _ = write!(out, "<table:table table:name=\"{}\">", escape(&sheet.name));
    let (frames, over) = charts.frames(sheet);
    if !over.is_empty() { let _ = write!(out, "<table:shapes>{}</table:shapes>", over); }
    let (columns, rows) = sheet.used();
    let columns = columns.max(sheet.look.widths.last_key_value().map_or(0, |(&last, _)| last + 1)).max(1);
    // With a look all columns are said: LibreOffice has those after the last look as it does.
    let columns = if sheet.look.columns.is_empty() { columns } else { COLUMNS };
    let mut at = 0;
    while at < columns {
        let (width, style) = (sheet.look.width(at), sheet.look.columns.at(at));
        let times = (at..columns).take_while(|&column| sheet.look.width(column) == width && sheet.look.columns.at(column) == style).count() as u32;
        let _ = write!(out, "<table:table-column table:style-name=\"co{}\"{}{} table:default-cell-style-name=\"{}\"/>", if width == 0 { WIDTH } else { width }, repeated("columns", times), if width == 0 { " table:visibility=\"collapse\"" } else { "" }, name_of(style.unwrap_or(0)));
        at += times;
    }
    // Each column's cells from the row being written on.
    let mut held: Vec<_> = sheet.columns_in((0, COLUMNS - 1)).map(|(column, cells)| (column, cells.iter().peekable())).collect();
    let look = &sheet.look;
    let rows = rows.max(look.hidden.last().map_or(0, |last| last + 1)).max(look.filtered.runs().last().map_or(0, |run| run.1 + 1)).max(look.rows.used()).max(frames.last().map_or(0, |((row, _), _)| row + 1)).max(1);
    let mut frames = frames.into_iter().peekable();
    let mut here: Vec<(u32, Option<&crate::book::Cell>, String)> = Vec::new();
    let hidden = |row: u32| if look.filtered.has(row) { " table:visibility=\"filter\"" } else if look.hidden.contains(&row) { " table:visibility=\"collapse\"" } else { "" };
    // Of a row with a look of its own all cells say it, to the last: LibreOffice has it so, and reads no other way.
    let plain = |own: Option<u16>, times: u32| format!("<table:table-cell{}{}/>", own.map_or(String::new(), |style| format!(" table:style-name=\"{}\"", name_of(style))), repeated("columns", times));
    let mut row = 0;
    while row < rows {
        let how = hidden(row);
        let own = look.rows.at(row);
        let _ = write!(out, "<table:table-row{}", how);
        let next = held.iter_mut().filter_map(|(_, cells)| cells.peek().map(|(&at, _)| at)).chain(frames.peek().map(|((row, _), _)| *row)).min().unwrap_or(rows);
        if next > row {
            // Rows with nothing in them, all hidden or all not.
            let times = look.alike(row).min(next) - row;
            let _ = write!(out, "{}>{}</table:table-row>", repeated("rows", times), plain(own, if look.is_lined() { COLUMNS } else { 1 }));
            row += times;
            continue;
        }
        out.write(b">");
        let mut written = 0;
        here.extend(held.iter_mut().filter_map(|(column, cells)| Some((*column, Some(cells.next_if(|(&at, _)| at == row)?.1), String::new()))));
        // A chart may be over a cell with nothing in it.
        while let Some(((_, column), frame)) = frames.next_if(|((at, _), _)| *at == row) {
            match here.binary_search_by_key(&column, |(column, ..)| *column) { Ok(at) => here[at].2 += &frame, Err(at) => here.insert(at, (column, None, frame)) }
        }
        for (column, cell, frames) in here.drain(..) {
            if column > written { out.write(plain(own, column - written).as_bytes()); }
            written = column + 1;
            let Some(cell) = cell else { let _ = write!(out, "{}>{}</table:table-cell>", plain(own, 1).trim_end_matches("/>"), frames); continue };
            let named = cell.style != 0 || own.is_some() || look.columns.at(column).is_some();
            write_cell(book, At { sheet: number, column, row }, cell, named, kinds.get(cell.style as usize).copied().unwrap_or(Kind::Number), &frames, out);
        }
        if look.is_lined() && written < COLUMNS { out.write(plain(own, COLUMNS - written).as_bytes()); }
        out.write(b"</table:table-row>");
        row += 1;
    }
    // A column looks as it does to its last row.
    if !look.columns.is_empty() && rows < ROWS { let _ = write!(out, "<table:table-row{}>{}</table:table-row>", repeated("rows", ROWS - rows), plain(None, COLUMNS)); }
    out.write(conditions::write(book, number, looks).as_bytes());
    out.write(b"</table:table>");
}

// A style's name in our files.
fn name_of(style: u16) -> String { if style == 0 { String::from("Default") } else { format!("ce{}", style) } }

fn write_cell(book: &Book, at: At, cell: &crate::book::Cell, named: bool, kind: Kind, frames: &str, out: &mut Out) {
    out.write(b"<table:table-cell");
    if named { let _ = write!(out, " table:style-name=\"{}\"", name_of(cell.style)); }
    if let Some(formula) = &cell.formula { let _ = write!(out, " table:formula=\"of:={}\"", escape(&formula.written(at, book, Way::File))); }
    match &cell.value {
        Value::Empty => { if frames.is_empty() { out.write(b"/>"); } else { let _ = write!(out, ">{}</table:table-cell>", frames); } return; }
        Value::Number(number) => {
            let date = match kind { Kind::Date => date_text(*number).map(|text| ("date", "date-value", text)), Kind::Time => time_text(*number).map(|text| ("time", "time-value", text)), _ => None };
            let (kind, name, value) = date.unwrap_or_else(|| (if kind == Kind::Share { "percentage" } else { "float" }, "value", format!("{}", number)));
            let _ = write!(out, " office:value-type=\"{}\" office:{}=\"{}\" calcext:value-type=\"{}\">", kind, name, value, kind);
        }
        Value::Logical(value) => { let _ = write!(out, " office:value-type=\"boolean\" office:boolean-value=\"{}\" calcext:value-type=\"boolean\">", value); }
        Value::Text(_) => out.write(b" office:value-type=\"string\" calcext:value-type=\"string\">"),
        Value::Error(error) => {
            if cell.formula.is_none() { let _ = write!(out, " table:formula=\"of:={}\"", error.name()); }
            out.write(b" office:value-type=\"string\" office:string-value=\"\" calcext:value-type=\"error\">");
        }
    }
    out.write(frames.as_bytes());
    let shown;
    let text: &str = match &cell.value { Value::Text(text) => text, Value::Error(error) => error.name(), _ => { shown = book.shown(at).0; &shown } };
    for line in text.split('\n') { out.write(b"<text:p>"); paragraph(line, out); out.write(b"</text:p>"); }
    out.write(b"</table:table-cell>");
}

// Spaces that would be taken for one, or for none at an end, and tabs are elements.
fn paragraph(line: &str, out: &mut Out) {
    let mut left = line;
    while !left.is_empty() {
        let plain = left.char_indices().find(|&(at, c)| c == '\t' || c == ' ' && (at == 0 && left.len() == line.len() || left[at + 1..].starts_with(' ') || at + 1 == left.len())).map_or(left.len(), |(at, _)| at);
        out.write(escape(&left[..plain]).as_bytes());
        left = &left[plain..];
        let spaces = left.bytes().take_while(|&b| b == b' ').count();
        if spaces > 0 { let _ = write!(out, "<text:s text:c=\"{}\"/>", spaces); left = &left[spaces..]; } else if let Some(rest) = left.strip_prefix('\t') { out.write(b"<text:tab/>"); left = rest; }
    }
}

// A date or a time as ISO 8601 has it, if it says the number to its last bit.
fn date_text(number: f64) -> Option<String> {
    let day = maths::floor(number);
    if !(dates::FIRST as f64..=dates::LAST as f64).contains(&day) { return None; }
    let (year, month, of_month) = dates::date(day as i64);
    let date = format!("{:04}-{:02}-{:02}", year, month, of_month);
    if day == number { return Some(date); }
    let (hours, minutes, seconds) = parts(number - day)?;
    Some(format!("{}T{:02}:{:02}:{}", date, hours, minutes, seconds)).filter(|text| read_date(text) == Some(number))
}
fn time_text(number: f64) -> Option<String> {
    if !(0.0..1e6).contains(&number) { return None; }
    let (hours, minutes, seconds) = parts(number)?;
    Some(format!("PT{:02}H{:02}M{}S", hours, minutes, seconds)).filter(|text| read_time(text) == Some(number))
}
// Hours, minutes and seconds with their part, to a thousand-millionth.
fn parts(number: f64) -> Option<(u64, u64, String)> {
    let nanos = maths::round(number * 86_400e9) as u64;
    let (seconds, part) = (nanos / 1_000_000_000, nanos % 1_000_000_000);
    let mut text = format!("{:02}", seconds % 60);
    if part > 0 { text += format!(".{:09}", part).trim_end_matches('0'); }
    Some((seconds / 3600, seconds / 60 % 60, text))
}
