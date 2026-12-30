//! Office Open XML workbooks, `.xlsx` and its kin (ECMA-376, transitional; 259-APP-0297): a book read from one and written
//! as one.
//!
//! As with `.ods`, what `calc` has no place for is counted and told, and formulas are computed again. Of a sheet only the
//! rows are read a part at a time; the texts of all sheets stand together in a document of their own.
use crate::book::{Book, Content, Look, CELLS, SHEETS, WIDTH};
use crate::formula::{column_name, exact, office_name_of, office_prefix, Area, At, Expression, Formula, Names, Way, COLUMNS, ROWS};
use crate::number_styles::escape;
use crate::package::{note, owned, said, Files, Left, Opened};
use crate::rules::AREAS;
use crate::value::{Error, Locale, Value};
use crate::xlsx_filters::{self, Found};
use crate::xlsx_rules::{self, text, Raw};
use crate::xlsx_styles::{inner, is_true, skip, Colours, Looks, Written};
use crate::xlsx_tables::{without_tables, Table};
use crate::xml::{local, Event, Reader, Tag};
use crate::ods::{SHAPES, TOO_MANY};
use crate::{chart, maths, ods, xlsx_charts};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// How a workbook with macros, or one others are made from, is told from a plain one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sort { pub macros: bool, pub template: bool }

/// What a column has beside its characters: at the usual 8.43 characters Excel says 9.140625, which are ten of `calc`'s.
pub(crate) const MARGIN: f64 = 0.859375;
/// The days from 1900's first to 1904's, from which some workbooks count.
const YEARS_1904: f64 = 1462.0;
/// A usual width that is no more than this away from `calc`'s is taken for it.
const NEAR: u16 = 2;
/// The longest text of a cell in Excel, in characters.
const LONGEST: usize = 32_767;

const CONDITIONS: &str = "formats by conditions";

// --- The package ---

pub(crate) struct Relation { pub id: String, /** The last part of its type. */ pub kind: String, pub target: String }

/// `../styles.xml` as `from`, a document in the package, means it.
fn resolved(from: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') { Vec::new() } else { from.rsplit_once('/').map_or(Vec::new(), |(folder, _)| folder.split('/').collect()) };
    for part in target.split('/') { match part { "" | "." => {} ".." => { parts.pop(); } part => parts.push(part) } }
    parts.join("/")
}

struct Package<'a> { files: Files<'a>, /** All names, by themselves in small letters. */ names: BTreeMap<String, String> }
impl<'a> Package<'a> {
    // Some programs name a document by other letters than the archive.
    fn name(&self, name: &str) -> Option<&str> { self.names.get(&name.to_lowercase()).map(String::as_str) }
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, &'static str> { match self.name(name) { Some(name) => self.files.read(name), None => Ok(None) } }
    /// What a document of the package goes with; "" is the package itself.
    fn relations(&self, of: &str) -> Result<Vec<Relation>, &'static str> {
        let (folder, name) = of.rsplit_once('/').unwrap_or(("", of));
        let Some(bytes) = self.read(&format!("{}{}_rels/{}.rels", folder, if folder.is_empty() { "" } else { "/" }, name))? else { return Ok(Vec::new()) };
        let (mut reader, mut all) = (Reader::new(&bytes), Vec::new());
        while let Some(event) = reader.next() {
            if let Event::Start(tag) = event { if local(tag.name) == b"Relationship" && said(&tag, "TargetMode") != Some("External") { all.push(Relation { id: owned(&tag, "Id"), kind: owned(&tag, "Type").rsplit('/').next().unwrap_or("").into(), target: resolved(of, &owned(&tag, "Target")) }); } }
        }
        Ok(all)
    }
}

// --- Reading ---

/// `AB12`, with or without `$`: its column and row, from 0.
fn place(text: &str) -> Option<(u32, u32)> {
    let (mut column, mut row, mut letters) = (0u32, 0u32, true);
    for b in text.bytes().filter(|&b| b != b'$') {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' if letters => column = column.checked_mul(26)?.checked_add((b & 31) as u32)?,
            b'0'..=b'9' if column > 0 => { letters = false; row = row.checked_mul(10)?.checked_add((b - b'0') as u32)?; }
            _ => return None,
        }
    }
    (1..=COLUMNS).contains(&column).then_some(())?;
    (1..=ROWS).contains(&row).then(|| (column - 1, row - 1))
}
/// `A1:C3`, `A:C` or `1:3` on a sheet.
fn area(text: &str, sheet: u32) -> Option<Area> {
    let (from, to) = text.split_once(':').unwrap_or((text, text));
    if let (Some(from), Some(to)) = (place(from), place(to)) { return Some(Area { sheet, columns: (from.0.min(to.0), from.0.max(to.0)), rows: (from.1.min(to.1), from.1.max(to.1)) }); }
    let first = |text: &str| place(&format!("{}1", text)).map(|(column, _)| column);
    if let (Some(from), Some(to)) = (first(from), first(to)) { return Some(Area { sheet, columns: (from.min(to), from.max(to)), rows: (0, ROWS - 1) }); }
    let first = |text: &str| place(&format!("A{}", text)).map(|(_, row)| row);
    let (from, to) = (first(from)?, first(to)?);
    Some(Area { sheet, columns: (0, COLUMNS - 1), rows: (from.min(to), from.max(to)) })
}
/// An area as the rest of its sheet's document names it.
pub(crate) fn reference(area: Area) -> String {
    let first = format!("{}{}", column_name(area.columns.0), area.rows.0 + 1);
    if area.single().is_some() { first } else { format!("{}:{}{}", first, column_name(area.columns.1), area.rows.1 + 1) }
}

/// Signs XML has no place for, `_x000D_`, as themselves; a line ends with `\n` alone.
fn plain(mut text: String) -> String {
    if text.contains('\r') { text = text.replace("\r\n", "\n").replace('\r', "\n"); }
    let mut out = if text.contains("_x") {
        let (mut out, mut left) = (String::with_capacity(text.len()), text.as_str());
        while let Some(at) = left.find("_x") {
            out += &left[..at];
            let sign = left.get(at + 2..at + 6).filter(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()) && left.as_bytes().get(at + 6) == Some(&b'_')).and_then(|digits| char::from_u32(u32::from_str_radix(digits, 16).ok()?));
            match sign { Some(sign) => { out.push(sign); left = &left[at + 7..]; } None => { out += "_x"; left = &left[at + 2..]; } }
        }
        out + left
    } else { text };
    if out.contains('\r') { out = out.replace("\r\n", "\n").replace('\r', "\n"); }
    out
}

