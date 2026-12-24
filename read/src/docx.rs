//! A DOCX file (Office Open XML, ECMA-376) as a book (266-APP-0279): the archive's document, its styles, the numbers of its
//! lists, its notes and pictures, made into a document of XHTML that `documents` shows. Fields show what they gave last;
//! macros, objects and controls are counted and never run, and nothing outside the file is looked for (MC-11.5). No
//! system calls: tested on the host by tests/read_host.rs.
use crate::archive::Files;
use crate::book::Align;
use crate::documents::{utf8, Documents};
use crate::flow::{add, About};
use crate::making::{target, Font, Kind, Left, Making, Run, Shape, MOST};
use crate::numbers::{Form, Level, List, Numbers, Scheme, LEVELS};
use crate::xhtml::string;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::html;
use mind::xml::{local, Event, Reader, Tag};

/// Styles, links, lists and notes of a document, at most.
const STYLES: usize = 8192;
const LINKS: usize = 65536;
const LISTS: usize = 8192;
const NOTES: usize = 20_000;
/// Styles one after another that one is based on.
const BASED: usize = 32;
/// A cell with a longer text, or more paragraphs, is shown as paragraphs.
const CELL: usize = 600;
const CELL_LINES: usize = 6;
/// Tables within one another whose rows are looked through for that.
const TABLES: usize = 3;
/// The largest part but for the document, and the words taken of a chart.
const PART: usize = 8 << 20;
const WORDS: usize = 300;

/// Whether an archive is a file of an office program.
pub fn is(files: &Files) -> bool { files.find("[Content_Types].xml").is_some() }

/// Whether an element is one of the text's, of a formula's, or of another kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Name<'a> { Text(&'a [u8]), Formula(&'a [u8]), Other(&'a [u8]) }

/// The prefixes that a part gives to the names of the text's elements and of the formulas'.
struct Names { text: Vec<u8>, formula: Vec<u8> }

impl Names {
    fn of(bytes: &[u8]) -> Self {
        let mut names = Self { text: b"w".to_vec(), formula: b"m".to_vec() };
        let mut reader = Reader::new(bytes);
        let Some(Event::Start(tag)) = core::iter::from_fn(|| reader.next()).find(|event| matches!(event, Event::Start(_))) else { return names };
        for (name, value) in tag.attributes() {
            let prefix = if name == b"xmlns" { &b""[..] } else { let Some(prefix) = name.strip_prefix(b"xmlns:") else { continue }; prefix };
            if value.ends_with(b"/wordprocessingml/2006/main") || value.ends_with(b"/wordprocessingml/main") { names.text = prefix.to_vec(); }
            if value.ends_with(b"/officeDocument/2006/math") || value.ends_with(b"/officeDocument/math") { names.formula = prefix.to_vec(); }
        }
        names
    }
    fn name<'a>(&self, name: &'a [u8]) -> Name<'a> {
        let own = local(name);
        let prefix = &name[..(name.len() - own.len()).saturating_sub(1)];
        if prefix == self.text { Name::Text(own) } else if prefix == self.formula { Name::Formula(own) } else { Name::Other(own) }
    }
}

/// What a part of the archive is linked to.
struct Relation { id: String, kind: String, /** A path in the archive, or an address outside. */ to: String, outside: bool }

// In the order of their names.
fn relations(files: &Files, part: &str) -> Vec<Relation> {
    let (folder, name) = part.rsplit_once('/').map_or(("", part), |(folder, name)| (folder, name));
    let slash = if folder.is_empty() { "" } else { "/" };
    let Some(bytes) = whole(files, &format!("{}{}_rels/{}.rels", folder, slash, name)) else { return Vec::new() };
    let mut reader = Reader::new(&bytes);
    let mut all: Vec<Relation> = core::iter::from_fn(|| reader.next()).filter_map(|event| match event {
        Event::Start(tag) if local(tag.name) == b"Relationship" => {
            let outside = tag.attribute("TargetMode").is_some_and(|mode| mode.eq_ignore_ascii_case(b"External"));
            let to = html::decode_entities(&String::from_utf8_lossy(tag.attribute("Target")?));
            let to = if outside { to } else {
                let mut parts: Vec<&str> = if to.starts_with('/') { Vec::new() } else { folder.split('/').collect() };
                for part in to.split('/') { match part { "" | "." => {} ".." => { parts.pop(); } part => parts.push(part) } }
                String::from(parts.join("/").trim_start_matches('/'))
            };
            Some(Relation { id: string(tag.attribute("Id")?), kind: String::from(string(tag.attribute("Type")?).rsplit('/').next().unwrap_or("")), to, outside })
        }
        _ => None,
    }).take(LINKS).collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

fn whole(files: &Files, path: &str) -> Option<Vec<u8>> { files.find(path).filter(|entry| entry.size as usize <= PART).map(|entry| utf8(files.read(entry, PART).0)) }

/// What a style or a run says of characters; what it does not say is as it was.
#[derive(Clone, Copy, Debug, Default)]
struct Says { bold: Option<bool>, slanted: Option<bool>, struck: Option<bool>, hidden: Option<bool>, paged: Option<bool>, capitals: Option<bool>, raised: Option<i8>, font: Option<Font> }

// A property is on unless it says that it is not.
fn is_on(tag: &Tag) -> bool { !matches!(tag.attribute("val"), Some(b"0" | b"false" | b"off" | b"none")) }
fn value<'a>(tag: &Tag<'a>) -> &'a [u8] { tag.attribute("val").unwrap_or(b"") }
fn digits(bytes: &[u8]) -> Option<i64> { core::str::from_utf8(bytes).ok()?.trim().parse().ok() }
fn number(tag: &Tag) -> Option<u32> { digits(value(tag)).and_then(|number| u32::try_from(number).ok()) }

