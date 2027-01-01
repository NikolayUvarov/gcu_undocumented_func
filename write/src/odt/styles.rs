//! The styles of an OpenDocument text: what each gives a paragraph or words, and how the file has it, so that a style can be
//! written anew with one thing changed.
use super::looks::{self, ground, restyled};
use crate::doc::*;
use crate::office::looks::{letters, Book, Names, One, Own, Puts};
use crate::office::own::{Counted, Stood};
use crate::office::xml::{attributes, escaped, value, Attributes};
use crate::office::{colour, mono, Says};
use crate::stops::Stop;
use crate::walls::Walls;
use crate::styles::{Font, BODY, CAPTION, CODE as CODES, HEADING, QUOTE, TITLE};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family { Paragraph, Text, Table, Column, Row, Cell, /** Of what is drawn: a frame. */ Frame }

/// A style as the file has it: its own attributes, those of its paragraphs (or its table) with what stands in them, those of
/// its words, and everything else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts { pub own: Attributes, pub block: Attributes, pub inside: String, pub words: Attributes, pub within: String, pub rest: String }

/// What says which kind of pages begins with a paragraph or a table.
pub const MASTER: &str = "style:master-page-name";
/// What says that a paragraph leaves no room beside others of its style.
pub const CLOSE: &str = "style:contextual-spacing";

/// The style's name of a paragraph's face; what a heading says of its number stands behind that.
pub fn bare(face: &str) -> &str { face.split_once(' ').map_or(face, |(name, _)| name) }
/// What a heading may say of its number: whether it has one, and where those begin anew.
pub const NUMBERS: [&str; 3] = ["is-list-header", "restart-numbering", "start-value"];

/// What a paragraph is by its style. Of a style with a name only what it is for is said: how it looks is its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dress { pub kind: Kind, pub quote: bool, /** The head of a table's column. */ pub head: bool, pub align: Align, pub page: bool, /** The last line of a program's text. */ pub ends: bool, /** Room is left after it, or before it. */ pub apart: bool, pub says: Says }

/// Which paragraphs with a style have the numbers of headings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counts { None, /** Those that are headings. */ Headings, All }
/// What a style says of the list its paragraphs are of.
pub const LISTED: &str = "style:list-style-name";
/// The one of headings.
const OUTLINE: &str = "Outline";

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
    /// What is said of each font: its own name and those of others like it, their family, and whether all its letters are of one width.
    fonts: BTreeMap<String, (String, String, bool)>,
    /// What is so in all paragraphs.
    ground: Option<Own>,
    stops: Option<Vec<Stop>>,
    /// How the headings are counted, level by level.
    pub outline: Vec<super::ranks::Sign>,
    /// The style that has the numbers of a level without saying so: the first one with a name that is for it.
    first: BTreeMap<usize, String>,
    /// Those that have been given the numbers of headings, and had none in the file.
    pub lifted: BTreeSet<String>,
    /// The stops of tabs are counted from the edge of the text, and not from where a paragraph's lines begin.
    pub edge: bool,
    /// The lines around paragraphs stand outside of their margins, as Word has them, and not within.
    outside: bool,
}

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

