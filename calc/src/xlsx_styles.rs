//! Cells' looks in an Office Open XML workbook (ECMA-376 part 1, 18.8; 259-APP-0297): `xl/styles.xml` read into what an
//! OpenDocument file would say of them, so that both kinds of files keep the same, and written from that.
use crate::book::{Book, GENERAL};
use crate::cell_styles::{kept_of, Says};
use crate::face::{Face, Kept, Side};
use crate::format::Format;
use crate::maths;
use crate::number_styles::escape;
use crate::package::{note, owned, said, Left};
use crate::rules::Paint;
use crate::value::Locale;
use crate::xml::{local, Event, Reader, Tag};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// Styles a file has at most.
const MOST: usize = 65_000;
/// The first number of a format of the file's own.
const OWN: u32 = 164;
/// An indent of a text, in inches, as LibreOffice reads it.
const INDENT: f64 = 0.1043;

/// The formats all programs know by number. Those of a date alone depend on the country.
const FORMATS: [(u32, &str); 32] = [
    (1, "0"), (2, "0.00"), (3, "#,##0"), (4, "#,##0.00"), (5, "\"$\"#,##0_);(\"$\"#,##0)"), (6, "\"$\"#,##0_);[Red](\"$\"#,##0)"), (7, "\"$\"#,##0.00_);(\"$\"#,##0.00)"), (8, "\"$\"#,##0.00_);[Red](\"$\"#,##0.00)"),
    (9, "0%"), (10, "0.00%"), (11, "0.00E+00"), (12, "# ?/?"), (13, "# ??/??"), (15, "d-mmm-yy"), (16, "d-mmm"), (17, "mmm-yy"), (18, "h:mm AM/PM"), (19, "h:mm:ss AM/PM"), (20, "h:mm"), (21, "h:mm:ss"),
    (37, "#,##0_);(#,##0)"), (38, "#,##0_);[Red](#,##0)"), (39, "#,##0.00_);(#,##0.00)"), (40, "#,##0.00_);[Red](#,##0.00)"),
    (41, "_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)"), (42, "_(\"$\"* #,##0_);_(\"$\"* \\(#,##0\\);_(\"$\"* \"-\"_);_(@_)"), (43, "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)"), (44, "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)"),
    (45, "mm:ss"), (46, "[h]:mm:ss"), (47, "mm:ss.0"), (48, "##0.0E+0"),
];
/// A date, and a date with its time, by the user's country.
fn dates_of(locale: Locale) -> [(u32, &'static str); 2] { if locale.russian { [(14, "dd.mm.yyyy"), (22, "dd.mm.yyyy h:mm")] } else { [(14, "m/d/yyyy"), (22, "m/d/yyyy h:mm")] } }
fn built_in(id: u32, locale: Locale) -> Option<&'static str> {
    match id { 0 => Some(GENERAL), 49 => Some("@"), 27..=31 | 36 | 50..=54 | 57 | 58 => Some(dates_of(locale)[0].1), 32..=35 | 55 | 56 => Some("h:mm:ss"), _ => dates_of(locale).iter().chain(&FORMATS).find(|(other, _)| *other == id).map(|(_, code)| *code) }
}

/// The colours known by number.
const INDEXED: [u32; 64] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF,
    0x800000, 0x008000, 0x000080, 0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x0066CC, 0xCCCCFF,
    0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF, 0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99,
    0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00, 0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399, 0x333333,
];
/// The colours of a theme where the file has none: Office's of 2007, by their numbers in files.
const THEME: [u32; 12] = [0xFFFFFF, 0x000000, 0xEEECE1, 0x1F497D, 0x4F81BD, 0xC0504D, 0x9BBB59, 0x8064A2, 0x4BACC6, 0xF79646, 0x0000FF, 0x800080];
/// The names of a theme's colours, in the order of those numbers.
const NAMES: [&str; 12] = ["lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

/// How much of a pattern's own colour there is before the colour behind it, in sixteenths.
const PATTERNS: [(&str, u32); 17] = [
    ("darkGray", 12), ("mediumGray", 8), ("lightGray", 4), ("gray125", 2), ("gray0625", 1), ("darkHorizontal", 8), ("darkVertical", 8), ("darkDown", 8), ("darkUp", 8), ("darkGrid", 8), ("darkTrellis", 12),
    ("lightHorizontal", 4), ("lightVertical", 4), ("lightDown", 4), ("lightUp", 4), ("lightGrid", 7), ("lightTrellis", 6),
];
/// The lines around cells, as an OpenDocument file says them.
const LINES: [(&str, f64, &str); 13] = [
    ("hair", 0.06, "solid"), ("thin", 0.74, "solid"), ("medium", 1.76, "solid"), ("thick", 2.49, "solid"), ("double", 1.76, "double-thin"), ("dotted", 0.74, "dotted"), ("dashed", 0.74, "fine-dashed"), ("mediumDashed", 1.76, "dashed"),
    ("dashDot", 0.74, "dash-dot"), ("mediumDashDot", 1.76, "dash-dot"), ("dashDotDot", 0.74, "dash-dot-dot"), ("mediumDashDotDot", 1.76, "dash-dot-dot"), ("slantDashDot", 1.76, "fine-dashed"),
];
const FAMILIES: [(&str, &str); 5] = [("1", "roman"), ("2", "swiss"), ("3", "modern"), ("4", "script"), ("5", "decorative")];

// --- Colours ---

pub(crate) struct Colours { theme: [u32; 12], indexed: [u32; 64] }
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shade { /** That of the program's own texts. */ Usual, Of(u32) }
impl Shade { pub fn or(self, usual: u32) -> u32 { match self { Self::Usual => usual, Self::Of(colour) => colour } } }

impl Colours {
    pub fn new() -> Self { Self { theme: THEME, indexed: INDEXED } }
    /// Takes the colours of `xl/theme/theme1.xml`.
    pub fn theme(&mut self, bytes: &[u8]) {
        let (mut reader, mut now) = (Reader::new(bytes), None);
        while let Some(event) = reader.next() {
            match event {
                Event::Start(tag) => match local(tag.name) {
                    b"srgbClr" | b"sysClr" => if let (Some(at), Some(colour)) = (now, said(&tag, "lastClr").or(said(&tag, "val")).and_then(hex)) { self.theme[at] = colour; now = None; },
                    name => if let Some(at) = NAMES.iter().position(|other| other.as_bytes() == name) { now = Some(at); },
                },
                Event::End(name) if local(name) == b"clrScheme" => return,
                _ => {}
            }
        }
    }
    /// The colour an element of a drawing names, `<a:srgbClr val="C00000"/>` or `<a:schemeClr val="accent1"/>`.
    pub fn drawn(&self, tag: &Tag) -> Option<u32> {
        let name = said(tag, "val")?;
        if local(tag.name) != b"schemeClr" { return hex(said(tag, "lastClr").unwrap_or(name)); }
        let name = match name { "tx1" => "dk1", "bg1" => "lt1", "tx2" => "dk2", "bg2" => "lt2", name => name };
        Some(self.theme[NAMES.iter().position(|other| *other == name)?])
    }
    /// The colour after a change such as `<a:lumMod val="75000"/>`: `by` is 0.75 there.
    pub fn changed(colour: u32, change: &[u8], by: f64) -> u32 {
        let by = by.clamp(0.0, 2.0);
        match change { b"lumMod" => lit(colour, |light| light * by), b"lumOff" => lit(colour, |light| light + by), b"shade" => lit(colour, |light| light * by), b"tint" => lit(colour, |light| 1.0 - (1.0 - light) * by), _ => colour }
    }
    /// The colour an element such as `<fgColor theme="4" tint="0.4"/>` names; None: none.
    pub fn of(&self, tag: &Tag) -> Option<Shade> {
        let tint: f64 = said(tag, "tint").and_then(|tint| tint.parse().ok()).filter(|tint: &f64| tint.abs() <= 1.0).unwrap_or(0.0);
        let number = |name: &str| said(tag, name).and_then(|number| number.parse::<usize>().ok());
        let colour = if let Some(rgb) = said(tag, "rgb") { hex(rgb)? } else if let Some(at) = number("theme") {
            if at == 1 && tint == 0.0 { return Some(Shade::Usual); }
            *self.theme.get(at)?
        } else if let Some(at) = number("indexed") { match at { 64 | 81 => return Some(Shade::Usual), 65 | 80 => 0xFFFFFF, _ => *self.indexed.get(at)? } } else if said(tag, "auto").is_some() { return Some(Shade::Usual); } else { return None };
        Some(Shade::Of(tinted(colour, tint)))
    }
}
// `FFC00000` or `C00000`: what comes before is how much one sees through it, which no program takes notice of.
fn hex(text: &str) -> Option<u32> { let digits = text.get(text.len().checked_sub(6)?..)?; matches!(text.len(), 6 | 8).then(|| u32::from_str_radix(digits, 16).ok())? }

// Lighter by a part of the way to white, or darker by one to black, its hue kept (18.8.19).
fn tinted(colour: u32, tint: f64) -> u32 { if tint == 0.0 { colour } else { lit(colour, |light| if tint < 0.0 { light * (1.0 + tint) } else { light * (1.0 - tint) + tint }) } }
// The colour as light as `to` makes it, its hue kept.
fn lit(colour: u32, to: impl Fn(f64) -> f64) -> u32 {
    let part = |shift: u32| (colour >> shift & 0xFF) as f64 / 255.0;
    let (r, g, b) = (part(16), part(8), part(0));
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let light = (most + least) / 2.0;
    let to = to(light).clamp(0.0, 1.0);
    // The distance of each part from the middle grows with the room there is for it.
    let room = |light: f64| light.min(1.0 - light);
    let by = if room(light) > 0.0 { room(to) / room(light) } else { 0.0 };
    [(r, 16), (g, 8), (b, 0)].iter().fold(0, |all, &(part, shift)| all | (maths::round((to + (part - light) * by).clamp(0.0, 1.0) * 255.0) as u32) << shift)
}
fn mixed(front: u32, behind: u32, sixteenths: u32) -> u32 { [16, 8, 0].iter().fold(0, |all, shift| all | ((front >> shift & 0xFF) * sixteenths + (behind >> shift & 0xFF) * (16 - sixteenths)) / 16 << shift) }

// --- Reading ---

/// What the file's styles say, by their numbers.
pub(crate) struct Looks { /** By a cell's `s`. */ cells: Vec<One>, /** Those of conditions. */ pub paints: Vec<Rc<Paint>>, usual: Kept }
struct One { says: Says, format: Option<Rc<str>>, /** Of what the file has no other way to tell. */ lost: Vec<&'static str>, style: Option<u16> }

#[derive(Default)]
struct Parts { formats: BTreeMap<u32, String>, fonts: Vec<Says>, fills: Vec<Fill>, borders: Vec<Says>, cells: Vec<Xf>, paints: Vec<(Says, Option<Rc<str>>)> }
#[derive(Clone, Default)]
struct Fill { says: Says, /** It is more than one colour. */ mixed: bool }
struct Xf { format: u32, font: usize, fill: usize, border: usize, says: Says, spread: bool }

fn on(tag: &Tag, name: &str) -> bool { said(tag, name).is_none_or(is_true) }
pub(crate) fn is_true(value: &str) -> bool { matches!(value, "1" | "true" | "on") }

/// A format calc can show; None: it cannot.
fn code_of(code: &str) -> Option<Rc<str>> {
    if code.is_empty() || code.eq_ignore_ascii_case(GENERAL) { return Some(GENERAL.into()); }
    if Format::new(code).is_ok() { return Some(code.into()); }
    // A colour by its number has no name.
    let (mut plain, mut rest) = (String::new(), code);
    while let Some(at) = rest.find('[') {
        let end = rest[at..].find(']')? + at + 1;
        plain += &rest[..at];
        if !rest[at + 1..end].trim_start().get(..5).is_some_and(|name| name.eq_ignore_ascii_case("color")) { plain += &rest[at..end]; }
        rest = &rest[end..];
    }
    plain += rest;
    Format::new(&plain).ok().map(|_| plain.as_str().into())
}

impl Looks {
    pub fn read(bytes: &[u8], colours: &mut Colours, locale: Locale) -> Self {
        let mut parts = Parts::default();
        // The numbered colours may be the file's own, which are named after all that use them.
        own_colours(bytes, colours);
        let mut reader = Reader::new(bytes);
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            match local(tag.name) {
                b"numFmt" => if let Some(id) = said(&tag, "numFmtId").and_then(|id| id.parse().ok()) { parts.formats.insert(id, owned(&tag, "formatCode")); },
                b"font" => parts.fonts.push(font(&mut reader, &tag, colours)),
                // The first two are the same in every file, whatever this one has there: nothing, and a pattern.
                b"fill" => { let fill = fill(&mut reader, &tag, colours, false); parts.fills.push(if parts.fills.is_empty() { Fill::default() } else { fill }); }
                b"border" => parts.borders.push(border(&mut reader, &tag, colours)),
                // What named styles look like is said again in those of cells.
                b"cellStyleXfs" | b"cellStyles" => skip(&mut reader, &tag),
                b"xf" => { let xf = xf(&mut reader, &tag); if parts.cells.len() < MOST { parts.cells.push(xf); } }
                b"dxf" => { let paint = dxf(&mut reader, &tag, colours); if parts.paints.len() < MOST { parts.paints.push(paint); } }
                _ => {}
            }
        }
        let Parts { formats, fonts, fills, borders, cells, paints } = parts;
        let mut all: Vec<One> = cells.into_iter().map(|xf| {
            let mut says = xf.says;
            for part in [fonts.get(xf.font), borders.get(xf.border), fills.get(xf.fill).map(|fill| &fill.says)].into_iter().flatten() { says.after(part); }
            let format = match formats.get(&xf.format) { Some(code) => code_of(code), None => Some(built_in(xf.format, locale).unwrap_or(GENERAL).into()) };
            let lost = [(format.is_none(), "formats of numbers"), (fills.get(xf.fill).is_some_and(|fill| fill.mixed), "patterns behind cells, which are one colour here"), (xf.spread, "texts spread over their cells")];
            One { says, format, lost: lost.into_iter().filter(|(is, _)| *is).map(|(_, what)| what).collect(), style: None }
        }).collect();
        if all.is_empty() { all.push(One { says: Says::default(), format: Some(GENERAL.into()), lost: Vec::new(), style: None }); }
        let usual = all[0].says.kept(None);
        for one in &mut all[1..] { one.says.whole(&usual); }
        let paints = paints.into_iter().enumerate().map(|(at, (says, format))| Rc::new(says.paint(&format!("Style {}", at + 1), format))).collect();
        Self { cells: all, paints, usual }
    }
    /// Without `xl/styles.xml` all cells are plain.
    pub fn none() -> Self { Self { cells: Vec::from([One { says: Says::default(), format: Some(GENERAL.into()), lost: Vec::new(), style: None }]), paints: Vec::new(), usual: Kept::new() } }

    /// The look of the first style is that of all cells that have none.
    pub fn begin(&self, book: &mut Book) { book.set_usual(Face { kept: Kept::new(), ..self.cells[0].says.face(&self.usual) }, self.usual.clone()); }

    /// The book's number for the file's style, which is told if some of it is lost.
    pub fn style(&mut self, number: usize, book: &mut Book) -> u16 {
        let number = if number < self.cells.len() { number } else { 0 };
        let one = &mut self.cells[number];
        if let Some(style) = one.style { return style; }
        let face = one.says.face(&self.usual);
        let style = book.style_of(one.format.as_deref().unwrap_or(GENERAL), face).unwrap_or(0);
        one.style = Some(style);
        style
    }
    /// Notes what a cell that has something in it loses with its style.
    pub fn told(&self, number: usize, left: &mut Left) { if let Some(one) = self.cells.get(number) { for what in &one.lost { note(left, what); } } }
}

pub(crate) fn skip(reader: &mut Reader, tag: &Tag) {
    if tag.empty { return; }
    let mut depth = 1;
    while let Some(event) = reader.next() {
        match event { Event::Start(other) if other.name == tag.name && !other.empty => depth += 1, Event::End(name) if name == tag.name => { depth -= 1; if depth == 0 { return; } } _ => {} }
    }
}
/// The next element within the one that has begun; None: it has ended.
pub(crate) fn inner<'a>(reader: &mut Reader<'a>, of: &Tag) -> Option<Tag<'a>> {
    if of.empty { return None; }
    loop { match reader.next()? { Event::Start(tag) => return Some(tag), Event::End(name) if name == of.name => return None, _ => {} } }
}

