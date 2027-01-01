//! Pictures that are lists of things to draw: Windows' EMF and WMF files (000-APP-0414; the open specifications MS-EMF and MS-WMF),
//! as outlines, lines and dots in points, from the picture's upper left corner. Letters become outlines of the program's own fonts. No
//! system calls: tested on the host by tests/metafile_host.rs.
mod dib;
mod emf;
mod raster;
mod words;
mod wmf;
use crate::opentype::Font;
use crate::outline::{Cap, Join, Line, Matrix, Path};
use crate::raster::Rule;
use crate::voice::math::sqrt;
use alloc::rc::Rc;
use alloc::vec::Vec;
pub use raster::draw;

/// No picture is longer or has more in it.
const FAR: f64 = 1e5;
const MOST: usize = 200_000;
/// States kept one within the other, and clips that hold together.
const DEEP: usize = 512;
const CLIPS: u16 = 64;
const HOLES: usize = 4000;
/// What may be held of one and looked at while it is read, in bytes: the rest of a file that wants more is not drawn.
const ROOM: i64 = 192 << 20;
/// Dots that say themselves how far they are seen through, among the ways to put them.
const SEEN: u32 = 0xFF00_0001;
/// The points of a millimetre.
const MILLIMETRE: f64 = 72.0 / 25.4;

/// How something goes on what is there: over it, as its opposite where it is white, or only where it is darker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How { Over, Turned, Darker }
/// A colour, `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink { pub rgb: u32, pub how: How }

/// Dots, `0xAARRGGBB`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dots { pub wide: usize, pub high: usize, pub dots: Vec<u32> }

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Ground { path: Path, rule: Rule, ink: Ink },
    Line { path: Path, line: Line, ink: Ink },
    /// `place`: where the square from 0 to 1 is that the dots fill, from the upper left one on.
    Dots { dots: Rc<Dots>, place: Matrix },
}
/// Where something may be drawn: within an outline, outside of one, or outside of rectangles, each told by its left, top, right and bottom.
#[derive(Clone, Debug, PartialEq)]
pub enum Place { In(Path, Rule), Out(Path, Rule), Holes(Vec<[f64; 4]>) }
/// Nothing is drawn but there, and in those under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip { pub place: Place, pub under: Option<Rc<Clip>>, deep: u16 }
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn { pub mark: Mark, pub clip: Option<Rc<Clip>> }

/// A picture, so many points wide and high; `whole`: nothing is known to be missing in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet { pub wide: f64, pub high: f64, pub drawn: Vec<Drawn>, pub whole: bool }

/// What is left of a rectangle that others are taken out of, as rectangles that do not lie on one another.
pub fn left(holes: &[[f64; 4]], [left, top, right, low]: [f64; 4]) -> Vec<[f64; 4]> {
    let mut rows: Vec<f64> = holes.iter().flat_map(|hole| [hole[1], hole[3]]).filter(|y| *y > top && *y < low).chain([top, low]).collect();
    rows.sort_by(f64::total_cmp);
    rows.dedup();
    let mut all: Vec<&[f64; 4]> = holes.iter().collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f64; 4]> = Vec::new();
    let mut before = 0;
    for two in rows.windows(2) {
        let (from, mut x) = (out.len(), left);
        for hole in all.iter().filter(|hole| hole[1] <= two[0] && hole[3] >= two[1]) { if hole[0] > x { out.push([x, two[0], hole[0].min(right), two[1]]); } x = x.max(hole[2]); if x >= right { break; } }
        if x < right { out.push([x, two[0], right, two[1]]); }
        // The same as in the row above goes on.
        if out.len() - from == from - before && from > before && (0..from - before).all(|nth| (out[from + nth][0], out[from + nth][2]) == (out[before + nth][0], out[before + nth][2])) {
            for nth in before..from { out[nth][3] = two[1]; }
            out.truncate(from);
        } else { before = from; }
    }
    out
}

