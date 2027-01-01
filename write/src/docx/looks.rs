//! How the styles of a `.docx` file make paragraphs look, and a style with something else said in it (258-APP-0356).
use super::cells;
use super::styles::{inside, on};
use super::writing::{around, drop, joined, put, told, Said, PARAGRAPH, WORDS};
use crate::doc::Align;
use crate::office::looks::{letters, Own, Put, Puts};
use crate::office::xml::{attributes, children, escaped, first, past, text, value, Attributes};
use crate::stops::{Lead, Side, Stop, AT, MOST};
use crate::styles::{Font, Line, Says};
use crate::walls::{Ground, Stroke, Walls, PLAIN};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

/// The fonts of a new file for each sort of letters: every system has them, or others of the same widths.
pub const FONTS: [&str; 3] = ["Times New Roman", "Arial", "Courier New"];
/// What is so where the file says nothing (ECMA-376-1, 17.7.5).
pub fn ground() -> Own { Own { says: Says { font: Some(Font::Serif), size: Some(200), apart: Some(0), bold: Some(false), italic: Some(false), underlined: Some(false), capitals: Some(false), small: Some(false), colour: Some([0; 3]), align: Some(Align::Left), above: Some(0), below: Some(0), line: Some(Line::Part(100)), left: Some(0), right: Some(0), first: Some(0), close: Some(false), page: Some(false), number: None }, part: None, typeface: Some(FONTS[0].into()) } }
/// The room that a program chooses itself (`w:beforeAutospacing`), as Word does.
const ITSELF: u16 = 280;

/// The fonts a file names by its theme, for headings and for the text, and what it says of each font.
#[derive(Clone, Debug, Default)]
pub struct Letters { themes: [String; 2], fonts: BTreeMap<String, (String, bool)> }
impl Letters {
    pub fn read(theme: &str, table: &str) -> Letters {
        let mut all = Letters::default();
        let (mut reader, mut at) = (Reader::new(theme.as_bytes()), None);
        while let Some(event) = reader.next() {
            if let Event::Start(tag) = event { match local(tag.name) { b"majorFont" => at = Some(0), b"minorFont" => at = Some(1), b"latin" => if let Some(at) = at.take() { all.themes[at] = owned(&tag, "typeface"); }, _ => {} } }
        }
        let (mut reader, mut name) = (Reader::new(table.as_bytes()), String::new());
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            match local(tag.name) {
                b"font" => { name = owned(&tag, "name").to_lowercase(); if all.fonts.len() < 1024 { all.fonts.entry(name.clone()).or_default(); } }
                b"family" => if let Some(font) = all.fonts.get_mut(&name) { font.0 = owned(&tag, "val"); },
                b"pitch" => if let Some(font) = all.fonts.get_mut(&name) { font.1 = said(&tag, "val") == Some("fixed"); },
                _ => {}
            }
        }
        all
    }
    pub fn of(&self, typeface: &str) -> Font {
        let name = match typeface.strip_prefix('+') { Some(theme) => self.themes[usize::from(!theme.starts_with("major"))].as_str(), None => typeface };
        let (family, fixed) = self.fonts.get(&name.to_lowercase()).map_or(("", false), |(family, fixed)| (family, *fixed));
        letters(name, family, fixed)
    }
}

fn number(tag: &Tag, name: &str) -> Option<f32> { said(tag, name)?.trim().parse().ok().filter(|n: &f32| n.is_finite()) }
fn twips(n: f32) -> u16 { n.clamp(0.0, 60_000.0) as u16 }
pub fn tenths(n: f32) -> i16 { let n = n.clamp(-200_000.0, 180_000.0) as i32 * 254; ((n + if n < 0 { -720 } else { 720 }) / 1440) as i16 }

/// The font a `w:rFonts` gives to words in our letters: its name, or `+` and that of the theme's.
pub fn typeface(tag: &Tag) -> Option<String> { said(tag, "asciiTheme").or(said(tag, "hAnsiTheme")).map(|theme| format!("+{theme}")).or_else(|| Some(owned(tag, if said(tag, "ascii").is_some() { "ascii" } else { "hAnsi" })).filter(|name| !name.is_empty())) }
/// The size a `w:sz` gives, in 20ths of a point.
pub fn size(tag: &Tag) -> Option<u16> { number(tag, "val").map(|n| twips(n * 10.0)) }

