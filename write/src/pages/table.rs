//! A table on paper (258-APP-0343): how wide its columns are, its rows with what stands in their cells, and rows parted where
//! a page ends. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::flow::{self, Flow, Piece, Place, Side, What};
use super::*;
use crate::settled::parts;
use crate::tables::shared_out;
use crate::walls::{self, High, Rule, Ruled, Stand, Stroke, Walls};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::faces::Fonts;

/// The room beside a cell's text, and above and below it, where nothing else is said.
pub const ASIDE: i32 = twips(108);
const ABOVE: i32 = 3 * POINT;
fn room(walls: &Walls) -> [i32; 4] { core::array::from_fn(|side| if walls.room[side] == walls::ROOM[side] { [ABOVE, ASIDE][side % 2] } else { long(walls.room[side].into()) }) }
/// How near to the paper's edges a table may come that stands out into the margins: 5 mm.
pub const EDGE: i32 = long(50);

/// A cell with its place among the rows of its band.
#[derive(Clone)]
pub struct Boxed { pub cell: Cell, pub row: usize, pub down: usize, pub x: i32, pub wide: i32, pub pieces: Vec<Piece>, /** The colour behind it. */ pub behind: Option<u32>, /** The room above and below its words, and where they stand if it is higher. */ room: [i32; 2], stand: Stand, /** How far below its top they begin. */ top: i32, /** Its lines above and below, for a part of it that stands on another page. */ edges: [Stroke; 2] }

/// The columns of a table: the paragraph it begins with and which of its containers it is, the columns' edges, and between which
/// two places the table has room; `x`: where it would begin that is not set in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns { pub first: usize, pub depth: usize, pub edges: Vec<i32>, pub x: i32, pub room: [i32; 2] }

/// Rows of a table that cells of several rows join; mostly it is one row.
#[derive(Clone)]
pub struct Band { pub rows: Vec<i32>, pub cells: Vec<Boxed>, pub columns: Rc<Columns>, pub head: bool, /** The rows of the table's head, which every page of it begins with. */ pub heads: Option<Rc<Vec<Piece>>>, /** How high the rows are at the least, and whether that is all they are. */ least: Vec<(i32, bool)>, /** The lines, the heavier ones last; none: there is a usual one around each cell. */ pub lines: Option<Vec<Rule>>, /** The table begins with it. */ pub fresh: bool }

impl Boxed {
    // Down to its last line and to the end of its pictures, which may be lower; `only`: what is to be seen, without room.
    fn needs(&self, only: bool) -> i32 {
        let own = self.placed().filter_map(|(y, piece)| Some(y - self.top + if only { seen(piece)? } else { piece.high.max(piece.needs()) })).max().unwrap_or(0);
        if only { own } else { self.room[0] + own + self.room[1] }
    }
    /// The pieces with how far below the cell's top they begin.
    pub fn placed(&self) -> impl Iterator<Item = (i32, &Piece)> { self.pieces.iter().scan(self.top, |y, piece| { let own = *y; *y += piece.high; Some((own, piece)) }) }
}

impl Band {
    pub fn high(&self) -> i32 { self.rows.iter().sum() }
    /// How far below the band's top a cell begins, and how high it is.
    pub fn span(&self, cell: &Boxed) -> (i32, i32) { (self.rows[..cell.row].iter().sum(), self.rows[cell.row..cell.row + cell.down].iter().sum()) }
    pub fn notes(&self) -> Vec<Id> { self.cells.iter().flat_map(|cell| &cell.pieces).flat_map(Piece::named).collect() }

