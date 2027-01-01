//! A document as rows of a text screen (258-APP-0339): paragraphs wrapped, what they stand in before them, tables with their
//! lines, and where in the text each cell of the screen is. Rows are made for what is shown. No system calls: tested on the
//! host by tests/write_screen_host.rs.
use crate::changes::{Hands, HUES};
use crate::containers::{begins, List, Numbers};
use crate::contents;
use crate::doc::*;
use crate::headings::{self, Gap};
use crate::settled::parts;
use crate::styles::sort;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::tui::Style;

/// The colours of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inks { pub name: &'static str, pub paper: u32, pub desk: u32, /** Behind a word that is not known. */ pub wrong: u32, pub text: u32, pub strong: u32, pub slanted: u32, pub both: u32, pub code: u32, pub code_paper: u32, pub struck: u32, pub under: u32, pub link: u32, pub title: u32, pub head: u32, pub low_head: u32, pub signs: u32, /** Behind words with a comment, and behind those of the one the cursor is at. */ pub said: u32, pub saying: u32, /** Behind words that were put in, and behind those that were taken out. */ pub came: u32, pub gone: u32, /** Words that were taken out. */ pub away: u32, /** A card beside the text, and those who say something. */ pub card: u32, pub hues: [u32; 6], pub selected: Style }

pub const INKS: [Inks; 2] = [
    Inks { name: "Paper", paper: 0xF7F4EA, desk: 0xCFCBBE, wrong: 0xFFC4BE, text: 0x2B2B2B, strong: 0x0B2F8F, slanted: 0x7A4300, both: 0x7A005C, code: 0x1F4F2B, code_paper: 0xE4E6DA, struck: 0x8F8B80, under: 0x006670, link: 0x0060C8, title: 0x8C1010, head: 0x9A2A00, low_head: 0x7F4A10, signs: 0xA39D8C, said: 0xFBE7A8, saying: 0xFFD25A, came: 0xD3EBC8, gone: 0xEBC8C1, away: 0x8A3A30, card: 0xE9E6DA, hues: HUES, selected: Style::new(0xFFFFFF, 0x2F5FAF) },
    Inks { name: "Night", paper: 0x161B22, desk: 0x0B0E12, wrong: 0x5E2030, text: 0xC9D1D9, strong: 0xFFFFFF, slanted: 0xE3C78A, both: 0xFFB0E0, code: 0xA5D6A7, code_paper: 0x242B34, struck: 0x6E7681, under: 0x76D7E0, link: 0x79B8FF, title: 0xFF9D7A, head: 0xFFB86B, low_head: 0xE0B080, signs: 0x586270, said: 0x4A4020, saying: 0x6A551A, came: 0x17382A, gone: 0x4A222C, away: 0xD39A9A, card: 0x12161C, hues: [0xF6AD55, 0x63B3ED, 0x68D391, 0xB794F4, 0xFC8181, 0x4FD1C5], selected: Style::new(0x0B0E12, 0x8AB4F0) },
];

/// A character on the screen; `at`: the byte of its paragraph it is, or NOWHERE for what is not text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph { pub ch: char, pub style: Style, pub at: u32 }
pub const NOWHERE: u32 = u32::MAX;

/// A paragraph's bytes on a row: they begin at the cell `x`; a press within `room` cells belongs to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part { pub paragraph: usize, pub from: usize, pub to: usize, pub x: usize, pub count: usize, pub room: Range2, /** Where the cursor stands at the row's end. */ pub end: usize, /** It has no text here: the lines of a cell below its last paragraph. */ pub below: bool }
/// Cells of a row, from one to before another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range2 { pub from: usize, pub to: usize }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row { pub cells: Vec<Glyph>, pub parts: Vec<Part>, /** A line of a list of contents: the paragraph of its heading. */ pub leads: Option<usize> }

