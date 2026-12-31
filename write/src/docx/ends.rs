//! The heads and feet of pages in a `.docx` file (258-APP-0363): each section names parts of its own for them or has those of
//! the section before it. A document here shows those of the section that most of its text is in. No system calls: tested on
//! the host by tests/write_docx_host.rs.
use super::package::{Leads, Stretches, Texts};
use super::section::{alike, paper};
use crate::doc::*;
use crate::ends::{self, End, ENDS};
use crate::office::xml::{children, escaped, first, inside, past};
use crate::paper::{Paper, ENDS as ENDS_AT};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::{owned, said};
use mind::xml::{Event, Reader};

/// What a section says before that its first page has its own (ECMA-376-1, 17.6.17).
const BEFORE: [&str; 15] = ["w:headerReference", "w:footerReference", "w:footnotePr", "w:endnotePr", "w:type", "w:pgSz", "w:pgMar", "w:paperSrc", "w:pgBorders", "w:lnNumType", "w:pgNumType", "w:cols", "w:formProt", "w:vAlign", "w:noEndnote"];

/// The part that a section names for each head and foot, in the order of [`ENDS`], and whether its first page has its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Says { pub parts: [Option<String>; 6], pub first: bool }

/// What stands on pages in the place of a head or a foot: what all pages have there, nothing, or what is in a part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Shown { #[default] Same, Blank, Part(String) }

impl Shown { fn part(&self) -> Option<&String> { match self { Shown::Part(name) => Some(name), _ => None } } }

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

/// How many sections number their pages otherwise than on from the page before, or by other digits (ECMA-376-1, 17.6.12).
pub fn numbered(main: &str) -> usize {
    let says = |raw: &str| children(inside(raw)).into_iter().filter(|(name, _)| *name == "w:pgNumType").find_map(|(_, whole)| first(whole)).map_or((None, false), |tag| (said(&tag, "start").map(String::from), said(&tag, "fmt").is_some_and(|digits| digits != "decimal")));
    sections(main).iter().enumerate().filter(|(nth, (raw, _))| { let (start, digits) = says(raw); digits || start.is_some_and(|start| *nth > 0 || start != "1") }).count()
}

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
/// The parts that pages of any section have.
pub fn used(all: &[Says], even: bool) -> BTreeSet<String> {
    let (mut now, mut used): ([Option<&String>; 6], _) = (Default::default(), BTreeSet::new());
    for one in all {
        for (now, own) in now.iter_mut().zip(&one.parts) { *now = own.as_ref().or(*now); }
        used.extend(now.iter().enumerate().filter(|(nth, _)| match nth / 2 { 0 => true, 1 => one.first, _ => even }).filter_map(|(_, part)| part.cloned()));
    }
    used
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
        even = wanted[4..].iter().any(|one| *one != Shown::Same);
        if even { for foot in 0..2 { for one in &mut all[..=main] { one.parts[4 + foot] = None; } all[0].parts[4 + foot] = own(all, foot, 4 + foot); } }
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
    /// Heads and feet that stand on the first page, or on even ones, only because all pages have them: such a page has none in
    /// the file unless it has one of its own. Each as another one is, or empty.
    pub more: Vec<(End, Option<End>)>,
    /// What the text no longer has: the names of the parts.
    gone: Vec<String>,
}

impl Plan {
    /// `texts`: gets the names of the new parts, and forgets those that are gone.
    pub fn new(document: &Document, texts: &mut Texts, leads: &Leads) -> Plan {
        let mut plan = Plan::default();
        let own = ends::Ends::new(document);
        let mut has = ENDS.map(|end| own.get(end).is_some());
        let had = texts.ends.shown.clone();
        // The pages of the file that say nothing of their own have what all have as long as nobody makes it otherwise.
        if (0..6).any(|nth| has[nth] != (had[nth] != Shown::Same)) {
            for nth in 2..6 { if !has[nth] && has[nth % 2] && has[nth ^ 1] { has[nth] = true; plan.more.push((ENDS[nth], Some(ENDS[nth % 2]))); } }
        }
        // Where the sections before have some, that of the main one without any is an empty one.
        let main = &document.source.text[texts.parts[0].clone()];
        let says: Vec<Says> = if had.iter().any(|one| *one != Shown::Same) { sections(main).iter().map(|(raw, _)| Says::of(raw, &|id| texts.end(&leads.all[0], id))).collect() } else { Vec::new() };
        for foot in 0..2 {
            if has[foot] || !says[..texts.ends.main.min(says.len())].iter().any(|one| one.parts[foot].is_some()) { continue; }
            has[foot] = true;
            plan.more.push((ENDS[foot], None));
            // The part may be that of the sections before.
            if says[texts.ends.main].parts[foot].is_none() { forget(texts, foot); }
        }
        for nth in 0..6 {
            let blank = || own.get(ENDS[nth]).is_some_and(|range| range.len() == 1 && document.paragraphs[range.start].origin.is_some_and(|origin| document.source.blocks.get(origin.block()).is_some_and(|block| block.bytes.is_empty())));
            if !has[nth] { if let Shown::Part(name) = &had[nth] { plan.gone.push(name.clone()); forget(texts, nth); } continue; }
            if had[nth] == Shown::Blank && blank() { plan.wanted[nth] = Shown::Blank; continue; }
            if texts.names.ends[nth].is_empty() {
                let folder = texts.names.main.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
                let kind = if ENDS[nth].foot { "footer" } else { "header" };
                let name = (1..).map(|nth| format!("{folder}{kind}{nth}.xml")).find(|name| !texts.all.contains(name) && !texts.names.ends.contains(name)).unwrap_or_default();
                texts.names.ends[nth] = name;
            }
            plan.wanted[nth] = Shown::Part(texts.names.ends[nth].clone());
        }
        plan
    }

    /// The text whose sections name these parts, whether even pages have their own, and the parts that no page has any more, each
    /// with nothing in it; `None`: the sections cannot say it. `from`: which section of the file each is.
    pub fn told(&self, content: String, parts: &mut Stretches, texts: &Texts, leads: &mut Leads, from: &[Option<usize>]) -> (String, bool, Option<Vec<(String, String)>>) {
        let xml = &content[parts[0].clone()];
        let all = sections(xml);
        let of = |leads: &Leads, id: &str| texts.end(&leads.all[0], id);
        let main = from.iter().position(|from| *from == Some(texts.ends.main)).filter(|_| all.len() == from.len()).unwrap_or_else(|| self::main(&all, &|id| of(leads, id)).0);
        let was: Vec<Says> = all.iter().map(|(raw, _)| Says::of(raw, &|id| of(leads, id))).collect();
        let mut now = was.clone();
        let even = turned(&mut now, texts.even(), main, &self.wanted);
        let fits = shown(&now, even, main) == self.wanted;
        let used = used(&now, even);
        let gone = self.gone.iter().filter(|name| !used.contains(*name)).map(|name| { let foot = name.contains("foot"); (name.clone(), format!("{}<w:p/></w:{}>", if foot { super::blank::END.replace("<w:hdr ", "<w:ftr ") } else { super::blank::END.into() }, if foot { "ftr" } else { "hdr" })) }).collect();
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
fn forget(texts: &mut Texts, nth: usize) { texts.names.ends[nth].clear(); texts.parts[3 + nth] = 0..0; texts.relations[3 + nth].clear(); }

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
