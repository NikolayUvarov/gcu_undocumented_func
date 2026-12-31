//! Tables made and changed (258-APP-0339): their rows, columns and cells, taken apart and put together again as a whole.
use crate::containers::{span, whole};
use crate::doc::*;
use crate::editing::{fixed, Done, Editor, Place};
use crate::walls::{self, over, High, Known, Stand, Stroke, Walls, ABOVE, BELOW, LEFT, RIGHT};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::ops::Range;

/// What is done to the table the cursor is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cells { Above, Below, Before, After, /** The rows selected go. */ RowsOut, ColumnsOut, /** The whole table goes. */ Out, /** The cells selected become one. */ Join, /** A cell of several becomes as many again. */ Part, /** Its first row is a head, or no more. */ Head }

/// The most columns and rows of a new table.
pub const COLUMNS: usize = 64;
pub const ROWS: usize = 1000;

/// A table taken apart: the paragraphs it takes, which of their containers its cells are, its cells with what stands in them,
/// and the page it begins.
struct Table { range: Range<usize>, depth: usize, around: Vec<Frame>, cells: Vec<(Cell, Vec<Paragraph>)>, page: Opens }

impl Table {
    fn size(&self) -> (u32, u16) { self.cells.iter().fold((0, 0), |(rows, columns), (cell, _)| (rows.max(cell.row + u32::from(cell.down)), columns.max(cell.column + cell.across))) }
    fn heads(&self) -> u32 { (0..).take_while(|&row| self.cells.iter().any(|(cell, _)| cell.row == row && cell.head)).count() as u32 }
    fn new(&self, row: u32, column: u16, align: Align, walls: Id) -> (Cell, Vec<Paragraph>) { (Cell { table: self.cells[0].0.table, row, column, down: 1, across: 1, head: false, align, face: 0, spread: self.cells[0].0.spread, walls }, alloc::vec![Paragraph::default()]) }
    /// How a column's words stand.
    fn align(&self, column: u16) -> Align { self.cells.iter().rev().find(|(cell, _)| cell.column == column).map_or(Align::Own, |(cell, _)| cell.align) }
    /// The cell that takes a place.
    fn at(&self, row: u32, column: u16) -> Option<&Cell> { self.cells.iter().map(|(cell, _)| cell).find(|cell| (cell.row..cell.row + u32::from(cell.down)).contains(&row) && (cell.column..cell.column + cell.across).contains(&column)) }
    /// The looks of the cells along a line, which new ones there take over: of row `row`, or of column `column`.
    fn looks(&self, row: Option<u32>, column: Option<u16>) -> BTreeMap<u32, Id> {
        let mut all = BTreeMap::new();
        for (cell, _) in &self.cells {
            if let Some(row) = row { if (cell.row..cell.row + u32::from(cell.down)).contains(&row) { all.extend((cell.column..cell.column + cell.across).map(|at| (u32::from(at), cell.walls))); } }
            if let Some(column) = column { if (cell.column..cell.column + cell.across).contains(&column) { all.extend((cell.row..cell.row + u32::from(cell.down)).map(|at| (at, cell.walls))); } }
        }
        all
    }
    /// The paragraphs of all cells, one after another.
    fn whole(mut self, heads: u32) -> Vec<Paragraph> {
        self.cells.sort_by_key(|(cell, _)| (cell.row, cell.column));
        let mut all = Vec::new();
        for (cell, paragraphs) in self.cells {
            let cell = Frame::Cell(Cell { head: cell.row < heads, ..cell });
            all.extend(paragraphs.into_iter().map(|mut p| { p.within = self.around.iter().copied().chain([cell]).chain(p.within).collect(); p }));
        }
        // Whatever its first paragraph is now begins the page.
        if let Some(first) = all.first_mut() { first.page = self.page; }
        all
    }
}

/// The widths of columns in so much room; of each is known what it needs at the least, and to have whole lines.
pub fn shared_out(columns: &[(i32, i32)], wide: i32) -> Vec<i32> {
    let (least, most) = columns.iter().fold((0i64, 0i64), |(least, most), column| (least + column.0 as i64, most + column.1 as i64));
    let wide = wide as i64;
    if most <= wide { return columns.iter().map(|column| column.1).collect(); }
    if least <= wide { return columns.iter().map(|&(a, b)| a + ((b - a) as i64 * (wide - least) / (most - least).max(1)) as i32).collect(); }
    // Narrow columns stay as they are, and the wide ones share what is left.
    let mut order: Vec<i64> = columns.iter().map(|column| column.0 as i64).collect();
    order.sort_unstable();
    let (mut left, mut most) = (wide, 0);
    for (nth, &own) in order.iter().enumerate() {
        most = left / (order.len() - nth) as i64;
        if own > most { break; }
        left -= own;
    }
    columns.iter().map(|column| (column.0 as i64).min(most.max(1)) as i32).collect()
}

