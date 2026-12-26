//! Charts (259-APP-0300): which cells of the book one shows and how. It holds no numbers of its own: they are taken from the
//! cells whenever it is drawn, and its cells follow rows and columns put in or taken out, as those of formulas do.
use crate::book::{Book, Look};
use crate::format::Format;
use crate::formula::{Area, At, Shift};
use crate::maths;
use crate::value::{general, Locale, Value};
use alloc::borrow::Cow;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

/// How many charts a sheet has at most, how many series a chart, and how many of their places are drawn.
pub const CHARTS: usize = 500;
pub const SERIES: usize = 255;
pub const PLACES: usize = 100_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { #[default] Columns, /** Columns that lie. */ Bars, Lines, Pie, /** Each at its two numbers. */ Points }
pub const KINDS: [(Kind, &str); 5] = [(Kind::Columns, "Columns"), (Kind::Bars, "Bars"), (Kind::Lines, "Lines"), (Kind::Pie, "Pie"), (Kind::Points, "Points at x and y")];

/// How the values of several series at one place stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stack { #[default] Beside, Sum, /** Each as its part of all of them. */ Share }
pub const STACKS: [(Stack, &str); 3] = [(Stack::Beside, "each by itself"), (Stack::Sum, "one upon another"), (Stack::Share, "their shares of 100 %")];

/// Where the scale of values begins and ends and how far its lines are apart; what is not said is found from the values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds { pub from: Option<f64>, pub to: Option<f64>, pub step: Option<f64> }

/// Where the file has it over its sheet: from the corner of a cell, or from the sheet's; in inches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub cell: Option<(u32, u32)>, pub offset: (f64, f64), pub size: (f64, f64) }
impl Default for Place { fn default() -> Self { Self { cell: None, offset: (0.0, 0.0), size: (6.3, 3.54) } } }

#[derive(Clone, Debug, PartialEq)]
pub enum Named { No, Cells(Area), Text(Rc<str>) }

#[derive(Clone, Debug, PartialEq)]
pub struct Series { pub name: Named, pub values: Area, /** Its own x, where it has not the chart's. */ pub across: Option<Area>, pub colour: Option<u32> }

/// A chart's document as its file has it: it is written again as long as the chart is not changed here.
#[derive(Debug, PartialEq)]
pub struct Kept { /** It is a workbook's, not that of an `.ods` file. */ pub office: bool, pub parts: Vec<(&'static str, Vec<u8>)>, /** Its addresses in the order [`Chart::cells`] gives them. */ pub addresses: Vec<String>, /** There are no others in it. */ pub every: bool, /** What of it is not shown. */ pub more: Vec<Cow<'static, str>> }

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// Its own number: a window finds the chart by it after a change was taken back too.
    pub id: u32,
    pub name: String, pub kind: Kind, pub stack: Stack, pub title: String, /** What stands under it and at its side. */ pub titles: [String; 2], pub bounds: Bounds, pub legend: bool,
    /// The names of the places, or the x of points.
    pub names: Option<Area>,
    pub series: Vec<Series>,
    /// Rows and columns that are not shown count too.
    pub hidden: bool,
    /// The first of the bars is the lowest.
    pub upwards: bool,
    pub place: Place,
    pub kept: Option<Rc<Kept>>,
}
pub type Charts = Vec<Rc<Chart>>;

pub fn next_id() -> u32 { static NEXT: AtomicU32 = AtomicU32::new(1); NEXT.fetch_add(1, Ordering::Relaxed) }

impl Default for Chart {
    fn default() -> Self { Self { id: next_id(), name: String::new(), kind: Kind::Columns, stack: Stack::Beside, title: String::new(), titles: [String::new(), String::new()], bounds: Bounds::default(), legend: true, names: None, series: Vec::new(), hidden: false, upwards: false, place: Place::default(), kept: None } }
}

/// A table a chart shows: which cells, and what its first row and column are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table { pub cells: Area, /** The names of the series. */ pub titled: bool, /** The names of the places. */ pub named: bool, /** Each row is a series. */ pub by_rows: bool }

impl Table {
    /// What the cells look like: names are texts and dates beside numbers; a table wider than it is high has its series in
    /// rows.
    pub fn guess(cells: Area, book: &Book) -> Self {
        let cells = trimmed(cells, book);
        let kind = |column: u32, row: u32| { let at = At { sheet: cells.sheet, column, row }; match book.value(at) { Value::Empty => 0, Value::Text(_) => 1, Value::Number(_) if book.style(at).is_date() => 2, _ => 3 } };
        let (columns, rows) = (cells.columns.0..=cells.columns.1, cells.rows.0..=cells.rows.1.min(cells.rows.0 + 50));
        // The corner says nothing: it is empty, or it is the title of the names.
        let titled = cells.height() > 1 && columns.clone().skip((cells.width() > 1) as usize).all(|column| kind(column, cells.rows.0) != 3) && columns.clone().skip((cells.width() > 1) as usize).any(|column| kind(column, cells.rows.0) != 0);
        let named = cells.width() > 1 && rows.clone().skip(titled as usize).all(|row| kind(cells.columns.0, row) != 3) && rows.skip(titled as usize).any(|row| kind(cells.columns.0, row) != 0);
        Self { cells, titled, named, by_rows: cells.width() - named as u32 > cells.height() - titled as u32 }
    }

    // The part of the table with the values.
    fn values(&self) -> Option<Area> {
        let Area { sheet, columns, rows } = self.cells;
        let (columns, rows) = ((columns.0 + self.named as u32, columns.1), (rows.0 + self.titled as u32, rows.1));
        (columns.0 <= columns.1 && rows.0 <= rows.1).then_some(Area { sheet, columns, rows })
    }
    fn heads(&self) -> Option<(Option<Area>, Vec<Series>)> {
        let (cells, values) = (self.cells, self.values()?);
        let (top, side) = (Area { rows: (cells.rows.0, cells.rows.0), columns: values.columns, ..cells }, Area { columns: (cells.columns.0, cells.columns.0), rows: values.rows, ..cells });
        let (names, titles) = (self.named.then_some(side), self.titled.then_some(top));
        let series = |values: Area, name: Option<Area>| Series { name: name.map_or(Named::No, Named::Cells), values, across: None, colour: None };
        Some(if self.by_rows {
            (titles, (values.rows.0..=values.rows.1).take(SERIES + 1).map(|row| series(Area { rows: (row, row), ..values }, names.map(|names| Area { rows: (row, row), ..names }))).collect())
        } else {
            (names, (values.columns.0..=values.columns.1).take(SERIES + 1).map(|column| series(Area { columns: (column, column), ..values }, titles.map(|titles| Area { columns: (column, column), ..titles }))).collect())
        })
    }
}

/// Up to the last row and column there is something in.
fn trimmed(area: Area, book: &Book) -> Area {
    let used = book.sheet(area.sheet).map_or((0, 0), |sheet| sheet.used());
    Area { columns: (area.columns.0, area.columns.1.min(used.0.max(area.columns.0 + 1) - 1)), rows: (area.rows.0, area.rows.1.min(used.1.max(area.rows.0 + 1) - 1)), ..area }
}

impl Chart {
    /// Shows these cells instead of those it has.
    pub fn show(&mut self, table: Table) -> Result<(), &'static str> {
        let (names, series) = table.heads().ok_or("beside the names no cells are left")?;
        if series.len() > SERIES { return Err("too many series: are they in the rows?"); }
        // The colours stay as long as there are as many series.
        let colours: Vec<_> = self.series.iter().map(|series| series.colour).collect();
        (self.names, self.series, self.kept) = (names, series, None);
        if colours.len() == self.series.len() { for (series, colour) in self.series.iter_mut().zip(colours) { series.colour = colour; } }
        Ok(())
    }
    /// The table it shows, if all it shows is one.
    pub fn table(&self) -> Option<Table> {
        let all = self.cells().reduce(|a, b| Area { sheet: a.sheet, columns: (a.columns.0.min(b.columns.0), a.columns.1.max(b.columns.1)), rows: (a.rows.0.min(b.rows.0), a.rows.1.max(b.rows.1)) })?;
        [false, true].into_iter().flat_map(|by_rows| [(false, false), (false, true), (true, false), (true, true)].map(|(titled, named)| Table { cells: all, titled, named, by_rows })).find(|table| {
            let one = self.series.len() == 1;
            table.heads().is_some_and(|(names, series)| names == self.names && series.len() == self.series.len() && (!one || table.by_rows == (self.series[0].values.width() > self.series[0].values.height())) && series.iter().zip(&self.series).all(|(a, b)| a.name == b.name && a.values == b.values && b.across.is_none()))
        })
    }
    /// All cells it asks for: the names, and of each series its name, its own x and its values.
    pub fn cells(&self) -> impl Iterator<Item = Area> + '_ {
        self.names.into_iter().chain(self.series.iter().flat_map(|series| [if let Named::Cells(area) = series.name { Some(area) } else { None }, series.across, Some(series.values)].into_iter().flatten()))
    }
    // Each of its areas goes where `to` says; a series without values goes, and none is left without any.
    fn with(&self, to: impl Fn(Area) -> Option<Area>) -> Option<Self> {
        let mut chart = self.clone();
        chart.names = self.names.and_then(&to);
        let named = |series: &Series| match &series.name { Named::Cells(area) => to(*area).map_or(Named::No, Named::Cells), other => other.clone() };
        chart.series = self.series.iter().filter_map(|series| Some(Series { name: named(series), values: to(series.values)?, across: series.across.and_then(&to), colour: series.colour })).collect();
        if chart.cells().count() != self.cells().count() { chart.kept = None; }
        (!chart.series.is_empty()).then_some(chart)
    }
    /// The chart after rows or columns were put in or taken out; `sheet` is the one it is on.
    pub fn shifted(&self, shift: Shift, sheet: u32) -> Option<Self> {
        let mut chart = self.with(|area| if area.sheet != shift.sheet { Some(area) } else if shift.rows { Some(Area { rows: shift.span(area.rows)?, ..area }) } else { Some(Area { columns: shift.span(area.columns)?, ..area }) })?;
        if let Some((column, row)) = chart.place.cell.as_mut().filter(|_| sheet == shift.sheet) { let at = if shift.rows { row } else { column }; *at = shift.place(*at).unwrap_or(shift.at); }
        Some(chart)
    }
    /// The chart after the cells of `from` went to `to`: it follows what went as a whole.
    pub fn moved(&self, from: Area, to: At) -> Self {
        let within = |area: Area| area.sheet == from.sheet && from.columns.0 <= area.columns.0 && area.columns.1 <= from.columns.1 && from.rows.0 <= area.rows.0 && area.rows.1 <= from.rows.1;
        let new = |area: Area| Area { sheet: to.sheet, columns: (area.columns.0 - from.columns.0 + to.column, area.columns.1 - from.columns.0 + to.column), rows: (area.rows.0 - from.rows.0 + to.row, area.rows.1 - from.rows.0 + to.row) };
        self.with(|area| Some(if within(area) { new(area) } else { area })).unwrap_or_else(|| self.clone())
    }
    /// A sheet it shows cells of was taken out.
    pub fn is_lost(&self, book: &Book) -> bool { self.cells().any(|area| book.sheet(area.sheet).is_none()) }
    /// Whether a list says which colour is which; of one series alone it says the name, if there is no title.
    pub fn has_legend(&self) -> bool { self.legend && (self.series.len() > 1 || self.kind == Kind::Pie || self.title.is_empty() && self.series.first().is_some_and(|series| series.name != Named::No)) }
    /// What it is called in a list.
    pub fn called(&self) -> &str { if self.title.is_empty() { &self.name } else { &self.title } }
}

