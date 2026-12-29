//! A chapter's blocks as lines of a width (266-APP-0274): broken at spaces and hyphens, and within a word where much of
//! the line would be left empty; titles in the middle, verse and citations set in, an epigraph at the right
//! (266-APP-0275); a picture has lines of its own, with its words under it (266-APP-0276). No system calls: tested on the host by tests/read_host.rs.
use crate::book::{Align, Block, Look, Tone, PICTURE, PICTURE_END};
use crate::hyphen::Hyphens;
use alloc::vec::Vec;
use mind::picture;

/// A place a word may be broken at that the text itself gives; it is shown only there.
pub const SOFT: char = '\u{AD}';
/// How far a paragraph's first line is set in, and a step of what is set in as a whole.
const INDENT: usize = 3;
/// A word is broken when more than this part of the line would be left empty.
const EMPTY: usize = 8;
/// The narrowest page with a third of it left empty beside an epigraph.
const ASIDE: usize = 36;
/// A break in a paragraph's last word leaves so many characters for its last line, at least.
pub const LAST: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Text, /** An empty line. */ Blank, /** A strip of a picture. */ Picture }

/// A line of the screen: characters `from..to` of a block, the first of them the chapter's character `at`; or line `from`
/// of a picture's `to`. `high`: the lines of the page it takes, or pixels where a page is set in fonts (266-APP-0325); there
/// `wide` are the pixels its words are spread over, 0 as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line { pub kind: Kind, pub block: usize, pub from: usize, pub to: usize, pub at: usize, pub indent: usize, pub hyphen: bool, pub high: usize, pub wide: usize }

/// A block's characters, and how they are shown.
pub struct Shown { pub text: Vec<char>, pub look: Look, pub fixed: bool, /** The cells of the picture it is, or its pixels on a page set in fonts. */ pub picture: Option<(usize, usize)>, spans: Vec<crate::book::Span> }

impl Shown {
    pub fn new(text: Vec<char>, block: &Block, picture: Option<(usize, usize)>) -> Self { Self { text, look: block.look, fixed: block.fixed, picture, spans: block.spans.clone() } }
    /// Whether a picture has words of its own, which stand under it.
    pub fn worded(&self) -> bool { self.text.iter().copied().take(PICTURE.len()).eq(PICTURE.chars()) }
    /// The link a character is in.
    pub fn link(&self, i: usize) -> Option<usize> { self.tones(i).find_map(|tone| match tone { Tone::Link(link) => Some(link), _ => None }) }
    /// The tones of a character, from the outermost in.
    pub fn tones(&self, i: usize) -> impl Iterator<Item = Tone> + '_ { self.spans.iter().rev().filter(move |span| (span.from..span.to).contains(&i)).map(|span| span.tone) }
}

/// A chapter laid out.
pub struct Laid { pub blocks: Vec<Shown>, pub lines: Vec<Line>, pub length: usize, pub width: usize }

/// The pixels of a cell a picture is laid out for.
const CELL: (usize, usize) = (8, 16);

/// The cells a picture of so many pixels takes in at most `cols` by `rows`: never more than it has pixels for, `cell` of
/// them in each.
pub fn cells(size: (usize, usize), cell: (usize, usize), cols: usize, rows: usize) -> (usize, usize) {
    let own = (size.0.div_ceil(cell.0).max(1), size.1.div_ceil(cell.1).max(1));
    if own.0 <= cols && own.1 <= rows { return own; }
    let (cols, rows) = (cols.min(own.0).max(1), rows.min(own.1).max(1));
    match picture::fit(size, cols, rows) { (_, 0) => (cols, 1), fitted => fitted }
}

// The cells left of a block's lines, and the room they have.
fn set(block: &Block, width: usize) -> (usize, usize) {
    if width <= INDENT * 4 { return (0, width); }
    let aside = if block.aside && width >= ASIDE { width / 3 } else { 0 };
    let left = aside + (block.inset * INDENT).min(width / 4);
    match block.look { Look::Title | Look::Subtitle => (left + INDENT, width - left - 2 * INDENT), _ => (left, width - left) }
}

