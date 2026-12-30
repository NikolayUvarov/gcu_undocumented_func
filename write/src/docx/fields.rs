//! The fields of a `.docx` file: each begins in one run and ends in another, which may be of another paragraph. They are found
//! before the text is read.
use super::styles::inside;
use crate::doc::Count;
use crate::office::xml::past;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::said;
use mind::xml::{unescape, Event, Reader};

/// How many fields stand in one another.
const DEEP: usize = 64;

/// Where a field begins, gives what it says, or ends: the element, its run and what is said of that run, what the run stands in,
/// the paragraph, and whether nothing is before it in the run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place { pub at: Range<usize>, pub run: usize, pub face: Range<usize>, pub around: usize, pub paragraph: usize, pub first: bool }

#[derive(Clone, Debug, Default)]
pub struct Field { pub begins: Place, pub gives: Option<Place>, pub ends: Option<Place>, /** What it says it is. */ pub says: String, /** What it gives is more than words. */ pub rich: bool, /** Nothing stands before it in its paragraph. */ pub alone: bool }

impl Field {
    /// Whether two places of it are in one paragraph and one element there.
    fn beside(&self, other: &Option<Place>) -> bool { other.as_ref().is_some_and(|other| (other.around, other.paragraph) == (self.begins.around, self.begins.paragraph)) }
    pub fn whole(&self) -> bool { self.beside(&self.ends) && (self.gives.is_none() || self.beside(&self.gives)) }
    pub fn given(&self) -> bool { self.beside(&self.gives) }
    pub fn name(&self) -> &str { self.says.split_whitespace().next().unwrap_or("") }
}

/// The number a field gives in usual digits: the page's own, or how many there are.
pub fn count(says: &str) -> Option<Count> {
    let says = says.replace("\\*", " \\* ").to_ascii_uppercase();
    let mut words = says.split_whitespace();
    let count = match words.next()? { "PAGE" => Count::Page, "NUMPAGES" => Count::Pages, _ => return None };
    let looks: Vec<&str> = words.collect();
    looks.chunks(2).all(|look| matches!(look, ["\\*", "MERGEFORMAT" | "CHARFORMAT" | "ARABIC"])).then_some(count)
}