    // The rows are as high as their cells need, or as is said of them; the last row of a cell of several takes what they lack.
    fn settle(&mut self) {
        for (row, (least, _)) in self.rows.iter_mut().zip(&self.least) { *row = *least; }
        let mut order: Vec<usize> = (0..self.cells.len()).collect();
        order.sort_by_key(|&nth| (self.cells[nth].down, self.cells[nth].row));
        for nth in order {
            let cell = &self.cells[nth];
            let own = cell.row..cell.row + cell.down;
            // A row that is to be so high grows only for words that would not be seen.
            let free = own.clone().rev().find(|&row| !self.least[row].1);
            let lacks = cell.needs(free.is_none()) - self.rows[own.clone()].iter().sum::<i32>();
            if lacks > 0 { if let Some(row) = free.or(own.last()) { self.rows[row] += lacks; } }
        }
        for nth in 0..self.cells.len() {
            let (_, high) = self.span(&self.cells[nth]);
            let cell = &self.cells[nth];
            let free = high - cell.needs(false);
            let top = if free < 0 { (high - cell.needs(true)).clamp(0, cell.room[0]) } else { cell.room[0] + match cell.stand { Stand::Top => 0, Stand::Middle => free / 2, Stand::Bottom => free } };
            self.cells[nth].top = top;
        }
    }
    /// The lines as they lie from the band's own corner: from where to where, and how each is; those that are not there too.
    pub fn ruled(&self) -> impl Iterator<Item = ([i32; 4], Stroke)> + '_ {
        let edges = &self.columns.edges;
        let row = |at: usize| self.rows[..at.min(self.rows.len())].iter().sum::<i32>();
        let column = move |at: usize| edges[at.min(edges.len() - 1)];
        self.lines.iter().flatten().map(move |rule| (if rule.across { [column(rule.from), row(rule.at), column(rule.to), row(rule.at)] } else { [column(rule.at), row(rule.from), column(rule.at), row(rule.to)] }, rule.line))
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
        // The lines where it is cut: those of the cells that go on, below and above.
        let mut ends = self.lines.as_ref().map(|_| [Vec::new(), Vec::new()]);
        for mut cell in self.cells.iter().cloned() {
            if cell.row >= cut { cell.row -= begins; rest.push(cell); left = true; continue; }
            let shows = |cell: &Boxed| cell.pieces.iter().any(|piece| !piece.bare());
            let whole = cell.row + cell.down <= begins;
            if let (Some([above, below]), false) = (&mut ends, whole) {
                let (from, until) = (usize::from(cell.cell.column), usize::from(cell.cell.column + cell.cell.across.max(1)));
                for (all, at, line) in [(above, cut, cell.edges[1]), (below, 0, cell.edges[0])] {
                    match all.last_mut() { Some(Rule { to, line: last, .. }) if *to == from && *last == line => *to = until, _ => all.push(Rule { across: true, at, from, to: until, line }) }
                }
            }
            if whole { any |= shows(&cell); first.push(cell); continue; }
            let own = y - self.rows[..cell.row].iter().sum::<i32>() - cell.room[0] - cell.room[1];
            let other = parted(&mut cell.pieces, own);
            any |= shows(&cell);
            left |= !other.is_empty();
            rest.push(Boxed { row: cell.row.saturating_sub(begins), down: cell.row + cell.down - begins.max(cell.row), pieces: other, ..cell });
            cell.down = cut - cell.row;
            first.push(cell);
        }
        if !any { return None; }
        if !left { rest.clear(); }
        let mut least = self.least.split_off(begins);
        // A row that is parted is as high above as there is room, and below as its words need.
        if cut > begins { self.least.push((least[0].0.min(y - self.rows[..begins].iter().sum::<i32>()).max(0), false)); least[0] = (0, false); }
        let lines = self.lines.take().zip(ends).map(|(all, [above, below])| {
            let mut under: Vec<Rule> = all.iter().filter_map(|rule| if rule.across { (rule.at >= begins + usize::from(cut > begins)).then(|| Rule { at: rule.at - begins, ..*rule }) } else { (rule.to > begins).then(|| Rule { from: rule.from.saturating_sub(begins), to: rule.to - begins, ..*rule }) }).collect();
            let mut over: Vec<Rule> = all.into_iter().filter_map(|rule| if rule.across { (rule.at < cut + usize::from(cut == begins)).then_some(rule) } else { (rule.from < cut).then(|| Rule { to: rule.to.min(cut), ..rule }) }).collect();
            over.extend(above);
            under.extend(below);
            for lines in [&mut over, &mut under] { lines.sort_by_key(|rule| rule.line.weight()); }
            (over, under)
        });
        let (over, under) = lines.unzip();
        self.lines = over;
        let mut other = Band { rows: alloc::vec![0; self.rows.len() - begins], cells: rest, columns: self.columns.clone(), head: self.head, heads: self.heads.clone(), least, lines: under, fresh: false };
        (self.rows, self.cells) = (alloc::vec![0; cut], first);
        self.settle();
        other.settle();
        Some(other)
    }
}

