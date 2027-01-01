//! How the styles of an `.odt` file make paragraphs look, and a style with something else said in it (258-APP-0356).
use super::styles::{inches, parts, Parts};
use crate::doc::Align;
use crate::office::colour;
use crate::office::looks::{Own, Put, Puts};
use crate::office::xml::{added, attributes, children, first, inside, put, text, value, Attributes};
use crate::stops::{self, Lead, Side, Stop, MOST};
use crate::styles::{between, millimetres, points, Font, Line, Says};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::xml::{local, Event, Reader};

/// What names a font.
pub const FONTS: [&str; 6] = ["style:font-name", "style:font-name-asian", "style:font-name-complex", "fo:font-family", "style:font-family-generic", "style:font-pitch"];
/// The fonts of a new file for each sort of letters, as attributes.
pub const LETTERS: [&str; 3] = [
    " fo:font-family=\"'Liberation Serif'\" style:font-family-generic=\"roman\" style:font-pitch=\"variable\"",
    " fo:font-family=\"'Liberation Sans'\" style:font-family-generic=\"swiss\" style:font-pitch=\"variable\"",
    " fo:font-family=\"'Liberation Mono'\" style:font-family-generic=\"modern\" style:font-pitch=\"fixed\"",
];
/// What is so where the file says nothing: as LibreOffice has it.
pub fn ground() -> Own { Own { says: Says { font: Some(Font::Serif), size: Some(240), apart: Some(0), bold: Some(false), italic: Some(false), underlined: Some(false), capitals: Some(false), small: Some(false), colour: Some([0; 3]), align: Some(Align::Left), above: Some(0), below: Some(0), line: Some(Line::Part(100)), left: Some(0), right: Some(0), first: Some(0), close: Some(false), page: Some(false), number: None }, part: None, typeface: Some(LETTERS[0].into()) } }

fn part(text: &str) -> Option<f32> { text.trim().strip_suffix('%')?.trim().parse().ok().filter(|n: &f32| n.is_finite() && *n >= 0.0) }
/// How much farther apart letters are, in 20ths of a point.
pub fn apart(words: &Attributes) -> Option<i16> { value(words, APART).filter(|text| !text.contains('%')).map(|text| if text == "normal" { 0 } else { let n = inches(text) * 1440.0; (n + if n < 0.0 { -0.5 } else { 0.5 }).clamp(-32_000.0, 32_000.0) as i16 }) }
pub const APART: &str = "fo:letter-spacing";
pub fn spaced(apart: i16) -> String { if apart == 0 { "normal".into() } else { between(apart) + "pt" } }
/// A size in 20ths of a point; one that is a part of what is around it is none.
pub fn size(text: &str) -> Option<u16> { if text.contains('%') { None } else { Some(twips(text)) } }
fn twips(text: &str) -> u16 { (inches(text) * 1440.0 + 0.5).clamp(0.0, 60_000.0) as u16 }
pub fn tenths(text: &str) -> i16 { let n = inches(text) * 254.0; (n + if n < 0.0 { -0.5 } else { 0.5 }).clamp(-30_000.0, 30_000.0) as i16 }

/// Its stops of tabs, if it says any or that there are none.
pub fn stops(parts: &Parts) -> Option<Vec<Stop>> {
    let (_, all) = children(&parts.inside).into_iter().find(|(name, _)| *name == "style:tab-stops")?;
    Some(children(inside(all)).into_iter().filter(|(name, _)| *name == "style:tab-stop").take(MOST).filter_map(|(_, whole)| {
        let own = attributes(&first(whole)?);
        let side = match value(&own, "style:type") { Some("center") => Side::Middle, Some("right") => Side::Right, Some("char") => Side::Point, _ => Side::Left };
        let lead = match (value(&own, "style:leader-style"), value(&own, "style:leader-text").and_then(|text| text.chars().next())) {
            (None | Some("none"), _) => Lead::None,
            (_, Some('.')) | (Some("dotted"), None) => Lead::Dots,
            (_, Some('-' | '\u{2013}' | '\u{2010}')) | (Some("dash" | "long-dash"), None) => Lead::Dashes,
            (_, Some('·')) => Lead::Middle,
            (_, Some(' ')) => Lead::None,
            _ => Lead::Line,
        };
        Some(Stop { at: tenths(value(&own, "style:position")?), side, lead })
    }).collect())
}
/// A paragraph that has just these; `point`: the sign in its numbers.
pub fn led(within: &mut String, stops: &[Stop], point: char) {
    unled(within);
    let mut all = String::from("<style:tab-stops>");
    for stop in stops {
        let side = match stop.side { Side::Left => String::new(), Side::Middle => " style:type=\"center\"".into(), Side::Right => " style:type=\"right\"".into(), Side::Point => format!(" style:type=\"char\" style:char=\"{point}\"") };
        let lead = match stop.lead { Lead::None => "", Lead::Dots => " style:leader-style=\"dotted\" style:leader-text=\".\"", Lead::Dashes => " style:leader-style=\"dash\" style:leader-text=\"-\"", Lead::Line => " style:leader-style=\"solid\" style:leader-text=\"_\"", Lead::Middle => " style:leader-style=\"dotted\" style:leader-text=\"·\"" };
        all.push_str(&format!("<style:tab-stop style:position=\"{}mm\"{side}{lead}/>", millimetres(stop.at)));
    }
    // They stand before all that a paragraph's properties may have beside them.
    within.insert_str(0, &(all + "</style:tab-stops>"));
}
/// One that says nothing of them.
pub fn unled(within: &mut String) { if within.contains("tab-stops") { *within = children(within).into_iter().filter(|(name, _)| *name != "style:tab-stops").map(|(_, whole)| whole).collect(); } }

