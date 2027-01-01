//! Pages drawn into a PDF file (258-APP-0343): under the words what stands behind and beside them, then the words, each part
//! of them marked with the paragraph, the link or the picture it is of, which is how a reader finds its way without the
//! page's look. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::file::{decimal, words, File};
use super::letters::{width, Letters, CELL};
use super::pictures::Picture;
use super::tree::Tree;
use crate::doc::*;
use crate::figure::{Figure, Inside, Words};
use crate::hypertext::{harmless, plain};
use crate::pages::around::{joined, Reach, Rounds};
use crate::pages::figures::Laid;
use crate::pages::flow::{Piece, Sign, Signed, What};
use crate::pages::paging::Page;
use crate::pages::tabs::{signs, Tab};
use crate::pages::text::{Dress, Line, Shown, Text};
use crate::pages::{lead, readable, Setting, Style, BAR, INK, NUMBER, POINT};
use crate::pose::Pose;
use crate::walls::{Drawn, Stroke, USUAL};
use crate::stops::Lead;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::faces::{Fonts, Set, Shape, Way, PIXEL};

/// How thick the lines of tables are, in hundredths of a point.
const THIN: i64 = 50;

/// A length told in points.
fn points(n: i32) -> String { decimal((n as i64 * 100 + POINT as i64 / 2).div_euclid(POINT as i64), 2) }

/// A colour to fill with, and one to draw lines with.
pub(super) fn fill(colour: u32) -> String { ink(colour, ["g", "rg"]) }
pub(super) fn stroke(colour: u32) -> String { ink(colour, ["G", "RG"]) }
fn ink(colour: u32, [grey, own]: [&str; 2]) -> String {
    let [_, r, g, b] = colour.to_be_bytes().map(|c| decimal((c as i64 * 1000 + 127) / 255, 3));
    if r == g && g == b { format!("{g} {grey}\n") } else { format!("{r} {g} {b} {own}\n") }
}

/// Where the pictures of a document come from, and what is known of each.
pub struct Pictures<'a> { pub known: BTreeMap<&'a str, Picture>, pub load: &'a dyn Fn(&str) -> Option<Vec<u8>> }

/// A place that links and the list of headings lead to.
pub struct Spot { pub page: u32, /** How far above the sheet's lower edge. */ pub up: i32 }

/// A length as the file says it, in points.
pub fn side(n: i32) -> String { decimal((n as i64 * 100 + POINT as i64 / 2) / POINT as i64, 2) }

/// What letters are set in: a font, or a font of shapes with how wide its cell is made, and how high if it joins those above
/// and below it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Font { Own(u8, bool), Cells { nth: usize, wide: i32, joins: bool } }

/// Letters that are shown at once.
struct Run { font: Font, dress: Dress, size: u16, up: i32, x: i32, /** How far it reached, in thousandths. */ pen: i64, end: i32, shown: String, open: bool }

/// A page as it is being drawn; `y` goes down from its top.
struct Canvas { number: u32, high: i32, /** Boxes under the words: x, y, how wide, how high, the colour. */ boxes: Vec<(i32, i32, i32, i32, u32)>, lines: String, /** Lines of tables that say how they are. */ rules: String, /** What fills the ways of tabs. */ leads: String, /** What is behind the cell that is drawn. */ ground: Option<u32>, over: String, /** Pictures over the words, and behind them. */ front: String, behind: String, /** What is open in it: an element, or none for what is of no part of the text. */ mark: Option<Option<u32>>, texts: bool, ink: Option<u32>, font: Option<(Font, u16)>, elements: Vec<u32>, notes: Vec<u32>, shown: BTreeSet<u32>, /** How much of what is behind them figures cover that do not cover all. */ clear: BTreeSet<u8>, /** It is a part of a figure, whose marks are around all of it. */ held: bool }

