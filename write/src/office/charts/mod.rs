//! Charts that a file has beside its text, as outlines and words (000-APP-0413): bars, lines, areas, pies and rings, points, bubbles and
//! webs, with their axes, their legend and their titles. Lengths are points, from the upper left corner of the chart on. No system calls:
//! tested on the host by tests/write_docx_charts.rs.
mod amounts;
mod axes;
mod marks;
mod rings;
mod rows;

pub use amounts::{plain, written};
use crate::figure::{Ink, Line, Tint, POINT};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use mind::outline::Path;

/// More numbers than these a chart has not, in each of its series; nor more series.
pub const MOST: usize = 5_000;
pub const SERIES: usize = 255;

/// How words are written.
#[derive(Clone, Debug, PartialEq)]
pub struct Type { pub size: f64, pub bold: bool, pub slanted: bool, pub ink: Ink, pub font: String }
impl Default for Type { fn default() -> Self { Self { size: 10.0, bold: false, slanted: false, ink: [0; 3], font: String::new() } } }

/// Lines of words, each in parts that look alike.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words { pub lines: Vec<Vec<(String, Type)>> }
/// How wide the signs from the blank to the wave are, in hundredths of how high: those of the letters most charts are drawn in here.
const WIDE: [u8; 95] = [28, 28, 35, 56, 56, 89, 67, 19, 33, 33, 39, 58, 28, 33, 28, 28, 56, 56, 56, 56, 56, 56, 56, 56, 56, 56, 28, 28, 58, 58, 58, 56, 102, 67, 67, 72, 72, 67, 61, 78, 72, 28, 50, 67, 56, 83, 72, 78, 67, 78, 72, 67, 61, 72, 67, 94, 67, 67, 61, 28, 28, 28, 47, 56, 33, 56, 56, 50, 56, 56, 28, 56, 56, 22, 22, 50, 22, 83, 56, 56, 56, 56, 33, 50, 28, 56, 50, 72, 50, 50, 50, 33, 26, 33, 58];
/// About how long a line of words is.
pub fn long(words: &str, how: &Type) -> f64 {
    let all: f64 = words.chars().map(|c| match c { ' '..='~' => f64::from(WIDE[c as usize - 32]), '\u{1100}'..='\u{11FF}' | '\u{2E80}'..='\u{FFEF}' => 100.0, _ => 60.0 }).sum();
    all / 100.0 * how.size * if how.bold { 1.07 } else { 1.0 }
}
/// How high a line of words is, of their size.
pub const HIGH: f64 = 1.2;
impl Words {
    pub fn of(words: &str, how: &Type) -> Self { Self { lines: words.split('\n').map(|line| alloc::vec![(line.into(), how.clone())]).collect() } }
    /// The same in lines that are no longer than that, as far as they have blanks.
    pub fn within(&self, wide: f64) -> Self {
        let mut lines = Vec::new();
        for line in &self.lines {
            let (mut now, mut far): (Vec<(String, Type)>, f64) = (Vec::new(), 0.0);
            for (words, how) in line {
                for word in words.split_inclusive(' ') {
                    let (more, bare) = (long(word, how), long(word.trim_end(), how));
                    if far > 0.0 && far + bare > wide && now.last().is_some_and(|(last, _)| last.ends_with(' ')) { lines.push(core::mem::take(&mut now)); far = 0.0; }
                    far += more;
                    match now.last_mut().filter(|(_, other)| other == how) { Some((last, _)) => last.push_str(word), None => now.push((word.into(), how.clone())) }
                }
            }
            if now.is_empty() { now.extend(line.first().cloned()); }
            lines.push(now);
        }
        Self { lines }
    }
    pub fn is_empty(&self) -> bool { self.lines.iter().flatten().all(|(words, _)| words.trim().is_empty()) }
    pub fn long(&self) -> f64 { self.lines.iter().map(|line| line.iter().map(|(words, how)| long(words, how)).sum()).fold(0.0, f64::max) }
    pub fn high(&self) -> f64 { self.lines.iter().map(|line| line.iter().map(|(_, how)| how.size).fold(0.0, f64::max) * HIGH).sum() }
}

/// What something is filled and drawn around with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look { pub ground: Option<Tint>, pub line: Option<Line> }
impl Look { fn lined(line: Option<Line>) -> Self { Self { ground: None, line } } }

/// What stands at each number of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign { Square, Diamond, Triangle, Cross, Star, Circle, Plus, Dash }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker { pub sign: Sign, pub size: f64, pub look: Look }

