//! How the cells of a table look (000-APP-0378): the lines at their sides, the ground behind them, how high their rows are,
//! where their words stand, and the room around those. A line between two cells is said by both of them alike.
use crate::attributes::{colour, tenths};
use crate::doc::*;
use crate::paper::millimetres;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::ops::Range;

/// The sides of a cell, by their numbers in all that is said of four.
pub const ABOVE: usize = 0;
pub const RIGHT: usize = 1;
pub const BELOW: usize = 2;
pub const LEFT: usize = 3;
pub const fn over(side: usize) -> usize { (side + 2) % 4 }

/// How a line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Drawn { #[default] Solid, Dotted, Dashed, Double }
const DRAWN: [(Drawn, &str); 4] = [(Drawn::Solid, "solid"), (Drawn::Dotted, "dotted"), (Drawn::Dashed, "dashed"), (Drawn::Double, "double")];

/// A line: how thick it is in eighths of a point, 0: there is none, and of a double one each of the two; and its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stroke { pub thick: u8, pub drawn: Drawn, pub ink: [u8; 3] }
pub const USUAL: Stroke = Stroke { thick: 4, drawn: Drawn::Solid, ink: [0x80; 3] };
pub const NONE: Stroke = Stroke { thick: 0, drawn: Drawn::Solid, ink: [0; 3] };
/// The thickest one: 12 points.
pub const THICKEST: u8 = 96;
impl Stroke {
    pub fn sound(self) -> Stroke { if self.thick == 0 { NONE } else { Stroke { thick: self.thick.min(THICKEST), ..self } } }
    /// How thick it is with all it consists of, in eighths of a point.
    pub fn whole(&self) -> u32 { u32::from(self.thick) * if self.drawn == Drawn::Double { 3 } else { 1 } }
    /// Which of two is seen where both are said: the heavier one, and of two as heavy the darker.
    pub fn weight(&self) -> (u32, u32) {
        let [r, g, b] = self.ink.map(u32::from);
        (self.whole(), 255_000 - (r * 299 + g * 587 + b * 114))
    }
    pub fn heavier(self, other: Stroke) -> Stroke { if (other.weight(), other) > (self.weight(), self) { other } else { self } }
}

/// What is behind a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ground { /** Shade in the table's head, and nothing elsewhere. */ #[default] Own, Bare, Ink([u8; 3]) }
/// Where a cell's words stand that is higher than they need.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stand { #[default] Top, Middle, Bottom }
/// How high a cell's row is, in tenths of a millimetre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum High { /** As its words need. */ #[default] Own, Least(u16), /** So high, unless words would not be seen. */ Exact(u16) }
pub const HIGH: core::ops::RangeInclusive<u16> = 1..=5600;
/// The room around a cell's words, in tenths of a millimetre: 3 points above and below, 108 twips beside them.
pub const ROOM: [u16; 4] = [11, 19, 11, 19];
pub const WIDEST: u16 = 500;

/// How a cell looks. `lines`: above, at the right, below and at the left; so its `room`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Walls { pub lines: [Stroke; 4], pub ground: Ground, pub stand: Stand, pub high: High, pub room: [u16; 4] }
impl Default for Walls { fn default() -> Walls { Walls { lines: [USUAL; 4], ground: Ground::Own, stand: Stand::Top, high: High::Own, room: ROOM } } }
/// How a paragraph looks that says nothing: `lines` and `ground` are what may be otherwise, and the room is what lines of its own would
/// have, 1 point above and below and 4 points beside the words.
pub const PLAIN: Walls = Walls { lines: [NONE; 4], ground: Ground::Bare, stand: Stand::Top, high: High::Own, room: [4, 14, 4, 14] };
/// Whether a paragraph may have lines and a ground of its own: code has a shade, and what is kept is not shown.
pub fn takes(paragraph: &Paragraph) -> bool { matches!(paragraph.kind, Kind::Body | Kind::Title | Kind::Heading(_) | Kind::Caption) }
impl Walls {
    /// What of it is of a paragraph: room says nothing where there is no line.
    pub fn around(self) -> Walls {
        let own = self.sound();
        Walls { stand: PLAIN.stand, high: PLAIN.high, ground: if own.ground == Ground::Own { Ground::Bare } else { own.ground }, room: core::array::from_fn(|side| if own.lines[side].thick > 0 { own.room[side] } else { PLAIN.room[side] }), ..own }
    }
    pub fn sound(self) -> Walls {
        let high = match self.high { High::Least(n) if n > 0 => High::Least(n.min(*HIGH.end())), High::Exact(n) if n > 0 => High::Exact(n.min(*HIGH.end())), _ => High::Own };
        Walls { lines: self.lines.map(Stroke::sound), high, room: self.room.map(|room| room.min(WIDEST)), ..self }
    }
    /// The colour behind it; `head`: it is of the table's head.
    pub fn behind(&self, head: bool) -> Option<[u8; 3]> { match self.ground { Ground::Own if head => Some(SHADED), Ground::Ink(ink) => Some(ink), _ => None } }
    /// The ground that has this colour behind such a cell.
    pub fn grounded(ink: Option<[u8; 3]>, head: bool) -> Ground { match ink { None if head => Ground::Bare, None => Ground::Own, Some(SHADED) if head => Ground::Own, Some(ink) => Ground::Ink(ink) } }
}
const SHADED: [u8; 3] = [0xF2; 3];
/// Words that say no colour are white on such a ground: they are seen better so than black.
pub fn dark([r, g, b]: [u8; 3]) -> bool { u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 < 117_000 }