fn own_colours(bytes: &[u8], colours: &mut Colours) {
    let (mut reader, mut at, mut within) = (Reader::new(bytes), 0, false);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) if local(tag.name) == b"indexedColors" => within = !tag.empty,
            Event::Start(tag) if within && local(tag.name) == b"rgbColor" => { if let (Some(to), Some(colour)) = (colours.indexed.get_mut(at), said(&tag, "rgb").and_then(hex)) { *to = colour; } at += 1; }
            Event::End(name) if local(name) == b"indexedColors" => return,
            _ => {}
        }
    }
}

fn hash(colour: u32) -> String { format!("#{:06x}", colour) }

fn font(reader: &mut Reader, of: &Tag, colours: &Colours) -> Says {
    let mut says = Says::default();
    while let Some(tag) = inner(reader, of) {
        let value = said(&tag, "val");
        match local(tag.name) {
            b"b" => says.say("font-weight", if on(&tag, "val") { "bold" } else { "normal" }),
            b"i" => says.say("font-style", if on(&tag, "val") { "italic" } else { "normal" }),
            b"strike" => if on(&tag, "val") { says.say("text-line-through-style", "solid"); says.say("text-line-through-type", "single"); } else { says.say("text-line-through-style", "none"); },
            b"u" => match value {
                Some("none") => says.say("text-underline-style", "none"),
                _ => {
                    for (name, value) in [("text-underline-style", "solid"), ("text-underline-width", "auto"), ("text-underline-color", "font-color")] { says.say(name, value); }
                    if matches!(value, Some("double" | "doubleAccounting")) { says.say("text-underline-type", "double"); }
                }
            },
            b"vertAlign" => match value { Some("superscript") => says.say("text-position", "super 58%"), Some("subscript") => says.say("text-position", "sub 58%"), _ => {} },
            b"outline" => if on(&tag, "val") { says.say("text-outline", "true"); },
            b"shadow" => if on(&tag, "val") { says.say("text-shadow", "1pt 1pt"); },
            b"sz" => if let Some(size) = value.and_then(|size| size.parse::<f64>().ok()).filter(|size| (1.0..=500.0).contains(size)) { says.say("font-size", &format!("{}pt", size)); },
            b"color" => match colours.of(&tag) { Some(Shade::Usual) => says.say("use-window-font-color", "true"), Some(Shade::Of(colour)) => says.say("color", &hash(colour)), None => {} },
            b"name" => { let name = owned(&tag, "val"); if !name.is_empty() && !name.contains(['\'', '"', ',']) { says.say("font-family", &if name.contains(' ') { format!("'{}'", name) } else { name }); } }
            b"family" => if let Some((_, family)) = FAMILIES.iter().find(|(number, _)| value == Some(number)) { says.say("font-family-generic", family); },
            _ => {}
        }
    }
    says
}

