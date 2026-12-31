//! A book that is worked on (259-APP-0289): every change is a step that can be undone and done again.
//!
//! A step holds what was there before; taking it back gives the step that does it again, so both ways are the same code.
use crate::book::{Book, Cell, Content, Filter, Look, Rows, Sheet, Test, CELLS, GENERAL, SHEETS};
use crate::dates;
use crate::cell_styles::{line_at, set_lines, Edge, EDGES};
use crate::face::Face;
use crate::lines::{settle, whole, Ground};
use crate::formula::{column_name, Area, At, Formula, Shift, Wrong, COLUMNS, ROWS};
use crate::chart::{self, Charts};
use crate::rules::{self, Rule, Rules};
use crate::value::{Error, Value};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// How many steps can be undone at most, and how much memory they may take.
pub const STEPS: usize = 1000;
pub const MEMORY: usize = 32 << 20;
/// How many cells one change may make: each takes about 60 bytes, and four times that while it is made.
pub const AT_ONCE: usize = 300_000;

type Named = Vec<(Rc<str>, Result<Area, Error>)>;

/// What is put back to undo a change.
enum Part {
    /// What these areas held.
    Cells(Vec<Area>, Vec<(At, Cell)>),
    /// The shift that takes back another one, the cells that one took out, and the formulas, names, rules and charts of
    /// all sheets as they were.
    Shift { shift: Shift, lost: Vec<(At, Cell)>, formulas: Vec<(At, Rc<Formula>)>, names: Named, look: Look, rules: Vec<(u32, Rules, Charts)> },
    Look(u32, Look),
    Names(Named),
    /// A sheet's name.
    Name(u32, String),
    /// A sheet that was there, and at which place; or that there was none.
    Sheet(u32, Option<(usize, Box<Sheet>)>),
    Order(Vec<u32>),
    /// All of it: another one was put in its place.
    Book(Box<Book>),
}

impl Part {
    fn memory(&self) -> usize {
        match self { Part::Cells(areas, cells) => areas.len() * 24 + cells.len() * 64, Part::Shift { lost, formulas, .. } => lost.len() * 64 + formulas.len() * 24, Part::Book(book) => book.cells() * 64, Part::Sheet(_, Some((_, sheet))) => sheet.columns.iter().map(|column| column.len()).sum::<usize>() * 64, Part::Look(_, look) => 256 + look.rules.iter().filter(|rule| Rc::strong_count(rule) == 1).map(|rule| 24 * rule.areas.len()).sum::<usize>(), _ => 256 }
    }
}

/// What is selected: the cell the keys go to, and the one opposite to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place { pub cursor: At, pub anchor: Option<At>, /** Whole columns or whole rows. */ pub whole: Whole }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Whole { #[default] No, Columns, Rows, All }

impl Place {
    pub fn at(cursor: At) -> Self { Self { cursor, anchor: None, whole: Whole::No } }
    pub fn area(&self) -> Area {
        let (a, b) = (self.cursor, self.anchor.unwrap_or(self.cursor));
        let (all_columns, all_rows) = ((0, COLUMNS - 1), (0, ROWS - 1));
        Area { sheet: a.sheet, columns: if matches!(self.whole, Whole::Rows | Whole::All) { all_columns } else { (a.column.min(b.column), a.column.max(b.column)) }, rows: if matches!(self.whole, Whole::Columns | Whole::All) { all_rows } else { (a.row.min(b.row), a.row.max(b.row)) } }
    }
}

struct Step { parts: Vec<Part>, what: &'static str, /** What was selected before it. */ place: Place, id: u64 }

/// Cells copied or cut.
#[derive(Clone)]
pub struct Clip { pub area: Area, cells: Vec<(At, Cell)>, /** How places look that have no cell: of whole columns and rows. */ ground: Ground, /** Formats by conditions. */ rules: Vec<Rule>, /** They go away from there when they are pasted. */ pub cut: bool }

/// A column a table is put in order by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct By { pub column: u32, /** The largest first. */ pub down: bool }

/// Where lines are drawn: of each of the selected cells, or of some of their edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Places { /** Around each cell. */ Each, /** Around all of them. */ Around, /** Between them, not around. */ Between, Rows, Columns, Above, Below, Left, Right }
impl Places {
    // Their outer edges.
    fn outside(self) -> &'static [Edge] { match self { Places::Each | Places::Around => &EDGES, Places::Between | Places::Rows | Places::Columns => &[], Places::Above => &EDGES[..1], Places::Below => &EDGES[1..2], Places::Left => &EDGES[2..3], Places::Right => &EDGES[3..] } }
}
/// The places by their names.
pub const PLACES: [(&str, Places); 9] = [("around each cell", Places::Each), ("around them all", Places::Around), ("between the cells", Places::Between), ("between the rows", Places::Rows), ("between the columns", Places::Columns), ("above", Places::Above), ("below", Places::Below), ("on the left", Places::Left), ("on the right", Places::Right)];

/// What of copied cells is pasted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What { All, Values, Formats }

pub type Done<T = ()> = Result<T, &'static str>;
const TOO_MANY: &str = "too many cells at once";
const TOO_MANY_RULES: &str = "the formats by conditions would be in too many places";

pub struct Work { pub book: Book, undone: Vec<Step>, done: VecDeque<Step>, /** What is selected now: kept with a step. */ pub place: Place, next: u64, saved: u64, /** Another one after each change. */ pub version: u64, /** The look of a sheet that is not there. */ none: Look }

impl Work {
    pub fn new(book: Book) -> Self {
        let sheet = book.sheets().first().copied().unwrap_or(0);
        Self { book, undone: Vec::new(), done: VecDeque::new(), place: Place::at(At { sheet, column: 0, row: 0 }), next: 1, saved: 0, version: 0, none: Look::NONE }
    }

    // --- Undo ---

    /// The last change that is in the book: no two states of it have the same.
    pub fn now(&self) -> u64 { self.done.back().map_or(0, |step| step.id) }
    pub fn modified(&self) -> bool { self.now() != self.saved }
    pub fn mark_saved(&mut self) { self.saved = self.now(); }
    /// How many steps can be undone and done again.
    pub fn steps(&self) -> (usize, usize) { (self.done.len(), self.undone.len()) }

    fn did(&mut self, what: &'static str, parts: Vec<Part>) {
        self.undone.clear();
        self.done.push_back(Step { parts, what, place: self.place, id: self.next });
        self.next += 1;
        self.version += 1;
        self.book.compute();
        while self.done.len() > STEPS || self.done.len() > 1 && self.done.iter().flat_map(|step| &step.parts).map(Part::memory).sum::<usize>() > MEMORY {
            // The book as it was opened cannot be come back to any more.
            if self.saved == 0 { self.saved = u64::MAX; }
            self.done.pop_front();
        }
    }

    /// Another book takes this one's place, which is a change like others.
    pub fn restore(&mut self, book: Book, at: At) {
        let before = core::mem::replace(&mut self.book, book);
        self.did("what was not saved", vec![Part::Book(Box::new(before))]);
        self.place = Place::at(at);
    }

    /// Takes the last change back: what it was, and what was selected then is selected again.
    pub fn undo(&mut self) -> Option<&'static str> { let step = self.done.pop_back()?; let (step, what) = self.turned(step); self.undone.push(step); Some(what) }
    pub fn redo(&mut self) -> Option<&'static str> { let step = self.undone.pop()?; let (step, what) = self.turned(step); self.done.push_back(step); Some(what) }