impl Laid {
    /// `rows`: the most lines a picture has with its words; with none it is only named.
    pub fn new(blocks: &[Block], length: usize, width: usize, rows: usize, hyphens: &Hyphens) -> Self {
        let width = width.max(1);
        let (mut texts, mut lines) = (Vec::with_capacity(blocks.len()), Vec::new());
        for (index, block) in blocks.iter().enumerate() {
            if block.gap { lines.push(Line { kind: Kind::Blank, block: index, from: 0, to: 0, at: block.at, indent: 0, hyphen: false, high: 1, wide: 0 }); }
            let mut text: Vec<char> = block.text.chars().collect();
            let (left, room) = set(block, width);
            // A paragraph's first line is set in, and all but the first of a line of verse that is too long for the page.
            let step = if room > INDENT * 4 { INDENT } else { 0 };
            // A line begins no further than the next block does, though a tab took more cells than one.
            let most = blocks.get(index + 1).map_or(usize::MAX, |next| next.at);
            let words = Some(hyphens).filter(|_| block.look == Look::Text && block.align == Align::Own);
            let mut pos = 0;
            let picture = block.picture.filter(|_| rows > 0).map(|size| {
                let worded = block.text.starts_with(PICTURE);
                let cells = cells(size, CELL, room, rows - (worded && rows > 1) as usize);
                lines.extend((0..cells.1).map(|row| Line { kind: Kind::Picture, block: index, from: row, to: cells.1, at: block.at, indent: left + (room - cells.0) / 2, hyphen: false, high: 1, wide: 0 }));
                // Its words stand under it, without the marks around them.
                if worded && text.last() == Some(&PICTURE_END) { text.pop(); }
                pos = if worded { PICTURE.len() } else { text.len() };
                cells
            });
            while picture.is_none() || pos < text.len() {
                let stepped = block.align == Align::Own && if block.look == Look::Verse { pos > 0 } else { block.indent && pos == 0 };
                let more = if stepped { step } else { 0 };
                let (to, hyphen) = if block.fixed { fixed(&text, pos, room) } else { fill(&text, pos, room - more, words) };
                let used = || text[pos..to].iter().filter(|&&ch| ch != SOFT).count() + hyphen as usize;
                let indent = left + match (block.look, block.align) { (Look::Title | Look::Subtitle | Look::Picture, _) | (_, Align::Middle) => (room - used().min(room)) / 2, (Look::Author, _) | (_, Align::Right) => room - used().min(room), _ => more };
                lines.push(Line { kind: Kind::Text, block: index, from: pos, to, at: (block.at + pos).min(most), indent, hyphen, high: 1, wide: 0 });
                pos = to;
                while pos < text.len() && (text[pos] == ' ' || text[pos] == SOFT) { pos += 1; }
                if pos >= text.len() { break; }
            }
            texts.push(Shown::new(text, block, picture));
        }
        Self { blocks: texts, lines, length, width }
    }

    /// The line `at` is on: the last that begins at it or before, the first of text if `at` is before them all.
    pub fn line_of(&self, at: usize) -> usize {
        let line = self.lines.partition_point(|line| line.at <= at).saturating_sub(1);
        // A picture's lines are all at one place: its first.
        match self.lines.get(line) { Some(found) if found.kind == Kind::Picture => line - found.from, _ => line }
    }

    /// The characters a line shows, each with its place in the block.
    pub fn shown(&self, line: &Line) -> impl Iterator<Item = (usize, char)> + '_ {
        let (from, to) = (line.from, line.to);
        let text: &[char] = if line.kind == Kind::Text { &self.blocks[line.block].text[from..to] } else { &[] };
        text.iter().enumerate().filter(|(_, &ch)| ch != SOFT).map(move |(i, &ch)| (from + i, ch))
    }
}