// `paint`: of a condition, whose one colour is the one behind.
fn fill(reader: &mut Reader, of: &Tag, colours: &Colours, paint: bool) -> Fill {
    let (mut pattern, mut front, mut behind, mut stops) = (None, None, None, Vec::new());
    while let Some(tag) = inner(reader, of) {
        match local(tag.name) {
            b"patternFill" => pattern = Some(owned(&tag, "patternType")),
            b"fgColor" => front = colours.of(&tag),
            b"bgColor" => behind = colours.of(&tag),
            b"color" => if let Some(colour) = colours.of(&tag) { stops.push(colour.or(0)); },
            _ => {}
        }
    }
    let mut fill = Fill::default();
    let colour = if !stops.is_empty() {
        fill.mixed = true;
        Some([16, 8, 0].iter().fold(0, |all, shift| all | stops.iter().map(|colour| colour >> shift & 0xFF).sum::<u32>() / (stops.len() as u32) << shift))
    } else {
        match pattern.as_deref() {
            None | Some("none") => None,
            Some("solid" | "") if paint => behind.or(front).map(|colour| colour.or(if behind.is_some() { 0xFFFFFF } else { 0 })),
            Some("") => None,
            Some("solid") => Some(front.map_or(0, |colour| colour.or(0))),
            Some(pattern) => PATTERNS.iter().find(|(name, _)| *name == pattern).map(|(_, share)| { fill.mixed = true; mixed(front.map_or(0, |colour| colour.or(0)), behind.map_or(0xFFFFFF, |colour| colour.or(0xFFFFFF)), *share) }),
        }
    };
    if let Some(colour) = colour { fill.says.say("background-color", &hash(colour)); } else if paint && pattern.as_deref() == Some("none") { fill.says.say("background-color", "transparent"); }
    fill
}