// How far down in a piece something is to be seen; none: nothing of it is.
fn seen(piece: &Piece) -> Option<i32> {
    let whole = || Some(piece.high.max(piece.needs()));
    match &piece.what {
        What::Space | What::Edge(_) | What::Page | What::Column => None,
        What::Line { text, nth, .. } => if text.chars[text.lines[*nth].from..text.lines[*nth].to].iter().any(|c| !c.is_whitespace()) || !text.pictures.is_empty() { whole() } else { None },
        // Of a table without lines and grounds only its words are.
        What::Rows(band) if band.lines.as_ref().is_some_and(|lines| lines.iter().all(|rule| rule.line == crate::walls::NONE)) && band.cells.iter().all(|cell| cell.behind.is_none()) => band.cells.iter().filter_map(|cell| Some(band.span(cell).0 + cell.placed().filter_map(|(y, piece)| Some(y + seen(piece)?)).max()?)).max(),
        _ => whole(),
    }
}

/// Takes away what stands below a box so `high` and has no words, such as the sign of an empty item.
pub fn held(piece: &mut Piece, high: i32) {
    let What::Rows(band) = &mut piece.what else { return };
    for cell in &mut band.cells {
        while cell.placed().last().is_some_and(|(y, last)| y + last.high > high && seen(last).is_none()) { cell.pieces.pop(); }
    }
}

// What of some pieces does not fit in `room`; the others stay.
fn parted(pieces: &mut Vec<Piece>, room: i32) -> Vec<Piece> {
    let (mut y, mut at) = (0, 0);
    while at < pieces.len() && y + pieces[at].needs() + pieces[at].closes() <= room { y += pieces[at].high; at += 1; }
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
    let spaces = after.iter().take_while(|piece| matches!(piece.what, What::Space | What::Edge(false))).count();
    after.drain(..spaces);
    // A frame that is parted begins again.
    let edge = after.first().filter(|piece| !matches!(piece.what, What::Edge(_))).and_then(|piece| piece.round.as_ref().filter(|round| round.above() > 0).map(|round| Piece::edge(true, round, piece.sides.clone(), true)));
    if let Some(edge) = edge { after.insert(0, edge); }
    after
}

impl Piece {
    /// How high a page must be at the least to have a line of this one: of rows, the first that a cell has.
    pub fn least(&self) -> i32 {
        let What::Rows(band) = &self.what else { return self.needs() };
        let line = |pieces: &[Piece]| { let at = pieces.iter().position(|piece| !piece.bare())?; Some(pieces[..at].iter().map(|piece| piece.high).sum::<i32>() + pieces[at].least() + pieces[at].closes()) };
        band.cells.iter().filter_map(|cell| Some(band.rows[..cell.row].iter().sum::<i32>() + cell.room[0] + cell.room[1] + line(&cell.pieces)?)).min().unwrap_or(self.high)
    }
    /// Whether only the height that is said of its rows goes beyond `room`, and none of their words.
    pub fn spare(&self, room: i32) -> bool {
        let What::Rows(band) = &self.what else { return false };
        band.least.iter().any(|(least, _)| *least > 0) && band.cells.iter().all(|cell| band.rows[..cell.row].iter().sum::<i32>() + cell.needs(false) <= room)
    }
    /// Parts a table's rows where `room` ends, if some of them can stand there: gives what goes over leaf, if there is any.
    pub fn part(&mut self, room: i32) -> Option<Option<Piece>> {
        let What::Rows(band) = &mut self.what else { return None };
        let rest = band.part(room)?;
        self.high = band.high();
        if rest.cells.is_empty() { return Some(None); }
        let holds = core::mem::replace(&mut self.holds, false);
        Some(Some(Piece { high: rest.high(), what: What::Rows(Box::new(rest)), sides: self.sides.clone(), signs: Vec::new(), holds, notes: Vec::new(), round: None }))
    }
}