/// What a `w:pPr` says of the lines around a paragraph, with the room of each, and of what is behind it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Edges { lines: [Option<(Stroke, u16)>; 4], ground: Option<Option<[u8; 3]>> }
impl Edges {
    /// Beside what is known already, which says less.
    pub fn take(&mut self, block: &str) {
        for (name, whole) in children(block) {
            match name {
                "w:pBdr" => for (name, whole) in children(inside(whole)) {
                    let (Some(side), Some(tag)) = (cells::SIDES.iter().position(|names| names.contains(&name)), first(whole)) else { continue };
                    let Some(line) = cells::stroke(&tag) else { continue };
                    self.lines[side] = Some((line, (number(&tag, "space").unwrap_or(0.0).clamp(0.0, ASIDE.into()) * 254.0 / 72.0 + 0.5) as u16));
                },
                "w:shd" => if let Some(tag) = first(whole) { self.ground = Some(cells::shade(&tag)); },
                _ => {}
            }
        }
    }
    pub fn over(self, under: Edges) -> Edges { Edges { lines: core::array::from_fn(|side| self.lines[side].or(under.lines[side])), ground: self.ground.or(under.ground) } }
    pub fn walls(&self) -> Walls {
        let mut walls = PLAIN;
        for (side, (line, room)) in self.lines.iter().enumerate().filter_map(|(side, own)| Some((side, (*own)?))) { (walls.lines[side], walls.room[side]) = (line, room); }
        if let Some(ink) = self.ground.flatten() { walls.ground = Ground::Ink(ink); }
        walls.around()
    }
}
/// How many points a line can be from the words.
const ASIDE: u8 = 31;
fn aside(room: u16) -> u16 { ((u32::from(room) * 72 + 127) / 254).min(ASIDE.into()) as u16 }
/// The same as far as a file can say it.
pub fn edged(walls: Walls) -> Walls { let walls = walls.around(); Walls { room: walls.room.map(|room| ((u32::from(aside(room)) * 254 + 36) / 72) as u16), ..walls }.around() }
/// A paragraph that has these. `known`: those of its style, and those it has; without them all is said.
pub fn walled(block: &mut Said, known: Option<(Walls, Walls)>, ground: Ground, want: &Walls) {
    let mut all = block.iter().find(|(name, _)| name == "w:pBdr").map(|(_, whole)| told(inside(whole))).unwrap_or_default();
    for side in 0..4 {
        let as_wanted = |walls: Walls| (walls.lines[side], walls.room[side]) == (want.lines[side], want.room[side]);
        if known.is_some_and(|(_, is)| as_wanted(is)) { continue; }
        drop(&mut all, &cells::SIDES[side]);
        if !known.is_some_and(|(style, _)| as_wanted(style)) { put(&mut all, cells::SIDES[side][0], &["w:top", "w:left", "w:start", "w:bottom", "w:right", "w:end", "w:between", "w:bar"], cells::line(cells::SIDES[side][0], want.lines[side], aside(want.room[side]))); }
    }
    if all.is_empty() { drop(block, &["w:pBdr"]); } else { put(block, "w:pBdr", &PARAGRAPH, around("w:pBdr", &joined(&all))); }
    if ground != want.ground { if known.is_some_and(|(style, _)| style.ground == want.ground) { drop(block, &["w:shd"]); } else { put(block, "w:shd", &PARAGRAPH, cells::behind(want.ground)); } }
}