/// How wide the columns of a table are where the text is so many inches wide, in tenths of a millimetre; those that are as wide
/// as their words need by what letters are wide in most fonts, more or less.
pub fn guessed(document: &Document, cells: &[(Cell, Range<usize>)], spread: &Spread, count: usize, room: f32) -> Vec<u16> {
    let most = (room * 254.0).clamp(100.0, 30_000.0);
    let narrow = |wide: i32| wide.clamp(i32::from(*COLUMN.start()), i32::from(*COLUMN.end())) as u16;
    if !spread.columns.is_empty() { return spread.columns.iter().map(|&own| if spread.part { narrow((f32::from(own) * most / 1000.0 + 0.5) as i32) } else { own }).collect(); }
    let mut all = alloc::vec![(80, 80); count];
    for (cell, range) in cells.iter().filter(|(cell, _)| cell.across == 1) {
        let Some(own) = all.get_mut(usize::from(cell.column)) else { continue };
        let walls = document.walls(cell.walls);
        let beside = i32::from(walls.room[walls::LEFT] + walls.room[walls::RIGHT]);
        for paragraph in &document.paragraphs[range.clone()] {
            let manner = document.styles.manner(paragraph);
            let size = paragraph.rich.spans().filter_map(|(_, look)| look.size).max().unwrap_or(0).max(manner.size);
            // Other fonts are wider than the one it is reckoned by; so are bold letters.
            let em = i64::from(size) * 254 / 1440 * if manner.bold { 114 } else { 106 } / 100;
            let long = |pieces: &mut dyn Iterator<Item = &str>| (pieces.map(|piece| piece.chars().take(400).map(breadth).sum::<i64>()).max().unwrap_or(0) * em / 1000) as i32 + beside + 2;
            *own = (long(&mut paragraph.text().split([' ', SOFT, HARD])).max(own.0), long(&mut paragraph.text().split([SOFT, HARD])).max(own.1));
        }
    }
    shared_out(&all, most as i32).into_iter().map(narrow).collect()
}

/// How wide a letter is, in thousandths of how high its line is.
pub fn breadth(c: char) -> i64 {
    match c {
        'i' | 'j' | 'l' | 't' | 'f' | 'r' | 'I' | ' ' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | '(' | ')' | '[' | ']' | '-' => 330,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '\u{2014}' | 'ж' | 'м' | 'ш' | 'щ' | 'ы' | 'ю' | 'Ж' | 'М' | 'Ф' | 'Ш' | 'Щ' | 'Ы' | 'Ю' => 890,
        '\u{2E80}'.. => 1000,
        c if c.is_uppercase() => 730,
        _ => 540,
    }
}

/// Whether the cells of a table stand in their order and take every place of it once.
pub fn full(cells: &[Cell]) -> bool {
    let (rows, columns) = cells.iter().fold((0, 0), |(rows, columns), cell| (rows.max(u64::from(cell.row) + u64::from(cell.down)), columns.max(usize::from(cell.column) + usize::from(cell.across))));
    // Until which row each column is taken, and the first place that may be free.
    let (mut until, mut row, mut column) = (alloc::vec![0u64; columns], 0, 0);
    for cell in cells {
        loop {
            while column < columns && until[column] > row { column += 1; }
            if column < columns { break; }
            (row, column) = (row + 1, 0);
        }
        if (u64::from(cell.row), usize::from(cell.column)) != (row, column) || cell.down == 0 || cell.across == 0 { return false; }
        for until in &mut until[column..column + usize::from(cell.across)] { if *until > row { return false; } *until = row + u64::from(cell.down); }
        column += usize::from(cell.across);
    }
    until.iter().all(|&until| until == rows)
}

