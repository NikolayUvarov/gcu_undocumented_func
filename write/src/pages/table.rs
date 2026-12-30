//! A table on paper (258-APP-0343): how wide its columns are, its rows with what stands in their cells, and rows parted where
//! a page ends. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::flow::{self, Flow, Piece, Place, Side, What};
use super::*;
use crate::settled::parts;
use crate::tables::shared_out;
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::faces::Fonts;

/// The room beside a cell's text, and above and below it.
const ASIDE: i32 = twips(108);
const ABOVE: i32 = 3 * POINT;
/// How near to the paper's edges a table may come that stands out into the margins: 5 mm.
const EDGE: i32 = long(50);

/// A cell with its place among the rows of its band.
#[derive(Clone)]
pub struct Boxed { pub cell: Cell, pub row: usize, pub down: usize, pub x: i32, pub wide: i32, pub pieces: Vec<Piece> }

/// The columns of a table: the paragraph it begins with and which of its containers it is, the columns' edges, and between which
/// two places the table has room; `x`: where it would begin that is not set in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns { pub first: usize, pub depth: usize, pub edges: Vec<i32>, pub x: i32, pub room: [i32; 2] }

/// Rows of a table that cells of several rows join; mostly it is one row.
#[derive(Clone)]
pub struct Band { pub rows: Vec<i32>, pub cells: Vec<Boxed>, pub columns: Rc<Columns>, pub head: bool, /** The rows of the table's head, which every page of it begins with. */ pub heads: Option<Rc<Vec<Piece>>> }

impl Boxed {
    // Down to its last line and to the end of its pictures, which may be lower.
    fn needs(&self) -> i32 { self.placed().map(|(y, piece)| y + piece.high.max(piece.needs())).max().unwrap_or(ABOVE) + ABOVE }
    /// The pieces with how far below the cell's top they begin.
    pub fn placed(&self) -> impl Iterator<Item = (i32, &Piece)> { self.pieces.iter().scan(ABOVE, |y, piece| { let own = *y; *y += piece.high; Some((own, piece)) }) }
}

impl Band {
    pub fn high(&self) -> i32 { self.rows.iter().sum() }
    /// How far below the band's top a cell begins, and how high it is.
    pub fn span(&self, cell: &Boxed) -> (i32, i32) { (self.rows[..cell.row].iter().sum(), self.rows[cell.row..cell.row + cell.down].iter().sum()) }
    pub fn notes(&self) -> Vec<Id> { self.cells.iter().flat_map(|cell| &cell.pieces).flat_map(Piece::named).collect() }

    // The rows are as high as their cells need; the last row of a cell of several takes what they lack.
    fn settle(&mut self) {
        for row in &mut self.rows { *row = 0; }
        let mut order: Vec<usize> = (0..self.cells.len()).collect();
        order.sort_by_key(|&nth| (self.cells[nth].down, self.cells[nth].row));
        for nth in order {
            let cell = &self.cells[nth];
            let rows = &mut self.rows[cell.row..cell.row + cell.down];
            let lacks = cell.needs() - rows.iter().sum::<i32>();
            if let Some(last) = rows.last_mut().filter(|_| lacks > 0) { *last += lacks; }
        }
    }

    /// Parts it where `room` ends: it keeps what fits, and the rest is given; none if nothing of it does.
    fn part(&mut self, room: i32) -> Option<Band> {
        let (mut whole, mut y) = (0, 0);
        while whole < self.rows.len() && y + self.rows[whole] <= room { y += self.rows[whole]; whole += 1; }
        if whole == self.rows.len() { return None; }
        // Between two rows, or within the one that ends below: of rows that cells join the first ones may have no text of theirs.
        if whole > 0 { if let Some(rest) = self.cut(whole, y, whole) { return Some(rest); } }
        self.cut(whole + 1, room, whole)
    }
    // Rows before `cut` stay, down to `y`, and those from `begins` on go on in the rest; none if there would be no text above.
    // A rest that has no cells: only room below their text was cut off.
    fn cut(&mut self, cut: usize, y: i32, begins: usize) -> Option<Band> {
        let (mut first, mut rest, mut any, mut left) = (Vec::new(), Vec::new(), false, false);
        for mut cell in self.cells.iter().cloned() {
            if cell.row >= cut { cell.row -= begins; rest.push(cell); left = true; continue; }
            let shows = |cell: &Boxed| cell.pieces.iter().any(|piece| !matches!(piece.what, What::Space));
            if cell.row + cell.down <= begins { any |= shows(&cell); first.push(cell); continue; }
            let own = y - self.rows[..cell.row].iter().sum::<i32>() - 2 * ABOVE;
            let other = parted(&mut cell.pieces, own);
            any |= shows(&cell);
            left |= !other.is_empty();
            rest.push(Boxed { row: cell.row.saturating_sub(begins), down: cell.row + cell.down - begins.max(cell.row), pieces: other, ..cell });
            cell.down = cut - cell.row;
            first.push(cell);
        }
        if !any { return None; }
        if !left { rest.clear(); }
        let mut other = Band { rows: alloc::vec![0; self.rows.len() - begins], cells: rest, columns: self.columns.clone(), head: self.head, heads: self.heads.clone() };
        (self.rows, self.cells) = (alloc::vec![0; cut], first);
        self.settle();
        other.settle();
        Some(other)
    }
}