    fn turned(&mut self, step: Step) -> (Step, &'static str) {
        self.place = step.place;
        // The last part first; doing it again turns the order round once more.
        let parts = step.parts.into_iter().rev().map(|part| self.turn(part)).collect();
        self.version += 1;
        self.book.compute();
        if self.book.sheet(self.place.cursor.sheet).is_none() { self.place = Place::at(At { sheet: self.book.sheets()[0], column: 0, row: 0 }); }
        (Step { parts, ..step }, step.what)
    }

    // Puts back what a part holds, and gives what was there.
    fn turn(&mut self, part: Part) -> Part {
        let book = &mut self.book;
        match part {
            Part::Cells(areas, cells) => { let before = areas.iter().flat_map(|area| book.held(*area)).collect(); book.put(&areas, cells); Part::Cells(areas, before) }
            Part::Shift { shift, lost, formulas, names, look, rules } => {
                let back = Self::before(book, shift);
                // A shift that was possible can be taken back: nothing stands in its way.
                let _ = book.shift(shift);
                book.put(&[], lost);
                if !formulas.is_empty() { book.give(formulas); }
                book.names = names;
                for (number, rules, charts) in rules { if let Some(sheet) = book.sheet_mut(number) { (sheet.look.rules, sheet.look.charts) = (rules, charts); } }
                if let Some(sheet) = book.sheet_mut(shift.sheet) { sheet.look = look; }
                book.run_again();
                back
            }
            Part::Look(number, look) => { let before = book.sheet_mut(number).map(|sheet| core::mem::replace(&mut sheet.look, look)); book.rows_changed(); Part::Look(number, before.unwrap_or_default()) }
            Part::Names(names) => { let before = core::mem::replace(&mut book.names, names); book.all_wait(); Part::Names(before) }
            Part::Name(number, name) => { let before = book.sheet_mut(number).map(|sheet| core::mem::replace(&mut sheet.name, name)); Part::Name(number, before.unwrap_or_default()) }
            Part::Sheet(number, there) => {
                let place = book.order.iter().position(|&other| other == number);
                let before = book.sheets.get_mut(number as usize).and_then(Option::take).zip(place).map(|(sheet, place)| (place, Box::new(sheet)));
                if let Some(place) = place { book.order.remove(place); }
                if let Some((place, sheet)) = there { book.order.insert(place.min(book.order.len()), number); if let Some(slot) = book.sheets.get_mut(number as usize) { *slot = Some(*sheet); } }
                book.all_wait();
                Part::Sheet(number, before)
            }
            Part::Order(order) => Part::Order(core::mem::replace(&mut book.order, order)),
            Part::Book(other) => Part::Book(Box::new(core::mem::replace(book, *other))),
        }
    }

    // What takes a shift back.
    fn before(book: &Book, shift: Shift) -> Part {
        let gone = (shift.at, shift.at.saturating_add(shift.count.unsigned_abs()) - 1);
        let gone = if shift.rows { Area { sheet: shift.sheet, columns: (0, COLUMNS - 1), rows: gone } } else { Area { sheet: shift.sheet, columns: gone, rows: (0, ROWS - 1) } };
        Part::Shift {
            shift: Shift { count: -shift.count, ..shift }, lost: if shift.count < 0 { book.held(gone) } else { Vec::new() },
            formulas: book.formulas().map(|(at, formula)| (at, formula.clone())).collect(), names: book.names.clone(), look: book.sheet(shift.sheet).map(|sheet| sheet.look.clone()).unwrap_or_default(),
            rules: book.sheets().iter().filter_map(|&number| Some((number, &book.sheet(number)?.look))).filter(|(_, look)| !look.rules.is_empty() || !look.charts.is_empty()).map(|(number, look)| (number, look.rules.clone(), look.charts.clone())).collect(),
        }
    }

    // --- Cells ---

    fn room(&self, more: u64) -> Done { if more > AT_ONCE as u64 || self.book.cells() as u64 + more > CELLS as u64 { Err(TOO_MANY) } else { Ok(()) } }
    // What of an area the filter leaves on the screen: a change of what is selected goes by it, and no further.
    fn shown(&self, area: Area) -> Vec<Area> {
        match self.book.sheet(area.sheet) { Some(sheet) if !sheet.look.filtered.is_empty() && area.height() > 1 => sheet.look.filtered.others(area.rows).into_iter().map(|rows| Area { rows, ..area }).collect(), _ => vec![area] }
    }
    // Only an area without such rows.
    fn unfiltered(&self, area: Area) -> Done { if self.shown(area) == [area] { Ok(()) } else { Err("rows the filter hides are in the way: show all rows first") } }
    // Areas of one sheet get these cells, and places without one look as `want` has it; `after`: how the sheet lies then.
    fn change(&mut self, what: &'static str, areas: Vec<Area>, cells: impl IntoIterator<Item = (At, Cell)>, want: &Ground, after: Option<Look>) -> Done {
        let parts = self.changed(areas, cells, want, after)?;
        if !parts.is_empty() { self.did(what, parts); }
        Ok(())
    }
    // The same as a part of a step.
    fn changed(&mut self, areas: Vec<Area>, cells: impl IntoIterator<Item = (At, Cell)>, want: &Ground, after: Option<Look>) -> Done<Vec<Part>> {
        let Some(sheet) = areas.first().map(|area| area.sheet) else { return Ok(Vec::new()) };
        let look = self.look_of(sheet);
        let cells = settle(after.as_ref().unwrap_or(&look), want, &areas, cells.into_iter().collect(), AT_ONCE as u64).ok_or(TOO_MANY)?;
        let before: Vec<_> = areas.iter().flat_map(|area| self.book.held(*area)).collect();
        self.room(cells.len().saturating_sub(before.len()) as u64)?;
        self.book.put(&areas, cells.into_iter().collect());
        let mut parts = vec![Part::Cells(areas, before)];
        if let Some(after) = after.filter(|after| *after != look) { self.book.set_look(sheet, after); parts.push(Part::Look(sheet, look)); }
        Ok(parts)
    }
    fn look_of(&self, sheet: u32) -> Look { self.book.sheet(sheet).map(|sheet| sheet.look.clone()).unwrap_or_default() }
    // The cells of an area, and cells for places that look as their rows and columns do.
    fn full(&self, area: Area) -> Done<Vec<(At, Cell)>> {
        let held = self.book.held(area);
        let Some(sheet) = self.book.sheet(area.sheet).filter(|sheet| sheet.look.is_lined()) else { return Ok(held) };
        Ok(settle(&Look::NONE, &Ground::of(&sheet.look), &[area], held.into_iter().collect(), AT_ONCE as u64).ok_or(TOO_MANY)?.into_iter().collect())
    }

