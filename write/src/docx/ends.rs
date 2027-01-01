//! The heads and feet of pages in a `.docx` file (258-APP-0363): each section names parts of its own for them or has those of
//! the section before it. Those of the section that most of a text is in are the document's own here, and those that other
//! sections have stand beside them, each once (000-APP-0419). No system calls: tested on the host by tests/write_docx_host.rs.
use super::package::{part_of, Leads, Stretches, Texts};
use super::parts;
use super::section::{alike, paper};
use crate::doc::*;
use crate::ends::{self, End, Ends, Headed, Section, Shown, ENDS};
use crate::office::xml::{children, escaped, first, inside, past};
use crate::paper::{Paper, ENDS as ENDS_AT};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::Form;
use mind::package::{owned, said};
use mind::xml::{Event, Reader};

/// What a section says before that its first page has its own (ECMA-376-1, 17.6.17).
const BEFORE: [&str; 15] = ["w:headerReference", "w:footerReference", "w:footnotePr", "w:endnotePr", "w:type", "w:pgSz", "w:pgMar", "w:paperSrc", "w:pgBorders", "w:lnNumType", "w:pgNumType", "w:cols", "w:formProt", "w:vAlign", "w:noEndnote"];

/// The part that a section names for each head and foot, in the order of [`ENDS`], and whether its first page has its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Says { pub parts: [Option<String>; 6], pub first: bool }

/// Which head or foot a reference is for.
fn end(name: &str, whole: &str) -> Option<usize> {
    let foot = match name { "w:headerReference" => 0, "w:footerReference" => 1, _ => return None };
    Some(foot + match said(&first(whole)?, "type") { Some("first") => 2, Some("even") => 4, _ => 0 })
}

impl Says {
    /// `raw`: the section; `part`: the part that a relation of the text leads to, if there is one.
    pub fn of(raw: &str, part: &dyn Fn(&str) -> Option<String>) -> Says {
        let mut says = Says::default();
        for (name, whole) in children(inside(raw)) {
            if name == "w:titlePg" { says.first = first(whole).is_some_and(|tag| super::styles::on(&tag)); }
            let Some(nth) = end(name, whole) else { continue };
            let to = first(whole).and_then(|tag| part(&owned(&tag, "id")));
            if says.parts[nth].is_none() { says.parts[nth] = to; }
        }
        says
    }
}

/// The sections of a text, as the file has what is said of each, and how much text it has.
pub fn sections(main: &str) -> Vec<(&str, usize)> {
    let (mut all, mut from, mut at) = (Vec::new(), 0, 0);
    while let Some(next) = main[at..].find("<w:sectPr").map(|next| at + next) {
        let mut reader = Reader::within(main.as_bytes(), next, main.len());
        at = next + 9;
        let Some(Event::Start(tag)) = reader.next() else { break };
        if tag.name != b"w:sectPr" { continue; }
        if !tag.empty { past(&mut reader, tag.name); }
        at = reader.at();
        // The paragraph that says where a section ends is its last one, and its words follow that.
        let end = if main[at..].trim_start().starts_with("</w:body") { at } else { ending(&mut reader).unwrap_or(at) };
        all.push((next..at, from..end));
        from = end;
    }
    if all.is_empty() || !main[from..].trim_start().starts_with("</w:body") { all.push((main.len()..main.len(), from..main.len())); }
    let one = all.len() == 1;
    all.into_iter().map(|(own, text)| (&main[own], if one { 1 } else { weight(&main[text]) })).collect()
}
// Where the paragraph ends that is read; there may be others in it, in its text boxes.
fn ending(reader: &mut Reader) -> Option<usize> {
    let mut deep = 0;
    loop {
        match reader.next()? { Event::Start(tag) if tag.name == b"w:p" && !tag.empty => deep += 1, Event::End(b"w:p") if deep == 0 => return Some(reader.at()), Event::End(b"w:p") => deep -= 1, _ => {} }
    }
}
// How many letters and paragraphs there are.
fn weight(text: &str) -> usize {
    let begins = |at: usize| matches!(text.as_bytes().get(at), Some(b'>' | b' '));
    let words = text.match_indices("<w:t").filter(|(at, _)| begins(at + 4)).filter_map(|(at, _)| { let words = &text[at + text[at..].find('>')? + 1..]; Some(words[..words.find('<')?].chars().count()) }).sum::<usize>();
    words + text.match_indices("<w:p").filter(|(at, _)| begins(at + 4)).count()
}

