//! The styles of a `.docx` file, and what a paragraph and words are by them and by what is said of the paragraph or the words
//! themselves: `raw` is what stands in their `w:pPr` and `w:rPr`.
use super::looks::{self, ground, Letters, Tabs};
use crate::doc::*;
use crate::office::looks::{Book, Names, One, Own, Puts};
use crate::office::own::{Counted, Stood};
pub use crate::office::xml::inside;
use crate::office::xml::{children, escaped, first, past};
use crate::office::{colour, Says};
use crate::styles::{BODY, CAPTION, CODE as CODES, HEADING, QUOTE, TITLE};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::{Form, Level, Numbers};
use mind::package::{owned, said};
use mind::xml::{Event, Reader, Tag};

/// How many styles are read, and how many are based on one another.
const STYLES: usize = 8192;
const BASED: usize = 32;

/// A property that is there is on, unless it says that it is not.
pub fn on(tag: &Tag) -> bool { !matches!(said(tag, "val"), Some("0" | "false" | "off" | "none")) }
fn number(tag: &Tag, name: &str) -> Option<i32> { let text = said(tag, name)?.trim(); text.parse().ok().or_else(|| text.parse::<f64>().ok().map(|number| number as i32)) }

/// How a paragraph stands that says so itself.
pub fn side(tag: &Tag) -> Option<Align> { match said(tag, "val").unwrap_or("") { "left" | "start" => Some(Align::Left), "center" => Some(Align::Centre), "right" | "end" => Some(Align::Right), "both" | "distribute" | "lowKashida" | "mediumKashida" | "highKashida" | "thaiDistribute" => Some(Align::Both), _ => None } }

/// What is said of a paragraph, by its style or itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Set {
    /// The list and the level it is of; 0: of none.
    pub list: Option<u32>, pub level: Option<usize>,
    pub align: Option<Align>, pub page: Option<bool>,
    /// Its place in the document's outline, from 0; 9: none.
    pub outline: Option<u8>,
    /// Room is left after it and before it; not between paragraphs of one style.
    pub room: Option<bool>, pub before: Option<bool>, pub close: Option<bool>,
    pub left: Option<i32>,
    /// A line over or under it alone.
    pub ruled: Option<bool>,
    /// The side of the page that its frame stands at.
    pub framed: Option<Align>,
    /// It has something of its own that has no place here.
    pub odd: bool,
}

impl Set {
    /// With the name of the style that is said.
    pub fn of(raw: &str) -> (Set, String) {
        let (mut set, mut style) = (Set::default(), String::new());
        for (name, whole) in children(raw) {
            let Some(tag) = first(whole) else { continue };
            match name {
                "w:pStyle" => style = owned(&tag, "val"),
                "w:numPr" => for (name, whole) in children(inside(whole)) {
                    let Some(tag) = first(whole) else { continue };
                    match name { "w:ilvl" => set.level = number(&tag, "val").map(|level| level.clamp(0, 8) as usize), "w:numId" => set.list = number(&tag, "val").map(|list| list.max(0) as u32), _ => {} }
                },
                "w:jc" => set.align = Some(side(&tag).unwrap_or_default()),
                "w:pageBreakBefore" => set.page = Some(on(&tag)),
                "w:outlineLvl" => set.outline = number(&tag, "val").map(|level| level.clamp(0, 9) as u8),
                "w:spacing" => {
                    let room = |name: &str, auto: &str| said(&tag, auto).filter(|itself| !matches!(*itself, "0" | "false" | "off")).map(|_| true).or(number(&tag, name).map(|room| room > 0));
                    (set.room, set.before) = (room("after", "afterAutospacing"), room("before", "beforeAutospacing"));
                }
                "w:contextualSpacing" => set.close = Some(on(&tag)),
                "w:ind" => { set.left = number(&tag, "left").or(number(&tag, "start")); }
                "w:pBdr" => {
                    let sides: Vec<(&str, bool)> = children(inside(whole)).into_iter().filter_map(|(name, side)| first(side).filter(|tag| !matches!(said(tag, "val"), None | Some("nil" | "none"))).map(|tag| (name, matches!(said(&tag, "color"), None | Some("auto"))))).collect();
                    // One line that says no colour is what Word makes of `---`; one with a colour stays as it looks.
                    set.ruled = Some(matches!(sides[..], [("w:top" | "w:bottom", true)]));
                    set.odd |= sides.iter().any(|(name, _)| matches!(*name, "w:between" | "w:bar"));
                }
                "w:framePr" => { set.odd = true; set.framed = match said(&tag, "xAlign").unwrap_or("") { "center" => Some(Align::Centre), "right" | "outside" => Some(Align::Right), _ => None }; }
                "w:textDirection" => set.odd = true,
                _ => {}
            }
        }
        (set, style)
    }
    fn or(self, base: Set) -> Set {
        Set { list: self.list.or(base.list), level: self.level.or(base.level), align: self.align.or(base.align), page: self.page.or(base.page), outline: self.outline.or(base.outline), room: self.room.or(base.room), before: self.before.or(base.before), close: self.close.or(base.close), left: self.left.or(base.left), ruled: self.ruled.or(base.ruled), framed: self.framed, odd: self.odd }
    }
}

