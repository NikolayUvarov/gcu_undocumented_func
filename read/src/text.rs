//! A plain text as a book (266-APP-0274): cut into pieces at the ends of paragraphs, its lines joined into paragraphs
//! where the file broke them at a column, or left as they are. No system calls: tested on the host by tests/read_host.rs.
use crate::book::{Block, Book, Lines};
use crate::charset::{self, Charset};
use crate::flow::hidden;
use alloc::string::String;
use alloc::vec::Vec;

/// A piece ends at the first end of a paragraph after so many bytes, and by the second number at any line or space.
const PIECE: usize = 32 * 1024;
const PIECE_MOST: usize = 64 * 1024;
/// Lines looked at to tell at which column a file broke its lines, and what is taken for one: verse is narrower.
const LOOKED: usize = 4000;
const COLUMN: core::ops::RangeInclusive<usize> = 45..=120;
/// How far short of the column a line may stop though the next word would have fitted.
const SLACK: usize = 6;
const TAB: usize = 8;

pub struct Text { bytes: Vec<u8>, pub charset: Charset, pieces: Vec<(usize, usize)>, column: Option<usize>, long: bool, pub as_is: bool }

impl Text {
    /// `bytes` in `charset`, or in the one they look like.
    pub fn new(bytes: Vec<u8>, charset: Option<Charset>, as_is: bool) -> Self {
        let charset = charset.unwrap_or_else(|| charset::guess(&bytes));
        let from = charset::mark(&bytes).filter(|mark| mark.0 == charset).map_or(0, |mark| mark.1);
        let pieces = cut(&bytes, from, charset);
        let mut text = Self { bytes, charset, pieces, column: None, long: false, as_is };
        (text.column, text.long) = text.broken_at();
        text
    }

    fn piece(&self, piece: usize) -> String { self.pieces.get(piece).map_or(String::new(), |&(from, to)| self.charset.decode(&self.bytes[from..to])) }

    // The column lines were broken at: most of the long ones that go on had no room for the next word, and those after them
    // seldom begin with a capital, as verse does (knowledge/42); and whether a line is a whole paragraph, as some are longer
    // than any column.
    fn broken_at(&self) -> (Option<usize>, bool) {
        // A line's length, its first word's, how far it is set in, and whether it begins with a capital.
        let mut lines: Vec<(usize, usize, usize, bool)> = Vec::new();
        for piece in 0..self.pieces.len() {
            if lines.len() >= LOOKED { break; }
            let text = self.piece(piece);
            lines.extend(split(&text).map(|(_, line)| (line.trim_end().chars().count(), word(line), set_in(line), line.chars().find(|ch| ch.is_alphabetic()).is_some_and(char::is_uppercase))));
        }
        let mut lengths: Vec<usize> = lines.iter().map(|line| line.0).filter(|&n| n > 0).collect();
        if lengths.is_empty() { return (None, false); }
        lengths.sort_unstable();
        // One line in a hundred may be longer than the rest: an address, a heading.
        let column = lengths[(lengths.len() - 1) * 99 / 100];
        let long = || lines.windows(2).filter(|pair| pair[0].0 * 2 >= column && pair[1].0 > 0 && pair[1].2 <= pair[0].2);
        let (count, full) = (long().count(), long().filter(|pair| is_full(pair[0].0, pair[1].1, column)).count());
        let capitals = long().filter(|pair| pair[1].3).count();
        ((COLUMN.contains(&column) && full > 2 && full * 3 > count * 2 && capitals * 2 < count).then_some(column), column > *COLUMN.end())
    }
}

// The lines of `text` with the character each begins at; an end is \n, \r\n or \r.
fn split(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = Some(text);
    let mut at = 0;
    core::iter::from_fn(move || {
        let text = rest.filter(|text| !text.is_empty())?;
        let end = text.find(['\n', '\r']);
        let line = &text[..end.unwrap_or(text.len())];
        let from = at;
        at += line.chars().count();
        rest = end.map(|end| {
            let two = text[end..].starts_with("\r\n");
            at += 1 + two as usize;
            &text[end + 1 + two as usize..]
        });
        Some((from, line))
    })
}

// How many spaces a line begins with.
fn set_in(line: &str) -> usize { line.chars().take_while(|ch| ch.is_whitespace()).count() }

// The length of a line's first word.
fn word(line: &str) -> usize { line.trim_start().chars().take_while(|ch| !ch.is_whitespace()).count() }

// Whether a line of `length` stopped because a word of `next` did not fit before `column`.
fn is_full(length: usize, next: usize, column: usize) -> bool { length + 1 + next + SLACK >= column && length * 2 >= column }