/// How a section numbers its pages: from which number on, if it does not go on from the page before, and by which digits
/// (ECMA-376-1, 17.6.12).
fn numbered(raw: &str) -> (Option<u32>, Form) {
    let Some(tag) = children(inside(raw)).into_iter().filter(|(name, _)| *name == "w:pgNumType").find_map(|(_, whole)| first(whole)) else { return Default::default() };
    (said(&tag, "start").and_then(|start| start.trim().parse().ok()).filter(|start| *start <= MOST), digits(said(&tag, "fmt").unwrap_or("")).unwrap_or_default())
}
/// The highest number that a page is given.
const MOST: u32 = 0x7FFF_FFFF;
// Some of those of ECMA-376-1, 17.18.59.
fn digits(name: &str) -> Option<Form> { match Form::named(name.as_bytes()) { Form::Bullet | Form::Nothing => None, Form::Decimal if !matches!(name, "" | "decimal") => None, form => Some(form) } }
/// Whether pages are numbered here as is said of them: not by digits that are not known, and not with the numbers of chapters.
pub fn counted(whole: &str) -> bool { first(whole).is_none_or(|tag| said(&tag, "fmt").is_none_or(|name| digits(name).is_some()) && said(&tag, "chapStyle").is_none()) }
/// How many sections number their pages otherwise than it is done here.
pub fn unnumbered(main: &str) -> usize { sections(main).iter().filter(|(raw, _)| children(inside(raw)).into_iter().any(|(name, whole)| name == "w:pgNumType" && !counted(whole))).count() }

/// The section that stands for the text, and its paper: of those on the paper that most of the text is on the first with the
/// heads and feet that most of it has. `all`: how much text each has.
pub fn main(all: &[(&str, usize)], part: &dyn Fn(&str) -> Option<String>) -> (usize, Option<Paper>) {
    if let [(raw, _)] = all { return (0, paper(raw)); }
    // Of two that are as long the first.
    fn most<T: PartialEq>(all: impl Iterator<Item = (T, usize)>) -> Option<T> {
        let mut sums: Vec<(T, usize)> = Vec::new();
        for (one, count) in all { match sums.iter_mut().find(|(other, _)| *other == one) { Some((_, sum)) => *sum += count, None => sums.push((one, count)) } }
        sums.into_iter().rev().max_by_key(|(_, count)| *count).map(|(one, _)| one)
    }
    let papers: Vec<Option<Paper>> = all.iter().map(|(raw, _)| paper(raw)).collect();
    let sheet = most(papers.iter().zip(all).map(|(paper, (_, count))| (paper.map(|paper| Paper { ends: ENDS_AT, ..paper }), *count))).flatten();
    let mut now: [Option<String>; 6] = Default::default();
    let has: Vec<[Option<String>; 6]> = all.iter().map(|(raw, _)| { for (now, own) in now.iter_mut().zip(Says::of(raw, part).parts) { if own.is_some() { *now = own; } } let mut own = now.clone(); (own[2], own[3]) = (None, None); own }).collect();
    let fits = |nth: &usize| match (&papers[*nth], &sheet) { (Some(a), Some(b)) => alike(a, b), (a, b) => a.is_none() && b.is_none() };
    let ends = most((0..all.len()).filter(fits).map(|nth| (&has[nth], all[nth].1)));
    let at = (0..all.len()).filter(fits).find(|nth| Some(&has[*nth]) == ends).unwrap_or(0);
    (at, papers[at])
}