/// A text of the elements `si` and `is`, and whether its parts look different.
fn rich(reader: &mut Reader, of: &Tag) -> (String, bool) {
    let (mut out, mut several) = (String::new(), false);
    while let Some(tag) = inner(reader, of) {
        match local(tag.name) { b"t" => out += &text(reader, &tag), b"rPr" => { several = true; skip(reader, &tag); } b"rPh" => skip(reader, &tag), _ => {} }
    }
    (plain(out), several)
}

/// The texts of all sheets, by their numbers.
#[derive(Default)]
struct Texts { all: Vec<Rc<str>>, /** Those of several looks. */ rich: BTreeSet<usize> }
impl Texts {
    fn add(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        let mut reader = Reader::new(bytes);
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            if local(tag.name) != b"si" { continue; }
            let (text, several) = rich(&mut reader, &tag);
            if several { self.rich.insert(self.all.len()); }
            self.all.push(Rc::from(text));
            if self.all.len() > 2 * CELLS { return Err("the file has more texts than calc takes"); }
        }
        Ok(())
    }
}

/// The workbook's own document.
#[derive(Default)]
struct Workbook { sheets: Vec<(String, String)>, names: Vec<(String, Option<usize>, String, bool)>, since_1904: bool, active: usize }
impl Workbook {
    fn read(bytes: &[u8], left: &mut Left) -> Self {
        let (mut reader, mut book) = (Reader::new(bytes), Self::default());
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            match local(tag.name) {
                b"workbookPr" => book.since_1904 |= said(&tag, "date1904").is_some_and(is_true),
                b"workbookView" => book.active = said(&tag, "activeTab").and_then(|at| at.parse().ok()).unwrap_or(0),
                b"sheet" => { if matches!(said(&tag, "state"), Some("hidden" | "veryHidden")) { note(left, "hidden sheets, which are shown"); } book.sheets.push((owned(&tag, "name"), owned(&tag, "id"))); }
                b"definedName" => {
                    let (name, of, hidden) = (owned(&tag, "name"), said(&tag, "localSheetId").and_then(|at| at.parse().ok()), said(&tag, "hidden").is_some_and(is_true));
                    book.names.push((name, of, text(&mut reader, &tag), hidden));
                }
                b"workbookProtection" => if ["lockStructure", "lockWindows"].iter().any(|name| said(&tag, name).is_some_and(is_true)) { note(left, "protection of sheets"); },
                b"extLst" => skip(&mut reader, &tag),
                b"externalReference" => note(left, "data from other files"),
                _ => {}
            }
        }
        book
    }
}

/// Whether an archive is a workbook of this kind, or another document of the same family.
pub fn is(bytes: &[u8]) -> bool { Files::open(bytes, "").is_ok_and(|files| files.archive.entries().any(|entry| entry.name.eq_ignore_ascii_case("[Content_Types].xml") || entry.name.eq_ignore_ascii_case("xl/workbook.xml"))) }

/// The book in the file's bytes.
pub fn read(bytes: &[u8], locale: Locale) -> Result<Opened, &'static str> {
    let files = Files::open(bytes, "this is no whole .xlsx file")?;
    let names = files.archive.entries().map(|entry| (entry.name.to_lowercase(), String::from(entry.name))).collect();
    let package = Package { files, names };
    let main = package.relations("")?.into_iter().find(|relation| relation.kind == "officeDocument").map(|relation| relation.target).filter(|name| package.name(name).is_some()).unwrap_or_else(|| "xl/workbook.xml".into());
    if main.ends_with(".bin") { return Err("a binary Excel file, .xlsb: calc reads .xlsx"); }
    let mut left = Left::new();
    let workbook = Workbook::read(&package.read(&main)?.ok_or("this is no .xlsx file")?, &mut left);
    if workbook.sheets.is_empty() { return Err("this is no spreadsheet"); }
    if package.name("xl/vbaProject.bin").is_some() { note(&mut left, "macros"); }
    let relations = package.relations(&main)?;
    let one = |kind: &str| relations.iter().find(|relation| relation.kind == kind).map(|relation| relation.target.as_str());

    // The sheets with cells, by their numbers among all; the others are drawn.
    let mut parts: Vec<Option<&str>> = Vec::new();
    for (_, id) in &workbook.sheets {
        let relation = relations.iter().find(|relation| relation.id == *id);
        match relation { Some(relation) if relation.kind == "worksheet" => parts.push(Some(&relation.target)), _ => { note(&mut left, "sheets that are a chart or a dialog"); parts.push(None); } }
    }
    let named: Vec<&str> = workbook.sheets.iter().zip(&parts).filter(|(_, part)| part.is_some()).map(|((name, _), _)| name.as_str()).collect();
    if named.len() > SHEETS { return Err("the file has more sheets than calc takes"); }
    let mut book = Book::new(named.first().ok_or("the file has no sheets")?, locale);
    for name in &named[1..] { book.add_read_sheet(name); }

    let mut colours = Colours::new();
    if let Some(theme) = one("theme").map(|name| package.read(name)).transpose()?.flatten() { colours.theme(&theme); }
    let looks = match one("styles").map(|name| package.read(name)).transpose()?.flatten() { Some(styles) => Looks::read(&styles, &mut colours, locale), None => Looks::none() };
    let mut texts = Texts::default();
    if let Some(name) = one("sharedStrings").and_then(|name| package.name(name)) { package.files.parts(name, b"si", &mut |part| texts.add(part))?; }
    looks.begin(&mut book);
    book.loading = true;

    let mut read = Read { book, looks, colours, texts, left, tables: Vec::new(), drawings: Vec::new(), cursors: BTreeMap::new(), value: String::new(), cells: 0, since_1904: workbook.since_1904 };
    // The tables first: a formula may name one of a sheet that comes after it.
    let mut own = Vec::new();
    for (sheet, part) in parts.iter().flatten().enumerate() { own.push(read.around(&package, sheet as u32, part)?); }
    for ((sheet, part), filter) in parts.iter().flatten().enumerate().zip(own) {
        let name = package.name(part).ok_or("the file is damaged")?;
        let mut state = Sheet::new(sheet as u32);
        package.files.parts(name, b"row", &mut |part| read.part(&mut state, part))?;
        state.found = state.found.or(filter);
        read.laid(state);
    }
    // The book's numbers of the sheets that have cells.
    let numbers: Vec<Option<u32>> = parts.iter().scan(0, |next, part| Some(part.map(|_| { *next += 1; *next - 1 }))).collect();
    read.named(&workbook.names, &numbers);
    // Last what is over the sheets: a chart may ask for the cells of any, by a name too.
    for (sheet, part) in core::mem::take(&mut read.drawings) { read.drawing(&package, sheet, &part)?; }
    let Read { mut book, left, cursors, .. } = read;
    let sheet = numbers.get(workbook.active).copied().flatten().unwrap_or(book.sheets()[0]);
    let (column, row) = cursors.get(&sheet).copied().unwrap_or((0, 0));
    let at = At { sheet, column, row };
    book.compute();
    Ok(Opened { book, left, at })
}

