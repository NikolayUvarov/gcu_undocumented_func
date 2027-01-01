//! Draws the pages of a PDF file (266-APP-0329): goes through what a page is drawn by (ISO 32000-1, 7.8 and Annex A) and
//! paints it on dots, or gathers its letters and paints nothing (266-APP-0332). Nothing in the file is run but this and
//! the small programs of its colours.
use super::colour::Space;
use super::face::{Face, Sign};
use super::file::File;
use super::filter::{self, apply, Unpacked};
use super::function::{numbers, Function};
use super::layer::{times, Blend, Clip, Cover, Layer};
use super::pages::{four, words, Page};
use super::picture::{self, Picture};
use super::shade::Shade;
use mind::outline::{ceil, fixed, floor, pixels, Cap, Join, Line, Matrix, Path};
use super::value::{blank, Dict, Reader, Stream, Token, Value};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::raster::{Mask, Raster, Rule, Sweep};

/// States kept within one another, what is drawn within something drawn, and the operators of one page.
const MOST_STATES: usize = 256;
const DEEPEST: usize = 24;
/// The dots of all that is being drawn aside at once.
const ASIDE: usize = 24 << 20;
const MOST_STEPS: usize = 20_000_000;
/// How many steps it counts as that something is drawn within something else.
const ENTERED: usize = 200;
/// What draws one page, unpacked.
const MOST_BYTES: usize = 32 << 20;
/// The dots of letters kept, at most, and the largest letter whose dots are kept.
const HELD: usize = 3 << 20;
const LETTER: usize = 128;
/// Fonts kept, and the bytes of their files.
const FACES: usize = 64;
const FACES_HELD: usize = 32 << 20;
/// Pictures kept from page to page, in dots.
const PICTURES: usize = 3 << 20;
/// Points of an outline that cuts, kept for a text.
const MOST_PATH: usize = 1 << 20;

/// Places in a picture and in a tile have 16 bits of fraction.
const PART: f64 = 65536.0;
/// Groups and masks of a page kept to be used again, at most, and their dots.
const KEPT: usize = 24;
const KEPT_DOTS: usize = 2 << 20;

/// Letters gathered from one page.
const LETTERS: usize = 1 << 18;

/// How a letter looks, and `ASIDE` for one that is no part of the page's text: its number or what runs above all pages.
pub const BOLD: u8 = 1;
pub const LEANS: u8 = 2;
pub const EVEN: u8 = 4;
pub const ASIDE_TEXT: u8 = 8;

/// A character of a page, in points from the page's left upper corner: where it begins on its line, how far the next one
/// is, and which way up and how high its letters are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letter { pub c: char, pub at: (f32, f32), pub along: (f32, f32), pub up: (f32, f32), pub looks: u8 }

/// A marked part that is open: whether it hides what is in it, whether that is aside of the text, and the characters that
/// the file says to be there, with the letters gathered before it.
#[derive(Clone, Default)]
struct Marked { off: bool, aside: bool, said: Option<(usize, Rc<[u8]>)> }

/// What a group's dots depend on beside what is in it: its place, the box, and the state it takes over.
#[derive(Clone, PartialEq)]
struct Same { matrix: Matrix, area: [i32; 4], looks: [u32; 2], line: Line, face: u32, sizes: [f64; 6], mode: u8 }

/// What a file's pages share: its fonts, the dots of its letters and its last pictures.
#[derive(Default)]
pub struct Store { faces: BTreeMap<u32, Rc<Face>>, count: u32, letters: BTreeMap<(u32, u32, [i32; 4], u8), Rc<Mask>>, held: usize, pictures: Vec<((u32, usize, usize), Rc<Picture>)>, hidden: Option<BTreeSet<u32>> }

/// What a text is set by.
#[derive(Clone)]
struct Text { face: Option<Rc<Face>>, size: f64, chars: f64, words: f64, stretch: f64, leading: f64, rise: f64, mode: u8 }

/// What something is painted with.
#[derive(Clone)]
struct Ink { space: Rc<Space>, look: u32, pattern: Option<Pattern> }

#[derive(Clone)]
/// Both are placed as what they are set in is; tiles with no colours of their own have one beside them.
enum Pattern { Shade(Rc<Shade>), Tiles(Rc<Stream>, Matrix, Option<u32>) }

#[derive(Clone)]
struct State { matrix: Matrix, clip: Clip, fill: Ink, stroke: Ink, line: Line, text: Text, fill_part: u8, stroke_part: u8, blend: Blend, soft: Option<Rc<Cover>> }

pub struct Painter<'a> {
    file: &'a File,
    store: &'a mut Store,
    layer: Layer,
    state: State,
    states: Vec<State>,
    path: Path,
    /// The clip that the next painting makes of the path.
    cuts: Option<Rule>,
    /// The page's own units, in which patterns lie.
    base: Matrix,
    raster: Raster,
    sweep: Sweep,
    /// The matrices of a text and of its line, and the outlines it cuts with.
    text: Matrix,
    line: Matrix,
    cutting: Option<Raster>,
    marks: Vec<Marked>,
    /// The letters, when they are wanted and not the dots.
    letters: Option<Vec<Letter>>,
    /// What is being drawn, one within another, by where each begins in the file: nothing is drawn within itself.
    open: Vec<usize>,
    steps: usize,
    /// The dots of what is being drawn aside.
    held: usize,
    /// The colours of a glyph or tile that has none of its own cannot be changed.
    fixed: bool,
    /// Whether what is drawn is still wanted; asked now and then.
    wanted: &'a dyn Fn() -> bool,
    stopped: bool,
    /// Groups by where they begin in the file, and masks by what asks for them. Programs that write what is seen through
    /// as a picture and its opposite draw each twice, at every depth.
    groups: Vec<(usize, Same, Rc<Layer>)>,
    masks: Vec<(Dict, Same, Rc<Cover>)>,
    /// What could not be drawn.
    pub missing: Vec<&'static str>,
}

/// How a page lies on dots when so many of them make a point: from its own units to dots from its left upper corner.
pub fn placed(page: &Page, scale: f64) -> Matrix {
    let ([left, bottom, right, top], scale) = (page.shown, scale * page.unit);
    match page.turned % 4 {
        0 => Matrix([scale, 0.0, 0.0, -scale, -left * scale, top * scale]),
        1 => Matrix([0.0, scale, scale, 0.0, -bottom * scale, -left * scale]),
        2 => Matrix([-scale, 0.0, 0.0, scale, right * scale, -bottom * scale]),
        _ => Matrix([0.0, -scale, -scale, 0.0, top * scale, right * scale]),
    }
}

/// Draws the part `area` of a page (in dots from its left upper corner, `scale` of them a point) on white. `wanted` is
/// asked now and then whether to go on; when it says no the page is left as it is.
pub fn page(file: &File, page: &Page, scale: f64, area: [i32; 4], store: &mut Store, wanted: &dyn Fn() -> bool) -> (Layer, Vec<&'static str>) {
    let painter = through(file, page, scale, area, None, store, wanted);
    (painter.layer, painter.missing)
}

/// The letters of a page in the order they are drawn in, those not seen too, as the text of a scanned page has them.
pub fn letters(file: &File, page: &Page, store: &mut Store, wanted: &dyn Fn() -> bool) -> Vec<Letter> {
    let (wide, high) = page.size();
    let most = |n: f64| n.min(1e6) as i32 + 1;
    through(file, page, 1.0, [0, 0, most(wide), most(high)], Some(Vec::new()), store, wanted).letters.unwrap_or_default()
}

// Goes through a page, and then its notes.
fn through<'a>(file: &'a File, page: &Page, scale: f64, area: [i32; 4], letters: Option<Vec<Letter>>, store: &'a mut Store, wanted: &'a dyn Fn() -> bool) -> Painter<'a> {
    let base = placed(page, scale);
    let black = Ink { space: Rc::new(Space::Gray), look: 0, pattern: None };
    let state = State {
        matrix: base, clip: Clip { area, cover: None }, fill: black.clone(), stroke: black, line: Line::default(),
        text: Text { face: None, size: 0.0, chars: 0.0, words: 0.0, stretch: 1.0, leading: 0.0, rise: 0.0, mode: 0 }, fill_part: 255, stroke_part: 255, blend: Blend::Normal, soft: None,
    };
    if store.hidden.is_none() { store.hidden = Some(hidden(file)); }
    let mut painter = Painter {
        file, store, layer: Layer::new(if letters.is_some() { [0; 4] } else { area }, 0xFFFF_FFFF), state, states: Vec::new(), path: Path::default(), cuts: None, base, raster: Raster::new(pixels()), sweep: Sweep::default(), text: Matrix::SAME, line: Matrix::SAME, cutting: None,
        marks: Vec::new(), letters, open: Vec::new(), steps: 0, held: 0, fixed: false, wanted, stopped: false, groups: Vec::new(), masks: Vec::new(), missing: Vec::new(),
    };
    // What is outside of the page is not shown.
    let [a, b, c, d] = base.around(page.shown);
    painter.state.clip.cut([floor(a + 0.01) as i32, floor(b + 0.01) as i32, ceil(c - 0.01) as i32, ceil(d - 0.01) as i32]);
    let first = painter.state.clone();
    let resources = page.resources.clone();
    let mut data = Vec::new();
    match file.get(&page.dict, "Contents") {
        Value::Stream(stream) => data = file.unpacked(&stream, MOST_BYTES).data,
        // Several are one after another; a word never goes over from one to the next.
        Value::List(list) => for one in list.iter() { if let Value::Stream(stream) = file.value(one) { data.extend(file.unpacked(&stream, MOST_BYTES.saturating_sub(data.len())).data); data.push(b'\n'); } },
        _ => {}
    }
    painter.run(0, &data, &resources);
    painter.state = first;
    painter.notes(page);
    painter
}