/// Numbers from the lowest byte on.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn u16(self, at: usize) -> Option<u16> { self.0.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]])) }
    fn i16(self, at: usize) -> Option<i16> { self.u16(at).map(|n| n as i16) }
    fn u32(self, at: usize) -> Option<u32> { self.0.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
    fn i32(self, at: usize) -> Option<i32> { self.u32(at).map(|n| n as i32) }
    fn number(self, at: usize) -> Option<f64> { self.i32(at).map(f64::from) }
    fn short(self, at: usize) -> Option<f64> { self.i16(at).map(f64::from) }
    fn real(self, at: usize) -> Option<f64> { self.u32(at).map(|n| f64::from(f32::from_bits(n))).filter(|n| n.is_finite()) }
    fn part(self, at: usize, long: usize) -> Option<&'a [u8]> { self.0.get(at..at.checked_add(long)?) }
    fn colour(self, at: usize) -> Option<u32> { self.u32(at).map(|n| (n & 0xFF) << 16 | n & 0xFF00 | n >> 16 & 0xFF) }
}

/// How large a picture is, in points; its beginning is enough.
pub fn size(head: &[u8]) -> Option<(f64, f64)> {
    let (wide, high) = if emf::is(head) { let frame = emf::frame(head)?; (frame.wide, frame.high) } else if !wmf::is(head) { return None } else if let Some(own) = wmf::within(head) { let frame = emf::frame(&own)?; (frame.wide, frame.high) } else { let frame = wmf::frame(head)?; (frame.wide, frame.high) };
    (wide > 0.0 && high > 0.0 && wide <= FAR && high <= FAR).then_some((wide, high))
}
/// The same in dots of which an inch has 96.
pub fn dots(head: &[u8]) -> Option<(usize, usize)> { size(head).map(|(wide, high)| ((wide * 4.0 / 3.0 + 0.5) as usize, (high * 4.0 / 3.0 + 0.5) as usize)).map(|(wide, high)| (wide.max(1), high.max(1))) }
/// What a picture is, by its beginning: "EMF" or "WMF".
pub fn kind(head: &[u8]) -> Option<&'static str> { if emf::is(head) { Some("EMF") } else if wmf::is(head) { Some("WMF") } else { None } }
/// All that a picture draws.
pub fn open(data: &[u8]) -> Option<Sheet> {
    let (wide, high) = size(data)?;
    let mut play = Play::new();
    if emf::is(data) { emf::play(data, &mut play)?; } else if let Some(own) = wmf::within(data) { emf::play(&own, &mut play)?; } else { wmf::play(data, &mut play)?; }
    play.settled();
    // One of which nothing can be drawn is as good as none.
    if play.drawn.is_empty() && !play.whole { return None; }
    Some(Sheet { wide, high, drawn: play.drawn, whole: play.whole })
}

#[derive(Clone, Debug, PartialEq)]
enum Fill { None, /** Lines and dots too: as what they look like from afar. */ Solid(u32) }
#[derive(Clone, Debug, PartialEq)]
struct Stroke { width: f64, /** Its width is in dots of the device. */ fixed: bool, rgb: u32, dashes: Vec<f64>, cap: Cap, join: Join }
#[derive(Clone, Debug, PartialEq)]
enum Thing { Pen(Option<Stroke>), Brush(Fill), Font(words::Type), /** A part of the device: left, top, right, bottom. */ Region([f64; 4]), Other }

/// What a picture saves and takes back.
#[derive(Clone, Debug)]
struct State {
    /// The way lengths are measured; where the window begins and how far it goes, and where that is on the device.
    mode: u32, window: [f64; 4], view: [f64; 4], world: Matrix,
    pen: Option<Stroke>, brush: Fill, font: words::Type,
    ink: u32, paper: u32, solid: bool, align: u32, even: bool, over: u32, miter: f64, clockwise: bool,
    at: (f64, f64), clip: Option<Rc<Clip>>, /** What is left of it when all clips are given up. */ base: Option<Rc<Clip>>,
}