struct Read { book: Book, looks: Looks, colours: Colours, texts: Texts, left: Left, tables: Vec<Table>, /** Those over the sheets, by their names in the package. */ drawings: Vec<(u32, String)>, /** Each sheet's cell with the cursor. */ cursors: BTreeMap<u32, (u32, u32)>, /** The last value read, kept for its room. */ value: String, cells: usize, since_1904: bool }

/// A sheet being read.
struct Sheet { number: u32, /** But for its columns' and rows' styles, which the book has at once. */ look: Look, /** The next row, and the next column in it. */ row: u32, column: u32, /** Formulas that several cells share. */ shared: BTreeMap<u32, Rc<Formula>>, usual: u16, grouped: bool, pane: String, found: Option<Found>, rules: Vec<Raw>, /** Those of Excel's extension. */ more: Vec<Raw> }
impl Sheet { fn new(number: u32) -> Self { Self { number, look: Look::default(), row: 0, column: 0, shared: BTreeMap::new(), usual: WIDTH, grouped: false, pane: String::new(), found: None, rules: Vec::new(), more: Vec::new() } } }

/// A formula of a cell as the file has it.
#[derive(Default)]
struct Told { text: String, kind: String, shared: Option<u32> }

impl Read {
    // What goes with a sheet: its tables are kept, the rest is told. The filter is that of its first table with one.
    fn around(&mut self, package: &Package, sheet: u32, part: &str) -> Result<Option<Found>, &'static str> {
        let mut filter = None;
        for relation in package.relations(part)? {
            let count = |names: &[&[u8]]| -> Result<usize, &'static str> {
                let Some(bytes) = package.read(&relation.target)? else { return Ok(0) };
                let (mut reader, mut count) = (Reader::new(&bytes), 0);
                while let Some(event) = reader.next() { if let Event::Start(tag) = event { count += names.contains(&local(tag.name)) as usize; } }
                Ok(count)
            };
            let (what, times) = match relation.kind.as_str() {
                "comments" => ("notes", count(&[b"comment"])?),
                "drawing" => { self.drawings.push((sheet, relation.target)); continue; }
                "pivotTable" => ("pivot tables", 1), "ctrlProp" | "control" => ("forms", 1), "oleObject" | "package" | "image" => (SHAPES, 1), "queryTable" => ("data from other files", 1), "slicer" | "timeline" => ("filters as buttons", 1),
                "table" => {
                    let Some(bytes) = package.read(&relation.target)? else { continue };
                    if let Some(table) = Table::read(&bytes, self.book.sheet_name(sheet).unwrap_or(""), &|text| area(text, sheet)) { self.tables.push(table); }
                    let mut reader = Reader::new(&bytes);
                    while let Some(event) = reader.next() { if let Event::Start(tag) = event { if local(tag.name) == b"autoFilter" { let found = xlsx_filters::read(&mut reader, &tag); if filter.is_none() { filter = Some(found); } else if found.has_tests() { note(&mut self.left, FILTERS); } } } }
                    ("names and looks of tables", 1)
                }
                _ => continue,
            };
            for _ in 0..times { note(&mut self.left, what); }
        }
        Ok(filter)
    }

    // What is drawn over a sheet: its charts, and the rest is told.
    fn drawing(&mut self, package: &Package, sheet: u32, part: &str) -> Result<(), &'static str> {
        let Some(bytes) = package.read(part)? else { return Ok(()) };
        let (frames, newer, others) = xlsx_charts::placed(&bytes, &package.relations(part)?, sheet, &self.book);
        for _ in 0..newer { note(&mut self.left, xlsx_charts::OTHERS); }
        for _ in 0..others { note(&mut self.left, SHAPES); }
        for mut frame in frames {
            if frame.name.is_empty() { frame.name = format!("Chart {}", self.book.sheet(sheet).map_or(0, |held| held.look.charts.len()) + 1); }
            let Some(document) = package.read(&frame.object)? else { note(&mut self.left, SHAPES); continue };
            let mut beside = Vec::new();
            for relation in package.relations(&frame.object)? { if let (Some(kind), Some(bytes)) = (xlsx_charts::BESIDE.iter().find(|kind| kind.0 == relation.kind), package.read(&relation.target)?) { beside.push((kind.0, bytes)); } }
            let chart = xlsx_charts::read(&document, beside, &frame, &self.book, &self.colours);
            match (chart, self.book.sheet_mut(sheet)) {
                (Some(Ok((chart, lost))), Some(held)) if held.look.charts.len() < chart::CHARTS => { held.look.charts.push(Rc::new(chart)); for what in lost { note(&mut self.left, what); } }
                (Some(Ok(_)), _) => note(&mut self.left, TOO_MANY),
                (Some(Err(why)), _) => note(&mut self.left, why),
                (None, _) => note(&mut self.left, SHAPES),
            }
        }
        Ok(())
    }

    // A part of a sheet's document, to the end of one of its rows.
    fn part(&mut self, sheet: &mut Sheet, bytes: &[u8]) -> Result<(), &'static str> {
        let mut reader = Reader::new(bytes);
        while let Some(event) = reader.next() {
            let tag = match event { Event::Start(tag) => tag, Event::End(name) => { if local(name) == b"row" { sheet.row += 1; } continue; } _ => continue };
            let number = |name: &str| said(&tag, name).and_then(|number| number.parse::<u32>().ok());
            let is = |name: &str| said(&tag, name).is_some_and(is_true);
            match local(tag.name) {
                b"c" => self.cell(sheet, &mut reader, &tag)?,
                b"row" => {
                    if let Some(row) = number("r").and_then(|row| row.checked_sub(1)) { sheet.row = row; }
                    sheet.column = 0;
                    if sheet.row >= ROWS { return Err("the file has more rows than calc takes"); }
                    if is("hidden") { sheet.look.hidden.insert(sheet.row); }
                    if is("customHeight") { note(&mut self.left, "heights of rows"); }
                    sheet.grouped |= number("outlineLevel").is_some_and(|level| level > 0);
                    if is("customFormat") { let style = self.looks.style(number("s").unwrap_or(0) as usize, &mut self.book); if let Some(held) = self.book.sheet_mut(sheet.number) { held.look.line_rows((sheet.row, sheet.row), style); } }
                    if tag.empty { sheet.row += 1; }
                }
                b"tabColor" => note(&mut self.left, "colours of sheets' names"),
                b"sheetFormatPr" => if let Some(width) = said(&tag, "defaultColWidth").and_then(characters) { sheet.usual = width; },
                b"pane" => {
                    let lines = |name: &str, most: u32| said(&tag, name).and_then(|count| count.parse::<f64>().ok()).filter(|_| matches!(said(&tag, "state"), Some("frozen" | "frozenSplit"))).map_or(0, |count| (count.clamp(0.0, most as f64 - 1.0)) as u32);
                    sheet.look.frozen = (lines("xSplit", COLUMNS), lines("ySplit", ROWS));
                    sheet.pane = owned(&tag, "activePane");
                }
                b"selection" => if sheet.pane.is_empty() || said(&tag, "pane") == Some(&sheet.pane) { if let Some(at) = said(&tag, "activeCell").and_then(place) { self.cursors.insert(sheet.number, at); } },
                b"col" => {
                    let (Some(first), Some(last)) = (number("min").and_then(|first| first.checked_sub(1)), number("max").and_then(|last| last.checked_sub(1))) else { continue };
                    let last = last.min(COLUMNS - 1);
                    if first > last { continue; }
                    let width = if is("hidden") { 0 } else { said(&tag, "width").filter(|_| said(&tag, "customWidth").is_none_or(is_true)).and_then(characters).unwrap_or(sheet.usual) };
                    // Those up to the last there is are the same as the usual ones.
                    if width != WIDTH && !(last == COLUMNS - 1 && width != 0 && width.abs_diff(WIDTH) <= NEAR) { for column in first..=last { sheet.look.widths.insert(column, width); } }
                    sheet.grouped |= number("outlineLevel").is_some_and(|level| level > 0);
                    let style = self.looks.style(number("style").unwrap_or(0) as usize, &mut self.book);
                    if let Some(held) = self.book.sheet_mut(sheet.number) { held.look.line_columns((first, last), style); }
                }
                b"sheetProtection" => if is("sheet") { note(&mut self.left, "protection of sheets") },
                b"autoFilter" => sheet.found = Some(xlsx_filters::read(&mut reader, &tag)),
                b"mergeCell" => note(&mut self.left, "merged cells"),
                b"hyperlink" => note(&mut self.left, "links"),
                b"dataValidation" => { note(&mut self.left, "checks of what is typed"); skip(&mut reader, &tag); }
                b"sparklineGroup" => { note(&mut self.left, "charts in cells"); skip(&mut reader, &tag); }
                b"scenario" => { note(&mut self.left, "scenarios"); skip(&mut reader, &tag); }
                b"customSheetViews" | b"AlternateContent" => skip(&mut reader, &tag),
                b"conditionalFormatting" => xlsx_rules::read(&mut reader, &tag, &self.looks.paints, &self.colours, if tag.name.starts_with(b"x14:") { &mut sheet.more } else { &mut sheet.rules }),
                _ => {}
            }
        }
        Ok(())
    }

    fn cell(&mut self, sheet: &mut Sheet, reader: &mut Reader, of: &Tag) -> Result<(), &'static str> {
        let (mut place_of, mut style, mut kind) = (None, 0, "n");
        for (name, value) in of.attributes() {
            let value = core::str::from_utf8(value).unwrap_or("");
            match name { b"r" => place_of = place(value), b"s" => style = value.parse().unwrap_or(0), b"t" => kind = value, _ => {} }
        }
        // A cell without a place is the next one.
        let (column, row) = place_of.unwrap_or((sheet.column, sheet.row));
        sheet.column = column + 1;
        let mut value = core::mem::take(&mut self.value);
        value.clear();
        let (mut has, mut told) = (false, None);
        let mut several = false;
        while let Some(tag) = inner(reader, of) {
            match local(tag.name) {
                b"v" => { has = true; into(reader, &tag, &mut value); }
                b"f" => told = Some(Told { kind: owned(&tag, "t"), shared: said(&tag, "si").and_then(|number| number.parse().ok()), text: text(reader, &tag) }),
                b"is" => { has = true; (value, several) = rich(reader, &tag); kind = "inlineStr"; }
                _ => skip(reader, &tag),
            }
        }
        if column >= COLUMNS || row >= ROWS { self.value = value; return Ok(()); }
        let at = At { sheet: sheet.number, column, row };
        let content = match kind {
            _ if !has => Value::Empty,
            "s" => match value.trim().parse::<usize>().ok().and_then(|at| Some((at, self.texts.all.get(at)?))) { Some((at, text)) => { several = self.texts.rich.contains(&at); Value::Text(text.clone()) } None => Value::Empty },
            "b" => Value::Logical(is_true(value.trim())),
            "e" => Error::at_start(value.trim()).map_or_else(|| Value::text(&value), Value::Error),
            "str" => Value::text(&plain(value.clone())), "inlineStr" => Value::text(&value),
            "d" => ods::read_date(&value).map_or_else(|| Value::text(&value), Value::Number),
            _ => value.trim().parse::<f64>().map_or_else(|_| Value::text(&value), Value::number),
        };
        self.value = value;
        if several { note(&mut self.left, "texts of several looks"); }
        let mut to = self.looks.style(style, &mut self.book);
        let content = match told { Some(told) => self.formula(sheet, told, at, content), None => Content::Value(content) };
        let content = match content {
            Content::Value(Value::Empty) => {
                // Only its look.
                if self.book.style_number(at) != to { self.count(1)?; self.book.set_style(at, to); }
                return Ok(());
            }
            Content::Value(Value::Number(number)) if self.since_1904 && self.book.styles()[to as usize].is_date() => { note(&mut self.left, "days counted from 1904, which are counted from 1900 here"); Content::Value(Value::Number(number + YEARS_1904)) }
            content => content,
        };
        if kind == "d" && !self.book.styles()[to as usize].is_date() { to = self.book.with_format(to, self.book.date_format()).unwrap_or(to); }
        self.count(1)?;
        self.looks.told(style, &mut self.left);
        self.book.set(at, content);
        self.book.set_style(at, to);
        Ok(())
    }
    fn count(&mut self, cells: usize) -> Result<(), &'static str> { self.cells += cells; if self.cells > CELLS { Err("the file has more cells than calc takes") } else { Ok(()) } }

    // The formula, or the value it had where there is none like it here.
    fn formula(&mut self, sheet: &mut Sheet, told: Told, at: At, value: Value) -> Content {
        const UNREAD: &str = "formulas calc cannot read, kept as their values";
        match &*told.kind { "array" => note(&mut self.left, "formulas over several cells"), "dataTable" => { note(&mut self.left, "tables of a formula's values"); return Content::Value(value); } _ => {} }
        let shared = told.shared.filter(|_| told.kind == "shared");
        let formula = if told.text.trim().is_empty() {
            match shared.and_then(|number| sheet.shared.get(&number)) { Some(formula) => Ok(formula.clone()), None if shared.is_none() => return Content::Value(value), None => Err(()) }
        } else {
            let text = plain(told.text);
            let text = if text.contains('[') { without_tables(&text, at.row, &self.tables) } else { Some(text) };
            text.and_then(|text| Formula::read(text.trim().trim_start_matches('='), at, &self.book, Way::Office).ok()).map(Rc::new).ok_or(())
        };
        let Ok(formula) = formula else { note(&mut self.left, UNREAD); return Content::Value(value) };
        if let Some(number) = shared { sheet.shared.entry(number).or_insert_with(|| formula.clone()); }
        match formula.expression {
            // One that is only a value is one, as in an `.ods`.
            Expression::Error(error) => Content::Value(Value::Error(error)),
            Expression::Logical(value) => Content::Value(Value::Logical(value)),
            _ => { if formula.expression.has_unknown() { note(&mut self.left, "values of formulas with functions calc has not"); } Content::Formula(formula) }
        }
    }

    // After the sheet's last part: what needs all its cells.
    fn laid(&mut self, mut sheet: Sheet) {
        let number = sheet.number;
        if sheet.grouped { note(&mut self.left, "groups of rows and columns"); }
        let used = self.book.sheet(number).map_or(0, |held| held.used().0);
        // Columns that are said nothing of are as wide as the sheet has it, where that is no usual width.
        if sheet.usual.abs_diff(WIDTH) > NEAR { for column in 0..used { sheet.look.widths.entry(column).or_insert(sheet.usual); } }
        let (rules, lost) = xlsx_rules::rules(sheet.rules, sheet.more, &self.book, &|text| area(text, number));
        for _ in 0..lost { note(&mut self.left, CONDITIONS); }
        if rules.iter().map(|rule| rule.areas.len()).sum::<usize>() > AREAS { note(&mut self.left, CONDITIONS); } else { sheet.look.rules = rules.into_iter().map(Rc::new).collect(); }
        if let Some(found) = sheet.found.take() {
            if let Some(cells) = area(&found.cells, number).filter(|cells| cells.height() > 1) {
                let (filter, lost) = found.filter(cells, &self.book);
                for _ in 0..lost { note(&mut self.left, FILTERS); }
                // The rows hidden among the filter's are its own, unless some of it is lost: those stay hidden.
                if lost == 0 && !filter.tests.is_empty() {
                    let rows: Vec<u32> = sheet.look.hidden.range(cells.rows.0 + 1..=cells.rows.1).copied().collect();
                    for row in rows { sheet.look.hidden.remove(&row); sheet.look.filtered.add((row, row)); }
                }
                sheet.look.filter = Some(filter);
            }
        }
        if let Some(held) = self.book.sheet_mut(number) { (sheet.look.columns, sheet.look.rows) = (core::mem::take(&mut held.look.columns), core::mem::take(&mut held.look.rows)); }
        self.book.set_look(number, sheet.look);
    }

    // Names for formulas; `numbers`: the book's sheets by the file's.
    fn named(&mut self, names: &[(String, Option<usize>, String, bool)], numbers: &[Option<u32>]) {
        // Those of the whole book come before those of one sheet.
        for (name, of, cells, hidden) in names.iter().filter(|name| name.1.is_none()).chain(names.iter().filter(|name| name.1.is_some())) {
            if let Some(own) = name.strip_prefix("_xlnm.") { if matches!(own, "Print_Area" | "Print_Titles") { note(&mut self.left, "areas to print"); } continue; }
            let sheet = of.and_then(|of| numbers.get(of).copied().flatten()).unwrap_or(0);
            let at = At { sheet, column: 0, row: 0 };
            let text = if cells.contains('[') { without_tables(cells, 0, &self.tables) } else { Some(cells.clone()) };
            let area = text.and_then(|text| Formula::read(text.trim(), at, &self.book, Way::Office).ok()).and_then(|formula| if let Expression::Range(range) = formula.expression { range.area(at) } else { None });
            let taken = self.book.names().any(|(other, _)| other.to_lowercase() == name.to_lowercase());
            match area {
                Some(area) if !taken => if self.book.name(name, Some(area)).is_err() { note(&mut self.left, NAMES); },
                Some(area) if self.book.named(name) == Ok(area) => {}
                Some(_) => note(&mut self.left, "names of one sheet that another has too"),
                // Programs keep notes of their own under hidden names.
                None => if !hidden { note(&mut self.left, NAMES); },
            }
        }
    }
}
const NAMES: &str = "names of what is no area of cells";
const FILTERS: &str = "filters of other kinds: the rows they hide are hidden";

