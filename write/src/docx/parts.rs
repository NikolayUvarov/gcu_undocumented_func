//! The parts of a `.docx` document that have papers of their own (000-APP-0384). In the file they are said by sections: one that
//! begins a page begins a part here, and its paper is the one that most of the text up to the next such section is on. What the
//! sections say of themselves stays; only where a part begins elsewhere, or on another paper, they are changed or made. No system
//! calls: tested on the host by tests/write_docx_host.rs.
use super::blank;
use super::ends::{self, sections};
use super::package::PARTS;
use super::section::{alike, paper, papered, Columns};
use crate::doc::*;
use crate::ends::Start;
use crate::office::xml::{attributes, children, first, inside, text};
use crate::paper::Paper;
use crate::sheets;
use crate::styles::{Line, Says};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::said;

/// What a section says before how it begins (ECMA-376-1, 17.6.17).
const BEFORE: [&str; 4] = ["w:headerReference", "w:footerReference", "w:footnotePr", "w:endnotePr"];
/// What the text has for a section's end in a paragraph.
const END: &str = "section";

/// What is said of a section, without what stands around it.
fn section(raw: &str) -> &str { children(raw).into_iter().find(|(name, _)| *name == "w:sectPr").map_or("", |(_, whole)| whole) }
/// Whether a section begins a page, and is not among the words of the one before it.
pub fn turns(raw: &str) -> bool {
    let kind = children(inside(section(raw))).into_iter().find(|(name, _)| *name == "w:type").and_then(|(_, whole)| first(whole));
    !matches!(kind.as_ref().and_then(|tag| said(tag, "val")), Some("continuous" | "nextColumn"))
}
/// Which number the first page of a section has by how it begins: the next one that is even or odd, or the next one.
pub fn pair(raw: &str) -> Start {
    let kind = children(inside(section(raw))).into_iter().find(|(name, _)| *name == "w:type").and_then(|(_, whole)| first(whole));
    match kind.as_ref().and_then(|tag| said(tag, "val")) { Some("evenPage") => Start::Even, Some("oddPage") => Start::Odd, _ => Start::On }
}
/// Whether a section says nothing but its paper and that it begins a page, or goes on in it: so much every kind of file can say. Heads
/// and feet that are not those of all pages are told for themselves.
pub fn plain(raw: &str) -> bool { says(raw, false) }
/// Whether its pages are as it says: in its columns and with its numbers too.
pub fn shown(raw: &str) -> bool { says(raw, true) }
fn says(raw: &str, on_pages: bool) -> bool {
    children(inside(section(raw))).into_iter().all(|(name, whole)| match name {
        "w:pgSz" | "w:pgMar" | "w:docGrid" | "w:headerReference" | "w:footerReference" | "w:titlePg" => true,
        "w:type" => first(whole).is_none_or(|tag| matches!(said(&tag, "val"), None | Some("nextPage" | "continuous")) || on_pages && matches!(said(&tag, "val"), Some("nextColumn" | "evenPage" | "oddPage"))),
        "w:cols" if on_pages => true,
        "w:pgNumType" if on_pages => ends::counted(whole),
        "w:cols" => first(whole).is_none_or(|tag| matches!(said(&tag, "num"), None | Some("1"))),
        _ => false,
    })
}
/// The section beginning another way; `stays`: what of it is as before.
fn begun(raw: &str, kind: &str, stays: impl Fn(&str, &str) -> Option<String>) -> String {
    let own = section(raw);
    let mut out = String::from(if own.is_empty() { "<w:sectPr" } else { own[..own.find('>').unwrap_or(own.len())].trim_end_matches('/') });
    out.push('>');
    let mut new = Some(format!("<w:type w:val=\"{kind}\"/>"));
    for (name, whole) in children(inside(own)) {
        if name == "w:type" { continue; }
        let Some(whole) = stays(name, whole) else { continue };
        if !BEFORE.contains(&name) { out.extend(new.take()); }
        out.push_str(&whole);
    }
    out.extend(new);
    out.push_str("</w:sectPr>");
    out
}
/// What follows in the same section on a page of its own: it has the heads and the feet from there, and its first page is no first one.
fn second(raw: &str) -> String {
    begun(raw, "nextPage", |name, whole| match name {
        "w:headerReference" | "w:footerReference" | "w:titlePg" => None,
        "w:pgNumType" => { let mut own = attributes(&first(whole)?); own.retain(|(name, _)| name != "w:start"); (!own.is_empty()).then(|| format!("<w:pgNumType{}/>", text(&own))) }
        _ => Some(whole.into()),
    })
}