/// Who draws: the records of both kinds of files tell it what.
struct Play {
    drawn: Vec<Drawn>, whole: bool,
    now: State, saved: Vec<State>, things: Vec<Option<Thing>>,
    /// From the dots of the device to points; how large such a dot is in millimetres.
    device: Matrix, dot: [f64; 2], /** How many it has. */ screen: [f64; 2],
    /// The width of the thinnest line, in points.
    hair: f64,
    fonts: Vec<Option<Font>>,
    /// An outline that is being told, and one that was.
    path: Option<Path>, made: Path,
    /// Dots put at one place one after another: what was said of them is told by all of them together.
    held: Vec<(u32, Matrix, Rc<Dots>)>,
    /// What is left of the room.
    room: i64,
}

impl Play {
    fn new() -> Self {
        let now = State {
            mode: 1, window: [0.0, 0.0, 1.0, 1.0], view: [0.0, 0.0, 1.0, 1.0], world: Matrix::SAME,
            pen: Some(Stroke { width: 0.0, fixed: true, rgb: 0, dashes: Vec::new(), cap: Cap::Round, join: Join::Round }), brush: Fill::Solid(0xFF_FFFF), font: words::Type::default(),
            ink: 0, paper: 0xFF_FFFF, solid: true, align: 0, even: true, over: 13, miter: 10.0, clockwise: false, at: (0.0, 0.0), clip: None, base: None,
        };
        Self { drawn: Vec::new(), whole: true, now, saved: Vec::new(), things: Vec::new(), device: Matrix::SAME, dot: [1.0, 1.0], screen: [1.0, 1.0], hair: 1.0, fonts: Vec::new(), path: None, made: Path::default(), room: ROOM, held: Vec::new() }
    }

    /// The way lengths are measured is another. With the same scale both ways Windows begins with a device that goes up, in tenths of a
    /// millimetre.
    fn measured(&mut self, mode: u32) {
        self.now.mode = mode;
        if mode == 7 && self.now.view[2..] == [1.0, 1.0] { let [wide, high] = self.screen; (self.now.view[2], self.now.view[3]) = (wide, -high); (self.now.window[2], self.now.window[3]) = (wide * self.dot[0] * 10.0, high * self.dot[1] * 10.0); }
    }

    /// From the page's lengths to dots of the device.
    fn page(&self) -> Matrix {
        let ([x, y, wide, high], [left, top, across, down]) = (self.now.window, self.now.view);
        let part = |to: f64, of: f64| if of == 0.0 { 1.0 } else { to / of };
        let unit = |millimetres: f64| (millimetres / self.dot[0], -millimetres / self.dot[1]);
        let (a, d) = match self.now.mode {
            2 => unit(0.1), 3 => unit(0.01), 4 => unit(0.254), 5 => unit(0.0254), 6 => unit(25.4 / 1440.0),
            // The same scale both ways.
            7 => { let (a, d) = (part(across, wide), part(down, high)); let least = a.abs().min(d.abs()); (if a < 0.0 { -least } else { least }, if d < 0.0 { -least } else { least }) }
            8 => (part(across, wide), part(down, high)),
            _ => (1.0, 1.0),
        };
        Matrix([a, 0.0, 0.0, d, left - x * a, top - y * d])
    }
    /// From what the records say to points.
    fn all(&self) -> Matrix { self.now.world.then(&self.page()).then(&self.device) }

