//! Captions and the numbers in them (258-APP-0372): a number among the words says how many of its series there are up to there, the
//! figures or the tables or whatever its word is. They are counted anew after each step, so none is ever old. No system calls:
//! tested on the host by tests/write_captions.rs.
use crate::doc::*;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// The longest name of a series, in characters, as Word has it.
pub const LONGEST: usize = 40;

/// The name of the series that a word stands for: in Word's files one has letters, digits, `_` and points, as `Abb.`.
pub fn named(word: &str) -> Option<String> {
    let name: String = word.split_whitespace().collect::<Vec<_>>().join("_");
    (name.starts_with(char::is_alphabetic) && name.chars().count() <= LONGEST && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))).then_some(name)
}

/// Whether numbers there are counted: those in notes, heads and feet say what the last one before them does. Those in a box are
/// counted where its sign stands.
pub fn numbered(within: &[Frame]) -> bool { !within.iter().any(|frame| matches!(frame, Frame::Note(_) | Frame::End(_))) }
/// Whether headings there are counted, and stand in lists of contents.
pub fn counted(within: &[Frame]) -> bool { !within.iter().any(|frame| matches!(frame, Frame::Note(_) | Frame::Box(_) | Frame::End(_))) }

/// Whether a document has any.
pub fn any(document: &Document) -> bool { document.things.iter().any(|thing| matches!(thing, Thing::Nth { .. })) }

/// The series of each thing, by the order their names are met in, and those names; one name in small letters is one series.
fn rows(document: &Document) -> (Vec<Option<usize>>, usize) {
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    let of = document.things.iter().map(|thing| { let Thing::Nth { of, .. } = thing else { return None }; let next = names.len(); Some(*names.entry(of.to_lowercase()).or_insert(next)) }).collect();
    (of, names.len())
}

/// The numbers of a document as they are at their places: by the paragraphs that have some, those of each in its order.
fn numbers(document: &Document) -> BTreeMap<usize, Vec<u32>> {
    let (of, count) = rows(document);
    let boxes = if document.things.iter().any(|thing| matches!(thing, Thing::Box(_))) { crate::boxes::shown(document) } else { BTreeMap::new() };
    let (mut counts, mut all) = (alloc::vec![0u32; count], BTreeMap::new());
    for nth in 0..document.paragraphs.len() { if boxes.is_empty() || !crate::boxes::of(&document.paragraphs[nth]).is_some_and(|id| boxes.contains_key(&id)) { number(document, nth, &of, &boxes, &mut counts, &mut all); } }
    all
}
fn number(document: &Document, nth: usize, of: &[Option<usize>], boxes: &BTreeMap<Id, crate::boxes::Called>, counts: &mut [u32], all: &mut BTreeMap<usize, Vec<u32>>) {
    let paragraph = &document.paragraphs[nth];
    let here = numbered(&paragraph.within);
    let mut own = Vec::new();
    for (range, look) in paragraph.rich.spans() {
        // The words of a box come where it is called.
        if let Some(one) = boxes.get(&look.object).filter(|one| (one.paragraph, one.at) == (nth, range.start)) { for nth in one.range.clone() { number(document, nth, of, boxes, counts, all); } }
        let Some(series) = (look.object as usize).checked_sub(1).and_then(|at| of.get(at).copied().flatten()) else { continue };
        // Two of them side by side are two numbers.
        for _ in paragraph.rich.text[range].chars() {
            let gone = document.gone(look.change);
            if here && !gone { counts[series] += 1; }
            own.push(counts[series] + u32::from(here && gone));
        }
    }
    if !own.is_empty() { all.insert(nth, own); }
}

/// Each number of a series is made what it is at its place; gives the paragraphs from the first to the last that this changed.
pub fn renumbered(document: &mut Document) -> Option<Range<usize>> {
    if !any(document) { return None; }
    // The numbers there are, by their things, for others to be had once only.
    let mut known: BTreeMap<(String, u32, Option<String>), Id> = BTreeMap::new();
    let mut changed: Option<Range<usize>> = None;
    for (nth, numbers) in numbers(document) {
        let paragraph = &document.paragraphs[nth];
        // What each says now.
        let said = paragraph.rich.spans().filter_map(|(range, look)| match document.get(look.object) { Some(Thing::Nth { is, .. }) => Some(paragraph.rich.text[range].chars().map(move |_| *is)), _ => None }).flatten();
        if said.eq(numbers.iter().copied()) { continue; }
        let was = core::mem::take(&mut document.paragraphs[nth].rich);
        let (mut rich, mut numbers) = (Rich::default(), numbers.into_iter());
        for (range, look) in was.spans() {
            let Some(Thing::Nth { of, .. }) = document.get(look.object) else { rich.push(&was.text[range], look); continue };
            let (of, name) = (of.clone(), document.originals.get(&look.object).cloned());
            for (c, is) in was.text[range].chars().zip(numbers.by_ref()) {
                if known.is_empty() { known = document.things.iter().enumerate().filter_map(|(nth, thing)| match thing { Thing::Nth { of, is } => { let id = nth as Id + 1; Some(((of.clone(), *is, document.originals.get(&id).cloned()), id)) } _ => None }).collect(); }
                let object = *known.entry((of.clone(), is, name.clone())).or_insert_with(|| {
                    let id = document.thing(Thing::Nth { of: of.clone(), is });
                    if let Some(name) = &name { document.originals.insert(id, name.clone()); }
                    id
                });
                rich.push(c.encode_utf8(&mut [0; 4]), Look { object, ..look });
            }
        }
        document.paragraphs[nth].rich = rich;
        changed = Some(changed.map_or(nth, |all| all.start)..nth + 1);
    }
    changed
}