// What of some pieces does not fit in `room`; the others stay.
fn parted(pieces: &mut Vec<Piece>, room: i32) -> Vec<Piece> {
    let (mut y, mut at) = (0, 0);
    while at < pieces.len() && y + pieces[at].needs() <= room { y += pieces[at].high; at += 1; }
    if at == pieces.len() { return Vec::new(); }
    // A table within the cell is parted too.
    let rest = pieces[at].part(room - y);
    let mut after = if let Some(rest) = rest {
        let after = pieces.split_off(at + 1);
        if let Some(rest) = rest { return core::iter::once(rest).chain(after).collect(); }
        after
    } else {
        let kept = (0..at).rev().find(|&nth| !pieces[nth].holds).map_or(0, |nth| nth + 1);
        pieces.split_off(if kept > 0 { kept } else { at })
    };
    let spaces = after.iter().take_while(|piece| matches!(piece.what, What::Space)).count();
    after.drain(..spaces);
    after
}

impl Piece {
    /// How high a page must be at the least to have a line of this one: of rows, the first that a cell has.
    pub fn least(&self) -> i32 {
        let What::Rows(band) = &self.what else { return self.needs() };
        let line = |pieces: &[Piece]| { let at = pieces.iter().position(|piece| !matches!(piece.what, What::Space))?; Some(pieces[..at].iter().map(|piece| piece.high).sum::<i32>() + pieces[at].least()) };
        band.cells.iter().filter_map(|cell| Some(band.rows[..cell.row].iter().sum::<i32>() + 2 * ABOVE + line(&cell.pieces)?)).min().unwrap_or(self.high)
    }
    /// Parts a table's rows where `room` ends, if some of them can stand there: gives what goes over leaf, if there is any.
    pub fn part(&mut self, room: i32) -> Option<Option<Piece>> {
        let What::Rows(band) = &mut self.what else { return None };
        let rest = band.part(room)?;
        self.high = band.high();
        if rest.cells.is_empty() { return Some(None); }
        let holds = core::mem::replace(&mut self.holds, false);
        Some(Some(Piece { high: rest.high(), what: What::Rows(Box::new(rest)), sides: self.sides.clone(), signs: Vec::new(), holds, notes: Vec::new() }))
    }
}

/// A table that is set row by row.
#[derive(Clone)]
pub struct Table { cells: Rc<[(Cell, Range<usize>)]>, at: usize, columns: Rc<Columns>, sides: Vec<Side>, small: bool, heads: Option<Rc<Vec<Piece>>>, begun: Vec<Piece>, end: usize }

fn cells(set: &Setting, range: Range<usize>, depth: usize) -> (Vec<(Cell, Range<usize>)>, usize) {
    let paragraphs = &set.document.paragraphs;
    let first = paragraphs[range.start].within[depth];
    let end = range.start + paragraphs[range.clone()].iter().take_while(|p| p.within.get(depth).is_some_and(|frame| frame.akin(&first))).count();
    let all = parts(paragraphs, range.start..end, depth).into_iter().filter_map(|range| match paragraphs[range.start].within[depth] { Frame::Cell(cell) => Some((cell, range)), _ => None }).collect();
    (all, end)
}

/// What each column needs: the least, and to be on whole lines.
fn columns(set: &Setting, cells: &[(Cell, Range<usize>)], depth: usize, wide: i32, small: bool, fonts: &mut Fonts) -> Vec<(i32, i32)> {
    let count = cells.iter().map(|(cell, _)| cell.column as usize + cell.across as usize).max().unwrap_or(1);
    let mut all = alloc::vec![(2 * ASIDE, 2 * ASIDE); count];
    let mut several = Vec::new();
    for (cell, range) in cells {
        let own = flow::widths(set, &Place { range: range.clone(), depth: depth + 1, x: 0, wide: wide - 2 * ASIDE, small, align: Align::Own }, fonts);
        let own = (own.0 + 2 * ASIDE, own.1 + 2 * ASIDE);
        if cell.across > 1 { several.push((cell.column as usize, cell.across as usize, own)); continue; }
        let column = &mut all[cell.column as usize];
        *column = (column.0.max(own.0), column.1.max(own.1));
    }
    // What a cell of several columns lacks is given to all of them.
    several.sort_by_key(|&(_, across, _)| across);
    for (from, across, own) in several {
        let of = &mut all[from..from + across];
        let lacks = (own.0 - of.iter().map(|c| c.0).sum::<i32>(), own.1 - of.iter().map(|c| c.1).sum::<i32>());
        for column in of { *column = (column.0 + lacks.0.max(0) / across as i32, column.1 + lacks.1.max(0) / across as i32); }
    }
    for column in &mut all { column.1 = column.1.max(column.0); }
    all
}

