//! Lines around paragraphs and the grounds behind them (000-APP-0380). Neighbours whose lines and edges are the same stand in one
//! frame; it is closed at the end of a page and begins again on the next one, as in Word and LibreOffice. No system calls: tested on
//! the host by tests/write_pdf_host.rs.
use super::flow::{Piece, What};
use super::*;
use crate::walls::{Drawn, Stroke, Walls, ABOVE, BELOW, LEFT, RIGHT};
use alloc::vec::Vec;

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
    fn thick(&self, side: usize) -> i32 { let line = self.lines[side]; i32::from(line.thick) * if line.drawn == Drawn::Double { 3 } else { 1 } * POINT / 8 }
    fn deep(&self, side: usize) -> i32 { self.room[side] + self.thick(side) }
    /// How high the line and its room are, above the words and below them.
    pub fn above(&self) -> i32 { self.deep(ABOVE) }
    pub fn below(&self) -> i32 { self.deep(BELOW) }
}

/// What is to be drawn of the frames that some pieces stand in: the grounds, and the lines over them.
#[derive(Default)]
pub struct Rounds { pub grounds: Vec<([i32; 4], u32)>, pub lines: Vec<([i32; 4], Stroke)> }

impl Rounds {
    pub fn of<'p>(pieces: impl Iterator<Item = (i32, &'p Piece)>) -> Self {
        let mut all = Self::default();
        let mut last: Option<Run> = None;
        for (y, piece) in pieces {
            let Some(round) = piece.round.as_deref() else { if let Some(run) = last.take() { all.add(run); } continue };
            let edge = |opens: bool| matches!(piece.what, What::Edge(own) if own == opens);
            let end = y + piece.high;
            match &mut last {
                Some(run) if run.round.same(round) && !edge(true) => {
                    (run.end, run.closed) = (end, edge(false));
                    match run.grounds.last_mut() { Some((_, to, ground)) if *ground == round.ground => *to = end, _ => run.grounds.push((y, end, round.ground)) }
                }
                _ => { if let Some(run) = last.replace(Run { round: *round, y, end, opened: edge(true), closed: edge(false), grounds: Vec::from([(y, end, round.ground)]) }) { all.add(run); } }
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

struct Run { round: Round, y: i32, end: i32, /** Its first piece is the line above. */ opened: bool, /** Its last one is that below. */ closed: bool, grounds: Vec<(i32, i32, Option<u32>)> }