/// What the pages of a text have, in the order of [`ENDS`]: the first page is that of the first section, all others are of the
/// `main` one. `even`: the file says that pages of even numbers have their own.
pub fn shown(all: &[Says], even: bool, main: usize) -> [Shown; 6] {
    // A section has what the one before it has, unless it says something.
    let found = |upto: usize, nth: usize| all[..=upto].iter().rev().find_map(|one| one.parts[nth].as_ref());
    let mut out: [Shown; 6] = Default::default();
    for foot in 0..2 {
        let own = found(main, foot);
        let title = all[0].first;
        let first = (title || main != 0).then(|| found(0, foot + if title { 2 } else { 0 }));
        for (nth, has) in [(foot, own.map(Some)), (2 + foot, first.filter(|has| *has != own)), (4 + foot, even.then(|| found(main, 4 + foot)).filter(|has| *has != own))] {
            // A part that stands in two places is shown in the first of them.
            out[nth] = match has { None => Shown::Same, Some(None) => Shown::Blank, Some(Some(part)) if out.iter().any(|one| one.part() == Some(part)) => Shown::Same, Some(Some(part)) => Shown::Part(part.clone()) };
        }
    }
    out
}
/// What each section has, what it says itself or the one before it has.
fn had(all: &[Says]) -> Vec<[Option<&String>; 6]> {
    let mut now: [Option<&String>; 6] = Default::default();
    all.iter().map(|one| { for (now, own) in now.iter_mut().zip(&one.parts) { *now = own.as_ref().or(*now); } now }).collect()
}
/// Nothing is said of parts that no page of the file has, once some page would have one. `had`: those of its pages.
fn bared(all: &mut [Says], even: bool, had: &BTreeSet<String>, wanted: &[Shown; 6]) {
    let strange = |name: &String| !had.contains(name) && !wanted.iter().any(|one| one.part() == Some(name));
    if used(all, even).iter().any(|(name, _)| strange(name)) { for part in all.iter_mut().flat_map(|one| &mut one.parts) { if part.as_ref().is_some_and(strange) { *part = None; } } }
}
/// Which of the sections is the one that stands for the text, or has its words since that was taken out: the next one. `from`: which
/// section of the file each is.
fn stands_for(from: &[Option<usize>], main: usize) -> Option<usize> {
    let of = |is: &dyn Fn(usize) -> bool| from.iter().position(|from| from.is_some_and(is));
    of(&|from| from == main).or_else(|| of(&|from| from > main))
}
/// The parts that pages of any section have, whether each is a foot, and the first section that has it, in their order.
pub fn placed(all: &[Says], even: bool) -> Vec<(String, bool, usize)> {
    let (mut out, mut met): (Vec<(String, bool, usize)>, BTreeMap<&String, ()>) = (Vec::new(), BTreeMap::new());
    for (at, has) in had(all).into_iter().enumerate() {
        for (nth, part) in has.into_iter().enumerate().filter(|(nth, _)| match nth / 2 { 0 => true, 1 => all[at].first, _ => even }) {
            if let Some(part) = part { if met.insert(part, ()).is_none() { out.push((part.clone(), nth % 2 > 0, at)); } }
        }
    }
    out
}
pub fn used(all: &[Says], even: bool) -> Vec<(String, bool)> { placed(all, even).into_iter().map(|(name, foot, _)| (name, foot)).collect() }

/// What a document has now of heads and feet of its own, as its file is to say it. `names`: their parts, empty for one that gets a part.
struct Wants { shown: [Shown; 6], names: [String; 6], /** What the document has no longer. */ gone: [bool; 6], more: Vec<(End, Option<End>)> }