/// How a table is spread out, if it says that of all its columns or of none, and how wide those are where there is room `wide`.
fn spread(set: &Setting, cells: &[(Cell, Range<usize>)], wide: i32) -> (Spread, Vec<i32>) {
    let count = cells.iter().map(|(cell, _)| cell.column as usize + cell.across as usize).max().unwrap_or(1);
    let spread = cells.first().and_then(|(cell, _)| set.document.spread(cell.spread)).filter(|spread| spread.columns.is_empty() || spread.columns.len() == count).cloned().unwrap_or_default();
    let columns = spread.columns.iter().map(|&own| if spread.part { (i64::from(own) * i64::from(wide) / 1000) as i32 } else { long(own.into()) }).collect();
    (spread, columns)
}

impl Table {
    /// The table that begins with the first of `range`, where there is room `wide` from `x` on. `out`: it may stand out of that
    /// into the margins of the paper.
    #[allow(clippy::too_many_arguments)]
    pub fn new(set: &Setting, range: Range<usize>, depth: usize, sides: &[Side], x: i32, wide: i32, small: bool, out: bool, fonts: &mut Fonts) -> Self {
        let first = range.start;
        let (cells, end) = cells(set, range, depth);
        let (spread, mut widths) = spread(set, &cells, wide);
        let sheet = &set.sheet;
        let (from, to) = if out { ((EDGE - sheet.left).min(x), (sheet.width - sheet.left - EDGE).max(x + wide)) } else { (x, x + wide) };
        let indent = if spread.align == Align::Own { long(spread.indent.into()) } else { 0 };
        if widths.is_empty() {
            let room = (wide - indent).clamp((wide / 4).max(1), to - from);
            widths = shared_out(&columns(set, &cells, depth, room, small, fonts), room);
        }
        let mut whole: i32 = widths.iter().sum();
        if whole > to - from {
            for own in &mut widths { *own = ((*own as i64 * (to - from) as i64 / whole as i64) as i32).max(1); }
            whole = widths.iter().sum();
        }
        let begins = x;
        let x = match spread.align { Align::Centre => x + (wide - whole) / 2, Align::Right => x + wide - whole, _ => x + indent }.min(to - whole).max(from);
        let edges = core::iter::once(x).chain(widths.iter().scan(x, |x, wide| { *x += wide; Some(*x) })).collect();
        Self { cells: cells.into(), at: 0, columns: Rc::new(Columns { first, depth, edges, x: begins, room: [from, to] }), sides: sides.to_vec(), small, heads: None, begun: Vec::new(), end }
    }
    pub fn end(&self) -> usize { self.end }

    /// Where the table ends in a document, and what it needs within a cell.
    pub fn widths(set: &Setting, range: Range<usize>, depth: usize, wide: i32, small: bool, fonts: &mut Fonts) -> (usize, (i32, i32)) {
        let (cells, end) = cells(set, range, depth);
        let (spread, said) = spread(set, &cells, wide);
        let (least, most) = columns(set, &cells, depth, wide, small, fonts).into_iter().fold((0, 0), |(least, most), column| (least + column.0, most + column.1));
        let indent = if spread.align == Align::Own { long(spread.indent.into()).max(0) } else { 0 };
        let whole: i32 = said.iter().sum();
        (end, if whole > 0 && !spread.part { (least.min(whole), whole + indent) } else { (least, most + indent) })
    }

    /// The next rows.
    pub fn next(&mut self, set: &Setting, fonts: &mut Fonts) -> Option<Piece> {
        let (first, _) = self.cells.get(self.at)?;
        let (top, head) = (first.row, first.head);
        let (mut below, mut last) = (top + 1, self.at);
        while let Some((cell, _)) = self.cells.get(last).filter(|(cell, _)| cell.row < below) { below = below.max(cell.row + cell.down.max(1) as u32); last += 1; }
        let cells = self.cells[self.at..last].iter().map(|(cell, range)| {
            let from = cell.column as usize;
            let edges = &self.columns.edges;
            let (left, right) = (edges[from], edges[(from + cell.across.max(1) as usize).min(edges.len() - 1)]);
            let aside = ASIDE.min((right - left) / 4);
            let place = Place { range: range.clone(), depth: self.columns.depth + 1, x: left + aside, wide: (right - left - 2 * aside).max(POINT), small: self.small, align: cell.align };
            Boxed { cell: *cell, row: (cell.row - top) as usize, down: cell.down.max(1) as usize, x: left, wide: right - left, pieces: Flow::whole(set, place, fonts) }
        }).collect();
        self.at = last;
        let mut band = Band { rows: alloc::vec![0; (below - top) as usize], cells, columns: self.columns.clone(), head, heads: None };
        band.settle();
        if !head && !self.begun.is_empty() { self.heads = Some(Rc::new(core::mem::take(&mut self.begun))); }
        band.heads = self.heads.clone();
        let piece = Piece { high: band.high(), what: What::Rows(Box::new(band)), sides: self.sides.clone(), signs: Vec::new(), holds: head && self.at < self.cells.len(), notes: Vec::new() };
        if head && self.heads.is_none() { self.begun.push(piece.clone()); }
        Some(piece)
    }
}
