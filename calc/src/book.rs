//! A book of sheets (259-APP-0288): cells, kept only where there is something, their formulas and what depends on what.
//!
//! A change marks the formulas it reaches, and only those are computed again. Cells that wait for others are kept in a
//! list, not on the stack, so a column of a hundred thousand sums, each on the one before, is no trouble. Cells that need
//! one another in a circle are found there and are `#CIRC!`.
use crate::column::Column;
use crate::dates::{self, Kind};
use crate::eval::{Criterion, Eval, Stop, TEXT};
use crate::face::{Face, Kept};
use crate::format::{Colour, Format};
use crate::formula::{exact, read_range, Area, At, Expression, Formula, Names, Operator, Shift, Wrong, COLUMNS, ROWS};
use crate::functions::{self, Shown};
use crate::lines::Lines;
use crate::readers::{look, Readers, LOOKS};
use crate::chart::{self, Charts};
use crate::rules::{Rule, Rules};
use crate::value::{general, general_within, read, Error, Locale, Value};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Done, /** Its value is to be computed again. */ Waiting, /** It is being computed, and waits for others. */ Busy }

#[derive(Clone, Debug)]
pub struct Cell { pub value: Value, pub formula: Option<Rc<Formula>>, /** Its number in the book's styles. */ pub style: u16, pub state: State }

/// Cells one under another with the same formula: what depends on what is looked up for all of them at once.
struct Run { last: u32, formula: Rc<Formula> }

/// How a sheet lies on a screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look { /** Columns that are not [`WIDTH`] wide; 0: hidden. */ pub widths: BTreeMap<u32, u16>, /** Rows the user hid. */ pub hidden: BTreeSet<u32>, /** How many of the first columns and rows stay on the screen. */ pub frozen: (u32, u32),
    pub filter: Option<Filter>, /** Rows the filter left out when it was last applied. */ pub filtered: Rows,
    /** How whole columns look, and whole rows, which go before them. */ pub columns: Lines, pub rows: Lines,
    /** Formats by conditions. */ pub rules: Rules, pub charts: Charts }

/// Which rows of a table are shown (259-APP-0292).
#[derive(Clone, Debug, PartialEq)]
pub struct Filter { pub columns: (u32, u32), /** The first one has the columns' names and is always shown. */ pub rows: (u32, u32), /** By column; a row is shown if it passes all. */ pub tests: BTreeMap<u32, Test> }
#[derive(Clone, Debug, PartialEq)]
pub enum Test { /** The cell shows one of these. */ Among(BTreeSet<String>), /** The cell is as these say, written as for COUNTIF: all of them, or `any`. */ Where { tests: Vec<String>, any: bool } } // with a point in numbers, whatever the user's sign is
/// A text that cells of a column show, as a test has it and as the user sees it, and how many cells have it.
pub struct Seen { pub text: String, pub shown: String, pub count: usize }

/// Rows, as runs of them one after another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows(Vec<(u32, u32)>);
impl Rows {
    pub const NONE: Self = Self(Vec::new());
    /// Of rows in their order.
    pub fn of(rows: impl Iterator<Item = u32>) -> Self { let mut all = Self::NONE; for row in rows { all.add((row, row)); } all }
    /// More rows, after those that are here.
    pub fn add(&mut self, rows: (u32, u32)) { match self.0.last_mut() { Some(last) if last.1 + 1 == rows.0 => last.1 = rows.1, _ => self.0.push(rows) } }
    pub fn has(&self, row: u32) -> bool { self.0.get(self.0.partition_point(|run| run.1 < row)).is_some_and(|run| run.0 <= row) }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn runs(&self) -> &[(u32, u32)] { &self.0 }
    pub fn count(&self) -> usize { self.0.iter().map(|(first, last)| (last - first) as usize + 1).sum() }
    /// `rows` without these, run by run.
    pub fn others(&self, rows: (u32, u32)) -> Vec<(u32, u32)> {
        let (mut others, mut from) = (Vec::new(), rows.0);
        for &(first, last) in &self.0[self.0.partition_point(|run| run.1 < rows.0)..] {
            if first > rows.1 { break; }
            if first > from { others.push((from, first - 1)); }
            from = last + 1;
        }
        if from <= rows.1 { others.push((from, rows.1)); }
        others
    }
}
/// How many characters a column shows if the user did not say.
pub const WIDTH: u16 = 10;
/// How many cells and sheets a book has at most; a file with more is refused, so none is written that is not read again.
pub const CELLS: usize = 1_000_000;
pub const SHEETS: usize = 1000;
impl Look {
    pub const NONE: Self = Self { widths: BTreeMap::new(), hidden: BTreeSet::new(), frozen: (0, 0), filter: None, filtered: Rows::NONE, columns: Lines::NONE, rows: Lines::NONE, rules: Rules::new(), charts: Charts::new() };
    pub fn width(&self, column: u32) -> u16 { self.widths.get(&column).copied().unwrap_or(WIDTH) }
    /// Whether a row is not shown, by the user or the filter.
    pub fn hides(&self, row: u32) -> bool { self.hidden.contains(&row) || self.filtered.has(row) }
}

pub struct Sheet { pub name: String, pub(crate) columns: Vec<Column>, runs: BTreeMap<(u32, u32), Run>, pub look: Look }

impl Sheet {
    fn new(name: &str) -> Self { Self { name: name.into(), columns: Vec::new(), runs: BTreeMap::new(), look: Look::default() } }
    pub fn columns_in(&self, (first, last): (u32, u32)) -> impl Iterator<Item = (u32, &Column)> { (first..).zip(self.columns.iter().skip(first as usize).take((last - first) as usize + 1)) }
    /// How many columns and rows from the first have something.
    pub fn used(&self) -> (u32, u32) { (self.columns.iter().rposition(|column| !column.is_empty()).map_or(0, |last| last as u32 + 1), self.columns.iter().filter_map(Column::last).map(|row| row + 1).max().unwrap_or(0)) }
    fn cell(&self, column: u32, row: u32) -> Option<&Cell> { self.columns.get(column as usize)?.get(row) }
    /// A column's cells as another book had them, their values with them; it has none here yet.
    pub(crate) fn lay(&mut self, column: u32, cells: Column) {
        for (&row, cell) in cells.iter() { if let Some(formula) = &cell.formula { self.run(column, row, formula); } }
        if self.columns.len() <= column as usize { self.columns.resize_with(column as usize + 1, Column::new); }
        self.columns[column as usize] = cells;
    }
    fn cell_mut(&mut self, column: u32, row: u32) -> Option<&mut Cell> { self.columns.get_mut(column as usize)?.get_mut(row) }