impl Row {
    fn shifted(mut self, before: &[Glyph]) -> Row {
        self.cells.splice(0..0, before.iter().copied());
        for part in &mut self.parts { part.x += before.len(); part.room.from += before.len(); part.room.to += before.len(); }
        self
    }
    /// The cell a place in the text is at, if it is on this row.
    pub fn cell_of(&self, paragraph: usize, at: usize) -> Option<usize> {
        let part = self.parts.iter().find(|part| !part.below && part.paragraph == paragraph && part.from <= at && (at < part.to || at == part.end))?;
        let cells = &self.cells[part.x..part.x + part.count];
        Some(part.x + cells.iter().position(|glyph| glyph.at != NOWHERE && glyph.at as usize >= at).unwrap_or(part.count))
    }
    /// The text at a cell, or the one nearest to it.
    pub fn part_at(&self, x: usize) -> Option<&Part> { self.parts.iter().min_by_key(|part| if x < part.room.from { part.room.from - x } else { (x + 1).saturating_sub(part.room.to) }) }
    /// The place in the text at a cell, or the one nearest to it.
    pub fn place_of(&self, x: usize) -> Option<(usize, usize)> {
        let part = self.part_at(x)?;
        if part.below { return Some((part.paragraph, part.to)); }
        let cells = &self.cells[part.x..part.x + part.count];
        let at = cells.iter().skip(x.saturating_sub(part.x)).find(|glyph| glyph.at != NOWHERE).map(|glyph| glyph.at as usize);
        Some((part.paragraph, at.unwrap_or(part.end)))
    }
}

/// The words and the characters of a text.
pub fn counted(text: &str) -> (usize, usize) {
    let (mut words, mut chars, mut inside) = (0, 0, false);
    for c in text.chars() {
        let letter = c.is_alphanumeric();
        words += usize::from(letter && !inside);
        inside = letter || (inside && matches!(c, '\'' | '’' | '-' | '\u{301}'));
        chars += usize::from(!matches!(c, SOFT | HARD | OBJECT));
    }
    (words, chars)
}

pub struct Sheet<'a> { pub document: &'a Document, pub numbers: &'a Numbers, /** Who changed something. */ pub hands: &'a Hands, pub inks: &'a Inks, /** Words with a comment have a ground of their own. */ pub talks: bool }

/// A block's paragraphs, from the first one to before another, and its rows.
pub struct Laid { pub range: Range<usize>, pub rows: Vec<Row> }

fn bright(colour: u32) -> u32 { ((colour >> 16 & 255) * 299 + (colour >> 8 & 255) * 587 + (colour & 255) * 114) / 1000 }
/// A colour of a document, where it can be told from what is behind it.
fn readable(colour: u32, behind: u32, else_: u32) -> u32 { if bright(colour).abs_diff(bright(behind)) < 60 { else_ } else { colour } }