impl Says {
    fn read(&mut self, name: &[u8], tag: &Tag) {
        match name {
            b"b" => self.bold = Some(is_on(tag)),
            b"i" => self.slanted = Some(is_on(tag)),
            b"strike" | b"dstrike" => self.struck = Some(is_on(tag)),
            b"vanish" => self.hidden = Some(is_on(tag)),
            b"webHidden" => self.paged = Some(is_on(tag)),
            b"caps" => self.capitals = Some(is_on(tag)),
            b"vertAlign" => self.raised = Some(match value(tag) { b"superscript" => 1, b"subscript" => -1, _ => 0 }),
            b"rFonts" => if let Some(name) = tag.attribute("ascii").or_else(|| tag.attribute("hAnsi")) { self.font = Some(Font::named(&string(name))); } else if tag.attribute("asciiTheme").is_some() { self.font = Some(Font::Text); },
            _ => {}
        }
    }
    fn or(self, other: Self) -> Self {
        Self { bold: self.bold.or(other.bold), slanted: self.slanted.or(other.slanted), struck: self.struck.or(other.struck), hidden: self.hidden.or(other.hidden), paged: self.paged.or(other.paged), capitals: self.capitals.or(other.capitals), raised: self.raised.or(other.raised), font: self.font.or(other.font) }
    }
    // As a run is shown whose own words these are, in a paragraph's style and one of characters: what both styles turn on
    // is off.
    fn run(self, character: Self, paragraph: Self, all: Self) -> Run {
        let turned = |own: Option<bool>, one: Option<bool>, other: Option<bool>, all: Option<bool>| own.unwrap_or(all == Some(true) || (one == Some(true)) != (other == Some(true)));
        let or = self.or(character).or(paragraph).or(all);
        Run {
            bold: turned(self.bold, character.bold, paragraph.bold, all.bold), slanted: turned(self.slanted, character.slanted, paragraph.slanted, all.slanted), struck: turned(self.struck, character.struck, paragraph.struck, all.struck),
            hidden: turned(self.hidden, character.hidden, paragraph.hidden, all.hidden), capitals: turned(self.capitals, character.capitals, paragraph.capitals, all.capitals),
            paged: or.paged == Some(true), raised: or.raised.unwrap_or(0), font: or.font.unwrap_or_default(),
        }
    }
}

/// What a style or a paragraph says of paragraphs.
#[derive(Clone, Copy, Debug, Default)]
struct Set { level: Option<u8>, align: Option<Align>, list: Option<u32>, depth: Option<usize>, page: Option<bool> }

impl Set {
    fn read(&mut self, name: &[u8], tag: &Tag) {
        match name {
            b"outlineLvl" => self.level = Some(number(tag).unwrap_or(9).min(9) as u8),
            b"jc" => self.align = Some(match value(tag) { b"center" => Align::Middle, b"right" | b"end" => Align::Right, _ => Align::Own }),
            b"numId" => self.list = number(tag),
            b"ilvl" => self.depth = number(tag).map(|depth| depth as usize),
            b"pageBreakBefore" => self.page = Some(is_on(tag)),
            _ => {}
        }
    }
    fn or(self, other: Self) -> Self { Self { level: self.level.or(other.level), align: self.align.or(other.align), list: self.list.or(other.list), depth: self.depth.or(other.depth), page: self.page.or(other.page) } }
}

#[derive(Clone, Debug, Default)]
struct Style { id: String, name: String, based: String, says: Says, set: Set, kind: Kind }

/// The styles of a document in the order of their names, what is said of all characters, and the style of a paragraph
/// that has none.
#[derive(Default)]
struct Styles { all: Vec<Style>, says: Says, usual: Option<usize> }