/// What something says of how a cell looks: the rest is as it is otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Told { pub lines: [Option<Stroke>; 4], pub ground: Option<Ground>, pub stand: Option<Stand>, pub high: Option<High>, pub room: [Option<u16>; 4] }
impl Told {
    pub fn on(&self, base: &Walls) -> Walls {
        Walls { lines: core::array::from_fn(|side| self.lines[side].unwrap_or(base.lines[side])), ground: self.ground.unwrap_or(base.ground), stand: self.stand.unwrap_or(base.stand), high: self.high.unwrap_or(base.high), room: core::array::from_fn(|side| self.room[side].unwrap_or(base.room[side])) }.sound()
    }
    /// What is to be said of one that looks so where cells look as the other.
    pub fn between(base: &Walls, own: &Walls) -> Told {
        fn new<T: PartialEq + Copy>(base: &T, own: &T) -> Option<T> { (base != own).then_some(*own) }
        Told { lines: core::array::from_fn(|side| new(&base.lines[side], &own.lines[side])), ground: new(&base.ground, &own.ground), stand: new(&base.stand, &own.stand), high: new(&base.high, &own.high), room: if base.room == own.room { [None; 4] } else { own.room.map(Some) } }
    }
    /// Takes a word of braces, if it is one of these.
    pub fn takes(&mut self, name: &str, value: &str) -> Option<()> {
        let long = |text: &str, range: core::ops::RangeInclusive<u16>| tenths(text).and_then(|n| u16::try_from(n).ok()).filter(|n| range.contains(n));
        match name {
            "lines" => { let all = stroke(value)?; self.lines = [Some(all); 4]; }
            "line-above" => self.lines[ABOVE] = Some(stroke(value)?),
            "line-right" => self.lines[RIGHT] = Some(stroke(value)?),
            "line-below" => self.lines[BELOW] = Some(stroke(value)?),
            "line-left" => self.lines[LEFT] = Some(stroke(value)?),
            "background" => self.ground = Some(match value { "none" => Ground::Bare, "head" => Ground::Own, ink => Ground::Ink(colour(ink)?) }),
            "stands" => self.stand = Some(STANDS.iter().find(|(_, name)| *name == value)?.0),
            "height" => self.high = Some(match value { "own" => High::Own, _ => match value.strip_prefix("exactly-") { Some(value) => High::Exact(long(value.strip_suffix("mm")?, HIGH)?), None => High::Least(long(value.strip_suffix("mm")?, HIGH)?) } }),
            "room" => { let all: Vec<u16> = value.strip_suffix("mm")?.split(',').map(|one| long(one, 0..=WIDEST)).collect::<Option<_>>()?; self.room = <[u16; 4]>::try_from(all).ok()?.map(Some); }
            _ => return None,
        }
        Some(())
    }
    /// The words that say it.
    pub fn words(&self, out: &mut Vec<String>) {
        if self.lines[0].is_some() && self.lines.iter().all(|line| *line == self.lines[0]) { out.push(format!("lines={}", named(self.lines[0].unwrap_or(USUAL)))); } else {
            for (line, name) in self.lines.iter().zip(["above", "right", "below", "left"]) { if let Some(line) = line { out.push(format!("line-{name}={}", named(*line))); } }
        }
        match self.ground { None => {} Some(Ground::Own) => out.push("background=head".into()), Some(Ground::Bare) => out.push("background=none".into()), Some(Ground::Ink([r, g, b])) => out.push(format!("background=#{r:02x}{g:02x}{b:02x}")) }
        if let Some(stand) = self.stand { out.push(format!("stands={}", STANDS[stand as usize].1)); }
        match self.high { None => {} Some(High::Own) => out.push("height=own".into()), Some(High::Least(n)) => out.push(format!("height={}mm", millimetres(n))), Some(High::Exact(n)) => out.push(format!("height=exactly-{}mm", millimetres(n))) }
        if self.room.iter().any(Option::is_some) { out.push(format!("room={}mm", self.room.iter().map(|room| millimetres(room.unwrap_or(0))).collect::<Vec<_>>().join(","))); }
    }
}
const STANDS: [(Stand, &str); 3] = [(Stand::Top, "top"), (Stand::Middle, "middle"), (Stand::Bottom, "bottom")];