    /// The cell takes what was typed, and the rest of what is selected with it if `all`.
    pub fn enter(&mut self, text: &str, all: bool) -> Result<(), Wrong> {
        let (at, area) = (self.place.cursor, self.place.area());
        let area = if all { area } else { Area::cell(at) };
        if self.room(size(area)).is_err() { return Err(Wrong { at: 0, why: TOO_MANY }); }
        let mut areas = self.shown(area);
        if !areas.iter().any(|area| area.has(at)) { areas.push(Area::cell(at)); }
        let before = areas.iter().flat_map(|area| self.book.held(*area)).collect();
        self.book.enter(at, text)?;
        if all && area.single().is_none() {
            let clip = Clip { area: Area::cell(at), cells: self.full(Area::cell(at)).unwrap_or_default(), ground: Ground::USUAL, rules: Vec::new(), cut: false };
            let cells = areas.iter().flat_map(|area| self.tiles(&clip, *area, What::All, &Ground::USUAL)).collect();
            // No more than are selected, which is not too many.
            let cells = settle(&self.look_of(at.sheet), &Ground::USUAL, &areas, cells, AT_ONCE as u64).unwrap_or_default();
            self.book.put(&areas, cells.into_iter().collect());
        }
        self.did("typing", vec![Part::Cells(areas, before)]);
        Ok(())
    }

    /// Empties what is selected; how the cells are shown stays.
    pub fn clear(&mut self) {
        let areas = self.shown(self.place.area());
        let cells: Vec<_> = areas.iter().flat_map(|area| self.book.held(*area)).map(|(at, cell)| (at, Cell { value: Value::Empty, formula: None, ..cell })).collect();
        // No cell is added, so there are never too many.
        let _ = self.change("clearing", areas, cells, &Ground::of(&self.look_of(self.place.cursor.sheet)), None);
    }

    /// What is selected; of a filtered table the rows shown, as if there were no others.
    pub fn clip(&self, cut: bool) -> Done<Clip> {
        let area = self.place.area();
        if cut { self.unfiltered(area)?; }
        let (mut cells, mut rows, mut own) = (Vec::new(), 0, Vec::new());
        let parts = self.shown(area);
        // Whole columns and rows take their look along as such.
        let lined = parts == [area] && whole(area) != (false, false);
        for part in parts {
            cells.extend((if lined { self.book.held(part) } else { self.full(part)? }).into_iter().map(|(at, cell)| (At { row: at.row - part.rows.0 + area.rows.0 + rows, ..at }, cell)));
            let row = |row: u32| row - part.rows.0 + area.rows.0 + rows;
            own.extend(rules::placed(rules::within(&self.look().rules, part), |its| Area { rows: (row(its.rows.0), row(its.rows.1)), ..its }));
            rows += part.height();
        }
        if rows == 0 { return Err("the filter hides all of it"); }
        Ok(Clip { area: Area { rows: (area.rows.0, area.rows.0 + rows - 1), ..area }, cells, ground: if lined { Ground::of(&self.look_of(area.sheet)) } else { Ground::USUAL }, rules: own, cut })
    }

    // The cells of `clip` over all of `to`, once and again, where places without one look as `want` has it.
    fn tiles(&self, clip: &Clip, to: Area, what: What, want: &Ground) -> Vec<(At, Cell)> {
        let mut cells: BTreeMap<At, Cell> = if what == What::All { BTreeMap::new() } else { self.book.held(to).into_iter().collect() };
        if what == What::Formats { cells.retain(|at, cell| { cell.style = want.style(*at); cell.value != Value::Empty || cell.formula.is_some() }); }
        for (at, cell) in &clip.cells {
            let (column, row) = (at.column - clip.area.columns.0 + to.columns.0, at.row - clip.area.rows.0 + to.rows.0);
            for column in (column..=to.columns.1).step_by(clip.area.width() as usize) {
                for row in (row..=to.rows.1).step_by(clip.area.height() as usize) {
                    let at = At { sheet: to.sheet, column, row };
                    match what {
                        What::All => { cells.insert(at, cell.clone()); }
                        What::Values => { let style = self.book.style_number(at); cells.insert(at, Cell { formula: None, style, ..cell.clone() }); }
                        What::Formats => { cells.entry(at).or_insert_with(|| Cell { value: Value::Empty, formula: None, ..cell.clone() }).style = cell.style; }
                    }
                }
            }
        }
        cells.into_iter().collect()
    }

    /// Pastes: over all that is selected, if copied cells fit into it a whole number of times. What was pasted into is
    /// selected.
    pub fn paste(&mut self, clip: &Clip, what: What) -> Done {
        let (selected, (width, height)) = (self.place.area(), (clip.area.width(), clip.area.height()));
        let to = At { sheet: selected.sheet, column: selected.columns.0, row: selected.rows.0 };
        if to.column + width > COLUMNS || to.row + height > ROWS { return Err("the sheet ends before the last of the cells"); }
        if clip.cut { return self.move_to(clip, to); }
        let whole = |span: u32, of: u32| if span.is_multiple_of(of) { span } else { of };
        let area = Area { sheet: to.sheet, columns: (to.column, to.column + whole(selected.width(), width) - 1), rows: (to.row, to.row + whole(selected.height(), height) - 1) };
        self.room((size(area) / size(clip.area)).saturating_mul(clip.cells.len() as u64))?;
        // One row goes into each that is shown.
        let areas = if height == 1 { self.shown(area) } else { self.unfiltered(area)?; vec![area] };
        let mut look = self.look_of(to.sheet);
        let want = if what == What::Values { Ground::of(&look) } else { clip.ground.tiled(clip.area, area) };
        if what != What::Values && areas == [area] { want.lay(&mut look, area); }
        if what != What::Values { Self::rule(&mut look, &clip.rules, clip.area, &areas)?; }
        let cells: Vec<_> = areas.iter().flat_map(|area| self.tiles(clip, *area, what, &want)).collect();
        self.change("pasting", areas, cells, &want, Some(look))?;
        self.select(area);
        Ok(())
    }

    // Areas get the rules `own` of the cells of `from`, once and again, and have no others.
    fn rule(look: &mut Look, own: &[Rule], from: Area, areas: &[Area]) -> Done {
        let mut more = Vec::new();
        for area in areas {
            rules::clear(&mut look.rules, *area);
            if !own.is_empty() { more.extend(rules::tiled(own, from, *area).ok_or(TOO_MANY_RULES)?); }
        }
        rules::add(&mut look.rules, more).ok_or(TOO_MANY_RULES)
    }

