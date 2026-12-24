//! The dialogs of charts (259-APP-0300): a form for one, the list of a sheet's, and one as lines of text where it can have no
//! window of its own.
use crate::book::Book;
use crate::chart::{self, next_id, Bounds, Chart, Data, Kind, Table, KINDS, STACKS};
use crate::form::Form;
use crate::formula::{read_range, sheet_prefix, Area, At, Names};
use crate::value::{general, read, Locale};
use crate::work::{area_name, Work};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A new chart: of the selected cells, or of the table around the cursor.
pub fn new(work: &Work) -> Chart {
    let area = work.place.area();
    let cells = if area.single().is_some() { work.block(area.single().unwrap_or(work.place.cursor)) } else { area };
    let table = Table::guess(cells, &work.book);
    let mut chart = Chart { id: next_id(), name: free_name(&work.book), ..Chart::default() };
    // Of a cell alone, or of names alone, no chart can be made: its cells are typed.
    let _ = chart.show(table);
    chart.place.cell = Some((table.cells.columns.1.saturating_add(2).min(crate::formula::COLUMNS - 1), table.cells.rows.0));
    // Under one that is there already.
    while work.look().charts.iter().any(|other| other.place.cell == chart.place.cell) { let Some((_, row)) = &mut chart.place.cell else { break }; *row = (*row + 20).min(crate::formula::ROWS - 1); if *row == crate::formula::ROWS - 1 { break; } }
    chart
}
fn free_name(book: &Book) -> String {
    let taken = |name: &str| book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).any(|sheet| sheet.look.charts.iter().any(|chart| chart.name.eq_ignore_ascii_case(name)));
    (1..).map(|n| format!("Chart {}", n)).find(|name| !taken(name)).unwrap_or_default()
}

fn typed(area: Area, sheet: u32, book: &Book) -> String {
    let prefix = if area.sheet == sheet { String::new() } else { book.sheet_name(area.sheet).map_or(String::new(), sheet_prefix) };
    prefix + &area_name(area)
}

const CELLS: usize = 2;
const TICKS: usize = 3;
const TITLES: usize = 6;
const SCALE: usize = 9;

/// The form for a chart on `sheet`.
pub fn form(chart: &Chart, new: bool, sheet: u32, book: &Book) -> Form {
    let table = chart.table();
    let form = if new { Form::new("A new chart") } else { Form::new(chart.name.as_str()) };
    let more = chart.kept.as_ref().map_or(&[][..], |kept| &kept.more);
    let form = if !more.is_empty() { form.note(format!("Changed here it loses {}", more.join(", "))) } else if table.is_none() && !new { form.note(String::from("Its cells are in several places: with none typed they stay")) } else { form };
    let ticks = table.unwrap_or(Table { cells: Area::cell(At { sheet, column: 0, row: 0 }), titled: false, named: false, by_rows: false });
    form.pick("Kind:", KINDS.iter().map(|(_, name)| String::from(*name)).collect(), KINDS.iter().position(|(kind, _)| *kind == chart.kind).unwrap_or(0))
        .pick("Values:", STACKS.iter().map(|(_, name)| String::from(*name)).collect(), STACKS.iter().position(|(stack, _)| *stack == chart.stack).unwrap_or(0))
        .text("Its cells:", &table.map_or(String::new(), |table| typed(table.cells, sheet, book)))
        .tick("The first row has names", ticks.titled)
        .tick("The first column has names, or the x of points", ticks.named)
        .tick("Each row is a series, not each column", ticks.by_rows)
        .text("Title:", &chart.title)
        .text("Under it:", &chart.titles[0])
        .text("At its side:", &chart.titles[1])
        .text("The scale: from; to; step (what is left out is found):", &bounds_text(chart.bounds, book.locale))
}

fn bounds_text(bounds: Bounds, locale: Locale) -> String {
    let number = |number: Option<f64>| number.map_or(String::new(), |number| general(number, 15, locale));
    if bounds == Bounds::default() { return String::new(); }
    let text = format!("{}; {}; {}", number(bounds.from), number(bounds.to), number(bounds.step));
    String::from(text.trim_end_matches([';', ' ']))
}
fn bounds(text: &str, locale: Locale) -> Result<Bounds, &'static str> {
    const WRONG: &str = "the scale is three numbers with ; between them";
    if text.trim().is_empty() { return Ok(Bounds::default()); }
    let mut parts = text.split(';').map(|part| match part.trim() { "" => Ok(None), part => read(part, locale).filter(|number| number.is_finite()).map(Some).ok_or(WRONG) });
    let mut next = || parts.next().unwrap_or(Ok(None));
    let bounds = Bounds { from: next()?, to: next()?, step: next()? };
    if parts.next().is_some() { return Err(WRONG); }
    if let (Some(from), Some(to)) = (bounds.from, bounds.to) { if to <= from { return Err("the scale ends before it begins"); } }
    if bounds.step.is_some_and(|step| step <= 0.0) { return Err("the scale's step is more than 0"); }
    Ok(bounds)
}