/// The text of an element into `out`, which has room already.
fn into(reader: &mut Reader, of: &Tag, out: &mut String) {
    if of.empty { return; }
    while let Some(event) = reader.next() {
        match event { Event::End(name) if name == of.name => return, Event::Text(text) => crate::xml::unescape(core::str::from_utf8(text).unwrap_or("\u{FFFD}"), out), Event::Data(text) => *out += core::str::from_utf8(text).unwrap_or("\u{FFFD}"), _ => {} }
    }
}

/// A column's width in characters; none if it says none.
fn characters(width: &str) -> Option<u16> { let width: f64 = width.parse().ok()?; (width > 0.0).then(|| maths::ceil(width - 1e-6).clamp(1.0, 255.0) as u16) }

// --- Writing ---

type Out = crate::deflate::Archive;
const FIRST: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const KINDS: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";

/// The book's sheets under names Excel takes: at most 31 characters, none of them `[]*?:/\`.
struct Titles<'a> { book: &'a Book, names: Vec<(u32, String)> }
impl<'a> Titles<'a> {
    fn of(book: &'a Book) -> Self {
        // Excel counts units of UTF-16.
        let cut = |name: &str, most: usize| { let mut units = 0; name.chars().take_while(|c| { units += c.len_utf16(); units <= most }).collect::<String>() };
        let better = |name: &str| {
            let good = cut(&name.chars().map(|c| if matches!(c, '[' | ']' | '*' | '?' | ':' | '/' | '\\') || c.is_control() { '_' } else { c }).collect::<String>(), 31);
            if good.starts_with('\'') || good.ends_with('\'') { good.replace('\'', "_") } else { good }
        };
        // Those that are good as they are stay, whatever the others get.
        let was = |sheet: u32| book.sheet_name(sheet).unwrap_or("");
        let mut names: Vec<(u32, String)> = book.sheets().iter().map(|&sheet| (sheet, better(was(sheet)))).filter(|(sheet, name)| name == was(*sheet)).collect();
        for &sheet in book.sheets() {
            if names.iter().any(|(other, _)| *other == sheet) { continue; }
            let good = better(was(sheet));
            let is_free = |name: &str| !name.trim().is_empty() && names.iter().all(|(_, other)| other.to_lowercase() != name.to_lowercase());
            let name = if is_free(&good) { good } else { (2..).map(|number| { let end = format!("_{}", number); cut(&good, 31 - end.len()) + &end }).find(|name| is_free(name)).unwrap_or_default() };
            names.push((sheet, name));
        }
        names.sort_by_key(|(sheet, _)| book.sheets().iter().position(|other| other == sheet));
        Self { book, names }
    }
}
impl Names for Titles<'_> {
    fn sheet(&self, name: &str) -> Option<u32> { Names::sheet(self.book, name) }
    fn sheet_name(&self, sheet: u32) -> Option<&str> { self.names.iter().find(|(other, _)| *other == sheet).map(|(_, name)| name.as_str()) }
}