/// The papers of the parts that sections are in: what the file says, and what a document here has. How far heads are from the
/// edge makes no other paper where there are none.
fn papers(all: &[(&str, usize)], part: &dyn Fn(&str) -> Option<String>, headed: bool) -> Vec<[Paper; 2]> {
    let mut out: Vec<[Paper; 2]> = Vec::with_capacity(all.len());
    while out.len() < all.len() {
        let from = out.len();
        let to = (from + 1..all.len()).find(|&nth| turns(all[nth].0)).unwrap_or(all.len());
        let own = ends::main(&all[from..to], part).1.unwrap_or_default();
        let shown = match out.last() { Some([_, before]) if !headed && alike(&own, before) => *before, _ => own };
        out.resize(to, [own, shown]);
    }
    out
}

fn headed(document: &Document) -> bool { document.paragraphs.iter().any(|p| crate::ends::of(p).is_some()) }
/// Whether the text of the file has a paragraph for this one.
fn there(paragraph: &Paragraph) -> bool { !matches!(paragraph.kind, Kind::Kept | Kind::Matter) && !matches!(paragraph.within.first(), Some(Frame::Note(_) | Frame::Box(_) | Frame::End(_))) }
/// What has the end of a section: a sign among the words of a paragraph, or what the file has of an index or of a list of contents
/// as a whole, which the end stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By { Sign, Thing(Id), List(Id) }
/// What is said of the sections that end in a paragraph.
fn ended<'a>(document: &'a Document, paragraph: &Paragraph) -> Vec<(By, &'a str)> {
    if paragraph.within.iter().any(Frame::cages) { return Vec::new(); }
    let within = |by: By, raw: &'a str| if raw.contains("<w:sectPr") { sections(raw).into_iter().map(|(raw, _)| raw).filter(|raw| !raw.is_empty()).map(|raw| (by, raw)).collect() } else { Vec::new() };
    if let (Kind::Contents(_), Some(raw)) = (paragraph.kind, document.originals.get(&paragraph.face)) { return within(By::List(paragraph.face), raw); }
    if let Some(kept) = document.alone(paragraph) { return within(By::Thing(paragraph.rich.runs[0].look.object), &kept.file); }
    paragraph.rich.runs.iter().rev().find_map(|run| match document.get(run.look.object) { Some(Thing::Kept(kept)) if kept.what == END => Some((By::Sign, kept.file.as_str())), _ => None }).into_iter().collect()
}
/// The first paragraph of the text after another one.
fn after(document: &Document, nth: usize) -> Option<usize> { (nth + 1..document.paragraphs.len()).find(|&nth| there(&document.paragraphs[nth])) }

/// The document gets the parts and the papers of its file. `main`: where the text is, with what stands around it.
pub fn read(document: &mut Document, main: core::ops::Range<usize>, part: &dyn Fn(&str) -> Option<String>) {
    let text = core::mem::take(&mut document.source.text);
    let all = sections(&text[main]);
    let ends: Vec<usize> = (0..document.paragraphs.len()).flat_map(|nth| ended(document, &document.paragraphs[nth]).into_iter().map(move |_| nth)).collect();
    if ends.len() + 1 == all.len() {
        let papers = papers(&all, part, headed(document));
        let mut now = papers[0][1];
        document.paper = now;
        for (&end, ((raw, _), [_, paper])) in ends.iter().zip(all.iter().zip(&papers).skip(1)) {
            let Some(nth) = after(document, end).filter(|&nth| turns(raw) && sheets::takes(&document.paragraphs, nth)) else { continue };
            document.paragraphs[nth].page = if *paper == now { Opens::page() } else { (*paper).into() };
            now = *paper;
        }
        document.source.sections = papers;
    } else { document.paper = ends::main(&all, part).1.unwrap_or_default(); }
    // The heads and feet that other sections have are on the paper of the first of these.
    let (headed, sections) = (&mut document.source.headed, &document.source.sections);
    if !headed.others.is_empty() {
        let placed = ends::placed(&all.iter().map(|(raw, _)| ends::Says::of(raw, part)).collect::<Vec<_>>(), headed.even);
        headed.papers = headed.others.iter().map(|(name, _)| placed.iter().find(|one| one.0 == *name).and_then(|one| sections.get(one.2)).map_or(document.paper, |papers| papers[1])).collect();
    }
    drop(all);
    document.source.text = text;
}