    // The cells cut go to `to`, and all that refers to them follows.
    fn move_to(&mut self, clip: &Clip, to: At) -> Done {
        let from = clip.area;
        let area = Area { sheet: to.sheet, columns: (to.column, to.column + from.width() - 1), rows: (to.row, to.row + from.height() - 1) };
        if self.book.sheet(from.sheet).is_none() { return Err("the cells that were cut are gone"); }
        self.unfiltered(from)?;
        self.unfiltered(area)?;
        let new = |at: At| At { sheet: to.sheet, column: at.column - from.columns.0 + to.column, row: at.row - from.rows.0 + to.row };
        let (whole, looks) = (whole(from), [self.look_of(from.sheet), self.look_of(to.sheet)]);
        let (mut here, mut there) = (BTreeMap::new(), Vec::new());
        // Whole columns and rows take their look along as such, others in cells.
        let mut want = Ground::USUAL;
        if whole != (false, false) { want = Ground::of(&looks[0]).tiled(from, area); } else { here.extend(self.full(from)?.into_iter().map(|(at, cell)| (new(at), cell))); }
        for (at, cell) in self.book.moved(from, to) { if area.has(at) { here.insert(at, cell); } else if !from.has(at) { there.push((at, cell)); } }
        let mut left = looks[0].clone();
        if whole.0 { left.line_columns(from.columns, 0); }
        if whole.1 { left.line_rows(from.rows, 0); }
        let mut look = if from.sheet == to.sheet { left.clone() } else { looks[1].clone() };
        want.lay(&mut look, area);
        // Rules go along with their cells, and what they and charts ask for is followed in all sheets.
        let own: Vec<Rule> = rules::within(&looks[0].rules, from).iter().map(|rule| rule.moved(from, to, true)).collect();
        rules::clear(&mut left.rules, from);
        look.rules = if from.sheet == to.sheet { left.rules.clone() } else { look.rules };
        rules::clear(&mut look.rules, area);
        let follow = |look: &mut Look| {
            for rule in &mut look.rules { let moved = rule.moved(from, to, false); if moved != **rule { *rule = Rc::new(moved); } }
            chart::changed(look, |chart| Some(chart.moved(from, to)));
        };
        follow(&mut left);
        follow(&mut look);
        rules::add(&mut look.rules, own).ok_or(TOO_MANY_RULES)?;
        let mut others = Vec::new();
        for &sheet in self.book.sheets().iter().filter(|&&sheet| sheet != from.sheet && sheet != to.sheet) {
            let before = self.look_of(sheet);
            let mut after = before.clone();
            follow(&mut after);
            if after != before { others.push((sheet, before, after)); }
        }
        let cells: Vec<_> = settle(&look, &want, &[area], here, AT_ONCE as u64).ok_or(TOO_MANY)?.into_iter().chain(there).collect();
        let mut areas = vec![from, area];
        areas.extend(cells.iter().filter(|(at, _)| !area.has(*at)).map(|(at, _)| Area::cell(*at)));
        let names = self.book.names.clone();
        for (_, name) in &mut self.book.names {
            let Ok(name) = name else { continue };
            let inside = name.sheet == from.sheet && from.columns.0 <= name.columns.0 && name.columns.1 <= from.columns.1 && from.rows.0 <= name.rows.0 && name.rows.1 <= from.rows.1;
            if inside { *name = Area { sheet: to.sheet, columns: (name.columns.0 - from.columns.0 + to.column, name.columns.1 - from.columns.0 + to.column), rows: (name.rows.0 - from.rows.0 + to.row, name.rows.1 - from.rows.0 + to.row) }; }
        }
        // Where the two overlap a cell is in both: it is put back once.
        let mut before: BTreeMap<At, Cell> = BTreeMap::new();
        for area in &areas { before.extend(self.book.held(*area)); }
        self.book.put(&areas, cells);
        let [was, other] = looks;
        self.book.set_look(from.sheet, left);
        self.book.set_look(to.sheet, look);
        let mut parts = vec![Part::Names(names), Part::Cells(areas, before.into_iter().collect()), Part::Look(from.sheet, was)];
        if from.sheet != to.sheet { parts.push(Part::Look(to.sheet, other)); }
        for (sheet, before, after) in others { self.book.set_look(sheet, after); parts.push(Part::Look(sheet, before)); }
        self.did("moving", parts);
        self.select(area);
        Ok(())
    }

    fn select(&mut self, area: Area) {
        let corner = |column: u32, row: u32| At { sheet: area.sheet, column, row };
        self.place = Place { cursor: corner(area.columns.0, area.rows.0), anchor: area.single().is_none().then(|| corner(area.columns.1, area.rows.1)), whole: if area == self.place.area() { self.place.whole } else { Whole::No } };
    }

    /// The first row of what is selected goes into the others, or the first column; from a single cell, the one above or
    /// before it.
    pub fn fill(&mut self, down: bool) -> Done {
        let mut area = self.place.area();
        let first = if down { &mut area.rows.0 } else { &mut area.columns.0 };
        if (if down { self.place.area().height() } else { self.place.area().width() }) == 1 { *first = first.checked_sub(1).ok_or("nothing is there to fill from")?; }
        let from = if down { Area { rows: (area.rows.0, area.rows.0), ..area } } else { Area { columns: (area.columns.0, area.columns.0), ..area } };
        let rest = if down { Area { rows: (area.rows.0 + 1, area.rows.1), ..area } } else { Area { columns: (area.columns.0 + 1, area.columns.1), ..area } };
        let clip = Clip { area: from, cells: self.full(from)?, ground: Ground::USUAL, rules: rules::within(&self.look().rules, from), cut: false };
        self.room(clip.cells.len() as u64 * (size(rest) / size(from)))?;
        let areas = self.shown(rest);
        let cells: Vec<_> = areas.iter().flat_map(|area| self.tiles(&clip, *area, What::All, &Ground::USUAL)).collect();
        let mut look = self.look_of(area.sheet);
        Self::rule(&mut look, &clip.rules, from, &areas)?;
        self.change("filling", areas, cells, &Ground::USUAL, Some(look))
    }

    /// Goes on with what the first cells of each selected column (or row) begin: 1, 2, 3; 10, 20; days; months; `Item 1`.
    pub fn series(&mut self, down: bool) -> Done {
        let area = self.place.area();
        self.room(size(area))?;
        self.unfiltered(area)?;
        let (mut cells, mut begun) = (Vec::new(), false);
        let lines = if down { area.columns } else { area.rows };
        for line in lines.0..=lines.1 {
            let along = if down { area.rows } else { area.columns };
            let place = |n: u32| if down { At { sheet: area.sheet, column: line, row: along.0 + n } } else { At { sheet: area.sheet, column: along.0 + n, row: line } };
            let count = along.1 - along.0 + 1;
            let given: Vec<Cell> = (0..count).map_while(|n| self.book.cell(place(n)).filter(|cell| cell.value != Value::Empty).cloned()).collect();
            if given.is_empty() { for n in 0..count { if let Some(cell) = self.book.cell(place(n)) { cells.push((place(n), cell.clone())); } } continue; }
            begun = true;
            let goes = Series::of(&given, self.book.style(place(0)).is_date());
            for n in 0..count {
                let known = given.get(n as usize).cloned();
                let cell = known.unwrap_or_else(|| Cell { value: goes.value(&given, n), formula: None, style: given[n as usize % given.len()].style, state: crate::book::State::Done });
                cells.push((place(n), cell));
            }
        }
        if !begun { return Err("the first cell is empty: nothing to go on with"); }
        self.change("a series", vec![area], cells, &Ground::of(&self.look_of(area.sheet)), None)
    }