impl Styles {
    fn read(bytes: &[u8]) -> Self {
        let names = Names::of(bytes);
        let mut styles = Self::default();
        let (mut reader, mut defaults, mut style, mut usual) = (Reader::new(bytes), false, None::<Style>, String::new());
        while let Some(event) = reader.next() {
            match event {
                Event::Start(tag) => {
                    let Name::Text(name) = names.name(tag.name) else { continue };
                    match name {
                        b"rPrDefault" => defaults = !tag.empty,
                        // Of a style for tables, only what is said before its parts is read, and nothing of that is used.
                        b"style" if styles.all.len() < STYLES => {
                            style = Some(Style { id: tag.attribute("styleId").map(string).unwrap_or_default(), ..Style::default() });
                            if tag.attribute("default").is_some_and(|value| matches!(value, b"1" | b"true" | b"on")) && tag.attribute("type").is_none_or(|kind| kind == b"paragraph") { usual = style.as_ref().map(|style| style.id.clone()).unwrap_or_default(); }
                        }
                        _ => match &mut style {
                            Some(style) => match name { b"name" => style.name = string(value(&tag)), b"basedOn" => style.based = string(value(&tag)), _ => { style.says.read(name, &tag); style.set.read(name, &tag); } },
                            None => if defaults { styles.says.read(name, &tag); },
                        },
                    }
                }
                Event::End(name) => match names.name(name) { Name::Text(b"rPrDefault") => defaults = false, Name::Text(b"style" | b"tblStylePr") => if let Some(style) = style.take() { styles.all.push(style); }, _ => {} },
                _ => {}
            }
        }
        styles.all.sort_by(|a, b| a.id.cmp(&b.id));
        styles.all.dedup_by(|a, b| a.id == b.id);
        let whole: Vec<Style> = styles.all.iter().map(|style| styles.based(style)).collect();
        styles.all = whole;
        styles.usual = styles.find(&usual);
        styles
    }
    fn find(&self, id: &str) -> Option<usize> { self.all.binary_search_by(|style| style.id.as_str().cmp(id)).ok() }
    // A style with what those it is based on say.
    fn based(&self, style: &Style) -> Style {
        let mut out = style.clone();
        let mut next = style;
        out.kind = kind(&style.name).unwrap_or_default();
        for _ in 0..BASED {
            let Some(base) = self.find(&next.based).map(|at| &self.all[at]) else { break };
            (out.says, out.set) = (out.says.or(base.says), out.set.or(base.set));
            if out.kind == Kind::Text { if let Some(kind @ (Kind::Title(_) | Kind::Quote)) = kind(&base.name) { out.kind = kind; } }
            next = base;
        }
        // A title's level is said by its outline too, whatever its name is, and the last one is none.
        match out.set.level { Some(9) if matches!(out.kind, Kind::Title(_)) => out.kind = Kind::Subtitle, Some(level @ 0..=8) => out.kind = Kind::Title(level), _ => {} }
        out
    }
}

// What the paragraphs of a style are, by its name: these are the same in every language of the program.
fn kind(name: &str) -> Option<Kind> {
    let name = name.to_ascii_lowercase();
    let level = |rest: &str| rest.trim().parse::<u8>().ok().filter(|level| (1..=9).contains(level)).map(|level| level - 1);
    match name.as_str() {
        "title" => Some(Kind::Title(0)), "subtitle" | "toc heading" => Some(Kind::Subtitle), "quote" | "intense quote" | "block text" => Some(Kind::Quote),
        name => name.strip_prefix("heading ").and_then(level).map(Kind::Title).or_else(|| name.strip_prefix("toc ").and_then(level).map(Kind::Contents)),
    }
}

fn numbers(bytes: &[u8]) -> Numbers {
    let names = Names::of(bytes);
    let mut out = Numbers::default();
    let (mut reader, mut level, mut inside) = (Reader::new(bytes), None::<(usize, Level)>, 0);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => {
                let Name::Text(name) = names.name(tag.name) else { continue };
                let of = |name: &str| tag.attribute(name).and_then(digits).and_then(|number| u32::try_from(number).ok());
                match name {
                    b"abstractNum" if out.schemes.len() < LISTS => { inside = 1; out.schemes.push(Scheme::new(of("abstractNumId").unwrap_or(0))); }
                    b"num" if out.lists.len() < LISTS => { inside = 2; out.lists.push(List::new(of("numId").unwrap_or(0))); }
                    b"abstractNumId" => if let Some(list) = out.lists.last_mut() { list.scheme = number(&tag).unwrap_or(0); },
                    b"numStyleLink" => if let Some(scheme) = out.schemes.last_mut() { scheme.link = string(value(&tag)); },
                    b"styleLink" => if let Some(scheme) = out.schemes.last_mut() { scheme.named = string(value(&tag)); },
                    b"lvlOverride" | b"lvl" => { let at = of("ilvl").unwrap_or(0) as usize; if at < LEVELS && !tag.empty { level = Some((at, Level { start: 0, ..Level::default() })); } }
                    b"startOverride" => if let (Some((at, _)), Some(list)) = (&level, out.lists.last_mut()) { list.starts[*at] = number(&tag); },
                    _ => if let Some((_, level)) = &mut level {
                        match name {
                            b"start" => level.start = number(&tag).unwrap_or(0),
                            b"numFmt" => level.form = Form::named(value(&tag)),
                            b"lvlText" => level.text = string(value(&tag)),
                            b"lvlRestart" => level.restart = number(&tag),
                            b"pStyle" => level.style = string(value(&tag)),
                            b"isLgl" => level.legal = is_on(&tag),
                            _ => {}
                        }
                    },
                }
            }
            Event::End(name) => if names.name(name) == Name::Text(b"lvl") {
                let Some((at, level)) = level.take() else { continue };
                match inside { 1 => if let Some(scheme) = out.schemes.last_mut() { scheme.levels[at] = level; }, 2 => if let Some(list) = out.lists.last_mut() { list.levels.push((at, level)); }, _ => {} }
            },
            _ => {}
        }
    }
    out
}

/// The words of an element's text in a part, one after another.
fn words(files: &Files, path: &str, within: &[u8]) -> String {
    let Some(bytes) = whole(files, path) else { return String::new() };
    let (mut reader, mut out, mut depth, mut text) = (Reader::new(&bytes), String::new(), within.is_empty() as usize, false);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) if local(tag.name) == within && !tag.empty => depth += 1,
            // Of a chart, the title before its axes is its own.
            Event::Start(tag) if local(tag.name) == b"plotArea" => break,
            Event::End(name) if local(name) == within => break,
            Event::Start(tag) if local(tag.name) == b"t" => text = !tag.empty,
            Event::End(name) if local(name) == b"t" => text = false,
            Event::End(name) if local(name) == b"p" && depth > 0 && !out.is_empty() && !out.ends_with("; ") => out.push_str("; "),
            Event::Text(part) if text && depth > 0 => add(&mut out, &html::decode_entities(&String::from_utf8_lossy(part))),
            _ => {}
        }
        if out.len() > WORDS { break; }
    }
    String::from(out.trim_end_matches([' ', ';']))
}