/// The paragraphs of a text with whose section a page begins; `tail`: what stands after the text in the file, `count`: how many
/// paragraphs the text has.
pub fn begins(document: &Document, count: usize, tail: &str, settled: &Settled) -> BTreeSet<usize> {
    let last = settled.tail.as_deref().unwrap_or(tail);
    let ends: Vec<(usize, &str)> = document.paragraphs[..count].iter().enumerate().flat_map(|(nth, p)| ended(document, p).into_iter().map(move |(_, raw)| (nth, raw))).collect();
    let next = ends.iter().skip(1).map(|(_, raw)| *raw).chain([last]);
    ends.iter().zip(next).filter(|(_, raw)| turns(raw)).filter_map(|((end, _), _)| after(document, *end).filter(|&nth| nth < count)).collect()
}

/// Whether a document has what its file says around its text.
pub fn there_is(source: &Source) -> bool { source.format == Format::Docx && source.ahead.len() == 1 + PARTS + source.headed.others.len() }
/// What is said of each section of a text as it is now: from which paragraph on it is.
pub fn told(document: &Document) -> Vec<(usize, &str)> {
    let source = &document.source;
    if !there_is(source) { return Vec::new(); }
    let mut all: Vec<(usize, &str)> = Vec::new();
    let mut from = 0;
    for (nth, paragraph) in document.paragraphs.iter().enumerate() { if let Some((_, raw)) = ended(document, paragraph).last() { all.push((from, *raw)); from = nth + 1; } }
    all.push((from, section(&source.text[source.ahead[1].clone()])));
    all
}
/// Which section of the file each of these is: one that is said the same way, the next of such.
pub fn met(document: &Document, all: &[(usize, &str)]) -> Vec<Option<usize>> {
    let source = &document.source;
    let (last, had) = (source.headed.sections.len().checked_sub(1), &source.headed.sections);
    let mut next = 0;
    all.iter().enumerate().map(|(nth, (_, raw))| {
        if nth + 1 == all.len() { return last; }
        let from = (next..had.len()).chain(0..next.min(had.len())).find(|&at| source.text[had[at].clone()] == **raw);
        if let Some(from) = from { next = from + 1; }
        from
    }).collect()
}
/// The columns of each section of a text: from which paragraph on it is.
pub fn columns(document: &Document) -> Vec<(usize, Columns)> { told(document).into_iter().map(|(from, raw)| (from, Columns::of(raw))).collect() }

/// Whether a paragraph is there for the end of a section alone, and its words end before it.
pub fn alone(document: &Document, nth: usize) -> bool {
    let (Some(paragraph), Some(before)) = (document.paragraphs.get(nth), nth.checked_sub(1).and_then(|nth| document.paragraphs.get(nth))) else { return false };
    paragraph.text().len() == OBJECT.len_utf8() && !ended(document, paragraph).is_empty() && ended(document, before).is_empty()
}

/// The sections as they are to be.
#[derive(Clone, Debug, Default)]
pub struct Settled { /** Papers of parts were left out: nothing in the file can say where these begin. */ pub flat: bool, /** What stands after the text, if it says another thing of the last one. */ pub tail: Option<String>, /** Which section of the file each comes from. */ pub from: Vec<Option<usize>> }

/// Where a section ends: in a paragraph, or in one of its own after that.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Last { nth: usize, own: bool }
struct One { end: Option<Last>, /** The paragraph that has had its end, and in what. */ held: Option<(usize, By)>, /** What is said of it, before and now. */ was: String, raw: String, papers: [Paper; 2], from: Option<usize>, other: bool }