/// How far tabs go in a file that no stop is said for, by its styles; and the styles that say so.
pub fn step(xml: &str) -> u16 { told(xml).and_then(|(_, parts)| value(&parts.block, STEP).map(tenths)).map(|step| step as u16).filter(|step| stops::STEP.contains(step)).unwrap_or(stops::USUAL) }
pub fn stepped(xml: &str, step: u16) -> String {
    let said = millimetres(step as i16) + "mm";
    match told(xml) {
        Some((range, mut parts)) => { put(&mut parts.block, STEP, &said); [&xml[..range.start], &whole("default-style", &parts), &xml[range.end..]].concat() }
        None => added(xml, "office:styles", "", &format!("<style:default-style style:family=\"paragraph\"><style:paragraph-properties {STEP}=\"{said}\"/></style:default-style>")),
    }
}
const STEP: &str = "style:tab-stop-distance";
// Where a file says what is so in all paragraphs.
fn told(xml: &str) -> Option<(Range<usize>, Parts)> {
    let mut reader = Reader::new(xml.as_bytes());
    while let Some(event) = reader.next() {
        let (Event::Start(tag), from) = (event, reader.start) else { continue };
        if local(tag.name) == b"automatic-styles" { break; }
        if local(tag.name) != b"default-style" { continue; }
        let parts = parts(&mut reader, xml, &tag);
        if value(&parts.own, "style:family") == Some("paragraph") { return Some((from..reader.at(), parts)); }
    }
    None
}

/// What a style says itself; its font is not known by its kind yet.
pub fn own(parts: &Parts) -> Own {
    let (block, words) = (&parts.block, &parts.words);
    let mut own = Own::default();
    let says = &mut own.says;
    // A part of what another style has is no length.
    let margin = |side: &str| value(block, side).or(value(block, "fo:margin")).filter(|text| !text.contains('%'));
    (says.above, says.below) = (margin("fo:margin-top").map(twips), margin("fo:margin-bottom").map(twips));
    (says.left, says.right) = (margin("fo:margin-left").map(tenths), margin("fo:margin-right").map(tenths));
    says.first = value(block, "fo:text-indent").filter(|text| !text.contains('%')).map(tenths);
    says.align = value(block, "fo:text-align").and_then(|side| Some(match side { "start" | "left" => Align::Left, "center" => Align::Centre, "end" | "right" => Align::Right, "justify" => Align::Both, _ => return None }));
    says.close = value(block, super::styles::CLOSE).map(|close| close == "true");
    says.line = match (value(block, "fo:line-height"), value(block, "style:line-height-at-least")) {
        (Some("normal"), None) => Some(Line::Part(100)),
        (Some(high), _) if high != "normal" => Some(part(high).map_or_else(|| Line::Exact(twips(high)), |part| Line::Part((part + 0.5).min(60_000.0) as u16))),
        (_, Some(least)) => Some(Line::Least(twips(least))),
        _ => None,
    };
    says.page = match value(block, "fo:break-before") { Some(before) => Some(before == "page"), None => value(&parts.own, "style:master-page-name").filter(|name| !name.is_empty()).map(|_| true) };
    if let Some(size) = value(words, "fo:font-size") { match part(size) { Some(part) => own.part = Some((part + 0.5).min(10_000.0) as u16), None => says.size = Some(twips(size)) } }
    says.apart = apart(words);
    says.bold = value(words, "fo:font-weight").map(|weight| weight == "bold" || weight.parse().is_ok_and(|weight: u32| weight >= 600));
    says.italic = value(words, "fo:font-style").map(|style| matches!(style, "italic" | "oblique"));
    says.underlined = value(words, "style:text-underline-style").or(value(words, "style:text-underline-type")).map(|line| line != "none");
    (says.capitals, says.small) = cases(words);
    says.colour = if value(words, "style:use-window-font-color") == Some("true") { Some([0; 3]) } else { value(words, "fo:color").map(|ink| colour(ink).unwrap_or([0; 3])) };
    if value(words, "style:font-name").or(value(words, "fo:font-family")).is_some() { own.typeface = Some(text(&words.iter().filter(|(name, _)| FONTS.contains(&name.as_str()) && !name.ends_with("-asian") && !name.ends_with("-complex")).cloned().collect())); }
    own
}