    /// The format of the selected cells' numbers.
    pub fn format(&mut self, format: &str) -> Done { self.restyle("a format", |book, style| book.with_format(style, format).map_err(|_| "this is no number format")) }
    /// How the selected cells look: each as before but for what `change` does to it.
    pub fn face(&mut self, change: impl Fn(&mut Face)) -> Done {
        self.restyle("a look", |book, style| { let mut face = book.face(style).clone(); change(&mut face); book.with_face(style, face).map_err(|_| "the cells look in too many ways") })
    }
    /// No format and no look of their own, nor by conditions.
    pub fn as_usual(&mut self) -> Done { self.restyled("a format", true, |_, _| Ok(0)) }
    // Another style for each one of the selected cells, and for whole columns and rows as such.
    fn restyle(&mut self, what: &'static str, to: impl Fn(&mut Book, u16) -> Done<u16>) -> Done { self.restyled(what, false, to) }
    fn restyled(&mut self, what: &'static str, unruled: bool, to: impl Fn(&mut Book, u16) -> Done<u16>) -> Done {
        let parts = self.styled(self.reached(), unruled, to)?;
        if !parts.is_empty() { self.did(what, parts); }
        Ok(())
    }
    // What is selected. Rows the filter hides stay as they are: of whole columns it is then the cells up to the last that
    // has something.
    fn reached(&self) -> Area {
        let mut area = self.place.area();
        if let Some(sheet) = self.book.sheet(area.sheet).filter(|sheet| area.rows == (0, ROWS - 1) && !sheet.look.filtered.is_empty()) { area.rows.1 = sheet.used().1.max(self.place.cursor.row + 1) - 1; }
        area
    }
    fn styled(&mut self, area: Area, unruled: bool, to: impl Fn(&mut Book, u16) -> Done<u16>) -> Done<Vec<Part>> {
        let mut look = self.look_of(area.sheet);
        if whole(area) == (false, false) { self.room(size(area))?; }
        let areas = self.shown(area);
        let mut cells: Vec<(At, Cell)> = areas.iter().flat_map(|area| self.book.held(*area)).collect();
        if cells.len() > AT_ONCE { return Err(TOO_MANY); }
        let (book, mut styles, mut wrong) = (&mut self.book, BTreeMap::new(), None);
        let mut turned = |style: u16| *styles.entry(style).or_insert_with(|| to(book, style).unwrap_or_else(|why| { wrong = Some(why); 0 }));
        for (_, cell) in &mut cells { cell.style = turned(cell.style); }
        let want = Ground::turned(&look, area, turned);
        if let Some(why) = wrong { return Err(why); }
        for area in &areas { want.lay(&mut look, *area); if unruled { rules::clear(&mut look.rules, *area); } }
        self.changed(areas, cells, &want, Some(look))
    }

    /// Lines at the edges of the selected cells, or none there. A line between two cells is one: what the cell beside them
    /// had there goes.
    pub fn lines(&mut self, places: Places, line: Option<&str>) -> Done {
        let area = self.reached();
        let (whole_columns, whole_rows) = whole(area);
        let shown = self.shown(area);
        let (Some(first), Some(last)) = (shown.first().map(|area| area.rows.0), shown.last().map(|area| area.rows.1)) else { return Ok(()) };
        let (left, right) = area.columns;
        let part = |columns: (u32, u32), rows: (u32, u32)| Area { columns, rows, ..area };
        let outside = places.outside();
        let sides = [(part(area.columns, (first, first)), &EDGES[..1]), (part(area.columns, (last, last)), &EDGES[1..2]), (part((left, left), area.rows), &EDGES[2..3]), (part((right, right), area.rows), &EDGES[3..])].into_iter().filter(|(_, edge)| outside.contains(&edge[0]));
        // Which cells get the line at which edges. Whole columns and rows have no last cell.
        let mut todo: Vec<(Area, &[Edge])> = if places == Places::Each { vec![(area, &EDGES)] } else { sides.clone().filter(|(_, edge)| !(whole_columns && edge[0] == Edge::Below || whole_rows && edge[0] == Edge::Right)).collect() };
        // And which have none there any more: a line between two of the cells belongs to both, but whole columns and rows, whose
        // cells are all alike, have it on one side.
        let mut bare: Vec<(Area, &[Edge])> = Vec::new();
        if matches!(places, Places::Between | Places::Rows) {
            if whole_columns { todo.push((area, &[Edge::Below])); bare.push((area, &[Edge::Above])); } else if first < last { todo.extend([(part(area.columns, (first, last - 1)), &[Edge::Below][..]), (part(area.columns, (first + 1, last)), &[Edge::Above])]); }
        }
        if matches!(places, Places::Between | Places::Columns) {
            if whole_rows { todo.push((area, &[Edge::Right])); bare.push((area, &[Edge::Left])); } else if left < right { todo.extend([(part((left, right - 1), area.rows), &[Edge::Right][..]), (part((left + 1, right), area.rows), &[Edge::Left])]); }
        }
        if todo.is_empty() { return Err(if outside.is_empty() { "nothing is between them: select more cells" } else { "the sheet ends there" }); }
        for (Area { columns, rows, .. }, edge) in sides {
            bare.extend(match edge[0] {
                Edge::Above => rows.0.checked_sub(1).map(|row| (part(columns, (row, row)), &[Edge::Below][..])),
                Edge::Below => Some(rows.0 + 1).filter(|&row| row < ROWS).map(|row| (part(columns, (row, row)), &[Edge::Above][..])),
                Edge::Left => columns.0.checked_sub(1).map(|column| (part((column, column), rows), &[Edge::Right][..])),
                Edge::Right => Some(columns.0 + 1).filter(|&column| column < COLUMNS).map(|column| (part((column, column), rows), &[Edge::Left][..])),
            });
        }
        let mut parts = Vec::new();
        for (index, &(area, edges)) in todo.iter().chain(&bare).enumerate() {
            let line = if index < todo.len() { line } else { None };
            let done = self.styled(area, false, |book, style| {
                let face = book.face(style);
                if line.is_none() && edges.iter().all(|edge| line_at(face, &book.usual, *edge).is_none()) { return Ok(style); }
                let mut face = face.clone();
                set_lines(&mut face.kept, &book.usual, edges, line);
                book.with_face(style, face).map_err(|_| "the cells look in too many ways")
            });
            match done {
                Ok(more) => parts.extend(more),
                // All of it or nothing.
                Err(why) => { for part in parts.into_iter().rev() { self.turn(part); } self.book.compute(); return Err(why); }
            }
        }
        if !parts.is_empty() { self.did("lines", parts); }
        Ok(())
    }

    /// Text pasted from elsewhere: lines, their cells parted by tabs, each as if it were typed.
    pub fn paste_text(&mut self, text: &str) -> Done {
        let text = text.strip_suffix('\n').unwrap_or(text);
        let rows: Vec<Vec<&str>> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).split('\t').collect()).collect();
        let (width, height) = (rows.iter().map(Vec::len).max().unwrap_or(1) as u32, rows.len() as u32);
        let first = self.place.area();
        let to = At { sheet: first.sheet, column: first.columns.0, row: first.rows.0 };
        if to.column + width > COLUMNS || to.row + height > ROWS { return Err("the sheet ends before the last of the cells"); }
        let area = Area { sheet: to.sheet, columns: (to.column, to.column + width - 1), rows: (to.row, to.row + height - 1) };
        self.room(size(area))?;
        self.unfiltered(area)?;
        let before = self.book.held(area);
        self.book.put(&[area], before.iter().filter(|(at, cell)| cell.style != self.look().style(at.column, at.row)).map(|(at, cell)| (*at, Cell { value: Value::Empty, formula: None, ..cell.clone() })).collect());
        // What depends on them is looked up once, for all.
        self.book.loading = true;
        for (row, line) in rows.iter().enumerate() {
            for (column, part) in line.iter().enumerate() {
                let at = At { sheet: to.sheet, column: to.column + column as u32, row: to.row + row as u32 };
                // What is no formula, though it begins like one, is a text.
                if self.book.enter(at, part).is_err() { self.book.set(at, Content::Value(Value::text(part))); }
            }
        }
        self.book.loading = false;
        self.book.changed(vec![area]);
        self.did("pasting", vec![Part::Cells(vec![area], before)]);
        self.select(area);
        Ok(())
    }