impl Canvas {
    fn new(number: u32, high: i32) -> Self { Self { number, high, boxes: Vec::new(), lines: String::new(), rules: String::new(), leads: String::new(), ground: None, over: String::new(), front: String::new(), behind: String::new(), mark: None, texts: false, ink: None, font: None, elements: Vec::new(), notes: Vec::new(), shown: BTreeSet::new(), clear: BTreeSet::new(), held: false } }
    /// A line of a table.
    fn rule(&mut self, [x0, y0, x1, y1]: [i32; 4], line: Stroke, ends: Reach) {
        if line.thick == 0 { return; }
        let ([r, g, b], thick) = (line.ink, i32::from(line.thick) * POINT / 8);
        let (colour, wide) = if line == USUAL { (BAR, decimal(THIN, 2)) } else { (u32::from_be_bytes([0, r, g, b]), points(thick)) };
        // Whole lines reach over their corners by half their thickness.
        let dash = match line.drawn { Drawn::Solid | Drawn::Double => String::from("[] 0 d 2 J"), Drawn::Dotted => format!("[{0} {0}] 0 d 0 J", points(thick)), Drawn::Dashed => format!("[{} {}] 0 d 0 J", points(thick * 3), points(thick * 2)) };
        self.rules.push_str(&format!("{}{wide} w {dash}\n", stroke(colour)));
        let high = self.high;
        for (nth, aside) in if line.drawn == Drawn::Double { &[-1, 1][..] } else { &[0][..] }.iter().enumerate() {
            let [first, last] = ends[nth];
            let [x0, y0, x1, y1] = if y0 == y1 { [x0 - first, y0 + aside * thick, x1 + last, y1 + aside * thick] } else { [x0 + aside * thick, y0 - first, x1 + aside * thick, y1 + last] };
            self.rules.push_str(&format!("{} {} m {} {} l S\n", points(x0), points(high - y0), points(x1), points(high - y1)));
        }
    }
    fn fill(&mut self, x: i32, y: i32, wide: i32, high: i32, colour: u32) {
        if wide <= 0 || high <= 0 { return; }
        // One that goes on below or beside another makes it longer: there is no seam between them.
        for one in self.boxes.iter_mut().rev().take(12) {
            if one.4 != colour { continue; }
            if (one.0, one.2, one.1 + one.3) == (x, wide, y) { one.3 += high; return; }
            if (one.1, one.3, one.0 + one.2) == (y, high, x) { one.2 += wide; return; }
        }
        self.boxes.push((x, y, wide, high, colour));
    }
    // What follows is of `element`, and is letters or not.
    fn marked(&mut self, element: Option<(&str, u32)>, texts: bool) -> Option<u32> {
        let of = element.map(|(_, number)| number);
        let same = self.mark == Some(of);
        if same && self.texts == texts { return None; }
        if self.texts { self.over.push_str("ET\n"); }
        let mut own = None;
        if !same {
            if self.mark.is_some() && !self.held { self.over.push_str("EMC\n"); }
            match element {
                Some((tag, number)) => { let id = self.elements.len() as u32; self.over.push_str(&format!("/{tag}<</MCID {id}>>BDC\n")); self.elements.push(number); own = Some(id); }
                None => if !self.held { self.over.push_str("/Artifact BMC\n"); },
            }
            self.mark = Some(of);
        }
        if texts { self.over.push_str("BT\n"); }
        self.texts = texts;
        own
    }
    // What follows is drawn over all that stands on the page, or behind it; the same once more: among it again.
    fn turned(&mut self, depth: i32) {
        // The letters and the colour of one are none of the other's.
        if depth != 0 { self.ends(); core::mem::swap(&mut self.over, if depth > 0 { &mut self.front } else { &mut self.behind }); (self.ink, self.font) = (None, None); }
    }
    // What stands behind the words and beside them, none of which is read out.
    fn under(&mut self) -> String {
        let (boxes, lines, rules, leads) = (core::mem::take(&mut self.boxes), core::mem::take(&mut self.lines), core::mem::take(&mut self.rules), core::mem::take(&mut self.leads));
        let mut under = String::new();
        if boxes.is_empty() && lines.is_empty() && rules.is_empty() && leads.is_empty() { return under; }
        if !self.held { under.push_str("/Artifact BMC\n"); }
        let mut colour = None;
        for (x, y, wide, high, own) in &boxes {
            if colour != Some(own) { under.push_str(&fill(*own)); colour = Some(own); }
            under.push_str(&format!("{} {} {} {} re f\n", points(*x), points(self.high - y - high), points(*wide), points(*high)));
        }
        if !lines.is_empty() { under.push_str(&format!("{} w {} G\n{lines}S\n", decimal(THIN, 2), decimal((BAR & 255) as i64 * 1000 / 255, 3))); }
        if !rules.is_empty() { under.push_str(&rules); under.push_str("[] 0 d 0 J\n"); }
        under.push_str(&leads);
        if !leads.is_empty() { under.push_str("[] 0 d\n"); }
        if !self.held { under.push_str("EMC\n"); }
        under
    }
    fn ends(&mut self) { if self.texts { self.over.push_str("ET\n"); } if self.mark.is_some() && !self.held { self.over.push_str("EMC\n"); } (self.mark, self.texts) = (None, false); }
}

// The lines around paragraphs and what is behind these.
fn rounds<'p>(to: &mut Canvas, left: i32, top: i32, pieces: impl Iterator<Item = ([i32; 2], &'p Piece)>) {
    let all = Rounds::of(pieces);
    for ([x, y, wide, high], ground) in all.grounds { to.fill(left + x, top + y, wide, high, ground); }
    for ([x0, y0, x1, y1], line, ends) in joined(all.lines) { to.rule([left + x0, top + y0, left + x1, top + y1], line, ends); }
}

pub struct Drawing<'a, 'f> { pub set: &'a Setting<'a>, pub fonts: Fonts, pub file: File<'f>, pub letters: Letters, /** The list of the fonts. */ pub list: u32, pub pictures: Pictures<'a>, placed: BTreeMap<&'a str, u32>, pub tree: Tree, /** The first ones of these paragraphs are looked for. */ pub wanted: BTreeSet<usize>, pub spots: BTreeMap<usize, Spot>, pub pages: Vec<u32>, /** What holds a hundred pages each. */ pub holders: Vec<u32>, /** Whether pages have numbers. */ pub numbered: bool }

impl<'a, 'f> Drawing<'a, 'f> {
    pub fn new(set: &'a Setting<'a>, mut file: File<'f>, pictures: Pictures<'a>, wanted: BTreeSet<usize>, numbered: bool) -> Self {
        let list = file.number();
        Self { set, fonts: Fonts::new(), file, letters: Letters::default(), list, pictures, placed: BTreeMap::new(), tree: Tree::default(), wanted, spots: BTreeMap::new(), pages: Vec::new(), holders: Vec::new(), numbered }
    }