/// A part of a formula begun, and where it begins.
struct Part<'a> { name: &'a [u8], from: usize, begin: String, end: String, /** What is between the parts of brackets, or the sign of a sum. */ sign: String, degree: String }

/// A formula as one line.
#[derive(Default)]
struct Formula<'a> { text: String, open: Vec<Part<'a>>, depth: usize, words: bool }

impl<'a> Formula<'a> {
    fn start(&mut self, name: &'a [u8], tag: &Tag) {
        let deep = self.open.len() > 64;
        let last = self.open.last_mut();
        match name {
            b"t" => { self.words = !tag.empty; return; }
            b"chr" => { if let Some(part) = last.filter(|part| part.name == b"naryPr") { part.sign = string(value(tag)); } return; }
            b"begChr" => { if let Some(part) = last.filter(|part| part.name == b"d") { part.begin = string(value(tag)); } return; }
            b"endChr" => { if let Some(part) = last.filter(|part| part.name == b"d") { part.end = string(value(tag)); } return; }
            b"sepChr" => { if let Some(part) = last.filter(|part| part.name == b"d") { part.sign = string(value(tag)); } return; }
            _ => {}
        }
        if tag.empty || !matches!(name, b"num" | b"den" | b"sup" | b"sub" | b"lim" | b"deg" | b"e" | b"d" | b"nary" | b"naryPr" | b"rad" | b"m" | b"mr" | b"eqArr" | b"fName" | b"sSup" | b"sSub" | b"sSubSup") || deep { return; }
        // The parts of brackets, of a row and of a system stand one after another.
        if let Some(outer) = last.filter(|outer| self.text.len() > outer.from) {
            self.text.push_str(match (outer.name, name) { (b"d", b"e") => if outer.sign.is_empty() { "|" } else { &outer.sign }, (b"mr", b"e") => ", ", (b"nary", b"e") => " ", (b"eqArr", b"e") | (b"m", b"mr") => "; ", _ => "" });
        }
        self.open.push(Part { name, from: self.text.len(), begin: String::from("("), end: String::from(")"), sign: String::new(), degree: String::new() });
    }
    fn end(&mut self, name: &[u8]) {
        if name == b"t" { self.words = false; return; }
        let Some(at) = self.open.iter().rposition(|part| part.name == name) else { return };
        let part = self.open.swap_remove(at);
        self.open.truncate(at);
        let own = self.text.split_off(part.from.min(self.text.len()));
        // What is more than a word is in brackets.
        let one = own.chars().all(char::is_alphanumeric) || own.starts_with('(') && own.ends_with(')') && own.matches('(').count() == 1;
        let whole = if one { own.clone() } else { format!("({})", own) };
        let (to, outer) = (&mut self.text, self.open.last_mut());
        let within = outer.as_ref().map_or(&b""[..], |outer| outer.name);
        let mut write = |parts: &[&str]| for part in parts { to.push_str(part); };
        match name {
            b"num" => write(&[&whole]),
            b"den" => write(&["/", &whole]),
            b"sup" if !own.is_empty() => write(&["^", &whole]),
            b"sub" | b"lim" if !own.is_empty() => write(&["_", &whole]),
            b"deg" => if let Some(outer) = outer { outer.degree = own; },
            b"e" if within == b"rad" => match outer.map_or("", |outer| outer.degree.as_str()) { "" => write(&["√", &whole]), degree => write(&["√[", degree, "]", &whole]) },
            b"e" if matches!(within, b"sSup" | b"sSub" | b"sSubSup") => write(&[&whole]),
            b"d" => write(&[&part.begin, &own, &part.end]),
            b"m" => write(&["[", &own, "]"]),
            b"naryPr" => write(&[if part.sign.is_empty() { "∫" } else { &part.sign }]),
            b"fName" => write(&[&own, " "]),
            _ => write(&[&own]),
        }
    }
}

/// What a document is read with.
struct Around<'a> { files: &'a Files<'a>, styles: &'a Styles, relations: Vec<Relation> }

/// A paragraph being read: its style and what it says itself.
#[derive(Clone, Copy, Default)]
struct Read { style: Option<usize>, set: Set, letter: bool, /** Its properties are read, and its shape is known. */ within: bool, shaped: bool, /** A section ends with it. */ last: bool, /** Its end was deleted: the next one goes on in its line. */ joins: bool }

/// A run being read.
#[derive(Clone, Copy, Default)]
struct Own { style: Option<usize>, says: Says, within: bool, links: usize }