    /// What is selected as text: lines, their cells parted by tabs, as they are shown. Up to the last cell that has
    /// something.
    pub fn copied_text(&self, most: usize) -> Option<String> {
        let area = self.place.area();
        let used = self.book.sheet(area.sheet)?.used();
        let (last_column, last_row) = (area.columns.1.min(used.0.max(area.columns.0 + 1) - 1), area.rows.1.min(used.1.max(area.rows.0 + 1) - 1));
        let mut text = String::new();
        let rows = self.shown(Area { rows: (area.rows.0, last_row), ..area });
        for (count, row) in rows.iter().flat_map(|area| area.rows.0..=area.rows.1).enumerate() {
            if count > 0 { text.push('\n'); }
            for column in area.columns.0..=last_column {
                if column > area.columns.0 { text.push('\t'); }
                let shown = self.book.shown(At { sheet: area.sheet, column, row }).0;
                text.extend(shown.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }));
                if text.len() > most { return None; }
            }
        }
        Some(text)
    }

    // --- Rows, columns, sheets and names ---

    /// As many rows (or columns) as are selected put in before them, or taken out.
    pub fn shift(&mut self, rows: bool, out: bool) -> Done {
        let area = self.place.area();
        let (at, count) = if rows { (area.rows.0, area.height()) } else { (area.columns.0, area.width()) };
        if count == if rows { ROWS } else { COLUMNS } { return Err(if rows { "all rows are selected" } else { "all columns are selected" }); }
        let mut parts = Vec::new();
        if rows && out {
            // Those the filter hides stay; from the last ones on, so that the others are where they were.
            let shown = self.shown(area);
            if shown.len() > 1 && shown.len() * self.book.formulas().count() > AT_ONCE { return Err(TOO_MANY); }
            for part in shown.iter().rev() {
                let shift = Shift { sheet: area.sheet, rows, at: part.rows.0, count: -(part.height() as i32) };
                parts.push(Self::before(&self.book, shift));
                self.book.shift(shift)?;
            }
        } else {
            let shift = Shift { sheet: area.sheet, rows, at, count: if out { -(count as i32) } else { count as i32 } };
            parts.push(Self::before(&self.book, shift));
            self.book.shift(shift)?;
        }
        self.did(match (rows, out) { (true, false) => "putting rows in", (true, true) => "taking rows out", (false, false) => "putting columns in", (false, true) => "taking columns out" }, parts);
        Ok(())
    }

    pub fn look(&self) -> &Look { self.book.sheet(self.place.cursor.sheet).map_or(&self.none, |sheet| &sheet.look) }
    /// Changes how the sheet lies on the screen.
    pub fn relook(&mut self, what: &'static str, change: impl FnOnce(&mut Look)) {
        let sheet = self.place.cursor.sheet;
        let before = self.look().clone();
        if let Some(sheet) = self.book.sheet_mut(sheet) { change(&mut sheet.look); }
        self.relooked(what, sheet, before);
    }
    /// The sheet's look was changed from what it was `before`: one step, however it went.
    pub fn relooked(&mut self, what: &'static str, sheet: u32, before: Look) { if self.book.sheet(sheet).is_some_and(|sheet| sheet.look != before) { self.book.rows_changed(); self.did(what, vec![Part::Look(sheet, before)]); } }

    // --- Tables: sorting and filters ---

    /// The table around a cell, up to an empty row or column on each side, without the rows under it that sum it up.
    pub fn block(&self, at: At) -> Area {
        let mut area = self.around(at);
        // Such a row has a formula of several cells above it, and is not one of many alike.
        let sums = |area: Area| (area.columns.0..=area.columns.1).any(|column| {
            let at = At { sheet: area.sheet, column, row: area.rows.1 };
            let Some(formula) = self.book.cell(at).and_then(|cell| cell.formula.as_ref()) else { return false };
            if self.book.cell(At { row: at.row - 1, ..at }).and_then(|cell| cell.formula.as_ref()) == Some(formula) { return false; }
            formula.ranges.iter().filter_map(|range| range.area(at)).any(|of| of.sheet == area.sheet && of.height() > 1 && of.rows.0 >= area.rows.0 && of.rows.1 < at.row && of.columns.0 <= area.columns.1 && of.columns.1 >= area.columns.0)
        });
        while area.height() > 2 && sums(area) { area.rows.1 -= 1; }
        area
    }
    fn around(&self, at: At) -> Area {
        let mut area = Area::cell(at);
        let Some(sheet) = self.book.sheet(at.sheet) else { return area };
        let any = |columns: (u32, u32), rows: (u32, u32)| sheet.columns_in(columns).any(|(_, held)| held.range(rows.0..=rows.1).any(|(_, cell)| cell.value != Value::Empty || cell.formula.is_some()));
        loop {
            let before = area;
            // One more on each side: cells at a corner belong to it too.
            let wider = |span: (u32, u32), size: u32| (span.0.saturating_sub(1), (span.1 + 1).min(size - 1));
            while area.rows.1 + 1 < ROWS && any(wider(area.columns, COLUMNS), (area.rows.1 + 1, area.rows.1 + 1)) { area.rows.1 += 1; }
            while area.rows.0 > 0 && any(wider(area.columns, COLUMNS), (area.rows.0 - 1, area.rows.0 - 1)) { area.rows.0 -= 1; }
            while area.columns.1 + 1 < COLUMNS && any((area.columns.1 + 1, area.columns.1 + 1), wider(area.rows, ROWS)) { area.columns.1 += 1; }
            while area.columns.0 > 0 && any((area.columns.0 - 1, area.columns.0 - 1), wider(area.rows, ROWS)) { area.columns.0 -= 1; }
            if area == before { return area; }
        }
    }
    /// The table to be sorted or filtered, with its whole rows: for one cell or whole columns the filter's, or the cells
    /// around; for more cells their rows. And the selected cells, if they are fewer columns than that.
    pub fn table(&self) -> (Area, Option<Area>) {
        let area = self.place.area();
        let mut table = self.block(self.place.cursor);
        let used = self.book.sheet(area.sheet).map_or(0, |sheet| sheet.used().1);
        let few = area.single().is_none() && self.place.whole != Whole::Columns;
        if few { table.rows = (area.rows.0, area.rows.1.min(used.max(area.rows.0 + 1) - 1)); }
        else if let Some(filter) = &self.look().filter {
            // Rows under the filter's table that go on with it are of it too.
            if table.columns.0 <= filter.columns.1 && filter.columns.0 <= table.columns.1 && table.rows.0 <= filter.rows.1 + 1 && filter.rows.0 <= table.rows.1 { table.rows = (filter.rows.0, filter.rows.1.max(table.rows.1)); }
        }
        if area.single().is_some() || self.place.whole == Whole::Rows || self.place.whole == Whole::All { return (table, None); }
        table.columns = (table.columns.0.min(area.columns.0), table.columns.1.max(area.columns.1));
        let cells = Area { rows: table.rows, ..area };
        (table, (cells != table).then_some(cells))
    }
    /// Whether the first row looks like the names of the columns: texts, with something else under one of them.
    pub fn has_names(&self, area: Area) -> bool {
        if self.look().filter.as_ref().is_some_and(|filter| filter.rows.0 == area.rows.0) { return true; }
        let value = |column: u32, row: u32| self.book.value(At { sheet: area.sheet, column, row });
        area.height() > 1 && (area.columns.0..=area.columns.1).all(|column| matches!(value(column, area.rows.0), Value::Text(_)))
            && (area.columns.0..=area.columns.1).any(|column| (area.rows.0 + 1..=area.rows.1.min(area.rows.0 + 20)).any(|row| !matches!(value(column, row), Value::Text(_) | Value::Empty)))
    }
    /// Puts the rows of a table in order by some of its columns, the first of them first; `names`: its first row stays.
    /// Rows that are not shown stay where they are. Formulas go along as copies do. How many rows were put in order.
    pub fn sort(&mut self, area: Area, names: bool, by: &[By]) -> Done<usize> {
        let look = self.look();
        let first = area.rows.0 + names as u32;
        let rows: Vec<u32> = (first..=area.rows.1).filter(|&row| !look.hides(row)).collect();
        if rows.len() < 2 { return Err("fewer than two rows to put in order"); }
        self.room(rows.len() as u64 * area.width() as u64)?;
        let mut sorted: Vec<(Vec<Value>, u32)> = rows.iter().map(|&row| (by.iter().map(|by| self.book.value(At { sheet: area.sheet, column: by.column, row }).clone()).collect(), row)).collect();
        sorted.sort_by(|(a, _), (b, _)| {
            for ((a, b), by) in a.iter().zip(b).zip(by) {
                // Empty cells are last either way.
                let order = match (a, b) { (Value::Empty, Value::Empty) => continue, (Value::Empty, _) => core::cmp::Ordering::Greater, (_, Value::Empty) => core::cmp::Ordering::Less, _ if by.down => b.order(a), _ => a.order(b) };
                if order.is_ne() { return order; }
            }
            core::cmp::Ordering::Equal
        });
        if sorted.iter().map(|(_, row)| *row).eq(rows.iter().copied()) { return Ok(rows.len()); }
        let mut to = vec![0; (area.rows.1 - first) as usize + 1];
        for ((_, from), row) in sorted.iter().zip(&rows) { to[(from - first) as usize] = *row; }
        let mut areas: Vec<Area> = Vec::new();
        for &row in &rows { match areas.last_mut() { Some(last) if last.rows.1 + 1 == row => last.rows.1 = row, _ => areas.push(Area { rows: (row, row), ..area }) } }
        // What a whole row looks like goes along with its cells; the look of columns is there already.
        let lined = !self.look().rows.is_empty();
        let mut cells = Vec::new();
        for area in &areas { cells.extend((if lined { self.full(*area)? } else { self.book.held(*area) }).into_iter().map(|(at, cell)| (At { row: to[(at.row - first) as usize], ..at }, cell))); }
        let want = if lined { Ground::USUAL } else { Ground::of(self.look()) };
        self.change("sorting", areas, cells, &want, None)?;
        Ok(rows.len())
    }

    // Changes the filter of the sheet and applies it.
    fn refilter(&mut self, what: &'static str, change: impl FnOnce(&mut Option<Filter>)) {
        let sheet = self.place.cursor.sheet;
        let before = self.look().clone();
        // Rows put under the table belong to it.
        let last = before.filter.as_ref().map(|filter| self.block(At { sheet, column: filter.columns.0, row: filter.rows.0 }).rows.1);
        if let Some(cells) = self.book.sheet_mut(sheet) {
            if let (Some(filter), Some(last)) = (&mut cells.look.filter, last) { filter.rows.1 = filter.rows.1.max(last); }
            change(&mut cells.look.filter);
            cells.look.filtered = Rows::NONE;
        }
        self.book.sift(sheet);
        self.relooked(what, sheet, before);
    }
    /// A filter on the table that is selected or around the cursor, or none if there is one.
    pub fn filter_on(&mut self) -> Done {
        if self.look().filter.is_some() { self.refilter("no filter", |filter| *filter = None); return Ok(()); }
        // Of cells that are selected just these.
        let (table, cells) = self.table();
        let area = cells.unwrap_or(table);
        if area.height() < 2 { return Err("a filter needs a row of names and rows under it"); }
        self.refilter("a filter", |filter| *filter = Some(Filter { columns: area.columns, rows: area.rows, tests: BTreeMap::new() }));
        Ok(())
    }
    /// The filter as the user has it: whether there is one, and how many of how many rows it lets be seen.
    pub fn filtered(&self) -> Option<(u32, u32)> { let look = self.look(); look.filter.as_ref().map(|filter| { let rows = filter.rows.1 - filter.rows.0; (rows - (look.filtered.count() as u32).min(rows), rows) }) }
    /// What the rows shown have in a column of the filter's table; none for all.
    pub fn filter_by(&mut self, column: u32, test: Option<Test>) {
        self.refilter("a filter", |filter| if let Some(filter) = filter { match test { Some(test) => { filter.tests.insert(column, test); } None => { filter.tests.remove(&column); } } });
    }
    /// Shows all rows of the table; the filter stays, without conditions.
    pub fn filter_nothing(&mut self) { self.refilter("showing all rows", |filter| if let Some(filter) = filter { filter.tests.clear(); }); }
    /// Applies the filter to the cells as they are now.
    pub fn filter_again(&mut self) { self.refilter("the filter again", |_| {}); }

    pub fn add_sheet(&mut self, name: &str) -> Done {
        if self.book.sheets().len() >= SHEETS { return Err("no more sheets in one book"); }
        let order = self.book.order.clone();
        let sheet = self.book.add_sheet(name)?;
        let after = order.iter().position(|&other| other == self.place.cursor.sheet).map_or(order.len(), |at| at + 1);
        self.book.move_sheet(sheet, after);
        self.did("a new sheet", vec![Part::Sheet(sheet, None)]);
        self.place = Place::at(At { sheet, column: 0, row: 0 });
        Ok(())
    }
    /// A name for a new sheet that none has.
    pub fn free_name(&self) -> String {
        use crate::formula::Names;
        let word = if self.book.locale.russian { "Лист" } else { "Sheet" };
        (1..).map(|n| format!("{}{}", word, n)).find(|name| Names::sheet(&self.book, name).is_none()).unwrap_or_default()
    }
    pub fn rename_sheet(&mut self, name: &str) -> Done {
        let sheet = self.place.cursor.sheet;
        let before = self.book.sheet(sheet).map(|sheet| sheet.name.clone()).unwrap_or_default();
        self.book.rename_sheet(sheet, name)?;
        if before != name { self.did("a sheet's name", vec![Part::Name(sheet, before)]); }
        Ok(())
    }
    pub fn move_sheet(&mut self, right: bool) {
        let order = self.book.order.clone();
        let Some(at) = order.iter().position(|&other| other == self.place.cursor.sheet) else { return };
        let Some(to) = (if right { (at + 1 < order.len()).then_some(at + 1) } else { at.checked_sub(1) }) else { return };
        self.book.move_sheet(self.place.cursor.sheet, to);
        self.did("moving a sheet", vec![Part::Order(order)]);
    }
    pub fn remove_sheet(&mut self) -> Done {
        if self.book.sheets().len() < 2 { return Err("a book has at least one sheet"); }
        let (sheet, names) = (self.place.cursor.sheet, self.book.names.clone());
        let at = self.book.order.iter().position(|&other| other == sheet).unwrap_or(0);
        let gone = self.turn(Part::Sheet(sheet, None));
        for (_, area) in &mut self.book.names { if area.is_ok_and(|area| area.sheet == sheet) { *area = Err(Error::Ref); } }
        self.did("removing a sheet", vec![Part::Names(names), gone]);
        let next = self.book.sheets()[at.min(self.book.sheets().len() - 1)];
        self.place = Place::at(At { sheet: next, column: 0, row: 0 });
        Ok(())
    }

    /// Gives what is selected a name for formulas; without a cell, takes the name away.
    pub fn name(&mut self, name: &str, given: bool) -> Done {
        let names = self.book.names.clone();
        let area = self.place.area();
        self.book.name(name, given.then_some(area))?;
        self.did("a name", vec![Part::Names(names)]);
        Ok(())
    }

    // --- Finding ---

    /// Whether the cell has the text: in what is typed in it, or in what it shows.
    fn has(&self, at: At, find: &Find) -> bool {
        let text = if find.typed { self.book.typed_text(at) } else { self.book.shown(at).0 };
        find.places(&text).first().is_some_and(|first| !find.whole || *first == (0, text.len()))
    }
    /// The next cell of the sheet, row by row, that has the text; or the one before. Goes on from the other end.
    pub fn find(&self, find: &Find, back: bool) -> Option<At> {
        let from = self.place.cursor;
        let all = Area { sheet: from.sheet, columns: (0, COLUMNS - 1), rows: (0, ROWS - 1) };
        // How far a cell is on the way, once around the sheet; the cell itself last.
        let cells = ROWS as u64 * COLUMNS as u64;
        let number = |at: At| at.row as u64 * COLUMNS as u64 + at.column as u64;
        let far = |at: At| match (if back { number(from) + cells - number(at) } else { number(at) + cells - number(from) }) % cells { 0 => cells, far => far };
        let mut best: Option<(u64, At)> = None;
        let sheet = self.book.sheet(from.sheet)?;
        for (column, held) in sheet.columns_in(all.columns) {
            for (&row, cell) in held.iter() {
                let at = At { sheet: from.sheet, column, row };
                if cell.value == Value::Empty && cell.formula.is_none() || best.is_some_and(|(best, _)| far(at) >= best) || !self.has(at, find) { continue; }
                best = Some((far(at), at));
            }
        }
        best.map(|(_, at)| at)
    }
    /// Puts `with` for the text wherever it is typed, in what is selected or in the sheet; how many cells changed, and
    /// in how many the result would be no formula, which stay as they were.
    pub fn replace(&mut self, find: &Find, with: &str) -> (usize, usize) {
        let selected = self.place.area();
        let area = if selected.single().is_some() { Area { sheet: selected.sheet, columns: (0, COLUMNS - 1), rows: (0, ROWS - 1) } } else { selected };
        let (mut areas, mut before, mut wrong) = (Vec::new(), Vec::new(), 0);
        for (at, cell) in self.book.held(area) {
            let text = self.book.typed_text(at);
            let places = find.places(&text);
            if places.is_empty() || find.whole && places[0] != (0, text.len()) { continue; }
            let mut new = String::new();
            let mut done = 0;
            for (start, end) in places { new += &text[done..start]; new += with; done = end; }
            new += &text[done..];
            if self.book.enter(at, &new).is_err() { wrong += 1; continue; }
            areas.push(Area::cell(at));
            before.push((at, cell));
        }
        let count = areas.len();
        if count > 0 { self.did("replacing", vec![Part::Cells(areas, before)]); }
        (count, wrong)
    }
}