    pub fn page(&mut self, page: &Page) -> Result<(), String> {
        let sheet = page.sheet;
        let mut to = Canvas::new(self.file.number(), sheet.height);
        for part in [&page.pieces, &page.notes] { rounds(&mut to, sheet.left, page.top, part.iter().map(|put| ([put.x, put.y], &put.piece))); }
        rounds(&mut to, sheet.left, 0, page.ends.iter().map(|(y, piece)| ([0, *y], piece)));
        for put in &page.pieces { self.piece(&mut to, sheet.left + put.x, page.top + put.y, &put.piece, put.again)?; }
        for bar in &page.bars { to.fill(sheet.left + bar.x, page.top + bar.y, bar.wide, bar.high, bar.ink); }
        for put in &page.notes { self.piece(&mut to, sheet.left + put.x, page.top + put.y, &put.piece, false)?; }
        // What stands in the margins is no part of the text that is read out.
        for (y, piece) in &page.ends { self.piece(&mut to, sheet.left, *y, piece, true)?; }
        if let Some(down) = sheet.number().filter(|_| self.numbered && page.counted(self.set)) {
            let (text, way) = (format!("{}", page.number), Way { size: NUMBER, ..Style::body(self.set.document).way() });
            let chars: Vec<char> = text.chars().collect();
            let wide = self.fonts.set(&chars, &|_| way).1;
            self.words(&mut to, &chars, (way, INK), (sheet.width - wide) / 2, down, None);
        }
        to.ends();
        let under = to.under();
        if self.pages.len() % 100 == 0 { let holder = self.file.number(); self.holders.push(holder); }
        let contents = self.file.number();
        self.file.stream(contents, "", &[to.behind.as_bytes(), under.as_bytes(), to.over.as_bytes(), to.front.as_bytes()])?;
        let mut more = String::new();
        if !to.shown.is_empty() { more.push_str("/XObject<<"); for number in &to.shown { more.push_str(&format!("/P{number} {number} 0 R")); } more.push_str(">>"); }
        if !to.clear.is_empty() { more.push_str("/ExtGState<<"); for part in &to.clear { let there = decimal(i64::from(*part) * 1000 / 255, 3); more.push_str(&format!("/T{part}<</ca {there}/CA {there}>>")); } more.push_str(">>"); }
        let mut entries = String::new();
        if !to.notes.is_empty() { entries.push_str("/Annots["); for number in &to.notes { entries.push_str(&format!("{number} 0 R ")); } entries.push_str("]/Tabs/S"); }
        if !to.elements.is_empty() {
            let all: String = to.elements.iter().map(|number| format!("{number} 0 R ")).collect();
            let list = self.file.new_object(&format!("[{}]", all.trim_end()))?;
            entries.push_str(&format!("/StructParents {}", self.tree.parent(list)));
        }
        // The other sheets are as the list of all pages says.
        if sheet != self.set.sheet { more.push_str(">>/MediaBox[0 0 "); more.push_str(&format!("{} {}]", side(sheet.width), side(sheet.height))); } else { more.push_str(">>"); }
        let holder = self.holders.last().copied().unwrap_or(0);
        self.file.object(to.number, &format!("<</Type/Page/Parent {holder} 0 R/Resources<</Font {} 0 R{more}/Contents {contents} 0 R{entries}>>", self.list))?;
        self.pages.push(to.number);
        Ok(())
    }

