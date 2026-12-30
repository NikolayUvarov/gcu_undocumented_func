//! Cells' looks as OpenDocument keeps them (ODF 1.3 part 3, 16.2, 20; 259-APP-0293): attributes of a style's text, cell and
//! paragraph, each taken from the style itself or else from the one it is made from.
//!
//! What `calc` cannot show it keeps and writes again: fonts and their sizes, borders, lines under a text and more.
use crate::face::{covers, Face, Kept, Side, LINE, LINES, PARTS};
use crate::number_styles::escape;
use crate::rules::Paint;
use crate::xml::{local, Tag};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of { Cell, Paragraph, Text }

/// What a user is told of an attribute that is kept and not shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told { Nothing, Fonts, Borders, Lines, Wrapped, Turned, Height }

/// The attributes kept, in the order they are written: one for all sides before those for one of them.
const KEPT: [(Of, &str, Told); 63] = [
    (Of::Cell, "fo:border", Told::Nothing), (Of::Cell, "fo:border-top", Told::Nothing), (Of::Cell, "fo:border-bottom", Told::Nothing), (Of::Cell, "fo:border-left", Told::Nothing), (Of::Cell, "fo:border-right", Told::Nothing),
    (Of::Cell, "style:border-line-width", Told::Nothing), (Of::Cell, "style:border-line-width-top", Told::Nothing), (Of::Cell, "style:border-line-width-bottom", Told::Nothing), (Of::Cell, "style:border-line-width-left", Told::Nothing), (Of::Cell, "style:border-line-width-right", Told::Nothing),
    (Of::Cell, "fo:padding", Told::Nothing), (Of::Cell, "fo:padding-top", Told::Nothing), (Of::Cell, "fo:padding-bottom", Told::Nothing), (Of::Cell, "fo:padding-left", Told::Nothing), (Of::Cell, "fo:padding-right", Told::Nothing),
    (Of::Cell, "style:diagonal-bl-tr", Told::Borders), (Of::Cell, "style:diagonal-tl-br", Told::Borders), (Of::Cell, "style:shadow", Told::Nothing),
    (Of::Cell, "style:vertical-align", Told::Height), (Of::Cell, "fo:wrap-option", Told::Wrapped), (Of::Cell, "style:shrink-to-fit", Told::Nothing), (Of::Cell, "style:direction", Told::Turned), (Of::Cell, "style:rotation-angle", Told::Turned), (Of::Cell, "style:rotation-align", Told::Nothing),
    (Of::Cell, "style:cell-protect", Told::Nothing), (Of::Cell, "style:print-content", Told::Nothing), (Of::Cell, "style:repeat-content", Told::Nothing), (Of::Cell, "style:decimal-places", Told::Nothing),
    (Of::Paragraph, "fo:margin-left", Told::Nothing), (Of::Paragraph, "style:writing-mode", Told::Nothing),
    (Of::Text, "fo:font-family", Told::Fonts), (Of::Text, "style:font-family-generic", Told::Nothing), (Of::Text, "style:font-pitch", Told::Nothing), (Of::Text, "fo:font-size", Told::Fonts),
    (Of::Text, "style:font-family-asian", Told::Nothing), (Of::Text, "style:font-family-generic-asian", Told::Nothing), (Of::Text, "style:font-pitch-asian", Told::Nothing), (Of::Text, "style:font-size-asian", Told::Nothing),
    (Of::Text, "style:font-family-complex", Told::Nothing), (Of::Text, "style:font-family-generic-complex", Told::Nothing), (Of::Text, "style:font-pitch-complex", Told::Nothing), (Of::Text, "style:font-size-complex", Told::Nothing),
    (Of::Text, "style:text-underline-style", Told::Lines), (Of::Text, "style:text-underline-type", Told::Nothing), (Of::Text, "style:text-underline-width", Told::Nothing), (Of::Text, "style:text-underline-color", Told::Nothing), (Of::Text, "style:text-underline-mode", Told::Nothing),
    (Of::Text, "style:text-overline-style", Told::Lines), (Of::Text, "style:text-overline-type", Told::Nothing), (Of::Text, "style:text-overline-width", Told::Nothing), (Of::Text, "style:text-overline-color", Told::Nothing), (Of::Text, "style:text-overline-mode", Told::Nothing),
    (Of::Text, "style:text-line-through-style", Told::Lines), (Of::Text, "style:text-line-through-type", Told::Nothing), (Of::Text, "style:text-line-through-width", Told::Nothing), (Of::Text, "style:text-line-through-color", Told::Nothing), (Of::Text, "style:text-line-through-mode", Told::Nothing),
    (Of::Text, "style:text-emphasize", Told::Nothing), (Of::Text, "style:font-relief", Told::Nothing), (Of::Text, "style:text-outline", Told::Nothing), (Of::Text, "fo:text-shadow", Told::Nothing), (Of::Text, "style:text-position", Told::Nothing), (Of::Text, "fo:letter-spacing", Told::Nothing),
];
/// Those that are shown, by their names in a style's attributes.
const SHOWN: [(Of, &str); 7] = [(Of::Text, "font-weight"), (Of::Text, "font-style"), (Of::Text, "color"), (Of::Text, "use-window-font-color"), (Of::Cell, "background-color"), (Of::Cell, "text-align-source"), (Of::Paragraph, "text-align")];
/// A longer value is none of a look.
const LONGEST: usize = 200;