impl Sheet<'_> {
    fn base(&self, paragraph: &Paragraph) -> Style {
        let inks = self.inks;
        match paragraph.kind {
            Kind::Title => Style::new(inks.title, inks.paper),
            Kind::Heading(1 | 2) | Kind::Contents(_) => Style::new(inks.head, inks.paper),
            Kind::Heading(_) => Style::new(inks.low_head, inks.paper),
            Kind::Caption => Style::new(inks.slanted, inks.paper),
            Kind::Code => Style::new(inks.code, inks.code_paper),
            Kind::Html | Kind::Matter | Kind::Kept => Style::new(inks.signs, inks.paper),
            _ => Style::new(inks.text, inks.paper),
        }
    }
    fn style(&self, base: Style, look: Look) -> Style {
        let inks = self.inks;
        let mut style = base;
        let has = |mark| look.marks & mark != 0;
        if base.fg == inks.text {
            if has(UNDERLINE | RAISED | LOWERED | SMALL) { style.fg = inks.under; }
            match (has(STRONG), has(EMPHASIS)) { (true, true) => style.fg = inks.both, (true, false) => style.fg = inks.strong, (false, true) => style.fg = inks.slanted, _ => {} }
        } else if has(EMPHASIS) { style.fg = inks.slanted; }
        if has(CODE) { style = Style::new(if style.fg == base.fg { inks.code } else { style.fg }, inks.code_paper); }
        if has(STRUCK) { style.fg = inks.struck; }
        if look.link != 0 { style.fg = inks.link; }
        let rgb = |c: [u8; 3]| u32::from_be_bytes([0, c[0], c[1], c[2]]);
        if self.talks && look.said != 0 && look.behind.is_none() && self.document.said(look.said).iter().any(|id| self.document.comments.get(id).is_some_and(|comment| !comment.done)) { style.bg = inks.said; }
        if let Some(behind) = look.behind { style.bg = rgb(behind); style.fg = readable(style.fg, style.bg, if bright(style.bg) > 127 { 0x101010 } else { 0xF0F0F0 }); }
        if let Some(colour) = look.colour { style.fg = readable(rgb(colour), style.bg, style.fg); }
        self.changed(look.change).unwrap_or(style)
    }
    // How a change looks: whose it is, and what was done; what was taken out is seen less.
    fn changed(&self, id: Id) -> Option<Style> {
        let (inks, change) = (self.inks, self.document.change(id)?);
        Some(if change.gone.is_some() { Style::new(inks.away, inks.gone) } else { Style::new(inks.hues[self.hands.hue(change, inks.hues.len())], inks.came) })
    }

    // The colour of a paragraph's kind, where nothing else gives its words one.
    fn ink(&self, paragraph: &Paragraph) -> Option<u32> {
        let base = self.base(paragraph);
        if paragraph.raw() && paragraph.kind != Kind::Code { None } else { self.document.styles.of(sort(paragraph)).colour }.map(|[r, g, b]| readable(u32::from_be_bytes([0, r, g, b]), base.bg, base.fg))
    }
    // Whether its kind has all its words in capitals.
    fn capitals(&self, paragraph: &Paragraph) -> bool { !(paragraph.raw() && paragraph.kind != Kind::Code) && self.document.styles.manner(paragraph).capitals }
    // The number before a heading's words, which is none of its text.
    fn number(&self, nth: usize) -> Vec<Glyph> {
        let (paragraph, Some(number)) = (&self.document.paragraphs[nth], self.numbers.head(nth)) else { return Vec::new() };
        let mut style = self.base(paragraph);
        style.fg = self.ink(paragraph).unwrap_or(style.fg);
        let gap = match headings::gap(self.document, paragraph) { Gap::Space => " ", Gap::Tab => "  ", Gap::Nothing => "" };
        let all = self.capitals(paragraph);
        number.chars().chain(gap.chars()).map(|ch| Glyph { ch: if all { capital(ch) } else { ch }, style, at: 0 }).collect()
    }

    // A paragraph's characters, `\n` where a line ends.
    fn glyphs(&self, paragraph: &Paragraph) -> Vec<Glyph> {
        let (inks, base) = (self.inks, self.base(paragraph));
        let (own, capitals) = (self.ink(paragraph), self.capitals(paragraph));
        let mut all = Vec::with_capacity(paragraph.text().len());
        for (range, look) in paragraph.rich.spans() {
            let mut style = self.style(base, look);
            if let Some(own) = own.filter(|_| look.colour.is_none() && style == base) { style.fg = own; }
            let shown = |all: &mut Vec<Glyph>, text: &str, own: Style, at: usize| { let style = self.changed(look.change).unwrap_or(own); all.extend(text.chars().map(|c| Glyph { ch: if c.is_control() { ' ' } else { c }, style, at: at as u32 })); };
            match self.document.get(look.object) {
                Some(Thing::Image { words, from, .. }) => { shown(&mut all, &format!("[image: {}]", if words.is_empty() { from } else { words }), Style::new(inks.link, inks.code_paper), range.start); continue; }
                Some(Thing::Box(one)) => { shown(&mut all, &format!("[{}]", one.name), Style::new(inks.link, style.bg), range.start); continue; }
                Some(Thing::Note(name)) => { shown(&mut all, &format!("[{name}]"), Style::new(inks.link, style.bg), range.start); continue; }
                Some(Thing::Tag(tag)) => {
                    let mut short: String = tag.chars().take(24).collect();
                    if short.len() < tag.len() { short.push('…'); }
                    shown(&mut all, &short, Style::new(inks.signs, style.bg), range.start);
                    continue;
                }
                Some(Thing::Count(count)) => { shown(&mut all, crate::ends::sign(*count), Style::new(inks.link, inks.code_paper), range.start); continue; }
                Some(Thing::Nth { is, .. }) => { shown(&mut all, &crate::series::shown(*is), Style::new(style.fg, inks.code_paper), range.start); continue; }
                Some(Thing::Refer { by, is, .. }) => { shown(&mut all, crate::refers::shown(*by, is), Style::new(inks.link, inks.code_paper), range.start); continue; }
                Some(Thing::Spot(_)) => { shown(&mut all, "◄", Style::new(inks.hues[0], style.bg), range.start); continue; }
                Some(Thing::Kept(kept)) => {
                    match kept.stands {
                        Stands::Words => shown(&mut all, if kept.words.is_empty() { "[]" } else { &kept.words }, Style::new(style.fg, inks.code_paper), range.start),
                        Stands::Mark => shown(&mut all, "▏", Style::new(inks.signs, style.bg), range.start),
                        Stands::Object | Stands::Block => {
                            let words = if kept.words.is_empty() { format!("[{}]", kept.what) } else { format!("[{}: {}]", kept.what, kept.words) };
                            shown(&mut all, &words, Style::new(inks.signs, inks.code_paper), range.start);
                        }
                    }
                    continue;
                }
                _ => {}
            }
            for (nth, c) in paragraph.rich.text[range.clone()].char_indices() {
                let at = (range.start + nth) as u32;
                let glyph = |ch| Glyph { ch, style, at };
                match c {
                    '\n' if paragraph.raw() => all.push(glyph('\n')),
                    SOFT | '\r' | '\u{A0}' => all.push(glyph(' ')),
                    HARD => all.extend([Glyph { ch: '↵', style: Style::new(inks.signs, style.bg), at }, glyph('\n')]),
                    '\t' => all.extend([glyph(' '); 4]),
                    c if mind::shape::mark(c) => {}
                    c if c.is_control() => all.push(glyph('·')),
                    c => all.push(glyph(if capitals || look.marks & CAPITALS != 0 { capital(c) } else { c })),
                }
            }
        }
        // The end is a character of its own, if it was changed.
        if let Some(style) = self.changed(paragraph.end) { all.push(Glyph { ch: '¶', style, at: paragraph.text().len() as u32 }); }
        all
    }

    // A paragraph's text on rows of so many cells.
    fn text(&self, nth: usize, width: usize) -> Vec<Row> {
        let (paragraph, width) = (&self.document.paragraphs[nth], width.max(1));
        let mut glyphs = self.number(nth);
        let signs = glyphs.len();
        glyphs.extend(self.glyphs(paragraph));
        let length = paragraph.text().len();
        // The characters of each row, and its bytes: from, to, and where the cursor stands at its end.
        let mut lines: Vec<(Range<usize>, usize, usize, usize)> = Vec::new();
        let (mut from, mut byte, mut space) = (0, 0, None);
        for (at, glyph) in glyphs.iter().enumerate() {
            let here = glyph.at as usize;
            if glyph.ch == '\n' {
                let next = here + paragraph.text()[here..].chars().next().map_or(0, char::len_utf8);
                lines.push((from..at, byte, next, here));
                (from, byte, space) = (at + 1, next, None);
                continue;
            }
            if at - from >= width && !(glyph.ch == ' ' && !paragraph.raw()) && glyph.ch != '↵' {
                // The word goes on the next row; one longer than a row is parted.
                let to = space.filter(|&to| to > from && !paragraph.raw()).unwrap_or(at);
                lines.push((from..to, byte, glyphs[to].at as usize, glyphs[to - 1].at as usize));
                (from, byte, space) = (to, glyphs[to].at as usize, None);
            }
            if glyph.ch == ' ' || (glyph.ch == '-' && at > from) || matches!(glyph.ch, '–' | '—' | '/') { space = Some(at + 1); }
        }
        lines.push((from..glyphs.len(), byte, length, length));
        for sign in &mut glyphs[..signs] { sign.at = NOWHERE; }
        lines.into_iter().map(|(range, from, to, end)| {
            let mut cells: Vec<Glyph> = glyphs[range].to_vec();
            // Spaces over the edge are not seen.
            cells.truncate(width);
            let seen = cells.iter().rposition(|glyph| glyph.ch != ' ').map_or(0, |at| at + 1);
            let before = match self.stands(paragraph) { Align::Centre => width.saturating_sub(seen) / 2, Align::Right => width.saturating_sub(seen), _ => 0 };
            cells.truncate(width - before);
            let part = Part { paragraph: nth, from, to, x: 0, count: cells.len(), room: Range2 { from: 0, to: width - before }, end, below: false };
            let mut row = Row { cells, parts: alloc::vec![part], leads: None }.shifted(&alloc::vec![Glyph { ch: ' ', style: self.base(paragraph), at: NOWHERE }; before]);
            row.parts[0].room.from = 0;
            row
        }).collect()
    }

    // How its lines stand; in a cell that says it itself, the cell sees to that.
    fn stands(&self, paragraph: &Paragraph) -> Align {
        let told = paragraph.within.iter().rev().find_map(|frame| if let Frame::Cell(cell) = frame { Some(cell.align != Align::Own) } else { None });
        if paragraph.align == Align::Own && (told == Some(true) || matches!(paragraph.kind, Kind::Html | Kind::Matter | Kind::Kept)) { Align::Own } else { self.document.styles.align(paragraph) }
    }

    // What the containers put before a paragraph's first row and before its others.
    fn lead(&self, nth: usize, frames: Range<usize>) -> (Vec<Glyph>, Vec<Glyph>) {
        let paper = self.inks.paper;
        let (mut first, mut rest) = (Vec::new(), Vec::new());
        for depth in frames {
            let begins = begins(&self.document.paragraphs, nth, depth);
            let (sign, ink) = match self.document.paragraphs[nth].within[depth] {
                Frame::Quote(_) => (String::from("│ "), self.inks.signs),
                Frame::Item(item) => (match (List::of(&item), self.numbers.wide(item.list)) {
                    (List::Boxes, _) => String::from(if item.ticked == Some(true) { "[x] " } else { "[ ] " }),
                    (_, Some([wide, _])) => format!("{:<wide$} ", self.numbers.said(&item).unwrap_or_default()),
                    (List::Bullets, None) => String::from(["• ", "○ ", "■ "][self.document.paragraphs[nth].within[..depth].iter().filter(|frame| matches!(frame, Frame::Item(_))).count() % 3]),
                    (List::Numbers, None) => { let wide = self.numbers.widest(item.list); format!("{:>wide$}. ", self.numbers.of(item.item).unwrap_or(0)) }
                }, self.inks.head),
                Frame::Note(id) | Frame::Box(id) => (match self.document.get(id) { Some(Thing::Note(name) | Thing::Box(crate::boxes::Boxed { name, .. })) => format!("[{name}] "), _ => String::from("[] ") }, self.inks.link),
                Frame::End(end) => (String::from(end.sign()), self.inks.link),
                Frame::Cell(_) => continue,
            };
            let bar = matches!(self.document.paragraphs[nth].within[depth], Frame::Quote(_));
            for ch in sign.chars() {
                let glyph = |ch| Glyph { ch, style: Style::new(ink, paper), at: NOWHERE };
                first.push(glyph(if begins || bar { ch } else { ' ' }));
                rest.push(glyph(if bar { ch } else { ' ' }));
            }
        }
        (first, rest)
    }

    // Whether an empty row stands between a paragraph and the one before it.
    fn apart(&self, nth: usize, depth: usize) -> bool {
        let Some(before) = nth.checked_sub(1).map(|at| &self.document.paragraphs[at].within) else { return false };
        let within = &self.document.paragraphs[nth].within;
        let common = shared(before, within);
        if common < depth { return false; }
        match (common.checked_sub(1).map(|at| &within[at]), before.get(common), within.get(common)) {
            (_, Some(Frame::Item(a)), Some(Frame::Item(b))) if a.list == b.list => b.loose,
            (Some(Frame::Item(item)), ..) => item.loose,
            _ => true,
        }
    }

    /// The rows of the block that begins with a paragraph: one paragraph, or a whole table. `depth`: containers that are
    /// around already.
    pub fn block(&self, nth: usize, depth: usize, width: usize) -> Laid {
        let paragraph = &self.document.paragraphs[nth];
        let cell = (depth..paragraph.within.len()).find(|&at| matches!(paragraph.within[at], Frame::Cell(_)));
        let (mut first, mut rest) = self.lead(nth, depth..cell.unwrap_or(paragraph.within.len()));
        // Of deep signs the last ones are left, so that the words have a place.
        let spare = (first.len() + (width / 3).max(1)).saturating_sub(width);
        for signs in [&mut first, &mut rest] { signs.drain(..spare.min(signs.len())); }
        let inner = width.saturating_sub(first.len()).max(1);
        let blank = |ch, ink, count: usize| Row { cells: alloc::vec![Glyph { ch, style: Style::new(ink, self.inks.paper), at: NOWHERE }; count], ..Row::default() };
        let mut rows = Vec::new();
        if self.apart(nth, depth) {
            // The bars of quotes that go on stand beside it.
            let common = nth.checked_sub(1).map_or(0, |at| shared(&self.document.paragraphs[at].within, &paragraph.within));
            let mut signs = self.lead(nth, depth..common.max(depth)).1;
            signs.truncate(width);
            rows.push(Row::default().shifted(&signs));
        }
        if paragraph.page.on() {
            let mut row = blank('·', self.inks.signs, width);
            let words = paragraph.page.sheet().filter(|_| crate::sheets::takes(&self.document.paragraphs, nth)).map_or_else(|| String::from(" new page "), |paper| format!(" new page: {} ", paper.told()));
            for (cell, ch) in row.cells[(width / 2).saturating_sub(words.chars().count() / 2)..].iter_mut().zip(words.chars()) { cell.ch = ch; }
            rows.push(row);
        }
        let (range, body) = match cell {
            Some(at) => { let range = crate::containers::whole(&self.document.paragraphs, nth, at); let body = self.table(range.clone(), at, inner); (range, body) }
            None => {
                let mut body = self.text(nth, inner);
                let ink = self.base(paragraph).fg;
                match paragraph.kind {
                    Kind::Title => body.push(blank('═', ink, inner)),
                    Kind::Heading(1) => body.push(blank('─', ink, inner)),
                    Kind::Contents(_) => if let Some(levels) = contents::levels(paragraph) { self.listed(nth, levels, inner, &mut body); },
                    Kind::Rule => for part in body.iter_mut().flat_map(|row| { row.cells = blank('─', self.inks.signs, inner).cells; &mut row.parts }) { part.count = 0; },
                    Kind::Code => for (line, row) in body.iter_mut().enumerate() {
                        // Its ground reaches from edge to edge, with what it is written in at the end.
                        while row.cells.len() < inner { row.cells.push(Glyph { ch: ' ', style: self.base(paragraph), at: NOWHERE }); }
                        let used = row.parts[0].count;
                        let info = paragraph.info.chars().count();
                        if line == 0 && info > 0 && used + info + 2 <= inner { for (cell, ch) in row.cells[inner - info - 1..].iter_mut().zip(paragraph.info.chars()) { (cell.ch, cell.style.fg) = (ch, self.inks.signs); } }
                    },
                    _ => {}
                }
                (nth..nth + 1, body)
            }
        };
        rows.extend(body.into_iter().enumerate().map(|(nth, row)| row.shifted(if nth == 0 { &first } else { &rest })));
        Laid { range, rows }
    }

    // The lines of a list of contents below its title: a press on one is one on the title's end.
    fn listed(&self, nth: usize, levels: u8, width: usize, body: &mut Vec<Row>) {
        let end = self.document.paragraphs[nth].text().len();
        let mut line = |aside: usize, text: &str, ink: u32, leads: Option<usize>| {
            let cells: Vec<Glyph> = core::iter::repeat_n(' ', aside).chain(text.chars()).map(|ch| Glyph { ch, style: Style::new(ink, self.inks.paper), at: NOWHERE }).collect();
            body.push(Row { cells, parts: alloc::vec![Part { paragraph: nth, from: end, to: end, x: 0, count: 0, room: Range2 { from: 0, to: width }, end, below: true }], leads });
        };
        let mut any = false;
        for head in contents::heads(self.document).iter().filter(|head| head.level <= levels) {
            any = true;
            let aside = (2 * usize::from(head.level)).min(width / 2);
            let words = head.line();
            let mut rest = words.as_str();
            while !rest.is_empty() {
                // As many words as there is room for; of one that is longer, as much of it.
                let room = rest.char_indices().nth(width - aside).map_or(rest.len(), |(at, _)| at);
                let to = if room == rest.len() || rest[room..].starts_with(' ') { room } else { rest[..room].rfind(' ').filter(|&at| at > 0).unwrap_or(room) };
                line(aside, &rest[..to], self.inks.text, Some(head.paragraph));
                rest = rest[to..].trim_start();
            }
        }
        if !any { line(2.min(width / 2), "no headings yet", self.inks.signs, None); }
    }

    fn table(&self, range: Range<usize>, depth: usize, width: usize) -> Vec<Row> {
        let paragraphs = &self.document.paragraphs;
        let cells: Vec<(Cell, Range<usize>)> = parts(paragraphs, range, depth).into_iter().filter_map(|part| match paragraphs[part.start].within[depth] { Frame::Cell(cell) => Some((cell, part)), _ => None }).collect();
        let (high, wide) = cells.iter().fold((0, 0), |(rows, columns), (cell, _)| (rows.max(cell.row as usize + usize::from(cell.down)), columns.max(usize::from(cell.column + cell.across))));
        // Beside a line there is a space, where there is room for it.
        let pad = usize::from(wide * 4 < width);
        let between = 1 + 2 * pad;
        let room = width.saturating_sub(wide * between + 1).max(wide);
        // The width each column wants, the least it does well with, its longest word, and what it cannot do without.
        let (mut wants, mut least, mut needs) = (alloc::vec![1usize; wide], alloc::vec![1usize; wide], alloc::vec![1usize; wide]);
        for pass in 0..2 {
            for (cell, part) in cells.iter().filter(|(cell, _)| (cell.across > 1) == (pass == 1)) {
                let columns = usize::from(cell.column)..usize::from(cell.column + cell.across);
                let (want, word, need) = part.clone().fold((1, 1, 1), |(want, word, need), nth| { let of = self.widths(nth, depth + 1, room); (want.max(of.0), word.max(of.1), need.max(of.2)) });
                for (sizes, size) in [(&mut wants, want.max(need)), (&mut least, word.min(room / 3).max(need)), (&mut needs, need)] {
                    let has: usize = sizes[columns.clone()].iter().sum::<usize>() + between * (columns.len() - 1);
                    // What a joined cell lacks its columns share.
                    if size > has { let lacks = size - has; for (nth, at) in columns.clone().enumerate() { sizes[at] += lacks / columns.len() + usize::from(nth < lacks % columns.len()); } }
                }
            }
        }
        let widths = shares(&wants, &least, &needs, room);
        let starts: Vec<usize> = widths.iter().scan(1 + pad, |at, width| { let start = *at; *at += width + between; Some(start) }).collect();
        let total = widths.iter().sum::<usize>() + wide * between + 1;
        let across = |cell: &Cell| { let columns = usize::from(cell.column)..usize::from(cell.column + cell.across); widths[columns.clone()].iter().sum::<usize>() + between * (columns.len() - 1) };
        let mut inside: Vec<Vec<Row>> = cells.iter().map(|(cell, part)| {
            let size = across(cell);
            let mut rows = Vec::new();
            let mut nth = part.start;
            while nth < part.end { let laid = self.block(nth, depth + 1, size); rows.extend(laid.rows); nth = laid.range.end.max(nth + 1); }
            // As the column's words stand.
            if matches!(cell.align, Align::Centre | Align::Right) { for row in &mut rows {
                let seen = row.cells.iter().rposition(|glyph| glyph.ch != ' ').map_or(0, |at| at + 1).max(row.parts.iter().map(|part| part.x).max().unwrap_or(0));
                let before = if row.parts.iter().all(|part| paragraphs[part.paragraph].align == Align::Own) { size.saturating_sub(seen) / if cell.align == Align::Centre { 2 } else { 1 } } else { 0 };
                if before > 0 { row.cells.truncate(size - before); let part_end = row.cells.len(); for part in &mut row.parts { part.count = part.count.min(part_end.saturating_sub(part.x)); } *row = core::mem::take(row).shifted(&alloc::vec![Glyph { ch: ' ', style: Style::new(self.inks.text, self.inks.paper), at: NOWHERE }; before]); }
            } }
            rows
        }).collect();
        let mut heights = alloc::vec![1usize; high];
        for ((cell, _), rows) in cells.iter().zip(&inside) { if cell.down == 1 { let height = &mut heights[cell.row as usize]; *height = (*height).max(rows.len()); } }
        // Lines stand under a head, and everywhere if rows could not be told apart without them.
        let open = cells.iter().all(|(cell, _)| cell.down == 1) && heights.iter().all(|&height| height == 1);
        let heads: Vec<bool> = (0..high).map(|row| cells.iter().any(|(cell, _)| cell.row as usize == row && cell.head)).collect();
        let lines: Vec<bool> = (0..=high).map(|row| row == 0 || row == high || !open || (heads[row - 1] && !heads[row])).collect();
        for ((cell, _), rows) in cells.iter().zip(&inside) {
            let down = cell.row as usize..cell.row as usize + usize::from(cell.down);
            let has: usize = heights[down.clone()].iter().sum::<usize>() + lines[down.start + 1..down.end].iter().filter(|line| **line).count();
            if rows.len() > has { heights[down.end - 1] += rows.len() - has; }
        }
        // The row each of the table's begins on; the line above it stands before.
        let mut tops = alloc::vec![0usize; high + 1];
        let mut y = 0;
        for row in 0..=high { y += usize::from(lines[row]); tops[row] = y; if row < high { y += heights[row]; } }
        let height = tops[high];
        let paper = Style::new(self.inks.text, self.inks.paper);
        let mut out: Vec<Row> = (0..height).map(|_| Row { cells: alloc::vec![Glyph { ch: ' ', style: paper, at: NOWHERE }; total], ..Row::default() }).collect();
        // Which ways the lines go from each cell of the screen: up, down, left, right.
        let mut ways = alloc::vec![0u8; height * total];
        for ((cell, part), rows) in cells.iter().zip(&mut inside) {
            let (first, last) = (cell.row as usize, cell.row as usize + usize::from(cell.down));
            let (left, right) = (starts[usize::from(cell.column)] - 1 - pad, starts[usize::from(cell.column)] + across(cell) + pad);
            let (top, bottom) = (tops[first], tops[last] - usize::from(lines[last]));
            let (above, under) = (lines[first].then(|| top - 1), lines[last].then_some(bottom));
            for y in [above, under].into_iter().flatten() { for x in left..=right { ways[y * total + x] |= if x > left { 4 } else { 0 } | if x < right { 8 } else { 0 }; } }
            let (from, to) = (above.unwrap_or(top), under.unwrap_or(bottom.saturating_sub(1)));
            // A line goes on through rows that nothing parts.
            for x in [left, right] { for y in from..=to { ways[y * total + x] |= if y > from || above.is_none() { 1 } else { 0 } | if y < to || under.is_none() { 2 } else { 0 }; } }
            let size = across(cell);
            let room = Range2 { from: left + 1, to: right };
            for (nth, y) in (top..bottom).enumerate() {
                let start = starts[usize::from(cell.column)];
                match rows.get_mut(nth).map(core::mem::take) {
                    Some(mut row) => {
                        row.cells.truncate(size);
                        for (cell, glyph) in out[y].cells[start..].iter_mut().zip(&row.cells) { *cell = *glyph; }
                        let nested = row.parts.len() > 1;
                        let seen = row.cells.len();
                        out[y].parts.extend(row.parts.into_iter().filter(|part| part.x <= seen).map(|part| Part { x: part.x + start, count: part.count.min(seen - part.x), room: if nested { Range2 { from: part.room.from + start, to: part.room.to + start } } else { room }, ..part }));
                    }
                    None => { let last = part.end - 1; let end = paragraphs[last].text().len(); out[y].parts.push(Part { paragraph: last, from: end, to: end, x: start, count: 0, room, end, below: true }); }
                }
            }
        }
        for (row, ways) in out.iter_mut().zip(ways.chunks(total)) {
            for (cell, &way) in row.cells.iter_mut().zip(ways) { if way != 0 { *cell = Glyph { ch: BOX[way as usize], style: Style::new(self.inks.signs, self.inks.paper), at: NOWHERE }; } }
            row.parts.sort_by_key(|part| part.room.from);
        }
        out
    }

    // How wide a paragraph is on one line, its longest word, and the least its cell can be.
    fn widths(&self, nth: usize, depth: usize, room: usize) -> (usize, usize, usize) {
        let paragraph = &self.document.paragraphs[nth];
        // A table within wants all there is.
        if let Some(Frame::Cell(cell)) = paragraph.within[depth..].iter().find(|frame| matches!(frame, Frame::Cell(_))) { return (room, 12, 2 * usize::from(cell.column + cell.across) + 1); }
        let lead = self.lead(nth, depth..paragraph.within.len()).0.len();
        let (mut line, mut word, mut lines, mut words) = (0, 0, 0, 0);
        for glyph in self.number(nth).into_iter().chain(self.glyphs(paragraph)) {
            if glyph.ch == '\n' { (line, word) = (0, 0); continue; }
            line += 1;
            word = if glyph.ch == ' ' { 0 } else { word + 1 };
            (lines, words) = (lines.max(line), words.max(word));
        }
        (lines + lead, words + lead, if lead > 0 { lead.min(6) + 2 } else { 1 })
    }
}