    fn unrun(&mut self, column: u32, row: u32) {
        let Some((&(_, first), _)) = self.runs.range(..=(column, row)).next_back().filter(|((at, _), run)| *at == column && run.last >= row) else { return };
        let Some(run) = self.runs.remove(&(column, first)) else { return };
        if row < run.last { self.runs.insert((column, row + 1), Run { last: run.last, formula: run.formula.clone() }); }
        if first < row { self.runs.insert((column, first), Run { last: row - 1, formula: run.formula }); }
    }
    fn run(&mut self, column: u32, row: u32, formula: &Rc<Formula>) {
        let after = self.runs.get(&(column, row + 1)).filter(|run| Rc::ptr_eq(&run.formula, formula)).map(|run| run.last);
        if after.is_some() { self.runs.remove(&(column, row + 1)); }
        let last = after.unwrap_or(row);
        match self.runs.range_mut(..=(column, row)).next_back() {
            Some((&(at, _), run)) if at == column && run.last + 1 == row && Rc::ptr_eq(&run.formula, formula) => run.last = last,
            _ => { self.runs.insert((column, row), Run { last, formula: formula.clone() }); }
        }
    }
}

/// How a cell is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Style { pub format: Rc<str>, parsed: Rc<Format>, pub face: Face }
impl Style {
    pub fn is_date(&self) -> bool { self.parsed.is_date() }
    pub(crate) fn parsed(&self) -> &Format { &self.parsed }
}

pub const GENERAL: &str = "General";

/// What a cell is given.
#[derive(Clone, Debug)]
pub enum Content { Value(Value), Formula(Rc<Formula>) }

pub struct Book {
    /// By their numbers, which stay the sheets' own.
    pub(crate) sheets: Vec<Option<Sheet>>,
    pub(crate) order: Vec<u32>,
    pub(crate) names: Vec<(Rc<str>, Result<Area, Error>)>,
    styles: Vec<Style>,
    // The style with this format and face.
    by_look: BTreeMap<(Rc<str>, Face), u16>,
    /// What the file says of its usual cell that is not shown: its font above all.
    pub usual: Kept,
    pub locale: Locale,
    now: f64,
    random: core::cell::Cell<u64>,
    waiting: Vec<At>,
    /// A file is being read: nothing depends on its cells yet.
    pub loading: bool,
    /// How many formulas were computed, for tests and the bench.
    pub computed: u64,
}

impl Names for Book {
    fn sheet(&self, name: &str) -> Option<u32> { self.order.iter().copied().find(|&sheet| self.sheet(sheet).is_some_and(|sheet| alike(&sheet.name, name))) }
    fn sheet_name(&self, sheet: u32) -> Option<&str> { self.sheet(sheet).map(|sheet| sheet.name.as_str()) }
}

fn alike(a: &str, b: &str) -> bool { a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase)) }

impl Book {
    /// A book with one sheet, `name`.
    pub fn new(name: &str, locale: Locale) -> Self {
        let general = Style { format: GENERAL.into(), parsed: Rc::new(Format::plain()), face: Face::default() };
        let sheet = Sheet::new(name);
        Self { sheets: vec![Some(sheet)], order: vec![0], names: Vec::new(), by_look: BTreeMap::from([((general.format.clone(), Face::default()), 0)]), usual: Kept::new(), styles: vec![general], locale, now: 0.0, random: core::cell::Cell::new(1), waiting: Vec::new(), loading: false, computed: 0 }
    }

    // --- Sheets and names ---

    pub fn sheet(&self, sheet: u32) -> Option<&Sheet> { self.sheets.get(sheet as usize)?.as_ref() }
    pub(crate) fn sheet_mut(&mut self, sheet: u32) -> Option<&mut Sheet> { self.sheets.get_mut(sheet as usize)?.as_mut() }
    /// The sheets' numbers in their order.
    pub fn sheets(&self) -> &[u32] { &self.order }
    /// How many numbers were given to sheets, those that are gone with them.
    pub(crate) fn numbers(&self) -> usize { self.sheets.len() }
    /// The next number is no sheet's.
    pub(crate) fn leave_number(&mut self) { self.sheets.push(None); }
    /// A chart by its number, and the sheet it is on.
    pub fn chart(&self, id: u32) -> Option<(u32, &Rc<chart::Chart>)> { self.order.iter().find_map(|&sheet| Some((sheet, self.sheet(sheet)?.look.charts.iter().find(|chart| chart.id == id)?))) }

