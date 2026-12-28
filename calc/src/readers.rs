//! Which formulas refer to a place (259-APP-0295). Those one under another that are the same are looked at as one. When
//! many places change, each is not compared with every formula: these are put in order by the part of a sheet they refer to.
use crate::book::Book;
use crate::formula::{Area, Axis, Formula, Range, COLUMNS, ROWS};
use alloc::rc::Rc;
use alloc::vec::Vec;

/// How many places are compared with every formula before those are put in order.
pub const LOOKS: usize = 16;
// A part is one column wide and so many rows high. What refers to more parts than this is compared each time.
const HIGH: u32 = 64;
const FAR: u32 = 64;

/// Formulas one under another that are the same.
struct Run { sheet: u32, column: u32, rows: (u32, u32), formula: Rc<Formula>, found: bool }

pub struct Readers { runs: Vec<Run>, /** The part, the run and which of its references. */ near: Vec<(u64, u32, u32)>, far: Vec<(u32, u32)> }

impl Readers {
    pub fn new(book: &Book) -> Self {
        let mut readers = Self { runs: Vec::new(), near: Vec::new(), far: Vec::new() };
        for (sheet, column, rows, formula) in book.runs() {
            let run = readers.runs.len() as u32;
            for which in 0..(formula.ranges.len() + formula.names.len()) as u32 {
                let seen = match formula.ranges.get(which as usize) { Some(range) => seen(range, sheet, column, rows), None => book.named(&formula.names[which as usize - formula.ranges.len()]).ok() };
                let Some(seen) = seen else { continue };
                if parts(seen) > FAR { readers.far.push((run, which)); } else { readers.near.extend(keys(seen).map(|key| (key, run, which))); }
            }
            readers.runs.push(Run { sheet, column, rows, formula: formula.clone(), found: false });
        }
        readers.near.sort_unstable();
        readers
    }
    /// The formulas that refer to a cell of `area`, as areas one column wide; not those that were all found before.
    pub fn of(&mut self, book: &Book, area: Area, found: &mut Vec<Area>) {
        let runs = &mut self.runs;
        let mut look = |run: u32, which: u32| {
            let run = &mut runs[run as usize];
            if run.found { return true; }
            let before = found.len();
            look_at(book, run.sheet, run.column, run.rows, &run.formula, which as usize, area, found);
            run.found = found[before..].iter().any(|area| area.rows == run.rows);
            run.found
        };
        self.far.retain(|&(run, which)| !look(run, which));
        if parts(area) > FAR { self.near.retain(|&(_, run, which)| !look(run, which)); return; }
        for key in keys(area) { for &(_, run, which) in self.near[self.near.partition_point(|near| near.0 < key)..].iter().take_while(|near| near.0 == key) { look(run, which); } }
    }
}

/// Adds those of these formulas that refer to a cell of `area`.
pub fn look(book: &Book, sheet: u32, column: u32, rows: (u32, u32), formula: &Formula, area: Area, found: &mut Vec<Area>) {
    for which in 0..formula.ranges.len() + formula.names.len() { look_at(book, sheet, column, rows, formula, which, area, found); }
}
fn look_at(book: &Book, sheet: u32, column: u32, rows: (u32, u32), formula: &Formula, which: usize, area: Area, found: &mut Vec<Area>) {
    let rows = match formula.ranges.get(which) {
        Some(range) => reached(range, sheet, column, rows, area),
        None => book.named(&formula.names[which - formula.ranges.len()]).ok().filter(|named| named.sheet == area.sheet && meet(named.columns, area.columns) && meet(named.rows, area.rows)).map(|_| rows),
    };
    if let Some(rows) = rows { found.push(Area { sheet, columns: (column, column), rows }); }
}

fn parts(area: Area) -> u32 { area.width().saturating_mul(area.rows.1 / HIGH - area.rows.0 / HIGH + 1) }
fn keys(area: Area) -> impl Iterator<Item = u64> { (area.columns.0..=area.columns.1).flat_map(move |column| (area.rows.0 / HIGH..=area.rows.1 / HIGH).map(move |part| (area.sheet as u64) << 32 | (column as u64) << 16 | part as u64)) }

// All cells that a reference is for in the formulas of `rows`, and maybe some between them.
fn seen(range: &Range, sheet: u32, column: u32, rows: (u32, u32)) -> Option<Area> {
    let (a, b) = (range.from.column.place(column, COLUMNS)?, range.to.column.place(column, COLUMNS)?);
    let ends = |end: Axis| if end.fixed { [end.at as i64; 2] } else { [end.at as i64 + rows.0 as i64, end.at as i64 + rows.1 as i64] };
    let (from, to) = (ends(range.from.row), ends(range.to.row));
    let (first, last) = (from[0].min(to[0]).max(0), from[1].max(to[1]).min(ROWS as i64 - 1));
    (first <= last).then(|| Area { sheet: range.sheet.unwrap_or(sheet), columns: (a.min(b), a.max(b)), rows: (first as u32, last as u32) })
}

fn meet(a: (u32, u32), b: (u32, u32)) -> bool { a.0 <= b.1 && b.0 <= a.1 }

// Which rows of the formulas in `column`, all with the reference `range`, have a cell of `changed` in it.
fn reached(range: &Range, sheet: u32, column: u32, rows: (u32, u32), changed: Area) -> Option<(u32, u32)> {
    if range.sheet.unwrap_or(sheet) != changed.sheet { return None; }
    let (a, b) = (range.from.column.place(column, COLUMNS)?, range.to.column.place(column, COLUMNS)?);
    if !meet((a.min(b), a.max(b)), changed.columns) { return None; }
    let (from, to, first, last) = (range.from.row, range.to.row, changed.rows.0 as i64, changed.rows.1 as i64);
    let (mut least, mut most) = (rows.0 as i64, rows.1 as i64);
    match (from.fixed, to.fixed) {
        (true, true) => { let (a, b) = (from.at.min(to.at) as i64, from.at.max(to.at) as i64); if a > last || b < first { return None; } }
        (false, false) => { let (a, b) = (from.at.min(to.at) as i64, from.at.max(to.at) as i64); (least, most) = (least.max(first - b), most.min(last - a)); }
        _ => {
            // One end stays, the other goes along with the formula's row.
            let (stays, goes) = if from.fixed { (from.at as i64, to.at as i64) } else { (to.at as i64, from.at as i64) };
            if first > stays { least = least.max(first - goes); } else if last < stays { most = most.min(last - goes); }
        }
    }
    (least <= most).then_some((least as u32, most as u32))
}