    fn piece(&mut self, to: &mut Canvas, left: i32, y: i32, piece: &Piece, again: bool) -> Result<(), String> {
        for side in &piece.sides { to.fill(left + side.x, y, side.wide, piece.high, side.colour); }
        let line = match &piece.what { What::Line { text, nth, .. } => text.lines[*nth].up, _ => Style::body(self.set.document).up };
        for sign in &piece.signs { self.sign(to, left, y + line, sign, again); }
        match &piece.what {
            What::Space | What::Edge(_) | What::Page | What::Column => {}
            What::Rule { x, wide, .. } => to.fill(left + x, y + piece.high / 2, *wide, POINT * 3 / 4, BAR),
            What::Line { text, nth, x } => {
                if *nth == 0 && !again && self.wanted.contains(&text.paragraph) { self.spots.entry(text.paragraph).or_insert(Spot { page: to.number, up: to.high - (y - POINT * 6).max(0) }); }
                if *nth == 0 { for picture in text.pictures.iter().filter(|picture| picture.aside()) {
                    // One over the words, or behind them, is drawn apart from them.
                    let depth = if picture.over() { 1 } else if picture.behind() { -1 } else { 0 };
                    to.turned(depth);
                    let done = self.float(to, text, picture, (left + x + picture.x, picture.top(y)), again);
                    to.turned(depth);
                    done?;
                } }
                let around = to.ground;
                to.ground = piece.round.as_ref().and_then(|round| round.ground).or(around);
                self.line(to, text, &text.lines[*nth], left + x, y + text.lines[*nth].up, again)?;
                to.ground = around;
            }
            What::Rows(band) => {
              for ([x0, y0, x1, y1], line, ends) in joined(band.ruled().collect()) { to.rule([left + x0, y + y0, left + x1, y + y1], line, ends); }
              for cell in &band.cells {
                let (down, high) = band.span(cell);
                if let Some(behind) = cell.behind { to.fill(left + cell.x, y + down, cell.wide, high, behind); }
                if band.lines.is_none() { to.lines.push_str(&format!("{} {} {} {} re\n", points(left + cell.x), points(to.high - y - down - high), points(cell.wide), points(high))); }
                let around = to.ground;
                to.ground = cell.behind.or(around);
                rounds(to, left, y + down, cell.placed().map(|(y, piece)| ([0, y], piece)));
                for (own, piece) in cell.placed() { self.piece(to, left, y + down + own, piece, again)?; }
                to.ground = around;
              }
            }
        }
        Ok(())
    }

    // A picture that is none of the words, or a box with its own: what is behind these comes after all that was drawn before.
    fn float(&mut self, to: &mut Canvas, text: &Text, picture: &Shown, (x, y): (i32, i32), again: bool) -> Result<(), String> {
        let Some(piece) = text.inside(picture) else { return self.picture(to, text, picture, (x, y + picture.high), again) };
        to.ends();
        let mut own = Canvas { over: core::mem::take(&mut to.over), boxes: core::mem::take(&mut to.boxes), lines: core::mem::take(&mut to.lines), rules: core::mem::take(&mut to.rules), leads: core::mem::take(&mut to.leads), ground: to.ground.take(), ..Canvas::new(to.number, to.high) };
        (to.ink, to.font) = (None, None);
        let done = self.piece(to, x, y, piece, again);
        to.ends();
        let under = to.under();
        own.over.push_str(&under);
        own.over.push_str(&to.over);
        (to.over, to.boxes, to.lines, to.rules, to.leads, to.ground, to.ink, to.font) = (own.over, own.boxes, own.lines, own.rules, own.leads, own.ground, None, None);
        done
    }

    fn sign(&mut self, to: &mut Canvas, left: i32, y: i32, sign: &Signed, again: bool) {
        let body = Style::body(self.set.document);
        let mut way = sign.way;
        let (mut up, x) = (0, left + sign.x);
        let chars: Vec<char> = match &sign.sign {
            Sign::Bullet(ch) => alloc::vec![*ch],
            Sign::Box(ticked) => alloc::vec![if *ticked { '☑' } else { '☐' }],
            Sign::Number(text) => text.chars().collect(),
            Sign::Note(text) => { (way.size, up) = (way.size * 5 / 8, way.size as i32 * PIXEL * 27 / 100); text.chars().collect() }
        };
        let element = if again { None } else { Some(self.tree.sign(sign.of, &mut self.file)) };
        let ink = readable(body.ink, to.ground);
        self.words(to, &chars, (way, ink), x, y - up, element.map(|number| ("Lbl", number)));
        if element.is_some() { self.tree.marks_sign(sign.of, to.number, to.elements.len() as u32 - 1); }
    }

    // Some words by themselves.
    fn words(&mut self, to: &mut Canvas, chars: &[char], (way, ink): (Way, u32), x: i32, y: i32, element: Option<(&str, u32)>) {
        let sets = self.fonts.set(chars, &|_| way).0;
        let dress = Dress { way, apart: 0, full: way.size, tall: [0; 2], up: 0, ink, behind: None, under: false, struck: false, link: 0 };
        to.marked(element, true);
        let mut run = None;
        for (nth, set) in sets.iter().enumerate() {
            let end = sets[nth + 1..].iter().find(|next| next.at > set.at).map_or(chars.len(), |next| next.at);
            self.glyph(to, &mut run, set, &chars[set.at..end], dress, false, (x, y), (0, 0));
        }
        self.shows(to, run, y, (0, 0));
    }