/// `says`: the sections of the file.
fn wants(document: &Document, own: &Ends, headed: &Headed, says: &[Says]) -> Wants {
    let (had, mut has) = (&headed.shown, ENDS.map(|end| own.get(end).is_some()));
    let mut wants = Wants { shown: Default::default(), names: had.each_ref().map(|one| one.part().cloned().unwrap_or_default()), gone: [false; 6], more: Vec::new() };
    // The pages of the file that say nothing of their own have what all have as long as nobody makes it otherwise.
    if (0..6).any(|nth| has[nth] != (had[nth] != Shown::Same)) {
        for nth in 2..6 { if !has[nth] && has[nth % 2] && has[nth ^ 1] { has[nth] = true; wants.more.push((ENDS[nth], Some(ENDS[nth % 2]))); } }
    }
    // Where the sections before have some, that of the main one without any is an empty one.
    for foot in 0..2 {
        if has[foot] || !says[..headed.main.min(says.len())].iter().any(|one| one.parts[foot].is_some()) { continue; }
        has[foot] = true;
        wants.more.push((ENDS[foot], None));
    }
    for nth in 0..6 {
        let blank = || own.get(ENDS[nth]).is_some_and(|range| range.len() == 1 && document.paragraphs[range.start].origin.is_some_and(|origin| document.source.blocks.get(origin.block()).is_some_and(|block| block.bytes.is_empty())));
        if !has[nth] { if had[nth].part().is_some() { wants.gone[nth] = true; } continue; }
        if had[nth] == Shown::Blank && blank() { wants.shown[nth] = Shown::Blank; continue; }
        wants.shown[nth] = Shown::Part(wants.names[nth].clone());
    }
    wants
}

/// The heads and feet of a document, and which of them the pages of each section of its file have as it is now, with their numbers; no
/// sections, where all pages have the same but the first and those of even numbers, counted from 1.
pub fn known(document: &Document) -> Ends {
    let mut ends = Ends::new(document);
    let all = parts::told(document);
    let numbers: Vec<(Option<u32>, Form)> = all.iter().map(|(_, raw)| numbered(raw)).collect();
    if all.is_empty() || all.len() == 1 && matches!(numbers[0], (None | Some(1), Form::Decimal)) { return ends; }
    let (source, headed) = (&document.source, &document.source.headed);
    let part = |id: &str| headed.leads.get(id).cloned();
    let says = |raw: &str| Says::of(raw, &part);
    let file: Vec<Says> = headed.sections.iter().map(|range| says(&source.text[range.clone()])).collect();
    let mut wants = wants(document, &ends, headed, &file);
    // Those that get a part are called by a name that none has.
    for nth in 0..6 { if wants.names[nth].is_empty() { wants.names[nth] = format!("\0{nth}"); if let Shown::Part(name) = &mut wants.shown[nth] { *name = wants.names[nth].clone(); } } }
    let mut now: Vec<Says> = all.iter().map(|(_, raw)| says(raw)).collect();
    let main = stands_for(&parts::met(document, &all), headed.main).unwrap_or(all.len() - 1);
    let even = turned(&mut now, headed.even, main, &wants.shown);
    bared(&mut now, even, &used(&file, headed.even).into_iter().map(|(name, _)| name).collect(), &wants.shown);
    let of = |nth: usize, name: Option<&String>| -> Option<End> {
        let Some(name) = name else { return (wants.shown[nth] == Shown::Blank).then_some(ENDS[nth]) };
        if let Some(at) = wants.names.iter().position(|other| other == name) { return wants.more.iter().find(|(end, _)| *end == ENDS[at]).map_or(Some(ENDS[at]), |(_, copy)| *copy); }
        headed.others.iter().position(|other| other.0 == *name).map(|nth| headed.other(nth))
    };
    let sections = had(&now).into_iter().zip(all.iter().zip(&now).zip(numbers)).map(|(has, (((first, raw), says), (start, form)))| Section { first: *first, has: core::array::from_fn(|nth| of(nth, has[nth])), title: says.first, start: start.map_or_else(|| parts::pair(raw), ends::Start::At), form }).collect();
    (ends.sections, ends.even) = (sections, even);
    // How a section stands to the one before it says nothing of the first one.
    if let Some(first) = ends.sections.first_mut().filter(|first| !matches!(first.start, ends::Start::At(_))) { first.start = ends::Start::On; }
    ends
}