/// What stands in a box, from its own left edge on: a cell by itself.
pub fn boxed(set: &Setting, range: Range<usize>, walls: &Walls, wide: i32, fonts: &mut Fonts) -> Piece {
    // Its lines stand on its edges, half of them within: no words are under them.
    let own = room(walls);
    let [over, beside, under, before] = core::array::from_fn(|side| own[side].max(super::around::thick(&walls.lines[side]) / 2));
    // Of a narrow one no more than five of six parts is room.
    let most = wide / 6 * 5;
    let (before, beside) = if before + beside > most { (most * (before / 64) / ((before + beside) / 64).max(1), most * (beside / 64) / ((before + beside) / 64).max(1)) } else { (before, beside) };
    let columns = Rc::new(Columns { first: range.start, depth: 0, edges: Vec::from([0, wide]), x: 0, room: [0, wide] });
    let cell = Cell { table: 0, row: 0, column: 0, down: 1, across: 1, head: false, align: Align::Own, face: 0, spread: 0, walls: 0 };
    let place = Place { range, depth: 1, x: before, wide: (wide - before - beside).max(POINT), small: false, align: Align::Own };
    let behind = walls.behind(false).map(|[r, g, b]| u32::from_be_bytes([0, r, g, b]));
    let least = match walls.high { High::Own => (0, false), High::Least(high) => (long(high.into()), false), High::Exact(high) => (long(high.into()), true) };
    let mut lines = Ruled::new(&[(cell, walls.clone())]).of(0..1);
    lines.sort_by_key(|rule| rule.line.weight());
    let cell = Boxed { cell, row: 0, down: 1, x: 0, wide, pieces: Flow::whole(set, place, fonts), behind, room: [over, under], stand: walls.stand, top: over, edges: [walls.lines[walls::ABOVE], walls.lines[walls::BELOW]] };
    let mut band = Band { rows: Vec::from([0]), cells: Vec::from([cell]), columns, head: false, heads: None, least: Vec::from([least]), lines: Some(lines), fresh: false };
    band.settle();
    Piece { high: band.high(), what: What::Rows(Box::new(band)), ..Piece::space(0, Vec::new(), false) }
}

