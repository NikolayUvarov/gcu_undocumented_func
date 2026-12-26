//! The styles of an OpenDocument text: what each gives a paragraph or words, and how the file has it, so that a style can be
//! written anew with one thing changed.
use crate::doc::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

/// Attributes by their names with the prefixes, values as they are written.
pub type Attributes = Vec<(String, String)>;
pub fn attributes(tag: &Tag) -> Attributes { tag.attributes().map(|(name, value)| (String::from_utf8_lossy(name).into(), String::from_utf8_lossy(value).into())).collect() }
pub fn value<'a>(of: &'a Attributes, name: &str) -> Option<&'a str> { of.iter().find(|(other, _)| other == name).map(|(_, value)| value.as_str()) }
pub fn put(of: &mut Attributes, name: &str, value: &str) { match of.iter_mut().find(|(other, _)| other == name) { Some((_, old)) => *old = value.into(), None => of.push((name.into(), value.into())) } }
pub fn text(of: &Attributes) -> String { let mut out = String::new(); for (name, value) in of { let quote = if value.contains('"') { '\'' } else { '"' }; out.extend([" ", name, "="]); out.push(quote); out += value; out.push(quote); } out }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family { Paragraph, Text, Table }

/// A style as the file has it: its own attributes, those of its paragraphs (or its table) with what stands in them, those of
/// its words, and everything else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts { pub own: Attributes, pub block: Attributes, pub inside: String, pub words: Attributes, pub within: String, pub rest: String }

/// What is said of how words look; `off`: marks that they do not have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Says { pub on: u8, pub off: u8, pub colour: Option<Option<[u8; 3]>>, pub behind: Option<Option<[u8; 3]>> }
impl Says {
    /// With what another one says over it.
    pub fn with(self, over: Says) -> Says { Says { on: self.on & !over.off | over.on, off: self.off & !over.on | over.off, colour: over.colour.or(self.colour), behind: over.behind.or(self.behind) } }
}

/// What a paragraph is by its style. Of a style with a name only what it is for is said: how it looks is its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dress { pub kind: Kind, pub quote: bool, /** The head of a table's column. */ pub head: bool, pub align: Align, pub page: bool, /** The last line of a program's text. */ pub ends: bool, /** Room is left after it. */ pub apart: bool, pub says: Says }

/// A level of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level { pub numbered: bool, pub start: u32 }

#[derive(Default)]
struct Style { parts: Parts, says: Says }

#[derive(Default)]
pub struct Styles {
    /// Those of the document alone, and those with names of their own; by family and name.
    auto: BTreeMap<(Family, String), Style>,
    named: BTreeMap<(Family, String), Style>,
    lists: BTreeMap<String, Vec<Level>>,
    /// Styles with names that the file has not and can get, with how they are written.
    spare: BTreeMap<(Family, String), (Style, String)>,
    /// Fonts whose letters are all of one width.
    fixed: BTreeSet<String>,
}

const MONO: [&str; 9] = ["courier", "mono", "consolas", "menlo", "typewriter", "terminal", "fixed", "lucida console", "inconsolata"];
fn mono(name: &str) -> bool { let name = name.to_ascii_lowercase(); MONO.iter().any(|one| name.contains(one)) }

/// A style's name as it is meant: `Text_20_body` is `text body`.
pub fn meant(name: &str) -> String {
    let (mut out, mut left) = (String::new(), name);
    while let Some(at) = left.find('_') {
        out.push_str(&left[..at]);
        let hex = left[at + 1..].split('_').next().filter(|hex| (1..=6).contains(&hex.len()) && left.len() > at + 1 + hex.len());
        match hex.and_then(|hex| u32::from_str_radix(hex, 16).ok()).and_then(char::from_u32) { Some(c) => { out.push(c); left = &left[at + 2 + hex.map_or(0, str::len)..]; } None => { out.push('_'); left = &left[at + 1..]; } }
    }
    out.push_str(left);
    out.replace('_', " ").to_lowercase()
}