#[derive(Default)]
pub struct Fields {
    /// By where each begins.
    pub all: BTreeMap<usize, Field>,
    /// Paragraphs that are one table of contents or the like: where the first begins and the last ends.
    pub stretches: BTreeMap<usize, (usize, &'static str)>,
}

/// The run from the first place to the last one, as a stretch of the file that stands among runs.
pub fn stretch(text: &str, from: &Place, to: &Place) -> String {
    let begins = if from.first { String::from(&text[from.run..from.at.start]) } else { let face = &text[from.face.clone()]; format!("<w:r>{}", if face.is_empty() { String::new() } else { format!("<w:rPr>{face}</w:rPr>") }) };
    [&begins, &text[from.at.start..to.at.end], "</w:r>"].concat()
}

pub fn find(text: &str, part: Range<usize>) -> Fields {
    let mut found = Fields::default();
    let mut reader = Reader::within(text.as_bytes(), part.start, part.end);
    // The elements that are open, and which of them are paragraphs, with how much stands in each.
    let mut open: Vec<usize> = Vec::new();
    let mut paragraphs: Vec<(usize, usize)> = Vec::new();
    let mut fields: Vec<Field> = Vec::new();
    // The run, what is said of it, and whether something stood in it.
    let (mut run, mut face, mut first) = (0, 0..0, true);
    // Fields that ended in this paragraph, with the words it had then.
    let mut ended: Vec<(usize, usize, &'static str)> = Vec::new();
    while let Some(event) = reader.next() {
        let at = reader.start..reader.at();
        match event {
            Event::Start(tag) => {
                let around = open.last().copied().unwrap_or(0);
                match tag.name {
                    b"w:p" if !tag.empty => paragraphs.push((at.start, 0)),
                    b"w:r" => (run, face, first) = (at.start, 0..0, true),
                    b"w:rPr" if !tag.empty && around == run => {
                        past(&mut reader, b"w:rPr");
                        let own = inside(&text[at.start..reader.at()]);
                        face = own.as_ptr() as usize - text.as_ptr() as usize..own.as_ptr() as usize - text.as_ptr() as usize + own.len();
                        continue;
                    }
                    b"w:fldChar" => {
                        // Until its end, if it is not empty.
                        if !tag.empty { past(&mut reader, b"w:fldChar"); }
                        let paragraph = paragraphs.last().copied().unwrap_or_default();
                        let outer = open.len().checked_sub(2).map_or(0, |at| open[at]);
                        let place = Place { at: at.start..reader.at(), run, face: face.clone(), around: outer, paragraph: paragraph.0, first: core::mem::take(&mut first) };
                        match said(&tag, "fldCharType") {
                            Some("begin") => { if fields.len() < DEEP { fields.push(Field { begins: place, alone: paragraph.1 == 0, ..Field::default() }); } else { fields.clear(); } }
                            Some("separate") => if let Some(field) = fields.last_mut() { field.gives.get_or_insert(place); },
                            Some("end") => if let Some(mut field) = fields.pop() {
                                field.ends = Some(place);
                                let what = match field.name().to_ascii_uppercase().as_str() { "TOC" | "TOA" => "contents", "INDEX" => "index", "BIBLIOGRAPHY" => "bibliography", _ => "" };
                                if !what.is_empty() && field.alone && field.begins.paragraph != paragraph.0 { ended.push((field.begins.paragraph, paragraph.1, what)); }
                                found.all.insert(field.begins.at.start, field);
                            },
                            _ => {}
                        }
                        continue;
                    }
                    b"w:instrText" | b"w:delInstrText" if !tag.empty => {
                        let mut says = String::new();
                        while let Some(event) = reader.next() { match event { Event::Text(text) => unescape(core::str::from_utf8(text).unwrap_or(""), &mut says), Event::Data(text) => says.push_str(core::str::from_utf8(text).unwrap_or("")), Event::End(b"w:instrText" | b"w:delInstrText") => break, _ => {} } }
                        if let Some(field) = fields.last_mut().filter(|field| field.gives.is_none()) { field.says.push_str(&says); }
                        first = false;
                        continue;
                    }
                    b"w:drawing" | b"w:pict" | b"w:object" | b"mc:AlternateContent" | b"w:footnoteReference" | b"w:endnoteReference" | b"w:commentReference" => { first = false; for field in &mut fields { field.rich = true; } if let Some(last) = paragraphs.last_mut() { last.1 += 1; } }
                    // A stop of the paragraph has the name of a tab, but is none of its words.
                    b"w:t" | b"w:delText" | b"w:tab" | b"w:br" | b"w:sym" | b"w:cr" if around == run => { first = false; if let Some(last) = paragraphs.last_mut() { last.1 += 1; } }
                    _ => if around == run { first = false; },
                }
                if !tag.empty { open.push(at.start); }
            }
            Event::End(name) => {
                open.pop();
                if name == b"w:p" {
                    let Some((_, count)) = paragraphs.pop() else { continue };
                    // All of it is of the field, and stands in one place.
                    for (from, then, what) in ended.drain(..) { if then == count && beside(text, from..at.end) { found.stretches.insert(from, (at.end, what)); } }
                }
            }
            _ => {}
        }
    }
    // Those that never end begin nothing.
    for field in fields { found.all.insert(field.begins.at.start, field); }
    found
}

// Whether a stretch is whole elements beside each other.
fn beside(text: &str, range: Range<usize>) -> bool {
    let (mut depth, mut reader) = (0i32, Reader::within(text.as_bytes(), range.start, range.end));
    while let Some(event) = reader.next() { match event { Event::Start(tag) => depth += i32::from(!tag.empty), Event::End(_) => { depth -= 1; if depth < 0 { return false; } } _ => {} } }
    depth == 0
}
