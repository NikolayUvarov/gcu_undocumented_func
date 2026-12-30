//! Lists of contents in a `.docx` text (258-APP-0367): a field whose result is a paragraph for each heading, often within a control
//! that has the title before it (ECMA-376-1, 17.16.5.68, 17.5.2.12). Only a list that is made from headings from the first level on
//! is one here; what else a field says of itself stays as it is.
use super::fields;
use super::looks::{self, Tabs};
use super::reading::opening;
use super::styles::{Family, Styles};
use super::writing::{around, drop, joined, put, say, told, PARAGRAPH};
use crate::office::contents::Line;
use crate::office::xml::{children, escaped, first, inside, past};
use crate::stops::Side;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::{Mark, Numbers};
use mind::package::{owned, said};
use mind::xml::{Event, Reader};

/// The control a new list stands in, and the end of any.
pub const OPEN: &str = "<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>";
pub const CLOSE: &str = "</w:sdtContent></w:sdt>";
/// What a new one says it is made of.
const SAYS: &str = " TOC \\o \"1-3\" \\h \\z \\u ";
/// How many levels headings have here.
const LEVELS: u8 = 6;

/// A list the file has, in parts one after another: what is before the title, that, and the lines; then the control ends.
pub struct List<'a> {
    pub open: &'a str, pub title: Option<&'a str>, pub lines: &'a str, pub close: &'a str,
    /// Down to which level it has the headings.
    pub levels: u8,
    says: String,
    paragraphs: Vec<&'a str>,
    /// The field ends in the last line, not in a paragraph after it.
    joined: bool,
}