/// The document read from its events, one after another.
struct Body<'a, 'b> {
    around: Around<'a>,
    making: &'b mut Making, numbers: &'b mut Numbers,
    bytes: &'b [u8], names: Names,
    paragraph: Read, run: Own,
    /// Paragraphs and runs that have a frame within them.
    outer: Vec<(Read, Own, usize)>,
    /// An element whose contents are passed over, and how many of its name are begun in it.
    passed: Option<(Vec<u8>, usize)>,
    /// Of each choice between ways to show something, whether one was taken.
    choices: Vec<bool>,
    /// The text of an element of words, and whether its spaces at both ends are its own.
    words: Option<(String, bool)>,
    /// All of them are.
    spaces: bool,
    formula: Formula<'b>,
    /// What a picture is of; whether an object has shown one.
    about: String, pictured: bool,
    /// The section that ends begins no page after it.
    goes_on: bool,
    /// The note being read, and those that were.
    note: Option<usize>, notes: Vec<(usize, String)>,
}

impl<'a, 'b> Body<'a, 'b> {
    fn new(around: Around<'a>, making: &'b mut Making, numbers: &'b mut Numbers, bytes: &'b [u8]) -> Self {
        Self { around, making, numbers, bytes, names: Names::of(bytes), paragraph: Read::default(), run: Own::default(), outer: Vec::new(), passed: None, choices: Vec::new(), words: None, spaces: false, formula: Formula::default(), about: String::new(), pictured: false, goes_on: true, note: None, notes: Vec::new() }
    }

    fn related(&self, id: Option<&[u8]>) -> Option<&Relation> { let id = string(id?); self.around.relations.binary_search_by(|one| one.id.cmp(&id)).ok().map(|at| &self.around.relations[at]) }
    fn styled(&self, style: Option<usize>) -> Option<&'a Style> { self.around.styles.all.get(style?) }

    // The links begun past the first `links` end, and with them the run.
    fn end_links(&mut self, links: usize) { while self.making.links() > links { self.making.end_link(); } self.run = Own { links, ..Own::default() }; }

    // What the paragraph is, known when the first of its text comes.
    fn shape(&mut self) {
        if self.paragraph.joins || core::mem::replace(&mut self.paragraph.shaped, true) { return; }
        let read = self.paragraph;
        let style = self.styled(read.style.or(self.around.styles.usual));
        let set = read.set.or(style.map_or(Set::default(), |style| style.set));
        let kind = match (read.set.level, style.map_or(Kind::Text, |style| style.kind)) { _ if read.letter => Kind::Letter, (Some(level @ 0..=8), _) => Kind::Title(level), (Some(_), Kind::Title(_)) => Kind::Text, (_, kind) => kind };
        let mut mark = None;
        if let Some(list) = set.list.filter(|&list| list > 0) {
            let own = style.map_or("", |style| style.id.as_str());
            let depth = set.depth.or_else(|| self.numbers.level_of(list, own)).unwrap_or(0).min(LEVELS - 1);
            mark = self.numbers.next(list, depth).map(|mark| (mark, depth));
        }
        self.making.shaped(Shape { kind, align: set.align.unwrap_or_default(), mark, page: set.page.unwrap_or(false) });
    }
    // How the characters of the run are shown.
    fn manner(&mut self) {
        self.shape();
        let says = |style: Option<&Style>| style.map_or(Says::default(), |style| style.says);
        let run = self.run.says.run(says(self.styled(self.run.style)), says(self.styled(self.paragraph.style.or(self.around.styles.usual))), self.around.styles.says);
        self.making.run = run;
    }

    // Whether a row's cells are shown on one line, as they are when they are several and short; whether they are of a head.
    fn is_row(&self, from: usize) -> (bool, bool) {
        if self.making.tables() > TABLES { return (true, false); }
        let mut reader = Reader::within(self.bytes, from, self.bytes.len());
        let (mut cells, mut length, mut lines, mut text, mut head) = (0, 0, 0, false, false);
        while let Some(event) = reader.next() {
            match event {
                Event::Start(tag) => match self.names.name(tag.name) { Name::Text(b"tc") => { cells += 1; (length, lines) = (0, 0); } Name::Text(b"tbl") => return (false, false), Name::Text(b"tblHeader") => head = is_on(&tag), Name::Text(b"p") => lines += 1, Name::Text(b"t") => text = !tag.empty, _ => {} },
                Event::End(name) => match self.names.name(name) { Name::Text(b"tr") => break, Name::Text(b"t") => text = false, _ => {} },
                Event::Text(part) | Event::Data(part) => if text { length += part.len(); },
            }
            if length > CELL * 2 || lines > CELL_LINES { return (false, false); }
        }
        (cells > 1, head)
    }

    /// Reads all of it; gives how many places are not well formed.
    fn read(&mut self) -> usize {
        let mut reader = Reader::new(self.bytes);
        while let Some(event) = reader.next() {
            if let Some((name, count)) = &mut self.passed {
                match event { Event::Start(tag) if tag.name == name.as_slice() && !tag.empty => *count += 1, Event::End(end) if end == name.as_slice() => { *count -= 1; if *count == 0 { self.passed = None; } } _ => {} }
                continue;
            }
            match event {
                Event::Start(tag) => {
                    if self.start(&tag, reader.at()) { if !tag.empty { self.passed = Some((tag.name.to_vec(), 1)); } }
                    else if tag.empty { self.end(tag.name); }
                }
                Event::End(name) => self.end(name),
                Event::Text(text) => { let text = html::decode_entities(&String::from_utf8_lossy(text)); self.text(&text); }
                Event::Data(text) => { let text = String::from_utf8_lossy(text); self.text(&text); }
            }
            if self.making.is_full() { break; }
        }
        reader.damaged
    }