/// The sections with other heads and feet, so that `wanted` is what is shown; and whether pages of even numbers have their own then.
pub fn turned(all: &mut [Says], even: bool, main: usize, wanted: &[Shown; 6]) -> bool {
    let mut even = even;
    for foot in 0..2 {
        if shown(all, even, main)[foot] == wanted[foot] { continue; }
        match wanted[foot].part() {
            // One that no section before has is that of all.
            Some(part) => { let at = if all[..=main].iter().any(|one| one.parts[foot].is_some()) { main } else { 0 }; all[at].parts[foot] = Some(part.clone()); }
            None => all[main].parts[foot] = None,
        }
    }
    let own = |all: &[Says], foot: usize, nth: usize| match &wanted[nth] { Shown::Part(part) => Some(part.clone()), Shown::Blank => None, Shown::Same => all[..=main].iter().rev().find_map(|one| one.parts[foot].clone()) };
    if shown(all, even, main)[4..] != wanted[4..] {
        let on = wanted[4..].iter().any(|one| *one != Shown::Same);
        for foot in 0..2 {
            if !on { break; }
            // One for the whole text is said by the first section.
            let at = if all[1..=main].iter().any(|one| one.parts[foot].is_some()) || even && all[..=main].iter().any(|one| one.parts[4 + foot].is_some()) { main } else { 0 };
            // Until now these pages had in each section what all of it have.
            if !even { for one in all.iter_mut() { one.parts[4 + foot] = one.parts[foot].clone(); } }
            let new = own(all, foot, 4 + foot);
            if new.is_none() { for one in &mut all[..=main] { one.parts[4 + foot] = None; } }
            all[at].parts[4 + foot] = new;
        }
        even = on;
    }
    if shown(all, even, main)[2..4] != wanted[2..4] {
        let title = wanted[2..4].iter().any(|one| *one != Shown::Same);
        all[0].first = title;
        for foot in 0..2 { if title { all[0].parts[2 + foot] = own(all, foot, 2 + foot); } else if main != 0 { all[0].parts[foot] = own(all, foot, 2 + foot); } }
    }
    even
}

/// What is said of a section, with these heads and feet: only what is another one now is said anew. `name`: the relation that
/// leads to a part from the text, for a foot or a head.
pub fn said_anew(raw: &str, was: &Says, now: &Says, mut name: impl FnMut(&str, bool) -> String) -> String {
    if was == now { return raw.into(); }
    let other = |nth: usize| was.parts[nth] != now.parts[nth];
    let mut own = String::new();
    for (nth, end) in ENDS.iter().enumerate().filter(|(nth, _)| other(*nth)) {
        let Some(part) = &now.parts[nth] else { continue };
        let what = if end.foot { "footer" } else { "header" };
        own.push_str(&format!("<w:{what}Reference w:type=\"{}\" r:id=\"{}\"/>", ["default", "first", "even"][nth / 2], escaped(&name(part, end.foot))));
    }
    let mut title = (was.first != now.first && now.first).then_some("<w:titlePg/>");
    let mut more = String::new();
    for (name, whole) in children(inside(raw)) {
        if name == "w:titlePg" && was.first != now.first || end(name, whole).is_some_and(other) { continue; }
        if !BEFORE.contains(&name) { more.extend(title.take()); }
        more.push_str(whole);
    }
    more.extend(title);
    let tag = raw[..raw.find('>').unwrap_or(raw.len())].trim_end_matches('/');
    [if tag.is_empty() { "<w:sectPr" } else { tag }, ">", &own, &more, "</w:sectPr>"].concat()
}

/// What a file is to have of heads and feet, found out before its text is written.
#[derive(Default)]
pub struct Plan {
    pub wanted: [Shown; 6],
    /// The parts that pages of the file have.
    had: BTreeSet<String>,
    /// Heads and feet that stand on the first page, or on even ones, only because all pages have them: such a page has none in
    /// the file unless it has one of its own. Each as another one is, or empty.
    pub more: Vec<(End, Option<End>)>,
    /// What the text no longer has: the names of the parts, and whether each is a foot.
    gone: Vec<(String, bool)>,
}