fn plain(name: &str) -> &str { name.split_once(':').map_or(name, |(_, name)| name) }
/// Whether a look may have what this number stands for.
pub(crate) fn is_kept(at: u8) -> bool { (at as usize) < KEPT.len() }
fn number(of: Of, name: &str) -> Option<u8> { KEPT.iter().position(|(other, kept, _)| *other == of && plain(kept) == name).map(|at| at as u8) }

/// What a style says itself, by an attribute's name without its prefix.
#[derive(Clone, Debug, Default)]
pub struct Says(BTreeMap<&'static str, String>);

/// What is kept under an attribute's name, given without its prefix.
pub(crate) fn kept_of<'a>(kept: &'a Kept, name: &str) -> Option<&'a str> { kept.iter().find(|(at, _)| plain(KEPT[*at as usize].1) == name).map(|(_, value)| &**value) }

/// The fonts a file names, each with its attributes for a style.
#[derive(Debug, Default)]
pub struct Fonts(BTreeMap<String, Vec<(&'static str, String)>>);
impl Fonts {
    /// `style:font-face`.
    pub fn add(&mut self, tag: &Tag) {
        let own = |name: &str| Some(crate::package::owned(tag, name)).filter(|value| !value.is_empty() && value.len() <= LONGEST);
        let Some(family) = own("font-family") else { return };
        let more = [("font-family-generic", own("font-family-generic")), ("font-pitch", own("font-pitch"))];
        self.0.insert(crate::package::owned(tag, "name"), core::iter::once(("font-family", family)).chain(more.into_iter().filter_map(|(name, value)| Some((name, value?)))).collect());
    }
}

// Attributes a nearer style has in place of this one.
fn covered(name: &str) -> &'static str {
    match name {
        "border-top" | "border-bottom" | "border-left" | "border-right" => "border",
        "border-line-width-top" | "border-line-width-bottom" | "border-line-width-left" | "border-line-width-right" => "border-line-width",
        "padding-top" | "padding-bottom" | "padding-left" | "padding-right" => "padding",
        "color" => "use-window-font-color", "use-window-font-color" => "color",
        "font-family-generic" | "font-pitch" => "font-family", "font-family-generic-asian" | "font-pitch-asian" => "font-family-asian", "font-family-generic-complex" | "font-pitch-complex" => "font-family-complex",
        _ => "",
    }
}

impl Says {
    /// An attribute that another kind of file says in its own way.
    pub fn say(&mut self, name: &'static str, value: &str) { self.0.insert(name, value.into()); }

    /// Takes in one of a style's elements of attributes.
    pub fn add(&mut self, tag: &Tag, fonts: &Fonts) {
        let of = match local(tag.name) { b"table-cell-properties" => Of::Cell, b"paragraph-properties" => Of::Paragraph, _ => Of::Text };
        for (name, _) in tag.attributes() {
            let Ok(name) = core::str::from_utf8(local(name)) else { continue };
            let known = SHOWN.iter().find(|(other, shown)| *other == of && *shown == name).map(|(_, shown)| *shown).or_else(|| number(of, name).map(|at| plain(KEPT[at as usize].1)));
            let value = crate::package::owned(tag, name);
            if let Some(known) = known.filter(|_| value.len() <= LONGEST) { self.0.insert(known, value); }
            // A font is named by its place in the file, which may be another one's in ours.
            for (from, to) in [("font-name", ""), ("font-name-asian", "-asian"), ("font-name-complex", "-complex")] {
                if of != Of::Text || name != from { continue; }
                for (name, value) in fonts.0.get(&crate::package::owned(tag, name)).into_iter().flatten() {
                    if let Some(at) = number(Of::Text, &format!("{}{}", name, to)) { self.0.insert(plain(KEPT[at as usize].1), value.clone()); }
                }
            }
        }
    }

    /// What the style this one is made from says, where this one says nothing.
    pub fn after(&mut self, parent: &Self) {
        let own: Vec<_> = parent.0.iter().filter(|(name, _)| !self.0.contains_key(*name) && !self.0.contains_key(covered(name))).map(|(name, value)| (*name, value.clone())).collect();
        self.0.extend(own);
    }

    /// What is kept beside a look: of a file's usual cell all of it, of others what is not as there.
    pub fn kept(&self, usual: Option<&Kept>) -> Kept {
        let mut kept = Kept::new();
        for (at, (_, name, _)) in KEPT.iter().enumerate() {
            let Some(value) = self.0.get(plain(name)) else { continue };
            let is_usual = match usual.and_then(|usual| usual.iter().find(|(other, _)| *other as usize == at)) {
                Some((_, other)) => **other == **value,
                // None at all is something where the usual cell has it at some of its sides.
                None => is_nothing(plain(name), value) && !usual.is_some_and(|usual| usual.iter().any(|(other, _)| covers(at as u8, *other))),
            };
            if !is_usual { kept.push((at as u8, Rc::from(value.as_str()))); }
        }
        kept
    }

    /// Has it say what it leaves unsaid but the usual cell says: that there is none of it.
    pub fn whole(&mut self, usual: &Kept) {
        for name in usual.iter().map(|(at, _)| plain(KEPT[*at as usize].1)) {
            if !self.0.contains_key(name) && !self.0.contains_key(covered(name)) { if let Some(none) = nothing(name) { self.say(name, none); } }
        }
    }

    pub fn face(&self, usual: &Kept) -> Face { Face { kept: self.kept(Some(usual)), ..self.paint("", None).over(&Face::default()) } }

    /// Only what the style says, for cells that look so by a condition.
    pub fn paint(&self, name: &str, format: Option<Rc<str>>) -> Paint {
        let says = |name: &str| self.0.get(name).map(String::as_str);
        let colour = |name: &str| says(name).map(|value| u32::from_str_radix(value.strip_prefix('#').filter(|digits| digits.len() == 6)?, 16).ok());
        // The place is the value's own where the style does not say that it is the paragraph's.
        let side = if says("text-align-source") == Some("value-type") { Some(Side::Usual) } else { match says("text-align") { Some("start" | "left") => Some(Side::Left), Some("center") => Some(Side::Middle), Some("end" | "right") => Some(Side::Right), _ => None } };
        Paint {
            name: name.into(), format, bold: says("font-weight").map(|weight| weight == "bold" || weight.parse().is_ok_and(|weight: u32| weight >= 600)), slanted: says("font-style").map(|style| matches!(style, "italic" | "oblique")),
            side, ink: if says("use-window-font-color") == Some("true") { Some(None) } else { colour("color") }, ground: colour("background-color"),
            kept: KEPT.iter().enumerate().filter_map(|(at, (_, name, _))| Some((at as u8, Rc::from(self.0.get(plain(name))?.as_str())))).collect(),
            then: Default::default(),
        }
    }
}

// What says that a cell has none of it.
fn nothing(name: &str) -> Option<&'static str> {
    Some(match name {
        "wrap-option" => "no-wrap", "vertical-align" => "automatic", "direction" => "ltr", "shrink-to-fit" | "repeat-content" | "text-outline" => "false", "rotation-angle" => "0", "margin-left" => "0in", "cell-protect" => "protected", "writing-mode" => "page",
        "border" | "border-top" | "border-bottom" | "border-left" | "border-right" | "diagonal-bl-tr" | "diagonal-tl-br" | "text-underline-style" | "text-line-through-style" | "text-shadow" => "none", "text-position" => "0% 100%",
        _ => return None,
    })
}

// Values that say what a cell is without them.
fn is_nothing(name: &str, value: &str) -> bool {
    match name {
        "rotation-angle" | "margin-left" => value.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse() == Ok(0.0f64),
        "wrap-option" => value == "no-wrap", "vertical-align" => value == "automatic", "direction" => value == "ltr", "shrink-to-fit" | "repeat-content" | "text-outline" => value == "false",
        "cell-protect" => value == "protected", "print-content" => value == "true", "writing-mode" => value == "page",
        "diagonal-bl-tr" | "diagonal-tl-br" | "shadow" | "border" | "text-underline-style" | "text-overline-style" | "text-line-through-style" | "text-emphasize" | "font-relief" | "text-shadow" => value == "none",
        "letter-spacing" => value == "normal",
        _ => false,
    }
}

fn has_line(value: &str) -> bool { value != "none" && value != "hidden" && !value.starts_with("0 ") && !value.is_empty() }

// --- Lines around a cell (259-APP-0306) ---

/// A side of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Above, Below, Left, Right }
pub const EDGES: [Edge; 4] = [Edge::Above, Edge::Below, Edge::Left, Edge::Right];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind { Broken, Thin, Thick, Double }
/// A line as a screen of characters can show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Line { pub kind: Kind, pub colour: u32 }

/// The lines offered: a name, and what a file says without the colour, as LibreOffice writes it.
pub const LINES_OFFERED: [(&str, &str); 6] = [("thin", "0.74pt solid"), ("medium", "1.76pt solid"), ("thick", "2.49pt solid"), ("double", "1.76pt double-thin"), ("dashed", "0.74pt fine-dashed"), ("dotted", "0.74pt dotted")];
const DOUBLE_PARTS: &str = "0.0071in 0.0102in 0.0071in";

impl Line {
    // Its width, its kind and its colour stand in any order.
    fn of(value: &str) -> Option<Self> {
        if !has_line(value) { return None; }
        let mut line = Self { kind: Kind::Thin, colour: 0 };
        for word in value.split_whitespace() {
            if let Some(colour) = word.strip_prefix('#') { line.colour = u32::from_str_radix(colour, 16).unwrap_or(0) & 0xFF_FFFF; }
            else if word.starts_with(|c: char| c.is_ascii_digit() || c == '.') { let width = crate::xlsx_styles::points(word).unwrap_or(0.74); if width <= 0.0 { return None; } if width >= 1.4 && line.kind == Kind::Thin { line.kind = Kind::Thick; } }
            else { match word { "solid" | "thin" | "groove" | "ridge" | "inset" | "outset" => {} "medium" | "thick" => line.kind = Kind::Thick, word if word.contains("dash") || word.contains("dot") => line.kind = Kind::Broken, _ => line.kind = Kind::Double } }
        }
        Some(line)
    }
}

// What is kept for one side, by the cell itself or else by the usual one: the line, or the width of its parts.
fn at_edge<'a>(kept: &'a Kept, usual: &'a Kept, edge: Edge, first: u8) -> Option<&'a Rc<str>> {
    [kept, usual].into_iter().find_map(|kept| [first + 1 + edge as u8, first].into_iter().find_map(|at| kept.iter().find(|(other, _)| *other == at)).map(|(_, value)| value))
}

/// The line at a side of a cell; `usual`: what is kept of the usual one.
pub fn line_at(face: &Face, usual: &Kept, edge: Edge) -> Option<Line> {
    if face.kept.is_empty() && usual.is_empty() { return None; }
    at_edge(&face.kept, usual, edge, LINE).and_then(|value| Line::of(value))
}

/// Where a cell has lines, in words.
pub fn lines_in_words(face: &Face, usual: &Kept) -> String {
    let sides: Vec<&str> = EDGES.into_iter().zip(["above", "below", "left", "right"]).filter(|(edge, _)| line_at(face, usual, *edge).is_some()).map(|(_, name)| name).collect();
    match sides.len() { 0 => String::new(), 4 => "lines around".into(), 1 => format!("a line {}", sides[0]), last => format!("lines {} and {}", sides[..last - 1].join(", "), sides[last - 1]) }
}

/// Gives sides of a cell another line, or none.
pub fn set_lines(kept: &mut Kept, usual: &Kept, edges: &[Edge], line: Option<&str>) {
    // Every side as it is to be, then as a file says it: all in one if they are alike.
    let sides = EDGES.map(|edge| {
        if edges.contains(&edge) { return line.map(|line| (Rc::from(line), line.contains("double").then(|| Rc::from(DOUBLE_PARTS)))); }
        at_edge(kept, usual, edge, LINE).filter(|value| has_line(value)).map(|value| (value.clone(), at_edge(kept, usual, edge, PARTS).cloned()))
    });
    kept.retain(|(at, _)| !LINES.contains(at));
    let had = usual.iter().any(|(at, value)| *at < PARTS && has_line(value));
    let mut say = |at: u8, side: &Option<(Rc<str>, Option<Rc<str>>)>| match side {
        Some((line, parts)) => { kept.push((LINE + at, line.clone())); if let Some(parts) = parts { kept.push((PARTS + at, parts.clone())); } }
        None => if had { kept.push((LINE + at, Rc::from("none"))); },
    };
    if sides.iter().all(|side| *side == sides[0]) { say(0, &sides[0]); } else { for (at, side) in sides.iter().enumerate() { say(at as u8 + 1, side); } }
    kept.sort_by_key(|(at, _)| *at);
}


/// What is kept of the looks and not shown, in words.
pub fn kept_in_words<'a>(faces: impl Iterator<Item = &'a Face>) -> Vec<&'static str> {
    let mut found = Vec::new();
    for (at, value) in faces.flat_map(|face| &face.kept) {
        let told = KEPT[*at as usize].2;
        if told != Told::Nothing && !is_nothing(plain(KEPT[*at as usize].1), value) && (told != Told::Borders || has_line(value)) && !found.contains(&told) { found.push(told); }
    }
    [(Told::Fonts, "fonts and sizes of letters"), (Told::Borders, "lines across cells"), (Told::Lines, "lines under, over and through texts"), (Told::Wrapped, "texts over several lines of a cell"), (Told::Turned, "turned texts"), (Told::Height, "texts high or in the middle of a row")]
        .into_iter().filter(|(told, _)| found.contains(told)).map(|(_, words)| words).collect()
}