/// What the book has that a workbook does not hold.
pub fn lost(book: &Book) -> Vec<String> {
    let mut lost = Vec::new();
    let mut tell = |count: usize, one: &str, several: &str| if count > 0 { lost.push(if count == 1 { String::from(one) } else { format!("{} {}", count, several) }); };
    tell(Titles::of(book).names.iter().filter(|(sheet, name)| book.sheet_name(*sheet) != Some(name)).count(), "a sheet's name, which Excel would not take: it gets another", "sheets' names, which Excel would not take: they get others");
    let sheets = || book.sheets().iter().filter_map(|&sheet| book.sheet(sheet));
    tell(sheets().flat_map(|sheet| &sheet.look.rules).filter(|rule| !xlsx_rules::fits(rule)).count(), "a format by a condition of a kind Excel has not", "formats by conditions of kinds Excel has not");
    tell(sheets().flat_map(|sheet| &sheet.look.rules).filter(|rule| matches!(&rule.kind, crate::rules::Kind::When(_, paint) if crate::xlsx_styles::places(paint))).count(), "where a format by a condition puts the text: Excel leaves it where it is", "formats by conditions that put their texts in other places: Excel leaves them where they are");
    tell(sheets().map(|sheet| (0..sheet.look.rules.len()).filter(|&at| !xlsx_rules::keeps(&sheet.look.rules[at], &sheet.look.rules[at + 1..])).count()).sum(), "a format by a condition that stops some of those after it: it stops all", "formats by conditions that stop some of those after them: they stop all");
    let long = sheets().flat_map(|sheet| sheet.columns_in((0, COLUMNS - 1))).flat_map(|(_, column)| column.values()).filter(|cell| matches!(&cell.value, Value::Text(text) if text.len() > LONGEST && text.encode_utf16().count() > LONGEST)).count();
    tell(long, "the end of a text longer than 32,767 characters", "ends of texts longer than 32,767 characters");
    lost
}

