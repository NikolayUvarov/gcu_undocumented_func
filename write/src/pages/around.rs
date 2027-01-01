//! Lines around paragraphs and the grounds behind them (000-APP-0380). Neighbours whose lines and edges are the same stand in one
//! frame; it is closed at the end of a page and begins again on the next one, as in Word and LibreOffice. No system calls: tested on
//! the host by tests/write_pdf_host.rs.
use super::flow::{Piece, What};
use super::*;
use crate::walls::{Drawn, Stroke, Walls, ABOVE, BELOW, LEFT, RIGHT};
use alloc::{collections::BTreeMap, vec::Vec};

/// What a piece stands in: from where on and how wide, without the lines and their room; the lines, how far each is from the words, and
/// what is behind this piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Round { pub x: i32, pub wide: i32, lines: [Stroke; 4], room: [i32; 4], pub ground: Option<u32> }

impl Round {
    pub fn new(walls: &Walls, x: i32, wide: i32) -> Self {
        let (lines, ground) = (walls.lines, walls.behind(false).map(|[r, g, b]| u32::from_be_bytes([0, r, g, b])));
        // Room is that of a line: without one the ground ends where the words do.
        Self { x, wide, lines, room: core::array::from_fn(|side| if lines[side].thick > 0 { long(walls.room[side].into()) } else { 0 }), ground }
    }
    /// Whether another one goes on with this: what is behind it does not matter.
    pub fn same(&self, other: &Round) -> bool { self.between(other) == other.between(self) }
    /// The same between this one and another that goes on with it: with nothing behind it where their grounds differ.
    pub fn between(&self, other: &Round) -> Self { Self { ground: self.ground.filter(|_| self.ground == other.ground), ..*self } }
    fn thick(&self, side: usize) -> i32 { thick(&self.lines[side]) }
    fn deep(&self, side: usize) -> i32 { self.room[side] + self.thick(side) }
    /// How high the line and its room are, above the words and below them.
    pub fn above(&self) -> i32 { self.deep(ABOVE) }
    pub fn below(&self) -> i32 { self.deep(BELOW) }
}

/// What is to be drawn of the frames that some pieces stand in: the grounds, and the lines over them.
#[derive(Default)]
pub struct Rounds { pub grounds: Vec<([i32; 4], u32)>, pub lines: Vec<([i32; 4], Stroke)> }

impl Rounds {
    /// Of pieces with where each begins: how far from the left, and how far down.
    pub fn of<'p>(pieces: impl Iterator<Item = ([i32; 2], &'p Piece)>) -> Self {
        let mut all = Self::default();
        let mut last: Option<Run> = None;
        for ([x, y], piece) in pieces {
            // In the next column another one begins.
            if last.as_ref().is_some_and(|run| y < run.end) { if let Some(run) = last.take() { all.add(run); } }
            let Some(round) = piece.round.as_deref().map(|round| Round { x: round.x + x, ..*round }) else { if let Some(run) = last.take() { all.add(run); } continue };
            let edge = |opens: bool| matches!(piece.what, What::Edge(own) if own == opens);
            let end = y + piece.high;
            match &mut last {
                Some(run) if run.round.same(&round) && !edge(true) => {
                    (run.end, run.closed) = (end, edge(false));
                    match run.grounds.last_mut() { Some((_, to, ground)) if *ground == round.ground => *to = end, _ => run.grounds.push((y, end, round.ground)) }
                }
                _ => { if let Some(run) = last.replace(Run { round, y, end, opened: edge(true), closed: edge(false), grounds: Vec::from([(y, end, round.ground)]) }) { all.add(run); } }
            }
        }
        if let Some(run) = last { all.add(run); }
        all
    }

    // A frame that is parted here has its lines nevertheless, beyond what stands in it.
    fn add(&mut self, Run { round, y, end, opened, closed, grounds }: Run) {
        let (has, half) = (|side: usize| round.lines[side].thick > 0, |side: usize| round.thick(side) / 2);
        let top = if opened { y } else { y - round.above() } + half(ABOVE);
        let bottom = if closed { end } else { end + round.below() } - half(BELOW);
        let (left, right) = (round.x - round.room[LEFT] - half(LEFT), round.x + round.wide + round.room[RIGHT] + half(RIGHT));
        let count = grounds.len();
        for (nth, (from, to, ground)) in grounds.into_iter().enumerate() {
            let (from, to) = (if nth == 0 { top } else { from }, if nth + 1 == count { bottom } else { to });
            if let Some(ground) = ground { self.grounds.push(([left, from, right - left, to - from], ground)); }
        }
        for (side, at) in [(ABOVE, [left, top, right, top]), (BELOW, [left, bottom, right, bottom]), (LEFT, [left, top, left, bottom]), (RIGHT, [right, top, right, bottom])] { if has(side) { self.lines.push((at, round.lines[side])); } }
    }
}

/// How thick a line is with all it consists of.
pub fn thick(line: &Stroke) -> i32 { line.whole() as i32 * POINT / 8 }

/// How much longer each of a double line's two is than said, the upper or left one first, at its beginning and at its end.
pub type Reach = [[i32; 2]; 2];
/// Lines that may meet, each from where to where and how it is. Where double ones meet at their ends, the outer of the two goes on up
/// to the outer one of the other line, and the inner one ends at the inner one.
pub fn joined(lines: Vec<([i32; 4], Stroke)>) -> impl Iterator<Item = ([i32; 4], Stroke, Reach)> {
    // By where they run: from where to where, and how far apart their two are from the middle.
    let mut ways: [BTreeMap<i32, Vec<(i32, i32, i32)>>; 2] = Default::default();
    for ([x0, y0, x1, y1], line) in lines.iter().filter(|(_, line)| line.drawn == Drawn::Double) {
        let (way, at, from, to) = if y0 == y1 { (0, *y0, *x0, *x1) } else { (1, *x0, *y0, *y1) };
        ways[way].entry(at).or_default().push((from, to, i32::from(line.thick) * POINT / 8));
    }
    lines.into_iter().map(move |([x0, y0, x1, y1], line)| {
        let across = y0 == y1;
        let (at, ends) = if across { (y0, [x0, x1]) } else { (x0, [y0, y1]) };
        let reach = |second: bool, last: bool| {
            // Those that meet it at this end: whether one goes on at the side where this one of the two is, and at the other side.
            let met = ways[usize::from(across)].get(&ends[usize::from(last)]).into_iter().flatten().filter(|(from, to, _)| (*from..=*to).contains(&at));
            let [same, other] = met.fold([0; 2], |[same, other], &(from, to, thick)| { let (up, down) = (from < at, to > at); if second { [same.max(if down { thick } else { 0 }), other.max(if up { thick } else { 0 })] } else { [same.max(if up { thick } else { 0 }), other.max(if down { thick } else { 0 })] } });
            if same > 0 { -same } else { other }
        };
        let ends = if line.drawn == Drawn::Double { [false, true].map(|second| [false, true].map(|last| reach(second, last))) } else { Reach::default() };
        ([x0, y0, x1, y1], line, ends)
    })
}

struct Run { round: Round, y: i32, end: i32, /** Its first piece is the line above. */ opened: bool, /** Its last one is that below. */ closed: bool, grounds: Vec<(i32, i32, Option<u32>)> }