/// Paragraphs copied out of a document, in which tables lack the cells that were not copied: rows and columns with none go,
/// and the others get empty cells.
pub fn filled(paragraphs: Vec<Paragraph>, depth: usize) -> Vec<Paragraph> {
    let mut all = Vec::with_capacity(paragraphs.len());
    let mut rest = paragraphs.into_iter().peekable();
    while let Some(first) = rest.next() {
        let Some(frame) = first.within.get(depth).copied() else { all.push(first); continue };
        let mut same = alloc::vec![first];
        while let Some(next) = rest.next_if(|next| next.within.get(depth).is_some_and(|other| if matches!(frame, Frame::Cell(_)) { other.akin(&frame) } else { other.joins(&frame) })) { same.push(next); }
        let Frame::Cell(Cell { table, .. }) = frame else { all.extend(filled(same, depth + 1)); continue };
        let cell = |p: &Paragraph| match p.within.get(depth) { Some(Frame::Cell(cell)) => *cell, _ => Cell { table, row: 0, column: 0, down: 1, across: 1, head: false, align: Align::Own, face: 0, spread: 0, walls: 0 } };
        let spread = cell(&same[0]).spread;
        let walls = walls::most(same.iter().map(|p| cell(p).walls));
        let (row, column) = same.iter().map(cell).fold((u32::MAX, u16::MAX), |(row, column), cell| (row.min(cell.row), column.min(cell.column)));
        // A row is one of the head if all that is in it is; a cell that reached down from the head may now stand in another.
        let (mut holes, mut heads, mut plain) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let end = same.iter().map(cell).fold((0, 0), |(rows, columns), cell| (rows.max(cell.row + u32::from(cell.down)), columns.max(cell.column + cell.across)));
        for row in row..end.0 { for column in column..end.1 { holes.insert((row, column)); } }
        for cell in same.iter().map(cell) { for row in cell.row..cell.row + u32::from(cell.down) { for column in cell.column..cell.column + cell.across { holes.remove(&(row, column)); } } if cell.head { heads.insert(cell.row); } else { plain.insert(cell.row); } }
        heads.retain(|row| !plain.contains(row));
        let around = same[0].within[..depth].to_vec();
        same.extend(holes.into_iter().map(|(row, column)| Paragraph { within: around.iter().copied().chain([Frame::Cell(Cell { table, row, column, down: 1, across: 1, head: heads.contains(&row), align: Align::Own, face: 0, spread, walls })]).collect(), ..Paragraph::default() }));
        same.sort_by_key(|p| { let cell = cell(p); (cell.row, cell.column) });
        for paragraph in &mut same { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { (cell.head, cell.row, cell.column) = (heads.contains(&cell.row), cell.row - row, cell.column - column); } }
        // What stands within a cell, the same way.
        let mut cells = same.into_iter().peekable();
        while let Some(first) = cells.next() {
            let own = first.within[depth];
            let mut inside = alloc::vec![first];
            while let Some(next) = cells.next_if(|next| next.within[depth].joins(&own)) { inside.push(next); }
            all.extend(filled(inside, depth + 1));
        }
    }
    all
}

/// The first column that each table of some paragraphs has there.
pub fn firsts(paragraphs: &[Paragraph]) -> BTreeMap<Id, u16> {
    let mut all = BTreeMap::new();
    for frame in paragraphs.iter().flat_map(|p| &p.within) { if let Frame::Cell(cell) = frame { all.entry(cell.table).and_modify(|first: &mut u16| *first = cell.column.min(*first)).or_insert(cell.column); } }
    all
}
/// Tables that have not all their columns any more get the widths of those they have, and cells that stand beside each other now
/// say the same of the line between them; `firsts`: where each began.
pub fn narrowed(document: &mut Document, firsts: &BTreeMap<Id, u16>) {
    let mut paragraphs = core::mem::take(&mut document.paragraphs);
    narrowed_in(document, &mut paragraphs, firsts);
    document.paragraphs = paragraphs;
}
/// The same of some paragraphs that are to be of the document.
pub fn narrowed_in(document: &mut Document, paragraphs: &mut [Paragraph], firsts: &BTreeMap<Id, u16>) {
    walls::settled(document, paragraphs);
    let mut wide: BTreeMap<Id, (Id, u16)> = BTreeMap::new();
    for frame in paragraphs.iter().flat_map(|p| &p.within) { if let Frame::Cell(cell) = frame { if cell.spread != 0 { let end = cell.column + cell.across; wide.entry(cell.table).and_modify(|(_, most)| *most = end.max(*most)).or_insert((cell.spread, end)); } } }
    let mut new: BTreeMap<Id, Id> = BTreeMap::new();
    for (table, (spread, count)) in wide {
        let Some(own) = document.spread(spread).filter(|own| !own.columns.is_empty() && own.columns.len() != usize::from(count)) else { continue };
        let from = usize::from(firsts.get(&table).copied().unwrap_or(0));
        let other = Spread { columns: own.columns.get(from..from + usize::from(count)).map_or(Vec::new(), <[u16]>::to_vec), ..own.clone() };
        new.insert(table, document.spreads(other));
    }
    if new.is_empty() { return; }
    for frame in paragraphs.iter_mut().flat_map(|p| &mut p.within) { if let Frame::Cell(cell) = frame { if let Some(&id) = new.get(&cell.table) { cell.spread = id; } } }
}

impl Spread {
    /// A column put in at `at`, as wide as the one `beside`; the table gets no wider than `most` by it, or than it was.
    fn with(&mut self, at: usize, beside: usize, most: u32) {
        let Some(&wide) = self.columns.get(beside) else { return };
        let most = if self.part { 1000 } else { most }.max(self.whole());
        self.columns.insert(at.min(self.columns.len()), wide);
        let whole = self.whole();
        if whole > most { for wide in &mut self.columns { *wide = ((u32::from(*wide) * most / whole) as u16).max(*COLUMN.start()); } }
    }
}

/// Which cells of a table something is said of, by those selected or the one at the cursor; and which of their lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose { Here, Rows, Columns, Table }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edges { All, Around, Between, Above, Below, Left, Right }
/// How cells are to look from now on; what is not said stays as each of them has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walling { pub of: Whose, pub lines: Option<(Edges, Stroke)>, /** A colour, or nothing. */ pub ground: Option<Option<[u8; 3]>>, pub stand: Option<Stand>, pub high: Option<High>, pub room: Option<[u16; 4]> }