fn drop(of: &mut Attributes, names: &[&str]) { of.retain(|(name, _)| !names.contains(&name.as_str())); }
/// Room, lines, indents and sides said of a paragraph, and whether it begins a page.
pub fn said_of(block: &mut Attributes, says: &Says) {
    if let Some(page) = says.page { put(block, "fo:break-before", if page { "page" } else { "auto" }); }
    if let Some(close) = says.close { put(block, super::styles::CLOSE, if close { "true" } else { "false" }); }
    if [says.above, says.below].iter().any(Option::is_some) || says.left.or(says.right).is_some() {
        // One number for all sides is said of each.
        split(block);
    }
    for (name, room) in [("fo:margin-top", says.above), ("fo:margin-bottom", says.below)] { if let Some(room) = room { put(block, name, &(points(room) + "pt")); } }
    for (name, aside) in [("fo:margin-left", says.left), ("fo:margin-right", says.right), ("fo:text-indent", says.first)] { if let Some(aside) = aside { put(block, name, &(millimetres(aside) + "mm")); } }
    if says.first.is_some() { put(block, "style:auto-text-indent", "false"); }
    if let Some(line) = says.line {
        drop(block, &["fo:line-height", "style:line-height-at-least", "style:line-spacing"]);
        match line { Line::Part(part) => put(block, "fo:line-height", &format!("{part}%")), Line::Least(high) => put(block, "style:line-height-at-least", &(points(high) + "pt")), Line::Exact(high) => put(block, "fo:line-height", &(points(high) + "pt")) }
    }
    if let Some(align) = says.align {
        drop(block, &["fo:text-align-last"]);
        put(block, "fo:text-align", match align { Align::Own | Align::Left => "start", Align::Centre => "center", Align::Right => "end", Align::Both => "justify" });
        put(block, "style:justify-single-word", "false");
    }
}
/// What of it is said there is said no more; `gone`: that.
pub fn unsaid(block: &mut Attributes, gone: &Says) {
    // One number for all sides is said of the others.
    if [gone.above, gone.below].iter().any(Option::is_some) || gone.left.or(gone.right).is_some() { split(block); }
    let line = ["fo:line-height", "style:line-height-at-least", "style:line-spacing"];
    let names: [(bool, &[&str]); 9] = [(gone.page.is_some(), &["fo:break-before"]), (gone.close.is_some(), &[super::styles::CLOSE]), (gone.above.is_some(), &["fo:margin-top"]), (gone.below.is_some(), &["fo:margin-bottom"]), (gone.line.is_some(), &line), (gone.left.is_some(), &["fo:margin-left"]), (gone.right.is_some(), &["fo:margin-right"]), (gone.first.is_some(), &["fo:text-indent", "style:auto-text-indent"]), (gone.align.is_some(), &["fo:text-align", "fo:text-align-last", "style:justify-single-word"])];
    for (_, names) in names.into_iter().filter(|(gone, _)| *gone) { drop(block, names); }
}
fn split(block: &mut Attributes) {
    let Some(all) = value(block, "fo:margin").map(String::from) else { return };
    drop(block, &["fo:margin"]);
    for side in ["fo:margin-left", "fo:margin-right", "fo:margin-top", "fo:margin-bottom"] { if value(block, side).is_none() { put(block, side, &all); } }
}
/// A size said of words, and of those of other scripts if it is said of them at all.
pub fn large(words: &mut Attributes, size: Option<u16>) { match size { Some(size) => each(words, "font-size", &(points(size) + "pt")), None => drop(words, &["fo:font-size", "style:font-size-asian", "style:font-size-complex"]) } }
fn each(words: &mut Attributes, name: &str, said: &str) { put(words, &format!("fo:{name}"), said); for script in ["asian", "complex"] { let name = format!("style:{name}-{script}"); if value(words, &name).is_some() { put(words, &name, said); } } }

