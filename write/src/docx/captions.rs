//! The numbers of captions in a `.docx` file: fields that say `SEQ Figure \\* ARABIC` (258-APP-0372).
use super::fields::{find, Fields};
use crate::office::captions::{right, Nth, Series};
use crate::office::refers::Known;
use crate::office::xml::{find as element, first, past};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::owned;
use mind::xml::{Event, Reader};

/// The series that a field says it is the next number of, and whether it says nothing else than that the digits are the usual ones.
pub fn series(says: &str) -> Option<(String, bool)> {
    let says = says.replace("\\*", " \\* ");
    let mut words = says.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("SEQ") { return None; }
    let name = words.next().unwrap_or("").trim_matches('"');
    let looks: Vec<String> = words.map(str::to_ascii_uppercase).collect();
    let usual = looks.chunks(2).all(|look| matches!(look, [star, look] if star == "\\*" && matches!(look.as_str(), "MERGEFORMAT" | "CHARFORMAT" | "ARABIC")));
    Some((name.into(), usual && crate::series::named(name).is_some_and(|own| own == name)))
}
/// What it says it is.
pub fn says(of: &str) -> String { format!(" SEQ {of} \\* ARABIC ") }

/// Where the words of such a number stand in what a field gives, if there is nothing beside them.
fn words(text: &str, given: Range<usize>) -> Option<Vec<Range<usize>>> {
    let (mut all, mut reader) = (Vec::new(), Reader::within(text.as_bytes(), given.start, given.end));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        match tag.name {
            b"w:r" | b"w:proofErr" | b"w:lastRenderedPageBreak" => {}
            b"w:rPr" => if !tag.empty { past(&mut reader, b"w:rPr"); },
            b"w:t" | b"w:delText" => if !tag.empty { let (from, name) = (reader.at(), tag.name); past(&mut reader, name); all.push(from..reader.start); },
            _ => return None,
        }
    }
    Some(all).filter(|all| !all.is_empty())
}

/// All numbers of series in a part of the text; `fields`: those of that part.
pub fn all(text: &str, part: Range<usize>, fields: &Fields) -> Vec<Nth> {
    let mut found = Vec::new();
    if !fields.all.values().any(|field| field.name().eq_ignore_ascii_case("SEQ")) && !text[part.clone()].contains("<w:fldSimple ") { return found; }
    let mut reader = Reader::within(text.as_bytes(), part.start, part.end);
    // The elements that are open: whether they are kept as they are, and whether what is in them was taken out.
    let mut open: Vec<(bool, bool)> = Vec::new();
    // Where the last field ends that others stand in.
    let mut within = 0;
    // The drawing of a box that is read: where its words begin, and where it ends.
    let (mut words_from, mut box_end) = (0, 0);
    while let Some(event) = reader.next() {
        let tag = match event { Event::Start(tag) => tag, Event::End(_) => { open.pop(); continue; } _ => continue };
        let (kept, gone) = open.last().copied().unwrap_or_default();
        let at = reader.start;
        match tag.name {
            b"w:fldChar" => if let Some(field) = fields.all.get(&at) {
                let end = field.ends.as_ref().map_or(0, |ends| ends.at.start);
                if let Some((name, usual)) = series(&field.says) {
                    let shows = match &field.gives { Some(gives) if field.whole() && !field.rich => gives.at.end..end, _ => 0..0 };
                    found.push(Nth { name, told: usual && !kept && at >= within && !shows.is_empty() && words(text, shows.clone()).is_some(), gone, shows });
                }
                if !field.name().eq_ignore_ascii_case("HYPERLINK") { within = within.max(end); }
            },
            b"w:fldSimple" => {
                let says = owned(&tag, "instr");
                if let (Some((name, usual)), false) = (series(&says), tag.empty) {
                    let from = reader.at();
                    past(&mut reader, b"w:fldSimple");
                    let shows = from..reader.start;
                    found.push(Nth { name, told: usual && !kept && at >= within && words(text, shows.clone()).is_some(), gone, shows });
                    continue;
                }
            }
            _ => {}
        }
        if tag.empty { continue; }
        // What is there for older programs says the words again.
        if tag.name == b"mc:Fallback" && at < box_end { past(&mut reader, tag.name); continue; }
        let drawn = matches!(tag.name, b"mc:AlternateContent" | b"w:drawing" | b"w:pict");
        if drawn && !kept && at >= box_end {
            let name = core::str::from_utf8(tag.name).unwrap_or("");
            if let Some((whole, words)) = element(&text[at..part.end], name).and_then(|found| Some((found.whole.end, super::boxes::words(&text[at..at + found.whole.end])?))) { (words_from, box_end) = (at + words.start, at + whole); }
        }
        let own = at < box_end && at < words_from;
        let kept = kept || !own && (drawn || matches!(tag.name, b"w:txbxContent" | b"w:object")) || tag.name == b"w:fldSimple" && !owned(&tag, "instr").trim_start().to_ascii_uppercase().starts_with("HYPERLINK");
        open.push((kept, gone || matches!(tag.name, b"w:del" | b"w:moveFrom")));
    }
    found
}
/// The same of a text whose fields are not known.
pub fn there(text: &str, part: Range<usize>) -> Vec<Nth> { if text[part.clone()].contains("SEQ") || text[part.clone()].contains("seq") { all(text, part.clone(), &find(text, part)) } else { Vec::new() } }
/// The series that something kept has numbers of.
pub fn names(file: &str) -> BTreeSet<String> { there(file, 0..file.len()).into_iter().map(|nth| nth.name.to_lowercase()).collect() }