/// The sections of a document for a `.docx` file made such that its parts begin where they do here, on their papers. A page that
/// begins on the same paper needs none, but has one where the file has it so. `document`: the one that `other` is made of.
pub fn settle(document: &Document, other: &mut Document) -> Settled {
    let headed = headed(other);
    sheets::settled(other, |a, b| if headed { a == b } else { alike(a, b) });
    let source = &document.source;
    let ours = there_is(source);
    let (main, tail) = if ours { (&source.text[..source.ahead[2].start], &source.text[source.ahead[1].clone()]) } else { ("", blank::TAIL) };
    let had = if ours { sections(main) } else { Vec::new() };
    // Some of them stand where nothing here can say so: only their paper is made another one.
    let loose = ours && source.sections.is_empty();
    let mut flat = false;
    if loose { for paragraph in &mut other.paragraphs { if paragraph.page.sheet().is_some() { (paragraph.page, flat) = (Opens::page(), true); } } }
    let mut next = 0;
    let mut all: Vec<One> = Vec::new();
    for (nth, paragraph) in other.paragraphs.iter().enumerate() {
        if source.format != Format::Docx { break; }
        for (by, raw) in ended(other, paragraph) {
            let from = (next..had.len()).chain(0..next.min(had.len())).find(|&at| had[at].0 == raw);
            if let Some(from) = from { next = from + 1; }
            let papers = from.and_then(|at| source.sections.get(at)).map_or_else(|| [if loose { source.paper } else { paper(raw).unwrap_or_default() }; 2], |papers| *papers);
            all.push(One { end: Some(Last { nth, own: false }), held: Some((nth, by)), was: raw.into(), raw: raw.into(), papers, from, other: false });
        }
    }
    all.push(One { end: None, held: None, was: String::new(), raw: section(tail).into(), papers: source.sections.last().filter(|_| ours).map_or([if ours { source.paper } else { Paper::default() }; 2], |papers| *papers), from: had.len().checked_sub(1), other: false });
    // Which paragraphs the parts begin with, and where the section before one may end.
    let shown: Vec<usize> = (0..other.paragraphs.len()).filter(|&nth| there(&other.paragraphs[nth])).collect();
    let body: Vec<usize> = (0..other.paragraphs.len()).filter(|&nth| !other.paragraphs[nth].within.first().is_some_and(|frame| matches!(frame, Frame::Note(_) | Frame::Box(_) | Frame::End(_)))).collect();
    let on = |nth: usize| other.paragraphs[nth].page.on() && sheets::takes(&other.paragraphs, nth);
    let next = |end: Last| shown.get(shown.partition_point(|&nth| nth <= end.nth)).copied();
    let before = |nth: usize| -> Last {
        let nth = body[body.partition_point(|&other| other < nth) - 1];
        let here = &other.paragraphs[nth];
        Last { nth, own: here.within.iter().any(Frame::cages) || !matches!(here.kind, Kind::Body | Kind::Title | Kind::Heading(_) | Kind::Caption) }
    };
    // Words put in between a section's end and the page that begins after it are of the section.
    for at in 0..all.len() - 1 {
        let (Some(end), Some((_, By::Sign)), true, false) = (all[at].end, all[at].held, turns(&all[at + 1].raw), loose) else { continue };
        let Some(nth) = next(end).filter(|&nth| !on(nth)) else { continue };
        let Some(page) = shown.iter().copied().find(|&other| other > nth && on(other)).filter(|&page| all[at + 1].end.is_none_or(|end| page <= end.nth)) else { continue };
        if other.paragraphs[nth..page].iter().any(|p| p.origin.is_some()) { continue; }
        (all[at].end, all[at].other) = (Some(before(page)), true);
    }
    // A part whose paper is another one begins a section.
    for &nth in shown.iter().skip(1).filter(|&&nth| other.paragraphs[nth].page.sheet().is_some()) {
        if all.iter().any(|one| one.end.and_then(next) == Some(nth)) { continue; }
        let at = all.iter().position(|one| one.end.is_none_or(|end| end.nth >= nth)).unwrap_or(all.len() - 1);
        let one = &mut all[at];
        let raw = if one.raw.is_empty() { "<w:sectPr/>".into() } else { one.raw.clone() };
        let new = One { end: Some(before(nth)), held: None, was: String::new(), raw, papers: one.papers, from: one.from.take(), other: true };
        (one.raw, one.other) = (second(&one.raw), true);
        all.insert(at, new);
    }
    // Each begins as its first words do, and is on their paper.
    let papers = sheets::papers(other);
    for at in 0..all.len() {
        let words = (if at == 0 { shown.first().copied() } else { all[at - 1].end.and_then(next) }).filter(|&nth| all[at].end.is_none_or(|end| nth <= end.nth));
        // One that has nothing but what is kept whole begins as it did.
        let (Some(nth), begins) = (words.or(all[at].end.map(|end| end.nth)), words.is_some()) else { continue };
        let one = &mut all[at];
        // A page that begins on the same paper is said of the paragraph itself.
        let kind = match &other.paragraphs[nth].page { _ if !begins => "", page if !page.on() && turns(&one.raw) => "continuous", page if page.sheet().is_some() && !turns(&one.raw) => "nextPage", _ => "" };
        if at > 0 && !loose && !kind.is_empty() && sheets::takes(&other.paragraphs, nth) { (one.raw, one.other) = (begun(&one.raw, kind, |_, whole| Some(whole.into())), true); }
        let paper = papers[sheets::part(&papers, nth)].1;
        if paper == one.papers[usize::from(!headed)] { continue; }
        if let Some(raw) = papered(&one.raw, &one.papers[0], &paper) { (one.raw, one.other) = (raw, true); }
    }
    let from = all.iter().map(|one| one.from).collect();
    let last = all.pop().filter(|one| one.other).map(|one| {
        let old = section(tail);
        let at = if old.is_empty() { tail.find("</").unwrap_or(tail.len()) } else { old.as_ptr() as usize - tail.as_ptr() as usize };
        [&tail[..at], &one.raw, &tail[at + old.len()..]].concat()
    });
    // The last ones first: the paragraphs before them keep their numbers.
    for one in &mut all {
        match one.held.filter(|_| one.other) {
            Some((nth, By::Sign)) => unended(other, nth),
            // It stays where it is.
            Some((nth, by)) => { within(other, nth, by, &one.was, &one.raw); one.other = false; }
            None => {}
        }
    }
    for one in all.into_iter().rev().filter(|one| one.other) {
        let Some(end) = one.end else { continue };
        let object = other.thing(Thing::Kept(Kept { what: END.into(), words: String::new(), file: one.raw, stands: Stands::Object, drawn: None }));
        let mut nth = end.nth;
        if end.own {
            // As low as one can be.
            nth += 1;
            other.paragraphs.insert(nth, Paragraph { own: Says { above: Some(0), below: Some(0), line: Some(Line::Exact(40)), size: Some(40), ..Says::default() }, ..Paragraph::default() });
        }
        let here = &mut other.paragraphs[nth];
        here.rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..Look::default() });
        here.origin = None;
    }
    Settled { flat, tail: last, from }
}
// A section that ends in something else says another thing of itself.
fn within(document: &mut Document, nth: usize, by: By, was: &str, now: &str) {
    match by {
        By::Sign => {}
        By::List(id) => if let Some(raw) = document.originals.get_mut(&id) { *raw = raw.replacen(was, now, 1); },
        By::Thing(id) => {
            let Some(Thing::Kept(kept)) = document.get(id) else { return };
            let new = document.thing(Thing::Kept(Kept { file: kept.file.replacen(was, now, 1), ..kept.clone() }));
            if let Some(from) = document.originals.get(&id).cloned() { document.originals.insert(new, from); }
            for run in &mut document.paragraphs[nth].rich.runs { if run.look.object == id { run.look.object = new; } }
        }
    }
    document.paragraphs[nth].origin = None;
}
// No section ends in a paragraph any more.
fn unended(document: &mut Document, nth: usize) {
    let here = &document.paragraphs[nth];
    let mut rich = Rich::default();
    for (range, look) in here.rich.spans() { if !matches!(document.get(look.object), Some(Thing::Kept(kept)) if kept.what == END) { rich.push(&here.rich.text[range], look); } }
    let here = &mut document.paragraphs[nth];
    (here.rich, here.origin) = (rich, None);
}
