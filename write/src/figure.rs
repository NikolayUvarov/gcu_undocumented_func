//! What is drawn of something a file has and a document here has not (000-APP-0406): outlines with a ground and a line, as large as they
//! are on the page, and the words and the pictures between them (000-APP-0407). What the file says of it stays with it. No system calls:
//! tested on the host by tests/write_figures.rs.
use crate::doc::{Document, Id};
use crate::pose::Pose;
use crate::site::Site;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::outline::{self, Matrix, Path};

pub type Ink = [u8; 3];
/// The parts of a point, which are the lengths of a page.
pub const POINT: i32 = 1024;

/// A colour, and how much of what is behind it is covered: 255 is all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint { pub ink: Ink, pub there: u8 }
impl Tint { pub fn whole(ink: Ink) -> Self { Self { ink, there: 255 } } }

/// Ways of a line, by what files call them, and the dashes and gaps of each, in how thick it is.
pub const DASHES: [(&str, &[u8]); 11] = [("solid", &[]), ("dot", &[1, 3]), ("dash", &[4, 3]), ("lgDash", &[8, 3]), ("dashDot", &[4, 3, 1, 3]), ("lgDashDot", &[8, 3, 1, 3]), ("lgDashDotDot", &[8, 3, 1, 3, 1, 3]), ("sysDot", &[1, 1]), ("sysDash", &[3, 1]), ("sysDashDot", &[3, 1, 1, 1]), ("sysDashDotDot", &[3, 1, 1, 1, 1, 1])];

/// `thick`: in the lengths of a page; `dash`: which of `DASHES`; `round`: its ends are; `sharp`: its corners are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line { pub tint: Tint, pub thick: i32, pub dash: u8, pub round: bool, pub sharp: bool }
impl Line {
    /// Its dashes and gaps, in how thick it is; round ends are a part of the dash, so that a dot is round.
    pub fn dashes(&self) -> Vec<u8> {
        let all = DASHES.get(usize::from(self.dash)).map_or(&[][..], |dash| dash.1);
        all.iter().enumerate().map(|(nth, part)| if !self.round { *part } else if nth % 2 == 0 { part - 1 } else { part + 1 }).collect()
    }
}

/// A step of an outline, in the lengths of a page from the upper left corner of the figure on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Move([i32; 2]), Line([i32; 2]), Curve([i32; 6]), Close }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part { pub steps: Vec<Step>, pub ground: Option<Tint>, pub line: Option<Line> }

/// Words in a shape: a box of a document that figures have of their own. `place`: how far from the left and from above, how wide and how
/// high, before they are turned around its middle by so many tenths of a degree; `long`: a line is as long as its words are; `ground`: the
/// colour behind them.
#[derive(Clone, Debug)]
pub struct Words { pub of: Rc<Document>, pub id: Id, pub place: [i32; 4], pub turn: u16, pub long: bool, pub ground: Option<Ink> }
impl PartialEq for Words {
    fn eq(&self, other: &Self) -> bool {
        (self.id, self.place, self.turn, self.long, self.ground) == (other.id, other.place, other.turn, other.long, other.ground)
            && (Rc::ptr_eq(&self.of, &other.of) || (&self.of.paragraphs, &self.of.things) == (&other.of.paragraphs, &other.of.things))
    }
}
impl Eq for Words {}

/// What stands in a figure beside its outlines: words, or a picture by its address in the file and the place it has before it is turned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inside { Words(Words), Picture { from: String, place: [i32; 4], pose: Pose } }
/// `after`: it is drawn behind so many parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inner { pub after: usize, pub what: Inside }

/// `site`: where it stands, if it is none of the words; `lower`: how far its foot is below that of the letters beside it, if it is one;
/// `whole`: all is drawn that the file has of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Figure { pub wide: i32, pub high: i32, pub lower: i32, pub site: Option<Site>, pub parts: Vec<Part>, pub inner: Vec<Inner>, pub whole: bool }

/// A figure as a picture for a web page: how far it goes beyond the place of the figure above, at the right, below and at the left, in
/// parts of how high and how wide that is; and how far below its line it stands, for one whose place is measured from the sheet's edge.
pub struct Painted { pub png: Vec<u8>, pub over: [f32; 4], pub down: Option<i32> }

