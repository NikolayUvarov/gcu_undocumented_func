//! The words of a document that are not in the dictionaries (258-APP-0345), marked where they are seen. No system calls:
//! tested on the host by tests/write_screen_host.rs.
use crate::doc::*;
use crate::editing::{fixed, Editor, Place};
use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use alloc::string::String;
use core::ops::Range;
use mind::spell::{plain, script, words_within, Script, Speller, NEAR};

/// A paragraph is looked up by parts of this many bytes, each once.
const PART: usize = 4 << 10;
/// The parts kept.
const KEPT: usize = 2000;
/// So many words are enough to tell what language they are of, and so many to be sure of it.
const ENOUGH: usize = 10;
const SURE: usize = 30;
/// What is looked at to tell what language a document is in: so many of its paragraphs, so much of each, and again after so
/// many changes.
const LOOKED: (usize, usize, u64) = (64, 512, 32);

/// The letters of a text's words: whether those in Latin ones are not English, and those in Cyrillic ones not Russian.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Foreign { latin: bool, cyrillic: bool }

/// How many words there are in Latin letters and in Russian ones, how many of these are not known, and how many have Cyrillic
/// letters that Russian has not.
#[derive(Default)]
struct Counts { latin: (usize, usize), russian: (usize, usize), slavic: usize }
impl Counts {
    fn add(&mut self, word: &str, known: bool) {
        if word.chars().nth(1).is_none() { return; }
        match script(&plain(word)) {
            Script::Latin => { self.latin.0 += 1; self.latin.1 += usize::from(!known); }
            Script::Russian => { self.russian.0 += 1; self.russian.1 += usize::from(!known); }
            Script::Other => self.slavic += usize::from(word.contains(|c| matches!(c, '\u{400}'..='\u{52F}'))),
            Script::Both => {}
        }
    }
    /// What they tell; where they are too few to, what is known of the whole document.
    fn foreign(&self, whole: Foreign) -> Foreign {
        // In a text of the language hardly one word of ten is not known, in one of another language mostly half of them and
        // more (knowledge/56): two of five tell it, three where there are few words, and one where the whole is of another one.
        let most = |(all, unknown): (usize, usize), whole: bool| if all < ENOUGH { whole } else { 5 * unknown > all * if whole { 1 } else if all < SURE { 3 } else { 2 } };
        let letters = 8 * self.slavic > self.russian.0 + self.slavic;
        Foreign { latin: most(self.latin, whole.latin), cyrillic: letters || most(self.russian, whole.cyrillic) }
    }
}

/// Whether what a paragraph says is written to be read.
pub fn prose(paragraph: &Paragraph) -> bool { !fixed(paragraph) && !matches!(paragraph.kind, Kind::Code | Kind::Rule) }

/// The words that are not known, of those beginning in one part of a paragraph.
fn unknown(document: &Document, paragraph: &Paragraph, part: usize, speller: &Speller, whole: Foreign) -> Vec<Range<usize>> {
    let text = paragraph.text();
    let (from, to) = (part * PART, (part * PART + PART).min(text.len()));
    if !prose(paragraph) || from >= to { return Vec::new(); }
    let bound = |at: usize| (0..=at.min(text.len())).rev().find(|&at| text.is_char_boundary(at)).unwrap_or(0);
    let (low, high) = (bound(from.saturating_sub(NEAR)), bound(to + NEAR));
    // A line's end and a picture's sign part words as spaces do, and are as long as three.
    let near = &text[low..high];
    let mut near = if near.contains([HARD, OBJECT]) { Cow::Owned(near.replace([HARD, OBJECT], "   ")) } else { Cow::Borrowed(near) };
    // So does what was taken out, but where that was in the middle of a word.
    let mut gone: Vec<Range<usize>> = Vec::new();
    for (range, _) in paragraph.rich.spans().filter(|(_, look)| document.gone(look.change)) { match gone.last_mut() { Some(last) if last.end == range.start => last.end = range.end, _ => gone.push(range) } }
    for gone in &gone {
        let (first, last) = (gone.start.clamp(low, high) - low, gone.end.clamp(low, high) - low);
        if first < last { near.to_mut().replace_range(first..last, &" ".repeat(last - first)); }
    }
    let letter = |c: char| c.is_alphanumeric() || mind::shape::mark(c);
    let halved = |word: &Range<usize>| gone.iter().any(|gone| (gone.end == word.start && text[..gone.start].ends_with(letter)) || (gone.start == word.end && text[gone.end..].starts_with(letter)));
    let mut found = Vec::new();
    let code: Vec<Range<usize>> = paragraph.rich.spans().filter(|(_, look)| look.marks & CODE != 0).map(|(range, _)| range).collect();
    let mut counts = Counts::default();
    words_within(near.as_bytes(), from - low, to - low, |at, word| {
        let range = low + at..low + at + word.len();
        if !(from..to).contains(&range.start) || code.get(code.partition_point(|code| code.end <= range.start)).is_some_and(|code| code.start < range.end) || halved(&range) { return; }
        let known = speller.knows(word);
        counts.add(word, known);
        if !known { found.push(range); }
    });
    // Words of another language are not judged.
    let foreign = counts.foreign(whole);
    found.retain(|range| match script(&plain(&text[range.clone()])) { Script::Latin => !foreign.latin, Script::Russian => !foreign.cyrillic, _ => true });
    found
}

