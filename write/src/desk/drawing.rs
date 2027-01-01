//! Sheets drawn in dots (258-APP-0344): what stands behind and beside the words, the words, what of them is selected, and the
//! cursor; as the PDF file of the document has them. No system calls: tested on the host by tests/write_desk_host.rs.
use super::figures;
use super::pictures::Shelf;
use super::spots::{Caret, Part, Under};
use super::Scale;
use crate::doc::*;
use crate::editing::Place;
use crate::figure::{Figure, Ink, Inside, Words};
use crate::pages::around::{joined, Reach, Rounds};
use crate::pages::figures::Laid;
use crate::pages::flow::{Piece, Sign, Signed, What};
use crate::pages::paging::Page;
use crate::pages::tabs::{signs, Tab};
use crate::pages::text::{Line, Shown, Text};
use crate::pages::{bright, lead, readable, Setting, Style, BAR, INK, LINK, NUMBER, POINT, SHADE};
use crate::pose::Pose;
use crate::walls::{Drawn, Stroke, USUAL};
use crate::stops::Lead;
use alloc::format;
use alloc::vec::Vec;
use mind::faces::{mixed, stretched, Dots, Fonts, Set, Shape, Way, PIXEL};

/// The colours of the paper and of what is around it; those of the text are changed for a dark one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paper { pub night: bool, pub sheet: u32, pub ground: u32, pub edge: u32, pub selected: u32, pub cursor: u32, /** Under a word that is not known. */ pub wrong: u32, /** Behind words with a comment, behind those of the one the cursor is at, and the sign of its place. */ pub said: u32, pub saying: u32, pub spot: u32 }
pub const DAY: Paper = Paper { night: false, sheet: 0xFF_FFFF, ground: 0xC9_CCD1, edge: 0x9A_9FA8, selected: 0xB4_D5FE, cursor: 0, wrong: 0xE0_2020, said: 0xFF_F0B8, saying: 0xFF_DA6E, spot: 0xD0_7A00 };
pub const NIGHT: Paper = Paper { night: true, sheet: 0x1B_2028, ground: 0x0B_0E12, edge: 0x3A_424E, selected: 0x26_4F78, cursor: 0xFF_FFFF, wrong: 0xFF_6B6B, said: 0x4A_4020, saying: 0x6A_551A, spot: 0xF6_AD55 };

/// Where a table has no line, one as pale as this is on the screen alone, by day and by night.
const PALE: [u32; 2] = [0xE6_E8EB, 0x2C_333D];

impl Paper {
    /// A colour of the page as it is on this paper; `behind`: a colour the document has there.
    pub fn colour(&self, colour: u32, behind: Option<u32>) -> u32 {
        if !self.night { return colour; }
        match (colour, behind) {
            (_, Some(_)) => colour,
            (INK, _) => 0xD0_D7DE, (LINK, _) => 0x79_B8FF, (SHADE, _) => 0x2A_313B, (BAR, _) => 0x6E_7681,
            // A dark one is made lighter until it can be read.
            _ => (0..8).map(|part| mixed(colour, 0xFF_FFFF, part * 32)).find(|&colour| bright(colour) >= 110).unwrap_or(0xD0_D7DE),
        }
    }
}

/// What lies under the words, with its colour, as what is selected, and in which part of the page.
pub type Ground = ([i32; 4], u32, Part);

/// What a page is drawn on: `left` and `top` are the sheet's corner among the dots; `wrong`: the words that are not known.
pub struct Easel<'a, 'd> { pub to: &'a mut Dots<'d>, pub fonts: &'a mut Fonts, pub shelf: &'a mut Shelf, pub set: &'a Setting<'a>, pub scale: Scale, pub paper: Paper, pub left: i32, pub top: i32, /** What is behind the cell that is drawn. */ pub ground: Option<u32>, pub grounds: &'a [Ground], pub wrong: &'a [Under], /** Lines that are not there are shown pale, for who changes what stands between them. */ pub bare: bool }