impl<'a> List<'a> { /** The paragraph it begins with below its title. */ pub fn first(&self) -> &'a str { self.paragraphs.first().copied().unwrap_or("") } }

/// What a field says of itself, word by word; what stands in quotes is one.
fn spoken(says: &str) -> Vec<String> {
    let (mut words, mut quoted, mut word) = (Vec::new(), false, None::<String>);
    for c in says.chars() {
        match c {
            '"' => { if quoted || word.is_some() { words.extend(word.take()); } quoted = !quoted; if quoted { word = Some(String::new()); } }
            c if quoted => word.get_or_insert_default().push(c),
            c if c.is_whitespace() => words.extend(word.take()),
            '\\' => { words.extend(word.replace("\\".into())); }
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// Down to which level a field has the headings of a text, if it has them from the first one on, and nothing else. `codes`: the
/// text has entries of its own for such lists.
fn levels(says: &str, codes: bool) -> Option<u8> {
    let words = spoken(says);
    let mut words = words.iter().map(String::as_str).peekable();
    if !words.next()?.eq_ignore_ascii_case("TOC") { return None; }
    let mut levels = LEVELS;
    while let Some(word) = words.next() {
        let more = words.next_if(|next| !next.starts_with('\\'));
        match (word.to_ascii_lowercase().as_str(), more) {
            // Links, no numbers in the web view, outline levels, and tabs and line ends of the headings.
            ("\\h" | "\\z" | "\\u" | "\\w" | "\\x", None) | ("\\*", Some(_)) => {}
            ("\\f", None) if !codes => {}
            ("\\o", None) => levels = LEVELS,
            ("\\o", Some(range)) => { let (from, to) = range.split_once('-')?; if from.trim() != "1" { return None; } levels = to.trim().parse::<u8>().ok().filter(|to| (1..=9).contains(to))?.min(LEVELS); }
            _ => return None,
        }
    }
    Some(levels)
}
/// The same with other levels.
fn leveled(says: &str, levels: u8) -> String {
    let range = format!("\\o \"1-{levels}\"");
    let Some(at) = says.to_ascii_lowercase().find("\\o") else { let at = says.to_ascii_uppercase().find("TOC").map_or(0, |at| at + 3); return format!("{} {range}{}", &says[..at], &says[at..]); };
    let rest = says[at + 2..].trim_start();
    let rest = match rest.strip_prefix('"') { Some(quoted) => quoted.split_once('"').map_or("", |(_, rest)| rest), None if rest.starts_with('\\') => return format!("{}{range} {rest}", &says[..at]), None => rest.find(|c: char| c.is_whitespace() || c == '\\').map_or("", |at| &rest[at..]) };
    format!("{}{range}{rest}", &says[..at])
}

/// Whether a stretch of runs has nothing that is seen: blanks at most.
fn bare(xml: &str) -> bool {
    let mut reader = Reader::new(xml.as_bytes());
    while let Some(event) = reader.next() {
        match event { Event::Start(tag) if matches!(tag.name, b"w:pPr" | b"w:rPr") => if !tag.empty { past(&mut reader, tag.name); }, Event::Start(tag) if !matches!(tag.name, b"w:p" | b"w:r" | b"w:t" | b"w:hyperlink" | b"w:bookmarkStart" | b"w:bookmarkEnd" | b"w:proofErr" | b"w:fldChar" | b"w:lastRenderedPageBreak") => return false, Event::Text(text) if !text.trim_ascii().is_empty() => return false, _ => {} }
    }
    true
}

/// Whether a title has no words, so that a paragraph without any still is it.
pub fn blank(title: &str) -> bool { bare(title) && !title.contains("<w:t>") && !title.contains("<w:t ") }

/// A list as the document has one, if what the file has there is no more than that.
pub fn known(raw: &str, codes: bool) -> Option<List<'_>> {
    let (from, to) = if raw.starts_with("<w:sdt") { (opening(raw)?, raw.rfind("</w:sdtContent>")?) } else { (0, raw.len()) };
    let inner = raw.get(from..to)?;
    let mut paragraphs = Vec::new();
    for (name, whole) in children(inner) { match name { "w:p" => paragraphs.push(whole), "w:bookmarkStart" | "w:bookmarkEnd" | "w:proofErr" => {} _ => return None } }
    let at = |whole: &str| whole.as_ptr() as usize - inner.as_ptr() as usize;
    let found = fields::find(inner, 0..inner.len());
    let mut lists = found.all.values().filter(|field| field.name().eq_ignore_ascii_case("TOC"));
    let field = lists.next().filter(|field| field.alone && field.gives.is_some())?;
    let ends = field.ends.as_ref()?;
    if lists.next().is_some() { return None; }
    let levels = levels(&field.says, codes)?;
    let begins = paragraphs.iter().position(|whole| at(whole) == field.begins.paragraph)?;
    let last = *paragraphs.last()?;
    if begins > 1 || at(last) != ends.paragraph || !bare(&inner[ends.at.end..]) { return None; }
    let title = (begins == 1).then(|| paragraphs.remove(0));
    if title.is_some_and(|title| found.all.values().any(|field| field.begins.paragraph == at(title) && !field.whole()) || ["<w:sectPr", " w:type=\"page\"", " w:type=\"column\"", "<w:txbxContent"].iter().any(|one| title.contains(one))) { return None; }
    let start = title.map_or(0, |title| at(title) + title.len());
    let lines = &inner[start..];
    if ["<w:ins ", "<w:del ", "<w:moveFrom", "<w:moveTo", "Change ", "<w:comment", "<w:footnoteReference", "<w:endnoteReference", "<w:perm", "<w:txbxContent"].iter().any(|one| lines.contains(one)) { return None; }
    let joined = paragraphs.len() == 1 || !bare(&inner[at(last)..ends.at.start]);
    // Where a section ends with it, the paragraph that says so stays.
    if let Some(section) = lines.find("<w:sectPr") { if joined || start + section < at(last) { return None; } }
    let head = title.map_or(from, |title| from + at(title));
    Some(List { open: &raw[..head], title, lines, close: &raw[to..], levels, says: field.says.clone(), paragraphs, joined })
}

/// What a paragraph of the file says of itself.
pub fn own(paragraph: &str) -> &str { children(inside(paragraph)).into_iter().find(|(name, _)| *name == "w:pPr").map_or("", |(_, whole)| inside(whole)) }
/// A paragraph of the file that begins a page, or does not.
pub fn turned(paragraph: &str, page: bool) -> String {
    let mut all = told(own(paragraph));
    if page { put(&mut all, "w:pageBreakBefore", &PARAGRAPH, "<w:pageBreakBefore/>".into()); } else { drop(&mut all, &["w:pageBreakBefore"]); }
    let rest: String = children(inside(paragraph)).into_iter().filter(|(name, _)| *name != "w:pPr").map(|(_, whole)| whole).collect();
    format!("<w:p>{}{rest}</w:p>", around("w:pPr", &joined(&all)))
}

/// What a paragraph says of itself but of its end and its section.
fn kind(says: &str) -> String { children(inside(says)).into_iter().filter(|(name, _)| !matches!(*name, "w:sectPr" | "w:rPr")).map(|(_, whole)| whole).collect() }
/// What each paragraph says of itself in something kept, but for those in frames of drawings.
pub fn kinds(file: &str) -> Vec<String> {
    let (mut all, mut reader) = (Vec::new(), Reader::new(file.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        match tag.name {
            b"w:pPr" if !tag.empty => { let from = reader.start; past(&mut reader, b"w:pPr"); all.push(kind(&file[from..reader.at()])); }
            b"w:txbxContent" | b"mc:Fallback" if !tag.empty => past(&mut reader, tag.name),
            _ => {}
        }
    }
    all
}

/// The number each of some places has before its words, as the text says it of the paragraph the place is in.
pub fn numbers(text: &str, styles: &Styles, mut numbers: Numbers, wanted: &BTreeSet<&str>) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut dresses: BTreeMap<String, Option<(u32, usize)>> = BTreeMap::new();
    let mut reader = Reader::new(text.as_bytes());
    let mut now: Option<String> = None;
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        match tag.name {
            b"w:p" => now = None,
            b"w:pPr" if !tag.empty => {
                let from = reader.start;
                past(&mut reader, b"w:pPr");
                let raw = kind(&text[from..reader.at()]);
                let place = match dresses.get(&raw) { Some(known) => *known, None => { let place = styles.dress(&raw, &numbers).place; dresses.insert(raw, place); place } };
                now = place.and_then(|(list, level)| numbers.next(list, level)).and_then(|mark| if let Mark::Text(text) = mark { Some(text) } else { None }).filter(|text| !text.trim().is_empty());
            }
            b"w:txbxContent" | b"mc:Fallback" if !tag.empty => past(&mut reader, tag.name),
            // Where there are two of a name, the first is led to.
            b"w:bookmarkStart" => if let Some(name) = said(&tag, "name").map(|_| owned(&tag, "name")).filter(|name| wanted.contains(name.as_str())) { out.entry(name).or_insert_with(|| now.clone()); },
            _ => {}
        }
    }
    out.into_iter().filter_map(|(name, number)| Some((name, number?))).collect()
}

/// How a line of a level looks: what is said of its paragraph, of its words, and of its page's number.
#[derive(Clone, Default)]
struct Row { own: String, words: String, page: String }

/// What lines are made of beside themselves. `wide`: how wide the text is, before and now, in twips.
pub struct Making<'a> { pub styles: &'a Styles, pub numbers: &'a Numbers, pub wide: [i32; 2], /** What stands before each heading, by its place. */ pub before: &'a BTreeMap<String, String> }

impl Making<'_> {
    // The rows a list of the file has, by their levels.
    fn rows(&self, list: &List) -> BTreeMap<u8, Row> {
        let mut rows = BTreeMap::new();
        for paragraph in &list.paragraphs {
            let own = own(paragraph);
            let style = self.styles.of(own).0;
            let Some(level) = (1..=LEVELS).find(|level| self.styles.named(Family::Paragraph, &format!("toc {level}")) == Some(&style)) else { continue };
            // Its words, and at its end its page.
            let (mut words, mut page, mut face, mut reader) = (None, "", "", Reader::new(paragraph.as_bytes()));
            while let Some(event) = reader.next() {
                match event {
                    Event::Start(tag) if tag.name == b"w:pPr" && !tag.empty => past(&mut reader, b"w:pPr"),
                    Event::Start(tag) if tag.name == b"w:r" => face = "",
                    Event::Start(tag) if tag.name == b"w:rPr" && !tag.empty => { let from = reader.start; past(&mut reader, b"w:rPr"); face = inside(&paragraph[from..reader.at()]); }
                    Event::Start(tag) if tag.name == b"w:t" => { words.get_or_insert(face); page = face; }
                    _ => {}
                }
            }
            let Some(words) = words else { continue };
            let mut own = told(own);
            drop(&mut own, &["w:sectPr", "w:pageBreakBefore"]);
            rows.entry(level).or_insert_with(|| Row { own: joined(&own), words: words.into(), page: page.into() });
        }
        rows
    }
    fn stops(&self, own: &str) -> Tabs { let mut tabs = self.styles.tabs(&self.styles.of(own).0); looks::stops(own, &mut tabs); tabs }