/// The charts of a sheet that are still there after `change`.
pub(crate) fn changed(look: &mut Look, change: impl Fn(&Chart) -> Option<Chart>) {
    look.charts.retain_mut(|chart| match change(chart) { Some(new) => { if new != **chart { *chart = Rc::new(new); } true } None => false });
}

// --- What it shows ---

/// The colours of series, for a white ground: told apart by those who see fewer colours too, each from the one before it.
pub const COLOURS: [u32; 8] = [0x25_7D_E0, 0xF4_72_30, 0x00_B8_94, 0xF2_A6_00, 0xEE_7F_AC, 0x00_8A_17, 0x6A_4C_E2, 0xEC_46_47];
/// The colour of a series that has none of its own; after the eighth they are the same ones darker.
pub fn colour(index: usize) -> u32 {
    let colour = COLOURS[index % COLOURS.len()];
    (0..(index / COLOURS.len()).min(2)).fold(colour, |colour, _| (colour >> 1 & 0x7F_7F_7F) + (colour >> 3 & 0x1F_1F_1F))
}

/// The numbers of a series, each at its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub name: String, pub colour: u32, pub values: Vec<Option<f64>>, /** The x of points. */ pub across: Vec<Option<f64>> }

#[derive(Clone, Debug)]
pub struct Data { /** The places' names. */ pub names: Vec<String>, pub lines: Vec<Line>, /** How values and the x of points are written. */ formats: [Format; 2], pub locale: Locale, /** So many places are left out. */ pub more: usize }

