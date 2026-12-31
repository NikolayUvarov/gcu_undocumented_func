//! What leads from one place of a web page to another (258-APP-0353): the notes that a page has at its end, as `write`, pandoc,
//! GitHub, LibreOffice, Word, Google Docs and Wikipedia write them, become notes of the document, and links to a heading lead to
//! it by its words. No system calls: tested on the host by tests/write_web_host.rs.
use super::walk::{Draft, Walk};
use crate::doc::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::Range;

/// A stretch of a paragraph that leads to a place in the page: the paragraph that is in, and where it is there.
struct Lead { draft: usize, range: Range<usize>, link: Id, to: (usize, usize) }
/// The paragraphs of a note, and how many containers they stood in are none of its own.
struct Body { drafts: Range<usize>, depth: usize }

const NOWHERE: &str = "links to places in the page that are no headings";

// The name of a place with its bytes read.
pub fn unescaped(name: &str) -> String {
    let (bytes, mut out, mut at) = (name.as_bytes(), Vec::with_capacity(name.len()), 0);
    while at < bytes.len() {
        let hex = (bytes[at] == b'%').then(|| name.get(at + 1..at + 3).and_then(|two| u8::from_str_radix(two, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[at]));
        at += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| name.into())
}

// Whether words are such as stand for a note: a number, or a sign or two.
fn sign(words: &str) -> bool {
    let words = words.trim_matches(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '(' | ')'));
    let count = words.chars().count();
    count <= 3 || count <= 12 && words.contains(|c: char| c.is_ascii_digit())
}
// Whether words only lead back.
fn arrow(words: &str) -> bool { sign(words) || words.chars().any(|c| matches!(c, '↩' | '↑' | '⤴' | '⏎' | '^' | '←')) }

fn leads(walk: &Walk, places: &BTreeMap<String, (usize, usize)>) -> Vec<Lead> {
    let to: BTreeMap<Id, (usize, usize)> = walk.document.things.iter().enumerate().filter_map(|(nth, thing)| match thing {
        Thing::Link { to, .. } => { let name = to.strip_prefix('#')?; Some((nth as Id + 1, *places.get(name).or_else(|| places.get(&unescaped(name)))?)) }
        _ => None,
    }).collect();
    let mut all: Vec<Lead> = Vec::new();
    for (draft, one) in walk.drafts.iter().enumerate() {
        for (range, look) in one.paragraph.rich.spans() {
            let Some(&to) = to.get(&look.link) else { continue };
            match all.last_mut() { Some(last) if last.draft == draft && last.link == look.link && last.range.end == range.start => last.range.end = range.end, _ => all.push(Lead { draft, range, link: look.link, to }) }
        }
    }
    all
}

// The paragraphs that belong to a place, if they can be a note.
fn body(walk: &Walk, at: usize, targets: &BTreeSet<usize>) -> Option<(Body, bool)> {
    let drafts = &walk.drafts;
    let within = &drafts[at].paragraph.within;
    let same = |other: usize, depth: usize| shared(&drafts[other].paragraph.within, within) > depth;
    let noted = within.iter().position(|frame| matches!(frame, Frame::Item(item) if walk.noted.contains(&item.list)));
    let own = noted.or_else(|| (0..within.len()).find(|&depth| matches!(within[depth], Frame::Item(_)) && (at == 0 || !same(at - 1, depth))));
    let (drafts, depth) = if let Some(depth) = own {
        let from = (0..at).rev().take_while(|&nth| same(nth, depth)).last().unwrap_or(at);
        (from..(at..drafts.len()).take_while(|&nth| same(nth, depth)).last().unwrap_or(at) + 1, depth + 1)
    } else {
        let holder = drafts[at].holder;
        let first = holder != 0 && (at == 0 || drafts[at - 1].holder != holder);
        let end = if first { (at + 1..drafts.len()).find(|&nth| drafts[nth].holder != holder || targets.contains(&nth)).unwrap_or(drafts.len()) } else { at + 1 };
        (at..end, within.len())
    };
    if within[..depth].iter().any(|frame| matches!(frame, Frame::Cell(_))) { return None; }
    Some((Body { drafts, depth }, noted.is_some()))
}