pub fn colour(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|hex| hex.len() == 6 && hex.is_ascii())?;
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// The number a length such as `0.5in` begins with.
fn length(text: &str) -> f32 { let text = text.trim(); text[..text.find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+')).unwrap_or(text.len())].parse().unwrap_or(0.0) }

impl Styles {
    /// The styles in a document of the package; `auto`: the ones without names of their own.
    pub fn read(&mut self, xml: &str, auto: bool) {
        let mut reader = Reader::new(xml.as_bytes());
        // The kind of styles that is being read, and the lists' style.
        let (mut region, mut list): (Option<bool>, Option<String>) = (None, None);
        while let Some(event) = reader.next() {
            match event {
                Event::Start(tag) => match local(tag.name) {
                    b"styles" if !auto => region = Some(false),
                    b"automatic-styles" if auto => region = Some(true),
                    b"font-face" => {
                        let (name, family) = (owned(&tag, "name"), owned(&tag, "font-family"));
                        if said(&tag, "font-pitch") == Some("fixed") || said(&tag, "font-family-generic") == Some("modern") || mono(&name) || mono(&family) { self.fixed.insert(name); }
                    }
                    b"body" | b"master-styles" => return,
                    b"style" if region.is_some() => {
                        let parts = parts(&mut reader, xml, &tag);
                        let family = match value(&parts.own, "style:family") { Some("paragraph") => Family::Paragraph, Some("text") => Family::Text, Some("table") => Family::Table, _ => continue };
                        let Some(name) = value(&parts.own, "style:name").map(String::from) else { continue };
                        let style = Style { says: self.says(&parts), parts };
                        (if auto { &mut self.auto } else { &mut self.named }).insert((family, name), style);
                    }
                    b"list-style" if region.is_some() && !tag.empty => { let name = owned(&tag, "name"); self.lists.insert(name.clone(), Vec::new()); list = Some(name); }
                    name @ (b"list-level-style-number" | b"list-level-style-bullet" | b"list-level-style-image") => if let Some(levels) = list.as_ref().and_then(|list| self.lists.get_mut(list)) {
                        let nth = said(&tag, "level").and_then(|level| level.parse().ok()).unwrap_or(1usize).clamp(1, 32);
                        if levels.len() < nth { levels.resize(nth, Level { numbered: false, start: 1 }); }
                        levels[nth - 1] = Level { numbered: name == b"list-level-style-number" && said(&tag, "num-format").is_some_and(|format| !format.is_empty()), start: said(&tag, "start-value").and_then(|start| start.parse().ok()).unwrap_or(1) };
                    },
                    _ => {}
                },
                Event::End(name) => match local(name) { b"styles" | b"automatic-styles" => region = None, b"list-style" => list = None, _ => {} },
                _ => {}
            }
        }
    }

    /// Styles with names for those the file has not.
    pub fn offer(&mut self, xml: &str) {
        let mut reader = Reader::new(xml.as_bytes());
        while let Some(event) = reader.next() {
            let (Event::Start(tag), from) = (event, reader.start) else { continue };
            if local(tag.name) != b"style" { continue; }
            let parts = parts(&mut reader, xml, &tag);
            let family = match value(&parts.own, "style:family") { Some("paragraph") => Family::Paragraph, Some("text") => Family::Text, _ => continue };
            let key = (family, String::from(value(&parts.own, "style:name").unwrap_or("")));
            if !self.named.contains_key(&key) { let style = Style { says: self.says(&parts), parts }; self.spare.insert(key, (style, xml[from..reader.at()].into())); }
        }
    }
    pub fn offered(&self, family: Family, name: &str) -> Option<String> { self.spare.get(&(family, String::from(name))).map(|(_, raw)| raw.clone()) }

    /// What a style that is so says of words, alone and with what it is made from.
    pub fn own(&self, parts: &Parts) -> Says { self.says(parts) }
    pub fn said(&self, parts: &Parts) -> Says { value(&parts.own, "style:parent-style-name").map_or(Says::default(), |name| self.look(name)).with(self.says(parts)) }

    // What a style itself says of words.
    fn says(&self, parts: &Parts) -> Says {
        let (mut says, words) = (Says::default(), &parts.words);
        let mut mark = |mark: u8, on: bool| if on { says.on |= mark } else { says.off |= mark };
        if let Some(weight) = value(words, "fo:font-weight") { mark(STRONG, weight == "bold" || weight.parse().is_ok_and(|weight: u32| weight >= 600)); }
        if let Some(style) = value(words, "fo:font-style") { mark(EMPHASIS, matches!(style, "italic" | "oblique")); }
        if let Some(line) = value(words, "style:text-underline-style").or(value(words, "style:text-underline-type")) { mark(UNDERLINE, line != "none"); }
        if let Some(line) = value(words, "style:text-line-through-style").or(value(words, "style:text-line-through-type")) { mark(STRUCK, line != "none"); }
        if let Some(place) = value(words, "style:text-position") {
            let place = place.split(' ').next().unwrap_or("");
            let (up, down) = (place == "super" || length(place) > 0.0, place == "sub" || length(place) < 0.0);
            mark(RAISED, up);
            mark(LOWERED, down);
        }
        let font = value(words, "style:font-name").map(|name| self.fixed.contains(name) || mono(name)).or(value(words, "fo:font-family").map(mono));
        if let Some(fixed) = font { mark(CODE, fixed); }
        // Black is what words are without a colour.
        if let Some(ink) = value(words, "fo:color") { says.colour = Some(colour(ink).filter(|ink| *ink != [0; 3])); }
        if value(words, "style:use-window-font-color") == Some("true") { says.colour = Some(None); }
        if let Some(ink) = value(words, "fo:background-color") { says.behind = Some(colour(ink)); }
        says
    }

    fn get(&self, family: Family, name: &str) -> Option<(&Style, bool)> {
        // The document's own ones come first.
        let key = (family, String::from(name));
        self.auto.get(&key).map(|style| (style, true)).or_else(|| self.with_name(&key).map(|style| (style, false)))
    }
    fn with_name(&self, key: &(Family, String)) -> Option<&Style> { self.named.get(key).or_else(|| self.spare.get(key).map(|(style, _)| style)) }
    pub fn has(&self, family: Family, name: &str) -> bool { self.get(family, name).is_some() }
    pub fn named(&self, family: Family, name: &str) -> bool { self.named.contains_key(&(family, String::from(name))) }
    pub fn list(&self, name: &str) -> Option<&[Level]> { self.lists.get(name).map(Vec::as_slice) }
    /// The styles a name leads to, each made from the next one; the last says whether it has a name of its own.
    fn chain<'a>(&'a self, family: Family, name: &'a str) -> impl Iterator<Item = (&'a str, &'a Style, bool)> + 'a {
        let mut next = Some((name, false));
        (0..32).map_while(move |_| {
            let (name, named) = next.take()?;
            let (style, auto) = if named { (self.with_name(&(family, String::from(name)))?, false) } else { self.get(family, name)? };
            next = value(&style.parts.own, "style:parent-style-name").filter(|parent| !parent.is_empty()).map(|parent| (parent, true));
            Some((name, style, !auto))
        })
    }

    /// How the file has a style, for another one to be made of it: one with a name of its own is what that is made from.
    pub fn parts(&self, family: Family, name: &str) -> Parts {
        match self.get(family, name) {
            Some((style, true)) => style.parts.clone(),
            Some((_, false)) => Parts { own: alloc::vec![(String::from("style:parent-style-name"), String::from(name))], ..Parts::default() },
            None => Parts::default(),
        }
    }

    /// What a paragraph with this style is.
    pub fn dress(&self, name: &str) -> Dress {
        let (mut dress, mut known, mut after) = (Dress::default(), false, None);
        for (name, style, named) in self.chain(Family::Paragraph, name) {
            let parts = &style.parts;
            if after.is_none() { after = value(&parts.block, "fo:margin-bottom").or(value(&parts.block, "fo:margin")).map(|room| length(room) > 0.0); }
            if !named {
                dress.align = match value(&parts.block, "fo:text-align") { Some("start" | "left") => Align::Left, Some("center") => Align::Centre, Some("end" | "right") => Align::Right, Some("justify") => Align::Both, _ => Align::Own };
                dress.page = value(&parts.block, "fo:break-before") == Some("page") || value(&parts.own, "style:master-page-name").is_some_and(|name| !name.is_empty());
                dress.says = style.says;
                dress.ends = value(&parts.block, "fo:margin-bottom").is_some_and(|room| length(room) > 0.0);
                continue;
            }
            if known { continue; }
            known = true;
            let name = meant(name);
            let level = value(&parts.own, "style:default-outline-level").or(name.strip_prefix("heading ")).and_then(|level| level.parse::<u8>().ok()).filter(|level| *level > 0);
            match name.as_str() {
                "title" => dress.kind = Kind::Title,
                "quotations" | "quote" | "intense quote" | "block text" | "block quotation" | "blockquote" => dress.quote = true,
                "preformatted text" | "html preformatted" | "source code" | "code" | "code block" | "listing" => dress.kind = Kind::Code,
                "horizontal line" => dress.kind = Kind::Rule,
                "table heading" => dress.head = true,
                _ => if let Some(level) = level { dress.kind = Kind::Heading(level.min(6)); } else { known = false; },
            }
        }
        dress.apart = after == Some(true);
        dress.ends &= dress.kind == Kind::Code;
        dress
    }

    /// How words with this style look, with what those it is made from say.
    pub fn look(&self, name: &str) -> Says {
        let mut all: Vec<Says> = Vec::new();
        for (name, style, named) in self.chain(Family::Text, name) {
            if !named { all.push(style.says); continue; }
            match meant(name).as_str() {
                // A link looks as links do.
                "internet link" | "visited internet link" | "hyperlink" => break,
                "source text" | "teletype" | "verbatim char" | "html code" | "html typewriter" | "code" => { all.push(Says { on: CODE, ..Says::default() }); break; }
                _ => all.push(style.says),
            }
        }
        all.into_iter().rev().fold(Says::default(), Says::with)
    }

    /// Whether a page begins with a table of this style.
    pub fn page(&self, name: &str) -> bool { self.get(Family::Table, name).is_some_and(|(style, _)| value(&style.parts.block, "fo:break-before") == Some("page") || value(&style.parts.own, "style:master-page-name").is_some_and(|name| !name.is_empty())) }

    /// Whether a style of the document alone gives what a document here has no place for: a font, a size, an indent.
    pub fn more(&self, family: Family, name: &str) -> bool {
        self.auto.get(&(family, String::from(name))).is_some_and(|style| style.parts.words.iter().any(|(name, _)| matches!(name.as_str(), "fo:font-size" | "style:font-name" | "fo:font-family" | "fo:letter-spacing" | "fo:text-transform" | "fo:font-variant"))
            || style.parts.block.iter().any(|(name, _)| matches!(name.as_str(), "fo:margin-left" | "fo:margin-right" | "fo:text-indent" | "fo:line-height" | "fo:border" | "fo:background-color")))
    }
}

/// A style's parts, from its first tag on; the reader goes behind it.
fn parts(reader: &mut Reader, xml: &str, tag: &Tag) -> Parts {
    let mut parts = Parts { own: attributes(tag), ..Parts::default() };
    if tag.empty { return parts; }
    // Where a properties element's contents begin, or another one itself, and how deep one is.
    let (mut from, mut depth) = (0, 0);
    while let Some(event) = reader.next() {
        let properties = |name: &[u8]| matches!(local(name), b"paragraph-properties" | b"table-properties" | b"text-properties");
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    from = reader.start;
                    match local(tag.name) { b"paragraph-properties" | b"table-properties" => parts.block = attributes(&tag), b"text-properties" => parts.words = attributes(&tag), _ => {} }
                    if properties(tag.name) { from = reader.at(); } else if tag.empty { parts.rest.push_str(&xml[from..reader.at()]); }
                }
                depth += usize::from(!tag.empty);
            }
            Event::End(name) => {
                if depth == 0 { break; }
                depth -= 1;
                if depth > 0 { continue; }
                match local(name) { b"paragraph-properties" | b"table-properties" => parts.inside = xml[from..reader.start].into(), b"text-properties" => parts.within = xml[from..reader.start].into(), _ => parts.rest.push_str(&xml[from..reader.at()]) }
            }
            _ => {}
        }
    }
    parts
}