impl Editor {
    /// How the first of the cells selected looks, whether it is of the table's head, and whether they are several.
    pub fn walls(&self) -> Option<(Walls, bool, bool)> {
        let (table, here) = self.apart()?;
        let (rows, columns) = self.chosen(&table, here);
        let first = table.at(rows.start, columns.start)?;
        Some((self.document.walls(first.walls), first.head, table.cells.iter().filter(|(cell, _)| rows.contains(&cell.row) && columns.contains(&cell.column)).count() > 1))
    }
    /// The cells selected, or more of their table, look so. What touches them from outside gets their lines too.
    pub fn walled(&mut self, wish: Walling) -> Done {
        let Some((table, here)) = self.apart() else { return Err("The cursor is in no table") };
        let (mut rows, mut columns) = self.chosen(&table, here);
        let (height, width) = table.size();
        if matches!(wish.of, Whose::Rows | Whose::Table) { columns = 0..width; }
        if matches!(wish.of, Whose::Columns | Whose::Table) { rows = 0..height; }
        let (range, depth, mut known) = (table.range.clone(), table.depth, Known::default());
        let mut looks = BTreeMap::new();
        for (cell, _) in &table.cells {
            let was = self.document.walls(cell.walls);
            let mut walls = was;
            let (down, across) = (cell.row..cell.row + u32::from(cell.down), cell.column..cell.column + cell.across);
            let within = rows.contains(&cell.row) && columns.contains(&cell.column);
            if let Some((edges, line)) = wish.lines {
                // Whether each side of it is at an edge of those, from within or from outside.
                let along = (rows.start <= down.start && down.end <= rows.end, columns.start <= across.start && across.end <= columns.end);
                let edge = if within { [down.start == rows.start, across.end == columns.end, down.end == rows.end, across.start == columns.start] } else { [along.1 && down.start == rows.end, along.0 && across.end == columns.start, along.1 && down.end == rows.start, along.0 && across.start == columns.end] };
                for side in [ABOVE, RIGHT, BELOW, LEFT] {
                    let named = match edges { Edges::Above => Some(ABOVE), Edges::Right => Some(RIGHT), Edges::Below => Some(BELOW), Edges::Left => Some(LEFT), _ => None };
                    // Seen from the cells, the side of one outside is the one over against it.
                    let own = if within { side } else { over(side) };
                    let meant = match edges { Edges::All => within || edge[side], Edges::Around => edge[side], Edges::Between => within && !edge[side], _ => edge[side] && named == Some(own) };
                    if meant { walls.lines[side] = line; }
                }
            }
            if let (Some(high), true) = (wish.high, rows.contains(&cell.row)) { walls.high = high; }
            if within {
                if let Some(ink) = wish.ground { walls.ground = Walls::grounded(ink, cell.head); }
                if let Some(stand) = wish.stand { walls.stand = stand; }
                if let Some(room) = wish.room { walls.room = room; }
            }
            if walls != was { looks.insert((cell.row, cell.column), walls); }
        }
        if looks.is_empty() { return Ok(()); }
        let selected = self.selected;
        self.step(|editor| {
            let looks: BTreeMap<(u32, u16), Id> = looks.into_iter().map(|(at, walls)| (at, known.id(&mut editor.document, walls))).collect();
            let mut by: Vec<Paragraph> = editor.document.paragraphs[range.clone()].iter().cloned().map(|mut p| { if let Some(Frame::Cell(cell)) = p.within.get_mut(depth) { if let Some(&id) = looks.get(&(cell.row, cell.column)) { cell.walls = id; } } p.origin = None; p }).collect();
            walls::agree(&mut editor.document, &mut by, depth);
            editor.put(range, by);
            editor.selected = selected;
            Ok(())
        })
    }
    /// How the table is spread out that a paragraph stands in, and its columns.
    pub fn spread(&self, nth: usize) -> Option<(Spread, usize)> {
        let (depth, cell) = self.cell(nth)?;
        let count = self.document.paragraphs[self.table(nth, depth)].iter().filter_map(|p| if let Some(Frame::Cell(cell)) = p.within.get(depth) { Some(usize::from(cell.column + cell.across)) } else { None }).max()?;
        Some((self.document.spread(cell.spread).cloned().unwrap_or_default(), count))
    }
    /// The table at the cursor spread out so; the widths are those of all its columns, or none.
    pub fn spread_out(&mut self, spread: Spread) -> Done {
        let nth = self.selected.cursor.paragraph;
        let Some((depth, _)) = self.cell(nth) else { return Err("The cursor is in no table") };
        self.spread_at(nth, depth, spread)
    }
    /// The same for the table whose cell at `depth` a paragraph stands in.
    pub fn spread_at(&mut self, nth: usize, depth: usize, spread: Spread) -> Done {
        let range = self.table(nth, depth);
        let count = self.document.paragraphs[range.clone()].iter().filter_map(|p| match p.within.get(depth) { Some(Frame::Cell(cell)) => Some(usize::from(cell.column + cell.across)), _ => None }).max().unwrap_or(0);
        if !spread.columns.is_empty() && spread.columns.len() != count { return Err("The table has another number of columns"); }
        let Some(spread) = spread.sound() else { return Err("A column is 1 to 1000 mm wide, or 1 to 100 %") };
        let selected = self.selected;
        self.step(|editor| {
            let id = editor.document.spreads(spread);
            let by = editor.document.paragraphs[range.clone()].iter().cloned().map(|mut p| { if let Some(Frame::Cell(cell)) = p.within.get_mut(depth) { cell.spread = id; } p.origin = None; p }).collect();
            editor.put(range, by);
            editor.selected = selected;
            Ok(())
        })
    }
    /// The cell a paragraph stands in, and which of its containers it is.
    pub fn cell(&self, nth: usize) -> Option<(usize, Cell)> { self.document.paragraphs[nth].within.iter().copied().enumerate().rev().find_map(|(depth, frame)| if let Frame::Cell(cell) = frame { Some((depth, cell)) } else { None }) }
    /// The paragraphs of the table whose cell at `depth` a paragraph stands in.
    pub fn table(&self, nth: usize, depth: usize) -> Range<usize> { whole(&self.document.paragraphs, nth, depth) }

