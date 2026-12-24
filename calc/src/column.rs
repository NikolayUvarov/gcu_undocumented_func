//! The cells of a column, in the order of their rows (259-APP-0299). They lie in parts of up to [`MOST`] one after another:
//! a full part is a block of memory of its own, where a tree of small nodes would run into what a program's heap has for
//! small objects.
use crate::book::Cell;
use alloc::vec::Vec;
use core::ops::RangeInclusive;

/// Cells in a part: 320 KiB of them, more than the 256 KiB up to which the heap takes a block from its arenas.
pub const MOST: usize = 8192;

#[derive(Clone, Debug, Default)]
struct Part { rows: Vec<u32>, cells: Vec<Cell> }

impl Part {
    // Where the rows from `rows` on begin, and where they end.
    fn span(&self, rows: &RangeInclusive<u32>) -> (usize, usize) { let from = self.rows.partition_point(|row| row < rows.start()); (from, from.max(self.rows.partition_point(|row| row <= rows.end()))) }
    fn last(&self) -> u32 { self.rows.last().copied().unwrap_or(0) }
    fn split(&mut self, at: usize) -> Part { Part { rows: self.rows.split_off(at), cells: self.cells.split_off(at) } }
}

/// Every part has cells.
#[derive(Clone, Debug, Default)]
pub struct Column { parts: Vec<Part> }

impl Column {
    pub fn new() -> Self { Self::default() }
    pub fn is_empty(&self) -> bool { self.parts.is_empty() }
    pub fn len(&self) -> usize { self.parts.iter().map(|part| part.rows.len()).sum() }
    /// The last row that has a cell.
    pub fn last(&self) -> Option<u32> { self.parts.last().map(Part::last) }

    // The part whose rows end at `row` or after it, and the row's place there.
    fn find(&self, row: u32) -> Option<(usize, Result<usize, usize>)> {
        let at = self.parts.partition_point(|part| part.last() < row);
        Some((at, self.parts.get(at)?.rows.binary_search(&row)))
    }
    pub fn get(&self, row: u32) -> Option<&Cell> { match self.find(row)? { (part, Ok(at)) => self.parts[part].cells.get(at), _ => None } }
    pub fn get_mut(&mut self, row: u32) -> Option<&mut Cell> { match self.find(row)? { (part, Ok(at)) => self.parts[part].cells.get_mut(at), _ => None } }

    pub fn insert(&mut self, row: u32, cell: Cell) {
        let (mut part, mut at) = match self.find(row) {
            Some((part, Ok(at))) => { self.parts[part].cells[at] = cell; return; }
            Some((part, Err(at))) => (part, at),
            None => match self.parts.last() { Some(last) => (self.parts.len() - 1, last.rows.len()), None => { self.parts.push(Part::default()); (0, 0) } },
        };
        // Before a part goes at the end of the one before it: rows put one after another into a gap move nothing.
        if at == 0 && part > 0 && self.parts[part - 1].rows.len() < MOST { part -= 1; at = self.parts[part].rows.len(); }
        let long = self.parts[part].rows.len();
        if at == long && long >= MOST {
            // Most likely one of many that follow one another: with room for all of a part.
            part += 1;
            self.parts.insert(part, Part { rows: Vec::with_capacity(MOST), cells: Vec::with_capacity(MOST) });
            at = 0;
        } else if at == 0 && long > MOST / 8 {
            // A part of its own before this one, so that the rows after it find room at its end.
            self.parts.insert(part, Part::default());
        } else if long >= MOST {
            // It is parted where the row goes, for the same reason.
            let after = self.parts[part].split(at);
            self.parts.insert(part + 1, after);
        }
        let part = &mut self.parts[part];
        part.rows.insert(at, row);
        part.cells.insert(at, cell);
    }
    pub fn remove(&mut self, row: u32) {
        let Some((part, Ok(at))) = self.find(row) else { return };
        self.parts[part].rows.remove(at);
        self.parts[part].cells.remove(at);
        self.tidy(part);
    }
    // A part that lost cells: gone when it is empty, one with a neighbour that has room for both.
    fn tidy(&mut self, part: usize) {
        if self.parts[part].rows.is_empty() { self.parts.remove(part); return; }
        if self.parts[part].rows.len() > MOST / 8 { return; }
        for left in [part.checked_sub(1), Some(part)].into_iter().flatten() {
            if self.parts.get(left + 1).is_some_and(|right| right.rows.len() + self.parts[left].rows.len() <= MOST / 2) {
                let mut right = self.parts.remove(left + 1);
                self.parts[left].rows.append(&mut right.rows);
                self.parts[left].cells.append(&mut right.cells);
                return;
            }
        }
    }

    /// The rows from `at` on go `count` down; or, below 0, that many from `at` go away and those after them up.
    pub fn shift(&mut self, at: u32, count: i32) {
        let by = count.unsigned_abs();
        if count < 0 && by > 0 {
            let gone = at..=at.saturating_add(by - 1);
            for part in &mut self.parts { let (from, to) = part.span(&gone); part.rows.drain(from..to); part.cells.drain(from..to); }
            self.parts.retain(|part| !part.rows.is_empty());
        }
        for part in &mut self.parts { let from = part.rows.partition_point(|&row| row < at); for row in &mut part.rows[from..] { *row = if count < 0 { *row - by } else { *row + by }; } }
    }

    /// The cells in these rows.
    pub fn range(&self, rows: RangeInclusive<u32>) -> impl DoubleEndedIterator<Item = (&u32, &Cell)> + Clone {
        let first = self.parts.partition_point(|part| part.last() < *rows.start());
        let last = first.max(self.parts.partition_point(|part| part.rows[0] <= *rows.end()));
        self.parts[first..last].iter().flat_map(move |part| { let (from, to) = part.span(&rows); part.rows[from..to].iter().zip(&part.cells[from..to]) })
    }
    pub fn range_mut(&mut self, rows: RangeInclusive<u32>) -> impl Iterator<Item = (&u32, &mut Cell)> {
        let first = self.parts.partition_point(|part| part.last() < *rows.start());
        let last = first.max(self.parts.partition_point(|part| part.rows[0] <= *rows.end()));
        self.parts[first..last].iter_mut().flat_map(move |part| { let (from, to) = part.span(&rows); part.rows[from..to].iter().zip(&mut part.cells[from..to]) })
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&u32, &Cell)> + Clone { self.parts.iter().flat_map(|part| part.rows.iter().zip(&part.cells)) }
    pub fn values(&self) -> impl Iterator<Item = &Cell> { self.parts.iter().flat_map(|part| &part.cells) }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Cell> { self.parts.iter_mut().flat_map(|part| &mut part.cells) }

    /// What always holds, for the tests: parts neither empty nor too long, rows in order.
    #[cfg(test)]
    pub fn check(&self) { assert!(self.parts.iter().all(|part| (1..=MOST).contains(&part.rows.len()) && part.rows.len() == part.cells.len())); assert!(self.iter().map(|(row, _)| *row).is_sorted_by(|a, b| a < b)); }
    #[cfg(test)]
    pub fn parts(&self) -> usize { self.parts.len() }
}