    fn takes(&mut self, path: &Path) { self.room -= (core::mem::size_of::<crate::outline::Step>() * path.steps.len()) as i64; }
    fn puts(&mut self, mark: Mark) {
        match &mark { Mark::Ground { path, .. } | Mark::Line { path, .. } => self.takes(path), Mark::Dots { .. } => {} }
        self.room -= core::mem::size_of::<Drawn>() as i64;
        if self.drawn.len() >= MOST { self.whole = false; return; }
        self.drawn.push(Drawn { mark, clip: self.now.clip.clone() });
    }
    // How what is drawn with a pen or a brush goes on what is there.
    fn ink(&self, rgb: u32) -> Option<Ink> {
        let (rgb, how) = match self.now.over { 1 => (0, How::Over), 4 => (!rgb & 0xFF_FFFF, How::Over), 6 => (0xFF_FFFF, How::Turned), 7 => (rgb, How::Turned), 9 => (rgb, How::Darker), 10 => (!rgb & 0xFF_FFFF, How::Turned), 11 => return None, 16 => (0xFF_FFFF, How::Over), _ => (rgb, How::Over) };
        Some(Ink { rgb, how })
    }
    /// Fills an outline that is in points.
    fn ground(&mut self, path: Path, rule: Rule) {
        self.settled();
        if let Fill::Solid(rgb) = self.now.brush { if let Some(ink) = self.ink(rgb) { self.puts(Mark::Ground { path, rule, ink }); } }
    }
    fn stroke(&mut self, path: Path) {
        self.settled();
        let Some(pen) = self.now.pen.clone() else { return };
        let Some(ink) = self.ink(pen.rgb) else { return };
        let scale = if pen.fixed { self.device.scale() } else { self.all().scale() };
        let width = (pen.width * scale).max(self.hair).min(FAR);
        let line = Line { width, cap: pen.cap, join: pen.join, miter: self.now.miter.max(1.0), dashes: pen.dashes.iter().map(|part| part * width).collect(), from: 0.0 };
        self.puts(Mark::Line { path, line, ink });
    }
    fn rule(&self) -> Rule { if self.now.even { Rule::EvenOdd } else { Rule::NonZero } }

    /// Draws an outline that is in the records' lengths, or takes it into the one that is being told.
    fn shape(&mut self, path: &Path, filled: bool) {
        let path = moved(path, &self.all());
        self.takes(&path);
        if let Some(told) = &mut self.path { if told.steps.len() + path.steps.len() < MOST { told.steps.extend(path.steps.iter().copied()); told.at = path.at; } else { self.whole = false; } return; }
        if filled { let rule = self.rule(); self.ground(path.clone(), rule); }
        self.stroke(path);
    }
    /// The pen goes elsewhere: within an outline another part of it begins there.
    fn path_moves(&mut self, to: (f64, f64)) { let (x, y) = self.all().at(to.0, to.1); if let Some(told) = &mut self.path { told.move_to(x, y); } }
    /// A line that goes on from where the pen is.
    fn on(&mut self, to: &[Goes]) {
        let all = self.all();
        let at = |(x, y): (f64, f64)| all.at(x, y);
        let mut path = Path::default();
        let (x, y) = at(self.now.at);
        // Within an outline a line goes on with the part that is open.
        let goes = self.path.as_ref().is_some_and(|told| !told.is_empty() && !matches!(told.steps.last(), Some(crate::outline::Step::Close)) && near(told.at, (x, y)));
        if !goes { path.move_to(x, y); }
        let mut steps = Vec::new();
        for one in to {
            match *one {
                Goes::Line(p) => { let (x, y) = at(p); steps.push(crate::outline::Step::Line(x, y)); self.now.at = p; }
                Goes::Curve(p, q, r) => { let ((a, b), (c, d), (x, y)) = (at(p), at(q), at(r)); steps.push(crate::outline::Step::Curve([a, b, c, d, x, y])); self.now.at = r; }
            }
        }
        path.steps.extend(steps);
        path.at = at(self.now.at);
        if let Some(told) = &mut self.path { if told.steps.len() + path.steps.len() < MOST { told.steps.extend(path.steps.iter().copied()); told.at = path.at; } else { self.whole = false; } return; }
        self.stroke(path);
    }