    fn apart(&self) -> Option<(Table, Cell)> {
        let nth = self.selected.cursor.paragraph;
        let (depth, here) = self.cell(nth)?;
        let range = self.table(nth, depth);
        let mut cells: Vec<(Cell, Vec<Paragraph>)> = Vec::new();
        for paragraph in &self.document.paragraphs[range.clone()] {
            let Some(Frame::Cell(cell)) = paragraph.within.get(depth).copied() else { continue };
            let mut other = paragraph.clone();
            other.within.drain(..=depth);
            match cells.last_mut() { Some((last, all)) if (last.row, last.column) == (cell.row, cell.column) => all.push(other), _ => cells.push((cell, alloc::vec![other])) }
        }
        let page = cells.first_mut().map(|(_, all)| core::mem::take(&mut all[0].page)).unwrap_or_default();
        Some((Table { range, depth, around: self.document.paragraphs[nth].within[..depth].to_vec(), cells, page }, here))
    }
    // The rows and columns of the cells between the ends of what is selected; whole cells of the others too.
    fn chosen(&self, table: &Table, here: Cell) -> (Range<u32>, Range<u16>) {
        let mut all = alloc::vec![here];
        if let Some((from, to)) = self.selection() { for nth in [from.paragraph, to.paragraph] { if let Some(Frame::Cell(cell)) = self.document.paragraphs[nth].within.get(table.depth).filter(|_| table.range.contains(&nth)) { all.push(*cell); } } }
        let (mut rows, mut columns) = (here.row..here.row + 1, here.column..here.column + 1);
        for cell in all { rows = rows.start.min(cell.row)..rows.end.max(cell.row + u32::from(cell.down)); columns = columns.start.min(cell.column)..columns.end.max(cell.column + cell.across); }
        // A cell that is partly inside belongs to it.
        loop {
            let was = (rows.clone(), columns.clone());
            for (cell, _) in &table.cells {
                let (down, across) = (cell.row..cell.row + u32::from(cell.down), cell.column..cell.column + cell.across);
                if down.start < rows.end && down.end > rows.start && across.start < columns.end && across.end > columns.start { rows = rows.start.min(down.start)..rows.end.max(down.end); columns = columns.start.min(across.start)..columns.end.max(across.end); }
            }
            if was == (rows.clone(), columns.clone()) { return (rows, columns); }
        }
    }

    /// A new table after the paragraph here, or in its place if it is empty; the cursor goes into its first cell.
    pub fn insert_table(&mut self, rows: usize, columns: usize, head: bool) -> Done {
        if rows == 0 || columns == 0 || rows > ROWS || columns > COLUMNS { return Err("1 to 1000 rows of 1 to 64 columns"); }
        self.step(|editor| {
            editor.erase_selected()?;
            let nth = editor.selected.cursor.paragraph;
            let here = editor.here().clone();
            if here.kind == Kind::Matter { return Err("This is kept as the file has it"); }
            let table = editor.document.number();
            let mut by = Vec::new();
            for row in 0..rows as u32 { for column in 0..columns as u16 {
                let mut within = here.within.clone();
                within.push(Frame::Cell(Cell { table, row, column, down: 1, across: 1, head: head && row == 0, align: Align::Own, face: 0, spread: 0, walls: 0 }));
                by.push(Paragraph { within, ..Paragraph::default() });
            } }
            // Where changes are recorded, what was here stays.
            let empty = here.text().is_empty() && here.kind == Kind::Body && !here.page.on() && !editor.document.recording;
            // Somewhere to go on after it.
            if editor.document.paragraphs.get(nth + 1).is_none_or(|next| shared(&next.within, &here.within) < here.within.len() || matches!(next.within.get(here.within.len()), Some(Frame::Cell(_)))) { by.push(Paragraph { within: here.within.clone(), ..Paragraph::default() }); }
            let mine = editor.mine();
            for paragraph in &mut by { paragraph.end = mine; }
            let first = if empty { nth } else { nth + 1 };
            // The end that was here is that of the last one now.
            if let Some(last) = by.last_mut().filter(|last| mine != 0 && last.within.len() == here.within.len() && here.kind != Kind::Rule && !here.raw() && !fixed(&here)) {
                last.end = here.end;
                by.insert(0, Paragraph { end: mine, ..here });
                editor.lay(nth..nth + 1, by);
            } else { editor.lay(first..nth + 1, by); }
            editor.put_cursor(first, 0);
            Ok(())
        })
    }