impl Plan {
    /// `texts`: gets the names of the new parts, and forgets those that are gone.
    pub fn new(document: &Document, texts: &mut Texts, leads: &Leads) -> Plan {
        let (own, headed) = (Ends::new(document), texts.ends.headed.clone());
        let says: Vec<Says> = headed.sections.iter().map(|range| Says::of(&document.source.text[range.clone()], &|id| texts.end(&leads.all[0], id))).collect();
        let Wants { shown, mut names, gone, more } = wants(document, &own, &headed, &says);
        let mut plan = Plan { wanted: shown, more, gone: Vec::new(), had: used(&says, headed.even).into_iter().map(|(name, _)| name).collect() };
        for nth in (0..6).filter(|nth| gone[*nth]) { plan.gone.push((core::mem::take(&mut names[nth]), ENDS[nth].foot)); forget(texts, part_of(ENDS[nth])); }
        for (nth, (name, foot)) in headed.others.iter().enumerate() { if own.get(headed.other(nth)).is_none() { plan.gone.push((name.clone(), *foot)); forget(texts, part_of(headed.other(nth))); } }
        for nth in 0..6 {
            let Shown::Part(name) = &mut plan.wanted[nth] else { continue };
            if name.is_empty() {
                let folder = texts.names.main.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
                let kind = if ENDS[nth].foot { "footer" } else { "header" };
                *name = (1..).map(|nth| format!("{folder}{kind}{nth}.xml")).find(|name| !texts.all.contains(name) && !names.contains(name)).unwrap_or_default();
                names[nth] = name.clone();
            }
        }
        texts.names.ends = names;
        plan
    }

    /// The text whose sections name these parts, whether even pages have their own, and the parts that are gone, each with nothing in
    /// it, as sections may name them still; `None`: the sections cannot say it. `from`: which section of the file each is.
    pub fn told(&self, content: String, parts: &mut Stretches, texts: &Texts, leads: &mut Leads, from: &[Option<usize>]) -> (String, bool, Option<Vec<(String, String)>>) {
        let xml = &content[parts[0].clone()];
        let all = sections(xml);
        let of = |leads: &Leads, id: &str| texts.end(&leads.all[0], id);
        let main = stands_for(from, texts.ends.headed.main).filter(|_| all.len() == from.len()).unwrap_or_else(|| self::main(&all, &|id| of(leads, id)).0);
        let was: Vec<Says> = all.iter().map(|(raw, _)| Says::of(raw, &|id| of(leads, id))).collect();
        let mut now = was.clone();
        let even = turned(&mut now, texts.even(), main, &self.wanted);
        bared(&mut now, even, &self.had, &self.wanted);
        let fits = shown(&now, even, main) == self.wanted;
        let gone = self.gone.iter().map(|(name, foot)| (name.clone(), format!("{}<w:p/></w:{}>", if *foot { super::blank::END.replace("<w:hdr ", "<w:ftr ") } else { super::blank::END.into() }, if *foot { "ftr" } else { "hdr" }))).collect();
        let gone = fits.then_some(gone);
        if was == now { return (content, even, gone); }
        let mut out = String::with_capacity(content.len() + 1024);
        let mut from = 0;
        for ((raw, _), (was, now)) in all.iter().zip(was.iter().zip(&now)) {
            let at = raw.as_ptr() as usize - content.as_ptr() as usize;
            // A text without a section gets one at its end.
            let at = if raw.is_empty() { content[..parts[0].end].rfind("</w:body").unwrap_or(at) } else { at };
            out.push_str(&content[from..at]);
            out.push_str(&said_anew(raw, was, now, |part, foot| leads.to(0, if foot { "footer" } else { "header" }, part, false)));
            from = at + raw.len();
        }
        out.push_str(&content[from..]);
        let more = |at: usize| at + out.len() - content.len();
        parts[0].end = more(parts[0].end);
        for part in &mut parts[1..] { *part = if part.start == part.end { 0..0 } else { more(part.start)..more(part.end) }; }
        (out, even, gone)
    }
}
// The part has no text any more, and leads nowhere.
fn forget(texts: &mut Texts, part: usize) { texts.parts[part] = 0..0; texts.relations[part].clear(); }

/// Whether a part is a head or a foot that can be read.
pub fn sound(xml: &str) -> bool {
    let (mut open, mut any, mut reader): (Vec<&[u8]>, _, _) = (Vec::new(), false, Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => { if open.is_empty() && (any || !matches!(tag.name, b"w:hdr" | b"w:ftr")) { return false; } any = true; if !tag.empty { open.push(tag.name); } }
            Event::End(name) => if open.pop() != Some(name) { return false; },
            _ => {}
        }
    }
    any && open.is_empty() && reader.damaged == 0
}