/// What is looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Find { pub text: String, /** Capital letters are others than small ones. */ pub case: bool, /** The cell has nothing else. */ pub whole: bool, /** In formulas, not in what they give. */ pub typed: bool }

impl Find {
    // Where it is in `text`, from and up to which byte.
    fn places(&self, text: &str) -> Vec<(usize, usize)> {
        let small = |c: char| if self.case { c } else { c.to_lowercase().next().unwrap_or(c) };
        let wanted: Vec<char> = self.text.chars().map(small).collect();
        if wanted.is_empty() { return Vec::new(); }
        let letters: Vec<(usize, char)> = text.char_indices().map(|(at, c)| (at, small(c))).collect();
        let (mut places, mut at) = (Vec::new(), 0);
        while at + wanted.len() <= letters.len() {
            if letters[at..at + wanted.len()].iter().map(|(_, c)| c).eq(&wanted) { places.push((letters[at].0, letters.get(at + wanted.len()).map_or(text.len(), |(end, _)| *end))); at += wanted.len(); } else { at += 1; }
        }
        places
    }
}

fn size(area: Area) -> u64 { area.width() as u64 * area.height() as u64 }

// How a series goes on.
enum Series { /** By this much. */ Numbers(f64), /** By so many months, on the same day. */ Months(i64), /** The number at a text's end, by so much. */ Texts(i64), /** Once and again. */ Same }