/// What is said of words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words { pub says: Says, pub style: String, pub hidden: Option<bool>, /** Letters apart, a line around them and the like, which have no place here. */ pub odd: bool }

const INKS: [(&str, [u8; 3]); 16] = [
    ("black", [0, 0, 0]), ("blue", [0, 0, 255]), ("cyan", [0, 255, 255]), ("green", [0, 255, 0]), ("magenta", [255, 0, 255]), ("red", [255, 0, 0]), ("yellow", [255, 255, 0]), ("white", [255, 255, 255]),
    ("darkBlue", [0, 0, 128]), ("darkCyan", [0, 128, 128]), ("darkGreen", [0, 128, 0]), ("darkMagenta", [128, 0, 128]), ("darkRed", [128, 0, 0]), ("darkYellow", [128, 128, 0]), ("darkGray", [128, 128, 128]), ("lightGray", [192, 192, 192]),
];
/// The name of a colour to mark words with.
pub fn marker(ink: [u8; 3]) -> Option<&'static str> { INKS.iter().find(|(_, other)| *other == ink).map(|(name, _)| *name) }
fn ink(text: &str) -> Option<[u8; 3]> { colour(&format!("#{text}")) }

impl Words {
    pub fn of(raw: &str, letters: &Letters) -> Words {
        let (mut words, mut marked, mut filled, mut capitals) = (Words::default(), None, false, false);
        for (name, whole) in children(raw) {
            let Some(tag) = first(whole) else { continue };
            let says = &mut words.says;
            let mut mark = |mark: Marks, on: bool| if on { says.on |= mark; says.off &= !mark; } else { says.off |= mark; says.on &= !mark; };
            match name {
                "w:rStyle" => words.style = owned(&tag, "val"),
                "w:b" => mark(STRONG, on(&tag)),
                "w:i" => mark(EMPHASIS, on(&tag)),
                "w:strike" => mark(STRUCK, on(&tag)),
                "w:dstrike" => if on(&tag) { mark(STRUCK, true); },
                "w:u" => mark(UNDERLINE, on(&tag) && said(&tag, "val").is_some()),
                "w:vertAlign" => { let place = said(&tag, "val").unwrap_or(""); mark(RAISED, place == "superscript"); mark(LOWERED, place == "subscript"); }
                "w:rFonts" => if let Some(typeface) = looks::typeface(&tag) { says.lettered(letters.of(&typeface)); },
                "w:sz" => if let Some(size) = looks::size(&tag) { says.sized(size); },
                // Black is what words are without a colour.
                "w:color" => words.says.colour = Some(ink(said(&tag, "val").unwrap_or("")).filter(|ink| *ink != [0; 3])),
                "w14:textFill" => filled = true,
                "w:shd" => words.says.behind = Some(said(&tag, "fill").and_then(ink)),
                "w:highlight" => marked = said(&tag, "val").and_then(|name| INKS.iter().find(|(other, _)| *other == name)).map(|(_, ink)| *ink),
                "w:vanish" => words.hidden = Some(on(&tag)),
                // One takes the place of the other, and both are all capitals.
                "w:caps" | "w:smallCaps" => {
                    let (own, other) = if name == "w:caps" { (CAPITALS, SMALL) } else { (SMALL, CAPITALS) };
                    let on = on(&tag) && !(own == SMALL && capitals);
                    capitals |= on && own == CAPITALS;
                    mark(own, on);
                    if on { mark(other, false); }
                }
                "w:spacing" | "w:w" | "w:position" | "w:outline" | "w:shadow" | "w:emboss" | "w:imprint" | "w:bdr" => words.odd = true,
                _ => {}
            }
        }
        if marked.is_some() { words.says.behind = Some(marked); }
        // Letters filled with several colours have one of their own, which is not read.
        if filled && words.says.colour.is_none() { words.says.colour = Some(None); }
        words
    }
}