impl Easel<'_, '_> {
    // A box in the lengths of a page: beside or below another one there is no seam.
    fn fill(&mut self, x: i32, y: i32, wide: i32, high: i32, colour: u32) {
        let (x0, x1, y0, y1) = (self.scale.px(x), self.scale.px(x + wide), self.scale.px(y), self.scale.px(y + high));
        self.to.fill(self.left + x0, self.top + y0, x1 - x0, y1 - y0, colour);
    }
    // A line that is always seen.
    fn thin(&mut self, x: i32, y: i32, wide: i32, thick: i32, colour: u32) {
        let (x0, x1) = (self.scale.px(x), self.scale.px(x + wide));
        self.to.fill(self.left + x0, self.top + self.scale.px(y), x1 - x0, self.scale.px(thick).max(1), colour);
    }

    /// The sheet and all that is on it. `numbered`: with its number at the foot.
    pub fn page(&mut self, page: &Page, numbered: bool) {
        let sheet = page.sheet;
        let (wide, high) = (self.scale.px(sheet.width), self.scale.px(sheet.height));
        self.to.fill(self.left - 1, self.top - 1, wide + 2, high + 2, self.paper.edge);
        self.to.fill(self.left, self.top, wide, high, self.paper.sheet);
        self.floats(page, false);
        for under in [true, false] {
            if !under { self.under(&|part| !part.boxed()); }
            for part in [&page.pieces, &page.notes] { self.rounds(sheet.left, page.top, part.iter().map(|put| ([put.x, put.y], &put.piece)), under); }
            self.rounds(sheet.left, 0, page.ends.iter().map(|(y, piece)| ([0, *y], piece)), under);
            for put in page.pieces.iter().chain(&page.notes) { self.piece(sheet.left + put.x, page.top + put.y, &put.piece, under); }
            for (y, piece) in &page.ends { self.piece(sheet.left, *y, piece, under); }
        }
        self.waves(&|part| !part.boxed());
        self.floats(page, true);
        for bar in &page.bars {
            let (x0, x1, y0, y1) = (self.scale.px(sheet.left + bar.x), self.scale.px(sheet.left + bar.x + bar.wide), self.scale.px(page.top + bar.y), self.scale.px(page.top + bar.y + bar.high));
            // As thin as it is, it is always seen.
            let (wide, high) = if bar.wide > bar.high { (x1 - x0, self.scale.px(bar.high).max(1)) } else { (self.scale.px(bar.wide).max(1), y1 - y0) };
            self.to.fill(self.left + x0, self.top + y0, wide, high, self.paper.colour(bar.ink, None));
        }
        if let Some(down) = sheet.number().filter(|_| numbered && page.counted(self.set)) {
            let way = Way { size: NUMBER, ..Style::body(self.set.document).way() };
            let chars: Vec<char> = format!("{}", page.number).chars().collect();
            let wide = self.fonts.set(&chars, &|_| way).1;
            self.words(&chars, way, (sheet.width - wide) / 2, down, INK);
        }
    }

    fn under(&mut self, of: &dyn Fn(Part) -> bool) { for &([x, y, wide, high], colour, part) in self.grounds { if of(part) { self.fill(x, y, wide, high, colour); } } }
    fn waves(&mut self, of: &dyn Fn(Part) -> bool) { for word in self.wrong { if of(word.part) { self.wave(word); } } }

    // A picture that is none of the words, or a box with its own.
    fn float(&mut self, text: &Text, picture: &Shown, x: i32, y: i32) {
        let Some(piece) = text.inside(picture) else { return self.picture(text, picture, x, y) };
        let around = self.ground.take();
        self.piece(x, y, piece, true);
        self.under(&|part| part == Part::Box(picture.thing));
        self.piece(x, y, piece, false);
        self.waves(&|part| part == Part::Box(picture.thing));
        self.ground = around;
    }
    // The pictures of a page that stand over its words, or behind them.
    fn floats(&mut self, page: &Page, over: bool) {
        let left = page.sheet.left;
        for ([x, y], piece) in page.all() { piece.floats(left + x, y, &mut |text, picture, x, y| if if over { picture.over() } else { picture.behind() } { self.float(text, picture, x, y); }); }
    }