/// The book as a file; `at` is the cursor's cell, `when` the time its parts are given.
pub fn write(book: &Book, at: At, sort: Sort, when: Option<((u32, u32, u32), u32)>) -> Vec<u8> {
    let titles = Titles::of(book);
    let mut out = Out::new(when);
    let numbers = 1..=book.sheets().len();
    let drawn = Drawn::of(book, &titles);
    let main = match (sort.macros, sort.template) { (false, false) => format!("{}.sheet.main+xml", KINDS), (false, true) => format!("{}.template.main+xml", KINDS), (true, false) => "application/vnd.ms-excel.sheet.macroEnabled.main+xml".into(), (true, true) => "application/vnd.ms-excel.template.macroEnabled.main+xml".into() };
    out.file("[Content_Types].xml", true);
    let _ = write!(out, "{}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{}\"/>", FIRST, main);
    for number in numbers.clone() { let _ = write!(out, "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"{}.worksheet+xml\"/>", number, KINDS); }
    for (name, kind, _) in &drawn.parts { let _ = write!(out, "<Override PartName=\"/{}\" ContentType=\"{}\"/>", name, kind); }
    let _ = write!(out, "<Override PartName=\"/xl/styles.xml\" ContentType=\"{0}.styles+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"{0}.sharedStrings+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/></Types>", KINDS);
    out.file("_rels/.rels", true);
    let _ = write!(out, "{0}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{1}/officeDocument\" Target=\"xl/workbook.xml\"/><Relationship Id=\"rId2\" Type=\"{1}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>", FIRST, RELATIONS);
    out.file("docProps/app.xml", true);
    let _ = write!(out, "{}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>MIND Core calc</Application></Properties>", FIRST);
    out.file("xl/_rels/workbook.xml.rels", true);
    let _ = write!(out, "{}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">", FIRST);
    for number in numbers.clone() { let _ = write!(out, "<Relationship Id=\"rId{0}\" Type=\"{1}/worksheet\" Target=\"worksheets/sheet{0}.xml\"/>", number, RELATIONS); }
    let next = book.sheets().len() + 1;
    let _ = write!(out, "<Relationship Id=\"rId{}\" Type=\"{2}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId{}\" Type=\"{2}/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>", next, next + 1, RELATIONS);
    out.file("xl/workbook.xml", true);
    workbook(book, &titles, at, &mut out);
    let (mut styles, mut strings) = (Written::new(), Strings::default());
    for (number, &sheet) in numbers.zip(book.sheets()) {
        out.file(&format!("xl/worksheets/sheet{}.xml", number), true);
        self::sheet(book, &titles, sheet, at, drawn.sheets.contains(&sheet), &mut styles, &mut strings, &mut out);
    }
    for (name, _, bytes) in &drawn.parts { out.file(name, true); out.write(bytes); }
    for (name, relations) in &drawn.relations {
        out.file(name, true);
        let _ = write!(out, "{}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>", FIRST, relations);
    }
    out.file("xl/styles.xml", true);
    out.write(styles.document(book).as_bytes());
    out.file("xl/sharedStrings.xml", true);
    let _ = write!(out, "{}<sst xmlns=\"{}\" count=\"{}\" uniqueCount=\"{}\">", FIRST, MAIN, strings.used, strings.all.len());
    for text in &strings.all { out.write(b"<si>"); written(text, "t", &mut out); out.write(b"</si>"); }
    out.write(b"</sst>");
    out.finish()
}

/// What is over the sheets: which of them have a drawing, the parts of the package with what each is, and which part goes
/// with which.
#[derive(Default)]
struct Drawn { sheets: Vec<u32>, parts: Vec<(String, &'static str, Vec<u8>)>, relations: Vec<(String, String)> }
impl Drawn {
    fn of(book: &Book, titles: &Titles) -> Self {
        let (mut all, mut number) = (Self::default(), 0);
        for (place, &sheet) in (1..).zip(book.sheets()) {
            let charts = book.sheet(sheet).map_or(&[][..], |sheet| &sheet.look.charts);
            let charts: Vec<_> = charts.iter().filter_map(|chart| Some((&**chart, xlsx_charts::write(chart, book, titles)?))).collect();
            if charts.is_empty() { continue; }
            let drawing = all.sheets.len() + 1;
            all.sheets.push(sheet);
            all.relations.push((format!("xl/worksheets/_rels/sheet{}.xml.rels", place), format!("<Relationship Id=\"rId1\" Type=\"{}/drawing\" Target=\"../drawings/drawing{}.xml\"/>", RELATIONS, drawing)));
            all.parts.push((format!("xl/drawings/drawing{}.xml", drawing), "application/vnd.openxmlformats-officedocument.drawing+xml", book.sheet(sheet).map_or(String::new(), |held| xlsx_charts::drawing(charts.iter().map(|(chart, _)| *chart), &held.look)).into_bytes()));
            let mut within = String::new();
            for (id, (_, parts)) in (1..).zip(charts) {
                number += 1;
                let _ = write!(within, "<Relationship Id=\"rId{}\" Type=\"{}/chart\" Target=\"../charts/chart{}.xml\"/>", id, RELATIONS, number);
                let mut beside = String::new();
                for (at, (what, bytes)) in parts.into_iter().enumerate() {
                    let kind = xlsx_charts::BESIDE.iter().find(|kind| kind.0 == what);
                    let (name, kind) = match kind { Some((_, relation, kind)) => { let name = format!("{}{}_{}.xml", what, number, at); let _ = write!(beside, "<Relationship Id=\"rId{}\" Type=\"{}\" Target=\"{}\"/>", at, relation, name); (name, *kind) } None => (format!("chart{}.xml", number), "application/vnd.openxmlformats-officedocument.drawingml.chart+xml") };
                    all.parts.push((format!("xl/charts/{}", name), kind, bytes));
                }
                if !beside.is_empty() { all.relations.push((format!("xl/charts/_rels/chart{}.xml.rels", number), beside)); }
            }
            all.relations.push((format!("xl/drawings/_rels/drawing{}.xml.rels", drawing), within));
        }
        all
    }
}

/// The texts of cells, each once, in the order they are met.
#[derive(Default)]
struct Strings<'a> { all: Vec<&'a str>, by: BTreeMap<&'a str, usize>, used: usize }
impl<'a> Strings<'a> {
    fn of(&mut self, text: &'a str) -> usize { self.used += 1; let next = self.all.len(); let number = *self.by.entry(text).or_insert(next); if number == next { self.all.push(text); } number }
}

// A text as an element, with what XML has no place for as `_x0007_`.
fn written(text: &str, name: &str, out: &mut Out) {
    let end = if text.len() <= LONGEST { text.len() } else { let mut units = 0; text.char_indices().find(|(_, c)| { units += c.len_utf16(); units > LONGEST }).map_or(text.len(), |(at, _)| at) };
    let text = &text[..end];
    let keeps = text.starts_with(|c: char| c.is_whitespace()) || text.ends_with(|c: char| c.is_whitespace()) || text.contains(['\n', '\t']) || text.contains("  ");
    let _ = write!(out, "<{}{}>", name, if keeps && name == "t" { " xml:space=\"preserve\"" } else { "" });
    coded(text, out);
    let _ = write!(out, "</{}>", name);
}
// A text with the signs XML has no place for by their numbers.
fn coded(text: &str, out: &mut Out) {
    let odd = |c: char| (c < ' ' && !matches!(c, '\n' | '\t')) || matches!(c, '\u{FFFE}' | '\u{FFFF}');
    if !text.contains(odd) && !text.contains("_x") { return out.write(escape(text).as_bytes()); }
    let mut coded = String::with_capacity(text.len() + 16);
    for (at, c) in text.char_indices() {
        // What looks like such a sign and is a text says so.
        let looks = c == '_' && text[at..].starts_with("_x") && text.as_bytes().get(at + 2..at + 7).is_some_and(|rest| rest[..4].iter().all(u8::is_ascii_hexdigit) && rest[4] == b'_');
        if looks { coded += "_x005F_"; } else if odd(c) { coded += &format!("_x{:04X}_", c as u32); } else { coded.push(c); }
    }
    out.write(escape(&coded).as_bytes());
}

/// `Sheet2!$A$1:$C$3`.
pub(crate) fn address(titles: &dyn Names, area: Area) -> Option<String> {
    let corner = |column: u32, row: u32| format!("${}${}", column_name(column), row + 1);
    let first = format!("{}{}", office_prefix(titles.sheet_name(area.sheet)?), corner(area.columns.0, area.rows.0));
    Some(if area.single().is_some() { first } else { format!("{}:{}", first, corner(area.columns.1, area.rows.1)) })
}

fn workbook(book: &Book, titles: &Titles, at: At, out: &mut Out) {
    let active = book.sheets().iter().position(|&sheet| sheet == at.sheet).unwrap_or(0);
    let _ = write!(out, "{}<workbook xmlns=\"{}\" xmlns:r=\"{}\"><workbookPr/><bookViews><workbookView{}/></bookViews><sheets>", FIRST, MAIN, RELATIONS, if active > 0 { format!(" activeTab=\"{}\"", active) } else { String::new() });
    for (number, (_, name)) in (1..).zip(&titles.names) { let _ = write!(out, "<sheet name=\"{}\" sheetId=\"{1}\" r:id=\"rId{1}\"/>", escape(name), number); }
    out.write(b"</sheets>");
    let mut names = String::new();
    for (index, &sheet) in book.sheets().iter().enumerate() {
        let Some(cells) = book.sheet(sheet).and_then(|held| held.look.filter.as_ref()).and_then(|filter| address(titles, Area { sheet, columns: filter.columns, rows: filter.rows })) else { continue };
        names += &format!("<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{}\" hidden=\"1\">{}</definedName>", index, escape(&cells));
    }
    for (name, area) in book.names() { names += &format!("<definedName name=\"{}\">{}</definedName>", escape(&office_name_of(name)), escape(&area.ok().and_then(|area| address(titles, area)).unwrap_or_else(|| "#REF!".into()))); }
    if !names.is_empty() { let _ = write!(out, "<definedNames>{}</definedNames>", names); }
    // Excel computes what it reads again, by its own rules.
    out.write(b"<calcPr calcId=\"0\" fullCalcOnLoad=\"1\"/></workbook>");
}

fn sheet<'a>(book: &'a Book, titles: &Titles, number: u32, at: At, drawn: bool, styles: &mut Written, strings: &mut Strings<'a>, out: &mut Out) {
    let Some(sheet) = book.sheet(number) else { return };
    let look = &sheet.look;
    let filtered = look.filter.as_ref().is_some_and(|filter| !filter.tests.is_empty());
    let _ = write!(out, "{}<worksheet xmlns=\"{}\" xmlns:r=\"{}\">{}", FIRST, MAIN, RELATIONS, if filtered { "<sheetPr filterMode=\"1\"/>" } else { "" });
    let (columns, rows) = sheet.used();
    if columns > 0 { let _ = write!(out, "<dimension ref=\"{}\"/>", reference(Area { sheet: number, columns: (0, columns - 1), rows: (0, rows - 1) })); }
    let shown = number == at.sheet;
    let cursor = if shown { reference(Area::cell(at)) } else { "A1".into() };
    let _ = write!(out, "<sheetViews><sheetView{} workbookViewId=\"0\">", if shown { " tabSelected=\"1\"" } else { "" });
    let (across, down) = look.frozen;
    if (across, down) != (0, 0) {
        let split = |name: &str, count: u32| if count > 0 { format!(" {}=\"{}\"", name, count) } else { String::new() };
        let pane = match (across > 0, down > 0) { (true, true) => "bottomRight", (true, false) => "topRight", _ => "bottomLeft" };
        let _ = write!(out, "<pane{}{} topLeftCell=\"{}{}\" activePane=\"{4}\" state=\"frozen\"/><selection pane=\"{4}\" activeCell=\"{5}\" sqref=\"{5}\"/>", split("xSplit", across), split("ySplit", down), column_name(across), down + 1, pane, cursor);
    } else { let _ = write!(out, "<selection activeCell=\"{0}\" sqref=\"{0}\"/>", cursor); }
    let _ = write!(out, "</sheetView></sheetViews><sheetFormatPr defaultColWidth=\"{}\" defaultRowHeight=\"15\"/>", WIDTH as f64 - MARGIN);
    // Columns alike are one element.
    let columns = look.widths.last_key_value().map_or(0, |(&last, _)| last + 1).max(look.columns.used());
    let mut column = 0;
    let mut cols = String::new();
    while column < columns {
        let (width, style) = (look.width(column), look.columns.at(column));
        let times = (column..columns).take_while(|&other| look.width(other) == width && look.columns.at(other) == style).count() as u32;
        if width != WIDTH || style.is_some() {
            cols += &format!("<col min=\"{}\" max=\"{}\" width=\"{}\"{}{}{}/>", column + 1, column + times, if width == 0 { WIDTH } else { width } as f64 - MARGIN, style.map_or(String::new(), |style| format!(" style=\"{}\"", style)), if width == 0 { " hidden=\"1\"" } else { "" }, if width != WIDTH { " customWidth=\"1\"" } else { "" });
        }
        column += times;
    }
    if !cols.is_empty() { let _ = write!(out, "<cols>{}</cols>", cols); }

    out.write(b"<sheetData>");
    let mut held: Vec<_> = sheet.columns_in((0, COLUMNS - 1)).map(|(column, cells)| (column, cells.iter().peekable())).collect();
    let last = rows.max(look.hidden.last().map_or(0, |last| last + 1)).max(look.filtered.runs().last().map_or(0, |run| run.1 + 1)).max(look.rows.used());
    let mut row = 0;
    while row < last {
        let next = held.iter_mut().filter_map(|(_, cells)| cells.peek().map(|(&at, _)| at)).min().unwrap_or(last);
        let (own, hidden) = (look.rows.at(row), look.hides(row));
        // Rows of which there is nothing to say.
        if next > row && own.is_none() && !hidden { row = look.alike(row).min(next); continue; }
        let _ = write!(out, "<row r=\"{}\"{}{}", row + 1, own.map_or(String::new(), |style| format!(" s=\"{}\" customFormat=\"1\"", style)), if hidden { " hidden=\"1\"" } else { "" });
        if next > row { out.write(b"/>"); row += 1; continue; }
        out.write(b">");
        for (column, cells) in &mut held {
            let Some((_, cell)) = cells.next_if(|(&at, _)| at == row) else { continue };
            write_cell(titles, At { sheet: number, column: *column, row }, cell, look.style(*column, row) != 0, strings, out);
        }
        out.write(b"</row>");
        row += 1;
    }
    out.write(b"</sheetData>");
    if let Some(filter) = &look.filter { out.write(xlsx_filters::write(filter, &reference(Area { sheet: number, columns: filter.columns, rows: filter.rows }), number, book).as_bytes()); }
    let (rules, more) = xlsx_rules::write(book, number, titles, styles);
    out.write(rules.as_bytes());
    if drawn { out.write(b"<drawing r:id=\"rId1\"/>"); }
    if !more.is_empty() { let _ = write!(out, "<extLst><ext xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" uri=\"{{78C0D931-6437-407d-A8EE-F0AAD7539E65}}\"><x14:conditionalFormattings>{}</x14:conditionalFormattings></ext></extLst>", more); }
    out.write(b"</worksheet>");
}

fn write_cell<'a>(titles: &Titles, at: At, cell: &'a crate::book::Cell, styled: bool, strings: &mut Strings<'a>, out: &mut Out) {
    let _ = write!(out, "<c r=\"{}{}\"", column_name(at.column), at.row + 1);
    // Without a word some programs give it the look of its row or column.
    if cell.style != 0 || styled { let _ = write!(out, " s=\"{}\"", cell.style); }
    let kind = match (&cell.value, &cell.formula) { (Value::Text(_), None) => " t=\"s\"", (Value::Text(_), _) => " t=\"str\"", (Value::Logical(_), _) => " t=\"b\"", (Value::Error(error), _) if *error != Error::Circ => " t=\"e\"", _ => "" };
    out.write(kind.as_bytes());
    if cell.formula.is_none() && cell.value == Value::Empty { out.write(b"/>"); return; }
    out.write(b">");
    if let Some(formula) = &cell.formula { out.write(b"<f>"); coded(&formula.written(at, titles, Way::Office), out); out.write(b"</f>"); }
    let _ = match &cell.value {
        Value::Empty => Ok(()),
        Value::Number(number) => write!(out, "<v>{}</v>", exact(*number, Locale::default())),
        Value::Logical(value) => write!(out, "<v>{}</v>", *value as u8),
        // Excel has no such error: it finds the circle again itself.
        Value::Error(Error::Circ) => write!(out, "<v>0</v>"),
        Value::Error(error) => write!(out, "<v>{}</v>", error.name()),
        Value::Text(text) if cell.formula.is_some() => { written(text, "v", out); Ok(()) }
        Value::Text(text) => { let number = strings.of(text); write!(out, "<v>{}</v>", number) }
    };
    out.write(b"</c>");
}