    // A glyph after those of the run, or in a new one.
    #[allow(clippy::too_many_arguments)]
    fn glyph(&mut self, to: &mut Canvas, run: &mut Option<Run>, set: &Set, text: &[char], dress: Dress, fixed: bool, (x, y): (i32, i32), tall: (i32, i32)) {
        let (font, code, wide) = match set.shape {
            Shape::Nothing => return,
            Shape::Glyph(letters, glyph) => { let code = self.letters.code(letters.font, glyph, text); (Font::Own(letters.font, letters.leant), format!("{code:04X}"), width(self.fonts.font(letters.font), glyph)) }
            Shape::Cell(ch) => {
                let (nth, code) = self.letters.cell(ch);
                // Lines and blocks of a program's text touch one another.
                (Font::Cells { nth, wide: if fixed { set.advance } else { 0 }, joins: fixed && matches!(ch, '\u{2500}'..='\u{259F}') }, format!("{code:02X}"), CELL)
            }
        };
        let dress = Dress { way: Way { size: set.size, ..dress.way }, full: if dress.full == dress.way.size { set.size } else { dress.full }, ..dress };
        if run.as_ref().is_none_or(|run| (run.font, run.dress, run.up) != (font, dress, set.up)) {
            let old = run.replace(Run { font, dress, size: set.size, up: set.up, x: x + set.x, pen: 0, end: 0, shown: String::new(), open: false });
            self.shows(to, old, y, tall);
        }
        let Some(run) = run else { return };
        // The size in thousandths of what lengths are told in; a cell made wider makes its own.
        let size = match font { Font::Cells { wide, .. } if wide > 0 => wide as i64 * 1000 / CELL, _ => set.size as i64 * PIXEL as i64 };
        let off = ((x + set.x - run.x) as i64 * 1000 - run.pen) / size.max(1);
        if off.abs() > 2 {
            if run.open { run.shown.push('>'); run.open = false; }
            run.shown.push_str(&format!("{}", -off));
            run.pen += off * size;
        }
        if !run.open { run.shown.push('<'); run.open = true; }
        run.shown.push_str(&code);
        run.pen += wide * size;
        run.end = x + set.x + set.advance;
    }

    // Shows a run whose line is `y` below the page's top; `tall`: how far the line goes up and down.
    fn shows(&mut self, to: &mut Canvas, run: Option<Run>, y: i32, tall: (i32, i32)) {
        let Some(run) = run else { return };
        let dress = run.dress;
        let stands = y - dress.up - run.up;
        if to.font.is_none_or(|(font, size)| size != run.size || match (font, run.font) { (Font::Own(a, _), Font::Own(b, _)) => a != b, (Font::Cells { nth: a, .. }, Font::Cells { nth: b, .. }) => a != b, _ => true }) {
            let size = decimal(run.size as i64 * 1000 / 16, 3);
            to.over.push_str(&match run.font { Font::Own(nth, _) => format!("/F{nth} {size} Tf\n"), Font::Cells { nth, .. } => format!("/C{nth} {size} Tf\n") });
        }
        to.font = Some((run.font, run.size));
        if to.ink != Some(dress.ink) { to.over.push_str(&fill(dress.ink)); to.ink = Some(dress.ink); }
        let em = run.size as i64 * PIXEL as i64;
        let (matrix, down) = match run.font {
            Font::Own(_, true) => (String::from("1 0 .21875 1"), stands),
            Font::Cells { wide, joins, .. } if wide > 0 => {
                let across = decimal(wide as i64 * 16 * 1000 / (9 * em), 3);
                // From the line's top to its foot: a quarter of the cell is below where letters stand.
                let high = (tall.0 + tall.1) as i64;
                if joins { (format!("{across} 0 0 {}", decimal(high * 8 * 1000 / (9 * em), 3)), y + tall.1 - (high / 4) as i32) } else { (format!("{across} 0 0 1"), stands) }
            }
            _ => (String::from("1 0 0 1"), stands),
        };
        to.over.push_str(&format!("{matrix} {} {} Tm\n[{}{}]TJ\n", points(run.x), points(to.high - down), run.shown, if run.open { ">" } else { "" }));
        // What is behind the letters and under them, or through them.
        let (up, below) = if dress.tall[0] > tall.0 { tall } else { lead(self.of_line(dress)) };
        if let Some(colour) = dress.behind { to.fill(run.x, y - up, run.end - run.x, up + below, colour); }
        let em = dress.full as i64 * PIXEL as i64;
        let thick = (em / 16) as i32;
        if dress.under { to.fill(run.x, stands + (em / 9) as i32, run.end - run.x, thick, dress.ink); }
        if dress.struck { to.fill(run.x, stands - (em * 27 / 100) as i32, run.end - run.x, thick, dress.ink); }
    }
    // The size of the letters beside small ones, which what is behind them is as high as.
    fn of_line(&self, dress: Dress) -> u16 { if dress.up != 0 { dress.full * 8 / 5 } else { dress.full } }