/// Takes the notes out of the page's paragraphs, and leads its links to where they led.
pub fn settled(walk: &mut Walk) -> Vec<Paragraph> {
    let mut places: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (nth, draft) in walk.drafts.iter_mut().enumerate() { for (at, name) in core::mem::take(&mut draft.marks) { places.entry(name).or_insert((nth, at)); } }
    // Places after the last paragraph.
    let all = leads(walk, &places);
    let words = |walk: &Walk, lead: &Lead| String::from(&walk.drafts[lead.draft].paragraph.rich.text[lead.range.clone()]);
    let targets: BTreeSet<usize> = all.iter().filter(|lead| sign(&words(walk, lead))).map(|lead| lead.to.0).collect();

    // Which of them name a note.
    let mut bodies: BTreeMap<usize, (Body, Id, String)> = BTreeMap::new();
    let mut known: BTreeMap<usize, Option<(usize, bool)>> = BTreeMap::new();
    let mut named: Vec<(usize, Id)> = Vec::new();
    for (nth, lead) in all.iter().enumerate() {
        let words = words(walk, lead);
        let told = walk.leading.contains(&lead.link);
        if !told && !sign(&words) { continue; }
        let at = lead.to.0;
        if !known.contains_key(&at) { let found = body(walk, at, &targets); known.insert(at, found.as_ref().map(|(body, noted)| (body.drafts.start, *noted))); if let Some((body, _)) = found { bodies.entry(body.drafts.start).or_insert((body, 0, String::new())); } }
        let Some(Some((start, noted))) = known.get(&at).copied() else { continue };
        let Some((body, ..)) = bodies.get(&start) else { continue };
        let drafts = body.drafts.clone();
        // A note may name itself, but a page of another program leads from there to itself.
        if drafts.contains(&lead.draft) && !walk.exact { continue; }
        // It leads there and back.
        let back = || drafts.start > lead.draft && matches!(walk.drafts[drafts.start].paragraph.kind, Kind::Body) && {
            let from = all.partition_point(|other| other.draft < drafts.start);
            all[from..].iter().take_while(|other| other.draft < drafts.end).any(|other| other.to.0 == lead.draft && other.to.1 <= lead.range.end && other.to.1 + 2 >= lead.range.start)
        };
        if !(noted || told || back()) { continue; }
        // One within another is none.
        let around = bodies.range(..start).next_back().is_some_and(|(_, (other, id, _))| *id != 0 && other.drafts.end > start) || bodies.range(start + 1..drafts.end).any(|(_, (_, id, _))| *id != 0);
        if around { continue; }
        let Some((_, id, says)) = bodies.get_mut(&start) else { continue };
        if *id == 0 { *id = walk.document.thing(Thing::Note(String::new())); *says = words; }
        named.push((nth, *id));
    }
    bodies.retain(|_, (_, id, _)| *id != 0);

    // What leads back to where a note is named goes, with the sign before it.
    let from: BTreeMap<Id, BTreeSet<usize>> = named.iter().fold(BTreeMap::new(), |mut from, &(nth, id)| { from.entry(id).or_insert_with(BTreeSet::new).insert(all[nth].draft); from });
    let mut cuts: Vec<(usize, Range<usize>, Rich)> = Vec::new();
    for (body, id, _) in bodies.values().filter(|_| !walk.exact) {
        let first = all.partition_point(|lead| lead.draft < body.drafts.start);
        for lead in all[first..].iter().take_while(|lead| lead.draft < body.drafts.end) { if from[id].contains(&lead.to.0) && arrow(&words(walk, lead)) { cuts.push((lead.draft, lead.range.clone(), Rich::default())); } }
    }
    for &(nth, id) in &named {
        let Lead { draft, range, .. } = &all[nth];
        let rich = &walk.drafts[*draft].paragraph.rich;
        let (mut range, look) = (range.clone(), rich.look(range.start));
        let raised = |at: usize| rich.look(at).marks & RAISED != 0;
        if !walk.exact && (rich.text[..range.start].ends_with('[') && rich.text[range.end..].starts_with(']') || rich.text[..range.start].ends_with('(') && rich.text[range.end..].starts_with(')')) && raised(range.start - 1) { range = range.start - 1..range.end + 1; }
        let mut object = Rich::default();
        object.push("\u{FFFC}", Look { object: id, link: 0, marks: look.marks & !(RAISED | CODE | if walk.exact { 0 } else { UNDERLINE }), ..look });
        cuts.push((*draft, range, object));
    }
    cuts.sort_by_key(|(draft, range, _)| (*draft, core::cmp::Reverse(range.start)));
    let mut cut = (usize::MAX, 0);
    for (draft, range, by) in cuts {
        if cut.0 == draft && range.end > cut.1 { continue; }
        cut = (draft, range.start);
        walk.drafts[draft].paragraph.rich.replace(range, &by);
    }

    // Where links lead now; notes keep what is in them.
    linked(walk, &places);

    let mut drafts: Vec<Option<Draft>> = core::mem::take(&mut walk.drafts).into_iter().map(Some).collect();
    let mut notes: Vec<(Id, Vec<Paragraph>)> = Vec::new();
    for (body, id, says) in bodies.into_values() {
        let (mut own, start) = (Vec::new(), body.drafts.start);
        // The line that parts the notes from the page is none of its text.
        if let Some(before) = start.checked_sub(1).and_then(|before| drafts.get_mut(before)) { if before.as_ref().is_some_and(|before| before.paragraph.kind == Kind::Rule && !before.paragraph.page.on()) { *before = None; } }
        let count = body.drafts.len();
        for (nth, draft) in body.drafts.enumerate() {
            let Some(mut paragraph) = drafts.get_mut(draft).and_then(Option::take).map(|draft| draft.paragraph) else { continue };
            let was = paragraph.rich.text.is_empty();
            if nth == 0 && paragraph.kind == Kind::Body && !walk.exact { unsigned(&mut paragraph.rich, &says); }
            if nth + 1 == count && !walk.exact { let end = paragraph.rich.text.trim_end_matches(|c: char| c.is_whitespace() || c == ',').len(); let end = paragraph.rich.text[..end].strip_suffix("[]").map_or(end, |text| text.trim_end().len()); if paragraph.kind == Kind::Body { paragraph.rich = paragraph.rich.part(0..end); } }
            // One that had nothing but its sign.
            if !walk.exact && count > 1 && !was && paragraph.kind == Kind::Body && paragraph.rich.text.is_empty() && !(nth + 1 == count && own.is_empty()) { continue; }
            paragraph.within = core::iter::once(Frame::Note(id)).chain(paragraph.within.iter().skip(body.depth).copied()).collect();
            if !walk.exact { paragraph.page = Opens::default(); }
            own.push(paragraph);
        }
        notes.push((id, own));
    }
    notes.sort_by_key(|(id, _)| *id);
    for (nth, (id, _)) in notes.iter().enumerate() { walk.document.things[*id as usize - 1] = Thing::Note((nth + 1).to_string()); }
    drafts.into_iter().flatten().map(|draft| draft.paragraph).chain(notes.into_iter().flat_map(|(_, own)| own)).collect()
}