/// The stops of tabs by how many twips from the text's edge they are; one that is none is not there though the style has it.
pub type Tabs = BTreeMap<i32, Option<(Side, Lead)>>;
/// What a `w:pPr` says of them, beside what `all` has already.
pub fn stops(block: &str, all: &mut Tabs) {
    let Some((_, whole)) = children(block).into_iter().find(|(name, _)| *name == "w:tabs") else { return };
    for (_, whole) in children(inside(whole)).into_iter().filter(|(name, _)| *name == "w:tab").take(MOST) {
        let Some(tag) = first(whole) else { continue };
        let Some(at) = number(&tag, "pos").map(|n| n.clamp(-31_680.0, 31_680.0) as i32) else { continue };
        let side = match said(&tag, "val") { Some("clear") => { all.insert(at, None); continue } Some("left" | "start" | "num") => Side::Left, Some("center") => Side::Middle, Some("right" | "end") => Side::Right, Some("decimal") => Side::Point, _ => continue };
        let lead = match said(&tag, "leader") { Some("dot") => Lead::Dots, Some("hyphen") => Lead::Dashes, Some("underscore" | "heavy") => Lead::Line, Some("middleDot") => Lead::Middle, _ => Lead::None };
        all.insert(at, Some((side, lead)));
    }
}
/// Those there are, in tenths of a millimetre.
pub fn stand(all: &Tabs) -> Vec<Stop> { all.iter().filter_map(|(at, what)| what.map(|(side, lead)| Stop { at: tenths(*at as f32), side, lead })).collect() }
/// A paragraph that has just these. `style`: those of its style; `by`: from where they count that can be here.
pub fn led(block: &mut Said, style: &Tabs, mut stops: Vec<Stop>, by: i16) {
    let mut out: BTreeMap<i32, String> = BTreeMap::new();
    for (at, what) in style {
        let (Some((side, lead)), place) = (*what, tenths(*at as f32)) else { continue };
        if !AT.contains(&(place - by)) { continue; }
        if let Some(nth) = stops.iter().position(|stop| *stop == Stop { at: place, side, lead }) { stops.remove(nth); } else { out.insert(*at, format!("<w:tab w:val=\"clear\" w:pos=\"{at}\"/>")); }
    }
    for stop in stops {
        let (at, side) = (in_twips(stop.at), match stop.side { Side::Left => "left", Side::Middle => "center", Side::Right => "right", Side::Point => "decimal" });
        let lead = match stop.lead { Lead::None => "", Lead::Dots => " w:leader=\"dot\"", Lead::Dashes => " w:leader=\"hyphen\"", Lead::Line => " w:leader=\"underscore\"", Lead::Middle => " w:leader=\"middleDot\"" };
        out.insert(at, format!("<w:tab w:val=\"{side}\"{lead} w:pos=\"{at}\"/>"));
    }
    if out.is_empty() { drop(block, &["w:tabs"]); } else { put(block, "w:tabs", &PARAGRAPH, format!("<w:tabs>{}</w:tabs>", out.into_values().collect::<String>())); }
}
/// Tenths of a millimetre in twips; read again they are the same.
pub fn in_twips(tenths: i16) -> i32 { let n = i32::from(tenths) * 1440; (n + if n < 0 { -127 } else { 127 }) / 254 }