/// Whether words are in capitals, and in small ones: two names for one thing, of which one takes the place of the other.
pub fn cases(words: &Attributes) -> (Option<bool>, Option<bool>) {
    let (all, small) = (value(words, "fo:text-transform").map(|way| way == "uppercase"), value(words, "fo:font-variant").map(|way| way == "small-caps"));
    (all.or(small.filter(|on| *on).map(|_| false)), small.map(|on| on && all != Some(true)).or(all.filter(|on| *on).map(|_| false)))
}
/// What a line under words is said with.
pub const UNDER: [&str; 5] = ["style:text-underline-style", "style:text-underline-type", "style:text-underline-width", "style:text-underline-color", "style:text-underline-mode"];
pub fn under(on: bool) -> &'static [(&'static str, &'static str)] { if on { &[(UNDER[0], "solid"), (UNDER[2], "auto"), (UNDER[3], "font-color")] } else { &[(UNDER[0], "none")] } }
fn underlined(words: &mut Attributes, on: bool) { drop(words, &UNDER); for (name, said) in under(on) { put(words, name, said); } }

/// A style with more said in it.
fn styled(mut parts: Parts, more: &Put) -> String {
    let says = &more.says;
    let (block, words) = (&mut parts.block, &mut parts.words);
    said_of(block, says);
    if let Some(page) = says.page { if !page { drop(&mut parts.own, &["style:master-page-name"]); } }
    if says.size.is_some() { large(words, says.size); }
    if let Some(apart) = says.apart { put(words, APART, &spaced(apart)); }
    if let Some(bold) = says.bold { each(words, "font-weight", if bold { "bold" } else { "normal" }); }
    if let Some(italic) = says.italic { each(words, "font-style", if italic { "italic" } else { "normal" }); }
    if let Some(on) = says.underlined { underlined(words, on); }
    if let Some(on) = says.capitals { put(words, "fo:text-transform", if on { "uppercase" } else { "none" }); }
    if let Some(on) = says.small { put(words, "fo:font-variant", if on { "small-caps" } else { "normal" }); }
    if says.font.is_some() {
        drop(words, &["style:font-name", "fo:font-family", "style:font-family-generic", "style:font-pitch", "style:font-style-name"]);
        words.extend(super::writing::told(&more.typeface));
    }
    if let Some(ink) = says.colour {
        drop(words, &["style:use-window-font-color"]);
        let [r, g, b] = ink;
        put(words, "fo:color", &format!("#{r:02x}{g:02x}{b:02x}"));
        if ink == [0; 3] { put(words, "style:use-window-font-color", "true"); }
        // A colour of the theme would come before it.
        parts.within = children(&parts.within).into_iter().filter(|(name, _)| !name.ends_with("char-complex-color")).map(|(_, whole)| whole).collect();
    }
    whole("style", &parts)
}
fn whole(name: &str, parts: &Parts) -> String {
    let element = |name: &str, own: &Attributes, inside: &str| if own.is_empty() && inside.is_empty() { String::new() } else { format!("<style:{name}{}>{inside}</style:{name}>", text(own)) };
    format!("<style:{name}{}>{}{}{}</style:{name}>", text(&parts.own), element("paragraph-properties", &parts.block, &parts.inside), element("text-properties", &parts.words, &parts.within), parts.rest)
}

/// The styles of a file with more said in some of them.
pub fn restyled(xml: &str, puts: &Puts) -> String {
    let (mut out, mut from, mut reader) = (String::with_capacity(xml.len()), 0, Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        // Those of the pages' heads and feet have names of their own.
        if local(tag.name) == b"automatic-styles" { break; }
        if local(tag.name) != b"style" { continue; }
        let begins = reader.start;
        let parts = parts(&mut reader, xml, &tag);
        if value(&parts.own, "style:family") != Some("paragraph") { continue; }
        let Some(more) = value(&parts.own, "style:name").and_then(|name| puts.get(name)) else { continue };
        out.extend([&xml[from..begins], &styled(parts, more)]);
        from = reader.at();
    }
    out.push_str(&xml[from..]);
    out
}