pub fn dash(ch: char) -> bool { matches!(ch, '—' | '–' | '-') }

// Where a line of `text` from `pos` on ends, its spaces kept: at the last space that fits, else where the width ends.
pub fn fixed(text: &[char], pos: usize, width: usize) -> (usize, bool) {
    if text.len() - pos <= width { return (text.len(), false); }
    let end = pos + width;
    let word = |i: &usize| text[*i] == ' ' && text[pos..*i].iter().any(|&ch| ch != ' ');
    ((pos..=end).rev().find(word).unwrap_or(end), false)
}

// Where a line of `text` from `pos` on ends in `room` cells, and whether a hyphen is shown there; without `hyphens` no word
// is broken but at a place of its own.
fn fill(text: &[char], pos: usize, room: usize, hyphens: Option<&Hyphens>) -> (usize, bool) {
    // The cells the line has at its last place to end, and that place.
    let (mut used, mut best, mut i) = (0usize, None::<(usize, usize, bool)>, pos);
    while i < text.len() {
        let ch = text[i];
        match ch {
            SOFT => if used < room { best = Some((used, i, true)); },
            ' ' => {
                // A dash stays with the word before it, and the one a speech begins with, with the word after.
                let next = text[i..].iter().position(|&ch| ch != ' ').map(|n| i + n);
                let before_dash = next.is_some_and(|n| dash(text[n]) && text.get(n + 1).is_none_or(|&ch| ch == ' '));
                let after_dash = i == pos || text[pos..i].iter().all(|&ch| dash(ch) || ch == ' ');
                if !before_dash && !after_dash && text[i - 1] != ' ' { best = Some((used, i, false)); }
                used += 1;
            }
            _ => {
                if used >= room { break; }
                used += 1;
                let goes_on = i > pos && text.get(i + 1).is_some_and(|ch| ch.is_alphanumeric());
                if goes_on && (ch == '/' || dash(ch) && text[i - 1].is_alphanumeric()) { best = Some((used, i + 1, false)); }
            }
        }
        i += 1;
    }
    if i >= text.len() { return (text.len(), false); }
    let left = room - best.map_or(0, |b| b.0).min(room);
    if let Some(hyphens) = hyphens.filter(|_| left * EMPTY > room) {
        if let Some(at) = part(text, pos, i, room, best.is_none(), hyphens).filter(|&at| best.is_none_or(|b| at > b.1)) { return (at, true); }
    }
    match best { Some((_, at, hyphen)) => (at, hyphen), None => ((pos + 1..=i).rev().find(|&at| text[at - 1] != ' ').unwrap_or(pos + 1), false) }
}

// The last place to break the word at `i`, which does not fit in `room` cells from `pos` on; an address has none, and a
// word with a hyphen of its own is broken only there, unless it is all the line has (`alone`).
fn part(text: &[char], pos: usize, i: usize, room: usize, alone: bool, hyphens: &Hyphens) -> Option<usize> {
    let end = |mut step: usize, take: &dyn Fn(char) -> bool| { while step < text.len() && take(text[step]) { step += 1; } step };
    let start = |mut step: usize, take: &dyn Fn(char) -> bool| { while step > pos && take(text[step - 1]) { step -= 1; } step };
    let token = start(i, &|ch| ch != ' ')..end(i, &|ch| ch != ' ');
    if text[token.clone()].iter().any(|&ch| ch == SOFT || matches!(ch, '/' | '@' | '_' | '\\') || ch.is_ascii_digit()) { return None; }
    if !alone && text[token].iter().any(|&ch| dash(ch)) { return None; }
    let word = start(i, &char::is_alphabetic)..end(i, &char::is_alphabetic);
    let from = word.start;
    hyphens.places(&text[word]).into_iter().map(|place| from + place).filter(|&at| at > pos && at - pos < room && at + LAST <= text.len()).max()
}