#[derive(Clone, Copy, PartialEq)]
enum Of { Values, Names, Title }

impl Data {
    pub fn of(chart: &Chart, book: &Book) -> Self {
        let mut more = 0;
        // The cells of an area from the first to the last there is. Places that are not shown are left out; names in a hidden
        // column are names all the same.
        let mut cells = |area: Area, what: Of| -> Vec<At> {
            let Some(sheet) = book.sheet(area.sheet) else { return Vec::new() };
            let area = trimmed(area, book);
            let down = area.height() >= area.width();
            let all = what == Of::Title || chart.hidden;
            let seen = |column: u32, row: u32| all || (what == Of::Names && !down || !sheet.look.hides(row)) && (what == Of::Names && down || sheet.look.width(column) > 0);
            let cells = (area.rows.0..=area.rows.1).flat_map(|row| (area.columns.0..=area.columns.1).map(move |column| (column, row))).filter(|&(column, row)| seen(column, row));
            let all: Vec<At> = cells.clone().take(PLACES).map(|(column, row)| At { sheet: area.sheet, column, row }).collect();
            if all.len() == PLACES { more = more.max(cells.skip(PLACES).count()); }
            all
        };
        let number = |at: &At| if let Value::Number(number) = book.value(*at) { Some(*number) } else { None };
        let points = chart.kind == Kind::Points;
        let names = chart.names.map(|area| cells(area, Of::Names)).unwrap_or_default();
        // Without numbers for x the places count from 1.
        let across = |cells: &[At]| -> Vec<Option<f64>> { let numbers: Vec<Option<f64>> = cells.iter().map(number).collect(); if numbers.iter().any(Option::is_some) { numbers } else { Vec::new() } };
        let shared = if points { across(&names) } else { Vec::new() };
        let mut lines = Vec::new();
        for (index, series) in chart.series.iter().enumerate() {
            let own = cells(series.values, Of::Values);
            // Its whole column is hidden.
            if own.is_empty() { continue; }
            let values: Vec<Option<f64>> = own.iter().map(number).collect();
            let name = match &series.name {
                Named::Text(text) => String::from(&**text),
                Named::Cells(area) => cells(*area, Of::Title).iter().map(|at| book.shown(*at).0).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" "),
                Named::No => String::new(),
            };
            let name = if name.is_empty() { format!("Series {}", index + 1) } else { name };
            let across = if points { let mut x = series.across.map_or_else(|| shared.clone(), |area| across(&cells(area, Of::Names))); if x.is_empty() { x = (1..=values.len()).map(|at| Some(at as f64)).collect(); } x.resize(values.len(), None); x } else { Vec::new() };
            lines.push(Line { name, colour: series.colour.unwrap_or_else(|| colour(index)), values, across });
        }
        let places = lines.iter().map(|line| line.values.len()).max().unwrap_or(0);
        // Of names in several columns each place has all of its row's.
        let wide = chart.names.map_or(1, |area| area.width().min(area.height())) as usize;
        let shown = |at: &At| book.shown(*at).0.replace(['\n', '\t'], " ");
        let mut names: Vec<String> = if points { Vec::new() } else if wide > 1 { names.chunks(if chart.names.is_some_and(|area| area.height() >= area.width()) { wide } else { 1 }).map(|row| row.iter().map(shown).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ")).collect() } else { names.iter().map(shown).collect() };
        names.truncate(places);
        if !points { names.extend((names.len()..places).map(|at| format!("{}", at + 1))); }
        // Values are written as the first of them is.
        let mut format = |area: Option<Area>| area.and_then(|area| cells(area, Of::Title).into_iter().find(|at| number(at).is_some())).map_or(Format::plain(), |at| book.style(at).parsed().clone());
        let formats = [format(chart.series.first().map(|series| series.values)), format(chart.series.first().and_then(|series| series.across).or(chart.names))];
        Self { names, lines, formats, locale: book.locale, more }
    }

    /// The chart's title; of one series alone, the name it has.
    pub fn title<'a>(&'a self, chart: &'a Chart) -> &'a str {
        match (&self.lines[..], &chart.series[..]) { ([line], [series]) if chart.title.is_empty() && series.name != Named::No => &line.name, _ => &chart.title }
    }
    pub fn has_numbers(&self) -> bool { self.lines.iter().any(|line| line.values.iter().any(Option::is_some)) }
    /// How many places there are.
    pub fn places(&self) -> usize { self.lines.iter().map(|line| line.values.len()).max().unwrap_or(0) }
    /// A value as the cells show it; `across`: an x.
    pub fn text(&self, value: f64, across: bool) -> String {
        let format = &self.formats[across as usize];
        if *format == Format::plain() { general(value, 10, self.locale) } else { format.show(&Value::Number(value), self.locale).0 }
    }
    pub(crate) fn is_general(&self, across: bool) -> bool { self.formats[across as usize] == Format::plain() }

    /// Where the values of a place stand: from where to where each of them goes, one upon another if they do.
    pub fn stand(&self, place: usize, stack: Stack) -> Vec<Option<(f64, f64)>> {
        let values = || self.lines.iter().map(|line| line.values.get(place).copied().flatten());
        let all: f64 = values().flatten().map(maths::fabs).sum();
        let (mut above, mut below) = (0.0, 0.0);
        values().map(|value| {
            let value = value?;
            let value = match stack { Stack::Beside => return Some((0.0, value)), Stack::Sum => value, Stack::Share => if all > 0.0 { value / all } else { 0.0 } };
            let end = if value < 0.0 { &mut below } else { &mut above };
            let from = *end;
            *end += value;
            Some((from, *end))
        }).collect()
    }
}

/// The scale of an axis: its first and last value, and how far its lines are apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale { pub from: f64, pub to: f64, pub step: f64 }

impl Scale {
    /// For values from `least` to `most`, with lines at round numbers, at most `lines` of them; `zero`: it begins there.
    pub fn new(least: f64, most: f64, zero: bool, bounds: Bounds, lines: usize) -> Self {
        let (mut least, mut most) = if least <= most { (least, most) } else { (0.0, 1.0) };
        // From 0 too where the values are not all far from it.
        let far = most - least < maths::fabs(least).max(maths::fabs(most)) / 6.0;
        if zero || !far { (least, most) = (least.min(0.0), most.max(0.0)); }
        let given = (bounds.from.filter(|from| from.is_finite()), bounds.to.filter(|to| to.is_finite()));
        if let Some(from) = given.0 { least = from; }
        if let Some(to) = given.1 { most = to; }
        if most <= least { let more = if least == 0.0 { 1.0 } else { maths::fabs(least) / 10.0 }; if given.1.is_some() && given.0.is_none() { least = most - more; } else { most = least + more; } }
        let lines = lines.max(1) as f64;
        let spread = most - least;
        let step = bounds.step.filter(|step| *step > 0.0 && spread / step <= 4.0 * lines + 1.0).unwrap_or_else(|| {
            let least = spread / lines;
            let ten = maths::pow(10.0, maths::floor(maths::log10(least)));
            [1.0, 2.0, 5.0].map(|times| times * ten).into_iter().find(|step| *step >= least * 0.999_999).unwrap_or(10.0 * ten)
        });
        if !(step > 0.0 && step.is_finite() && spread.is_finite()) { return Self { from: 0.0, to: 1.0, step: 1.0 }; }
        // Bounds given stay where they are; the others are at a line.
        let (from, to) = (given.0.unwrap_or(maths::floor(least / step + 1e-9) * step), given.1.unwrap_or(maths::ceil(most / step - 1e-9) * step));
        let to = if to > from { to } else { from + step };
        Self { from: from.max(f64::MIN), to: to.min(f64::MAX), step }
    }
    /// The values its lines are at.
    pub fn lines(&self) -> impl Iterator<Item = f64> + '_ {
        let first = maths::ceil(self.from / self.step - 1e-6);
        (0..=1000).map(move |at| (first + at as f64) * self.step).take_while(|at| *at <= self.to + self.step * 1e-6)
    }
    /// Where a value is on it, from 0 to 1 if it is within.
    pub fn at(&self, value: f64) -> f64 { (value - self.from) / (self.to - self.from) }
}