/// What stands in a `w:pPr` and in a `w:rPr` of a style.
pub fn own(block: &str, words: &str) -> Own {
    let mut own = Own::default();
    let says = &mut own.says;
    for (name, whole) in children(block) {
        let Some(tag) = first(whole) else { continue };
        let itself = |name: &str| said(&tag, name).is_some_and(|on| !matches!(on, "0" | "false" | "off"));
        let room = |name: &str, lines: &str, auto: &str| if itself(auto) { Some(ITSELF) } else { number(&tag, lines).filter(|n| *n > 0.0).map(|n| twips(n * 2.4)).or(number(&tag, name).map(twips)) };
        match name {
            "w:jc" => says.align = super::styles::side(&tag),
            "w:pageBreakBefore" => says.page = Some(on(&tag)),
            "w:contextualSpacing" => says.close = Some(on(&tag)),
            "w:spacing" => {
                (says.above, says.below) = (room("before", "beforeLines", "beforeAutospacing"), room("after", "afterLines", "afterAutospacing"));
                says.line = number(&tag, "line").filter(|n| *n >= 0.0).map(|n| match said(&tag, "lineRule") { Some("exact") => Line::Exact(twips(n)), Some("atLeast") => Line::Least(twips(n)), _ => Line::Part(twips(n / 2.4 + 0.5)) });
            }
            "w:ind" => {
                says.left = number(&tag, "left").or(number(&tag, "start")).map(tenths);
                says.right = number(&tag, "right").or(number(&tag, "end")).map(tenths);
                says.first = number(&tag, "hanging").map(|n| tenths(-n)).or(number(&tag, "firstLine").map(tenths));
            }
            _ => {}
        }
    }
    for (name, whole) in children(words) {
        let Some(tag) = first(whole) else { continue };
        match name {
            "w:rFonts" => own.typeface = typeface(&tag),
            "w:sz" => says.size = size(&tag),
            "w:spacing" => says.apart = apart(&tag),
            "w:b" => says.bold = Some(on(&tag)),
            "w:i" => says.italic = Some(on(&tag)),
            "w:u" => says.underlined = Some(on(&tag) && said(&tag, "val").is_some()),
            "w:caps" => says.capitals = Some(on(&tag)),
            "w:smallCaps" => says.small = Some(on(&tag)),
            "w:color" => says.colour = Some(crate::office::colour(&format!("#{}", said(&tag, "val").unwrap_or(""))).unwrap_or([0; 3])),
            _ => {}
        }
    }
    own
}

/// An element as it is there, with some of what it says said otherwise, or no more.
fn otherwise(of: &Said, name: &str, change: impl FnOnce(&mut Attributes)) -> String {
    let mut own = of.iter().find(|(other, _)| other == name).and_then(|(_, whole)| first(whole)).map(|tag| attributes(&tag)).unwrap_or_default();
    change(&mut own);
    format!("<{name}{}/>", text(&own))
}

/// Another font for words, by its name or by `+` and that of the theme's, or none; that of other scripts stays.
pub fn font(of: &mut Said, typeface: Option<&str>) {
    let mut own = of.iter().find(|(name, _)| name == "w:rFonts").and_then(|(_, whole)| first(whole)).map(|tag| attributes(&tag)).unwrap_or_default();
    match typeface { Some(typeface) => named(&mut own, typeface), None => own.retain(|(name, _)| matches!(name.as_str(), "w:eastAsia" | "w:eastAsiaTheme" | "w:hint")) }
    if own.iter().all(|(name, _)| name == "w:hint") { drop(of, &["w:rFonts"]); } else { put(of, "w:rFonts", &WORDS, format!("<w:rFonts{}/>", text(&own))); }
}
/// The same for a size; only one in half points can be said.
pub fn points(of: &mut Said, size: Option<u16>) { for name in ["w:sz", "w:szCs"] { match size { Some(size) => put(of, name, &WORDS, format!("<{name} w:val=\"{}\"/>", (size + 5) / 10)), None => drop(of, &[name]) } } }
/// How much farther apart letters are, in 20ths of a point; said of words.
pub fn apart(tag: &Tag) -> Option<i16> { number(tag, "val").map(|n| (n + if n < 0.0 { -0.5 } else { 0.5 }).clamp(-32_000.0, 32_000.0) as i16) }
pub fn spaced(of: &mut Said, apart: i16) { put(of, "w:spacing", &WORDS, format!("<w:spacing w:val=\"{apart}\"/>")); }
fn named(own: &mut Attributes, typeface: &str) {
    for (name, theme) in [("w:ascii", "w:asciiTheme"), ("w:hAnsi", "w:hAnsiTheme"), ("w:cs", "w:cstheme")] {
        own.retain(|(other, _)| other != name && other != theme);
        match typeface.strip_prefix('+') { Some(font) => own.push((theme.into(), if name == "w:cs" { font.replace("HAnsi", "Bidi") } else { font.into() })), None => own.push((name.into(), escaped(typeface))) }
    }
}