    // Whether a sheet may be named so, but for `except` that has the name.
    fn may_name(&self, name: &str, except: Option<u32>) -> Result<(), &'static str> {
        if name.trim().is_empty() || name.chars().count() > 31 { return Err("a sheet's name has 1 to 31 characters"); }
        if name.contains(['[', ']', '*', '?', ':', '/', '\\']) || name.starts_with('\'') || name.ends_with('\'') { return Err("a sheet's name has none of [ ] * ? : / \\, nor ' at an end"); }
        if Names::sheet(self, name).is_some_and(|sheet| Some(sheet) != except) { return Err("another sheet has this name"); }
        Ok(())
    }
    pub fn add_sheet(&mut self, name: &str) -> Result<u32, &'static str> {
        self.may_name(name, None)?;
        self.sheets.push(Some(Sheet::new(name)));
        self.order.push(self.sheets.len() as u32 - 1);
        Ok(self.sheets.len() as u32 - 1)
    }
    /// A sheet a file has: its name may be one a user may not give, but is another's no more than theirs.
    pub(crate) fn add_read_sheet(&mut self, name: &str) -> u32 {
        let mut name = String::from(name);
        while name.trim().is_empty() || Names::sheet(self, &name).is_some() { name += "_"; }
        self.sheets.push(Some(Sheet::new(&name)));
        self.order.push(self.sheets.len() as u32 - 1);
        self.sheets.len() as u32 - 1
    }
    pub(crate) fn set_look(&mut self, sheet: u32, look: Look) { if let Some(sheet) = self.sheet_mut(sheet) { sheet.look = look; } }
    /// Formulas know a sheet by its number: they show its new name.
    pub fn rename_sheet(&mut self, sheet: u32, name: &str) -> Result<(), &'static str> {
        self.may_name(name, Some(sheet))?;
        if let Some(sheet) = self.sheet_mut(sheet) { sheet.name = name.into(); }
        Ok(())
    }
    pub fn move_sheet(&mut self, sheet: u32, to: usize) { if let Some(at) = self.order.iter().position(|&other| other == sheet) { self.order.remove(at); self.order.insert(to.min(self.order.len()), sheet); } }
    /// What refers to it is `#REF!` from then on.
    pub fn remove_sheet(&mut self, sheet: u32) -> Result<(), &'static str> {
        if self.order.len() < 2 { return Err("a book has at least one sheet"); }
        self.order.retain(|&other| other != sheet);
        if let Some(gone) = self.sheets.get_mut(sheet as usize) { *gone = None; }
        for (_, area) in &mut self.names { if area.is_ok_and(|area| area.sheet == sheet) { *area = Err(Error::Ref); } }
        self.all_wait();
        Ok(())
    }

    /// Gives `area` a name for formulas, or takes the name away.
    pub fn name(&mut self, name: &str, area: Option<Area>) -> Result<(), &'static str> {
        let good = name.starts_with(|c: char| c.is_alphabetic() || c == '_') && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && name.chars().count() <= 255;
        if !good || name.eq_ignore_ascii_case("true") || name.eq_ignore_ascii_case("false") { return Err("a name is of letters, digits, _ and ., a letter first"); }
        if read_range(name, At { sheet: 0, column: 0, row: 0 }, self).is_some() { return Err("a cell has this name"); }
        self.names.retain(|(other, _)| !alike(other, name));
        if let Some(area) = area { self.names.push((name.into(), Ok(area))); }
        let using: Vec<At> = self.formulas().filter(|(_, formula)| formula.names.iter().any(|other| alike(other, name))).map(|(at, _)| at).collect();
        self.wait(using);
        Ok(())
    }
    pub fn names(&self) -> impl Iterator<Item = (&str, Result<Area, Error>)> { self.names.iter().map(|(name, area)| (&**name, *area)) }
    pub fn named(&self, name: &str) -> Result<Area, Error> { self.names.iter().find(|(other, _)| alike(other, name)).map_or(Err(Error::Name), |(_, area)| *area) }

    // --- Cells ---

    pub fn cell(&self, at: At) -> Option<&Cell> { self.sheet(at.sheet)?.cell(at.column, at.row) }
    pub fn value(&self, at: At) -> &Value { self.cell(at).map_or(&Value::Empty, |cell| &cell.value) }
    /// Formulas one under another that are the same: their sheet, column and rows.
    pub(crate) fn runs(&self) -> impl Iterator<Item = (u32, u32, (u32, u32), &Rc<Formula>)> { self.order.iter().filter_map(|&sheet| Some((sheet, self.sheet(sheet)?))).flat_map(|(sheet, cells)| cells.runs.iter().map(move |(&(column, first), run)| (sheet, column, (first, run.last), &run.formula))) }
    pub(crate) fn formulas(&self) -> impl Iterator<Item = (At, &Rc<Formula>)> { self.order.iter().filter_map(|&sheet| self.sheet(sheet).map(|cells| (sheet, cells))).flat_map(|(sheet, cells)| cells.runs.iter().flat_map(move |(&(column, first), run)| (first..=run.last).map(move |row| (At { sheet, column, row }, &run.formula)))) }

    /// Gives a cell its content; how it is shown stays. Its value and those of what depends on it come with
    /// [`Book::compute`].
    pub fn set(&mut self, at: At, content: Content) {
        self.lay(at, content);
        if !self.loading { self.changed(vec![Area::cell(at)]); }
    }
    // The same without a word to what depends on it.
    fn lay(&mut self, at: At, content: Content) {
        if at.column >= COLUMNS || at.row >= ROWS { return; }
        let (value, formula) = match content { Content::Value(value) => (value, None), Content::Formula(formula) => (Value::Empty, Some(formula)) };
        let style = self.style_number(at);
        if value == Value::Empty && formula.is_none() && self.sheet(at.sheet).is_some_and(|sheet| sheet.look.style(at.column, at.row) == style) { self.take(at); } else { self.place(at, Cell { value, formula, style, state: State::Done }); }
    }
    // The place has no cell from then on.
    fn take(&mut self, at: At) {
        let Some(sheet) = self.sheet_mut(at.sheet) else { return };
        if sheet.cell(at.column, at.row).is_some_and(|cell| cell.formula.is_some()) { sheet.unrun(at.column, at.row); }
        if let Some(column) = sheet.columns.get_mut(at.column as usize) { column.remove(at.row); }
    }
    // It has this cell, as it is; a formula is to be computed.
    fn place(&mut self, at: At, cell: Cell) {
        if at.column >= COLUMNS || at.row >= ROWS { return; }
        // The same formula as the one above, below or beside is held once.
        let formula = cell.formula.map(|formula| self.shared(at, formula));
        let Some(sheet) = self.sheet_mut(at.sheet) else { return };
        if sheet.cell(at.column, at.row).is_some_and(|cell| cell.formula.is_some()) { sheet.unrun(at.column, at.row); }
        if sheet.columns.len() <= at.column as usize { sheet.columns.resize_with(at.column as usize + 1, Column::new); }
        if let Some(formula) = &formula { sheet.run(at.column, at.row, formula); }
        let (value, state) = if formula.is_some() { (Value::Empty, State::Waiting) } else { (cell.value, State::Done) };
        sheet.columns[at.column as usize].insert(at.row, Cell { value, formula, style: cell.style, state });
        if state == State::Waiting { self.waiting.push(at); }
    }
    fn shared(&self, at: At, formula: Rc<Formula>) -> Rc<Formula> {
        let beside = [(0i64, -1i64), (-1, 0), (0, 1)];
        beside.iter().filter_map(|&(column, row)| self.cell(At { sheet: at.sheet, column: u32::try_from(at.column as i64 + column).ok()?, row: u32::try_from(at.row as i64 + row).ok()? })?.formula.as_ref()).find(|other| ***other == *formula).cloned().unwrap_or(formula)
    }

    /// The cells of `area` that have something.
    pub fn held(&self, area: Area) -> Vec<(At, Cell)> {
        let Some(sheet) = self.sheet(area.sheet) else { return Vec::new() };
        sheet.columns_in(area.columns).flat_map(|(column, held)| held.range(area.rows.0..=area.rows.1).map(move |(&row, cell)| (At { sheet: area.sheet, column, row }, cell.clone()))).collect()
    }
    /// These areas get these cells as they are, and have nothing else.
    pub fn put(&mut self, areas: &[Area], cells: Vec<(At, Cell)>) {
        // From the last on: a cell at the end goes without the others moving up.
        for area in areas { for (at, _) in self.held(*area).into_iter().rev() { self.take(at); } }
        for (at, cell) in cells { self.place(at, cell); }
        // Many places changed at once: looking up what depends on each would take longer than computing all.
        if areas.len() > 64 { self.all_wait(); } else { self.changed(areas.to_vec()); }
    }
    /// The cells from `from` to `to`'s place and right and down of it, formulas with their references going along.
    pub fn copy(&mut self, from: Area, to: At) {
        let target = Area { sheet: to.sheet, columns: (to.column, (to.column + from.width() - 1).min(COLUMNS - 1)), rows: (to.row, (to.row + from.height() - 1).min(ROWS - 1)) };
        // All read first: the two may overlap.
        let cells = self.held(from).into_iter().map(|(at, cell)| (At { sheet: to.sheet, column: at.column - from.columns.0 + to.column, row: at.row - from.rows.0 + to.row }, cell)).filter(|(at, _)| target.has(*at)).collect();
        self.put(&[target], cells);
    }
    /// Empties cells; how they are shown goes too.
    pub fn clear(&mut self, area: Area) { self.put(&[area], Vec::new()); }
    /// How many cells have something.
    pub fn cells(&self) -> usize { self.sheets.iter().flatten().flat_map(|sheet| &sheet.columns).map(|column| column.len()).sum() }

    /// What the book's formulas are after the cells of `area` went to `to`, those in it at their new places: only what is
    /// another one than before, and all that moved.
    pub fn moved(&self, area: Area, to: At) -> Vec<(At, Cell)> {
        let mut cells = Vec::new();
        let target = Area { sheet: to.sheet, columns: (to.column, to.column + area.width() - 1), rows: (to.row, to.row + area.height() - 1) };
        for (at, formula) in self.formulas().filter(|(at, _)| !area.has(*at) && !target.has(*at)) {
            if let Some(moved) = formula.moved(area, to, at, at) { cells.push((at, Cell { value: Value::Empty, formula: Some(Rc::new(moved)), style: self.cell(at).map_or(0, |cell| cell.style), state: State::Waiting })); }
        }
        for (at, mut cell) in self.held(area) {
            let new = At { sheet: to.sheet, column: at.column - area.columns.0 + to.column, row: at.row - area.rows.0 + to.row };
            if let Some(formula) = &cell.formula { if let Some(moved) = formula.moved(area, to, at, new) { cell.formula = Some(Rc::new(moved)); } }
            cells.push((new, cell));
        }
        cells
    }

    // --- How cells are shown ---

    /// The cell's own style, or that of its row or column.
    pub fn style_number(&self, at: At) -> u16 { self.sheet(at.sheet).map_or(0, |sheet| sheet.cell(at.column, at.row).map_or_else(|| sheet.look.style(at.column, at.row), |cell| cell.style)) }
    pub fn style(&self, at: At) -> &Style { self.styles.get(self.style_number(at) as usize).unwrap_or(&self.styles[0]) }
    pub(crate) fn styles(&self) -> &[Style] { &self.styles }
    pub(crate) fn set_style(&mut self, at: At, style: u16) {
        let Some(sheet) = self.sheet_mut(at.sheet).filter(|_| at.column < COLUMNS && at.row < ROWS) else { return };
        let usual = sheet.look.style(at.column, at.row);
        match sheet.cell_mut(at.column, at.row) {
            Some(cell) => { cell.style = style; if style == usual && cell.value == Value::Empty && cell.formula.is_none() { sheet.columns[at.column as usize].remove(at.row); } }
            None if style != usual => {
                if sheet.columns.len() <= at.column as usize { sheet.columns.resize_with(at.column as usize + 1, Column::new); }
                sheet.columns[at.column as usize].insert(at.row, Cell { value: Value::Empty, formula: None, style, state: State::Done });
            }
            None => {}
        }
    }
    pub fn set_format(&mut self, at: At, format: &str) -> Result<(), Error> {
        let style = self.with_format(self.style_number(at), format)?;
        self.set_style(at, style);
        Ok(())
    }
    /// The number of the style with this format and face; a new one if there was none.
    pub fn style_of(&mut self, format: &str, face: Face) -> Result<u16, Error> {
        let key = (Rc::from(format), face);
        if let Some(style) = self.by_look.get(&key) { return Ok(*style); }
        // Many looks have the same few formats.
        let parsed = match self.styles.iter().find(|style| *style.format == *format) { Some(style) => style.parsed.clone(), None => Rc::new(Format::new(format)?) };
        let number = u16::try_from(self.styles.len()).map_err(|_| Error::Num)?;
        self.styles.push(Style { format: key.0.clone(), parsed, face: key.1.clone() });
        self.by_look.insert(key, number);
        Ok(number)
    }
    /// The style like that one but for its format, or its face.
    pub fn with_format(&mut self, style: u16, format: &str) -> Result<u16, Error> { let face = self.face(style).clone(); self.style_of(format, face) }
    pub fn with_face(&mut self, style: u16, face: Face) -> Result<u16, Error> { let format = self.styles.get(style as usize).unwrap_or(&self.styles[0]).format.clone(); self.style_of(&format, face) }
    pub fn face(&self, style: u16) -> &Face { &self.styles.get(style as usize).unwrap_or(&self.styles[0]).face }
    /// How cells look that have no style of their own, before there are others.
    pub(crate) fn set_usual(&mut self, face: Face, kept: Kept) {
        self.by_look = BTreeMap::from([((GENERAL.into(), face.clone()), 0)]);
        self.styles[0].face = face;
        self.usual = kept;
    }
    /// The cell as it is shown, and the colour its format asks for.
    pub fn shown(&self, at: At) -> (String, Option<Colour>) { self.style(at).parsed.show(self.value(at), self.locale) }
    /// The same in a column `width` characters wide: a number without a format loses digits, not its size, and one that
    /// still has no room is `###`. A text may be longer.
    pub fn shown_in(&self, at: At, width: usize) -> (String, Option<Colour>) { let style = self.style(at); self.shown_by(at, width, &style.parsed, &*style.format == GENERAL) }
    /// The same with a format that is not the cell's own; `plain`: it is the usual one.
    pub fn shown_by(&self, at: At, width: usize, format: &Format, plain: bool) -> (String, Option<Colour>) {
        let (text, colour) = format.show(self.value(at), self.locale);
        let Value::Number(number) = *self.value(at) else { return (text, colour) };
        if text.chars().count() <= width { return (text, colour); }
        let shorter = if plain { general_within(number, width, self.locale) } else { None };
        (shorter.unwrap_or_else(|| "#".repeat(width)), colour)
    }

    // --- What a user types ---

    pub fn date_format(&self) -> &'static str { if self.locale.russian { "dd.mm.yyyy" } else { "yyyy-mm-dd" } }
    /// The format a date or a time gets that comes without one.
    pub(crate) fn format_for(&self, number: f64, kind: Kind) -> &'static str {
        let seconds = dates::clock(number).3 != 0;
        match kind {
            Kind::Date => self.date_format(),
            Kind::Time => if number >= 1.0 { "[h]:mm:ss" } else if seconds { "hh:mm:ss" } else { "hh:mm" },
            Kind::Both => match (self.locale.russian, seconds) { (true, false) => "dd.mm.yyyy hh:mm", (true, true) => "dd.mm.yyyy hh:mm:ss", (false, false) => "yyyy-mm-dd hh:mm", (false, true) => "yyyy-mm-dd hh:mm:ss" },
        }
    }

    /// The cell takes what was typed: a formula after `=`, a number, a percentage, a date or a time, TRUE or FALSE, and
    /// otherwise a text; after `'` always a text.
    pub fn enter(&mut self, at: At, text: &str) -> Result<(), Wrong> {
        let format = self.style(at).format.clone();
        let plain = &*format == GENERAL;
        if let Some(rest) = text.strip_prefix('=').filter(|rest| !rest.trim().is_empty()) {
            let formula = Formula::new(rest, at, self, self.locale).map_err(|wrong| Wrong { at: wrong.at + 1, why: wrong.why })?;
            let format = if plain { self.format_of(&formula.expression, at) } else { None };
            self.set(at, Content::Formula(Rc::new(formula)));
            if let Some(format) = format { let _ = self.set_format(at, &format); }
            return Ok(());
        }
        let (value, format) = if &*format == "@" && !text.is_empty() { (Value::text(text), None) } else { self.typed(text) };
        if let Value::Text(text) = &value { if text.len() > TEXT && text.chars().count() > TEXT { return Err(Wrong { at: TEXT, why: "the text is too long for a cell" }); } }
        self.set(at, Content::Value(value));
        if let Some(format) = format.filter(|_| plain) { let _ = self.set_format(at, format); }
        Ok(())
    }

    /// The value a cell gets when this is typed into it.
    pub fn read_typed(&self, text: &str) -> Value { self.typed(text).0 }
    fn typed(&self, text: &str) -> (Value, Option<&'static str>) {
        let trimmed = text.trim();
        if text.is_empty() { return (Value::Empty, None); }
        if let Some(rest) = text.strip_prefix('\'') { return (Value::text(rest), None); }
        if let Some(number) = read(trimmed, self.locale) { return (Value::Number(number), trimmed.ends_with('%').then(|| if trimmed.contains(self.locale.point()) { "0.00%" } else { "0%" })); }
        if let Some((number, kind)) = dates::read_date(trimmed, self.locale) {
            return (Value::Number(number), Some(self.format_for(number, kind)));
        }
        if trimmed.eq_ignore_ascii_case("true") { return (Value::Logical(true), None); }
        if trimmed.eq_ignore_ascii_case("false") { return (Value::Logical(false), None); }
        if let Some(error) = Error::at_start(trimmed).filter(|error| error.name().len() == trimmed.len()) { return (Value::Error(error), None); }
        (Value::text(text), None)
    }

    /// What is edited in the cell: typed again, it gives the same.
    pub fn typed_text(&self, at: At) -> String {
        let Some(cell) = self.cell(at) else { return String::new() };
        if let Some(formula) = &cell.formula { return alloc::format!("={}", formula.text(at, self, self.locale)); }
        self.typed_value(&cell.value, at)
    }
    /// What gives the value where it is typed for the cell: a day in a cell with days is one.
    pub fn typed_value(&self, value: &Value, at: At) -> String {
        match value {
            Value::Empty => String::new(),
            Value::Number(number) => {
                let style = self.style(at);
                let like = if style.parsed.is_date() {
                    let (day, .., seconds) = dates::clock(*number);
                    let time = if seconds != 0 { "hh:mm:ss" } else { "hh:mm" };
                    let format = if *number < 1.0 { String::from(time) } else if *number == day as f64 { String::from(self.date_format()) } else { alloc::format!("{} {}", self.date_format(), time) };
                    Format::new(&format).ok().map(|format| format.show(value, self.locale).0)
                } else if style.format.ends_with('%') { Some(alloc::format!("{}%", general(number * 100.0, 15, self.locale))) } else { None };
                // Only if nothing of the number is lost so.
                like.filter(|text| self.typed(text).0 == *value).unwrap_or_else(|| exact(*number, self.locale))
            }
            Value::Logical(logical) => String::from(if *logical { "TRUE" } else { "FALSE" }),
            Value::Error(error) => String::from(error.name()),
            Value::Text(text) => if &*self.style(at).format == "@" || !text.starts_with(['=', '\'']) && self.typed(text).0 == *value { String::from(&**text) } else { alloc::format!("'{}", text) },
        }
    }

    // How a formula's value is shown when the user did not say: a date stays a date, and money money.
    fn format_of(&self, expression: &Expression, at: At) -> Option<String> {
        let is_date = |format: &Option<String>| format.as_ref().is_some_and(|format| Format::new(format).is_ok_and(|format| format.is_date()));
        match expression {
            Expression::Group(inner) | Expression::Plus(inner) | Expression::Minus(inner) => self.format_of(inner, at),
            Expression::Range(range) => { let area = range.area(at)?; let format = &self.style(At { sheet: area.sheet, column: area.columns.0, row: area.rows.0 }).format; (&**format != GENERAL && &**format != "@").then(|| String::from(&**format)) }
            Expression::Chain(first, rest) if rest.iter().all(|(operator, _)| matches!(operator, Operator::Add | Operator::Subtract)) => {
                let mut format = self.format_of(first, at);
                for (operator, part) in rest {
                    let other = self.format_of(part, at);
                    // Between two dates there are days.
                    if *operator == Operator::Subtract && is_date(&format) && is_date(&other) { format = None; } else if format.is_none() { format = other; }
                }
                format
            }
            Expression::Call(function, arguments) => {
                let function = &functions::ALL[*function as usize];
                match (function.shown, function.name) {
                    (Shown::Date, _) => Some(String::from(self.date_format())),
                    (Shown::Time, _) => Some(String::from("hh:mm:ss")),
                    (Shown::DateTime, _) => Some(alloc::format!("{} hh:mm", self.date_format())),
                    (_, "SUM" | "MIN" | "MAX" | "AVERAGE" | "MEDIAN" | "SUMIF") => self.format_of(arguments.first()?, at),
                    (_, "IF" | "IFERROR") => arguments.iter().skip((function.name == "IF") as usize).find_map(|argument| self.format_of(argument, at)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    // --- Rows and columns put in and taken out ---

    /// Puts rows or columns in, or takes them out; every reference in the book follows what it refers to. All formulas
    /// are computed again.
    pub fn shift(&mut self, shift: Shift) -> Result<(), &'static str> {
        let Some(sheet) = self.sheet(shift.sheet) else { return Ok(()) };
        let used = sheet.used();
        let (used, size) = if shift.rows { (used.1, ROWS) } else { (used.0, COLUMNS) };
        if shift.count > 0 && used > shift.at && used + shift.count as u32 > size { return Err("the last cells of the sheet are not empty: there is no room"); }
        let mut formulas: Vec<(At, Rc<Formula>)> = Vec::new();
        let mut last: Option<(Rc<Formula>, Rc<Formula>)> = None; // a formula and what became of it in the cell before
        for (at, formula) in self.formulas() {
            let mut to = at;
            if at.sheet == shift.sheet { let place = if shift.rows { &mut to.row } else { &mut to.column }; let Some(moved) = shift.place(*place) else { continue }; *place = moved; }
            let Some(moved) = formula.shifted(shift, at, to) else { continue };
            let moved = match &last { Some((old, new)) if Rc::ptr_eq(old, formula) && **new == moved => new.clone(), _ => Rc::new(moved) };
            last = Some((formula.clone(), moved.clone()));
            formulas.push((to, moved));
        }
        if let Some(sheet) = self.sheet_mut(shift.sheet) {
            let (at, count) = (shift.at, shift.count.unsigned_abs());
            if shift.rows {
                sheet.look.hidden = sheet.look.hidden.iter().filter_map(|&row| shift.place(row)).collect();
                sheet.look.filtered = Rows::of(sheet.look.filtered.0.iter().flat_map(|&(first, last)| first..=last).filter_map(|row| shift.place(row)));
                sheet.look.rows = sheet.look.rows.shifted(shift);
            } else { sheet.look.columns = sheet.look.columns.shifted(shift); sheet.look.widths = sheet.look.widths.iter().filter_map(|(&column, &width)| Some((shift.place(column)?, width))).collect(); }
            if shift.rows {
                for column in &mut sheet.columns { column.shift(at, shift.count); }
            } else {
                let columns = sheet.columns.len();
                if shift.count < 0 { sheet.columns.drain((at as usize).min(columns)..(at.saturating_add(count) as usize).min(columns)); }
                else if (at as usize) < columns { sheet.columns.splice(at as usize..at as usize, (0..count).map(|_| Column::new())); }
            }
        }
        self.give(formulas);
        let mut again = false;
        if let Some(sheet) = self.sheet_mut(shift.sheet) {
            sheet.look.filter = sheet.look.filter.take().and_then(|filter| {
                // Without the row of names there is no table.
                let (rows, columns) = if shift.rows { shift.place(filter.rows.0)?; (shift.span(filter.rows)?, filter.columns) } else { (filter.rows, shift.span(filter.columns)?) };
                let tests: BTreeMap<u32, Test> = filter.tests.iter().filter_map(|(&column, test)| Some((if shift.rows { column } else { shift.place(column)? }, test.clone()))).collect();
                again = tests.len() < filter.tests.len();
                Some(Filter { columns, rows, tests })
            });
            if sheet.look.filter.is_none() { sheet.look.filtered = Rows::NONE; }
        }
        for (_, area) in &mut self.names {
            let Ok(old) = area else { continue };
            if old.sheet != shift.sheet { continue; }
            let span = if shift.rows { &mut old.rows } else { &mut old.columns };
            match shift.span(*span) { Some(moved) => *span = moved, None => *area = Err(Error::Ref) }
        }
        // The rules and charts of all sheets may ask for its cells.
        for (number, sheet) in (0..).zip(&mut self.sheets).filter_map(|(number, sheet)| Some((number, sheet.as_mut()?))) {
            chart::changed(&mut sheet.look, |chart| chart.shifted(shift, number));
            if !sheet.look.rules.is_empty() { sheet.look.rules = sheet.look.rules.iter().filter_map(|rule| Rule::shifted(rule, shift).map(Rc::new)).collect(); }
        }
        // A column that had a test is gone, and its test with it.
        if again { self.sift(shift.sheet); }
        self.run_again();
        Ok(())
    }
    // Cells that have a formula get these ones; `run_again` follows.
    pub(crate) fn give(&mut self, formulas: Vec<(At, Rc<Formula>)>) { for (at, formula) in formulas { if let Some(cell) = self.sheet_mut(at.sheet).and_then(|sheet| sheet.cell_mut(at.column, at.row)) { cell.formula = Some(formula); } } }
    // Finds the runs of all formulas again, and has all of them computed.
    pub(crate) fn run_again(&mut self) {
        for sheet in self.sheets.iter_mut().flatten() {
            sheet.runs.clear();
            let Sheet { columns, runs, .. } = sheet;
            for (column, held) in columns.iter().enumerate() {
                let mut run: Option<(u32, Run)> = None;
                for (&row, cell) in held.iter() {
                    let Some(formula) = &cell.formula else { continue };
                    match &mut run {
                        Some((_, run)) if run.last + 1 == row && Rc::ptr_eq(&run.formula, formula) => run.last = row,
                        _ => if let Some((first, done)) = run.replace((row, Run { last: row, formula: formula.clone() })) { runs.insert((column as u32, first), done); },
                    }
                }
                if let Some((first, done)) = run { runs.insert((column as u32, first), done); }
            }
        }
        self.all_wait();
    }

    // --- Filters ---

    // Which rows of a sheet's table, from the one after its names on, do not pass; `except` a column's test.
    fn left_out(&self, filter: &Filter, sheet: u32, except: Option<u32>) -> Vec<bool> {
        let first = filter.rows.0 + 1;
        let mut out = vec![false; (filter.rows.1 + 1).saturating_sub(first) as usize];
        let Some(cells) = self.sheet(sheet) else { return out };
        let locale = self.locale.neutral();
        for (&column, test) in filter.tests.iter().filter(|(&column, _)| Some(column) != except) {
            let criteria: Vec<Criterion> = match test { Test::Where { tests, .. } => tests.iter().map(|test| Criterion::new(&Value::text(test), locale)).collect(), Test::Among(_) => Vec::new() };
            let passes = |cell: Option<&Cell>| {
                let value = cell.map_or(&Value::Empty, |cell| &cell.value);
                match test {
                    Test::Among(texts) => match value { Value::Empty => texts.contains(""), Value::Text(text) if cell.is_some_and(|cell| cell.style == 0) => texts.contains(&**text), _ => texts.contains(&self.shown_as(cell, locale)) },
                    Test::Where { any: true, .. } => criteria.iter().any(|one| one.passes(value)),
                    Test::Where { .. } => criteria.iter().all(|one| one.passes(value)),
                }
            };
            let empty = passes(None);
            let mut held = cells.columns.get(column as usize).map(|held| held.range(first..=filter.rows.1.max(first)).peekable());
            for (row, out) in (first..).zip(&mut out) {
                let cell = held.as_mut().and_then(|held| held.next_if(|(&at, _)| at == row)).map(|(_, cell)| cell);
                *out |= !if cell.is_some() { passes(cell) } else { empty };
            }
        }
        out
    }
    pub(crate) fn shown_as(&self, cell: Option<&Cell>, locale: Locale) -> String { cell.map_or(String::new(), |cell| self.styles.get(cell.style as usize).unwrap_or(&self.styles[0]).parsed.show(&cell.value, locale).0) }

    /// Applies a sheet's filter to the cells as they are now.
    pub fn sift(&mut self, sheet: u32) {
        let Some(filter) = self.sheet(sheet).and_then(|sheet| sheet.look.filter.as_ref()) else { return };
        let filtered = Rows::of((filter.rows.0 + 1..).zip(self.left_out(filter, sheet, None)).filter(|(_, out)| *out).map(|(row, _)| row));
        if let Some(sheet) = self.sheet_mut(sheet) { sheet.look.filtered = filtered; }
    }
    /// What the cells of a filtered column show, in the rows its other columns let pass, each text once and in their
    /// order; none if there are more than `most`.
    pub fn texts_of(&self, sheet: u32, column: u32, most: usize) -> Option<Vec<Seen>> {
        let (cells, locale) = (self.sheet(sheet)?, self.locale.neutral());
        let filter = cells.look.filter.as_ref()?;
        let mut found: BTreeMap<String, (Option<&Cell>, usize)> = BTreeMap::new();
        for (row, out) in (filter.rows.0 + 1..).zip(self.left_out(filter, sheet, Some(column))) {
            if out { continue; }
            let cell = cells.cell(column, row);
            found.entry(self.shown_as(cell, locale)).or_insert((cell, 0)).1 += 1;
            if found.len() > most { return None; }
        }
        let mut all: Vec<_> = found.into_iter().collect();
        let value = |cell: Option<&Cell>| cell.map_or(Value::Empty, |cell| cell.value.clone());
        all.sort_by(|(_, (a, _)), (_, (b, _))| value(*a).order(&value(*b)));
        Some(all.into_iter().map(|(text, (cell, count))| Seen { shown: if self.locale == locale { text.clone() } else { self.shown_as(cell, self.locale) }, text, count }).collect())
    }
    /// Which rows of a sheet are shown has changed: what counts only those is computed again.
    pub(crate) fn rows_changed(&mut self) {
        let seeing: Vec<At> = self.formulas().filter(|(_, formula)| formula.sees_rows).map(|(at, _)| at).collect();
        if seeing.is_empty() { return; }
        self.wait(seeing);
        self.compute();
    }

    // --- Computing ---

    pub(crate) fn all_wait(&mut self) {
        self.waiting = self.formulas().map(|(at, _)| at).collect();
        for sheet in self.sheets.iter_mut().flatten() { for column in &mut sheet.columns { for cell in column.values_mut() { if cell.formula.is_some() { cell.state = State::Waiting; } } } }
    }
    // These formulas are to be computed again, and what depends on them.
    fn wait(&mut self, all: Vec<At>) {
        for &at in &all { if let Some(cell) = self.sheet_mut(at.sheet).and_then(|sheet| sheet.cell_mut(at.column, at.row)).filter(|cell| cell.state == State::Done && cell.formula.is_some()) { cell.state = State::Waiting; self.waiting.push(at); } }
        self.changed(all.into_iter().map(Area::cell).collect());
    }

    // Marks every formula that depends on `areas`, and what depends on those.
    pub(crate) fn changed(&mut self, mut areas: Vec<Area>) {
        let (mut looks, mut readers) = (0, None);
        while let Some(area) = areas.pop() {
            let mut found = Vec::new();
            looks += 1;
            if looks > LOOKS { readers.get_or_insert_with(|| Readers::new(self)).of(self, area, &mut found); } else { for (sheet, column, rows, formula) in self.runs() { look(self, sheet, column, rows, formula, area, &mut found); } }
            for area in found {
                let (sheet, column) = (area.sheet, area.columns.0);
                let Some(cells) = self.sheets[sheet as usize].as_mut().and_then(|sheet| sheet.columns.get_mut(column as usize)) else { continue };
                for (&row, cell) in cells.range_mut(area.rows.0..=area.rows.1) {
                    if cell.state != State::Done || cell.formula.is_none() { continue; }
                    cell.state = State::Waiting;
                    self.waiting.push(At { sheet, column, row });
                    match areas.last_mut() { Some(last) if last.sheet == sheet && last.columns == (column, column) && last.rows.1 + 1 == row => last.rows.1 = row, _ => areas.push(Area::cell(At { sheet, column, row })) }
                }
            }
        }
    }

    /// The time that TODAY and NOW give, and new numbers of RAND: what has them is computed again.
    pub fn refresh(&mut self, now: f64) {
        self.now = now;
        self.random.set(self.random.get() ^ (now * 86_400_000.0) as u64 | 1);
        let volatile: Vec<At> = self.formulas().filter(|(_, formula)| formula.volatile).map(|(at, _)| at).collect();
        self.wait(volatile);
        self.compute();
    }
    pub fn now(&self) -> f64 { self.now }
    /// A number from 0 to 1, 1 left out (xorshift64*).
    pub fn random(&self) -> f64 {
        let mut state = self.random.get();
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        self.random.set(state);
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Computes what waits for it.
    pub fn compute(&mut self) {
        self.loading = false;
        let mut waiting = core::mem::take(&mut self.waiting);
        waiting.sort_unstable();
        for at in waiting { if self.cell(at).is_some_and(|cell| cell.state == State::Waiting) { self.compute_one(at); } }
    }

    // Goes from the cell to those it needs, and finds circles as Tarjan's algorithm finds the parts of a graph where each
    // comes to each: whichever cell is begun with, the same ones are in a circle.
    fn compute_one(&mut self, at: At) {
        let mut open = vec![Open::new(at, 0)]; // each needs the next one
        let mut circle: Vec<(At, usize)> = Vec::new(); // done with, and in a circle with one that is open still: the first they come back to
        while let Some(top) = open.len().checked_sub(1) {
            let Open { at, need, low, before, others } = open[top];
            if let Some((area, column, row)) = need {
                match self.next_undone(area, column, row) {
                    Some((other, State::Waiting)) => { open[top].need = Some((area, other.column, other.row)); open.push(Open::new(other, circle.len())); continue; }
                    Some((other, _)) => {
                        // Open, or in a circle with an open one: this one comes back there.
                        let back = match self.value(other) {
                            Value::Number(place) if *place >= 0.0 => *place as usize,
                            Value::Number(place) => {
                                // The one it came back to may itself be in the circle by now: the last that was open then
                                // and still is, is in it too.
                                let place = -*place as usize - 1;
                                circle[place].1.min(open.partition_point(|open| open.before <= place) - 1)
                            }
                            _ => top,
                        };
                        open[top] = Open { need: Some((area, other.column, other.row + 1)), low: low.min(back), ..open[top] };
                        continue;
                    }
                    // In a circle, what else it refers to may be in it too: so it does not matter which cell is begun with.
                    None if low <= top && let Some((area, next)) = self.reference(at, others) => { open[top] = Open { need: Some((area, area.columns.0, area.rows.0)), others: next, ..open[top] }; continue; }
                    None if low == top => {
                        for (at, _) in circle.drain(before..) { self.finish(at, Value::Error(Error::Circ)); }
                        self.finish(at, Value::Error(Error::Circ));
                        open.pop();
                        continue;
                    }
                    None if low < top => { self.busy(at, -(circle.len() as f64) - 1.0); circle.push((at, low)); open.pop(); continue; }
                    None => open[top].need = None,
                }
            }
            self.busy(at, top as f64);
            let Some(formula) = self.cell(at).and_then(|cell| cell.formula.clone()) else { self.finish(at, Value::Empty); open.pop(); continue };
            let value = match (Eval { book: self, at }).whole(&formula.expression) {
                Ok(value) => value,
                Err(Stop::Error(error)) => Value::Error(error),
                Err(Stop::Need(area)) => { open[top].need = Some((area, area.columns.0, area.rows.0)); continue; }
            };
            self.computed += 1;
            self.finish(at, value);
            open.pop();
        }
    }
    // The next area that the formula of a cell refers to, from the reference `from` on, and which is next after it.
    fn reference(&self, at: At, from: usize) -> Option<(Area, usize)> {
        let formula = self.cell(at)?.formula.as_ref()?;
        let areas = formula.ranges.iter().map(|range| range.area(at)).chain(formula.names.iter().map(|name| self.named(name).ok()));
        areas.enumerate().skip(from).find_map(|(n, area)| Some((area?, n + 1)))
    }
    // While a cell is computed its value is its place among the open ones, or below 0 that among those in circles.
    fn busy(&mut self, at: At, place: f64) { if let Some(cell) = self.sheet_mut(at.sheet).and_then(|sheet| sheet.cell_mut(at.column, at.row)) { cell.value = Value::Number(place); cell.state = State::Busy; } }
    fn finish(&mut self, at: At, value: Value) { if let Some(cell) = self.sheet_mut(at.sheet).and_then(|sheet| sheet.cell_mut(at.column, at.row)) { cell.value = value; cell.state = State::Done; } }
    // The first cell of `area` from a place on that is not computed.
    fn next_undone(&self, area: Area, column: u32, row: u32) -> Option<(At, State)> {
        let (column, row) = if row > area.rows.1 { (column + 1, area.rows.0) } else { (column, row) };
        if column > area.columns.1 { return None; }
        self.sheet(area.sheet)?.columns_in((column, area.columns.1)).find_map(|(at, held)| held.range(if at == column { row } else { area.rows.0 }..=area.rows.1).find(|(_, cell)| cell.state != State::Done).map(|(&row, cell)| (At { sheet: area.sheet, column: at, row }, cell.state)))
    }

    /// The value of a formula that is in no cell, as if it were in `at`; `text` may have the `=`.
    pub fn evaluate(&mut self, text: &str, at: At) -> Result<Value, Wrong> { self.answer(text, at).map(|(value, _)| value) }
    /// The same, and whether a cell would show it as a date or a time.
    pub fn answer(&mut self, text: &str, at: At) -> Result<(Value, bool), Wrong> {
        self.compute();
        let formula = Formula::new(text.strip_prefix('=').unwrap_or(text), at, self, self.locale)?;
        let value = match (Eval { book: self, at }).whole(&formula.expression) { Ok(value) => value, Err(Stop::Error(error)) => Value::Error(error), Err(Stop::Need(_)) => Value::Error(Error::Circ) };
        let is_date = self.format_of(&formula.expression, at).is_some_and(|format| Format::new(&format).is_ok_and(|format| format.is_date()));
        Ok((value, is_date))
    }
}

/// A cell that is being computed.
#[derive(Clone, Copy)]
struct Open { at: At, /** The cells it looks through, and from which column and row on. */ need: Option<(Area, u32, u32)>, /** The first open one it comes back to. */ low: usize, /** How many were in circles before it. */ before: usize, /** In a circle: which of its references are looked through. */ others: usize }
impl Open { fn new(at: At, before: usize) -> Self { Self { at, need: None, low: usize::MAX, before, others: 0 } } }

/// A whole sheet as an area.
pub fn all_of(sheet: u32) -> Area { Area { sheet, columns: (0, COLUMNS - 1), rows: (0, ROWS - 1) } }