    fn line(&mut self, to: &mut Canvas, text: &Text, line: &Line, x: i32, y: i32, again: bool) -> Result<(), String> {
        let (chars, sets) = text.glyphs(line, &mut self.fonts);
        let x = x + line.x;
        let of = Element { paragraph: text.paragraph, head: text.head, tag: tag_of(self.set.document.paragraphs[text.paragraph].kind), again };
        let (mut run, mut link): (Option<Run>, Option<(Id, i32, i32)>) = (None, None);
        let tall = (line.up, line.down);
        for (nth, set) in sets.iter().enumerate() {
            let at = line.from + set.at;
            let mut dress = text.dress(at.min(line.to.saturating_sub(1)));
            if dress.behind.is_none() { dress.ink = readable(dress.ink, to.ground); }
            // Links are elements of their own.
            if link.map_or(0, |link| link.0) != dress.link {
                self.shows(to, run.take(), y, tall);
                if let Some(link) = link.take() { self.linked(to, text.paragraph, link, y, tall, again)?; }
            }
            let picture = text.pictures.iter().find(|picture| picture.at == at);
            if let Some(tab) = text.tab(at) {
                self.of(to, of, dress.link);
                self.leads(to, tab, dress, x + set.x, y - dress.up);
                // Words with a tab between them are two words for whoever copies them.
                let space = self.fonts.set(&[' '], &|_| dress.way).0;
                if let Some(space) = space.first() { self.glyph(to, &mut run, &Set { at: set.at, x: set.x, advance: set.advance, ..*space }, &[' '], dress, false, (x, y), tall); }
            } else if let Some(picture) = picture {
                if picture.aside() { continue; }
                self.shows(to, run.take(), y, tall);
                self.picture(to, text, picture, (x + set.x, y + picture.y), again)?;
            } else {
                self.of(to, of, dress.link);
                let end = sets[nth + 1..].iter().find(|next| next.at > set.at).map_or(chars.len(), |next| next.at);
                let first = nth == 0 || sets[nth - 1].at < set.at;
                let own = if first { &chars[set.at..end] } else { &[] };
                self.glyph(to, &mut run, set, own, dress, text.fixed, (x, y), tall);
            }
            if dress.link != 0 { let from = link.map_or(x + set.x, |link| link.1); link = Some((dress.link, from, x + set.x + set.advance)); }
        }
        // Words of two lines are two words for whoever copies them.
        if let Some(run) = run.as_mut().filter(|_| line.spaced) {
            if let Font::Own(font, _) = run.font {
                if let Some(glyph) = self.fonts.font(font).glyph(' ') {
                    if !run.open { run.shown.push('<'); run.open = true; }
                    let code = self.letters.code(font, glyph, &[' ']);
                    run.shown.push_str(&format!("{code:04X}"));
                }
            }
        }
        self.shows(to, run, y, tall);
        if let Some(link) = link { self.linked(to, text.paragraph, link, y, tall, again)?; }
        if let (Some(head), Some(last)) = (text.head, sets.last()) { self.leading(to, (text.paragraph, head), [x, y + line.down, x + last.x + last.advance, y - line.up], again)?; }
        Ok(())
    }
    // A line of a list of contents leads to its heading.
    fn leading(&mut self, to: &mut Canvas, (paragraph, head): (usize, usize), [left, foot, right, top]: [i32; 4], again: bool) -> Result<(), String> {
        let Some(one) = self.set.contents.heads.get(head).filter(|_| !to.held) else { return Ok(()) };
        let number = self.file.number();
        let parent = if again { String::new() } else { format!("/StructParent {}", self.tree.leads_entry(paragraph, head, to.number, number, &mut self.file)) };
        self.file.object(number, &format!("<</Type/Annot/Subtype/Link/F 4/Rect[{} {} {} {}]/Border[0 0 0]/Contents{}/Dest(p{}){parent}>>", points(left), points(to.high - foot), points(right), points(to.high - top), words(&one.line()), one.paragraph))?;
        to.notes.push(number);
        Ok(())
    }

    // What fills the way of a tab: as the font's own signs do, but none of the text.
    fn leads(&mut self, to: &mut Canvas, tab: &Tab, dress: Dress, x: i32, y: i32) {
        let em = dress.way.size as i32 * PIXEL;
        let Some(sign) = tab.lead.sign() else { return };
        if tab.lead == Lead::Line { to.fill(x, y + em / 9, tab.wide, em / 16, dress.ink); return; }
        let pitch = self.fonts.width(sign, dress.way);
        let (first, count) = signs(x, x + tab.wide, pitch);
        if count == 0 { return; }
        // Each is in the middle of its room: a round dot, or a stroke that is so long.
        let (thick, up, long) = match tab.lead { Lead::Dashes => (em / 16, em / 4, pitch * 3 / 4), Lead::Middle => (em / 9, em / 4, 0), _ => (em / 9, em / 18, 0) };
        let (from, y) = (first + (pitch - long) / 2, points(to.high - y + up));
        // Where the last one is must not hang on how the numbers were rounded.
        let end = from + (count - 1) * pitch + if long > 0 { long } else { pitch / 2 };
        let fine = |n: i32| decimal(n as i64 * 10_000 / POINT as i64, 4);
        to.leads.push_str(&format!("{}{} w {} J [{} {}] 0 d {} {y} m {} {y} l S\n", stroke(dress.ink), points(thick), i32::from(long == 0), fine(long), fine(pitch - long), points(from), points(end)));
    }

    // What follows is of a paragraph, of a link in it, or of the line it has for a heading.
    fn of(&mut self, to: &mut Canvas, Element { paragraph, head, tag, again }: Element, link: Id) {
        if again { to.marked(None, true); return; }
        if let Some(head) = head {
            let element = self.tree.entry(paragraph, head, &mut self.file);
            if let Some(id) = to.marked(Some(("Link", element)), true) { self.tree.marks_entry(paragraph, head, to.number, id); }
            return;
        }
        let element = if link != 0 { ("Link", self.tree.link(paragraph, link, &mut self.file)) } else { (tag, self.tree.paragraph(paragraph, &mut self.file)) };
        if let Some(id) = to.marked(Some(element), true) { self.tree.marks(paragraph, element.1, to.number, id); }
    }