/// What a paragraph is. Of a style with a name only what it is for is said: how it looks is its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dress {
    pub kind: Kind, pub quote: bool, pub align: Align, pub page: bool,
    /// Room is left after it.
    pub apart: bool,
    /// The list and the level it is of, if it has a sign; whether that is a number.
    pub list: Option<(u32, usize)>, pub numbered: bool,
    /// The list and the level it is of, whatever it is there for.
    pub place: Option<(u32, usize)>,
    /// It is counted, but as no item: a heading with a number.
    pub counted: bool,
    pub left: i32, pub ruled: bool, pub odd: bool,
    /// Where its frame puts it, as pages' numbers are often put.
    pub framed: Align,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family { Paragraph, Words, Other }

#[derive(Clone, Default)]
struct Style { name: String, based: String, set: Set, /** It says itself which list it is of, or which level of one. */ counts: bool, words: Words, own: Own, tabs: Tabs, edges: looks::Edges, kind: Kind, quote: bool, /** What its words look like, with those it is based on. */ look: Says, hidden: Option<bool>, link: bool }

#[derive(Default)]
pub struct Styles {
    all: BTreeMap<(Family, String), Style>,
    /// The first one of each name, in small letters.
    names: BTreeMap<(Family, String), String>,
    /// The style of paragraphs that name none, and whether room is left after a paragraph if nothing says so.
    pub usual: String,
    room: [Option<bool>; 2],
    letters: Letters,
    /// How a paragraph looks of which no style says anything.
    ground: Own,
    /// The styles of tables: what each is based on, and what it says; and the one of tables that name none.
    tables: BTreeMap<String, (String, String)>,
    table: String,
    /// Styles the file has not, as it gets them if they are needed.
    pub offers: BTreeMap<(Family, String), String>,
}

/// What a style is for, by its name: these are the same in the files of every language.
fn named(name: &str) -> Option<(Kind, bool)> {
    Some(match name {
        "title" => (Kind::Title, false),
        "caption" => (Kind::Caption, false),
        "quote" | "intense quote" | "block text" | "block quotation" | "quotations" | "blockquote" => (Kind::Body, true),
        "html preformatted" | "preformatted text" | "source code" | "code" | "code block" | "listing" => (Kind::Code, false),
        "horizontal line" => (Kind::Rule, false),
        name => (Kind::Heading(name.strip_prefix("heading ")?.trim().parse::<u8>().ok().filter(|level| (1..=9).contains(level))?.min(6)), false),
    })
}