fn border(reader: &mut Reader, of: &Tag, colours: &Colours) -> Says {
    let mut lines: [Option<(usize, u32)>; 5] = [None; 5]; // left, right, top, bottom, across
    let mut now = 0;
    while let Some(tag) = inner(reader, of) {
        let at = match local(tag.name) { b"left" | b"start" => 0, b"right" | b"end" => 1, b"top" => 2, b"bottom" => 3, b"diagonal" => 4, b"color" => { if let (Some(line), Some(colour)) = (&mut lines[now], colours.of(&tag)) { line.1 = colour.or(0); } continue; } _ => { now = 4; continue; } };
        now = at;
        lines[at] = said(&tag, "style").and_then(|style| LINES.iter().position(|(name, ..)| *name == style)).map(|line| (line, 0));
    }
    let mut says = Says::default();
    let mut say = |names: (&'static str, &'static str), (line, colour): (usize, u32)| {
        let (_, width, style) = LINES[line];
        says.say(names.0, &format!("{}pt {} {}", width, style, hash(colour)));
        if style == "double-thin" && !names.1.is_empty() { says.say(names.1, "0.0071in 0.0102in 0.0071in"); }
    };
    match lines {
        [Some(left), Some(right), Some(top), Some(bottom), _] if left == right && left == top && left == bottom => say(("border", "border-line-width"), left),
        _ => for (line, names) in lines.iter().zip([("border-left", "border-line-width-left"), ("border-right", "border-line-width-right"), ("border-top", "border-line-width-top"), ("border-bottom", "border-line-width-bottom")]) { if let Some(line) = line { say(names, *line); } },
    }
    if let Some(line) = lines[4] { for (way, name) in [("diagonalUp", "diagonal-bl-tr"), ("diagonalDown", "diagonal-tl-br")] { if said(of, way).is_some_and(is_true) { say((name, ""), line); } } }
    says
}