/// The elements of a style for cells that look so by a condition: what it says nothing of is the cell's own. It is made
/// from the usual cell's, which looks as `face` and has `usual` kept.
pub fn write_paint(paint: &Paint, face: &Face, usual: &Kept, out: &mut String) {
    // What that one says already is not said again.
    let paint = Paint {
        bold: paint.bold.filter(|&bold| !(bold && face.bold)), slanted: paint.slanted.filter(|&slanted| !(slanted && face.slanted)), side: paint.side.filter(|&side| side == Side::Usual || side != face.side),
        ink: paint.ink.filter(|&ink| ink.is_none() || ink != face.ink), ground: paint.ground.filter(|&ground| ground.is_none() || ground != face.ground), kept: paint.kept.iter().filter(|kept| !usual.contains(kept)).cloned().collect(), ..paint.clone()
    };
    // Where it takes something back, it has to say so.
    let usual = Face { bold: paint.bold == Some(false), slanted: paint.slanted == Some(false), side: if paint.side == Some(Side::Usual) { Side::Left } else { Side::Usual }, ink: (paint.ink == Some(None)).then_some(0), ground: (paint.ground == Some(None)).then_some(0), kept: Kept::new() };
    write(&paint.over(&Face::default()), &paint.kept, &usual, out);
}