/// The numbers of these series in the text of a file are made to show what they are.
pub fn numbered(text: &mut String, series: &Series) {
    if series.is_empty() { return; }
    let twice = text.contains("<mc:Fallback");
    for (given, number) in right(there(text, 0..text.len()), series).into_iter().rev() {
        let (from, mut other) = (given.start, false);
        for (nth, at) in words(text, given).unwrap_or_default().into_iter().enumerate().rev() { let now = if nth == 0 { number.as_str() } else { "" }; if text[at.clone()] != *now { text.replace_range(at, now); other = true; } }
        // What older programs are to show of a box has the old number.
        let Some(at) = text[..from].rfind("<mc:AlternateContent").filter(|_| other && twice) else { continue };
        let Some(whole) = element(&text[at..], "mc:AlternateContent").map(|found| at + found.whole.end).filter(|&end| end > from) else { continue };
        if let Some(old) = element(&text[at..whole], "mc:Fallback") { text.replace_range(at + old.whole.start..at + old.whole.end, ""); }
    }
}

/// A field of one that shows this.
pub fn field(of: &str, shows: &str) -> String { run("", &says(of), shows) }
/// The same, whose runs look so.
pub fn run(own: &str, says: &str, shows: &str) -> String {
    let run = |inside: &str| format!("<w:r>{own}{inside}</w:r>");
    [run("<w:fldChar w:fldCharType=\"begin\"/>"), run(&format!("<w:instrText xml:space=\"preserve\">{says}</w:instrText>")), run("<w:fldChar w:fldCharType=\"separate\"/>"), run(&format!("<w:t>{shows}</w:t>")), run("<w:fldChar w:fldCharType=\"end\"/>")].concat()
}

/// Whether a place that the text refers to with its words has others now than it had; `ours`: the references that say what is there.
pub fn outdated(was: &str, is: &str, ours: &Known) -> bool {
    if was == is || !is.contains("REF ") { return false; }
    let named = |says: &str| { if super::refers::form(says).is_some_and(|one| ours.contains(&one)) { return None; } let mut words = says.split_whitespace(); words.next().filter(|name| name.eq_ignore_ascii_case("REF")).and_then(|_| words.next()).map(String::from) };
    let mut names: BTreeSet<String> = find(is, 0..is.len()).all.values().filter_map(|field| named(&field.says)).collect();
    names.extend(is.match_indices("<w:fldSimple ").filter_map(|(at, _)| first(&is[at..]).and_then(|tag| named(&owned(&tag, "instr")))));
    if names.is_empty() { return false; }
    // The words in each of these places.
    let said = |text: &str| {
        let (mut all, mut open): (BTreeMap<String, String>, BTreeMap<String, (String, String)>) = Default::default();
        let mut reader = Reader::new(text.as_bytes());
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            match tag.name {
                b"w:bookmarkStart" => { let name = owned(&tag, "name"); if names.contains(&name) { open.insert(owned(&tag, "id"), (name, String::new())); } }
                b"w:bookmarkEnd" => if let Some((name, words)) = open.remove(&owned(&tag, "id")) { all.insert(name, words); },
                b"w:t" if !tag.empty && !open.is_empty() => { let from = reader.at(); past(&mut reader, b"w:t"); for (_, words) in open.values_mut() { words.push_str(&text[from..reader.start]); } }
                _ => {}
            }
        }
        all
    };
    said(was) != said(is)
}