// Whether the text is spread over the cell, or over several.
fn alignment(tag: &Tag, says: &mut Says) -> bool {
    let across = said(tag, "horizontal").unwrap_or("general");
    let side = match across { "left" | "fill" => Some("start"), "center" | "centerContinuous" => Some("center"), "right" => Some("end"), _ => None };
    if let Some(side) = side { says.say("text-align-source", "fix"); says.say("text-align", side); } else if said(tag, "horizontal").is_some() { says.say("text-align-source", "value-type"); }
    if across == "fill" { says.say("repeat-content", "true"); }
    let up = said(tag, "vertical");
    if let Some(place) = match up { Some("top") => Some("top"), Some("center") => Some("middle"), Some("bottom") => Some("bottom"), Some("justify" | "distributed") => Some("justify"), _ => None } { says.say("vertical-align", place); }
    // Texts spread over their cells are parted into lines too.
    if said(tag, "wrapText").is_some_and(is_true) || matches!(across, "justify" | "distributed") || matches!(up, Some("justify" | "distributed")) { says.say("wrap-option", "wrap"); }
    if said(tag, "shrinkToFit").is_some_and(is_true) { says.say("shrink-to-fit", "true"); }
    match said(tag, "textRotation").and_then(|angle| angle.parse::<u32>().ok()) {
        Some(255) => says.say("direction", "ttb"),
        Some(angle @ 1..=90) => says.say("rotation-angle", &format!("{}", angle)),
        Some(angle @ 91..=180) => says.say("rotation-angle", &format!("{}", 450 - angle)),
        _ => {}
    }
    if let Some(steps @ 1..=250) = said(tag, "indent").and_then(|steps| steps.parse::<u32>().ok()) { says.say("margin-left", &format!("{}in", maths::round(steps as f64 * INDENT * 1e4) / 1e4)); }
    match said(tag, "readingOrder") { Some("1") => says.say("writing-mode", "lr-tb"), Some("2") => says.say("writing-mode", "rl-tb"), _ => {} }
    matches!(across, "justify" | "distributed" | "centerContinuous")
}
fn protection(tag: &Tag, says: &mut Says) {
    let (locked, hidden) = (on(tag, "locked"), said(tag, "hidden").is_some_and(is_true));
    if let Some(value) = match (locked, hidden) { (true, false) => None, (true, true) => Some("protected formula-hidden"), (false, true) => Some("formula-hidden"), (false, false) => Some("none") } { says.say("cell-protect", value); }
}