/// No length of a figure is longer: some two metres.
pub const FAR: i32 = 6_000 * POINT;
/// A length that a figure can have.
pub fn held(n: f64) -> i32 { outline::floor(n.clamp(-f64::from(FAR), f64::from(FAR)) + 0.5) as i32 }

impl Part {
    /// Of an outline that is moved.
    pub fn of(path: &Path, to: &Matrix, ground: Option<Tint>, line: Option<Line>) -> Self {
        let at = |x: f64, y: f64| { let (x, y) = to.at(x, y); [held(x), held(y)] };
        let steps = path.steps.iter().map(|step| match *step {
            outline::Step::Move(x, y) => Step::Move(at(x, y)),
            outline::Step::Line(x, y) => Step::Line(at(x, y)),
            outline::Step::Curve([a, b, c, d, x, y]) => { let ([a, b], [c, d], [x, y]) = (at(a, b), at(c, d), at(x, y)); Step::Curve([a, b, c, d, x, y]) }
            outline::Step::Close => Step::Close,
        }).collect();
        Self { steps, ground, line }
    }
    /// Whether a point is on its ground.
    pub fn behind(&self, x: f64, y: f64) -> bool {
        let mut odd = false;
        for (points, _) in self.path().lines(f64::from(POINT)) {
            for (nth, b) in points.iter().enumerate() { let a = points[nth.checked_sub(1).unwrap_or(points.len() - 1)]; if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) { odd = !odd; } }
        }
        self.ground.is_some() && odd
    }
    /// The outline for who draws it.
    pub fn path(&self) -> Path {
        let mut path = Path::default();
        for step in &self.steps {
            match *step { Step::Move(p) => path.move_to(p[0].into(), p[1].into()), Step::Line(p) => path.line_to(p[0].into(), p[1].into()), Step::Curve(p) => path.curve_to(p.map(f64::from)), Step::Close => path.close() }
        }
        path
    }
}

impl Figure {
    /// How many times as large it is where it is so wide and so high.
    pub fn scale(&self, (wide, high): (i32, i32)) -> f64 { let (now, own) = if self.wide >= self.high { (wide, self.wide) } else { (high, self.high) }; if own > 0 { f64::from(now) / f64::from(own) } else { 1.0 } }
    /// The documents of its words.
    pub fn documents(&self) -> impl Iterator<Item = &Rc<Document>> { self.inner.iter().filter_map(|one| if let Inside::Words(words) = &one.what { Some(&words.of) } else { None }) }
    /// Whether a point is on what is drawn, or so near to it.
    pub fn touched(&self, x: i32, y: i32, near: i32) -> bool {
        let (x, y) = (f64::from(x), f64::from(y));
        self.inner.iter().any(|one| {
            let (Inside::Words(Words { place, turn, .. }) | Inside::Picture { place, pose: Pose { turn, .. }, .. }) = &one.what;
            let [left, top, wide, high] = place.map(f64::from);
            let ((sin, cos), (x, y)) = (Pose { turn: *turn, ..Pose::default() }.sines(), (x - left - wide / 2.0, y - top - high / 2.0));
            let (sin, cos) = (f64::from(sin), f64::from(cos));
            (x * cos + y * sin).abs() <= wide / 2.0 && (y * cos - x * sin).abs() <= high / 2.0
        }) || self.parts.iter().any(|part| {
            let far = part.line.map_or(0.0, |line| f64::from(line.thick) / 2.0) + f64::from(near);
            if part.behind(x, y) { return true; }
            for (points, closed) in part.path().lines(f64::from(POINT)) {
                let ends = if points.len() > 1 { [(points[points.len() - 1], points[0])] } else { [((0.0, 0.0), (0.0, 0.0))] };
                for (nth, (a, b)) in points.windows(2).map(|two| (two[0], two[1])).chain(ends).enumerate() {
                    if part.line.is_none() || !closed && nth + 1 == points.len() { continue; }
                    let (along, down) = (b.0 - a.0, b.1 - a.1);
                    let long = along * along + down * down;
                    let part = if long > 0.0 { (((x - a.0) * along + (y - a.1) * down) / long).clamp(0.0, 1.0) } else { 0.0 };
                    let (dx, dy) = (a.0 + part * along - x, a.1 + part * down - y);
                    if dx * dx + dy * dy <= far * far { return true; }
                }
            }
            false
        })
    }
}