/// Where the words of a number stand: of a bar or a slice at its end, outside or inside, in its middle or at its beginning; of a point
/// beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stands { #[default] Usual, Outside, End, Middle, Base, Left, Right, Above, Below }
/// What is said of a number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tells { pub value: bool, pub share: bool, pub place: bool, pub series: bool, /** That of a bubble. */ pub size: bool, pub between: String, pub stands: Stands, pub format: Option<String>, pub how: Type, pub look: Look, /** Words of its own. */ pub words: Option<Words>, /** How far from where it would stand, in parts of the chart. */ pub far: (f64, f64), /** In degrees. */ pub turn: f64, /** What leads to words that are far from their slice. */ pub leads: Option<Line> }
impl Tells { fn any(&self) -> bool { self.value || self.share || self.place || self.series || self.size || self.words.is_some() } }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub name: String,
    pub values: Vec<Option<f64>>,
    /// The places of points, and how large bubbles are.
    pub across: Vec<Option<f64>>,
    pub sizes: Vec<Option<f64>>,
    pub format: String,
    pub look: Look,
    /// What looks otherwise, by its number, and how far a slice is from the middle, in hundredths.
    pub looks: BTreeMap<usize, Look>,
    pub out: f64,
    pub outs: BTreeMap<usize, f64>,
    pub marker: Option<Marker>,
    pub smooth: bool,
    pub tells: Tells,
    /// None: nothing is said of that one.
    pub own: BTreeMap<usize, Option<Tells>>,
}
impl Series {
    pub fn look(&self, nth: usize) -> Look { self.looks.get(&nth).copied().unwrap_or(self.look) }
    fn told(&self, nth: usize) -> Option<&Tells> { match self.own.get(&nth) { Some(own) => own.as_ref(), None => Some(&self.tells) }.filter(|tells| tells.any()) }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sort { /** `lying`: from the left to the right. */ Bars { lying: bool }, #[default] Lines, Area, /** `first`: where the first slice begins, in degrees; `hole`: of how wide it is. */ Pie { first: f64, hole: f64 }, Points, Bubbles { part: f64 }, Web { filled: bool } }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stack { #[default] Beside, Sum, /** Each as its part of all. */ Share }
/// Where a line has no number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gaps { #[default] Gap, Zero, Span }

/// Series that are drawn in one way at the same axes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group { pub sort: Sort, pub stack: Stack, /** In hundredths of a bar. */ pub gap: f64, pub over: f64, pub series: Vec<Series>, /** Of the places and of the values. */ pub axes: [usize; 2], /** Each number has a colour of its own, and a place in the legend. */ pub vary: bool, /** A line from the lowest to the highest. */ pub span: Option<Line>, /** From the first series to the last, where it goes up and where down. */ pub moves: Option<[Look; 2]> }

/// Where an axis crosses the other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Crosses { #[default] Zero, Least, Most, At(f64) }
/// Where the words at an axis stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Beside { #[default] Axis, Low, High, None }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ticks { #[default] None, Out, In, Cross }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Axis {
    /// It goes from the left to the right.
    pub across: bool,
    /// It has names and not numbers; `dates`: these are days.
    pub names: bool,
    pub dates: bool,
    pub shown: bool,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub step: Option<f64>,
    pub power: Option<f64>,
    pub turned: bool,
    /// Where it crosses the other one, and which that is.
    pub crosses: Crosses,
    pub other: usize,
    /// The names of an axis of names stand between its ticks.
    pub between: bool,
    pub line: Option<Line>,
    pub grid: Option<Line>,
    pub fine: Option<Line>,
    pub ticks: Ticks,
    pub beside: Beside,
    pub how: Type,
    /// How far its words are turned, in degrees.
    pub turn: Option<f64>,
    pub format: Option<String>,
    /// Every so manyth name is there.
    pub skip: Option<usize>,
    pub title: Option<Title>,
}
/// `at`: its upper left corner, in parts of the chart; `over`: what is under it does not make room.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title { pub words: Words, pub turn: Option<f64>, pub at: Option<(f64, f64)>, pub over: bool, pub look: Look }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side { #[default] Right, Left, Top, Bottom, Corner }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Legend { pub side: Side, pub over: bool, /** From the left, from above, how wide and how high, in parts of the chart. */ pub at: Option<[f64; 4]>, pub how: Type, pub look: Look, pub without: BTreeSet<usize> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub title: Option<Title>,
    pub names: Vec<String>,
    pub groups: Vec<Group>,
    pub axes: Vec<Axis>,
    pub gaps: Gaps,
    pub legend: Option<Legend>,
    /// Where it is drawn in, in parts of the chart; `inner`: without the words at the axes.
    pub at: Option<[f64; 4]>,
    pub inner: bool,
    pub plot: Look,
    pub look: Look,
    pub round: bool,
    /// The numbers stand under it as a table, with lines; `keys`: and the colours of the series.
    pub table: Option<(Look, Type, bool)>,
}