fn xf(reader: &mut Reader, of: &Tag) -> Xf {
    let number = |name: &str| said(of, name).and_then(|number| number.parse::<u32>().ok()).unwrap_or(0);
    let mut xf = Xf { format: number("numFmtId"), font: number("fontId") as usize, fill: number("fillId") as usize, border: number("borderId") as usize, says: Says::default(), spread: false };
    while let Some(tag) = inner(reader, of) { match local(tag.name) { b"alignment" => xf.spread = alignment(&tag, &mut xf.says), b"protection" => protection(&tag, &mut xf.says), _ => {} } }
    xf
}

fn dxf(reader: &mut Reader, of: &Tag, colours: &Colours) -> (Says, Option<Rc<str>>) {
    let (mut says, mut format) = (Says::default(), None);
    while let Some(tag) = inner(reader, of) {
        let part = match local(tag.name) {
            b"font" => font(reader, &tag, colours), b"fill" => fill(reader, &tag, colours, true).says, b"border" => border(reader, &tag, colours),
            b"numFmt" => { format = code_of(&owned(&tag, "formatCode")).filter(|code| **code != *GENERAL); continue; }
            b"alignment" => { alignment(&tag, &mut says); continue; }
            b"protection" => { protection(&tag, &mut says); continue; }
            _ => continue,
        };
        says.after(&part);
    }
    (says, format)
}

/// The look of a rule that is told with the rule.
pub(crate) fn paint(reader: &mut Reader, of: &Tag, colours: &Colours) -> Paint { let (says, format) = dxf(reader, of, colours); says.paint("", format) }

// --- Writing ---

/// Parts of `xl/styles.xml` that styles share, each once.
#[derive(Default)]
struct Table { all: Vec<String>, by: BTreeMap<String, usize> }
impl Table {
    fn of(&mut self, part: String) -> usize {
        if let Some(at) = self.by.get(&part) { return *at; }
        self.by.insert(part.clone(), self.all.len());
        self.all.push(part);
        self.all.len() - 1
    }
    fn write(&self, name: &str, out: &mut String) { if self.all.is_empty() { return; } *out += &format!("<{} count=\"{}\">", name, self.all.len()); for part in &self.all { *out += part; } *out += &format!("</{}>", name); }
}

/// The styles of a book as its file has them; the numbers of the book's own are the file's.
pub(crate) struct Written { formats: Vec<String>, paints: Table }
impl Written {
    pub fn new() -> Self { Self { formats: Vec::new(), paints: Table::default() } }
    fn format(&mut self, code: &str, locale: Locale) -> u32 {
        if code == GENERAL { return 0; }
        if code == "@" { return 49; }
        if let Some((id, _)) = dates_of(locale).iter().chain(&FORMATS).find(|(_, other)| *other == code) { return *id; }
        let at = self.formats.iter().position(|other| other == code).unwrap_or_else(|| { self.formats.push(code.into()); self.formats.len() - 1 });
        OWN + at as u32
    }
    /// The number of the look cells have by a condition.
    pub fn paint(&mut self, paint: &Paint, locale: Locale) -> usize {
        let said = |name: &str| kept_of(&paint.kept, name);
        let mut out = String::from("<dxf>");
        let font = font_of(paint.bold, paint.slanted, paint.ink, &said);
        if !font.is_empty() { out += &format!("<font>{}</font>", font); }
        if let Some(code) = &paint.format { out += &format!("<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>", self.format(code, locale), escape(code)); }
        match paint.ground { Some(Some(ground)) => out += &format!("<fill><patternFill><bgColor rgb=\"FF{:06X}\"/></patternFill></fill>", ground), Some(None) => out += "<fill><patternFill patternType=\"none\"/></fill>", None => {} }
        out += &alignment_of(paint.side, &said);
        let border = border_of(&said, true);
        if border != NO_BORDER { out += &border; }
        out += &protection_of(&said);
        out += "</dxf>";
        self.paints.of(out)
    }
    /// `xl/styles.xml`, after all that name a look by a condition.
    pub fn document(mut self, book: &Book) -> String {
        let (mut fonts, mut fills, mut borders) = (Table::default(), Table::default(), Table::default());
        // These two are there in every file, by their numbers.
        for fill in ["none", "gray125"] { fills.of(format!("<fill><patternFill patternType=\"{}\"/></fill>", fill)); }
        let usual = &book.usual;
        let (mut cells, mut first) = (String::new(), String::new());
        for (number, style) in book.styles().iter().enumerate() {
            let face = &style.face;
            // One of all four sides goes for each of them, unless the cell has its own.
            let side = |kept: &Kept, name: &str| kept_of(kept, name).or_else(|| name.starts_with("border-").then(|| kept_of(kept, "border"))?).map(String::from);
            let own = |name: &str| side(&face.kept, name).or_else(|| side(usual, name));
            let said: &dyn Fn(&str) -> Option<String> = &own;
            // Only what is there is said of a cell.
            let mut font = font_with(face.bold.then_some(true), face.slanted.then_some(true), face.ink.map(Some), &|name| said(name).filter(|value| !matches!(value.as_str(), "none" | "false")));
            if said("font-size").is_none() { font += "<sz val=\"11\"/>"; }
            if said("font-family").is_none() { font += "<name val=\"Calibri\"/><family val=\"2\"/>"; }
            let font = fonts.of(format!("<font>{}</font>", font));
            let fill = match face.ground { Some(ground) => fills.of(format!("<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{:06X}\"/><bgColor indexed=\"64\"/></patternFill></fill>", ground)), None => 0 };
            let border = borders.of(border_with(said, false));
            let format = self.format(&style.format, book.locale);
            let (alignment, protection) = (alignment_with(Some(face.side).filter(|side| *side != Side::Usual), said), protection_with(said));
            let parts = format!("<xf numFmtId=\"{}\" fontId=\"{}\" fillId=\"{}\" borderId=\"{}\"", format, font, fill, border);
            let inside = |more: &str| if alignment.is_empty() && protection.is_empty() { format!("{}/>", more) } else { format!("{}>{}{}</xf>", more, alignment, protection) };
            // The usual look is that of the style named Normal too.
            if number == 0 { first = format!("{}{}", parts, inside("")); }
            cells += &parts;
            let mut more = String::from(" xfId=\"0\"");
            for (is, name) in [(format > 0, "NumberFormat"), (font > 0, "Font"), (fill > 0, "Fill"), (border > 0, "Border"), (!alignment.is_empty(), "Alignment"), (!protection.is_empty(), "Protection")] { if is { more += &format!(" apply{}=\"1\"", name); } }
            cells += &inside(&more);
        }
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
        if !self.formats.is_empty() {
            out += &format!("<numFmts count=\"{}\">", self.formats.len());
            for (at, code) in self.formats.iter().enumerate() { out += &format!("<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>", OWN + at as u32, escape(code)); }
            out += "</numFmts>";
        }
        fonts.write("fonts", &mut out);
        fills.write("fills", &mut out);
        borders.write("borders", &mut out);
        out += &format!("<cellStyleXfs count=\"1\">{}</cellStyleXfs>", first);
        out += &format!("<cellXfs count=\"{}\">{}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>", book.styles().len(), cells);
        self.paints.write("dxfs", &mut out);
        out + "</styleSheet>"
    }
}