    // Under a word that is not known: three dots high at 100, and no thinner than a dot.
    fn wave(&mut self, word: &Under) {
        let dot = (self.scale.0 as i32 / 100).max(1);
        let (from, to) = (self.scale.px(word.from) / dot, self.scale.px(word.to) / dot);
        let top = self.scale.px(word.y + word.size as i32 * PIXEL / 10).max(self.scale.px(word.y) + 1);
        for at in from..to.max(from + 2) { self.to.fill(self.left + at * dot, self.top + top + [0, 1, 2, 1][at as usize % 4] * dot, dot, dot, self.paper.wrong); }
    }

    // The lines around paragraphs, or what is behind these.
    fn rounds<'p>(&mut self, left: i32, top: i32, pieces: impl Iterator<Item = ([i32; 2], &'p Piece)>, under: bool) {
        let all = Rounds::of(pieces);
        if under { for ([x, y, wide, high], ground) in all.grounds { self.fill(left + x, top + y, wide, high, self.paper.colour(ground, Some(ground))); } }
        else { for ([x0, y0, x1, y1], line, ends) in joined(all.lines) { self.rule([left + x0, top + y0, left + x1, top + y1], line, ends); } }
    }

    // What is behind the words, or the words.
    fn piece(&mut self, left: i32, y: i32, piece: &Piece, under: bool) {
        // Nothing of it is seen.
        if self.top + self.scale.px(y + piece.needs()) < 0 || self.top + self.scale.px(y) >= self.to.height as i32 { return; }
        if under { for side in &piece.sides { self.fill(left + side.x, y, side.wide, piece.high, self.paper.colour(side.colour, None)); } } else {
            let line = match &piece.what { What::Line { text, nth, .. } => text.lines[*nth].up, _ => Style::body(self.set.document).up };
            for sign in &piece.signs { self.sign(left, y + line, sign); }
        }
        match &piece.what {
            What::Space | What::Edge(_) | What::Page | What::Column => {}
            What::Rule { x, wide, .. } => if !under { self.thin(left + x, y + piece.high / 2, *wide, POINT * 3 / 4, self.paper.colour(BAR, None)); },
            What::Line { text, nth, x } => {
                if *nth == 0 && !under { for picture in text.pictures.iter().filter(|picture| picture.takes()) { self.float(text, picture, left + x + picture.x, y + picture.y); } }
                let around = self.ground;
                self.ground = piece.round.as_ref().and_then(|round| round.ground).or(around);
                self.line(text, &text.lines[*nth], left + x, y + text.lines[*nth].up, under);
                self.ground = around;
            }
            What::Rows(band) => for cell in &band.cells {
                let (down, high) = band.span(cell);
                let ground = cell.behind.filter(|&ground| ground != SHADE);
                if let (true, Some(behind)) = (under, cell.behind) { self.fill(left + cell.x, y + down, cell.wide, high, self.paper.colour(behind, ground)); }
                let around = self.ground;
                self.ground = ground.or(around.filter(|_| cell.behind.is_none()));
                self.rounds(left, y + down, cell.placed().map(|(y, piece)| ([0, y], piece)), under);
                for (own, piece) in cell.placed() { self.piece(left, y + down + own, piece, under); }
                self.ground = around;
                if under || band.lines.is_some() { continue; }
                let (x0, x1) = (self.left + self.scale.px(left + cell.x), self.left + self.scale.px(left + cell.x + cell.wide));
                let (y0, y1) = (self.top + self.scale.px(y + down), self.top + self.scale.px(y + down + high));
                let bar = self.paper.colour(BAR, None);
                for (x, y, wide, high) in [(x0, y0, x1 - x0 + 1, 1), (x0, y1, x1 - x0 + 1, 1), (x0, y0, 1, y1 - y0 + 1), (x1, y0, 1, y1 - y0 + 1)] { self.to.fill(x, y, wide, high, bar); }
            },
        }
        // Lines that are said one by one, over all that stands in the cells.
        if let (What::Rows(band), false) = (&piece.what, under) { for ([x0, y0, x1, y1], line, ends) in joined(band.ruled().collect()) { self.rule([left + x0, y + y0, left + x1, y + y1], line, ends); } }
    }
    // A line of a table; a little longer at both ends than between them, so that corners are whole.
    fn rule(&mut self, [x0, y0, x1, y1]: [i32; 4], line: Stroke, ends: Reach) {
        let across = y0 == y1;
        if line.thick == 0 && line != USUAL && !self.bare { return; }
        let usual = line == USUAL || line.thick == 0;
        let colour = match line { USUAL => self.paper.colour(BAR, None), _ if line.thick == 0 => PALE[usize::from(self.paper.night)], _ => { let [r, g, b] = line.ink; self.paper.colour(u32::from_be_bytes([0, r, g, b]), None) } };
        let (from, to, at) = if across { (self.left + self.scale.px(x0), self.left + self.scale.px(x1), self.top + self.scale.px(y0)) } else { (self.top + self.scale.px(y0), self.top + self.scale.px(y1), self.left + self.scale.px(x0)) };
        let thick = if usual { 1 } else { self.scale.px(i32::from(line.thick) * POINT / 8).max(1) };
        let mut lay = |from: i32, to: i32, at: i32| { if across { self.to.fill(from, at, to - from, thick, colour); } else { self.to.fill(at, from, thick, to - from, colour); } };
        let (before, after) = (thick / 2, thick - thick / 2);
        match line.drawn {
            Drawn::Solid => lay(from - before, to + after, at - before),
            Drawn::Double => for (own, ends) in [at - before - thick, at - before + thick].into_iter().zip(ends) {
                let [first, last] = ends.map(|end| self.scale.px(end.abs()).max(i32::from(end != 0)) * end.signum());
                lay(from - before - first, to + after + last, own);
            },
            Drawn::Dotted | Drawn::Dashed => {
                let (long, gap) = if line.drawn == Drawn::Dotted { (thick, thick.max(2)) } else { ((3 * thick).max(4), (2 * thick).max(3)) };
                let mut own = from;
                while own < to { lay(own, (own + long).min(to + after), at - before); own += long + gap; }
            }
        }
    }

    fn sign(&mut self, left: i32, y: i32, sign: &Signed) {
        let body = Style::body(self.set.document);
        let mut way = sign.way;
        let mut up = 0;
        let chars: Vec<char> = match &sign.sign {
            Sign::Bullet(ch) => alloc::vec![*ch],
            Sign::Box(ticked) => alloc::vec![if *ticked { '☑' } else { '☐' }],
            Sign::Number(text) => text.chars().collect(),
            Sign::Note(text) => { (way.size, up) = (way.size * 5 / 8, way.size as i32 * PIXEL * 27 / 100); text.chars().collect() }
        };
        self.words(&chars, way, left + sign.x, y - up, readable(body.ink, self.ground));
    }
    // Some words by themselves.
    fn words(&mut self, chars: &[char], way: Way, x: i32, y: i32, ink: u32) {
        let ink = self.paper.colour(ink, self.ground);
        for set in self.fonts.set(chars, &|_| way).0 { self.glyph(&set, x + set.x, y - set.up, ink); }
    }
    fn glyph(&mut self, set: &Set, x: i32, y: i32, ink: u32) {
        let size = self.scale.fine(set.size as i32 * PIXEL) as u32;
        self.fonts.draw_of(self.to, set.shape, size, self.left * PIXEL + self.scale.fine(x), self.top + self.scale.px(y), ink);
    }

    fn line(&mut self, text: &Text, line: &Line, x: i32, y: i32, under: bool) {
        let (_, sets) = text.glyphs(line, self.fonts);
        let x = x + line.x;
        let mut nth = 0;
        while nth < sets.len() {
            let at = line.from + sets[nth].at;
            let dress = text.dress(at.min(line.to.saturating_sub(1)));
            // Those that look the same.
            let ends = text.dressed(at);
            let count = sets[nth..].iter().take_while(|set| line.from + set.at < ends.max(at + 1)).count();
            let run = &sets[nth..nth + count];
            nth += count;
            let end = run.last().map_or(0, |set| set.x + set.advance);
            let (from, wide) = (x + run[0].x, end - run[0].x);
            let em = dress.full as i32 * PIXEL;
            if under {
                let (up, below) = lead(if dress.up != 0 { dress.full * 8 / 5 } else { dress.full });
                // Large spaces make no line higher.
                let (up, below) = if dress.tall[0] > line.up { (line.up, line.down) } else { (up, below) };
                if let Some(colour) = dress.behind { self.fill(from, y - up, wide, up + below, colour); }
                continue;
            }
            let ink = self.paper.colour(if dress.behind.is_some() { dress.ink } else { readable(dress.ink, self.ground) }, dress.behind.or(self.ground));
            let stands = y - dress.up;
            for set in run {
                let at = line.from + set.at;
                if let Some(picture) = text.pictures.iter().find(|picture| picture.at == at) { if !picture.aside() { self.picture(text, picture, x + set.x, y + picture.y - picture.high); } continue; }
                if let Some(tab) = text.tab(at) { self.leads(tab, dress.way, x + set.x, stands, ink); continue; }
                match set.shape {
                    // Lines and blocks of a program's text touch one another.
                    Shape::Cell(ch) if text.fixed => {
                        let joins = matches!(ch, '\u{2500}'..='\u{259F}');
                        let (x0, x1) = (self.scale.px(x + set.x), self.scale.px(x + set.x + set.advance));
                        let (y0, y1) = if joins { (self.scale.px(y - line.up + line.gap), self.scale.px(y + line.down)) } else { let high = set.advance * 2; (self.scale.px(y - high * 3 / 4), self.scale.px(y + high / 4)) };
                        let mask = stretched(ch, (x1 - x0).max(1) as usize, (y1 - y0).max(1) as usize);
                        self.to.lay(&mask, self.left + x0, self.top + y0 - mask.top, ink);
                    }
                    _ => self.glyph(set, x + set.x, stands - set.up, ink),
                }
            }
            if dress.under { self.thin(from, stands + em / 9, wide, em / 16, ink); }
            if dress.struck { self.thin(from, stands - em * 27 / 100, wide, em / 16, ink); }
        }
    }

    // What fills the way of a tab.
    fn leads(&mut self, tab: &Tab, way: Way, x: i32, y: i32, ink: u32) {
        let em = way.size as i32 * PIXEL;
        let Some(sign) = tab.lead.sign() else { return };
        if tab.lead == Lead::Line { self.thin(x, y + em / 9, tab.wide, em / 16, ink); return; }
        let (sets, pitch) = self.fonts.set(&[sign], &|_| way);
        let (first, count) = signs(x, x + tab.wide, pitch);
        for nth in 0..count { for set in &sets { self.glyph(set, first + nth * pitch + set.x, y - set.up, ink); } }
    }

    /// A figure by itself, in its own size, with its words laid.
    pub fn alone(&mut self, figure: &Figure, words: &[Laid]) { self.figure(&|nth| words.iter().find(|one| one.nth == nth), figure, (figure.wide, figure.high), 0, 0); }
    // What is drawn of something kept, with the words and the pictures in it; `laid`: gives the words that stand there.
    fn figure<'l>(&mut self, laid: &dyn Fn(usize) -> Option<&'l Laid>, figure: &Figure, size: (i32, i32), x: i32, y: i32) {
        let part = figure.scale(size);
        let (corner, scale) = ((self.left + self.scale.px(x), self.top + self.scale.px(y)), part * self.scale.part());
        // Lines alone are drawn as words are; what has a ground is as it is.
        let bare = figure.parts.iter().all(|part| part.ground.is_none());
        let paper = self.paper;
        let colour = |[r, g, b]: Ink| { let own = u32::from_be_bytes([0, r, g, b]); paper.colour(own, (!bare).then_some(own)) };
        let mut done = 0;
        for (nth, one) in figure.inner.iter().enumerate() {
            figures::draw(self.to, &figure.parts[done..one.after], corner, scale, &colour);
            done = one.after;
            match &one.what {
                Inside::Words(words) => if let Some(laid) = laid(nth) { self.worded(words, laid, (x, y), part); },
                Inside::Picture { from, place: [left, top, wide, high], pose } => {
                    let own = [wide, high].map(|side| f64::from(*side) * scale);
                    let around = pose.around((own[0] as f32, own[1] as f32));
                    let [x, y] = [(corner.0, left, own[0], around.0), (corner.1, top, own[1], around.1)].map(|(corner, at, own, around)| mind::outline::floor(f64::from(corner) + f64::from(*at) * scale + (own - f64::from(around)) / 2.0 + 0.5) as i32);
                    let place = (x, y, (around.0 + 0.5) as i32, (around.1 + 0.5) as i32);
                    if y + place.3 < 0 || y >= self.to.height as i32 { continue; }
                    let known = (self.set.size)(from).is_some();
                    if !known || !self.shelf.draw(self.to, self.set.file, from, place, (pose, own.map(|side| (side + 0.5) as i32)), self.paper.sheet) { self.to.fill(place.0, place.1, place.2, place.3, self.paper.colour(SHADE, None)); }
                }
            }
        }
        figures::draw(self.to, &figure.parts[done..], corner, scale, &colour);
    }
    // Words in a figure of which `part` is shown; `x` and `y`: where that has its corner.
    fn worded(&mut self, words: &Words, laid: &Laid, (x, y): (i32, i32), part: f64) {
        let Some(set) = self.set.inner(&words.of) else { return };
        let ground = words.ground.map(|[r, g, b]| u32::from_be_bytes([0, r, g, b]));
        let own = part * f64::from(laid.part) / 100.0;
        let scale = |by: f64| Scale((f64::from(self.scale.0) * own * by + 0.5).clamp(1.0, 65_535.0) as u16);
        let [left, top, wide, high] = words.place.map(|n| f64::from(n) * part);
        let (paper, now) = (self.paper, scale(1.0));
        if words.turn == 0 {
            let at = |corner: i32, by: i32, long: f64| corner + self.scale.px(by + long as i32);
            let (left, top) = (at(self.left, x, left), at(self.top, y, top));
            let mut easel = Easel { to: &mut *self.to, fonts: &mut *self.fonts, shelf: &mut *self.shelf, set, scale: now, paper, left, top, ground, grounds: &[], wrong: &[], bare: false };
            for under in [true, false] { easel.piece(laid.x, laid.y, &laid.piece, under); }
            return;
        }
        let dots = self.scale.part();
        let far = laid.far.map(|far| f64::from(far) * own);
        let middle = ((f64::from(x) + left + wide / 2.0) * dots + f64::from(self.left), (f64::from(y) + top + high / 2.0) * dots + f64::from(self.top));
        let size = ((wide + 2.0 * far[0]) * dots, (high + 2.0 * far[1]) * dots);
        let (fonts, shelf) = (&mut *self.fonts, &mut *self.shelf);
        figures::turned(self.to, middle, size, &Pose { turn: words.turn, ..Pose::default() }, &mut |to, by| {
            let scale = scale(by);
            let mut easel = Easel { to, fonts: &mut *fonts, shelf: &mut *shelf, set, scale, paper, left: scale.px(laid.far[0]), top: scale.px(laid.far[1]), ground, grounds: &[], wrong: &[], bare: false };
            for under in [true, false] { easel.piece(laid.x, laid.y, &laid.piece, under); }
        });
    }

    fn picture(&mut self, text: &Text, picture: &Shown, x: i32, y: i32) {
        let document = self.set.document;
        if let Some(figure) = document.figure(picture.thing) { return self.figure(&|nth| text.laid(picture, nth), figure, (picture.wide, picture.high), x, y); }
        let Some(Thing::Image { from, pose, .. }) = document.get(picture.thing) else { return };
        let (wide, high) = (picture.wide, picture.high);
        let (x0, x1, y0, y1) = (self.scale.px(x), self.scale.px(x + wide), self.scale.px(y), self.scale.px(y + high));
        // One that is not seen is not read.
        if self.top + y1 < 0 || self.top + y0 >= self.to.height as i32 { return; }
        let place = (self.left + x0, self.top + y0, x1 - x0, y1 - y0);
        if !self.shelf.draw(self.to, self.set.file, from, place, (pose, picture.own.map(|side| self.scale.px(side))), self.paper.sheet) { self.fill(x, y, wide, high, self.paper.colour(SHADE, None)); }
    }

    /// The cursor.
    pub fn cursor(&mut self, caret: Caret) {
        let (top, bottom) = (self.scale.px(caret.top), self.scale.px(caret.bottom));
        self.to.fill(self.left + self.scale.px(caret.x) - 1, self.top + top, 2, bottom - top, self.paper.cursor);
    }
    /// The sign of a place with a comment: a corner that points at it from above.
    pub fn spot(&mut self, at: Caret) {
        let (x, y) = (self.left + self.scale.px(at.x), self.top + self.scale.px(at.top));
        for line in 0..5 { self.to.fill(x - 4 + line, y - 2 + line, 9 - 2 * line, 1, self.paper.spot); }
    }
    /// A line from the edge of a sheet so wide to the end of the dots, where the card of a comment is.
    pub fn thread(&mut self, wide: i32, y: i32, colour: u32) {
        let right = self.left + self.scale.px(wide);
        self.to.fill(right, y, self.to.width as i32 - right, 1, colour);
    }
    /// A box around a picture, with so many handles: first those at its corners, and then those in the middle of each side.
    pub fn handles(&mut self, [x, y, wide, high]: [i32; 4], count: usize) {
        let (x0, x1, y0, y1) = (self.left + self.scale.px(x), self.left + self.scale.px(x + wide), self.top + self.scale.px(y), self.top + self.scale.px(y + high));
        let colour = self.paper.colour(LINK, None);
        for (x, y, wide, high) in [(x0 - 1, y0 - 1, x1 - x0 + 2, 1), (x0 - 1, y1, x1 - x0 + 2, 1), (x0 - 1, y0 - 1, 1, y1 - y0 + 2), (x1, y0 - 1, 1, y1 - y0 + 2)] { self.to.fill(x, y, wide, high, colour); }
        let (x, y) = ((x0 + x1) / 2, (y0 + y1) / 2);
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1), (x, y0), (x, y1), (x0, y), (x1, y)].into_iter().take(count) {
            let half = super::HANDLE / 2;
            self.to.fill(x - half, y - half, 2 * half, 2 * half, colour);
            self.to.fill(x - half + 1, y - half + 1, 2 * half - 2, 2 * half - 2, self.paper.sheet);
        }
    }
}

/// The one picture that is selected and nothing else, or the one box, by its sign.
pub fn alone(document: &Document, from: Place, to: Place) -> Option<Id> {
    if from.paragraph != to.paragraph || from.at + OBJECT.len_utf8() != to.at { return None; }
    let id = document.paragraphs[from.paragraph].rich.look(from.at).object;
    matches!(document.get(id), Some(Thing::Image { .. } | Thing::Box(_))).then_some(id).or_else(|| document.figure(id).map(|_| id))
}