    // A part of a line that leads somewhere.
    fn linked(&mut self, to: &mut Canvas, paragraph: usize, (link, from, end): (Id, i32, i32), y: i32, tall: (i32, i32), again: bool) -> Result<(), String> {
        // Where words of a figure are on the page, nothing here says.
        if to.held { return Ok(()); }
        let document = self.set.document;
        let (address, title, place) = match document.get(link) {
            Some(Thing::Link { to, title }) => (to, title.clone(), to.strip_prefix('#').map(|name| self.tree.places.get(name))),
            Some(Thing::Refer { to, .. }) => { let place = self.tree.named.get(to); (to, place.and_then(|&nth| document.paragraphs.get(nth)).map_or(String::new(), |p| crate::refers::said(document, p, 0..p.rich.text.len(), true)), Some(place)) }
            _ => return Ok(()),
        };
        let action = match place {
            Some(Some(paragraph)) => format!("/Dest(p{paragraph})"),
            Some(None) => return Ok(()),
            None if harmless(address) && !address.is_empty() => format!("/A<</S/URI/URI{}>>", words(&plain(address))),
            None => return Ok(()),
        };
        let number = self.file.number();
        let mut entries = String::new();
        if !again { entries = format!("/StructParent {}", self.tree.leads(paragraph, link, to.number, number, &mut self.file)); }
        self.file.object(number, &format!("<</Type/Annot/Subtype/Link/F 4/Rect[{} {} {} {}]/Border[0 0 0]/Contents{}{action}{entries}>>",
            points(from), points(to.high - y - tall.1), points(end), points(to.high - y + tall.0), words(if title.is_empty() { address } else { &title })))?;
        to.notes.push(number);
        Ok(())
    }

    // What is drawn next is a figure with these words, or is none of the text.
    fn figure(&mut self, to: &mut Canvas, paragraph: usize, words: &str, [x, foot, wide, high]: [i32; 4], again: bool) {
        if again { to.marked(None, false); return; }
        let place = [x, foot, x + wide, foot + high].map(points).join(" ");
        let element = self.tree.figure(paragraph, words, &place, &mut self.file);
        if let Some(id) = to.marked(Some(("Figure", element)), false) { self.tree.marks_figure(element, to.number, id); }
    }

    fn picture(&mut self, to: &mut Canvas, text: &Text, picture: &Shown, (x, y): (i32, i32), again: bool) -> Result<(), String> {
        let set: &'a Setting<'a> = self.set;
        let (document, id, wide, high) = (set.document, picture.thing, picture.wide, picture.high);
        if let Some(Thing::Kept(Kept { what, words, drawn: Some(figure), .. })) = document.get(id) {
            self.figure(to, text.paragraph, if words.is_empty() { what } else { words }, [x, to.high - y, wide, high], again);
            return self.drawn(to, text, picture, figure, (x, to.high - y + high));
        }
        let Some(Thing::Image { from, words, pose, .. }) = document.get(id) else { return Ok(()) };
        if !self.pictures.known.contains_key(from.as_str()) { return Ok(()); }
        self.figure(to, text.paragraph, words, [x, to.high - y, wide, high], again);
        self.shown(to, from, pose, [x, to.high - y, wide, high], picture.own)
    }

    // Its outlines, and the words and the pictures between them; `x` and `top`: its upper left corner, told from the page's lower one.
    fn drawn(&mut self, to: &mut Canvas, text: &Text, picture: &Shown, figure: &'a Figure, (x, top): (i32, i32)) -> Result<(), String> {
        let scale = figure.scale((picture.wide, picture.high));
        let mut done = 0;
        for (nth, one) in figure.inner.iter().map(Some).chain([None]).enumerate() {
            let until = one.map_or(figure.parts.len(), |one| one.after);
            if until > done { to.over.push_str(&format!("q 1 0 0 1 {} {} cm\n{}Q\n", points(x), points(top), super::figures::drawn(&figure.parts[done..until], scale, &mut to.clear))); }
            done = until;
            let long = |n: i32| (f64::from(n) * scale) as i32;
            match one.map(|one| &one.what) {
                Some(Inside::Words(words)) => if let Some(laid) = text.laid(picture, nth) { self.worded(to, words, laid, (x, top), scale)?; },
                Some(Inside::Picture { from, place, pose }) => {
                    let [left, down, wide, high] = place.map(long);
                    let (w, h) = pose.around((wide as f32, high as f32));
                    let (w, h) = (w as i32, h as i32);
                    self.shown(to, from, pose, [x + left + (wide - w) / 2, top - down - (high + h) / 2, w, h], [wide, high])?;
                }
                None => {}
            }
        }
        Ok(())
    }
    // Words in a figure are drawn by themselves, from the corner of their place on, and that is put where it belongs.
    fn worded(&mut self, to: &mut Canvas, words: &'a Words, laid: &Laid, (x, top): (i32, i32), scale: f64) -> Result<(), String> {
        let set: &'a Setting<'a> = self.set;
        let Some(inner) = set.inner(&words.of) else { return Ok(()) };
        let mut own = Canvas { held: true, ground: words.ground.map(|[r, g, b]| u32::from_be_bytes([0, r, g, b])), ..Canvas::new(to.number, 0) };
        self.set = inner;
        let done = self.piece(&mut own, laid.x, laid.y, &laid.piece, true);
        self.set = set;
        done?;
        own.ends();
        let under = own.under();
        let ((sin, cos), [left, down, wide, high]) = (Pose { turn: words.turn, ..Pose::default() }.sines(), words.place.map(|n| f64::from(n) * scale));
        let (sin, cos) = (f64::from(sin), f64::from(cos));
        let (across, up) = (f64::from(x) + left + (wide - wide * cos + high * sin) / 2.0, f64::from(top) - down - (high - wide * sin - high * cos) / 2.0);
        let part = |n: f64| decimal(mind::outline::floor(n * scale * f64::from(laid.part) * 1e4 + 0.5) as i64, 6);
        to.over.push_str(&format!("q {} {} {} {} {} {} cm\n{}{under}{}{}Q\n", part(cos), part(-sin), part(sin), part(cos), points(across as i32), points(up as i32), own.behind, own.over, own.front));
        to.shown.append(&mut own.shown);
        to.clear.append(&mut own.clear);
        Ok(())
    }