/// The chart a form asks for, made of the one it was opened with.
pub fn made(form: &Form, was: &Chart, new: bool, sheet: u32, book: &Book) -> Result<Chart, &'static str> {
    let mut chart = was.clone();
    let text = |field: usize| String::from(form.typed(field).trim());
    (chart.kind, chart.stack) = (KINDS[form.picked(0)].0, STACKS[form.picked(1)].0);
    (chart.title, chart.titles) = (text(TITLES), [text(TITLES + 1), text(TITLES + 2)]);
    // A scale left as it was stays exactly.
    if text(SCALE) != bounds_text(was.bounds, book.locale) { chart.bounds = bounds(form.typed(SCALE), book.locale)?; }
    let (had, cells) = (was.table(), text(CELLS));
    if cells.is_empty() { if new || had.is_some() { return Err("which cells it shows is needed"); } } else {
        let at = At { sheet, column: 0, row: 0 };
        let cells = read_range(&cells, at, book).or_else(|| book.named(&cells).ok()).ok_or("its cells are neither cells nor a name")?;
        let mut table = Table { cells, titled: form.ticked(TICKS), named: form.ticked(TICKS + 1), by_rows: form.ticked(TICKS + 2) };
        let ticks = |table: &Table| (table.titled, table.named, table.by_rows);
        let before = had.as_ref().map_or((false, false, false), ticks);
        if ticks(&table) == before {
            // Of other cells what their first row and column are is seen anew.
            if had.is_none_or(|had| had.cells != cells) { table = Table::guess(cells, book); }
            // Points have x before them, though it is numbers.
            if chart.kind == Kind::Points && (new || was.kind != Kind::Points || had.is_none_or(|had| had.cells != cells)) {
                if table.by_rows { table.titled |= table.cells.height() > 1; } else { table.named |= table.cells.width() > 1; }
            }
        }
        if Some(table) != had || new { chart.show(table)?; }
    }
    // Its file's document is of the chart as it was.
    if chart != *was { chart.kept = None; }
    Ok(chart)
}

/// What a chart shows, for a list: `A1:D6`.
pub fn cells(chart: &Chart, sheet: u32, book: &Book) -> String { chart.table().map_or_else(|| String::from("cells apart"), |table| typed(table.cells, sheet, book)) }
pub fn kind(chart: &Chart) -> &'static str { KINDS.iter().find(|(kind, _)| *kind == chart.kind).map_or("", |(_, name)| name) }

/// A chart as text, for a screen where it can have no window.
pub struct Shown { pub id: u32, pub title: String, pub top: usize, lines: Vec<String>, /** For which width, and which state of the book. */ made: (usize, u64) }
impl Shown {
    pub fn new(chart: &Chart) -> Self { Self { id: chart.id, title: String::from(chart.called()), top: 0, lines: Vec::new(), made: (0, 0) } }
    /// Its lines for a width; `rows` of them are seen.
    pub fn lines(&mut self, chart: &Chart, work: &Work, width: usize, rows: usize) -> &[String] {
        if self.made != (width, work.version) || self.lines.is_empty() {
            let data = Data::of(chart, &work.book);
            self.lines = chart::text(chart, &data, width);
            self.title = String::from(match data.title(chart) { "" => chart.called(), title => title });
            // Its title is that of the dialog.
            if !data.title(chart).is_empty() && self.lines.len() > 1 { self.lines.remove(0); }
            self.made = (width, work.version);
        }
        self.scroll(0, rows);
        &self.lines[self.top..(self.top + rows).min(self.lines.len())]
    }
    pub fn scroll(&mut self, by: i64, rows: usize) { self.top = (self.top as i64 + by).clamp(0, self.lines.len().saturating_sub(rows) as i64) as usize; }
    pub fn is_long(&self, rows: usize) -> bool { self.lines.len() > rows }
    pub fn count(&self) -> usize { self.lines.len() }
}