/// A style, all of its element, with more said in it.
fn styled(whole: &str, more: &Put) -> String {
    let Some(tag) = first(whole) else { return whole.into() };
    let (mut style, says) = (told(inside(whole)), &more.says);
    let of = |style: &Said, name: &str| told(style.iter().find(|(other, _)| other == name).map_or("", |(_, whole)| inside(whole)));
    let (mut block, mut words) = (of(&style, "w:pPr"), of(&style, "w:rPr"));
    said_of(&mut block, says);
    if let Some(place) = more.place { placed(&mut block, place); }
    if let Some(bold) = says.bold { for name in ["w:b", "w:bCs"] { switch(&mut words, &WORDS, name, bold); } }
    if let Some(italic) = says.italic { for name in ["w:i", "w:iCs"] { switch(&mut words, &WORDS, name, italic); } }
    if let Some(on) = says.underlined { put(&mut words, "w:u", &WORDS, format!("<w:u w:val=\"{}\"/>", if on { "single" } else { "none" })); }
    for (on, name) in [(says.capitals, "w:caps"), (says.small, "w:smallCaps")] { if let Some(on) = on { switch(&mut words, &WORDS, name, on); } }
    if says.font.is_some() {
        let whole = otherwise(&words, "w:rFonts", |own| named(own, &more.typeface));
        put(&mut words, "w:rFonts", &WORDS, whole);
    }
    if says.size.is_some() { points(&mut words, says.size); }
    if let Some(apart) = says.apart { spaced(&mut words, apart); }
    if let Some(ink) = says.colour { let [r, g, b] = ink; put(&mut words, "w:color", &WORDS, if ink == [0; 3] { "<w:color w:val=\"auto\"/>".into() } else { format!("<w:color w:val=\"{r:02X}{g:02X}{b:02X}\"/>") }); }
    const ORDER: [&str; 22] = ["w:name", "w:aliases", "w:basedOn", "w:next", "w:link", "w:autoRedefine", "w:hidden", "w:uiPriority", "w:semiHidden", "w:unhideWhenUsed", "w:qFormat", "w:locked", "w:personal", "w:personalCompose", "w:personalReply", "w:rsid", "w:pPr", "w:rPr", "w:tblPr", "w:trPr", "w:tcPr", "w:tblStylePr"];
    for (name, all) in [("w:pPr", &block), ("w:rPr", &words)] { if all.is_empty() { drop(&mut style, &[name]); } else { put(&mut style, name, &ORDER, format!("<{name}>{}</{name}>", joined(all))); } }
    format!("<w:style{}>{}</w:style>", text(&attributes(&tag)), joined(&style))
}

fn switch(of: &mut Said, order: &[&str], name: &str, on: bool) { put(of, name, order, format!("<{name}{}/>", if on { "" } else { " w:val=\"0\"" })); }