const BOX: [char; 16] = [' ', '│', '│', '│', '─', '┘', '┐', '┤', '─', '└', '┌', '├', '─', '┴', '┬', '┼'];

/// Widths that make up no more than there is room for: each has what it wants, or its least and a share of the rest.
fn shares(wants: &[usize], least: &[usize], needs: &[usize], room: usize) -> Vec<usize> {
    let sum = |of: &[usize]| of.iter().sum::<usize>();
    if sum(wants) <= room { return wants.to_vec(); }
    let least: Vec<usize> = least.iter().zip(wants).map(|(&least, &want)| least.min(want).max(1)).collect();
    let mut widths = least.clone();
    if sum(&least) <= room {
        let (rest, lacks) = (room - sum(&least), sum(wants) - sum(&least));
        for ((width, want), least) in widths.iter_mut().zip(wants).zip(&least) { *width += (want - least) * rest / lacks.max(1); }
    } else {
        // Even the words do not fit: the widest ones give way first.
        while sum(&widths) > room {
            let Some((widest, need)) = widths.iter_mut().zip(needs).filter(|(width, need)| **width > **need).max_by_key(|(width, _)| **width) else { break };
            *widest -= (*widest / 8).clamp(1, *widest - *need);
        }
    }
    // What division left over.
    let mut left = room.saturating_sub(sum(&widths));
    for (width, want) in widths.iter_mut().zip(wants) { let more = left.min(want.saturating_sub(*width)).min(1); *width += more; left -= more; }
    widths
}

/// The headings of a document: their level, their words and where they are.
pub fn outline(document: &Document) -> Vec<(u8, String, usize)> {
    document.paragraphs.iter().enumerate().filter(|(_, p)| crate::ends::of(p).is_none()).filter_map(|(nth, p)| { let level = match p.kind { Kind::Title => 0, Kind::Heading(level) => level, _ => return None }; Some((level, crate::clip::words(document, p).replace('\n', " "), nth)) }).collect()
}