    // A picture of the document in a box, `own`: how wide and how high it is before it is turned.
    fn shown(&mut self, to: &mut Canvas, from: &'a str, pose: &Pose, [x, foot, wide, high]: [i32; 4], own: [i32; 2]) -> Result<(), String> {
        let Some(&known) = self.pictures.known.get(from) else { return Ok(()) };
        let number = match self.placed.get(from) {
            Some(&number) => number,
            None => {
                let number = self.file.number();
                let bytes = (self.pictures.load)(from).ok_or_else(|| format!("{from} cannot be read, or there is no memory for it"))?;
                known.write(&bytes, number, &mut self.file)?;
                self.placed.insert(from, number);
                number
            }
        };
        // One that is cut, mirrored or turned is told from its middle on, as it is itself; no more is seen of it than is left.
        let (mut before, (mut x, mut foot, mut wide, mut high)) = (String::new(), (x, foot, wide, high));
        if !pose.plain() {
            let ((sin, cos), (across, down), [w, h]) = (pose.sines(), pose.left(), own);
            let part = |n: f32| decimal((n * 1e6) as i64, 6);
            let (a, b) = if pose.mirrored { (-cos, sin) } else { (cos, -sin) };
            before = format!("{} {} {} {} {} {} cm ", part(a), part(b), part(sin), part(cos), points(x + wide / 2), points(foot + high / 2));
            if pose.cut != [0; 4] { before.push_str(&format!("{} {} {} {} re W n ", points(-w / 2), points(-h / 2), points(w), points(h))); }
            (wide, high) = ((w as f32 / across) as i32, (h as f32 / down) as i32);
            let away = |side: usize, of: i32| (i64::from(of) * i64::from(pose.cut[side]) / 1000) as i32;
            (x, foot) = (-w / 2 - away(3, wide), -h / 2 - away(2, high));
        }
        // The square of 1 by 1 that a picture fills, mirrored and turned as its camera was.
        let (right, top) = (points(x + wide), points(foot + high));
        let (x, y, w, h) = (points(x), points(foot), points(wide), points(high));
        let less = |n: &str| if n == "0" { String::from("0") } else { format!("-{n}") };
        let turn = known.turn;
        let matrix = match (turn.mirrored, turn.quarters & 3) {
            (false, 0) => format!("{w} 0 0 {h} {x} {y}"), (true, 0) => format!("{} 0 0 {h} {right} {y}", less(&w)),
            (false, 1) => format!("0 {} {w} 0 {x} {top}", less(&h)), (true, 1) => format!("0 {h} {w} 0 {x} {y}"),
            (false, 2) => format!("{} 0 0 {} {right} {top}", less(&w), less(&h)), (true, 2) => format!("{w} 0 0 {} {x} {top}", less(&h)),
            (false, _) => format!("0 {h} {} 0 {right} {y}", less(&w)), (true, _) => format!("0 {} {} 0 {right} {top}", less(&h), less(&w)),
        };
        to.over.push_str(&format!("q {before}{matrix} cm /P{number} Do Q\n"));
        to.shown.insert(number);
        Ok(())
    }
}

// What a line is of; `again`: it was on a page before, and is none of the text here.
#[derive(Clone, Copy)]
struct Element { paragraph: usize, head: Option<usize>, tag: &'static str, again: bool }

/// What the file calls a paragraph of a kind.
pub fn tag_of(kind: Kind) -> &'static str {
    match kind { Kind::Title => "Title", Kind::Heading(..=1) => "H1", Kind::Heading(2) => "H2", Kind::Heading(3) => "H3", Kind::Heading(4) => "H4", Kind::Heading(5) => "H5", Kind::Heading(_) => "H6", Kind::Code => "Code", Kind::Caption => "Caption", _ => "P" }
}