// What is kept of a look, by an attribute's name.
type Said<'a> = &'a dyn Fn(&str) -> Option<String>;
fn font_of<'a>(bold: Option<bool>, slanted: Option<bool>, ink: Option<Option<u32>>, said: &dyn Fn(&str) -> Option<&'a str>) -> String { font_with(bold, slanted, ink, &|name| said(name).map(String::from)) }
fn alignment_of<'a>(side: Option<Side>, said: &dyn Fn(&str) -> Option<&'a str>) -> String { alignment_with(side, &|name| said(name).map(String::from)) }
fn border_of<'a>(said: &dyn Fn(&str) -> Option<&'a str>, paint: bool) -> String { border_with(&|name| said(name).or_else(|| name.starts_with("border-").then(|| said("border"))?).map(String::from), paint) }
fn protection_of<'a>(said: &dyn Fn(&str) -> Option<&'a str>) -> String { protection_with(&|name| said(name).map(String::from)) }

/// Whether a look by a condition says where the text is in its cell.
pub(crate) fn places(paint: &Paint) -> bool { !alignment_of(paint.side, &|name| kept_of(&paint.kept, name)).is_empty() }

/// A length such as `11pt` in points.
pub(crate) fn points(text: &str) -> Option<f64> {
    let end = text.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(text.len());
    let number: f64 = text[..end].trim().parse().ok()?;
    Some(number * match &text[end..] { "pt" | "" => 1.0, "in" => 72.0, "cm" => 72.0 / 2.54, "mm" => 72.0 / 25.4, "pc" => 12.0, "px" => 0.75, _ => return None })
}

fn font_with(bold: Option<bool>, slanted: Option<bool>, ink: Option<Option<u32>>, said: Said) -> String {
    let mut out = String::new();
    let mut switch = |name: &str, on: Option<bool>| match on { Some(true) => out += &format!("<{}/>", name), Some(false) => out += &format!("<{} val=\"0\"/>", name), None => {} };
    let has = |name: &str| said(name).map(|value| value != "none" && value != "false" && !value.is_empty());
    switch("b", bold);
    switch("i", slanted);
    switch("strike", has("text-line-through-style"));
    switch("outline", has("text-outline").filter(|&on| on));
    switch("shadow", has("text-shadow").filter(|&on| on));
    match has("text-underline-style") { Some(true) => out += if said("text-underline-type").as_deref() == Some("double") { "<u val=\"double\"/>" } else { "<u/>" }, Some(false) => out += "<u val=\"none\"/>", None => {} }
    match said("text-position").as_deref().map(|place| place.trim_start()) { Some(place) if place.starts_with("super") => out += "<vertAlign val=\"superscript\"/>", Some(place) if place.starts_with("sub") => out += "<vertAlign val=\"subscript\"/>", _ => {} }
    if let Some(size) = said("font-size").as_deref().and_then(points) { out += &format!("<sz val=\"{}\"/>", maths::round(size.clamp(1.0, 409.0) * 100.0) / 100.0); }
    match ink { Some(Some(ink)) => out += &format!("<color rgb=\"FF{:06X}\"/>", ink), Some(None) => out += "<color auto=\"1\"/>", _ => {} }
    if let Some(family) = said("font-family") {
        let first = family.split(',').next().unwrap_or("").trim().trim_matches(['\'', '"']);
        if !first.is_empty() { out += &format!("<name val=\"{}\"/>", escape(&first.chars().take(31).collect::<String>())); }
        if let Some((number, _)) = said("font-family-generic").and_then(|family| FAMILIES.iter().find(|(_, name)| *name == family)) { out += &format!("<family val=\"{}\"/>", number); }
    }
    out
}