    pub fn change_table(&mut self, what: Cells) -> Done {
        let Some((mut table, here)) = self.apart() else { return Err("The cursor is in no table") };
        let (rows, columns) = self.chosen(&table, here);
        let ((height, width), mut heads, range) = (table.size(), table.heads(), table.range.clone());
        let mut to = (here.row, here.column);
        let mut spread = self.document.spread(here.spread).cloned().unwrap_or_default();
        if spread.columns.len() != usize::from(width) { spread.columns.clear(); }
        let most = if table.around.iter().any(|frame| matches!(frame, Frame::Cell(_))) { 0 } else { (crate::sheets::at(&self.document, table.range.start).text() * 254.0) as u32 };
        // Rows are recorded; columns and joined cells have no change that would say it.
        let mine = if matches!(what, Cells::Above | Cells::Below) { self.mine() } else { 0 };
        if self.document.recording && matches!(what, Cells::RowsOut | Cells::Out) {
            let of = |p: &Paragraph| what == Cells::Out || matches!(p.within.get(table.depth), Some(Frame::Cell(cell)) if rows.contains(&cell.row));
            let own: Vec<usize> = range.clone().filter(|&nth| of(&self.document.paragraphs[nth])).collect();
            if let (Some(&first), Some(&last)) = (own.first(), own.last()) { if self.step_of_rows(first..last + 1) { return Ok(()); } }
        }
        match what {
            Cells::Above | Cells::Below => {
                let row = if what == Cells::Above { rows.start } else { rows.end };
                // They look as the row beside them; one after the head as the next.
                let beside = if what == Cells::Below && row == heads && row < height { row } else if what == Cells::Below { row - 1 } else { row };
                let looks = self.copied(&mut table, true, beside, row, heads);
                let mut covered = BTreeSet::new();
                for (cell, _) in &mut table.cells {
                    if cell.row >= row { cell.row += 1; } else if cell.row + u32::from(cell.down) > row { cell.down = cell.down.saturating_add(1); covered.extend(cell.column..cell.column + cell.across); }
                }
                for column in (0..width).filter(|column| !covered.contains(column)) { let mut new = table.new(row, column, table.align(column), looks.get(&u32::from(column)).copied().unwrap_or(0)); for paragraph in &mut new.1 { paragraph.end = mine; } table.cells.push(new); }
                to = (row, here.column);
                // A row before the head is one of the head as well, or the head would have changed.
                if mine != 0 && row < heads { heads += 1; }
            }
            Cells::Before | Cells::After => {
                if usize::from(width) >= 256 { return Err("A table has 256 columns at most"); }
                let column = if what == Cells::Before { columns.start } else { columns.end };
                let looks = self.copied(&mut table, false, u32::from(if what == Cells::Before { column } else { column - 1 }), column.into(), 0);
                let mut covered = BTreeSet::new();
                for (cell, _) in &mut table.cells {
                    if cell.column >= column { cell.column += 1; } else if cell.column + cell.across > column { cell.across += 1; covered.extend(cell.row..cell.row + u32::from(cell.down)); }
                }
                for row in (0..height).filter(|row| !covered.contains(row)) { let new = table.new(row, column, Align::Own, looks.get(&row).copied().unwrap_or(0)); table.cells.push(new); }
                spread.with(usize::from(column), usize::from(if what == Cells::Before { column } else { column - 1 }), most);
                to = (here.row, column);
            }
            Cells::RowsOut => {
                if rows == (0..height) { return self.change_table(Cells::Out); }
                self.edged(&mut table, &rows, &(0..width), (height, width));
                for row in rows.clone().rev() {
                    table.cells.retain(|(cell, _)| cell.row != row || cell.down > 1);
                    for (cell, _) in &mut table.cells { if cell.row > row { cell.row -= 1; } else if cell.row + u32::from(cell.down) > row { cell.down -= 1; } }
                }
                heads = heads.min(height - rows.len() as u32);
                to = (rows.start.min(height - rows.len() as u32 - 1), here.column);
            }
            Cells::ColumnsOut => {
                if columns == (0..width) { return self.change_table(Cells::Out); }
                self.edged(&mut table, &(0..height), &columns, (height, width));
                for column in columns.clone().rev() {
                    table.cells.retain(|(cell, _)| cell.column != column || cell.across > 1);
                    for (cell, _) in &mut table.cells { if cell.column > column { cell.column -= 1; } else if cell.column + cell.across > column { cell.across -= 1; } }
                }
                if !spread.columns.is_empty() { spread.columns.drain(usize::from(columns.start)..usize::from(columns.end)); }
                to = (here.row, columns.start.min(width - columns.len() as u16 - 1));
            }
            Cells::Out => {
                let around = table.around.clone();
                return self.step(|editor| {
                    // Its container, if it stood alone there, keeps an empty paragraph.
                    let alone = editor.document.paragraphs.len() == range.len() || (!around.is_empty() && span(&editor.document.paragraphs, range.start, around.len() - 1) == range);
                    let page = editor.document.paragraphs[range.start].page.clone();
                    let by = if alone { alloc::vec![Paragraph { within: around, ..Paragraph::default() }] } else { Vec::new() };
                    editor.put(range.clone(), by);
                    editor.begins(range.start, page);
                    let at = range.start.min(editor.document.paragraphs.len() - 1);
                    editor.put_cursor(at, 0);
                    Ok(())
                });
            }
            Cells::Join => {
                if table.cells.iter().filter(|(cell, _)| rows.contains(&cell.row) && columns.contains(&cell.column)).count() < 2 { return Err("Select from one cell into another one first"); }
                if rows.len() > usize::from(u16::MAX) { return Err("These are too many rows for one cell"); }
                // The one has the lines that ran around all.
                let sides = [(rows.start, columns.start), (rows.start, columns.end - 1), (rows.end - 1, columns.start)].map(|(row, column)| self.document.walls(table.at(row, column).map_or(0, |cell| cell.walls)).lines);
                let mut whole: Option<(Cell, Vec<Paragraph>)> = None;
                table.cells.sort_by_key(|(cell, _)| (cell.row, cell.column));
                table.cells.retain_mut(|(cell, paragraphs)| {
                    if !rows.contains(&cell.row) || !columns.contains(&cell.column) { return true; }
                    let filled = |p: &Paragraph| !p.text().is_empty() || p.kind != Kind::Body || !p.within.is_empty();
                    let words: Vec<Paragraph> = paragraphs.drain(..).filter(|p| filled(p)).collect();
                    match &mut whole { None => whole = Some((*cell, words)), Some((_, all)) => all.extend(words) }
                    false
                });
                if let Some((mut cell, mut words)) = whole {
                    let was = self.document.walls(cell.walls);
                    cell.walls = Known::default().id(&mut self.document, Walls { lines: [sides[0][ABOVE], sides[1][RIGHT], sides[2][BELOW], sides[0][LEFT]], ..was });
                    if words.is_empty() { words.push(Paragraph::default()); }
                    table.cells.push((Cell { row: rows.start, column: columns.start, down: rows.len() as u16, across: columns.len() as u16, ..cell }, words));
                }
                to = (rows.start, columns.start);
            }
            Cells::Part => {
                if here.down == 1 && here.across == 1 { return Err("This is one cell"); }
                for (cell, _) in &mut table.cells { if (cell.row, cell.column) == (here.row, here.column) { (cell.down, cell.across) = (1, 1); } }
                for row in here.row..here.row + u32::from(here.down) { for column in here.column..here.column + here.across { if (row, column) != (here.row, here.column) { let new = table.new(row, column, here.align, here.walls); table.cells.push(new); } } }
            }
            Cells::Head => heads = if heads > 0 { 0 } else { 1 },
        }
        if matches!(what, Cells::Before | Cells::After | Cells::ColumnsOut) { let id = self.document.spreads(spread); for (cell, _) in &mut table.cells { cell.spread = id; } }
        self.built(table, heads, to, mine != 0)
    }