/// Whether a paragraph has pictures among the words and nothing else that is seen.
pub fn pictured(document: &Document, paragraph: &Paragraph) -> bool {
    let mut any = false;
    paragraph.kind == Kind::Body && paragraph.rich.spans().filter(|(_, look)| !document.gone(look.change)).all(|(range, look)| match document.get(look.object) {
        Some(Thing::Image { site, .. }) => { any |= site.is_none(); site.is_none() }
        Some(Thing::Kept(kept)) => kept.stands == Stands::Mark,
        Some(Thing::Spot(_)) => true,
        Some(_) => false,
        None => paragraph.rich.text[range].chars().all(char::is_whitespace),
    }) && any
}

/// What a caption may be of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of { Picture, Table }
// What stands beside a paragraph that is in no deeper a container: the table that ends or begins there, or the picture.
fn beside(document: &Document, here: &Paragraph, other: usize) -> Option<Of> {
    let other = document.paragraphs.get(other)?;
    let same = shared(&here.within, &other.within);
    if same == here.within.len() && matches!(other.within.get(same), Some(Frame::Cell(_))) { return Some(Of::Table); }
    (same == here.within.len() && same == other.within.len() && pictured(document, other)).then_some(Of::Picture)
}
/// The first paragraph of the table that ends right before `at`, whose cells stand at this depth.
fn began(document: &Document, at: usize, depth: usize) -> usize {
    let all = &document.paragraphs;
    let Some(last) = at.checked_sub(1).and_then(|at| all[at].within.get(depth)) else { return at };
    at - all[..at].iter().rev().take_while(|p| p.within.get(depth).is_some_and(|frame| frame.akin(last))).count()
}

/// What a caption is of, and whether that stands before it.
pub fn of(document: &Document, nth: usize) -> Option<(Of, bool)> {
    let here = document.paragraphs.get(nth).filter(|p| p.kind == Kind::Caption)?;
    let (before, after) = (nth.checked_sub(1).and_then(|other| beside(document, here, other)), beside(document, here, nth + 1));
    // What has a caption above it already leaves this one to what follows.
    let taken = before.is_some_and(|what| {
        let first = match what { Of::Picture => nth - 1, Of::Table => began(document, nth, here.within.len()) };
        after.is_some() && first.checked_sub(1).is_some_and(|other| document.paragraphs[other].kind == Kind::Caption && of(document, other).is_some_and(|(_, before)| !before))
    });
    match (before, after) { (Some(what), _) if !taken => Some((what, true)), (_, Some(what)) => Some((what, false)), _ => None }
}
/// Whether a paragraph is on one page with what follows it: a picture with the caption below it, a caption with what it is of.
pub fn stays(document: &Document, nth: usize) -> bool {
    match document.paragraphs[nth].kind {
        Kind::Caption => of(document, nth).is_some_and(|(_, before)| !before),
        Kind::Body => document.paragraphs.get(nth + 1).is_some_and(|next| next.kind == Kind::Caption) && of(document, nth + 1) == Some((Of::Picture, true)),
        _ => false,
    }
}

/// The word that a new caption begins with: that of the last one of its sort, or as the text's own tongue has it.
pub fn usual(document: &Document, what: Of) -> String {
    for nth in (0..document.paragraphs.len()).rev() {
        if document.paragraphs[nth].kind != Kind::Caption || of(document, nth).is_none_or(|(of, _)| of != what) { continue; }
        let rich = &document.paragraphs[nth].rich;
        let Some((range, _)) = rich.spans().find(|(_, look)| matches!(document.get(look.object), Some(Thing::Nth { .. }))) else { continue };
        let word = rich.text[..range.start].trim();
        if named(word).is_some() { return word.into(); }
    }
    String::from(match (crate::contents::cyrillic(document), what) { (true, Of::Picture) => "Рисунок", (true, Of::Table) => "Таблица", (false, Of::Picture) => "Figure", (false, Of::Table) => "Table" })
}

/// The words of a new caption around its number.
pub fn around(word: &str, words: &str) -> [String; 2] { [format!("{} ", word.trim()), if words.trim().is_empty() { String::new() } else { format!(". {}", words.trim()) }] }
/// A number as it is shown; one that has none before it, in a note, is none.
pub fn shown(is: u32) -> String { if is == 0 { String::from("?") } else { format!("{is}") } }

/// For a file whose notes, heads and feet have no such numbers: their digits stand there.
pub fn without(document: &mut Document) {
    for nth in 0..document.paragraphs.len() {
        if numbered(&document.paragraphs[nth].within) { continue; }
        let mut rich = Rich::default();
        let was = core::mem::take(&mut document.paragraphs[nth].rich);
        for (range, look) in was.spans() { match document.get(look.object) { Some(Thing::Nth { is, .. }) => rich.push(&shown(*is), Look { object: 0, ..look }), _ => rich.push(&was.text[range], look) } }
        document.paragraphs[nth].rich = rich;
    }
}