/// The list a paragraph is of, and the level; or that it is of none.
pub fn placed(block: &mut Said, place: Option<(u32, usize)>) { let (list, level) = place.unwrap_or_default(); put(block, "w:numPr", &PARAGRAPH, format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>")); }

/// Room, lines, indents and sides said in a `w:pPr`, and whether it begins a page.
pub fn said_of(block: &mut Said, says: &Says) {
    for (name, on) in [("w:pageBreakBefore", says.page), ("w:contextualSpacing", says.close)] { if let Some(on) = on { switch(block, &PARAGRAPH, name, on); } }
    let set = |own: &mut Attributes, name: &str, value: String| crate::office::xml::put(own, name, &value);
    let without = |own: &mut Attributes, names: &[&str]| own.retain(|(name, _)| !names.contains(&name.as_str()));
    if (says.above, says.below, says.line) != (None, None, None) {
        let whole = otherwise(block, "w:spacing", |own| {
            if let Some(above) = says.above { without(own, &["w:beforeLines", "w:beforeAutospacing"]); set(own, "w:before", above.to_string()); }
            if let Some(below) = says.below { without(own, &["w:afterLines", "w:afterAutospacing"]); set(own, "w:after", below.to_string()); }
            if let Some(line) = says.line { let (n, rule) = match line { Line::Part(part) => ((u32::from(part) * 240 + 50) / 100, "auto"), Line::Least(high) => (high.into(), "atLeast"), Line::Exact(high) => (high.into(), "exact") }; set(own, "w:line", n.to_string()); set(own, "w:lineRule", rule.into()); }
        });
        put(block, "w:spacing", &PARAGRAPH, whole);
    }
    if (says.left, says.right, says.first) != (None, None, None) {
        let whole = otherwise(block, "w:ind", |own| {
            // What is said in letters would come before it.
            for (name, other, letters, said) in [("w:left", "w:start", ["w:leftChars", "w:startChars"], says.left), ("w:right", "w:end", ["w:rightChars", "w:endChars"], says.right)] {
                let Some(said) = said else { continue };
                without(own, &letters);
                let name = if value(own, other).is_some() { other } else { name };
                set(own, name, in_twips(said).to_string());
            }
            if let Some(first) = says.first { without(own, &["w:firstLine", "w:hanging", "w:firstLineChars", "w:hangingChars"]); let n = in_twips(first); set(own, if n < 0 { "w:hanging" } else { "w:firstLine" }, n.abs().to_string()); }
        });
        put(block, "w:ind", &PARAGRAPH, whole);
    }
    if let Some(align) = says.align { put(block, "w:jc", &PARAGRAPH, format!("<w:jc w:val=\"{}\"/>", match align { Align::Own | Align::Left => "left", Align::Centre => "center", Align::Right => "right", Align::Both => "both" })); }
}
/// What of it is said there is said no more; `gone`: that.
pub fn unsaid(block: &mut Said, gone: &Says) {
    let mut without = |element: &str, names: &[(bool, &[&str])]| {
        if !names.iter().any(|(gone, _)| *gone) || !block.iter().any(|(name, _)| name == element) { return; }
        let whole = otherwise(block, element, |own| own.retain(|(name, _)| !names.iter().any(|(gone, names)| *gone && names.contains(&name.as_str()))));
        if first(&whole).is_some_and(|tag| attributes(&tag).is_empty()) { drop(block, &[element]); } else { put(block, element, &PARAGRAPH, whole); }
    };
    without("w:spacing", &[(gone.above.is_some(), &["w:before", "w:beforeLines", "w:beforeAutospacing"]), (gone.below.is_some(), &["w:after", "w:afterLines", "w:afterAutospacing"]), (gone.line.is_some(), &["w:line", "w:lineRule"])]);
    without("w:ind", &[(gone.left.is_some(), &["w:left", "w:start", "w:leftChars", "w:startChars"]), (gone.right.is_some(), &["w:right", "w:end", "w:rightChars", "w:endChars"]), (gone.first.is_some(), &["w:firstLine", "w:hanging", "w:firstLineChars", "w:hangingChars"])]);
    if gone.close.is_some() { drop(block, &["w:contextualSpacing"]); }
    if gone.align.is_some() { drop(block, &["w:jc"]); }
    if gone.page.is_some() { drop(block, &["w:pageBreakBefore"]); }
    if gone.size.is_some() { large(block, None); }
}
/// The size of the letters at a paragraph's end, which is that of one without words.
pub fn large(block: &mut Said, size: Option<u16>) {
    let mut words = told(block.iter().find(|(name, _)| name == "w:rPr").map_or("", |(_, whole)| inside(whole)));
    points(&mut words, size);
    if words.is_empty() { drop(block, &["w:rPr"]); } else { put(block, "w:rPr", &PARAGRAPH, format!("<w:rPr>{}</w:rPr>", joined(&words))); }
}

/// The styles of a file with more said in some of them.
pub fn restyled(xml: &str, puts: &Puts) -> String {
    let (mut out, mut from, mut reader) = (String::with_capacity(xml.len()), 0, Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if tag.name != b"w:style" { continue; }
        let begins = reader.start;
        if !tag.empty { past(&mut reader, tag.name); }
        if !matches!(said(&tag, "type"), None | Some("paragraph")) { continue; }
        let Some(more) = puts.get(&owned(&tag, "styleId")) else { continue };
        out.extend([&xml[from..begins], &styled(&xml[begins..reader.at()], more)]);
        from = reader.at();
    }
    out.push_str(&xml[from..]);
    out
}