    // A row (`flat`) or a column comes at the edge `at` beside one that it is to look as, and those get between them what runs
    // on the other side of that one; beyond the new one the line stays that was there. `heads`: the rows of the table's head,
    // whose edge is no line between two alike. The looks of the new cells, by the place along it.
    fn copied(&mut self, table: &mut Table, flat: bool, own: u32, at: u32, heads: u32) -> BTreeMap<u32, Id> {
        let (rows, columns) = table.size();
        let inner = |edge: u32| edge > 0 && edge < if flat { rows } else { u32::from(columns) } && !(flat && edge == heads);
        let to = match (flat, at > own) { (true, true) => BELOW, (true, false) => ABOVE, (false, true) => RIGHT, _ => LEFT };
        let (mut known, mut looks) = (Known::default(), BTreeMap::new());
        for (cell, _) in &mut table.cells {
            let (from, end, along) = if flat { (cell.row, cell.row + u32::from(cell.down), u32::from(cell.column)..u32::from(cell.column + cell.across)) } else { (u32::from(cell.column), u32::from(cell.column + cell.across), cell.row..cell.row + u32::from(cell.down)) };
            if !(from..end).contains(&own) { continue; }
            let mut walls = self.document.walls(cell.walls);
            let (beyond, other, edge) = (walls.lines[to], walls.lines[over(to)], if at > own { from } else { end });
            let line = if inner(edge) { other } else if inner(at) || other == beyond { beyond } else if other.heavier(beyond) == other { beyond } else { other };
            let new = known.id(&mut self.document, Walls { lines: core::array::from_fn(|side| if side == to { beyond } else if side == over(to) { line } else { walls.lines[side] }), ..walls });
            looks.extend(along.map(|place| (place, new)));
            if at == if at > own { end } else { from } { walls.lines[to] = line; cell.walls = known.id(&mut self.document, walls); }
        }
        looks
    }
    // Rows or columns go, and those that come to the table's edge by that get the line that ran there.
    fn edged(&mut self, table: &mut Table, rows: &Range<u32>, columns: &Range<u16>, (height, width): (u32, u16)) {
        if table.cells.iter().all(|(cell, _)| cell.walls == 0) { return; }
        let mut known = Known::default();
        for side in [ABOVE, RIGHT, BELOW, LEFT] {
            // Whether what goes takes this edge, and which row or column comes there.
            let (goes, next) = match side { ABOVE => (rows.start == 0 && rows.end < height, rows.end), BELOW => (rows.end == height && rows.start > 0, rows.start.wrapping_sub(1)), LEFT => (columns.start == 0 && columns.end < width, u32::from(columns.end)), _ => (columns.end == width && columns.start > 0, u32::from(columns.start).wrapping_sub(1)) };
            if !goes { continue; }
            let flat = matches!(side, ABOVE | BELOW);
            let edge = match side { ABOVE | LEFT => 0, BELOW => height - 1, _ => u32::from(width) - 1 };
            let was = if flat { table.looks(Some(edge), None) } else { table.looks(None, Some(edge as u16)) };
            for (cell, _) in &mut table.cells {
                let (from, to, along) = if flat { (cell.row, cell.row + u32::from(cell.down), u32::from(cell.column)) } else { (u32::from(cell.column), u32::from(cell.column + cell.across), cell.row) };
                if !(from..to).contains(&next) { continue; }
                let mut walls = self.document.walls(cell.walls);
                walls.lines[side] = self.document.walls(was.get(&along).copied().unwrap_or(0)).lines[side];
                cell.walls = known.id(&mut self.document, walls);
            }
        }
    }

