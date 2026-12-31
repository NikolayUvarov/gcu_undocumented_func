//! What is searched for in a document, and what comes in its place (258-APP-0339): paragraph by paragraph, the signs of notes
//! and pictures left alone. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::doc::*;
use crate::editing::{fixed, Place};
use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::regex::{Error, Options, Regex, Replacement, Search};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query { pub text: String, pub case: bool, pub words: bool, pub regular: bool }

impl Query {
    pub fn compile(&self) -> Result<Regex, Error> {
        let options = Options { ignore_case: !self.case, whole_words: self.words };
        if self.regular { Regex::new(&self.text, options) } else { Regex::literal(&self.text, options) }
    }
    pub fn replacement(&self, with: &str, regex: &Regex) -> Result<Replacement, Error> { if self.regular { Replacement::new(with, regex, "\n") } else { Ok(Replacement::literal(with)) } }
}

// The text as it is read: a line's end of the file is a space.
fn read(paragraph: &Paragraph) -> Cow<'_, str> { if paragraph.raw() || !paragraph.text().contains(SOFT) { Cow::Borrowed(paragraph.text()) } else { Cow::Owned(paragraph.text().replace(SOFT, " ")) } }

fn each(paragraph: &Paragraph, search: &mut Search, from: usize, mut take: impl FnMut(&Search, &str, Range<usize>) -> bool) {
    let text = read(paragraph);
    let mut at = from;
    while let Ok(Some((start, end))) = search.find(text.as_bytes(), at, &mut || false) {
        if end > start && !take(search, &text, start..end) { return; }
        at = if end > start { end } else { end + text[end..].chars().next().map_or(1, char::len_utf8) };
        if at > text.len() { return; }
    }
}

/// The first match after a place or before it, and whether the search went over the document's end for it.
pub fn find(document: &Document, regex: &Regex, from: Place, back: bool) -> Option<(Place, Place, bool)> {
    let mut search = Search::new(regex);
    let count = document.paragraphs.len();
    // The paragraph one begins in comes twice: what is beyond the place first, the rest of it last.
    for step in 0..=count {
        let nth = if back { (from.paragraph + count - step % count) % count } else { (from.paragraph + step) % count };
        let mut found = None;
        each(&document.paragraphs[nth], &mut search, if step == 0 && !back { from.at } else { 0 }, |_, _, range| {
            if back { if step == 0 && range.end > from.at { return false; } found = Some(range); return true; }
            found = Some(range);
            false
        });
        if let Some(range) = found { return Some((Place { paragraph: nth, at: range.start }, Place { paragraph: nth, at: range.end }, if back { nth > from.paragraph || step == count } else { nth < from.paragraph || step == count })); }
    }
    None
}

/// What each match between two places is replaced with: its paragraph, its bytes and the words for them.
pub fn replaced(document: &Document, regex: &Regex, with: &Replacement, from: Place, to: Place) -> Vec<(usize, Range<usize>, String)> {
    let mut search = Search::new(regex);
    let mut all = Vec::new();
    for nth in from.paragraph..=to.paragraph {
        let paragraph = &document.paragraphs[nth];
        if fixed(paragraph) || paragraph.kind == Kind::Rule { continue; }
        let end = if nth == to.paragraph { to.at } else { paragraph.text().len() };
        each(paragraph, &mut search, if nth == from.paragraph { from.at } else { 0 }, |search, text, range| {
            if range.end > end { return false; }
            if text[range.clone()].contains(OBJECT) { return true; }
            let mut words = Vec::new();
            if !with.write(search, &text.as_bytes(), &mut words, 1 << 20) { return false; }
            let words = String::from_utf8_lossy(&words).replace('\n', if paragraph.raw() { "\n" } else { "\u{2028}" });
            all.push((nth, range, words));
            true
        });
    }
    all
}