/// What the lines of a scale are called.
pub fn labels(scale: &Scale, data: &Data, across: bool, share: bool) -> Vec<String> {
    if share { return scale.lines().map(|at| format!("{} %", maths::round(at * 100.0))).collect(); }
    // No more digits than the step has: 0.3 is no 0.30000000000000004.
    let round = |at: f64| { let ten = maths::pow(10.0, 1.0 - maths::floor(maths::log10(scale.step))); let near = maths::round(at * ten) / ten; if near.is_finite() { near } else { at } };
    let plain = |at: f64| general(round(at), 12, data.locale);
    if data.is_general(across) { return scale.lines().map(plain).collect(); }
    let own: Vec<String> = scale.lines().map(|at| data.text(round(at), across)).collect();
    // A format with fewer digits than the step has would write two lines alike.
    if own.windows(2).any(|two| two[0] == two[1]) { scale.lines().map(plain).collect() } else { own }
}

// --- As text ---

// A bar `length` eighths of a sign long, to the right.
fn bar(length: usize) -> String {
    let mut text = "█".repeat(length / 8);
    if length % 8 > 0 { text.push(['▏', '▎', '▍', '▌', '▋', '▊', '▉'][length % 8 - 1]); }
    text
}

fn cut(text: &str, width: usize) -> String { if text.chars().count() <= width { String::from(text) } else { text.chars().take(width.saturating_sub(1)).chain(['…']).take(width).collect() } }
fn padded(text: &str, width: usize) -> String { let text = cut(text, width); let room = width - text.chars().count(); text + &" ".repeat(room) }