/// Points as a number of eighths has them: `0.5`, `1.125`.
pub fn points(eighths: u8) -> String { let text = format!("{}.{:03}", eighths / 8, u32::from(eighths % 8) * 125); text.trim_end_matches('0').trim_end_matches('.').into() }
/// The eighths of a point that such a number is nearest to; a line that is there has one at the least.
pub fn eighths(text: &str) -> Option<u8> {
    let own: f32 = text.trim().parse().ok().filter(|own: &f32| own.is_finite() && *own >= 0.0)?;
    Some(if own == 0.0 { 0 } else { ((own * 8.0 + 0.5).min(255.0) as u8).clamp(1, THICKEST) })
}
fn named(line: Stroke) -> String {
    if line.thick == 0 { return "none".into(); }
    let [r, g, b] = line.ink;
    format!("{}pt{}{},#{r:02x}{g:02x}{b:02x}", points(line.thick), if line.drawn == Drawn::Solid { "" } else { "," }, if line.drawn == Drawn::Solid { "" } else { DRAWN[line.drawn as usize].1 })
}
fn stroke(value: &str) -> Option<Stroke> {
    if value == "none" { return Some(NONE); }
    let (thick, more) = value.split_once(',').unwrap_or((value, ""));
    let mut line = Stroke { thick: eighths(thick.strip_suffix("pt")?).filter(|thick| *thick > 0)?, drawn: Drawn::Solid, ink: [0; 3] };
    for word in more.split(',').filter(|_| !more.is_empty()) { if let Some(ink) = colour(word) { line.ink = ink; } else { line.drawn = DRAWN.iter().find(|(_, name)| *name == word)?.0; } }
    Some(line)
}

/// The numbers that the looks of cells have in a document, each kept once.
#[derive(Default)]
pub struct Known(BTreeMap<Walls, Id>);
impl Known {
    pub fn id(&mut self, document: &mut Document, walls: Walls) -> Id {
        let walls = walls.sound();
        if walls == Walls::default() { return 0; }
        *self.0.entry(walls).or_insert_with(|| document.thing(Thing::Walls(walls)))
    }
    /// The same of what is around a paragraph.
    pub fn boxed(&mut self, document: &mut Document, walls: Walls) -> Id {
        let walls = walls.around();
        if walls == PLAIN { return 0; }
        *self.0.entry(walls).or_insert_with(|| document.thing(Thing::Walls(walls)))
    }
}