    fn text(&mut self, text: &str) {
        if self.formula.words { self.formula.text.push_str(text); return; }
        if let Some((words, _)) = &mut self.words { words.push_str(text); }
    }

    // True: what is in the element is passed over.
    fn start(&mut self, tag: &Tag<'b>, at: usize) -> bool {
        let name = match self.names.name(tag.name) {
            Name::Text(name) => name,
            Name::Formula(name) => { if name == b"oMath" { self.formula.depth += !tag.empty as usize; } else if self.formula.depth > 0 { self.formula.start(name, tag); } return false; }
            Name::Other(name) => return self.other(name, tag),
        };
        if self.paragraph.within && !matches!(name, b"pPr") {
            match name {
                // How the mark at the paragraph's end is shown, but for whether it was deleted.
                b"rPr" => self.run.within = !tag.empty,
                b"del" | b"moveFrom" if self.run.within => self.paragraph.joins = true,
                _ if self.run.within => return !tag.empty,
                // What the paragraph was before a change.
                b"pPrChange" => return true,
                b"pStyle" => self.paragraph.style = self.around.styles.find(&string(value(tag))),
                b"framePr" => self.paragraph.letter = tag.attribute("dropCap").is_some_and(|drop| drop != b"none"),
                b"sectPr" => (self.goes_on, self.paragraph.last) = (false, true),
                b"type" => self.goes_on = matches!(value(tag), b"continuous" | b"nextColumn"),
                b"headerReference" | b"footerReference" => {}
                _ => self.paragraph.set.read(name, tag),
            }
            return false;
        }
        if self.run.within {
            match name { b"rStyle" => self.run.style = self.around.styles.find(&string(value(tag))), b"rPrChange" => return true, _ => self.run.says.read(name, tag) }
            return false;
        }
        match name {
            b"document" => self.spaces = tag.attribute("space") == Some(b"preserve"),
            b"p" => { if !self.paragraph.joins || !self.making.is_open() { self.making.begin(Shape::default()); } self.paragraph = Read::default(); self.end_links(self.outer.last().map_or(0, |outer| outer.2)); }
            b"pPr" => { self.paragraph.within = !tag.empty; self.goes_on = true; }
            b"r" => { self.run = Own { links: self.making.links(), ..Own::default() }; self.manner(); }
            b"footnote" | b"endnote" => {
                let id = tag.attribute("id").and_then(digits);
                let Some(at) = self.making.notes.iter().position(|note| note.end == (name == b"endnote") && Some(note.id) == id) else { return !tag.empty };
                self.note = Some(at);
                let label = self.making.notes[at].label.clone();
                self.making.prefix(&label);
            }
            b"rPr" => self.run.within = !tag.empty,
            b"t" => self.words = Some((String::new(), self.spaces || tag.attribute("space") == Some(b"preserve"))),
            b"instrText" | b"delInstrText" => self.words = Some((String::new(), true)),
            b"tab" | b"ptab" => self.making.put("\t"),
            b"noBreakHyphen" => self.making.put("-"),
            b"cr" => self.making.end_line(),
            b"br" => if tag.attribute("type") == Some(b"page") { self.making.end_page(); } else { self.making.end_line(); },
            b"sym" => {
                let font = tag.attribute("font").map_or(Font::Text, |name| Font::named(&string(name)));
                let code = tag.attribute("char").and_then(|code| u32::from_str_radix(core::str::from_utf8(code).ok()?, 16).ok()).and_then(char::from_u32);
                if let Some(ch) = code { self.making.symbol(font, ch); }
            }
            b"footnoteReference" | b"endnoteReference" => if let Some(id) = tag.attribute("id").and_then(digits).filter(|_| self.making.notes.len() < NOTES) {
                let end = name == b"endnoteReference";
                let own = tag.attribute("customMarkFollows").is_some_and(|own| !matches!(own, b"0" | b"false" | b"off"));
                self.shape();
                self.making.note(end, id, own, |number| if end { Form::LowerRoman } else { Form::Decimal }.write(number));
            },
            b"commentReference" => self.making.left.comments += 1,
            b"del" | b"moveFrom" => if !tag.empty { self.making.left.deleted += (self.making.gone == 0) as usize; self.making.gone += 1; },
            b"control" => self.making.left.controls += 1,
            b"altChunk" | b"subDoc" => self.making.left.parts += 1,
            b"hyperlink" => {
                let place = tag.attribute("anchor").map(string).unwrap_or_default();
                let to = match self.related(tag.attribute("id")) { Some(one) if one.outside => target(&one.to, &place), Some(one) => target(&format!("file:{}", one.to), &place), None => target("", &place) };
                self.making.link(&to);
            }
            b"fldSimple" => { self.making.field(); let says = tag.attribute("instr").map(|says| html::decode_entities(&String::from_utf8_lossy(says))).unwrap_or_default(); self.making.put(&says); self.making.field_gives(); }
            b"fldChar" => match tag.attribute("fldCharType") { Some(b"begin") => { self.shape(); self.making.field(); } Some(b"separate") => self.making.field_gives(), Some(b"end") => { self.manner(); self.making.end_field(); } _ => {} },
            b"checkBox" => self.making.field_box(false),
            b"default" | b"checked" => if self.making.is_box() { self.making.field_box(is_on(tag)); },
            b"listEntry" => self.making.field_choice(&string(value(tag))),
            b"result" => self.making.field_chosen(number(tag).unwrap_or(0) as usize),
            b"bookmarkStart" => if let Some(name) = tag.attribute("name") { self.making.anchor(&string(name)); },
            b"tbl" => self.making.table(),
            b"tr" => { let (cells, head) = self.is_row(at); self.making.row(cells, head); }
            b"tc" => self.making.cell(),
            b"txbxContent" => { if !self.making.frame() { return true; } self.outer.push((self.paragraph, self.run, self.making.links())); }
            b"pict" | b"object" | b"drawing" => { self.shape(); self.about.clear(); self.pictured = false; }
            b"sdtPr" | b"sdtEndPr" | b"tblPr" | b"tblGrid" | b"trPr" | b"tcPr" | b"sectPr" | b"rubyPr" | b"rt" | b"tblPrEx" | b"customXmlPr" | b"smartTagPr" => return true,
            _ => {}
        }
        false
    }