    // The table with its cells as they are now; the cursor goes into the one at a row and a column. `told`: its changes say it.
    fn built(&mut self, table: Table, heads: u32, to: (u32, u16), told: bool) -> Done {
        let (range, depth) = (table.range.clone(), table.depth);
        let mut by = table.whole(heads);
        walls::agree(&mut self.document, &mut by, depth);
        let into = |cell: &Cell| (cell.row..cell.row + u32::from(cell.down)).contains(&to.0) && (cell.column..cell.column + cell.across).contains(&to.1);
        let at = by.iter().position(|p| matches!(p.within.get(depth), Some(Frame::Cell(cell)) if into(cell))).unwrap_or(0);
        self.step(|editor| { if told { editor.lay(range.clone(), by) } else { editor.put(range.clone(), by) } editor.put_cursor(range.start + at, 0); Ok(()) })
    }

    /// How the words of the selected columns stand.
    pub fn align_columns(&mut self, align: Align) -> Done {
        let Some((mut table, here)) = self.apart() else { return Err("The cursor is in no table") };
        let ((_, columns), heads, selected) = (self.chosen(&table, here), table.heads(), self.selected);
        for (cell, _) in &mut table.cells { if columns.contains(&cell.column) { cell.align = align; } }
        let (range, by) = (table.range.clone(), table.whole(heads));
        self.step(|editor| { editor.put(range, by); editor.selected = selected; Ok(()) })
    }

    /// To the next cell of the table, or the one before; after the last one comes a new row. False: this is no table.
    pub fn next_cell(&mut self, back: bool) -> bool {
        let nth = self.selected.cursor.paragraph;
        let Some((depth, _)) = self.cell(nth) else { return false };
        let (range, here) = (self.table(nth, depth), span(&self.document.paragraphs, nth, depth));
        if back { if here.start > range.start { let to = span(&self.document.paragraphs, here.start - 1, depth).start; self.go(Place { paragraph: to, at: 0 }, false); } return true; }
        if here.end == range.end { self.go(Place { paragraph: here.start, at: 0 }, false); let _ = self.change_table(Cells::Below); let first = self.selected.cursor.paragraph; if let Some((depth, _)) = self.cell(first) { let table = self.table(first, depth); let row = self.cell(first).map(|(_, cell)| cell.row); let to = table.clone().find(|&at| matches!(self.document.paragraphs[at].within.get(depth), Some(Frame::Cell(cell)) if Some(cell.row) == row)).unwrap_or(first); self.put_cursor(to, 0); } return true; }
        self.go(Place { paragraph: here.end, at: 0 }, false);
        true
    }
}