// Where the pieces of `bytes` from `from` on begin and end.
fn cut(bytes: &[u8], from: usize, charset: Charset) -> Vec<(usize, usize)> {
    let unit = charset.unit();
    let high = (charset == Charset::Utf16Be) as usize;
    // The ASCII character at `at`, if there is one.
    let ascii = |at: usize| match (bytes.get(at..at + unit), unit) { (Some([b]), 1) => *b, (Some(two), 2) if two[1 - high] == 0 => two[high], _ => 0xFF };
    let (mut pieces, mut start) = (Vec::new(), from);
    while bytes.len() - start > PIECE_MOST {
        let (mut line, mut space, mut end) = (None, None, None);
        let mut at = start + PIECE;
        while at < start + PIECE_MOST {
            let here = ascii(at);
            if here == b'\n' {
                let next = ascii(at + unit);
                if matches!(next, b'\n' | b'\r' | b' ' | b'\t') { end = Some(at + unit); break; }
                line = line.or(Some(at + unit));
            } else if here == b' ' { space = space.or(Some(at + unit)); }
            at += unit;
        }
        // With neither a line nor a space, between two characters.
        let mut to = end.or(line).or(space).unwrap_or(at);
        while charset == Charset::Utf8 && to < bytes.len() && bytes[to] & 0xC0 == 0x80 { to += 1; }
        if charset.unit() == 2 && to + 1 < bytes.len() && (0xDC..0xE0).contains(&bytes[to + 1 - high]) { to += 2; }
        pieces.push((start, to));
        start = to;
    }
    if start < bytes.len() || pieces.is_empty() { pieces.push((start, bytes.len())); }
    pieces
}

// Whether the hyphen between two halves of a word at a line's end is the word's own, as in из-за and кто-то.
fn keeps_hyphen(before: &str, after: &str) -> bool {
    let first = |text: &str| -> String { text.chars().take_while(|ch| ch.is_alphabetic()).flat_map(char::to_lowercase).collect() };
    let last = before.rsplit(|ch: char| !ch.is_alphabetic()).next().unwrap_or("").to_lowercase();
    ["кое", "кой", "из", "по", "во", "в"].contains(&last.as_str()) || ["то", "либо", "нибудь", "таки", "ка"].contains(&first(after).as_str())
}

// A line's text for the screen: no characters that are not shown, tabs as spaces to the next stop, or as one in a paragraph.
fn shown(line: &str, as_is: bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for ch in line.trim_end().chars() {
        let count = match ch { '\t' if as_is => TAB - column % TAB, _ if !ch.is_control() && hidden(ch) => 0, _ => 1 };
        for _ in 0..count { out.push(if ch.is_control() { ' ' } else { ch }); }
        column += count;
    }
    out
}

impl Book for Text {
    fn chapters(&self) -> usize { self.pieces.len() }
    fn weight(&self, piece: usize) -> usize { self.pieces.get(piece).map_or(0, |&(from, to)| to - from) }
    fn joined(&self, _: usize) -> bool { true }
    fn charset(&self) -> Charset { self.charset }
    fn lines(&self) -> Lines { if self.as_is { Lines::AsIs } else if self.column.is_some() { Lines::Joined } else { Lines::Paragraphs } }
    fn again(&mut self, charset: Option<Charset>, as_is: bool) { *self = Self::new(core::mem::take(&mut self.bytes), charset, as_is); }

    fn chapter(&self, piece: usize) -> (Vec<Block>, usize) {
        let text = self.piece(piece);
        let column = self.column.filter(|_| !self.as_is);
        // The margin the whole piece is set in by.
        let margin = split(&text).filter(|(_, line)| !line.trim().is_empty()).map(|(_, line)| set_in(line)).min().unwrap_or(0);
        let mut blocks: Vec<Block> = Vec::new();
        // An empty line was met; the length of the line before, when its paragraph may go on.
        let (mut gap, mut open) = (false, None::<usize>);
        for (at, line) in split(&text) {
            // A form feed ends a page of the file: an empty line here.
            if line.chars().all(|ch| ch.is_whitespace() || ch.is_control() || hidden(ch)) { gap = !blocks.is_empty() || piece > 0; open = None; continue; }
            let indent = set_in(line) > margin;
            let length = line.trim_end().chars().count();
            if let (Some(column), Some(before), false) = (column, open, indent) {
                if let Some(block) = blocks.last_mut().filter(|_| is_full(before, word(line), column)) {
                    let more = shown(line, false);
                    let more = more.trim_start();
                    let hyphen = block.text.ends_with('-') && block.text.trim_end_matches('-').ends_with(char::is_alphabetic) && more.starts_with(char::is_lowercase);
                    if !hyphen { block.text.push(' '); } else if !keeps_hyphen(block.text.trim_end_matches('-'), more) { block.text.pop(); }
                    block.text.push_str(more);
                    open = Some(length);
                    continue;
                }
            }
            let whole = shown(line, self.as_is);
            let block = if self.as_is { Block { text: whole, at, gap, fixed: true, ..Block::default() } } else { Block { text: String::from(whole.trim_start()), at: at + set_in(line), gap, indent: indent || self.long && !gap, ..Block::default() } };
            blocks.push(block);
            (gap, open) = (false, Some(length));
        }
        (blocks, text.chars().count())
    }
}