/// The places of a table by the cells that take them: what stands beside one is found by them.
struct Places { across: usize, of: Vec<u32> }
const FREE: u32 = u32::MAX;
impl Places {
    fn new(cells: &[Cell]) -> Places {
        let (rows, across) = cells.iter().fold((0, 0), |(rows, columns), cell| (rows.max(cell.row as usize + usize::from(cell.down)), columns.max(usize::from(cell.column) + usize::from(cell.across))));
        let mut of = alloc::vec![FREE; rows.saturating_mul(across)];
        for (nth, cell) in cells.iter().enumerate() { for row in 0..usize::from(cell.down) { let from = (cell.row as usize + row) * across + usize::from(cell.column); of[from..from + usize::from(cell.across)].fill(nth as u32); } }
        Places { across, of }
    }
    fn at(&self, row: usize, column: usize) -> Option<usize> { if column >= self.across { return None; } self.of.get(row * self.across + column).filter(|&&nth| nth != FREE).map(|&nth| nth as usize) }
    /// The cell that begins and ends at a side of another where that does; none if several stand there.
    fn beside(&self, cells: &[Cell], nth: usize, side: usize) -> Option<usize> {
        let own = &cells[nth];
        let (row, column) = (own.row as usize, usize::from(own.column));
        let other = match side { RIGHT => self.at(row, column + usize::from(own.across)), _ => self.at(row + usize::from(own.down), column) }?;
        let its = &cells[other];
        match side { RIGHT => (own.row, own.down) == (its.row, its.down), _ => (own.column, own.across) == (its.column, its.across) }.then_some(other)
    }
}

/// The most places of a table whose lines are looked at one by one.
pub const PLACES: usize = 2_000_000;
/// How many places a table has as far as its cells reach.
pub fn places(cells: &[Cell]) -> usize {
    let (rows, columns) = cells.iter().fold((0, 0), |(rows, columns), cell| (rows.max(cell.row as usize + usize::from(cell.down.max(1))), columns.max(usize::from(cell.column) + usize::from(cell.across.max(1)))));
    rows.saturating_mul(columns)
}

/// Makes two cells say the same of the line between them, where nothing else stands beside it: what is said of a cell itself
/// goes before what it has of its table (`rank`: the higher, the nearer to it), and else the heavier line. A row is as high as
/// its first cell says.
pub fn agreed(cells: &[Cell], walls: &mut [Walls], rank: &dyn Fn(usize, usize) -> u8) {
    if places(cells) > PLACES { return; }
    let places = Places::new(cells);
    for nth in 0..cells.len() {
        for side in [RIGHT, BELOW] {
            let Some(other) = places.beside(cells, nth, side) else { continue };
            let (a, b) = (walls[nth].lines[side], walls[other].lines[over(side)]);
            if a == b { continue; }
            let line = match rank(nth, side).cmp(&rank(other, over(side))) { Ordering::Greater => a, Ordering::Less => b, Ordering::Equal => a.heavier(b) };
            (walls[nth].lines[side], walls[other].lines[over(side)]) = (line, line);
        }
    }
    let mut high: BTreeMap<u32, (u16, High)> = BTreeMap::new();
    for (cell, walls) in cells.iter().zip(walls.iter()) { let first = high.entry(cell.row).or_insert((cell.column, walls.high)); if cell.column < first.0 { *first = (cell.column, walls.high); } }
    for (cell, walls) in cells.iter().zip(walls) { walls.high = high[&cell.row].1; }
}

/// The lines of a table as they are seen, place by place: `flat[r][c]` runs above place `c` of row `r`, and below the last row;
/// `tall[r][c]` at the left of it, and at the right of the last column.
pub struct Ruled { across: usize, rows: usize, flat: Vec<Stroke>, tall: Vec<Stroke> }
impl Ruled {
    pub fn new(cells: &[(Cell, Walls)]) -> Ruled {
        let (rows, across) = cells.iter().fold((0, 0), |(rows, columns), (cell, _)| (rows.max(cell.row as usize + usize::from(cell.down.max(1))), columns.max(usize::from(cell.column) + usize::from(cell.across.max(1)))));
        let mut all = Ruled { across, rows, flat: alloc::vec![NONE; (rows + 1) * across], tall: alloc::vec![NONE; rows * (across + 1)] };
        for (cell, walls) in cells {
            let (top, left) = (cell.row as usize, usize::from(cell.column));
            let (bottom, right) = (top + usize::from(cell.down.max(1)), left + usize::from(cell.across.max(1)));
            for (row, side) in [(top, ABOVE), (bottom, BELOW)] { for own in &mut all.flat[row * across + left..row * across + right] { *own = own.heavier(walls.lines[side]); } }
            for row in top..bottom { for (column, side) in [(left, LEFT), (right, RIGHT)] { let own = &mut all.tall[row * (across + 1) + column]; *own = own.heavier(walls.lines[side]); } }
        }
        all
    }
    /// The lines of some rows, each as long as it is one: first those across, by the edge of a row they run at, then the others,
    /// by the edge of a column.
    pub fn of(&self, rows: Range<usize>) -> Vec<Rule> {
        let mut all: Vec<Rule> = Vec::new();
        for row in rows.start..=rows.end.min(self.rows) {
            let from = all.len();
            for (column, line) in self.flat[row * self.across..(row + 1) * self.across].iter().enumerate() {
                match all[from..].last_mut() { Some(last) if last.to == column && last.line == *line => last.to += 1, _ => all.push(Rule { across: true, at: row - rows.start, from: column, to: column + 1, line: *line }) }
            }
        }
        for column in 0..=self.across {
            let from = all.len();
            for row in rows.start..rows.end.min(self.rows) {
                let line = self.tall[row * (self.across + 1) + column];
                match all[from..].last_mut() { Some(last) if last.to == row - rows.start && last.line == line => last.to += 1, _ => all.push(Rule { across: false, at: column, from: row - rows.start, to: row - rows.start + 1, line }) }
            }
        }
        all
    }
}
/// A line among rows: at which edge of a row, or of a column, and from which edge to which of the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule { pub across: bool, pub at: usize, pub from: usize, pub to: usize, pub line: Stroke }