/// A table that is set row by row.
#[derive(Clone)]
pub struct Table { cells: Rc<[(Cell, Range<usize>)]>, at: usize, columns: Rc<Columns>, sides: Vec<Side>, small: bool, heads: Option<Rc<Vec<Piece>>>, begun: Vec<Piece>, end: usize, /** Its lines, if some cell looks otherwise than usual. */ ruled: Option<Rc<Ruled>> }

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
    let usual = cells.iter().all(|(cell, _)| cell.walls == 0);
    let mut all = alloc::vec![if usual { (2 * ASIDE, 2 * ASIDE) } else { (2 * POINT, 2 * POINT) }; count];
    let mut several = Vec::new();
    for (cell, range) in cells {
        let [_, right, _, left] = room(&set.document.walls(cell.walls));
        let own = flow::widths(set, &Place { range: range.clone(), depth: depth + 1, x: 0, wide: wide - left - right, small, align: Align::Own }, fonts);
        let own = (own.0 + left + right, own.1 + left + right);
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
    /// The table that begins with the first of `range`, where there is room `wide` from `x` on. `out`: from where to where it may stand
    /// out of that, into the margins of the paper.
    #[allow(clippy::too_many_arguments)]
    pub fn new(set: &Setting, range: Range<usize>, depth: usize, sides: &[Side], x: i32, wide: i32, small: bool, out: Option<[i32; 2]>, fonts: &mut Fonts) -> Self {
        let first = range.start;
        let (cells, end) = cells(set, range, depth);
        let (spread, mut widths) = spread(set, &cells, wide);
        let (from, to) = out.map_or((x, x + wide), |[from, to]| (from.min(x), to.max(x + wide)));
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
        // One of too many places is drawn with the usual lines.
        let few = || walls::places(&cells.iter().map(|(cell, _)| *cell).collect::<Vec<_>>()) <= walls::PLACES;
        let ruled = (cells.iter().any(|(cell, _)| cell.walls != 0) && few()).then(|| Rc::new(Ruled::new(&cells.iter().map(|(cell, _)| (*cell, set.document.walls(cell.walls))).collect::<Vec<_>>())));
        Self { ruled, cells: cells.into(), at: 0, columns: Rc::new(Columns { first, depth, edges, x: begins, room: [from, to] }), sides: sides.to_vec(), small, heads: None, begun: Vec::new(), end }
    }
    pub fn end(&self) -> usize { self.end }
    /// Whether it has no more rows.
    pub fn over(&self) -> bool { self.at >= self.cells.len() && self.begun.is_empty() }
    /// The paragraph it begins with, if none of it was given yet.
    pub fn fresh(&self) -> Option<usize> { (self.at == 0).then_some(self.columns.first) }
    /// Whether boxes stand beside the words of its head.
    pub fn boxes(&self) -> bool { self.begun.iter().chain(self.heads.iter().flat_map(|heads| heads.iter())).any(Piece::boxes) }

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
        let (top, head, first_of) = (first.row, first.head, self.at == 0);
        let (mut below, mut last) = (top + 1, self.at);
        while let Some((cell, _)) = self.cells.get(last).filter(|(cell, _)| cell.row < below) { below = below.max(cell.row + cell.down.max(1) as u32); last += 1; }
        let mut least = alloc::vec![(0, false); (below - top) as usize];
        let mut cells: Vec<Boxed> = self.cells[self.at..last].iter().map(|(cell, range)| {
            let walls = set.document.walls(cell.walls);
            let [over, beside, under, before] = room(&walls);
            let row = (cell.row - top) as usize;
            match walls.high { High::Own => {} High::Least(high) => least[row] = (long(high.into()).max(least[row].0), false), High::Exact(high) => least[row] = (long(high.into()).max(least[row].0), true) }
            let from = cell.column as usize;
            let edges = &self.columns.edges;
            let (left, right) = (edges[from], edges[(from + cell.across.max(1) as usize).min(edges.len() - 1)]);
            // Of a narrow cell no more than its half is room, or five of six parts if it is said for it.
            let (wide, usual) = (right - left, (before, beside) == (ASIDE, ASIDE));
            let most = if usual { wide / 4 * 2 } else { wide / 6 * 5 };
            let (before, beside) = if usual { (before.min(wide / 4), beside.min(wide / 4)) } else if before + beside > most { (most * (before / 64) / ((before + beside) / 64).max(1), most * (beside / 64) / ((before + beside) / 64).max(1)) } else { (before, beside) };
            let place = Place { range: range.clone(), depth: self.columns.depth + 1, x: left + before, wide: (right - left - before - beside).max(POINT), small: self.small, align: cell.align };
            let behind = walls.behind(cell.head).map(|[r, g, b]| u32::from_be_bytes([0, r, g, b]));
            Boxed { cell: *cell, row, down: cell.down.max(1) as usize, x: left, wide: right - left, pieces: Flow::whole(set, place, fonts), behind, room: [over, under], stand: walls.stand, top: over, edges: [walls.lines[walls::ABOVE], walls.lines[walls::BELOW]] }
        }).collect();
        // The words of a row's cells begin as low as those of the one with the most room above them, as in office programs.
        let mut over = alloc::vec![0; (below - top) as usize];
        for cell in &cells { over[cell.row] = cell.room[0].max(over[cell.row]); }
        for cell in &mut cells { cell.room[0] = over[cell.row]; }
        self.at = last;
        let mut band = Band { rows: alloc::vec![0; (below - top) as usize], cells, columns: self.columns.clone(), head, heads: None, least, lines: None, fresh: first_of };
        band.lines = self.ruled.as_ref().map(|ruled| { let mut lines = ruled.of(top as usize..below as usize); lines.sort_by_key(|rule| rule.line.weight()); lines });
        band.settle();
        if !head && !self.begun.is_empty() { self.heads = Some(Rc::new(core::mem::take(&mut self.begun))); }
        band.heads = self.heads.clone();
        // A head goes over leaf with what follows it, unless it takes more than half a page.
        let sheet = &set.sheet;
        let holds = head && self.at < self.cells.len() && self.begun.iter().map(|piece| piece.high).sum::<i32>() + band.high() <= (sheet.height - sheet.top - sheet.bottom) / 2;
        let piece = Piece { high: band.high(), what: What::Rows(Box::new(band)), sides: self.sides.clone(), signs: Vec::new(), holds, notes: Vec::new(), round: None };
        if head && self.heads.is_none() { self.begun.push(piece.clone()); }
        Some(piece)
    }
}