    // An element of a drawing, of a picture, or of a choice between two ways to show something.
    fn other(&mut self, name: &[u8], tag: &Tag) -> bool {
        match name {
            b"AlternateContent" => self.choices.push(false),
            b"Choice" | b"Fallback" => {
                // What needs none but these is shown: texts in frames, their groups, and what is written for later programs.
                let known = |needs: &[u8]| needs.split(|b| b.is_ascii_whitespace()).all(|one| matches!(one, b"" | b"wps" | b"wpg" | b"wpc" | b"wp14" | b"w14" | b"w15" | b"a14" | b"v" | b"o" | b"c14"));
                let Some(taken) = self.choices.last_mut() else { return false };
                if *taken || name == b"Choice" && !known(tag.attribute("Requires").unwrap_or(b"")) { return true; }
                *taken = true;
            }
            b"anchor" => self.making.floats(true),
            b"docPr" | b"cNvPr" => if let Some(words) = ["descr", "title"].into_iter().filter_map(|name| tag.attribute(name)).map(string).find(|words| !words.is_empty()) { self.about = words; },
            b"shape" | b"rect" | b"oval" | b"roundrect" | b"line" | b"group" => {
                if tag.attribute("style").is_some_and(|style| style.windows(17).any(|part| part == b"position:absolute")) { self.making.floats(true); }
                if let Some(words) = tag.attribute("alt").map(string).filter(|words| !words.is_empty()) { self.about = words; }
                if tag.attribute("hr").is_some_and(|rule| matches!(rule, b"t" | b"true" | b"1")) { self.making.rule(); }
            }
            // Words drawn as a picture.
            b"textpath" => if let Some(words) = tag.attribute("string").map(string).filter(|words| !words.is_empty()) { self.making.drawn(&words); self.pictured = true; },
            b"blip" => { let id = tag.attribute("embed").filter(|id| !id.is_empty()).or_else(|| tag.attribute("link")); self.picture(id); }
            b"imagedata" => self.picture(tag.attribute("id").or_else(|| tag.attribute("pict"))),
            b"chart" | b"relIds" => {
                let chart = name == b"chart";
                let Some(path) = self.related(tag.attribute(if chart { "id" } else { "dm" })).filter(|one| !one.outside).map(|one| one.to.clone()) else { return false };
                let words = words(self.around.files, &path, if chart { b"title" } else { b"" });
                let about = if words.is_empty() { self.about.as_str() } else { words.as_str() };
                self.making.drawn(&format!("[{}{}{}]", if chart { "chart" } else { "diagram" }, if about.is_empty() { "" } else { ": " }, about));
                self.pictured = true;
            }
            b"OLEObject" => {
                self.making.left.objects += 1;
                if !self.pictured { let kind = tag.attribute("ProgID").map(string).unwrap_or_default(); self.making.drawn(&format!("[object{}{}]", if kind.is_empty() { "" } else { ": " }, kind)); }
            }
            _ => {}
        }
        false
    }

    fn picture(&mut self, id: Option<&[u8]>) {
        let Some((to, outside)) = self.related(id).map(|one| (one.to.clone(), one.outside)) else { return };
        self.making.picture(Some(to.as_str()).filter(|path| !outside && self.around.files.find(path).is_some()), &self.about);
        self.pictured = true;
    }

    fn end(&mut self, name: &[u8]) {
        let name = match self.names.name(name) {
            Name::Text(name) => name,
            Name::Formula(b"oMath") => {
                self.formula.depth = self.formula.depth.saturating_sub(1);
                if self.formula.depth == 0 { let text = core::mem::take(&mut self.formula).text; self.shape(); self.making.run = Run::default(); self.making.put(&text); }
                return;
            }
            Name::Formula(name) => { if self.formula.depth > 0 { self.formula.end(name); } return; }
            Name::Other(name) => { match name { b"AlternateContent" => { self.choices.pop(); } b"anchor" => self.making.floats(false), _ => {} } return; }
        };
        match name {
            // One that has nothing but the end of a section has no number, and one that goes on is as the last of its parts.
            b"pPr" => { self.paragraph.within = false; if !self.paragraph.last && !self.paragraph.joins { self.shape(); } }
            b"rPr" if self.paragraph.within => self.run.within = false,
            b"rPr" if self.run.within => { self.run.within = false; self.manner(); }
            b"r" => self.end_links(self.run.links),
            b"footnote" | b"endnote" => if let Some(at) = self.note.take() { let text = self.making.finish(); self.notes.push((at, text)); },
            b"del" | b"moveFrom" => self.making.gone = self.making.gone.saturating_sub(1),
            b"t" | b"instrText" | b"delInstrText" => if let Some((words, own)) = self.words.take().filter(|_| name == b"t" || self.making.is_saying()) { self.making.put(if own { &words } else { words.trim_matches([' ', '\t', '\r', '\n']) }); },
            b"hyperlink" => self.making.end_link(),
            b"pict" | b"object" | b"drawing" => self.making.floats(false),
            b"fldSimple" => self.making.end_field(),
            b"p" => {
                if self.paragraph.joins { return; }
                if self.paragraph.last && !self.paragraph.shaped { self.paragraph.set.list = Some(0); }
                self.shape();
                self.making.end();
                if !core::mem::replace(&mut self.goes_on, true) { self.making.end_page(); }
            }
            b"tbl" => self.making.end_table(),
            b"tr" => self.making.end_row(),
            b"tc" => self.making.end_cell(),
            b"txbxContent" => if let Some((paragraph, run, links)) = self.outer.pop() { self.making.end_frame(); self.end_links(links); (self.paragraph, self.run) = (paragraph, run); },
            _ => {}
        }
    }
}