/// The number a length such as `0.5in` begins with.
/// A length in inches.
pub fn inches(text: &str) -> f32 { length(text) / match text.trim().trim_start_matches(|c: char| matches!(c, '0'..='9' | '.' | '-' | '+')) { "cm" => 2.54, "mm" => 25.4, "pt" => 72.0, "pc" => 6.0, "px" => 96.0, _ => 1.0 } }
fn length(text: &str) -> f32 { let text = text.trim(); text[..text.find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+')).unwrap_or(text.len())].parse().unwrap_or(0.0) }

impl Styles {
    /// The styles without names of their own in the text that is held of a file: those of its content, and those of heads and feet.
    pub fn held(&mut self, text: &str) { let parts = super::ends::parts(text); self.read(&text[parts.main], true); self.read(&text[parts.own], true); }
    /// The styles in a document of the package; `auto`: the ones without names of their own.
    pub fn read(&mut self, xml: &str, auto: bool) {
        if !auto { if let Some(at) = xml.find("<text:outline-style") { let mut all = Default::default(); super::ranks::signs(&xml[at..], &mut all); self.outline = all.remove("").unwrap_or_default(); } }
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
                        self.fonts.insert(name.clone(), (family.clone(), owned(&tag, "font-family-generic"), said(&tag, "font-pitch") == Some("fixed")));
                        if said(&tag, "font-pitch") == Some("fixed") || said(&tag, "font-family-generic") == Some("modern") || mono(&name) || mono(&family) { self.fixed.insert(name); }
                    }
                    b"body" | b"master-styles" => return,
                    b"default-style" if region == Some(false) => { let parts = parts(&mut reader, xml, &tag); if value(&parts.own, "style:family") == Some("paragraph") { (self.ground, self.stops) = (Some(looks::own(&parts)), looks::stops(&parts)); } }
                    b"style" if region.is_some() => {
                        let parts = parts(&mut reader, xml, &tag);
                        let family = match value(&parts.own, "style:family") { Some("paragraph") => Family::Paragraph, Some("text") => Family::Text, Some("table") => Family::Table, Some("table-column") => Family::Column, Some("table-row") => Family::Row, Some("table-cell") => Family::Cell, Some("graphic") => Family::Frame, _ => continue };
                        let Some(name) = value(&parts.own, "style:name").map(String::from) else { continue };
                        if let Some(level) = level(&parts).filter(|_| !auto && family == Family::Paragraph && value(&parts.own, LISTED).is_none_or(|list| list == OUTLINE)) { self.first.entry(level).or_insert_with(|| name.clone()); }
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

    /// Styles with names for those the file has not; `puts`: what is to be said in them.
    pub fn offer(&mut self, xml: &str, puts: &Puts) {
        let mut reader = Reader::new(xml.as_bytes());
        while let Some(event) = reader.next() {
            let (Event::Start(tag), from) = (event, reader.start) else { continue };
            if local(tag.name) != b"style" { continue; }
            let parts = parts(&mut reader, xml, &tag);
            let family = match value(&parts.own, "style:family") { Some("paragraph") => Family::Paragraph, Some("text") => Family::Text, Some("graphic") => Family::Frame, _ => continue };
            let key = (family, String::from(value(&parts.own, "style:name").unwrap_or("")));
            if !self.named.contains_key(&key) { let style = Style { says: self.says(&parts), parts }; let raw = &xml[from..reader.at()]; let raw = if puts.contains_key(&key.1) { restyled(raw, puts) } else { raw.into() }; self.spare.insert(key, (style, raw)); }
        }
    }
    pub fn offered(&self, family: Family, name: &str) -> Option<String> { self.spare.get(&(family, String::from(name))).map(|(_, raw)| raw.clone()) }
    /// A style the file is to have, with those it is made from, if it has them not.
    pub fn needs(&self, family: Family, name: &str, needed: &mut BTreeSet<(Family, String)>) {
        let mut next = String::from(name);
        while !self.named(family, &next) {
            let key = (family, next);
            let Some((style, _)) = self.spare.get(&key) else { return };
            if !needed.insert(key) { return; }
            match value(&style.parts.own, "style:parent-style-name") { Some(parent) => next = parent.into(), None => return }
        }
    }

    /// With what the package's settings say of them all.
    pub fn set(mut self, settings: &str) -> Styles {
        let mut reader = Reader::new(settings.as_bytes());
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            if local(tag.name) != b"config-item" { continue; }
            let is = settings[reader.at()..].trim_start();
            match said(&tag, "name") { Some("TabsRelativeToIndent") => self.edge = is.starts_with("false"), Some("InvertBorderSpacing") => self.outside = is.starts_with("true"), _ => {} }
        }
        self
    }
    /// What a style that is so says of words, alone and with what it is made from.
    pub fn own(&self, parts: &Parts) -> Says { self.says(parts) }
    pub fn said(&self, parts: &Parts) -> Says { value(&parts.own, "style:parent-style-name").map_or(Says::default(), |name| self.look(name)).with(self.says(parts)) }

    /// Which letters are nearest to those of a font.
    fn font(&self, said: &Attributes) -> Option<Font> {
        let (name, family) = (value(said, "style:font-name"), value(said, "fo:font-family"));
        name.or(family)?;
        let name = name.unwrap_or("");
        Some(match self.fonts.get(name) { Some((family, generic, fixed)) => letters(&format!("{name} {family}"), generic, *fixed), None => letters(&format!("{name} {}", family.unwrap_or("")), value(said, "style:font-family-generic").unwrap_or(""), value(said, "style:font-pitch") == Some("fixed")) })
    }
    /// A font as any part of the file can name it: by its family. `sort`: of these letters, else it is that of a new file.
    pub fn typeface(&self, typeface: &str, sort: Font) -> Attributes {
        let mut said = super::writing::told(typeface);
        if let Some((family, generic, fixed)) = value(&said, "style:font-name").and_then(|name| self.fonts.get(name)) {
            said = [("fo:font-family", family.as_str()), ("style:font-family-generic", generic), ("style:font-pitch", if *fixed { "fixed" } else { "variable" })].iter().filter(|(_, said)| !said.is_empty()).map(|(name, said)| (String::from(*name), escaped(said))).collect();
        }
        if value(&said, "style:font-name").is_none() && self.font(&said) == Some(sort) { said } else { super::writing::told(looks::LETTERS[sort as usize]) }
    }

    // What a style itself says of words.
    fn says(&self, parts: &Parts) -> Says {
        let (mut says, words) = (Says::default(), &parts.words);
        if let Some(font) = self.font(words) { says.lettered(font); }
        if let Some(size) = value(words, "fo:font-size").and_then(looks::size) { says.sized(size); }
        let mut mark = |mark: Marks, on: bool| if on { says.on |= mark } else { says.off |= mark };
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
        // Two names for one thing: all capitals, and small ones.
        let (all, small) = (value(words, "fo:text-transform").map(|way| way == "uppercase"), value(words, "fo:font-variant").map(|way| way == "small-caps"));
        if let Some(on) = all.or(small.filter(|on| *on).map(|_| false)) { mark(CAPITALS, on); }
        if let Some(on) = small.map(|on| on && all != Some(true)).or(all.filter(|on| *on).map(|_| false)) { mark(SMALL, on); }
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

    /// The style with a name that a paragraph's is, or is made from, and the kind that makes it.
    pub fn of(&self, name: &str) -> (String, Option<usize>) {
        let Some((name, ..)) = self.chain(Family::Paragraph, name).find(|(.., named)| *named) else { return (String::new(), None) };
        (name.into(), self.sort(name))
    }
    fn sort(&self, name: &str) -> Option<usize> { let Dress { kind, quote, .. } = self.dress(name); match kind { Kind::Body => Some(if quote { QUOTE } else { BODY }), Kind::Title => Some(TITLE), Kind::Caption => Some(CAPTION), Kind::Heading(level) => Some(HEADING + usize::from(level) - 1), Kind::Code => Some(CODES), _ => None } }
    // With the sort of its font.
    fn known(&self, mut own: Own) -> Own { own.says.font = own.typeface.as_ref().and_then(|typeface| self.font(&super::writing::told(typeface))); own }
    /// What a paragraph with this style is in the file; `face`: with what it says of its number behind that.
    pub fn stood(&self, face: &str) -> Stood {
        let mut stood = self.stands(&self.parts(Family::Paragraph, bare(face)));
        // The first line of one that shows no number is as the others.
        if face.contains(" text:is-list-header=\"true\"") && self.leveling(&stood.name).is_some() && stood.own.says.first.unwrap_or(self.begins(&stood.name, true)[1]) != 0 { stood.own.says.first = Some(0); }
        stood
    }
    /// The level of headings, from 0, whose numbers paragraphs of a style have, if it or one it is made from is of one.
    pub fn rank(&self, name: &str) -> Option<usize> {
        for (name, style, _) in self.chain(Family::Paragraph, name).filter(|(.., named)| *named) {
            let level = leveled(name, style);
            if level.is_some() || value(&style.parts.own, LISTED).is_some() { return level; }
        }
        None
    }
    // The list a style with a name is of itself.
    fn listing<'a>(&'a self, name: &str, style: &'a Style) -> Option<&'a str> { value(&style.parts.own, LISTED).or_else(|| level(&style.parts).filter(|level| self.first.get(level).is_none_or(|first| first == name)).map(|_| OUTLINE)) }
    /// Whether paragraphs of a style have the numbers of headings, as LibreOffice has it: what the style behind one with a name is
    /// of keeps those from it, and what a style of the document alone says does so too.
    pub fn counts(&self, name: &str) -> Counts {
        let mut named = self.chain(Family::Paragraph, name);
        let mut first = None;
        for (name, style, is) in named.by_ref() {
            if !is { if value(&style.parts.own, LISTED).is_some() { return Counts::None; } continue; }
            first = Some(self.listing(name, style));
            break;
        }
        match first { Some(Some(OUTLINE)) => Counts::All, Some(Some(_)) => Counts::None, _ => if named.any(|(name, style, _)| self.listing(name, style).is_some()) { Counts::None } else { Counts::Headings } }
    }
    // Where the level of a style with a name has the lines of its paragraphs, if they have numbers.
    fn leveling(&self, name: &str) -> Option<(Counts, &super::ranks::Sign)> { let counts = self.counts(name); if counts == Counts::None { return None; } Some((counts, self.outline.get(self.rank(name)?)?)) }
    // Where a style with a name has its lines and the first of them, with what its level of headings says of that or without: that
    // stands before what is behind the style, and before what the style says if only headings have the numbers.
    fn begins(&self, name: &str, listed: bool) -> [i16; 2] {
        let (mut own, mut behind, mut nth) = ([None; 2], [None; 2], 0);
        for (_, style, _) in self.chain(Family::Paragraph, name) {
            let says = looks::own(&style.parts).says;
            let of = if nth == 0 { &mut own } else { &mut behind };
            *of = [of[0].or(says.left), of[1].or(says.first)];
            nth += 1;
        }
        core::array::from_fn(|at| match self.leveling(name).filter(|_| listed) {
            Some((Counts::All, by)) if by.aligned => own[at].unwrap_or(by.begins[at]),
            Some((_, by)) if by.aligned => by.begins[at],
            Some((_, by)) => own[at].unwrap_or(behind[at].unwrap_or_default().saturating_add(by.begins[at])),
            None => own[at].or(behind[at]).unwrap_or_default(),
        })
    }
    pub fn counted(&self) -> Counted { if self.edge { Counted::Text(0) } else { Counted::Lines } }
    /// The same of a style of the document alone, by its parts.
    pub fn stands(&self, parts: &Parts) -> Stood {
        let parent = value(&parts.own, "style:parent-style-name").unwrap_or("");
        let close = value(&parts.block, CLOSE).or_else(|| self.chain(Family::Paragraph, parent).find_map(|(_, style, _)| value(&style.parts.block, CLOSE)));
        let stops = looks::stops(parts).or_else(|| self.chain(Family::Paragraph, parent).find_map(|(_, style, _)| looks::stops(&style.parts))).or_else(|| self.stops.clone()).unwrap_or_default();
        let mut own = self.known(looks::own(parts));
        // Without the number of its level it has nothing of that.
        if value(&parts.own, LISTED).is_some() && self.leveling(parent).is_some() {
            let (is, shown) = (self.begins(parent, false), self.begins(parent, true));
            (own.says.left, own.says.first) = (own.says.left.or(Some(is[0]).filter(|is| *is != shown[0])), own.says.first.or(Some(is[1]).filter(|is| *is != shown[1])));
        }
        let walls = self.around(parts);
        // The words of one with lines at its sides stand farther in than it says.
        for (side, more) in self.aside(parts).into_iter().enumerate().filter(|(_, more)| *more != 0) {
            let says = if side == 0 { &mut own.says.left } else { &mut own.says.right };
            let usual = if side == 0 { self.begins(parent, true)[0] } else { self.chain(Family::Paragraph, parent).find_map(|(_, style, _)| looks::own(&style.parts).says.right).unwrap_or(0) };
            *says = Some(says.unwrap_or(usual).saturating_add(more)).filter(|is| *is != usual);
        }
        Stood { counted: self.counted(), name: self.of(parent).0, own, close: close == Some("true"), stops, walls }
    }
    /// The first of these properties that a style of the document alone says, by its parts, or one it is made from.
    pub fn told(&self, parts: &Parts, names: &[&str]) -> Option<String> { names.iter().find_map(|name| value(&parts.block, name)).map(String::from).or_else(|| self.first(Family::Paragraph, value(&parts.own, "style:parent-style-name")?, names).map(|(_, said)| said)) }
    /// How much farther in the words of such a paragraph begin and end than it says.
    pub fn aside(&self, parts: &Parts) -> [i16; 2] { if self.outside { [0; 2] } else { super::cells::aside(&self.around(parts)) } }
    /// The lines around paragraphs of such a style, and what is behind them.
    pub fn around(&self, parts: &Parts) -> Walls { super::cells::around(&|names| self.told(parts, names)) }
    /// What is said of words by the styles they stand in, and by the paragraph's.
    pub fn words(&self, paragraph: &str, names: &str) -> Says { names.split(' ').filter(|name| !name.is_empty()).fold(self.dress(paragraph).says, |says, name| says.with(self.look(name))) }
    /// How they make the kinds of paragraphs look.
    pub fn book(&self) -> Book {
        let known = |own: Own| self.known(own);
        // What a level of headings says of its lines is said by its style, if that says nothing of them.
        let own = |name: &str, style: &Style| {
            let mut own = known(looks::own(&style.parts));
            if self.chain(Family::Paragraph, name).any(|(name, ..)| self.leveling(name).is_some()) { let [left, first] = self.begins(name, true); (own.says.left, own.says.first) = (Some(left), Some(first)); }
            own
        };
        let all = self.spare.iter().map(|(key, (style, _))| (key, style)).chain(&self.named).filter(|((family, _), _)| *family == Family::Paragraph);
        let all = all.map(|((_, name), style)| (name.clone(), One { base: value(&style.parts.own, "style:parent-style-name").unwrap_or("").into(), own: own(name, style), sort: self.sort(name) })).collect();
        let base = known(ground());
        let said = self.ground.clone().map(known).unwrap_or_default();
        Book { all, ground: Own { says: said.says.over(base.says), part: None, typeface: said.typeface.or(base.typeface) }, letters: looks::LETTERS, lines: true }
    }

    /// What a paragraph with this style is.
    pub fn dress(&self, name: &str) -> Dress {
        let (mut dress, mut known, mut rooms, mut close) = (Dress::default(), false, [None; 2], None);
        for (name, style, named) in self.chain(Family::Paragraph, name) {
            let parts = &style.parts;
            for (room, side) in rooms.iter_mut().zip(["fo:margin-bottom", "fo:margin-top"]) { if room.is_none() { *room = value(&parts.block, side).or(value(&parts.block, "fo:margin")).filter(|room| !room.contains('%')).map(|room| inches(room) * 1440.0 >= 0.5); } }
            close = close.or(value(&parts.block, CLOSE));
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
                "caption" => dress.kind = Kind::Caption,
                "quotations" | "quote" | "intense quote" | "block text" | "block quotation" | "blockquote" => dress.quote = true,
                "preformatted text" | "html preformatted" | "source code" | "code" | "code block" | "listing" => dress.kind = Kind::Code,
                "horizontal line" => dress.kind = Kind::Rule,
                "table heading" => dress.head = true,
                // The title of a list of contents looks like a heading, and is none.
                "contents heading" | "index heading" => {}
                _ => if let Some(level) = level { dress.kind = Kind::Heading(level.min(6)); } else { known = false; },
            }
        }
        if let Some(ground) = &self.ground { for (room, said) in rooms.iter_mut().zip([ground.says.below, ground.says.above]) { *room = room.or(said.map(|room| room > 0)); } }
        dress.apart = rooms.contains(&Some(true)) && close != Some("true");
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

    /// The first of these properties that a style says, or one it is made from, and what it says.
    pub fn first(&self, family: Family, name: &str, names: &[&str]) -> Option<(String, String)> {
        self.chain(family, name).find_map(|(_, style, _)| names.iter().find_map(|name| Some(((*name).into(), String::from(value(&style.parts.block, name)?)))))
    }
    /// The part of the text's width that a table of this style is, if that is how its width is told.
    pub fn parted(&self, name: &str) -> Option<String> {
        self.chain(Family::Table, name).find(|(_, style, _)| value(&style.parts.block, "style:width").is_some() || value(&style.parts.block, "style:rel-width").is_some()).and_then(|(_, style, _)| value(&style.parts.block, "style:rel-width").map(String::from))
    }

    /// The kind of pages that something of a style begins one of.
    pub fn master<'a>(&'a self, family: Family, name: &'a str) -> Option<&'a str> { self.chain(family, name).find_map(|(_, style, _)| value(&style.parts.own, MASTER)).filter(|name| !name.is_empty()) }
    /// The same of a style that is being made.
    pub fn mastered<'a>(&'a self, family: Family, parts: &'a Parts) -> Option<&'a str> { match value(&parts.own, MASTER) { Some(own) => Some(own).filter(|own| !own.is_empty()), None => self.master(family, value(&parts.own, "style:parent-style-name")?) } }

    /// Whether a page begins with a table of this style.
    pub fn page(&self, name: &str) -> bool { self.get(Family::Table, name).is_some_and(|(style, _)| value(&style.parts.block, "fo:break-before") == Some("page") || value(&style.parts.own, "style:master-page-name").is_some_and(|name| !name.is_empty())) }

    /// Whether a style of the document alone gives what a document here has no place for: letters apart and the like.
    pub fn more(&self, family: Family, name: &str) -> bool {
        self.auto.get(&(family, String::from(name))).is_some_and(|style| style.parts.words.iter().any(|(name, value)| name == "fo:letter-spacing" || name == "fo:text-transform" && matches!(value.as_str(), "lowercase" | "capitalize")))
    }
}

// The level of headings that a style says it is for.
fn level(parts: &Parts) -> Option<usize> { value(&parts.own, "style:default-outline-level").and_then(|level| level.parse::<usize>().ok()).filter(|level| (1..=32).contains(level)).map(|level| level - 1) }
// The level of headings that a style is for.
fn leveled(name: &str, style: &Style) -> Option<usize> { match value(&style.parts.own, "style:default-outline-level") { Some(level) => level.parse().ok(), None => meant(name).strip_prefix("heading ").and_then(|level| level.parse::<usize>().ok()) }.filter(|level| (1..=32).contains(level)).map(|level| level - 1) }

/// The style of each kind, as LibreOffice names them.
pub fn standard() -> Names { core::array::from_fn(|sort| match sort { BODY => "Text_20_body".into(), TITLE => "Title".into(), CAPTION => "Caption".into(), QUOTE => "Quotations".into(), CODES => "Preformatted_20_Text".into(), sort => format!("Heading_20_{}", sort + 1 - HEADING) }) }

/// A style's parts, from its first tag on; the reader goes behind it.
pub fn parts(reader: &mut Reader, xml: &str, tag: &Tag) -> Parts {
    let mut parts = Parts { own: attributes(tag), ..Parts::default() };
    if tag.empty { return parts; }
    // Of a frame what is said of its words stays in its place.
    let frame = said(tag, "family") == Some("graphic");
    // Where a properties element's contents begin, or another one itself, and how deep one is.
    let (mut from, mut depth) = (0, 0);
    while let Some(event) = reader.next() {
        let block = |name: &[u8]| if frame { local(name) == b"graphic-properties" } else { matches!(local(name), b"paragraph-properties" | b"table-properties" | b"table-column-properties" | b"table-row-properties" | b"table-cell-properties") };
        let words = |name: &[u8]| !frame && local(name) == b"text-properties";
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    from = reader.start;
                    if block(tag.name) { parts.block = attributes(&tag); } else if words(tag.name) { parts.words = attributes(&tag); }
                    if block(tag.name) || words(tag.name) { from = reader.at(); } else if tag.empty { parts.rest.push_str(&xml[from..reader.at()]); }
                }
                depth += usize::from(!tag.empty);
            }
            Event::End(name) => {
                if depth == 0 { break; }
                depth -= 1;
                if depth > 0 { continue; }
                if block(name) { parts.inside = xml[from..reader.start].into(); } else if words(name) { parts.within = xml[from..reader.start].into(); } else { parts.rest.push_str(&xml[from..reader.at()]); }
            }
            _ => {}
        }
    }
    parts
}