/// What a line ends with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head { Triangle, Stealth, Diamond, Oval, Open }

/// The parts for what a line begins and ends with, whose outline is made shorter for them. Each: what it is, how wide it is and how long,
/// in how thick the line is: 2, 3 or 5.
pub fn headed(part: &mut Part, ends: [Option<(Head, u8, u8)>; 2]) -> Vec<Part> {
    let Some(line) = part.line else { return Vec::new() };
    let mut all = Vec::new();
    // Below two points it is not smaller.
    let thick = f64::from(line.thick.max(2 * POINT));
    for (last, end) in ends.into_iter().enumerate() {
        let Some((head, wide, long)) = end else { continue };
        let count = part.steps.len();
        if count < 2 || part.steps.contains(&Step::Close) { continue; }
        // Its point, and the one it comes from.
        let point = |step: &Step| match *step { Step::Move(p) | Step::Line(p) => p, Step::Curve([.., x, y]) => [x, y], Step::Close => [0; 2] };
        let (tip, from) = if last == 1 {
            let tip = point(&part.steps[count - 1]);
            (tip, match part.steps[count - 1] { Step::Curve([a, b, c, d, ..]) => if [c, d] != tip { [c, d] } else { [a, b] }, _ => point(&part.steps[count - 2]) })
        } else {
            let tip = point(&part.steps[0]);
            (tip, match part.steps[1] { Step::Curve([a, b, c, d, ..]) => if [a, b] != tip { [a, b] } else { [c, d] }, ref step => point(step) })
        };
        let (x, y) = (f64::from(tip[0] - from[0]), f64::from(tip[1] - from[1]));
        let far = mind::voice::math::sqrt(x * x + y * y);
        if far < 1.0 { continue; }
        let (x, y) = (x / far, y / far);
        let more = if head == Head::Open { 0.5 } else { 0.0 };
        let (wide, long) = ((f64::from(wide) + more) * thick, (f64::from(long) + more) * thick);
        // So far back along the line, and so far aside.
        let at = |back: f64, aside: f64| (f64::from(tip[0]) - x * back - y * aside, f64::from(tip[1]) - y * back + x * aside);
        let mut path = Path::default();
        let mut through = |points: &[(f64, f64)]| for (nth, &(back, aside)) in points.iter().enumerate() { let (x, y) = at(back, aside); if nth == 0 { path.move_to(x, y); } else { path.line_to(x, y); } };
        match head {
            Head::Triangle => through(&[(0.0, 0.0), (long, wide / 2.0), (long, -wide / 2.0)]),
            Head::Stealth => through(&[(0.0, 0.0), (long, wide / 2.0), (long * 0.6, 0.0), (long, -wide / 2.0)]),
            Head::Diamond => through(&[(-long / 2.0, 0.0), (0.0, wide / 2.0), (long / 2.0, 0.0), (0.0, -wide / 2.0)]),
            Head::Open => through(&[(long, wide / 2.0), (0.0, 0.0), (long, -wide / 2.0)]),
            Head::Oval => {
                let (x, y) = at(0.0, 0.0);
                path.move_to(x + long / 2.0, y);
                path.arc([long / 2.0, wide / 2.0], 0.0, 2.0 * core::f64::consts::PI);
            }
        }
        if head != Head::Open { path.close(); }
        // The line goes no farther than into its head: it would be seen at the point.
        let short = match head { Head::Triangle => long * 0.7, Head::Stealth => long * 0.5, _ => 0.0 };
        if short > 0.0 && short < far {
            let (x, y) = at(short, 0.0);
            let to = [held(x), held(y)];
            let step = if last == 1 { count - 1 } else { 0 };
            part.steps[step] = match part.steps[step] { Step::Move(_) => Step::Move(to), Step::Line(_) => Step::Line(to), Step::Curve([a, b, c, d, ..]) => Step::Curve([a, b, c, d, to[0], to[1]]), Step::Close => Step::Close };
        }
        let own = if head == Head::Open { (None, Some(Line { dash: 0, sharp: true, ..line })) } else { (Some(line.tint), None) };
        all.push(Part::of(&path, &Matrix::SAME, own.0, own.1));
    }
    all
}
