//! The numbers of captions in an `.odt` file: `<text:sequence>` (258-APP-0372).
use super::boxes::words;
use crate::office::captions::{right, Nth, Series};
use crate::office::refers::Known;
use crate::office::xml::{escaped, find, first, past, spaced};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

/// Whether one is the number after the one before it, in usual digits.
pub fn usual(tag: &Tag) -> bool {
    let name = owned(tag, "name");
    let formula: String = owned(tag, "formula").chars().filter(|c| !c.is_whitespace()).collect();
    let formula = formula.split_once(':').map_or(formula.as_str(), |(_, formula)| formula);
    (formula.is_empty() || formula == format!("{name}+1")) && said(tag, "num-format").is_none_or(|digits| digits == "1") && crate::series::named(&name).is_some_and(|own| own == name)
}

/// What something stands in: the text, a frame that is a box here, the words of such a one, or what is kept as it is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum In { Text, Frame, Box, Kept }

/// All of a part of the text, but for those that were taken out and stand beside it.
pub fn all(text: &str, part: Range<usize>) -> Vec<Nth> {
    let mut found = Vec::new();
    if !text[part.clone()].contains("<text:sequence ") { return found; }
    let mut reader = Reader::within(text.as_bytes(), part.start, part.end);
    let mut open: Vec<In> = Vec::new();
    while let Some(event) = reader.next() {
        let tag = match event { Event::Start(tag) => tag, Event::End(_) => { open.pop(); continue; } _ => continue };
        let around = open.last().copied().unwrap_or(In::Text);
        match tag.name {
            b"text:tracked-changes" if !tag.empty => { past(&mut reader, b"text:tracked-changes"); continue; }
            b"text:sequence" => {
                let (from, name) = (reader.at(), owned(&tag, "name"));
                if !tag.empty { past(&mut reader, b"text:sequence"); }
                let shows = from..if tag.empty { from } else { reader.start };
                found.push(Nth { name, told: usual(&tag) && matches!(around, In::Text | In::Box) && !tag.empty && !text[shows.clone()].contains('<'), gone: false, shows });
                continue;
            }
            _ => {}
        }
        if tag.empty { continue; }
        // A frame that leads somewhere is one of the words.
        let apart = tag.name == b"text:note" || tag.name.starts_with(b"draw:") && tag.name != b"draw:a" || tag.name == b"office:annotation" || tag.name == b"table:shapes";
        open.push(match around {
            In::Text if tag.name == b"draw:frame" && words(&text[reader.start..part.end]).is_some() => In::Frame,
            In::Frame if tag.name == b"draw:text-box" => In::Box,
            In::Text | In::Box if !apart => around,
            _ => In::Kept,
        });
    }
    found
}
/// The series that something kept has numbers of.
pub fn names(file: &str) -> BTreeSet<String> { all(file, 0..file.len()).into_iter().map(|nth| nth.name.to_lowercase()).collect() }

/// One that shows this; `name`: what the file calls it, for others to name it.
pub fn sequence(of: &str, name: &str, shows: &str) -> String {
    let of = escaped(of);
    let name = if name.is_empty() { String::new() } else { format!("text:ref-name=\"{}\" ", escaped(name)) };
    format!("<text:sequence {name}text:name=\"{of}\" text:formula=\"ooow:{of}+1\" style:num-format=\"1\">{shows}</text:sequence>")
}
pub fn field(of: &str, shows: &str) -> String { sequence(of, "", shows) }
/// What the file calls each of them.
pub fn called(text: &str) -> BTreeSet<String> { let own = |at: usize| { let tag = &text[at..at + text[at..].find('>')?]; let (_, rest) = tag.split_once(" text:ref-name=\"")?; Some(rest.split('"').next()?.into()) }; text.match_indices("<text:sequence ").filter_map(|(at, _)| own(at)).collect() }

/// The numbers of these series in the text of a file are made to show what they are, and the series are told of before the text.
pub fn numbered(mut text: String, series: &Series) -> String {
    if series.is_empty() { return text; }
    let all = all(&text, 0..text.len());
    let mut names: BTreeSet<String> = text.match_indices("<text:sequence ").filter_map(|(at, _)| first(&text[at..]).map(|tag| owned(&tag, "name"))).filter(|name| series.contains(&name.to_lowercase())).collect();
    for (at, number) in right(all, series).into_iter().rev() { if text[at.clone()] != *number { text.replace_range(at, &number); } }
    // Where they are told of: after the changes and other names, and before all words.
    let Some(body) = find(&text, "office:text") else { return text };
    let mut place = (body.inside.start, true);
    let mut reader = Reader::within(text.as_bytes(), body.inside.start, body.inside.end);
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { if let Event::Text(_) = event { continue } else { break } };
        match local(tag.name) {
            b"forms" | b"tracked-changes" | b"variable-decls" => { if !tag.empty { past(&mut reader, tag.name); } place = (reader.at(), true); }
            b"sequence-decls" if !tag.empty => {
                while let Some(event) = reader.next() { match event { Event::Start(tag) => { names.remove(&owned(&tag, "name")); } Event::End(b"text:sequence-decls") => break, _ => {} } }
                place = (reader.start, false);
                break;
            }
            _ => break,
        }
    }
    if !names.is_empty() {
        let more: String = names.iter().map(|name| format!("<text:sequence-decl text:display-outline-level=\"0\" text:name=\"{}\"/>", escaped(name))).collect();
        text.insert_str(place.0, &if place.1 { format!("<text:sequence-decls>{more}</text:sequence-decls>") } else { more });
    }
    spaced(text, &[("ooow", "http://openoffice.org/2004/writer")])
}

/// Whether a caption that the text refers to has another number now than it had, or is gone; `ours`: the references that say what is there.
pub fn outdated(was: &str, is: &str, ours: &Known) -> bool {
    if was == is { return false; }
    let name = |tag: &str| tag.split_once(" text:ref-name=\"").and_then(|(_, rest)| rest.split('"').next()).map(String::from);
    let tags = |text: &str, what: &str| -> Vec<(String, String)> { text.match_indices(what).filter_map(|(at, _)| { let (tag, rest) = text[at..].split_once('>')?; Some((name(tag)?, rest.split('<').next()?.into())) }).collect() };
    let names: BTreeSet<String> = is.match_indices("<text:sequence-ref ").map(|(at, _)| &is[at..]).filter(|one| !super::refers::form(one).is_some_and(|one| ours.contains(&one))).filter_map(|one| name(one.split_once('>')?.0)).collect();
    if names.is_empty() { return false; }
    let said = |text: &str| -> BTreeSet<(String, String)> { tags(text, "<text:sequence ").into_iter().filter(|(name, _)| names.contains(name)).collect() };
    said(was) != said(is)
}