/// The elements of a style that looks so, `kept` with it; `usual`: what it is made from, whose look it may have to take back.
pub fn write(face: &Face, kept: &Kept, usual: &Face, out: &mut String) {
    let (mut cell, mut paragraph, mut text) = (String::new(), String::new(), String::new());
    match face.ground { Some(ground) => cell += &format!(" fo:background-color=\"#{:06x}\"", ground), None if usual.ground.is_some() => cell += " fo:background-color=\"transparent\"", None => {} }
    match face.side {
        Side::Usual => if usual.side != Side::Usual { cell += " style:text-align-source=\"value-type\""; },
        side => { cell += " style:text-align-source=\"fix\""; paragraph += &format!(" fo:text-align=\"{}\"", match side { Side::Middle => "center", Side::Right => "end", _ => "start" }); }
    }
    match face.ink { Some(ink) => text += &format!(" fo:color=\"#{:06x}\"", ink), None if usual.ink.is_some() => text += " style:use-window-font-color=\"true\"", None => {} }
    // A style has them once for each of three kinds of scripts.
    for (name, on, was, yes) in [("weight", face.bold, usual.bold, "bold"), ("style", face.slanted, usual.slanted, "italic")] {
        if on || was { let value = if on { yes } else { "normal" }; text += &format!(" fo:font-{}=\"{}\" style:font-{}-asian=\"{}\" style:font-{}-complex=\"{}\"", name, value, name, value, name, value); }
    }
    for (at, value) in kept {
        let (of, name, _) = KEPT[*at as usize];
        *match of { Of::Cell => &mut cell, Of::Paragraph => &mut paragraph, Of::Text => &mut text } += &format!(" {}=\"{}\"", name, escape(value));
    }
    for (name, attributes) in [("table-cell", cell), ("paragraph", paragraph), ("text", text)] { if !attributes.is_empty() { *out += &format!("<style:{}-properties{}/>", name, attributes); } }
}