/// What is drawn, in its order: an outline, or words around their middle, in so much room, turned by so many degrees.
#[derive(Clone, Debug)]
pub enum Mark { Shape { path: Path, look: Look }, Words { words: Words, middle: (f64, f64), room: (f64, f64), turn: f64, side: f64 } }

/// What is drawn on. `words`: what stands over all else.
#[derive(Default)]
struct Sheet { marks: Vec<Mark>, over: Vec<Mark> }
impl Sheet {
    fn shape(&mut self, path: Path, look: Look) { if !path.is_empty() && (look.ground.is_some() || look.line.is_some()) { self.marks.push(Mark::Shape { path, look }); } }
    fn plate(&mut self, [left, top, wide, high]: [f64; 4], look: Look) { let mut path = Path::default(); path.rectangle(left, top, wide, high); self.shape(path, look); }
    fn rule(&mut self, points: &[[f64; 4]], line: Option<Line>) { let mut path = Path::default(); for [x, y, to, down] in points { path.move_to(*x, *y); path.line_to(*to, *down); } self.shape(path, Look::lined(line)); }
    /// Words that have a point at this part of their width and height.
    fn words(&mut self, words: Words, (x, y): (f64, f64), (across, down): (f64, f64)) {
        if words.is_empty() { return; }
        let (wide, high) = (words.long(), words.high());
        self.marks.push(Mark::Words { words, middle: (x - wide * (across - 0.5), y - high * (down - 0.5)), room: (wide, high), turn: 0.0, side: across });
    }
    fn turned(&mut self, words: Words, middle: (f64, f64), turn: f64) { if !words.is_empty() { let room = (words.long(), words.high()); self.marks.push(Mark::Words { words, middle, room, turn, side: 0.5 }); } }
}

/// How thick a line is, in points.
fn thick(line: Option<Line>) -> f64 { line.map_or(0.0, |line| f64::from(line.thick) / f64::from(POINT)) }

/// A chart that is so wide and so high.
pub fn drawn(chart: &Chart, wide: f64, high: f64) -> Vec<Mark> {
    let mut to = Sheet::default();
    if !(1.0..1e5).contains(&wide) || !(1.0..1e5).contains(&high) { return Vec::new(); }
    let edge = thick(chart.look.line) / 2.0;
    let all = [edge, edge, wide - 2.0 * edge, high - 2.0 * edge];
    if chart.round { to.shape(rings::rounded(all, wide.min(high) * 0.06), chart.look); } else { to.plate(all, chart.look); }
    let pad = (wide.min(high) * 0.03).clamp(2.0, 9.0);
    // From the left, from above, from the right and from below.
    let mut room = [pad, pad, wide - pad, high - pad];
    if let Some(title) = &chart.title {
        // No title is longer than the most of the chart.
        let title = Title { words: title.words.within(wide * 0.8), ..title.clone() };
        let (long, tall) = (title.words.long(), title.words.high());
        let (left, top) = title.at.map_or(((wide - long) / 2.0, pad), |(x, y)| (x * wide, y * high));
        to.plate([left - 2.0, top, long + 4.0, tall], title.look);
        to.words(title.words.clone(), (left + long / 2.0, top), (0.5, 0.0));
        room[1] = (top + tall + pad * 0.7).min(high * 0.6);
    }
    marks::legend(chart, &mut to, &mut room, (wide, high));
    // What the title stands over goes on under it.
    if chart.title.as_ref().is_some_and(|title| title.over) && chart.legend.as_ref().is_none_or(|legend| legend.side != Side::Top) { room[1] = pad; }
    if let Some([x, y, part, down]) = chart.at { room = [x * wide, y * high, (x + part) * wide, (y + down) * high]; }
    if room[2] - room[0] < 4.0 || room[3] - room[1] < 4.0 { return to.marks; }
    match chart.groups.first().map(|group| group.sort) {
        Some(Sort::Pie { .. }) => rings::pie(chart, &mut to, room, (wide, high)),
        Some(Sort::Web { .. }) => rings::web(chart, &mut to, room, (wide, high)),
        Some(_) => rows::rows(chart, &mut to, room, (wide, high)),
        None => {}
    }
    to.marks.append(&mut to.over);
    to.marks
}