// `Item 12` as the text before the number and the number.
fn numbered(text: &str) -> Option<(&str, i64)> { let start = text.trim_end_matches(|c: char| c.is_ascii_digit()).len(); Some((&text[..start], text.get(start..)?.parse().ok()?)) }

impl Series {
    fn of(given: &[Cell], date: bool) -> Self {
        let numbers: Option<Vec<f64>> = given.iter().map(|cell| if let Value::Number(number) = cell.value { Some(number) } else { None }).collect();
        if let Some(numbers) = numbers {
            let [first, second, ..] = numbers[..] else { return Self::Numbers(1.0) };
            let days = |number: f64| (number == crate::maths::floor(number)).then(|| dates::date(number as i64));
            if let (true, Some((y, m, d)), Some((y2, m2, d2))) = (date, days(first), days(second)) { let months = (y2 - y) * 12 + (m2 - m); if d == d2 && months != 0 { return Self::Months(months); } }
            return Self::Numbers(second - first);
        }
        let texts: Option<Vec<(&str, i64)>> = given.iter().map(|cell| if let Value::Text(text) = &cell.value { numbered(text) } else { None }).collect();
        match texts.as_deref() { Some([_]) => Self::Texts(1), Some([(name, first), (other, second), ..]) if name == other => Self::Texts(second - first), _ => Self::Same }
    }
    // The value of the cell `n` of the series.
    fn value(&self, given: &[Cell], n: u32) -> Value {
        match (self, &given[0].value) {
            (Self::Numbers(by), Value::Number(first)) => {
                // Without the last digits of a sum: 0.1, 0.2, 0.3.
                let number = first + by * n as f64;
                Value::number(crate::value::Decimal::new(number).number())
            }
            (Self::Months(by), Value::Number(first)) => dates::months_later(*first as i64, by * n as i64).map_or(Value::Error(Error::Num), |day| Value::Number(day as f64)),
            (Self::Texts(by), Value::Text(first)) => match numbered(first) { Some((name, number)) => Value::text(&format!("{}{}", name, number.saturating_add(by.saturating_mul(n as i64)))), None => Value::Empty },
            _ => given[n as usize % given.len()].value.clone(),
        }
    }
}

/// `B2`, or `B2:C4` of what is selected; `B:C` and `2:4` for whole columns and rows.
pub fn area_name(area: Area) -> String {
    let (columns, rows) = (area.columns == (0, COLUMNS - 1), area.rows == (0, ROWS - 1));
    let corner = |column: u32, row: u32| format!("{}{}", column_name(column), row + 1);
    if area.single().is_some() { corner(area.columns.0, area.rows.0) } else if rows { format!("{}:{}", column_name(area.columns.0), column_name(area.columns.1)) } else if columns { format!("{}:{}", area.rows.0 + 1, area.rows.1 + 1) } else { format!("{}:{}", corner(area.columns.0, area.rows.0), corner(area.columns.1, area.rows.1)) }
}

/// Whether the format a cell has is the usual one.
pub fn is_general(format: &str) -> bool { format == GENERAL }