    /// Nothing more is drawn outside of an outline in points.
    fn clips(&mut self, path: Path, rule: Rule) {
        self.settled();
        // Of two rectangles one is left.
        if let (Some(a), Some(held)) = (path.as_rectangle(&Matrix::SAME), &self.now.clip) {
            if let Some(b) = if let Place::In(path, _) = &held.place { path.as_rectangle(&Matrix::SAME) } else { None } {
                let (left, top, right, low) = (a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3]));
                let mut path = Path::default();
                path.rectangle(left, top, (right - left).max(0.0), (low - top).max(0.0));
                self.now.clip = Some(Rc::new(Clip { place: Place::In(path, Rule::NonZero), under: held.under.clone(), deep: held.deep }));
                return;
            }
        }
        self.clips_more(Place::In(path, rule));
    }
    /// Nothing more is drawn within an outline in points.
    fn clips_out(&mut self, path: Path, rule: Rule) {
        self.settled();
        let Some(hole) = path.as_rectangle(&Matrix::SAME) else { return self.clips_more(Place::Out(path, rule)) };
        if hole[0] >= hole[2] || hole[1] >= hole[3] { return; }
        // Programs take such things out one after another, a row of dots each.
        if let Some(clip) = &mut self.now.clip { if let Place::Holes(holes) = &clip.place { self.room -= if Rc::strong_count(clip) > 1 { 32 * holes.len() as i64 } else { 0 }; if holes.len() >= HOLES { self.whole = false; } else if let Place::Holes(holes) = &mut Rc::make_mut(clip).place { holes.push(hole); } return; } }
        self.clips_more(Place::Holes(alloc::vec![hole]));
    }
    fn clips_more(&mut self, place: Place) {
        let under = self.now.clip.clone();
        let deep = under.as_ref().map_or(0, |under| under.deep) + 1;
        if deep > CLIPS { self.whole = false; return; }
        self.now.clip = Some(Rc::new(Clip { place, under, deep }));
    }
    /// The clip is moved, so many points.
    fn clip_goes(&mut self, (x, y): (f64, f64)) {
        self.settled();
        let by = Matrix::moved(x, y);
        self.room -= 64 * self.now.clip.as_ref().map_or(0, |clip| match &clip.place { Place::In(path, _) | Place::Out(path, _) => path.steps.len(), Place::Holes(holes) => holes.len() }) as i64;
        if let Some(clip) = &mut self.now.clip { match &mut Rc::make_mut(clip).place { Place::In(path, _) | Place::Out(path, _) => *path = moved(path, &by), Place::Holes(holes) => for hole in holes { *hole = by.around(*hole); } } }
    }
    fn clips_rectangle(&mut self, [left, top, right, low]: [f64; 4], out: bool) {
        let mut path = Path::default();
        path.rectangle(left, top, right - left, low - top);
        let path = moved(&path, &self.all());
        if out { self.clips_out(path, Rule::NonZero); } else { self.clips(path, Rule::NonZero); }
    }
    /// A bitmap of a record (`dib::read`).
    fn read(&mut self, about: &[u8], rows: Option<&[u8]>, part: Option<[i32; 4]>, low: bool, numbers: bool, clear: bool) -> Option<Dots> {
        let (dots, all) = dib::read(about, rows, part, low, numbers, clear)?;
        self.room -= 4 * all.max(dots.dots.len()) as i64;
        Some(dots)
    }

    fn save(&mut self) { if self.saved.len() < DEEP { self.saved.push(self.now.clone()); } else { self.whole = false; } }
    /// Below nothing: so many back; else the state of that number.
    fn restore(&mut self, which: i32) {
        self.settled();
        let count = self.saved.len() as i64;
        let to = if which < 0 { count + i64::from(which) } else { i64::from(which) - 1 };
        if (0..count).contains(&to) { self.now = self.saved.swap_remove(to as usize); self.saved.truncate(to as usize); }
    }

    fn put(&mut self, at: usize, thing: Thing) { if at < 65_536 { if self.things.len() <= at { self.things.resize(at + 1, None); } self.things[at] = Some(thing); } }
    fn select(&mut self, thing: Thing) { match thing { Thing::Pen(pen) => self.now.pen = pen, Thing::Brush(brush) => self.now.brush = brush, Thing::Font(font) => self.now.font = font, Thing::Region(_) | Thing::Other => {} } }

    /// A part of an ellipse within a rectangle, between the ways to two points from its middle; `kind`: 0 the line alone, 1 with the line
    /// between its ends, 2 with those to the middle.
    fn arc(&mut self, [left, top, right, low]: [f64; 4], from: (f64, f64), to: (f64, f64), kind: u8) -> Path {
        use crate::outline::angle;
        let (middle, half) = (((left + right) / 2.0, (top + low) / 2.0), ((right - left).abs() / 2.0, (low - top).abs() / 2.0));
        let mut path = Path::default();
        if half.0 == 0.0 || half.1 == 0.0 { return path; }
        let turn = |p: (f64, f64)| angle((p.0 - middle.0) / half.0, (p.1 - middle.1) / half.1);
        let (a, b) = (turn(from), turn(to));
        let whole = 2.0 * core::f64::consts::PI;
        // Against the clock's hand, unless it is said otherwise; down is more.
        let mut by = b - a;
        if self.now.clockwise { if by <= 1e-9 { by += whole; } } else if by >= -1e-9 { by -= whole; }
        let start = (middle.0 + half.0 * crate::voice::math::cos(a), middle.1 + half.1 * crate::voice::math::sin(a));
        if kind == 2 { path.move_to(middle.0, middle.1); path.line_to(start.0, start.1); } else { path.move_to(start.0, start.1); }
        path.arc([half.0, half.1], a, by);
        if kind > 0 { path.close(); }
        path
    }

    /// Dots are put in a rectangle of the records' lengths, in one of the ways that are told by a number.
    fn dots(&mut self, how: u32, to: [f64; 4], dots: Dots) {
        if dots.dots.is_empty() || to[2] == 0.0 || to[3] == 0.0 { return; }
        let place = Matrix([to[2], 0.0, 0.0, to[3], to[0], to[1]]).then(&self.all());
        if self.held.last().is_some_and(|(_, was, _)| *was != place) { self.settled(); }
        self.held.push((how, place, Rc::new(dots)));
        if self.held.len() >= 3 { self.settled(); }
    }
    /// What was held back is drawn.
    fn settled(&mut self) {
        const COPY: u32 = 0xCC_0020;
        const AND: u32 = 0x88_00C6;
        const PAINT: u32 = 0xEE_0086;
        const XOR: u32 = 0x66_0046;
        if self.held.is_empty() { return; }
        let held = core::mem::take(&mut self.held);
        // A mask that is black where the picture is, before it or between the same picture twice.
        let masked = |mask: &Dots, dots: &Dots| (mask.wide, mask.high) == (dots.wide, dots.high);
        let with = |mask: &Dots, dots: &Dots| Dots { dots: mask.dots.iter().zip(&dots.dots).map(|(mask, dot)| (255 - light(*mask)) << 24 | dot & 0xFF_FFFF).collect(), ..*dots };
        match held.as_slice() {
            [(XOR, place, a), (AND, _, mask), (XOR, _, b)] if a == b && masked(mask, a) => self.image(*place, with(mask, a)),
            [(AND, place, mask), (PAINT | XOR, _, dots)] if masked(mask, dots) => self.image(*place, with(mask, dots)),
            all => for (how, place, dots) in all {
                let clear = |is: u32| Dots { dots: dots.dots.iter().map(|dot| if dot & 0xFF_FFFF == is { 0 } else { *dot }).collect(), ..**dots };
                let own = match *how { AND => clear(0xFF_FFFF), PAINT | XOR => clear(0), COPY | SEEN => (**dots).clone(), _ => { self.whole = false; (**dots).clone() } };
                self.image(*place, own);
            },
        }
    }
    fn image(&mut self, place: Matrix, dots: Dots) { self.puts(Mark::Dots { dots: Rc::new(dots), place }); }
    /// A rectangle is filled in one of the ways that need no dots.
    fn block(&mut self, how: u32, [x, y, wide, high]: [f64; 4]) {
        let mut path = Path::default();
        path.rectangle(x, y, wide, high);
        let path = moved(&path, &self.all());
        let over = |rgb| Ink { rgb, how: How::Over };
        let brush = match self.now.brush { Fill::None => None, Fill::Solid(rgb) => Some(rgb) };
        let ink = match how {
            0xF0_0021 => brush.map(over), 0x00_0042 => Some(over(0)), 0xFF_0062 => Some(over(0xFF_FFFF)),
            0x55_0009 => Some(Ink { rgb: 0xFF_FFFF, how: How::Turned }), 0x5A_0049 => brush.map(|rgb| Ink { rgb, how: How::Turned }), 0xA0_00C9 => brush.map(|rgb| Ink { rgb, how: How::Darker }),
            // What is there stays.
            0xAA_0029 => None,
            _ => { self.whole = false; None }
        };
        self.settled();
        if let Some(ink) = ink { self.puts(Mark::Ground { path, rule: Rule::NonZero, ink }); }
    }
}