impl Styles {
    pub fn read(xml: &str, letters: &Letters) -> Styles { let mut styles = Styles::parsed(xml, letters); styles.resolve(); styles }
    /// With those of another file whose names this one has not; `text`: may name styles that are nowhere, `puts`: what is to be said
    /// in the others.
    pub fn with(xml: &str, others: &str, text: &str, puts: &Puts, letters: &Letters) -> Styles {
        let mut styles = Styles::parsed(xml, letters);
        for (name, whole) in children(first(others).map_or("", |_| others.find("<w:styles").map_or("", |at| inside(&others[at..])))) {
            let Some(tag) = first(whole).filter(|_| name == "w:style") else { continue };
            let own = |of: &str| children(inside(whole)).into_iter().find(|(name, _)| *name == of).and_then(|(_, whole)| first(whole)).map_or(String::new(), |tag| owned(&tag, "val"));
            let (family, id) = (match said(&tag, "type") { Some("character") => Family::Words, Some("paragraph") => Family::Paragraph, _ => continue }, owned(&tag, "styleId"));
            // The usual style is one for a file that has none.
            let usual = matches!(said(&tag, "default"), Some("1"));
            if styles.named(family, &own("w:name")).is_some() || usual && (family != Family::Paragraph || !styles.usual.is_empty()) { continue; }
            // Another style may have its number.
            let free = core::iter::once(id.clone()).chain((1..).map(|nth| format!("{id}{nth}"))).find(|id| ![Family::Paragraph, Family::Words, Family::Other].iter().any(|family| styles.has(*family, id)) && !text.contains(&format!("<w:pStyle w:val=\"{id}\""))).unwrap_or_default();
            let base = if styles.usual.is_empty() { String::new() } else { format!("w:val=\"{}\"", escaped(&styles.usual)) };
            let mut raw = whole.replacen(&format!("w:styleId=\"{id}\""), &format!("w:styleId=\"{free}\""), 1);
            raw = if base.is_empty() { raw.replace("<w:basedOn w:val=\"Normal\"/>", "").replace("<w:next w:val=\"Normal\"/>", "") } else { raw.replace("w:val=\"Normal\"", &base) };
            // One made from a heading is made from that of the file.
            if let Some(heading) = styles.named(Family::Paragraph, &called(HEADING)) { raw = raw.replace("<w:basedOn w:val=\"Heading1\"/>", &format!("<w:basedOn w:val=\"{}\"/>", escaped(heading))); }
            if puts.contains_key(&free) { raw = looks::restyled(&raw, puts); }
            if let Some(tag) = first(&raw) { styles.style(&tag, inside(&raw)); }
            if usual { styles.usual = free.clone(); }
            styles.offers.insert((family, free), raw);
        }
        styles.resolve();
        styles
    }
    fn parsed(xml: &str, letters: &Letters) -> Styles {
        let mut styles = Styles { ground: ground(), letters: letters.clone(), ..Styles::default() };
        let mut reader = Reader::new(xml.as_bytes());
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            let from = reader.start;
            match tag.name {
                b"w:pPrDefault" | b"w:rPrDefault" | b"w:style" if !tag.empty => {
                    let name = tag.name;
                    past(&mut reader, name);
                    let whole = &xml[from..reader.at()];
                    if name != b"w:style" {
                        for (name, whole) in children(inside(whole)) {
                            let (own, block) = (inside(whole), name == "w:pPr");
                            if block { let (set, _) = Set::of(own); styles.room = [set.room, set.before]; }
                            let said = if block { looks::own(own, "") } else { looks::own("", own) };
                            styles.ground = Own { says: said.says.over(styles.ground.says), part: None, typeface: said.typeface.or(styles.ground.typeface.take()) };
                        }
                    } else if styles.all.len() < STYLES { styles.style(&tag, inside(whole)); }
                }
                _ => {}
            }
        }
        // Files that do not say which one is usual mean the one named so.
        if styles.usual.is_empty() { styles.usual = styles.named(Family::Paragraph, "normal").unwrap_or("").into(); }
        styles
    }

    fn style(&mut self, tag: &Tag, whole: &str) {
        let family = match said(tag, "type") { Some("character") => Family::Words, Some("table" | "numbering") => Family::Other, _ => Family::Paragraph };
        let id = owned(tag, "styleId");
        if said(tag, "type") == Some("table") {
            if matches!(said(tag, "default"), Some("1" | "true" | "on")) { self.table = id.clone(); }
            let based = children(whole).into_iter().find(|(name, _)| *name == "w:basedOn").and_then(|(_, whole)| first(whole)).map_or(String::new(), |tag| owned(&tag, "val"));
            self.tables.entry(id.clone()).or_insert((based, whole.into()));
        }
        let (mut style, mut block, mut words) = (Style::default(), "", "");
        for (name, whole) in children(whole) {
            let val = || first(whole).map_or(String::new(), |tag| owned(&tag, "val"));
            match name { "w:name" => style.name = val().to_lowercase(), "w:basedOn" => style.based = val(), "w:pPr" => { block = inside(whole); style.set = Set::of(block).0; style.counts = (style.set.list, style.set.level) != (None, None); } "w:rPr" => { words = inside(whole); style.words = Words::of(words, &self.letters); } _ => {} }
        }
        if family == Family::Paragraph { style.own = looks::own(block, words); looks::stops(block, &mut style.tabs); style.edges.take(block); }
        if family == Family::Paragraph && matches!(said(tag, "default"), Some("1" | "true" | "on")) { self.usual = id.clone(); }
        self.names.entry((family, style.name.clone())).or_insert(id.clone());
        self.all.entry((family, id)).or_insert(style);
    }

    // Each with what those it is based on say.
    fn resolve(&mut self) {
        let whole: Vec<((Family, String), Style)> = self.all.iter().map(|(key, style)| {
            let mut out = style.clone();
            let (mut known, mut plain) = (false, false);
            let mut looks: Vec<Says> = Vec::new();
            let mut next = Some(style);
            for nth in 0..BASED {
                let Some(style) = next.take() else { break };
                if nth > 0 { out.set = out.set.or(style.set); }
                if !known {
                    known = true;
                    if let Some((kind, quote)) = named(&style.name) { (out.kind, out.quote) = (kind, quote); } else { match style.set.outline { Some(9) => {} Some(level) => out.kind = Kind::Heading((level + 1).min(6)), None => known = false } }
                }
                out.hidden = out.hidden.or(style.words.hidden);
                if !plain {
                    match style.name.as_str() {
                        // A link looks as links do.
                        "hyperlink" | "followedhyperlink" | "internet link" | "visited internet link" => { out.link = true; plain = true; }
                        "verbatim char" | "html code" | "html typewriter" | "source text" | "teletype" | "code" => { looks.push(Says { on: CODE, ..Says::default() }); plain = true; }
                        _ => looks.push(style.words.says),
                    }
                }
                next = self.all.get(&(key.0, style.based.clone())).filter(|_| !style.based.is_empty());
            }
            out.look = looks.into_iter().rev().fold(Says::default(), Says::with);
            (key.clone(), out)
        }).collect();
        self.all = whole.into_iter().collect();
    }

    fn get(&self, family: Family, id: &str) -> Option<&Style> { self.all.get(&(family, String::from(id))) }
    /// What a style of tables is based on, and what it says: the usual one, if there is none of the name.
    pub fn table(&self, id: &str) -> Option<(&str, &str)> { self.tables.get(id).or_else(|| self.tables.get(&self.table)).map(|(based, raw)| (based.as_str(), raw.as_str())) }
    pub fn has(&self, family: Family, id: &str) -> bool { self.get(family, id).is_some() }
    /// The style of a name.
    pub fn named(&self, family: Family, name: &str) -> Option<&str> { self.names.get(&(family, name.to_lowercase())).map(String::as_str) }
    /// Whether words of this style look as links do.
    pub fn link(&self, id: &str) -> bool { self.get(Family::Words, id).is_some_and(|style| style.link) }

    /// What a paragraph is of which this is said.
    pub fn dress(&self, raw: &str, numbers: &Numbers) -> Dress {
        let (own, style) = Set::of(raw);
        let id = if self.has(Family::Paragraph, &style) { &style } else { &self.usual };
        let none = Style::default();
        let style = self.get(Family::Paragraph, id).unwrap_or(&none);
        let set = style.set;
        let kind = match own.outline { Some(9) if matches!(style.kind, Kind::Heading(_)) => Kind::Body, Some(level @ 0..=8) => Kind::Heading((level + 1).min(6)), _ => style.kind };
        let list = own.list.or(set.list).filter(|&list| list > 0);
        let depth = own.level.or(set.level);
        let place = list.map(|list| (list, depth.or_else(|| numbers.level_of(list, id)).unwrap_or(0)));
        let level = place.and_then(|(list, level)| numbers.level(list, level));
        // What a list says of its words' place is over what the style says, unless the list is the style's.
        let listed = level.and_then(|level| level.left);
        let left = own.left.or(if own.list.is_some() { listed.or(set.left) } else { set.left.or(listed) }).unwrap_or(0);
        let signed = level.is_some_and(signed) && matches!(kind, Kind::Body | Kind::Code);
        Dress {
            kind, quote: style.quote && kind == Kind::Body, align: own.align.unwrap_or_default(), page: own.page == Some(true),
            apart: (own.room.or(set.room).or(self.room[0]).unwrap_or(false) || own.before.or(set.before).or(self.room[1]).unwrap_or(false)) && !own.close.or(set.close).unwrap_or(false),
            place, list: place.filter(|_| signed), numbered: signed && level.is_some_and(numbered), counted: place.is_some() && !matches!(kind, Kind::Body | Kind::Code), left, ruled: own.ruled == Some(true), odd: own.odd, framed: own.align.or(own.framed).unwrap_or_default(),
        }
    }

    /// The style of a paragraph of which this is said, and the kind that makes it.
    pub fn of(&self, raw: &str) -> (String, Option<usize>) {
        let (_, name) = Set::of(raw);
        let name = if self.has(Family::Paragraph, &name) { name } else { self.usual.clone() };
        let sort = self.get(Family::Paragraph, &name).and_then(sort);
        (name, sort)
    }
    /// What a paragraph of which this is said is in the file.
    pub fn stood(&self, raw: &str, numbers: &Numbers) -> Stood {
        let (set, _) = Set::of(raw);
        let (name, _) = self.of(raw);
        let words = children(raw).into_iter().find(|(name, _)| *name == "w:rPr").map_or("", |(_, whole)| inside(whole));
        let mut own = looks::own(raw, words);
        let dress = self.dress(raw, numbers);
        if matches!(dress.kind, Kind::Heading(_)) && (set.list, set.level) != (None, None) {
            // What its own list says of where it begins is over what its style says; without a list nothing is left of that.
            let by = level(dress.place, numbers);
            let (style, shown) = (self.indents(&name), self.begins(&name, numbers));
            let [left, first] = core::array::from_fn(|nth| Some(if set.list.is_some() { by[nth].or(style[nth]) } else { style[nth].or(by[nth]) }).filter(|is| *is != shown[nth]).map(Option::unwrap_or_default));
            (own.says.left, own.says.first) = (own.says.left.or(left), own.says.first.or(first));
        }
        Stood { own, close: set.close.or(self.get(Family::Paragraph, &name).and_then(|style| style.set.close)).unwrap_or(false), stops: { let mut tabs = self.tabs(&name); looks::stops(raw, &mut tabs); looks::stand(&tabs) }, counted: Counted::Text(looks::tenths(dress.left as f32)), walls: { let mut own = looks::Edges::default(); own.take(raw); own.over(self.edges(&name)).walls() }, name }
    }
    // How far in a style says its lines stand, and how much further the first one, with those it is based on.
    fn indents(&self, name: &str) -> [Option<i16>; 2] {
        let mut next = self.get(Family::Paragraph, name);
        let chain = core::iter::from_fn(|| { let style = next?; next = self.get(Family::Paragraph, &style.based).filter(|_| !style.based.is_empty()); Some(style.own.says) }).take(BASED);
        chain.fold([None; 2], |[left, first], says| [left.or(says.left), first.or(says.first)])
    }
    // What the list says of it that a style of headings names itself: nothing if it is of none.
    fn listed(&self, name: &str, style: &Style, numbers: &Numbers) -> Option<[Option<i16>; 2]> {
        if !style.counts || !matches!(style.kind, Kind::Heading(_)) { return None; }
        let list = style.set.list?;
        Some(level((list > 0).then(|| (list, style.set.level.or_else(|| numbers.level_of(list, name)).unwrap_or(0))), numbers))
    }
    // How far in a style has its lines, with what those lists say: that is over what the styles say that it is based on.
    fn begins(&self, name: &str, numbers: &Numbers) -> [Option<i16>; 2] {
        let (mut next, mut out, mut open) = (Some(String::from(name)), [None; 2], true);
        for _ in 0..BASED {
            let Some((name, style)) = next.take().and_then(|name| { let style = self.get(Family::Paragraph, &name)?; Some((name, style)) }) else { break };
            let by = self.listed(&name, style, numbers).filter(|_| open);
            // One that is of no list has nothing of the lists behind it.
            open &= by.is_none() || style.set.list != Some(0);
            let [left, first] = by.unwrap_or_default();
            out = [out[0].or(style.own.says.left).or(left), out[1].or(style.own.says.first).or(first)];
            next = Some(style.based.clone()).filter(|based| !based.is_empty());
        }
        out
    }
    /// Whether a style is made of one of these.
    pub fn made(&self, name: &str, of: &[String]) -> bool {
        let mut next = self.get(Family::Paragraph, name);
        core::iter::from_fn(|| { let style = next?; next = self.get(Family::Paragraph, &style.based).filter(|_| !style.based.is_empty()); Some(&style.based) }).take(BASED).any(|based| !based.is_empty() && of.contains(based))
    }
    /// The stops of a style, with those it is based on.
    pub fn tabs(&self, name: &str) -> Tabs {
        let mut next = self.get(Family::Paragraph, name);
        let chain: Vec<&Style> = core::iter::from_fn(|| { let style = next?; next = self.get(Family::Paragraph, &style.based).filter(|_| !style.based.is_empty()); Some(style) }).take(BASED).collect();
        chain.into_iter().rev().fold(Tabs::new(), |mut all, style| { all.extend(style.tabs.iter().map(|(at, what)| (*at, *what))); all })
    }
    /// The lines and the ground of a style, with those it is based on.
    pub fn edges(&self, name: &str) -> looks::Edges {
        let mut next = self.get(Family::Paragraph, name);
        core::iter::from_fn(|| { let style = next?; next = self.get(Family::Paragraph, &style.based).filter(|_| !style.based.is_empty()); Some(style.edges) }).take(BASED).fold(looks::Edges::default(), |all, under| all.over(under))
    }
    /// The style of each kind by its name, whatever the text has.
    pub fn standard(&self) -> Names {
        core::array::from_fn(|sort| match sort { BODY => self.usual.clone(), sort => self.named(Family::Paragraph, &called(sort)).unwrap_or("").into() })
    }
    /// How they make the kinds of paragraphs look.
    pub fn book(&self, numbers: &Numbers) -> Book {
        let known = |own: &Own| { let mut own = own.clone(); own.says.font = own.typeface.as_ref().map(|font| self.letters.of(font)); own };
        let listed = |id: &str, style: &Style| {
            let mut own = known(&style.own);
            if let Some([left, first]) = self.listed(id, style, numbers) {
                let [left, first] = if style.set.list == Some(0) { self.begins(id, numbers).map(|n| Some(n.unwrap_or(0))) } else { [left, first] };
                (own.says.left, own.says.first) = (own.says.left.or(left), own.says.first.or(first));
            }
            own
        };
        let all = self.all.iter().filter(|((family, _), _)| *family == Family::Paragraph).map(|((_, id), style)| (id.clone(), One { base: style.based.clone(), own: listed(id, style), sort: sort(style) })).collect();
        Book { all, ground: known(&self.ground), letters: looks::FONTS, lines: false }
    }

    /// What is said of words as they are kept, with what is around them behind it.
    pub fn words(&self, raw: &str) -> Says { self.look(raw.split('\0').next().unwrap_or("")).0.says }
    /// How words look of which this is said, and whether they are hidden.
    pub fn look(&self, raw: &str) -> (Words, bool) {
        let own = Words::of(raw, &self.letters);
        let style = self.get(Family::Words, &own.style);
        let says = style.map_or(Says::default(), |style| style.look).with(own.says);
        let hidden = own.hidden.or(style.and_then(|style| style.hidden)).unwrap_or(false);
        (Words { says, ..own }, hidden)
    }
}