    /// The lines of a list, with all that is around them in its field; `style`: gives the style of a level's lines.
    pub fn lines(&self, list: Option<&List>, levels: u8, lines: &[Line], style: &mut dyn FnMut(u8) -> String) -> String {
        let mut rows = list.map_or_else(BTreeMap::new, |list| self.rows(list));
        let any = rows.values().next().cloned().unwrap_or_default();
        // Where the numbers of the pages stand in it.
        let right = |tabs: &Tabs| tabs.iter().rev().find_map(|(at, what)| what.filter(|what| what.0 == Side::Right).map(|(_, lead)| (*at, lead)));
        let edge = rows.values().find_map(|row| right(&self.stops(&row.own))).map(|(at, _)| at).filter(|at| (at - self.wide[0]).abs() > 40).unwrap_or(self.wide[1]);
        let says = list.map_or(SAYS, |list| list.says.as_str());
        let says = if self::levels(says, false) == Some(levels) { says.into() } else { leveled(says, levels) };
        let linked = spoken(&says).iter().any(|word| word.eq_ignore_ascii_case("\\h"));
        let field = |what: &str| format!("<w:fldChar w:fldCharType=\"{what}\"/>");
        let run = |face: &str, inside: &str| format!("<w:r>{}{inside}</w:r>", around("w:rPr", face));
        let head = [run("", &field("begin")), run("", &format!("<w:instrText xml:space=\"preserve\">{}</w:instrText>", escaped(&says))), run("", &field("separate"))].concat();
        let mut out = String::new();
        let mut begins = Some(head);
        for line in lines.iter().filter(|line| line.level <= levels) {
            let row = rows.entry(line.level).or_insert_with(|| Row { own: format!("<w:pStyle w:val=\"{}\"/>", escaped(&style(line.level))), ..any.clone() });
            // A number that only the file has comes before one that is written.
            let counted = self.before.get(&line.place).filter(|_| !line.place.is_empty() && (line.typed || line.number.is_empty()));
            let number = counted.or(Some(&line.number)).filter(|number| !number.is_empty());
            let own = self.stood(&row.own, number.map(|number| number.chars().count()), edge);
            out.extend(["<w:p>", &around("w:pPr", &own)]);
            out.extend(begins.take());
            let link = linked && !line.place.is_empty();
            if link { out.extend(["<w:hyperlink w:anchor=\"", &escaped(&line.place), "\" w:history=\"1\">"]); }
            let words = |text: &str| { let mut said = String::new(); say(&mut said, text); said };
            for number in counted.into_iter().chain([&line.number]).filter(|number| !number.is_empty()) { out.extend([run(&row.words, &words(number)), run(&row.words, "<w:tab/>")]); }
            out.extend([run(&row.words, &words(&line.words)), run(&row.page, "<w:tab/>")]);
            let page = if line.page > 0 { run(&row.page, &format!("<w:t>{}</w:t>", line.page)) } else { String::new() };
            if line.place.is_empty() { out.push_str(&page); } else {
                out.extend([run(&row.page, &field("begin")), run(&row.page, &format!("<w:instrText xml:space=\"preserve\"> PAGEREF {} \\h </w:instrText>", escaped(&line.place))), run(&row.page, &field("separate")), page, run(&row.page, &field("end"))]);
            }
            out.push_str(if link { "</w:hyperlink></w:p>" } else { "</w:p>" });
        }
        let count = lines.iter().filter(|line| line.level <= levels).count();
        if let Some(begins) = begins { out.extend(["<w:p>", &around("w:pPr", &format!("<w:pStyle w:val=\"{}\"/>", escaped(&style(1)))), &begins, "</w:p>"]); }
        // Where the field ends, and with it places that began before it or go on after it.
        let own = list.filter(|list| !list.joined).and_then(|list| list.paragraphs.last().copied());
        let marks = list.map_or(String::new(), |list| unpaired(&list.lines[..list.lines.len() - own.map_or(0, str::len)]));
        let ending = |text: &mut String, more: &str| { let at = text.len() - "</w:p>".len(); text.insert_str(at, more); };
        match own {
            Some(own) if own.ends_with("</w:p>") => { out.push_str(own); ending(&mut out, &marks); }
            _ if list.is_some_and(|list| list.joined && (count > 1 || count > 0 && !list.close.is_empty())) => ending(&mut out, &[run("", &field("end")), marks].concat()),
            _ => out.extend(["<w:p>", &run("", &field("end")), &marks, "</w:p>"]),
        }
        out
    }