/// The number that most cells have; of two as many the first.
pub fn most(all: impl Iterator<Item = Id>) -> Id {
    let mut met: BTreeMap<Id, (usize, usize)> = BTreeMap::new();
    for (nth, id) in all.enumerate() { met.entry(id).or_insert((0, usize::MAX - nth)).0 += 1; }
    met.into_iter().max_by_key(|(_, count)| *count).map_or(0, |(id, _)| id)
}

/// The cells of a table with the paragraphs each has, in their order.
pub fn cells(paragraphs: &[Paragraph], range: Range<usize>, depth: usize) -> Vec<(Cell, Range<usize>)> {
    let mut all: Vec<(Cell, Range<usize>)> = Vec::new();
    for at in range {
        let Some(Frame::Cell(cell)) = paragraphs[at].within.get(depth) else { continue };
        match all.last_mut() { Some((last, of)) if (last.table, last.row, last.column) == (cell.table, cell.row, cell.column) => of.end = at + 1, _ => all.push((*cell, at..at + 1)) }
    }
    all
}

/// Gives the cells of all tables among some paragraphs, which are to be of the document, one word on each line between two.
pub fn settled(document: &mut Document, paragraphs: &mut [Paragraph]) {
    let deepest = paragraphs.iter().filter_map(|p| p.within.iter().rposition(|frame| matches!(frame, Frame::Cell(cell) if cell.walls != 0))).max();
    for depth in 0..deepest.map_or(0, |depth| depth + 1) { agree(document, paragraphs, depth); }
}
/// The same of those that stand in so many containers.
pub fn agree(document: &mut Document, paragraphs: &mut [Paragraph], depth: usize) {
    let mut known = Known::default();
    let mut from = 0;
    while from < paragraphs.len() {
        let Some(Frame::Cell(Cell { table, .. })) = paragraphs[from].within.get(depth).copied() else { from += 1; continue };
        let end = from + paragraphs[from..].iter().take_while(|p| matches!(p.within.get(depth), Some(Frame::Cell(cell)) if cell.table == table)).count();
        let all = cells(paragraphs, from..end, depth);
        if all.iter().any(|(cell, _)| cell.walls != 0) {
            // Those that all look so agree if the lines at two sides over against each other are one.
            let alike = all.iter().all(|(cell, _)| cell.walls == all[0].0.walls);
            let first = document.walls(all[0].0.walls);
            let (own, was): (Vec<Cell>, Vec<Walls>) = all.iter().map(|(cell, _)| (*cell, document.walls(cell.walls))).unzip();
            // A ground that a cell has anyway is said in one way.
            let mut now: Vec<Walls> = was.iter().zip(&own).map(|(walls, cell)| Walls { ground: Walls::grounded(walls.behind(cell.head), cell.head), ..*walls }).collect();
            if !alike || first.lines[ABOVE] != first.lines[BELOW] || first.lines[LEFT] != first.lines[RIGHT] { agreed(&own, &mut now, &|_, _| 0); }
            for ((range, was), now) in all.into_iter().map(|(_, range)| range).zip(&was).zip(&now) {
                if was == now { continue; }
                let id = known.id(document, *now);
                for paragraph in &mut paragraphs[range] { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.walls = id; } }
            }
        }
        from = end;
    }
}