/// The kind of paragraphs a style is for.
fn sort(style: &Style) -> Option<usize> { match (style.kind, style.quote) { (Kind::Body, true) => Some(QUOTE), (Kind::Body, _) => Some(BODY), (Kind::Title, _) => Some(TITLE), (Kind::Caption, _) => Some(CAPTION), (Kind::Heading(level), _) => Some(HEADING + usize::from(level) - 1), (Kind::Code, _) => Some(CODES), _ => None } }
/// The name of the style of a kind, in the files of every language.
pub fn called(sort: usize) -> String { match sort { TITLE => "title".into(), CAPTION => "caption".into(), QUOTE => "quote".into(), CODES => "html preformatted".into(), BODY => String::new(), sort => format!("heading {}", sort + 1 - HEADING) } }

// How far in a level of a list has its lines, and how much further the first one.
fn level(place: Option<(u32, usize)>, numbers: &Numbers) -> [Option<i16>; 2] { place.and_then(|(list, level)| numbers.level(list, level)).map_or([None; 2], |level| [level.left, level.first].map(|n| n.map(|n| looks::tenths(n as f32)))) }

/// Whether a level puts a sign before its paragraphs, and whether that is a number.
pub fn signed(level: &Level) -> bool { !level.text.trim().is_empty() }
pub fn numbered(level: &Level) -> bool { !matches!(level.form, Form::Bullet | Form::Nothing) && level.text.contains('%') }