// The groups that a file does not show unless it is told to (8.11).
fn hidden(file: &File) -> BTreeSet<u32> {
    let mut all = BTreeSet::new();
    let root = file.get(&file.trailer, "Root");
    let Some(own) = root.dict().map(|root| file.get(root, "OCProperties")) else { return all };
    let Some(own) = own.dict() else { return all };
    let usual = file.get(own, "D");
    let Some(usual) = usual.dict() else { return all };
    let groups = |value: &Value| -> Vec<u32> { file.value(value).list().unwrap_or(&[]).iter().filter_map(Value::object).collect() };
    if file.get(usual, "BaseState").is("OFF") { all.extend(groups(own.get("OCGs"))); for shown in groups(usual.get("ON")) { all.remove(&shown); } }
    all.extend(groups(usual.get("OFF")));
    all
}

impl<'a> Painter<'a> {
    fn lacks(&mut self, what: &'static str) { if !self.missing.contains(&what) && self.missing.len() < 16 { self.missing.push(what); } }

    // A thing that a page calls by a name.
    fn resource(&self, resources: &Value, kind: &str, name: &[u8]) -> Value {
        let own = resources.dict().map(|dict| self.file.get(dict, kind)).unwrap_or_default();
        match (own.dict(), core::str::from_utf8(name)) { (Some(own), Ok(name)) => own.get(name).clone(), _ => Value::Null }
    }

    // What a page has to draw by, each kind of it looked up once.
    fn gathered(&self, resources: &Value) -> Value {
        match self.file.value(resources).dict() { Some(own) => Value::Dict(Rc::new(Dict(own.0.iter().map(|(name, value)| (name.clone(), self.file.value(value))).collect()))), None => Value::Null }
    }

    fn space(&self, resources: &Value, value: &Value) -> Option<Rc<Space>> {
        if let Some(name) = value.name() { let found = self.resource(resources, "ColorSpace", name); if !found.is_null() { return Space::new(self.file, &found); } }
        Space::new(self.file, value)
    }

    /// Whether what belongs to a group is hidden.
    fn is_hidden(&self, value: &Value) -> bool {
        let Some(off) = &self.store.hidden else { return false };
        if off.is_empty() { return false; }
        if value.object().is_some_and(|number| off.contains(&number)) { return true; }
        // One made of several groups: by whether any or all of them are shown.
        let own = self.file.value(value);
        let Some(own) = own.dict().filter(|own| self.file.get(own, "Type").is("OCMD")) else { return false };
        let groups = own.get("OCGs");
        let all: Vec<bool> = match (groups.object(), self.file.value(groups)) { (_, Value::List(list)) => list.iter().filter_map(Value::object).map(|number| !off.contains(&number)).collect(), (Some(number), _) => alloc::vec![!off.contains(&number)], _ => return false };
        if all.is_empty() { return false; }
        let shown = match self.file.get(own, "P").name() { Some(b"AllOn") => all.iter().all(|&on| on), Some(b"AnyOff") => all.iter().any(|&on| !on), Some(b"AllOff") => all.iter().all(|&on| !on), _ => all.iter().any(|&on| on) };
        !shown
    }

    // Goes through what something is drawn by.
    fn run(&mut self, own: usize, data: &[u8], resources: &Value) {
        if self.open.len() >= DEEPEST || self.open.contains(&own) { return; }
        self.open.push(own);
        self.steps += ENTERED;
        let resources = &self.gathered(resources);
        let mut reader = Reader::new(data, 0);
        reader.objects = false;
        let (states, marks) = (self.states.len(), self.marks.len());
        let mut held: Vec<Value> = Vec::new();
        while reader.at < data.len() && !self.stopped {
            match reader.value() {
                Some(Ok(value)) => if held.len() < 512 { held.push(value); },
                Some(Err(word)) => {
                    self.steps += 1;
                    if self.steps % 64 == 0 && !(self.wanted)() { self.stopped = true; }
                    if self.steps > MOST_STEPS { self.lacks("a page of too many steps"); break; }
                    if word == b"BI" { self.within(&mut reader, resources); } else { self.step(word, &held, resources, states); }
                    held.clear();
                }
                None => { reader.skip(); if reader.at >= data.len() { break; } }
            }
        }
        // What was left open is closed.
        if self.states.len() > states { self.states.truncate(states + 1); if let Some(state) = self.states.pop() { self.state = state; } }
        self.marks.truncate(marks);
        self.open.pop();
    }

    fn is_shown(&self) -> bool { !self.marks.iter().any(|mark| mark.off) && !self.state.clip.is_empty() }

    fn step(&mut self, word: &[u8], held: &[Value], resources: &Value, states: usize) {
        let n = |nth: usize| held.get(nth).and_then(Value::number).unwrap_or(0.0);
        let all = |count: usize| held.len() >= count && held[..count].iter().all(|value| value.number().is_some());
        let six = || Matrix([n(0), n(1), n(2), n(3), n(4), n(5)]);
        match word {
            // Nothing is painted where only letters are gathered.
            b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"b" | b"B*" | b"b*" if self.letters.is_some() => self.done(),
            b"g" | b"G" | b"rg" | b"RG" | b"k" | b"K" | b"cs" | b"CS" | b"sc" | b"scn" | b"SC" | b"SCN" | b"sh" if self.letters.is_some() => {}

            // States and what lies in them.
            b"q" => if self.states.len() < MOST_STATES { self.states.push(self.state.clone()); },
            b"Q" => if self.states.len() > states { if let Some(state) = self.states.pop() { self.state = state; } },
            b"cm" => if all(6) { self.state.matrix = six().then(&self.state.matrix); },
            b"w" => self.state.line.width = n(0),
            b"J" => self.state.line.cap = match n(0) as i64 { 1 => Cap::Round, 2 => Cap::Square, _ => Cap::Butt },
            b"j" => self.state.line.join = match n(0) as i64 { 1 => Join::Round, 2 => Join::Bevel, _ => Join::Miter },
            b"M" => self.state.line.miter = n(0).max(1.0),
            b"d" => self.dashes(held.first().unwrap_or(&Value::Null), n(1)),
            b"gs" => if let Some(name) = held.first().and_then(Value::name) { let value = self.resource(resources, "ExtGState", name); self.set(&value, resources); },

            // Outlines.
            b"m" => if all(2) { self.path.move_to(n(0), n(1)); },
            b"l" => if all(2) { self.path.line_to(n(0), n(1)); },
            b"c" => if all(6) { self.path.curve_to([n(0), n(1), n(2), n(3), n(4), n(5)]); },
            b"v" => if all(4) { let at = self.path.at; self.path.curve_to([at.0, at.1, n(0), n(1), n(2), n(3)]); },
            b"y" => if all(4) { self.path.curve_to([n(0), n(1), n(2), n(3), n(2), n(3)]); },
            b"h" => self.path.close(),
            b"re" => if all(4) { self.path.rectangle(n(0), n(1), n(2), n(3)); },
            b"W" => self.cuts = Some(Rule::NonZero),
            b"W*" => self.cuts = Some(Rule::EvenOdd),
            b"n" => self.done(),
            b"f" | b"F" => { self.fill(Rule::NonZero); self.done(); }
            b"f*" => { self.fill(Rule::EvenOdd); self.done(); }
            b"S" => { self.stroke(); self.done(); }
            b"s" => { self.path.close(); self.stroke(); self.done(); }
            b"B" | b"b" | b"B*" | b"b*" => {
                if word[0] == b'b' { self.path.close(); }
                self.fill(if word.len() == 2 { Rule::EvenOdd } else { Rule::NonZero });
                self.stroke();
                self.done();
            }

            // Colours.
            b"g" | b"G" | b"rg" | b"RG" | b"k" | b"K" => {
                let space = Rc::new(match word { b"g" | b"G" => Space::Gray, b"k" | b"K" => Space::Cmyk, _ => Space::Rgb });
                let look = space.look(&held.iter().filter_map(Value::number).collect::<Vec<_>>());
                self.ink(word[0].is_ascii_uppercase(), Ink { space, look, pattern: None });
            }
            b"cs" | b"CS" => if let Some(value) = held.first() {
                let space = self.space(resources, value).unwrap_or_else(|| Rc::new(Space::Gray));
                let look = space.look(&space.first());
                self.ink(word == b"CS", Ink { space, look, pattern: None });
            },
            b"sc" | b"scn" | b"SC" | b"SCN" => {
                let stroke = word[0] == b'S';
                let space = if stroke { &self.state.stroke } else { &self.state.fill }.space.clone();
                let values: Vec<f64> = held.iter().filter_map(Value::number).collect();
                let ink = match (held.last().and_then(Value::name), &*space) {
                    (Some(name), _) => { let own = match &*space { Space::Pattern(Some(own)) => Some(own.look(&values)), _ => None }; let value = self.resource(resources, "Pattern", name); Ink { pattern: self.pattern(&value, own), look: 0, space } }
                    _ => Ink { look: space.look(&values), pattern: None, space },
                };
                self.ink(stroke, ink);
            }
            b"sh" => if let Some(name) = held.first().and_then(Value::name) { let value = self.resource(resources, "Shading", name); self.shade(&value); },
            b"ri" | b"i" => {}

            // Texts.
            b"BT" => (self.text, self.line) = (Matrix::SAME, Matrix::SAME),
            b"ET" => self.cut_by_text(),
            b"Tc" => self.state.text.chars = n(0),
            b"Tw" => self.state.text.words = n(0),
            b"Tz" => self.state.text.stretch = n(0) / 100.0,
            b"TL" => self.state.text.leading = n(0),
            b"Ts" => self.state.text.rise = n(0),
            b"Tr" => self.state.text.mode = (n(0) as i64).clamp(0, 7) as u8,
            b"Tf" => if let Some(name) = held.first().and_then(Value::name) { self.state.text.face = self.face(resources, name); self.state.text.size = n(1); },
            b"Td" => self.next_line(n(0), n(1)),
            b"TD" => { self.state.text.leading = -n(1); self.next_line(n(0), n(1)); }
            b"Tm" => if all(6) { (self.text, self.line) = (six(), six()); },
            b"T*" => { let leading = self.state.text.leading; self.next_line(0.0, -leading); }
            b"Tj" => if let Some(text) = held.first().and_then(Value::text) { self.show(text, resources); },
            b"'" => { let leading = self.state.text.leading; self.next_line(0.0, -leading); if let Some(text) = held.first().and_then(Value::text) { self.show(text, resources); } }
            b"\"" => { (self.state.text.words, self.state.text.chars) = (n(0), n(1)); let leading = self.state.text.leading; self.next_line(0.0, -leading); if let Some(text) = held.get(2).and_then(Value::text) { self.show(text, resources); } }
            b"TJ" => for one in held.first().and_then(Value::list).unwrap_or(&[]) {
                match one {
                    Value::Text(text) => self.show(text, resources),
                    Value::Number(n) => { let text = &self.state.text; let by = -n / 1000.0 * text.size; let way = if text.face.as_ref().is_some_and(|face| face.is_upright()) { (0.0, by) } else { (by * text.stretch, 0.0) }; self.text = Matrix::moved(way.0, way.1).then(&self.text); }
                    _ => {}
                }
            },

            // Pictures and what is drawn elsewhere.
            b"Do" => if let Some(name) = held.first().and_then(Value::name) { let value = self.resource(resources, "XObject", name); self.object(&value, resources); },
            // The glyph's width; one with a box has no colours of its own.
            b"d1" => self.fixed = true,
            b"BDC" => {
                let own = held.get(1).map(|value| match value.name() { Some(name) => self.resource(resources, "Properties", name), None => value.clone() }).unwrap_or_default();
                let tag = |name: &str| held.first().is_some_and(|tag| tag.is(name));
                let mut mark = Marked { off: tag("OC") && self.is_hidden(&own), aside: tag("Artifact"), said: None };
                if let Some(letters) = &self.letters { mark.said = self.file.value(&own).dict().and_then(|own| self.file.get(own, "ActualText").text().map(|said| (letters.len(), said.into()))); }
                if self.marks.len() < MOST_STATES { self.marks.push(mark); }
            }
            b"BMC" => if self.marks.len() < MOST_STATES { self.marks.push(Marked { aside: held.first().is_some_and(|tag| tag.is("Artifact")), ..Marked::default() }); },
            b"EMC" => if let Some((from, said)) = self.marks.pop().and_then(|mark| mark.said) { self.told(from, &words(&said)); },
            _ => {}
        }
    }

    fn dashes(&mut self, list: &Value, from: f64) {
        let all = numbers(self.file, list);
        self.state.line.dashes = if all.iter().sum::<f64>() > 0.0 { all } else { Vec::new() };
        self.state.line.from = from;
    }

    fn ink(&mut self, stroke: bool, ink: Ink) { if self.fixed { return; } if stroke { self.state.stroke = ink; } else { self.state.fill = ink; } }

    // The entries of a state that has a name (8.4.5).
    fn set(&mut self, value: &Value, resources: &Value) {
        let value = self.file.value(value);
        let Some(dict) = value.dict() else { return };
        let part = |n: f64| (n.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        for (name, value) in &dict.0 {
            let value = self.file.value(value);
            let n = value.number();
            match (&**name, n) {
                (b"LW", Some(n)) => self.state.line.width = n,
                (b"LC", Some(n)) => self.state.line.cap = match n as i64 { 1 => Cap::Round, 2 => Cap::Square, _ => Cap::Butt },
                (b"LJ", Some(n)) => self.state.line.join = match n as i64 { 1 => Join::Round, 2 => Join::Bevel, _ => Join::Miter },
                (b"ML", Some(n)) => self.state.line.miter = n.max(1.0),
                (b"CA", Some(n)) => self.state.stroke_part = part(n),
                (b"ca", Some(n)) => self.state.fill_part = part(n),
                (b"D", _) => if let Some([list, from]) = value.list() { let from = self.file.value(from).number().unwrap_or(0.0); self.dashes(&list.clone(), from); },
                (b"Font", _) => if let Some([font, size]) = value.list() { let size = self.file.value(size).number().unwrap_or(0.0); self.state.text.face = self.read_face(font); self.state.text.size = size; },
                // Of several the first that is known.
                (b"BM", _) => self.state.blend = match &value { Value::List(list) => list.iter().find_map(|one| Blend::named(self.file.value(one).name()?)), one => one.name().and_then(Blend::named) }.unwrap_or(Blend::Normal),
                (b"SMask", _) if self.letters.is_none() => self.state.soft = match value.dict() { Some(dict) => self.soft(&dict.clone(), resources), None => None },
                _ => {}
            }
        }
    }

    // What a group drawn here would depend on; None: on something that is not compared.
    fn same(&self) -> Option<Same> {
        let state = &self.state;
        if state.fill.pattern.is_some() || state.stroke.pattern.is_some() || self.fixed { return None; }
        let text = &state.text;
        Some(Same { matrix: state.matrix, area: state.clip.area, looks: [state.fill.look, state.stroke.look], line: state.line.clone(), face: text.face.as_ref().map_or(0, |face| face.id), sizes: [text.size, text.chars, text.words, text.stretch, text.leading, text.rise], mode: text.mode })
    }

    // What a group drawn aside lets through (11.6.5.2).
    fn soft(&mut self, dict: &Dict, resources: &Value) -> Option<Rc<Cover>> {
        let same = self.same();
        if let Some(kept) = same.as_ref().and_then(|same| self.masks.iter().find(|kept| kept.1 == *same && kept.0 == *dict)) { return Some(kept.2.clone()); }
        let cover = Rc::new(self.mask_of(dict, resources)?);
        if let Some(same) = same {
            while !self.masks.is_empty() && (self.masks.len() >= KEPT || self.masks.iter().map(|kept| kept.2.parts.len()).sum::<usize>() + cover.parts.len() > KEPT_DOTS) { self.masks.remove(0); }
            self.masks.push((dict.clone(), same, cover.clone()));
        }
        Some(cover)
    }

    fn mask_of(&mut self, dict: &Dict, resources: &Value) -> Option<Cover> {
        let group = self.file.get(dict, "G");
        let stream = group.stream()?.clone();
        let light = !self.file.get(dict, "S").is("Alpha");
        let area = self.state.clip.area;
        // By light: what is not drawn has the light of a colour that is told, black by itself.
        let space = self.file.get(&stream.dict, "Group").dict().and_then(|own| Space::new(self.file, own.get("CS"))).unwrap_or_else(|| Rc::new(Space::Gray));
        let under = if light { let told = numbers(self.file, dict.get("BC")); 0xFF00_0000 | space.look(&if told.is_empty() { space.first() } else { told }) } else { 0 };
        let by = Some(self.file.get(dict, "TR")).filter(|value| value.dict().is_some()).and_then(|value| Function::new(self.file, &value));
        let layer = self.aside(area, under, |painter| {
            (painter.state.soft, painter.state.fill_part, painter.state.stroke_part, painter.state.blend, painter.state.clip.cover) = (None, 255, 255, Blend::Normal, None);
            painter.form(&stream, resources, false);
        })?;
        let table: Vec<u8> = (0..256).map(|n| by.as_ref().map_or(n as u8, |by| (by.of(&[n as f64 / 255.0]).first().copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect();
        // Where nothing was painted most masks let nothing through.
        let outside = if light { (((under >> 16 & 255) * 77 + (under >> 8 & 255) * 151 + (under & 255) * 28 + 128) >> 8) as usize } else { 0 };
        let area = if table[outside] == 0 { let used = layer.used; if used[0] >= used[2] || used[1] >= used[3] { [area[0], area[1], area[0], area[1]] } else { used } } else { layer.area };
        let mut parts = Vec::with_capacity((area[2] - area[0]) as usize * (area[3] - area[1]) as usize);
        for y in area[1]..area[3] { parts.extend(layer.row(y)[(area[0] - layer.area[0]) as usize..][..(area[2] - area[0]) as usize].iter().map(|&dot| table[if light { ((dot >> 16 & 255) * 77 + (dot >> 8 & 255) * 151 + (dot & 255) * 28 + 128) >> 8 } else { dot >> 24 } as usize])); }
        Some(Cover { area, parts })
    }

    // Draws something on dots of its own.
    fn aside(&mut self, area: [i32; 4], first: u32, draw: impl FnOnce(&mut Self)) -> Option<Layer> {
        if area[0] >= area[2] || area[1] >= area[3] || self.open.len() >= DEEPEST || self.steps > MOST_STEPS { return None; }
        let dots = (area[2] - area[0]) as usize * (area[3] - area[1]) as usize;
        if self.held + dots > ASIDE { self.lacks("groups within one another that take too much memory"); return None; }
        self.held += dots;
        self.steps += dots / 64;
        let below = core::mem::replace(&mut self.layer, Layer::new(area, first));
        let (state, path, marks, text) = (self.state.clone(), core::mem::take(&mut self.path), core::mem::take(&mut self.marks), (self.text, self.line));
        let (cuts, cutting) = (self.cuts.take(), self.cutting.take());
        self.state.clip.cut(area);
        draw(self);
        self.held -= dots;
        (self.state, self.path, self.marks, (self.text, self.line), self.cuts, self.cutting) = (state, path, marks, text, cuts, cutting);
        Some(core::mem::replace(&mut self.layer, below))
    }

    fn fill(&mut self, rule: Rule) {
        if self.path.is_empty() || !self.is_shown() { return; }
        self.raster.again(pixels());
        let path = core::mem::take(&mut self.path);
        // Something thinner than a dot is seen as one.
        match path.as_rectangle(&self.state.matrix) {
            Some(r) if r[2] - r[0] < 1.0 || r[3] - r[1] < 1.0 => {
                let wide = |a: f64, b: f64| if b - a < 1.0 { let from = floor((a + b) / 2.0); (from, from + 1.0) } else { (a, b) };
                let ((a, c), (b, d)) = (wide(r[0], r[2]), wide(r[1], r[3]));
                let mut thin = Path::default();
                thin.rectangle(a, b, c - a, d - b);
                thin.fill(&Matrix::SAME, &mut self.raster);
            }
            _ => path.fill(&self.state.matrix, &mut self.raster),
        }
        self.path = path;
        self.paint(rule, false);
    }

    fn stroke(&mut self) {
        if self.path.is_empty() || !self.is_shown() { return; }
        self.raster.again(pixels());
        self.state.line.draw(&self.path, &self.state.matrix, &mut self.raster);
        self.paint(Rule::NonZero, true);
    }

    // The end of an outline: it may cut what comes after it.
    fn done(&mut self) {
        // No outline at all cuts nothing.
        if let Some(rule) = self.cuts.take().filter(|_| !self.path.steps.is_empty()) {
            match self.path.as_rectangle(&self.state.matrix) {
                // The dots that a level box touches are let through whole, as a page's pictures side by side want.
                Some([a, b, c, d]) => { let far = |n: f64| n.clamp(-1e6, 1e6); self.state.clip.cut([floor(far(a) + 0.02) as i32, floor(far(b) + 0.02) as i32, ceil(far(c) - 0.02) as i32, ceil(far(d) - 0.02) as i32]); }
                // Letters that no whole shape lets through are few: the box around it is near enough.
                None if self.letters.is_some() => { let far = |n: f64| n.clamp(-1e6, 1e6); let [a, b, c, d] = self.path.around(&self.state.matrix); self.state.clip.cut([floor(far(a)) as i32, floor(far(b)) as i32, ceil(far(c)) as i32, ceil(far(d)) as i32]); }
                None => { self.raster.again(pixels()); self.path.fill(&self.state.matrix, &mut self.raster); let raster = core::mem::replace(&mut self.raster, Raster::new(pixels())); self.cut(&raster, rule); self.raster = raster; }
            }
        }
        self.path.steps.clear();
    }

    // Lets through only what is in a shape.
    fn cut(&mut self, raster: &Raster, rule: Rule) {
        let clip = &mut self.state.clip;
        clip.cut(raster.bounds());
        if clip.is_empty() { return; }
        let area = clip.area;
        let wide = (area[2] - area[0]) as usize;
        let mut parts = alloc::vec![0u8; wide * (area[3] - area[1]) as usize];
        raster.sweep(area, rule, &mut self.sweep, &mut |y, x, own| {
            let row = &mut parts[(y - area[1]) as usize * wide + (x - area[0]) as usize..][..own.len()];
            row.copy_from_slice(own);
        });
        if let Some(cover) = &clip.cover { for (line, row) in parts.chunks_mut(wide).enumerate() { times(cover, area[1] + line as i32, area[0], row); } }
        clip.cover = Some(Rc::new(Cover { area, parts }));
    }

    // Paints what the raster has with the ink of fillings or of lines.
    fn paint(&mut self, rule: Rule, stroke: bool) {
        let mut raster = core::mem::replace(&mut self.raster, Raster::new(pixels()));
        self.paint_with(&mut raster, rule, stroke);
        self.raster = raster;
    }

    fn paint_with(&mut self, raster: &mut Raster, rule: Rule, stroke: bool) {
        let (own, clip) = (raster.bounds(), self.state.clip.area);
        let area = [own[0].max(clip[0]), own[1].max(clip[1]), own[2].min(clip[2]), own[3].min(clip[3])];
        if area[0] >= area[2] || area[1] >= area[3] { return; }
        let ink = if stroke { &self.state.stroke } else { &self.state.fill }.clone();
        if !ink.space.is_seen() { return; }
        let filling = match &ink.pattern { Some(pattern) => match self.filling(pattern, area) { Some(layer) => Some(layer), None => return }, None if matches!(*ink.space, Space::Pattern(_)) => return, None => None };
        let mut sweep = core::mem::take(&mut self.sweep);
        let (state, layer) = (&self.state, &mut self.layer);
        let part = if stroke { state.stroke_part } else { state.fill_part };
        let simple = state.clip.cover.is_none() && state.soft.is_none() && part == 255;
        let mut parts = Vec::new();
        raster.sweep(area, rule, &mut sweep, &mut |y, x, own| {
            let own = if simple { own } else { parts.clear(); parts.extend_from_slice(own); cut_row(state, part, y, x, &mut parts); &parts[..] };
            match &filling {
                None if state.blend == Blend::Normal => layer.fill(y, x, own, ink.look),
                None => layer.paint(y, x, own, state.blend, &mut |_| ink.look | 0xFF00_0000),
                Some(filling) => { let row = filling.row(y); layer.paint(y, x, own, state.blend, &mut |x| row[(x - filling.area[0]) as usize]); }
            }
        });
        self.sweep = sweep;
    }

    fn pattern(&mut self, value: &Value, own: Option<u32>) -> Option<Pattern> {
        let value = self.file.value(value);
        let dict = value.dict()?;
        match (self.file.get(dict, "PatternType").whole()?, &value) {
            (1, Value::Stream(stream)) => Some(Pattern::Tiles(stream.clone(), self.base, if self.file.get(dict, "PaintType").whole() == Some(2) { Some(own.unwrap_or(0)) } else { None })),
            (2, _) => { let matrix = numbers(self.file, dict.get("Matrix")).try_into().map_or(Matrix::SAME, Matrix).then(&self.base); let shade = Shade::new(self.file, dict.get("Shading"), &matrix); if shade.is_none() { self.lacks("a shading"); } shade.map(|shade| Pattern::Shade(Rc::new(shade))) }
            _ => None,
        }
    }

    // The dots of a pattern in a box.
    fn filling(&mut self, pattern: &Pattern, area: [i32; 4]) -> Option<Layer> {
        match pattern {
            Pattern::Shade(shade) => { let mut layer = Layer::new(area, 0); shade.draw(&mut layer, true); Some(layer) }
            Pattern::Tiles(stream, base, own) => self.tiles(&stream.clone(), base, *own, area),
        }
    }

    // Tiles side by side (8.7.3).
    fn tiles(&mut self, stream: &Rc<Stream>, base: &Matrix, own: Option<u32>, area: [i32; 4]) -> Option<Layer> {
        let (file, dict) = (self.file, &stream.dict);
        let matrix = numbers(file, dict.get("Matrix")).try_into().map_or(Matrix::SAME, Matrix).then(base);
        let around = four(file, &file.get(dict, "BBox"))?;
        let step = |name: &str, own: f64| file.get(dict, name).number().map(f64::abs).filter(|&n| n > 0.0).unwrap_or(own);
        let (across, up) = (step("XStep", around[2] - around[0]), step("YStep", around[3] - around[1]));
        let back = matrix.back()?;
        // Which tiles touch the box.
        let seen = back.around([area[0] as f64, area[1] as f64, area[2] as f64, area[3] as f64]);
        let (first, last) = ((floor((seen[0] - around[2]) / across) + 1.0, floor((seen[1] - around[3]) / up) + 1.0), (ceil((seen[2] - around[0]) / across) - 1.0, ceil((seen[3] - around[1]) / up) - 1.0));
        let count = (last.0 - first.0 + 1.0).max(0.0) * (last.1 - first.1 + 1.0).max(0.0);
        let data = file.unpacked(stream, MOST_BYTES).data;
        let resources = file.get(dict, "Resources");
        let draw = |painter: &mut Self, matrix: Matrix| {
            let black = Ink { space: Rc::new(Space::Gray), look: own.unwrap_or(0), pattern: None };
            let base = core::mem::replace(&mut painter.base, matrix);
            let fixed = core::mem::replace(&mut painter.fixed, own.is_some());
            let state = painter.state.clone();
            painter.state = State { matrix, fill: black.clone(), stroke: black, line: Line::default(), fill_part: 255, stroke_part: 255, blend: Blend::Normal, soft: None, ..state.clone() };
            painter.path.rectangle(around[0], around[1], around[2] - around[0], around[3] - around[1]);
            painter.cuts = Some(Rule::NonZero);
            painter.done();
            painter.run(stream.at, &data, &resources);
            (painter.state, painter.base, painter.fixed) = (state, base, fixed);
        };
        if count <= 9.0 {
            return self.aside(area, 0, |painter| {
                painter.state.clip = Clip { area, cover: None };
                for y in 0..(last.1 - first.1 + 1.0).max(0.0) as usize { for x in 0..(last.0 - first.0 + 1.0).max(0.0) as usize { draw(painter, Matrix::moved((first.0 + x as f64) * across, (first.1 + y as f64) * up).then(&matrix)); } }
            });
        }
        // Of many one is drawn, on as many dots as it takes, and the others are taken from it.
        let length = |x: f64, y: f64| { let (x, y) = matrix.way(x, y); mind::voice::math::sqrt(x * x + y * y) };
        let (wide, high) = (ceil(length(across, 0.0)).clamp(1.0, 2048.0), ceil(length(0.0, up)).clamp(1.0, 2048.0));
        let to = Matrix([wide / across, 0.0, 0.0, high / up, -around[0] * wide / across, -around[1] * high / up]);
        let own = [0, 0, wide as i32, high as i32];
        let cell = self.aside(area, 0, |painter| {
            painter.layer = Layer::new(own, 0);
            painter.state.clip = Clip { area: own, cover: None };
            // One that is larger than its step lies over its neighbours.
            let (more_x, more_y) = ((ceil((around[2] - around[0]) / across) as i32 - 1).clamp(0, 3), (ceil((around[3] - around[1]) / up) as i32 - 1).clamp(0, 3));
            for y in -more_y..=0 { for x in -more_x..=0 { draw(painter, Matrix::moved(x as f64 * across, y as f64 * up).then(&to)); } }
        })?;
        let mut layer = Layer::new(area, 0);
        layer.used = area;
        let from = back.then(&to).0;
        let (dx, dy, wide, high) = (fixed(from[0], PART), fixed(from[1], PART), wide as i64, high as i64);
        let across = layer.wide();
        for (line, row) in layer.pixels.chunks_mut(across.max(1)).enumerate() {
            let (x, y) = (area[0] as f64 + 0.5, area[1] as f64 + line as f64 + 0.5);
            let (mut u, mut v) = (fixed(from[0] * x + from[2] * y + from[4], PART), fixed(from[1] * x + from[3] * y + from[5], PART));
            for dot in row { *dot = cell.pixels[((v >> 16).rem_euclid(high) * wide + (u >> 16).rem_euclid(wide)) as usize]; u += dx; v += dy; }
        }
        Some(layer)
    }

    // Paints all that is let through with a shading.
    fn shade(&mut self, value: &Value) {
        if !self.is_shown() { return; }
        let Some(shade) = Shade::new(self.file, value, &self.state.matrix) else { self.lacks("a shading"); return };
        let area = self.state.clip.area;
        let mut layer = Layer::new(area, 0);
        shade.draw(&mut layer, false);
        let state = &self.state;
        self.layer.lay(&layer, &state.clip, state.soft.as_deref(), state.fill_part, state.blend);
    }

    fn face(&mut self, resources: &Value, name: &[u8]) -> Option<Rc<Face>> { let value = self.resource(resources, "Font", name); self.read_face(&value) }

    fn read_face(&mut self, value: &Value) -> Option<Rc<Face>> {
        let number = value.object();
        if let Some(face) = number.and_then(|number| self.store.faces.get(&number)) { return Some(face.clone()); }
        let own = self.file.value(value);
        let dict = own.dict()?;
        self.store.count += 1;
        let face = Rc::new(Face::new(self.file, dict, self.store.count));
        // A file of very many fonts, or of large ones, keeps the last.
        if self.store.faces.len() >= FACES || self.store.faces.values().map(|face| face.size()).sum::<usize>() + face.size() > FACES_HELD { self.store.faces.clear(); }
        if let Some(number) = number { self.store.faces.insert(number, face.clone()); }
        Some(face)
    }

    fn next_line(&mut self, x: f64, y: f64) { self.line = Matrix::moved(x, y).then(&self.line); self.text = self.line; }

    // Shows a text in the font that is set.
    fn show(&mut self, text: &[u8], resources: &Value) {
        let Some(face) = self.state.text.face.clone() else { return };
        let mut all = Vec::with_capacity(text.len());
        face.signs(text, &mut |sign| all.push(sign));
        let shown = self.is_shown();
        for sign in all {
            let own = &self.state.text;
            let (size, stretch, rise) = (own.size, own.stretch, own.rise);
            if self.letters.is_some() { if shown { self.gather(&face, &sign); } }
            else if shown && sign.glyph.is_some() {
                let matrix = Matrix([size * stretch, 0.0, 0.0, size, sign.from.0 * size * stretch, sign.from.1 * size + rise]).then(&self.text).then(&self.state.matrix);
                if face.drawing().is_some() { self.drawn(&face, sign, &matrix, resources); } else { self.letter(&face, sign.glyph.unwrap_or(0), &matrix); }
            }
            let own = &self.state.text;
            let by = sign.wide * size + own.chars + if sign.blank { own.words } else { 0.0 };
            let way = if face.is_upright() { (0.0, by) } else { (by * stretch, 0.0) };
            self.text = Matrix::moved(way.0, way.1).then(&self.text);
        }
    }

    fn letter(&mut self, face: &Rc<Face>, glyph: u32, matrix: &Matrix) {
        let mode = self.state.text.mode;
        let place = face.matrix(glyph).then(matrix);
        if mode & 3 == 3 && mode < 4 { return; }
        // Letters that are filled and small are drawn once and kept.
        if mode == 0 && self.state.fill.pattern.is_none() && self.mask(face, glyph, &place) { return; }
        let mut path = Path::default();
        face.outline(glyph, &mut Steps(&mut path));
        if path.is_empty() { return; }
        if matches!(mode, 0 | 2 | 4 | 6) { self.raster.again(pixels()); path.fill(&place, &mut self.raster); self.paint(Rule::NonZero, false); }
        if matches!(mode, 1 | 2 | 5 | 6) {
            // The pen has the page's units: the outline is taken into them.
            if let Some(back) = self.state.matrix.back() {
                let to = place.then(&back);
                let mut own = Path::default();
                for step in &path.steps { use mind::outline::Step::*; match *step { Move(x, y) => { let p = to.at(x, y); own.move_to(p.0, p.1); } Line(x, y) => { let p = to.at(x, y); own.line_to(p.0, p.1); } Curve(c) => { let (a, b, d) = (to.at(c[0], c[1]), to.at(c[2], c[3]), to.at(c[4], c[5])); own.curve_to([a.0, a.1, b.0, b.1, d.0, d.1]); } Close => own.close() } }
                self.raster.again(pixels());
                self.state.line.draw(&own, &self.state.matrix, &mut self.raster);
                self.paint(Rule::NonZero, true);
            }
        }
        if mode >= 4 { let cutting = self.cutting.get_or_insert_with(|| Raster::new(pixels())); if path.steps.len() < MOST_PATH { path.fill(&place, cutting); } }
    }

    // Paints a letter by its dots, drawn now or before; `false`: it is too large for that.
    fn mask(&mut self, face: &Rc<Face>, glyph: u32, place: &Matrix) -> bool {
        let [a, b, c, d, x, y] = place.0;
        let level = b == 0.0 && c == 0.0;
        // A level text stands on whole dots; across it, and in any other way, at quarters of them.
        let quarter = |n: f64| { let n = floor(n * 4.0 + 0.5); let whole = floor(n / 4.0); (whole as i32, (n - whole * 4.0) as u8) };
        if !(x.abs() < 1e6 && y.abs() < 1e6) { return true; }
        let ((left, across), (top, down)) = (quarter(x), if level { (floor(y + 0.5) as i32, 0) } else { quarter(y) });
        let key = (face.id, glyph, [a, b, c, d].map(|n| (n * 4_194_304.0).clamp(-2e9, 2e9) as i32), across | down << 2);
        let mask = match self.store.letters.get(&key) {
            Some(mask) => mask.clone(),
            None => {
                self.raster.again(pixels());
                let own = Matrix([a, b, c, d, across as f64 / 4.0, down as f64 / 4.0]);
                let mut path = Path::default();
                face.outline(glyph, &mut Steps(&mut path));
                path.fill(&own, &mut self.raster);
                let Some(mask) = self.raster.fill(LETTER, LETTER, Rule::NonZero) else { return false };
                let mask = Rc::new(mask);
                if self.store.held + mask.cover.len() > HELD { self.store.letters.clear(); self.store.held = 0; }
                self.store.held += mask.cover.len() + 64;
                self.store.letters.insert(key, mask.clone());
                mask
            }
        };
        if !self.state.fill.space.is_seen() { return true; }
        let (state, layer) = (&self.state, &mut self.layer);
        let clip = state.clip.area;
        let (x, y) = (left + mask.left, top + mask.top);
        let simple = state.clip.cover.is_none() && state.soft.is_none() && state.fill_part == 255;
        let (from, to) = (x.max(clip[0]), (x + mask.width as i32).min(clip[2]));
        if from >= to { return true; }
        let mut parts = Vec::new();
        for line in y.max(clip[1])..(y + mask.height as i32).min(clip[3]) {
            let own = &mask.cover[(line - y) as usize * mask.width + (from - x) as usize..][..(to - from) as usize];
            let own = if simple { own } else { parts.clear(); parts.extend_from_slice(own); cut_row(state, state.fill_part, line, from, &mut parts); &parts[..] };
            if state.blend == Blend::Normal { layer.fill(line, from, own, state.fill.look); } else { layer.paint(line, from, own, state.blend, &mut |_| state.fill.look | 0xFF00_0000); }
        }
        true
    }

    // Keeps the characters of a code, those of several side by side in its width.
    fn gather(&mut self, face: &Face, sign: &Sign) {
        let own = &self.state.text;
        let place = Matrix([own.size * own.stretch, 0.0, 0.0, own.size, 0.0, own.rise]).then(&self.text).then(&self.state.matrix);
        let high = face.high();
        // A text from top to bottom is one turned to the right, its line through the middle of its signs.
        let (at, along, up) = if face.is_upright() { (place.at(-0.35 * high, 0.0), place.way(0.0, sign.wide), place.way(high, 0.0)) } else { (place.at(0.0, 0.0), place.way(sign.wide, 0.0), place.way(0.0, high)) };
        let [left, top, right, bottom] = self.state.clip.area.map(|n| n as f64);
        let (x, y) = (at.0 + along.0 / 2.0 + up.0 / 4.0, at.1 + along.1 / 2.0 + up.1 / 4.0);
        if !(left - 1.0..=right + 1.0).contains(&x) || !(top - 1.0..=bottom + 1.0).contains(&y) { return; }
        let Some(letters) = &mut self.letters else { return };
        let looks = face.looks | if self.marks.iter().any(|mark| mark.aside) { ASIDE_TEXT } else { 0 };
        let mut each = |c: char, nth: usize, count: usize| {
            let part = |n: f64| (n / count as f64) as f32;
            let along = (part(along.0), part(along.1));
            if letters.len() < LETTERS { letters.push(Letter { c, at: (at.0 as f32 + along.0 * nth as f32, at.1 as f32 + along.1 * nth as f32), along, up: (up.0 as f32, up.1 as f32), looks }); }
        };
        face.characters(sign.code, &mut |text| match text {
            Some(text) => { let count = text.chars().count(); for (nth, c) in text.chars().enumerate() { each(c, nth, count); } }
            // What is drawn and has no name is still something.
            None => if sign.blank { each(' ', 0, 1); } else if sign.glyph.is_some() && sign.wide != 0.0 { each('\u{FFFD}', 0, 1); },
        });
    }

    // What the letters from one on are said to be (14.9.4): the characters told take their places.
    fn told(&mut self, from: usize, said: &str) {
        let Some(letters) = &mut self.letters else { return };
        let Some((&first, &last)) = letters.get(from..).and_then(|own| Some((own.first()?, own.last()?))) else { return };
        let count = said.chars().count();
        if count == 0 { letters.truncate(from); return; }
        // Letters of several lines stay as they are.
        let end = (last.at.0 + last.along.0, last.at.1 + last.along.1);
        let (x, y) = (end.0 - first.at.0, end.1 - first.at.1);
        let (long, high) = (first.along.0.abs() + first.along.1.abs(), first.up.0.abs() + first.up.1.abs());
        if (x * first.along.1 - y * first.along.0).abs() > long * high || count > 4 * (letters.len() - from) + 8 { return; }
        letters.truncate(from);
        let along = (x / count as f32, y / count as f32);
        for (nth, c) in said.chars().enumerate() { if letters.len() < LETTERS { letters.push(Letter { c, at: (first.at.0 + along.0 * nth as f32, first.at.1 + along.1 * nth as f32), along, ..first }); } }
    }

    // A letter that is drawn as a page is (9.6.5).
    fn drawn(&mut self, face: &Rc<Face>, sign: Sign, matrix: &Matrix, resources: &Value) {
        let Some(own) = face.drawing() else { return };
        let Some(Some(stream)) = own.glyphs.get(sign.code as usize) else { return };
        if self.state.text.mode == 3 { return; }
        let data = self.file.unpacked(stream, MOST_BYTES).data;
        let (state, text, line, fixed) = (self.state.clone(), self.text, self.line, self.fixed);
        let path = core::mem::take(&mut self.path);
        self.state.matrix = own.matrix.then(matrix);
        // Lines are of the same colour as fillings.
        self.state.stroke = self.state.fill.clone();
        self.state.text.mode = 0;
        let own = if own.resources.is_null() { resources.clone() } else { own.resources.clone() };
        self.run(stream.at, &data, &own);
        (self.state, self.text, self.line, self.fixed, self.path) = (state, text, line, fixed, path);
    }

    fn cut_by_text(&mut self) { if let Some(raster) = self.cutting.take() { self.cut(&raster, Rule::NonZero); } }

    // Something that is drawn by its name: a picture, or a drawing within this one.
    fn object(&mut self, value: &Value, resources: &Value) {
        if !self.is_shown() { return; }
        let number = value.object().unwrap_or(0);
        let value = self.file.value(value);
        let Some(stream) = value.stream() else { return };
        if self.is_hidden(stream.dict.get("OC")) { return; }
        match self.file.get(&stream.dict, "Subtype").name() {
            Some(b"Image") if self.letters.is_some() => {}
            Some(b"Image") => {
                let shown = self.taken();
                let key = (number, shown.0, shown.1);
                let known = self.store.pictures.iter().find(|one| number != 0 && one.0 == key).map(|one| one.1.clone());
                let picture = match known {
                    Some(picture) => picture,
                    None => match picture::read(self.file, &stream.dict, filter::picture(self.file, stream, picture::BYTES), &|value| self.space(resources, value), shown, self.wanted) {
                        Ok(picture) => { let picture = Rc::new(picture); self.keep(key, &picture); picture }
                        Err(picture::STOPPED) => { self.stopped = true; return; }
                        Err(why) => { self.lacks(why); return; }
                    },
                };
                self.picture(&picture);
            }
            Some(b"Form") | None => { let stream = stream.clone(); self.form(&stream, resources, true); }
            _ => {}
        }
    }

    fn keep(&mut self, key: (u32, usize, usize), picture: &Rc<Picture>) {
        let all = &mut self.store.pictures;
        if key.0 == 0 || picture.dots.len() > PICTURES / 2 { return; }
        all.push((key, picture.clone()));
        while all.iter().map(|one| one.1.dots.len()).sum::<usize>() > PICTURES { all.remove(0); }
    }

    // Where a picture is put: one that is level takes whole dots, so that no line is seen between two of them and each dot of
    // it has one of the page.
    fn seat(&self) -> (Matrix, Option<[f64; 4]>) {
        let own = self.state.matrix;
        if !own.is_square() { return (own, None); }
        let around = own.around([0.0, 0.0, 1.0, 1.0]);
        let (x, y) = (floor(around[0] + 0.05), floor(around[1] + 0.05));
        let whole = [x, y, ceil(around[2] - 0.05).max(x + 1.0), ceil(around[3] - 0.05).max(y + 1.0)];
        let (wide, high) = (around[2] - around[0], around[3] - around[1]);
        if wide <= 0.0 || high <= 0.0 { return (own, Some(whole)); }
        let by = ((whole[2] - x) / wide, (whole[3] - y) / high);
        (own.then(&Matrix([by.0, 0.0, 0.0, by.1, x - around[0] * by.0, y - around[1] * by.1])), Some(whole))
    }

    // How many dots a picture takes across and down.
    fn taken(&self) -> (usize, usize) {
        let seat = self.seat().0;
        let length = |(x, y): (f64, f64)| ceil(mind::voice::math::sqrt(x * x + y * y) - 0.01).clamp(1.0, 20_000.0) as usize;
        (length(seat.way(1.0, 0.0)), length(seat.way(0.0, 1.0)))
    }

    // A drawing within a drawing (8.10); one that is a group is joined to what is below it as a whole (11.6.6).
    fn form(&mut self, stream: &Rc<Stream>, resources: &Value, joined: bool) {
        let (file, dict) = (self.file, &stream.dict);
        let state = self.state.clone();
        self.state.matrix = numbers(file, dict.get("Matrix")).try_into().map_or(Matrix::SAME, Matrix).then(&self.state.matrix);
        // Patterns in it are placed as it is (8.7.3.1).
        let base = core::mem::replace(&mut self.base, self.state.matrix);
        let path = core::mem::take(&mut self.path);
        if let Some(around) = four(file, &file.get(dict, "BBox")) { self.path.rectangle(around[0], around[1], around[2] - around[0], around[3] - around[1]); self.cuts = Some(Rule::NonZero); self.done(); }
        let own = if dict.get("Resources").is_null() { resources.clone() } else { self.gathered(dict.get("Resources")) };
        let group = file.get(dict, "Group");
        let group = group.dict().filter(|group| file.get(group, "S").is("Transparency"));
        // A whole that covers what is below it as its parts do needs no dots of its own.
        let whole = joined && self.letters.is_none() && group.is_some_and(|group| state.fill_part != 255 || state.blend != Blend::Normal || state.soft.is_some() || file.get(group, "I").truth() == Some(true) && self.blends(&own));
        if !self.state.clip.is_empty() {
            let data = file.unpacked(stream, MOST_BYTES).data;
            let (text, line) = (self.text, self.line);
            if whole {
                let (area, same) = (self.state.clip.area, self.same());
                let kept = same.as_ref().and_then(|same| self.groups.iter().find(|kept| kept.0 == stream.at && kept.1 == *same)).map(|kept| kept.2.clone());
                let layer = match kept {
                    Some(layer) => Some(layer),
                    None => {
                        let layer = self.aside(area, 0, |painter| {
                            (painter.state.soft, painter.state.fill_part, painter.state.stroke_part, painter.state.blend, painter.state.clip.cover) = (None, 255, 255, Blend::Normal, None);
                            painter.run(stream.at, &data, &own);
                        }).map(|layer| Rc::new(layer.cut()));
                        if let (Some(layer), Some(same)) = (&layer, same) {
                            while !self.groups.is_empty() && (self.groups.len() >= KEPT || self.groups.iter().map(|kept| kept.2.pixels.len()).sum::<usize>() + layer.pixels.len() > KEPT_DOTS) { self.groups.remove(0); }
                            self.groups.push((stream.at, same, layer.clone()));
                        }
                        layer
                    }
                };
                if let Some(layer) = layer { let own = &self.state; self.layer.lay(&layer, &own.clip, own.soft.as_deref(), own.fill_part, own.blend); }
            } else { self.run(stream.at, &data, &own); }
            (self.text, self.line) = (text, line);
        }
        (self.state, self.path, self.base) = (state, path, base);
    }

    // Whether anything in these resources joins otherwise than by lying over.
    fn blends(&self, resources: &Value) -> bool {
        let all = resources.dict().map(|dict| self.file.get(dict, "ExtGState")).unwrap_or_default();
        all.dict().is_some_and(|all| all.0.iter().any(|entry| self.file.value(&entry.1).dict().is_some_and(|own| { let how = self.file.get(own, "BM"); !how.is_null() && !how.is("Normal") && !how.is("Compatible") })))
    }

    // Paints a picture on the square of 1 by 1 that the matrix places (8.9.5).
    fn picture(&mut self, picture: &Picture) {
        let (own, whole) = self.seat();
        let Some(back) = own.back() else { return };
        let clip = self.state.clip.area;
        let mut raster = Raster::new(pixels());
        let mut path = Path::default();
        if let Some(whole) = whole { path.rectangle(whole[0], whole[1], whole[2] - whole[0], whole[3] - whole[1]); path.fill(&Matrix::SAME, &mut raster); } else { path.rectangle(0.0, 0.0, 1.0, 1.0); path.fill(&own, &mut raster); }
        let bounds = raster.bounds();
        let area = [bounds[0].max(clip[0]), bounds[1].max(clip[1]), bounds[2].min(clip[2]), bounds[3].min(clip[3])];
        if area[0] >= area[2] || area[1] >= area[3] { return; }
        let ink = self.state.fill.clone();
        let filling = if picture.stencil { if !ink.space.is_seen() { return; } match &ink.pattern { Some(pattern) => match self.filling(pattern, area) { Some(layer) => Some(layer), None => return }, None => None } } else { None };
        // From dots of the page to dots of the picture, whose first row is at the top.
        let to = |wide: usize, high: usize| back.then(&Matrix([wide as f64, 0.0, 0.0, -(high as f64), 0.0, high as f64]));
        let look = Taken::new(to(picture.wide, picture.high), picture.wide, picture.high);
        let soft = picture.soft.as_ref().map(|soft| (Taken::new(to(soft.wide, soft.high), soft.wide, soft.high), soft));
        let mut sweep = core::mem::take(&mut self.sweep);
        let (state, layer) = (&self.state, &mut self.layer);
        let simple = state.clip.cover.is_none() && state.soft.is_none() && state.fill_part == 255;
        let mut parts = Vec::new();
        raster.sweep(area, Rule::NonZero, &mut sweep, &mut |y, x, covered| {
            let covered = if simple { covered } else { parts.clear(); parts.extend_from_slice(covered); cut_row(state, state.fill_part, y, x, &mut parts); &parts[..] };
            let mut at = look.row(x, y);
            let mut through = soft.as_ref().map(|(taken, soft)| (taken.row(x, y), taken, *soft));
            let filled = filling.as_ref().map(|filling| (filling.row(y), filling.area[0]));
            layer.paint_all(y, x, covered, state.blend, &mut |x| {
                let mut dot = look.next(&mut at, &picture.dots);
                if picture.stencil { let own = filled.as_ref().map_or(ink.look | 0xFF00_0000, |(row, from)| row[(x - from) as usize]); dot = (super::layer::mul((dot >> 24) as u8, (own >> 24) as u8) as u32) << 24 | own & 0xFF_FFFF; }
                if let Some((at, taken, soft)) = &mut through { let own = taken.next_part(at, &soft.parts); dot = (super::layer::mul((dot >> 24) as u8, own) as u32) << 24 | dot & 0xFF_FFFF; }
                dot
            });
        });
        self.sweep = sweep;
    }

    // A picture whose bytes are among what the page is drawn by (8.9.7).
    fn within(&mut self, reader: &mut Reader, resources: &Value) {
        let mut dict = Dict::default();
        loop {
            match reader.token() {
                Some(Token::Name(name)) => if let Some(Ok(value)) = reader.value() { dict.0.push((name, value)); },
                Some(Token::Word(b"ID")) => break,
                None => return,
                _ => {}
            }
        }
        reader.at = (reader.at + 1).min(reader.data.len());
        let rest = &reader.data[reader.at..];
        let of = |long: &str, short: &str| { let value = dict.get(long); if value.is_null() { dict.get(short).clone() } else { value.clone() } };
        let ways: Vec<Value> = match of("Filter", "F") { Value::List(list) => list.to_vec(), Value::Null => Vec::new(), one => alloc::vec![one] };
        let said: Vec<Value> = match of("DecodeParms", "DP") { Value::List(list) => list.to_vec(), Value::Null => Vec::new(), one => alloc::vec![one] };
        // Of a picture that is not packed the length is known; the end of others is looked for.
        let own = ways.is_empty().then(|| {
            let bits = if of("ImageMask", "IM").truth() == Some(true) { 1 } else { of("BitsPerComponent", "BPC").count()? * self.space(resources, &of("ColorSpace", "CS"))?.count() };
            Some((of("Width", "W").count()?.checked_mul(bits)?.div_ceil(8)).checked_mul(of("Height", "H").count()?)?)
        }).flatten().filter(|&len| len <= rest.len());
        let ended = |at: usize| rest[at..].starts_with(b"EI") && (at == 0 || blank(rest[at - 1]) || own.is_some()) && rest.get(at + 2).is_none_or(|&b| blank(b) || b == b'Q');
        // After the mark come words, not bytes of the picture.
        let words = |at: usize| rest[at + 2..].iter().take(12).all(|&b| matches!(b, b'\t' | b'\n' | b'\r' | 0x0C | 0x20..=0x7E | 0));
        let from = own.unwrap_or(0);
        let end = (from..rest.len().saturating_sub(1)).find(|&at| ended(at) && words(at)).unwrap_or(rest.len());
        let data = rest[..own.unwrap_or(end)].to_vec();
        reader.at = (reader.at + end + 2).min(reader.data.len());
        if !self.is_shown() || self.letters.is_some() { return; }
        let data = if ways.is_empty() { Unpacked { data, left: None, whole: true } } else { apply(self.file, data, &ways, &said, picture::BYTES, true) };
        match picture::read(self.file, &dict, data, &|value| self.space(resources, value), self.taken(), self.wanted) { Ok(picture) => self.picture(&picture), Err(picture::STOPPED) => self.stopped = true, Err(why) => self.lacks(why) }
    }

    // What notes and fields on the page look like (12.5.5): the file brings that along.
    fn notes(&mut self, page: &Page) {
        let file = self.file;
        let list = file.get(&page.dict, "Annots");
        for note in list.list().unwrap_or(&[]).iter().take(4096) {
            if self.stopped { return; }
            let note = file.value(note);
            let Some(dict) = note.dict() else { continue };
            // Hidden, or not to be seen on a screen.
            if file.get(dict, "F").whole().unwrap_or(0) & (2 | 32) != 0 || file.get(dict, "Subtype").is("Popup") || self.is_hidden(dict.get("OC")) { continue; }
            let looks = file.get(dict, "AP");
            let Some(mut look) = looks.dict().map(|looks| file.get(looks, "N")) else { if file.get(dict, "Subtype").is("Link") { self.edge(dict); } continue };
            // One of several, by the state it is in.
            if let Value::Dict(all) = &look { let state = file.get(dict, "AS"); look = state.name().and_then(|name| core::str::from_utf8(name).ok()).map(|name| file.get(all, name)).unwrap_or_default(); }
            let (Value::Stream(stream), Some(place)) = (&look, four(file, &file.get(dict, "Rect"))) else { continue };
            let Some(around) = four(file, &file.get(&stream.dict, "BBox")) else { continue };
            let own: Matrix = numbers(file, stream.dict.get("Matrix")).try_into().map_or(Matrix::SAME, Matrix);
            let from = own.around(around);
            if !(from[2] - from[0] > 0.0 && from[3] - from[1] > 0.0) { continue; }
            let (x, y) = ((place[2] - place[0]) / (from[2] - from[0]), (place[3] - place[1]) / (from[3] - from[1]));
            let state = self.state.clone();
            self.state.matrix = Matrix([x, 0.0, 0.0, y, place[0] - from[0] * x, place[1] - from[1] * y]).then(&self.state.matrix);
            let stream = stream.clone();
            self.form(&stream, &Value::Null, true);
            self.state = state;
        }
    }

    // The box around a link, where the file asks for one (12.5.4): programs draw none when it says nothing.
    fn edge(&mut self, dict: &Dict) {
        let file = self.file;
        let (own, old) = (file.get(dict, "BS"), file.get(dict, "Border"));
        let (width, dashes, under) = match (own.dict(), old.list()) {
            (Some(own), _) => {
                let style = file.get(own, "S");
                let dashes = if style.is("D") { let said = file.get(own, "D"); if said.list().is_some() { said } else { Value::List(alloc::vec![Value::Number(3.0)].into()) } } else { Value::Null };
                (file.get(own, "W").number().unwrap_or(1.0), dashes, style.is("U"))
            }
            (None, Some(all)) => (all.get(2).and_then(|n| file.value(n).number()).unwrap_or(1.0), all.get(3).map(|list| file.value(list)).unwrap_or_default(), false),
            _ => return,
        };
        let Some(place) = four(file, &file.get(dict, "Rect")) else { return };
        let colour = file.get(dict, "C");
        let said = numbers(file, &colour);
        let space = match (colour.list(), said.len()) { (None, _) | (_, 1) => Space::Gray, (_, 3) => Space::Rgb, (_, 4) => Space::Cmyk, _ => return };
        if !(width > 0.0 && width < 1000.0) { return; }
        let state = self.state.clone();
        self.state.stroke = Ink { look: space.look(if said.is_empty() { &[0.0] } else { &said }), space: Rc::new(space), pattern: None };
        self.state.line = Line { width, ..Line::default() };
        self.dashes(&dashes, 0.0);
        let half = width / 2.0;
        self.path.steps.clear();
        if under { self.path.move_to(place[0], place[1] + half); self.path.line_to(place[2], place[1] + half); } else { self.path.rectangle(place[0] + half, place[1] + half, (place[2] - place[0] - width).max(0.0), (place[3] - place[1] - width).max(0.0)); }
        self.stroke();
        self.path.steps.clear();
        self.state = state;
    }
}

// Takes from a row what is cut off, let through by a mask, and seen through.
fn cut_row(state: &State, part: u8, y: i32, x: i32, parts: &mut [u8]) {
    state.clip.row(y, x, parts);
    if let Some(soft) = &state.soft { times(soft, y, x, parts); }
    if part != 255 { for own in parts { *own = super::layer::mul(*own, part); } }
}

struct Steps<'a>(&'a mut Path);
impl mind::opentype::Pen for Steps<'_> {
    fn move_to(&mut self, x: i32, y: i32) { self.0.move_to(x as f64, y as f64); }
    fn line_to(&mut self, x: i32, y: i32) { self.0.line_to(x as f64, y as f64); }
    fn quad_to(&mut self, a: i32, b: i32, x: i32, y: i32) {
        let (from, a, b, x, y) = (self.0.at, a as f64, b as f64, x as f64, y as f64);
        self.0.curve_to([(from.0 + 2.0 * a) / 3.0, (from.1 + 2.0 * b) / 3.0, (x + 2.0 * a) / 3.0, (y + 2.0 * b) / 3.0, x, y]);
    }
    fn curve_to(&mut self, a: i32, b: i32, c: i32, d: i32, x: i32, y: i32) { self.0.curve_to([a as f64, b as f64, c as f64, d as f64, x as f64, y as f64]); }
    fn close(&mut self) { self.0.close(); }
}

// Where the dots of a page lie among those of a picture, in 16 bits of fraction.
struct Taken { by: [f64; 6], step: (i64, i64), wide: i64, high: i64, /** Whether a dot is taken between four of them: not of a picture that is made much larger. */ smooth: bool }

impl Taken {
    fn new(matrix: Matrix, wide: usize, high: usize) -> Self {
        let m = matrix.0;
        let step = (fixed(m[0], PART), fixed(m[1], PART));
        let larger = matrix.size().abs();
        Self { by: m, step, wide: wide as i64, high: high as i64, smooth: larger > 0.04 && (larger - 1.0).abs() > 1e-6 }
    }
    fn row(&self, x: i32, y: i32) -> (i64, i64) {
        let (x, y, m) = (x as f64 + 0.5, y as f64 + 0.5, &self.by);
        let middle = if self.smooth { 32768 } else { 0 };
        (fixed(m[0] * x + m[2] * y + m[4], PART) - middle, fixed(m[1] * x + m[3] * y + m[5], PART) - middle)
    }
    fn near(&self, at: (i64, i64)) -> usize { ((at.1 >> 16).clamp(0, self.high - 1) * self.wide + (at.0 >> 16).clamp(0, self.wide - 1)) as usize }
    fn next(&self, at: &mut (i64, i64), dots: &[u32]) -> u32 {
        let here = *at;
        *at = (at.0 + self.step.0, at.1 + self.step.1);
        if !self.smooth { return dots[self.near(here)]; }
        let own = [(0, 0), (65536, 0), (0, 65536), (65536, 65536)].map(|(x, y)| dots[self.near((here.0 + x, here.1 + y))]);
        if own[0] == own[1] && own[0] == own[2] && own[0] == own[3] { return own[0]; }
        let (x, y) = ((here.0 >> 8 & 255) as u32, (here.1 >> 8 & 255) as u32);
        let parts = [(256 - x) * (256 - y), x * (256 - y), (256 - x) * y, x * y];
        let of = |shift: u32| own.iter().zip(parts).map(|(dot, part)| (dot >> shift & 255) * part).sum::<u32>() + 32768 >> 16;
        of(24) << 24 | of(16) << 16 | of(8) << 8 | of(0)
    }
    fn next_part(&self, at: &mut (i64, i64), parts: &[u8]) -> u8 {
        let here = *at;
        *at = (at.0 + self.step.0, at.1 + self.step.1);
        if !self.smooth { return parts[self.near(here)]; }
        let own = [(0, 0), (65536, 0), (0, 65536), (65536, 65536)].map(|(x, y)| parts[self.near((here.0 + x, here.1 + y))] as u32);
        let (x, y) = ((here.0 >> 8 & 255) as u32, (here.1 >> 8 & 255) as u32);
        ((own[0] * (256 - x) * (256 - y) + own[1] * x * (256 - y) + own[2] * (256 - x) * y + own[3] * x * y + 32768) >> 16) as u8
    }
}