    // What is said of a line's paragraph, with the stops it needs: one behind its number, if it has one of so many signs, and one
    // for that of its page.
    fn stood(&self, own: &str, number: Option<usize>, edge: i32) -> String {
        let mut all = told(own);
        let mut stops: Vec<String> = all.iter().find(|(name, _)| name == "w:tabs").map_or(Vec::new(), |(_, whole)| children(inside(whole)).into_iter().map(|(_, whole)| String::from(whole)).collect());
        let at = |stop: &String| first(stop).and_then(|tag| said(&tag, "pos").and_then(|at| at.parse::<i32>().ok())).unwrap_or(0);
        let left = |stop: &String| first(stop).is_some_and(|tag| matches!(said(&tag, "val"), Some("left" | "start" | "num")));
        let right = |stop: &String| first(stop).is_some_and(|tag| matches!(said(&tag, "val"), Some("right" | "end")));
        // In another room its end is elsewhere.
        if self.wide[0] != self.wide[1] { stops.retain(|stop| !right(stop) || (at(stop) - self.wide[0]).abs() > 40); }
        if number.is_none() { stops.retain(|stop| !left(stop)); }
        let have = |stops: &[String]| -> String { let mut other = all.clone(); if stops.is_empty() { drop(&mut other, &["w:tabs"]); } else { put(&mut other, "w:tabs", &PARAGRAPH, format!("<w:tabs>{}</w:tabs>", stops.concat())); } joined(&other) };
        let indent = self.styles.dress(own, self.numbers).left;
        if let Some(signs) = number {
            if !self.stops(&have(&stops)).iter().any(|(at, what)| *at > indent && what.is_some_and(|what| what.0 == Side::Left)) { stops.insert(0, format!("<w:tab w:val=\"left\" w:pos=\"{}\"/>", indent + ((signs as i32 * 110 + 60) / 220 + 1).clamp(2, 12) * 220)); }
        }
        if !self.stops(&have(&stops)).values().any(|what| what.is_some_and(|what| what.0 == Side::Right)) { stops.push(format!("<w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{edge}\"/>")); }
        if stops.is_empty() { drop(&mut all, &["w:tabs"]); } else { put(&mut all, "w:tabs", &PARAGRAPH, format!("<w:tabs>{}</w:tabs>", stops.concat())); }
        joined(&all)
    }
}

/// The marks of places in a stretch whose other end is not in it.
fn unpaired(xml: &str) -> String {
    let mut open: Vec<(String, &str)> = Vec::new();
    let mut reader = Reader::new(xml.as_bytes());
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if !matches!(tag.name, b"w:bookmarkStart" | b"w:bookmarkEnd") || !tag.empty { continue; }
        let (id, whole) = (owned(&tag, "id"), &xml[reader.start..reader.at()]);
        match open.iter().position(|(other, begun)| *other == id && begun.starts_with("<w:bookmarkStart")) { Some(at) if tag.name == b"w:bookmarkEnd" => { open.remove(at); } _ => open.push((id, whole)) }
    }
    open.into_iter().map(|(_, whole)| whole).collect()
}