const NO_BORDER: &str = "<border><left/><right/><top/><bottom/><diagonal/></border>";
fn border_with(said: Said, paint: bool) -> String {
    // The line's name and its colour; an empty one has no line.
    let line = |text: &str| -> Option<(&'static str, u32)> {
        let mut words = text.split_whitespace();
        let width = words.next().and_then(points)?;
        let (style, colour) = (words.next()?, words.next().and_then(|colour| hex(colour.strip_prefix('#')?)).unwrap_or(0));
        if matches!(style, "none" | "hidden") || width <= 0.0 { return None; }
        let thick = width >= 1.4;
        Some((match style {
            "solid" => if width < 0.4 { "hair" } else if !thick { "thin" } else if width < 2.2 { "medium" } else { "thick" },
            "dotted" => "dotted", "dashed" => if thick { "mediumDashed" } else { "dashed" }, "fine-dashed" => if thick { "slantDashDot" } else { "dashed" },
            "dash-dot" => if thick { "mediumDashDot" } else { "dashDot" }, "dash-dot-dot" => if thick { "mediumDashDotDot" } else { "dashDotDot" }, _ => "double",
        }, colour))
    };
    let side = |name: &str, text: Option<String>| match text.as_deref().and_then(line) { Some((style, colour)) => format!("<{0} style=\"{1}\"><color rgb=\"FF{2:06X}\"/></{0}>", name, style, colour), None => format!("<{}/>", name) };
    let (up, down) = (said("diagonal-bl-tr"), said("diagonal-tl-br"));
    let is = |text: &Option<String>| text.as_deref().and_then(line).is_some();
    let ways = format!("{}{}", if is(&up) { " diagonalUp=\"1\"" } else { "" }, if is(&down) { " diagonalDown=\"1\"" } else { "" });
    let across = if is(&up) { up } else { down };
    let sides: Vec<String> = ["left", "right", "top", "bottom"].iter().map(|name| side(name, said(&format!("border-{}", name)))).collect();
    // By a condition a cell has lines at its sides only.
    let border = format!("<border{}>{}{}</border>", if paint { "" } else { &ways }, sides.concat(), if paint { String::from("<diagonal/>") } else { side("diagonal", across) });
    if paint && border != NO_BORDER { border.replace("<diagonal/>", "") } else { border }
}

fn alignment_with(side: Option<Side>, said: Said) -> String {
    let is = |name: &str, value: &str| said(name).as_deref() == Some(value);
    let mut out = String::new();
    let across = if is("repeat-content", "true") { Some("fill") } else { side.map(|side| match side { Side::Usual => "general", Side::Left => "left", Side::Middle => "center", Side::Right => "right" }) };
    if let Some(across) = across { out += &format!(" horizontal=\"{}\"", across); }
    if let Some(up) = match said("vertical-align").as_deref() { Some("top") => Some("top"), Some("middle") => Some("center"), Some("justify") => Some("justify"), Some("bottom") => Some("bottom"), _ => None } { out += &format!(" vertical=\"{}\"", up); }
    if is("direction", "ttb") { out += " textRotation=\"255\""; } else if let Some(angle) = said("rotation-angle").and_then(|angle| angle.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<f64>().ok()) {
        // Up to a quarter of a turn either way; the rest would stand on its head.
        match maths::round(angle) as i64 { angle if angle.rem_euclid(360) == 0 => {} angle => { let angle = angle.rem_euclid(360); if angle <= 90 { out += &format!(" textRotation=\"{}\"", angle); } else if angle >= 270 { out += &format!(" textRotation=\"{}\"", 450 - angle); } } }
    }
    if is("wrap-option", "wrap") { out += " wrapText=\"1\""; }
    if let Some(steps) = said("margin-left").as_deref().and_then(points).map(|size| maths::round(size / 72.0 / INDENT)).filter(|steps| (1.0..=250.0).contains(steps)) { out += &format!(" indent=\"{}\"", steps); }
    if is("shrink-to-fit", "true") { out += " shrinkToFit=\"1\""; }
    if is("writing-mode", "lr-tb") { out += " readingOrder=\"1\""; } else if is("writing-mode", "rl-tb") { out += " readingOrder=\"2\""; }
    if out.is_empty() { out } else { format!("<alignment{}/>", out) }
}
fn protection_with(said: Said) -> String {
    let Some(value) = said("cell-protect") else { return String::new() };
    let (open, hidden) = (value == "none" || value == "formula-hidden", value.contains("hidden"));
    if !open && !hidden { return String::new(); }
    format!("<protection{}{}/>", if open { " locked=\"0\"" } else { "" }, if hidden { " hidden=\"1\"" } else { "" })
}