/// What language a document is in, by some of its paragraphs.
fn language(document: &Document, speller: &Speller) -> Foreign {
    let mut counts = Counts::default();
    let step = document.paragraphs.len().div_ceil(LOOKED.0).max(1);
    for paragraph in document.paragraphs.iter().step_by(step).filter(|paragraph| prose(paragraph)) {
        let text = paragraph.text();
        words_within(text.as_bytes(), 0, text.len().min(LOOKED.1), |_, word| counts.add(word, speller.knows(word)));
    }
    counts.foreign(Foreign::default())
}

/// What is known of the document's words.
pub struct Spelling {
    pub speller: Option<Speller>,
    /// Those passed over until the program is left.
    pub skipped: Vec<String>,
    // The document that the parts are of, and what was found in them.
    version: u64,
    count: usize,
    found: BTreeMap<(usize, usize), Rc<[Range<usize>]>>,
    /// What language it is in, and at which version that was looked at.
    pub whole: Foreign,
    looked: Option<u64>,
    /// Another one whenever other words are known than before.
    pub stamp: u32,
}
impl Default for Spelling { fn default() -> Self { Self { speller: Speller::both(), skipped: Vec::new(), version: 0, count: 0, found: BTreeMap::new(), whole: Foreign::default(), looked: None, stamp: 0 } } }

impl Spelling {
    /// The words taken as known beside those of the dictionaries.
    pub fn own(&mut self, words: &[String]) {
        if let Some(speller) = &mut self.speller { speller.own = words.iter().chain(&self.skipped).cloned().collect(); }
        self.forget();
    }
    /// The document is another one.
    pub fn forget(&mut self) { self.found.clear(); self.looked = None; self.stamp = self.stamp.wrapping_add(1); }

    /// Looks what language the document is in.
    pub fn look(&mut self, document: &Document, version: u64) {
        let whole = self.speller.as_ref().map_or(Foreign::default(), |speller| language(document, speller));
        if whole != self.whole { self.forget(); }
        (self.whole, self.looked) = (whole, Some(version));
    }

    // What was not changed since stays.
    fn follow(&mut self, editor: &Editor) {
        let count = editor.document.paragraphs.len();
        if self.looked.is_none_or(|looked| editor.version.abs_diff(looked) >= LOOKED.2 || self.count != count) { self.look(&editor.document, editor.version); }
        if self.version == editor.version && self.count == count { return; }
        let changed = editor.changed_since(self.version);
        let found = core::mem::take(&mut self.found);
        if let Some(changed) = changed {
            let after = (changed.end + self.count).saturating_sub(count);
            self.found = found.into_iter().filter_map(|((nth, part), words)| if nth < changed.start { Some(((nth, part), words)) } else if nth >= after { Some(((nth + count - self.count, part), words)) } else { None }).collect();
        }
        (self.version, self.count) = (editor.version, count);
    }

    /// The words of a paragraph that are not known and are partly between two of its bytes; one that is typed is not finished.
    pub fn marked(&mut self, editor: &Editor, nth: usize, from: usize, to: usize) -> Vec<Range<usize>> {
        self.follow(editor);
        let Some(speller) = &self.speller else { return Vec::new() };
        let paragraph = &editor.document.paragraphs[nth];
        let to = to.min(paragraph.text().len());
        if from >= to || !prose(paragraph) { return Vec::new(); }
        if self.found.len() > KEPT { self.found.clear(); }
        let typed = editor.typing_at().filter(|place| place.paragraph == nth).map(|place| place.at);
        let mut all = Vec::new();
        for part in from.saturating_sub(NEAR) / PART..=(to - 1) / PART {
            let words = self.found.entry((nth, part)).or_insert_with(|| unknown(&editor.document, paragraph, part, speller, self.whole).into());
            all.extend(words.iter().filter(|word| word.end > from && word.start < to && !typed.is_some_and(|at| (word.start..=word.end).contains(&at))).cloned());
        }
        all
    }
}

/// The first word from a place on that is not known and begins before another place; an error: it was stopped.
pub fn next_unknown(document: &Document, from: Place, limit: Place, (speller, whole): (&Speller, Foreign), stop: fn() -> bool) -> Result<Option<(Place, usize)>, ()> {
    for nth in from.paragraph..=limit.paragraph.min(document.paragraphs.len() - 1) {
        let paragraph = &document.paragraphs[nth];
        let first = if nth == from.paragraph { from.at } else { 0 };
        for part in first / PART..paragraph.text().len().div_ceil(PART) {
            if stop() { return Err(()); }
            if let Some(word) = unknown(document, paragraph, part, speller, whole).into_iter().find(|word| word.start >= first) {
                let place = Place { paragraph: nth, at: word.start };
                return Ok((place < limit).then_some((place, word.end)));
            }
        }
    }
    Ok(None)
}