/// The chart as lines of text no wider than `width`: a bar for each value, with the value after it.
pub fn text(chart: &Chart, data: &Data, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    if !data.title(chart).is_empty() { lines.push(cut(data.title(chart), width)); }
    if !data.has_numbers() { lines.push(cut("The chart's cells have no numbers", width)); return lines; }
    let (several, pie, points) = (data.lines.len() > 1, chart.kind == Kind::Pie, chart.kind == Kind::Points);
    // A pie shows one series, and the parts of it.
    let shown = if pie { &data.lines[..1] } else { &data.lines[..] };
    let names: Vec<String> = if points { (0..data.places()).map(|at| data.lines.iter().find_map(|line| line.across.get(at).copied().flatten()).map_or(String::new(), |x| data.text(x, true))).collect() } else { data.names.clone() };
    let widest = |texts: &mut dyn Iterator<Item = usize>, most: usize| texts.max().unwrap_or(0).min(most);
    let named = widest(&mut names.iter().map(|name| name.chars().count()), width / 4);
    let titled = if several && !pie { widest(&mut shown.iter().map(|line| line.name.chars().count()), width / 5) + 1 } else { 0 };
    let all: f64 = shown[0].values.iter().flatten().filter(|value| **value > 0.0).sum();
    let share = chart.stack == Stack::Share && several && !points;
    let value = |line: usize, place: usize| -> Option<(f64, String)> {
        let value = shown[line].values.get(place).copied().flatten()?;
        let part = |part: f64| format!("{} %", general(maths::round(part * 1000.0) / 10.0, 4, data.locale));
        Some(if pie { (value, format!("{}  {}", data.text(value, false), part(if all > 0.0 { value.max(0.0) / all } else { 0.0 }))) } else if share { let (from, to) = data.stand(place, Stack::Share)[line]?; (to - from, part(to - from)) } else { (value, data.text(value, false)) })
    };
    let texts = widest(&mut (0..data.places()).flat_map(|place| (0..shown.len()).map(move |line| (line, place))).filter_map(|(line, place)| value(line, place)).map(|(_, text)| text.chars().count()), width / 3);
    let room = width.saturating_sub(named + 1 + titled + 1 + texts).max(4);
    let (mut least, mut most) = (0.0f64, 0.0f64);
    for place in 0..data.places() { for line in 0..shown.len() { if let Some((value, _)) = value(line, place) { (least, most) = (least.min(value), most.max(value)); } } }
    // Bars of numbers below 0 end where the others begin, at the edge of a sign.
    let before = if least < 0.0 { (maths::ceil(-least / (most - least) * room as f64) as usize).clamp(1, room - 1) } else { 0 };
    let sign = |span: f64, signs: usize| if span > 0.0 { signs as f64 / span } else { f64::INFINITY };
    let sign = sign(most, room - before).min(sign(-least, before));
    // A pie shows the first series alone.
    if several && pie && chart.title.is_empty() { lines.push(cut(&shown[0].name, width)); }
    for (place, name) in names.iter().enumerate() {
        for line in 0..shown.len() {
            let mut text = padded(if line == 0 { name } else { "" }, named) + " ";
            if titled > 0 { text += &padded(&shown[line].name, titled - 1); text.push(' '); }
            if let Some((number, value)) = value(line, place) {
                let length = if number == 0.0 { 0.0 } else { maths::fabs(number) * sign };
                if number < 0.0 {
                    // From the right a sign is filled whole or by half.
                    let halves = (maths::round(length * 2.0) as usize).clamp(1, before * 2);
                    text += &" ".repeat(before - halves.div_ceil(2));
                    if halves % 2 > 0 { text.push('▐'); }
                    text += &"█".repeat(halves / 2);
                } else { text += &" ".repeat(before); text += &bar(maths::round(length * 8.0) as usize); }
                if !text.ends_with(' ') { text.push(' '); }
                text += &value;
            }
            lines.push(cut(text.trim_end(), width.max(8)));
        }
        if several && !pie && place + 1 < names.len() && shown.len() > 1 { lines.push(String::new()); }
    }
    if data.more > 0 { lines.push(format!("and {} more", data.more)); }
    lines
}