// A note's first words without the sign it is named by.
fn unsigned(rich: &mut Rich, says: &str) {
    let text = rich.text.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '^' | '↑' | '↩'));
    let bare = says.trim_matches(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '(' | ')'));
    let signed = |text: &str| -> Option<usize> {
        let rest = text.trim_start_matches(['[', '(']);
        // The sign itself may be cut out already.
        if rest.len() < text.len() && rest.starts_with([']', ')']) { return Some(text.len() - rest.len() + 1); }
        if bare.is_empty() { return None; }
        let after = rest.strip_prefix(bare)?;
        let end = after.trim_start_matches([']', ')', '.', ':']);
        (end.len() < after.len() || end.starts_with(char::is_whitespace) || end.is_empty()).then_some(text.len() - end.len())
    };
    let rest = signed(text).map_or(text, |cut| &text[cut..]).trim_start();
    // A sign that was cut out leaves its point.
    let rest = if rich.text.starts_with(['.', ')', ':']) { rest.trim_start_matches(['.', ')', ':']).trim_start() } else { rest };
    let from = rich.text.len() - rest.len();
    if from > 0 { *rich = rich.part(from..rich.text.len()); }
}

// A link to a heading is one to its words, as it is in a page written here; one to another place of the page is none.
fn linked(walk: &mut Walk, places: &BTreeMap<String, (usize, usize)>) {
    let mut first: BTreeMap<String, usize> = BTreeMap::new();
    for (nth, draft) in walk.drafts.iter().enumerate() { if matches!(draft.paragraph.kind, Kind::Heading(_) | Kind::Title) { first.entry(slug(&draft.paragraph.rich.text.replace(OBJECT, "").replace(HARD, " "))).or_insert(nth); } }
    let heads: BTreeMap<usize, &String> = first.iter().map(|(name, nth)| (*nth, name)).collect();
    let (mut gone, exact) = (BTreeSet::new(), walk.exact);
    let head = |nth: usize| walk.drafts.get(nth).is_some_and(|draft| matches!(draft.paragraph.kind, Kind::Heading(_) | Kind::Title));
    for (nth, thing) in walk.document.things.iter_mut().enumerate() {
        let Thing::Link { to, .. } = thing else { continue };
        let Some(name) = to.strip_prefix('#') else { continue };
        let place = places.get(name).or_else(|| places.get(&unescaped(name)));
        if exact && place.is_some_and(|(draft, _)| head(*draft)) { continue; }
        match place.map(|(draft, _)| heads.get(draft)) { Some(Some(name)) => *to = alloc::format!("#{name}"), None if !name.is_empty() && name != "top" => {} _ => { gone.insert(nth as Id + 1); } }
    }
    if gone.is_empty() { return; }
    for draft in &mut walk.drafts {
        let rich = &mut draft.paragraph.rich;
        let mut last = 0;
        for run in &rich.runs { if run.look.link != last { last = run.look.link; if gone.contains(&last) { leave(&mut walk.document.source.beside, NOWHERE); } } }
        if rich.runs.iter().any(|run| gone.contains(&run.look.link)) { let end = rich.text.len(); rich.dress(0..end, |look| if gone.contains(&look.link) { look.link = 0; }); }
    }
}