/// The book of an archive; `most`: the bytes of the largest file that is unpacked.
pub fn book(bytes: Vec<u8>, most: usize) -> Result<Documents, String> {
    let files = Files::open(&bytes).map_err(|error| Files::said(error))?;
    let root = relations(&files, "");
    let of = |all: &[Relation], kind: &str| all.iter().find(|one| one.kind == kind && !one.outside && files.find(&one.to).is_some()).map(|one| one.to.clone());
    let path = of(&root, "officeDocument").unwrap_or_else(|| String::from("word/document.xml"));
    let Some(entry) = files.find(&path) else { return Err(String::from("an office file without its document")) };
    if entry.size > most as u64 { return Err(format!("the document is larger than {} MB", most >> 20)); }
    let (text, read) = files.read(entry, most);
    let text = utf8(text);
    let names = Names::of(&text);
    let mut reader = Reader::new(&text);
    let is_text = core::iter::from_fn(|| reader.next()).find_map(|event| match event { Event::Start(tag) => Some(names.name(tag.name) == Name::Text(b"document")), _ => None });
    if is_text != Some(true) { return Err(String::from(if path.starts_with("xl/") { "a spreadsheet, not a text" } else if path.starts_with("ppt/") { "a presentation, not a text" } else { "an office file that is not a text" })); }

    let related = relations(&files, &path);
    let part = |kind: &str| of(&related, kind).and_then(|path| whole(&files, &path));
    let styles = part("styles").map(|bytes| Styles::read(&bytes)).unwrap_or_default();
    let mut numbers = part("numbering").map(|bytes| numbers(&bytes)).unwrap_or_default();
    let outside = related.iter().filter(|one| one.outside && one.kind != "hyperlink").count();
    let mut making = Making::default();
    making.left = Left { macros: of(&related, "vbaProject").is_some(), outside, ..Left::default() };
    let notes = ["footnotes", "endnotes"].map(|kind| of(&related, kind));
    let mut damaged = !read as usize + Body::new(Around { files: &files, styles: &styles, relations: related }, &mut making, &mut numbers, &text).read();
    let full = || format!("the document has more than {} MB of text", MOST >> 20);
    if making.is_full() { return Err(full()); }
    drop(text);
    let mut made = making.finish();

    // The notes, in the order they are referred to in.
    let mut texts: Vec<(usize, String)> = Vec::new();
    for path in notes.into_iter().flatten() {
        let Some(bytes) = whole(&files, &path).filter(|_| !making.notes.is_empty()) else { continue };
        let mut body = Body::new(Around { files: &files, styles: &styles, relations: relations(&files, &path) }, &mut making, &mut numbers, &bytes);
        damaged += body.read();
        texts.append(&mut body.notes);
    }
    texts.sort_by_key(|text| text.0);
    if made.len() + texts.iter().map(|text| text.1.len() + 64).sum::<usize>() > MOST { return Err(full()); }
    if !texts.is_empty() { made.push_str("<h1 class='page'>Notes</h1>"); }
    for (at, text) in texts { made.push_str(&format!("<div id='f{}' epub:type='footnote'>{}</div>", at, text)); }

    let about = of(&root, "core-properties").and_then(|path| whole(&files, &path)).map(|bytes| about(&bytes)).unwrap_or_default();
    drop(files);
    let mut book = Documents::made("DOCX", most, about, &path, made.into_bytes(), bytes, making.left.said());
    book.damaged += damaged;
    Ok(book)
}

// What a document says of itself: a name without a title is of who wrote it, and says nothing of the text.
fn about(bytes: &[u8]) -> About {
    let (mut reader, mut open, mut about) = (Reader::new(bytes), None, About::default());
    let mut author = String::new();
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => open = Some(local(tag.name)).filter(|_| !tag.empty),
            Event::End(_) => open = None,
            Event::Text(text) => { let text = html::decode_entities(&String::from_utf8_lossy(text)); match open { Some(b"title") => add(&mut about.title, &text), Some(b"creator") => add(&mut author, &text), _ => {} } }
            Event::Data(_) => {}
        }
    }
    about.title.truncate(about.title.trim_end().len());
    if !about.title.is_empty() && !author.trim().is_empty() { about.authors.push(String::from(author.trim())); }
    about
}