enum Goes { Line((f64, f64)), Curve((f64, f64), (f64, f64), (f64, f64)) }

fn near(a: (f64, f64), b: (f64, f64)) -> bool { (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 }
/// How light a colour is, of 255.
fn light(dot: u32) -> u32 { ((dot >> 16 & 255) * 77 + (dot >> 8 & 255) * 151 + (dot & 255) * 28) >> 8 }

/// An outline at another place, no farther than a picture goes.
fn moved(path: &Path, to: &Matrix) -> Path {
    use crate::outline::Step;
    let at = |x: f64, y: f64| { let (x, y) = to.at(x, y); let held = |n: f64| if n.is_finite() { n.clamp(-FAR, 2.0 * FAR) } else { 0.0 }; (held(x), held(y)) };
    let mut out = Path::default();
    out.steps = path.steps.iter().map(|step| match *step {
        Step::Move(x, y) => { let (x, y) = at(x, y); Step::Move(x, y) }
        Step::Line(x, y) => { let (x, y) = at(x, y); Step::Line(x, y) }
        Step::Curve([a, b, c, d, x, y]) => { let ((a, b), (c, d), (x, y)) = (at(a, b), at(c, d), at(x, y)); Step::Curve([a, b, c, d, x, y]) }
        Step::Close => Step::Close,
    }).collect();
    out.at = at(path.at.0, path.at.1);
    out
}

/// An outline of points; `closed`: a line goes back to its first one.
fn corners(points: &[(f64, f64)], closed: bool) -> Path {
    let mut path = Path::default();
    for (nth, &(x, y)) in points.iter().enumerate() { if nth == 0 { path.move_to(x, y); } else { path.line_to(x, y); } }
    if closed { path.close(); }
    path
}
/// A rectangle whose corners are ellipses so wide and so high.
fn rounded([left, top, right, low]: [f64; 4], wide: f64, high: f64) -> Path {
    use core::f64::consts::{FRAC_PI_2, PI};
    let (left, right, top, low) = (left.min(right), left.max(right), top.min(low), top.max(low));
    let (a, b) = ((wide.abs() / 2.0).min((right - left) / 2.0), (high.abs() / 2.0).min((low - top) / 2.0));
    let mut path = Path::default();
    if a <= 0.0 || b <= 0.0 { path.rectangle(left, top, right - left, low - top); return path; }
    path.move_to(left + a, top);
    path.line_to(right - a, top); path.arc([a, b], -FRAC_PI_2, FRAC_PI_2);
    path.line_to(right, low - b); path.arc([a, b], 0.0, FRAC_PI_2);
    path.line_to(left + a, low); path.arc([a, b], FRAC_PI_2, FRAC_PI_2);
    path.line_to(left, top + b); path.arc([a, b], PI, FRAC_PI_2);
    path.close();
    path
}
/// A pen by its style, in parts of its width.
fn dashes(style: u32) -> Vec<f64> { match style & 0xF { 1 => alloc::vec![3.0, 1.0], 2 => alloc::vec![1.0, 1.0], 3 => alloc::vec![3.0, 1.0, 1.0, 1.0], 4 => alloc::vec![3.0, 1.0, 1.0, 1.0, 1.0, 1.0], _ => Vec::new() } }
/// What a brush of lines looks like from afar: so many parts of its colour on the paper.
fn hatched(rgb: u32, paper: u32) -> u32 { crate::faces::mixed(paper, rgb, 64) }
fn length(x: f64, y: f64) -> f64 { sqrt(x * x + y * y) }
