//! The paper of a `.docx` file (258-APP-0354): what is said of a section, `<w:sectPr>`, read and changed.
use crate::office::xml::{attributes, children, first, put, text, value};
use crate::paper::Paper;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::said;
use mind::xml::Tag;

/// What a section has before its size and its margins (ECMA-376-1, 17.6.17).
const BEFORE: [&str; 5] = ["w:headerReference", "w:footerReference", "w:footnotePr", "w:endnotePr", "w:type"];

/// A length in inches: a number of twentieths of a point, or one with its unit, as strict files have it.
pub fn inches(tag: &Tag, name: &str) -> Option<f32> {
    let value = said(tag, name)?;
    let value = value.trim();
    let end = value.find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+')).unwrap_or(value.len());
    let per = match &value[end..] { "" => 1440.0, "in" => 1.0, "cm" => 2.54, "mm" => 25.4, "pt" => 72.0, "pc" | "pi" => 6.0, _ => return None };
    Some(value[..end].parse::<f32>().ok()? / per)
}

/// The paper of a section: what it does not say is a Letter sheet with margins of an inch, as in LibreOffice; none if a text has no room on it.
pub fn paper(raw: &str) -> Option<Paper> {
    let all = children(raw).into_iter().find(|(name, _)| *name == "w:sectPr").map_or("", |(_, section)| inside(section));
    let of = |name: &str| children(all).into_iter().find(|(other, _)| *other == name).and_then(|(_, whole)| first(whole));
    let (size, margins) = (of("w:pgSz"), of("w:pgMar"));
    let length = |tag: &Option<Tag>, name: &str, without: f32| tag.as_ref().and_then(|tag| inches(tag, name)).unwrap_or(without);
    let side = |name: &str| length(&margins, name, 1.0);
    // One below nothing is a margin that a high header does not move the text from. The gutter is beside the left one.
    let end = |name: &str| { let side = side(name); if side < 0.0 { -side } else { side } };
    let own = Paper::of(length(&size, "w", 8.5), length(&size, "h", 11.0), [end("top"), side("right"), end("bottom"), side("left").max(0.0) + length(&margins, "gutter", 0.0).max(0.0)])?;
    // How far its heads and feet are from the edges: as is usual, if it is not said.
    let far = |name: &str, usual: u16| margins.as_ref().and_then(|tag| inches(tag, name)).map_or(usual, |far| ((far.clamp(0.0, 100.0) * 254.0 + 0.5) as u16).min(own.high / 2));
    Some(Paper { ends: [far("header", own.ends[0]), far("footer", own.ends[1])], ..own })
}
/// Whether two sheets are as large and have the same margins.
pub fn alike(a: &Paper, b: &Paper) -> bool { (a.wide, a.high, a.margins) == (b.wide, b.high, b.margins) }

/// What stands in the section.
fn inside(section: &str) -> &str {
    match (first(section), section.rfind("</")) { (Some(tag), Some(to)) if !tag.empty => section.find('>').map_or("", |from| section.get(from + 1..to).unwrap_or("")), _ => "" }
}

/// The section with another paper, if it had the old one, whose heads and feet may be elsewhere; all else in it stays. `raw` may go on after it, or have none.
pub fn papered(raw: &str, was: &Paper, now: &Paper) -> Option<String> {
    let old = paper(raw);
    if was == now || !alike(&old.unwrap_or_default(), was) { return None; }
    // Where they are otherwise than in most of the text they stay.
    let ends = old.unwrap_or_default().ends;
    let now = &Paper { ends: core::array::from_fn(|nth| if ends[nth] == was.ends[nth] { now.ends[nth] } else { ends[nth] }), ..*now };
    if old.as_ref() == Some(now) { return None; }
    let Some((_, section)) = children(raw).into_iter().find(|(name, _)| *name == "w:sectPr") else {
        let at = raw.find("</").unwrap_or(raw.len());
        let own = format!("<w:sectPr>{}</w:sectPr>", said_anew(&[], &[], None, now));
        return Some([&raw[..at], &own, &raw[at..]].concat());
    };
    let from = section.as_ptr() as usize - raw.as_ptr() as usize;
    let all = inside(section);
    let of = |name: &str| children(all).into_iter().find(|(other, _)| *other == name).and_then(|(_, whole)| first(whole)).map(|tag| attributes(&tag)).unwrap_or_default();
    let mut own = Some(said_anew(&of("w:pgSz"), &of("w:pgMar"), old, now));
    let tag = section[..section.find('>')?].trim_end_matches('/');
    let mut out = String::from(&raw[..from]);
    out.extend([tag, ">"]);
    for (name, whole) in children(all) {
        if matches!(name, "w:pgSz" | "w:pgMar") { continue; }
        if !BEFORE.contains(&name) { out.extend(own.take()); }
        out.push_str(whole);
    }
    out.extend(own);
    out.extend(["</w:sectPr>", &raw[from + section.len()..]]);
    Some(out)
}

/// The size and the margins of a section; of what they say only what is another one now changes.
fn said_anew(size: &[(String, String)], margins: &[(String, String)], old: Option<Paper>, now: &Paper) -> String {
    let (mut size, mut margins) = (size.to_vec(), margins.to_vec());
    let bare = (size.is_empty(), margins.is_empty());
    if bare.0 || old.is_none_or(|old| (old.wide, old.high) != (now.wide, now.high)) {
        // The number a printer has for a size is another size's.
        size.retain(|(name, _)| !matches!(name.as_str(), "w:code" | "w:orient"));
        put(&mut size, "w:w", &format!("{}", twips(now.wide)));
        put(&mut size, "w:h", &format!("{}", twips(now.high)));
        if now.wide > now.high { put(&mut size, "w:orient", "landscape"); }
    }
    let sides = ["w:top", "w:right", "w:bottom", "w:left"];
    for (nth, name) in sides.into_iter().enumerate().filter(|&(nth, _)| bare.1 || old.is_none_or(|old| old.margins[nth] != now.margins[nth])) {
        put(&mut margins, name, &format!("{}", twips(now.margins[nth])));
        // The gutter is in the left margin now.
        if nth == 3 { put(&mut margins, "w:gutter", "0"); }
    }
    for (nth, name) in ["w:header", "w:footer"].into_iter().enumerate() { if value(&margins, name).is_none() || old.is_none_or(|old| old.ends[nth] != now.ends[nth]) { put(&mut margins, name, &format!("{}", twips(now.ends[nth]))); } }
    format!("<w:pgSz{}/><w:pgMar{}/>", text(&size), text(&margins))
}

/// The columns that the text of a section stands in (ECMA-376-1, 17.6.4), in 20ths of a point: of their own widths, each with the room
/// after it, or so many that are alike with so much room between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns { pub count: usize, pub gap: i32, pub own: Vec<[i32; 2]>, /** A line stands between them. */ pub line: bool, /** It begins in the column after that where the one before it ends. */ pub next: bool }
impl Default for Columns { fn default() -> Self { Self { count: 1, gap: 720, own: Vec::new(), line: false, next: false } } }
impl Columns {
    /// Of a section, which may have something around it.
    pub fn of(raw: &str) -> Self {
        let all = children(raw).into_iter().find(|(name, _)| *name == "w:sectPr").map_or("", |(_, section)| inside(section));
        let next = children(all).into_iter().find(|(name, _)| *name == "w:type").and_then(|(_, whole)| first(whole)).is_some_and(|tag| said(&tag, "val") == Some("nextColumn"));
        let Some((whole, tag)) = children(all).into_iter().find(|(name, _)| *name == "w:cols").and_then(|(_, whole)| Some((whole, first(whole)?))) else { return Self { next, ..Self::default() } };
        let far = |tag: &Tag, name: &str| inches(tag, name).map(|far| (far * 1440.0 + 0.5).clamp(0.0, 31_680.0) as i32);
        let gap = far(&tag, "space").unwrap_or(720);
        let own: Vec<[i32; 2]> = if said(&tag, "equalWidth").and_then(switch) == Some(true) { Vec::new() } else { children(inside(whole)).into_iter().filter(|(name, _)| *name == "w:col").filter_map(|(_, whole)| first(whole)).filter_map(|tag| Some([far(&tag, "w").filter(|&wide| wide > 0)?, far(&tag, "space").unwrap_or(0)])).take(MOST).collect() };
        let count = if own.is_empty() { said(&tag, "num").and_then(|many| many.trim().parse().ok()).unwrap_or(1).clamp(1, MOST) } else { own.len() };
        Self { count, gap, own: if count > 1 { own } else { Vec::new() }, line: count > 1 && said(&tag, "sep").and_then(switch) == Some(true), next }
    }
}
/// As many columns as Word has at the most.
const MOST: usize = 45;
fn switch(value: &str) -> Option<bool> { match value { "1" | "true" | "on" => Some(true), "0" | "false" | "off" => Some(false), _ => None } }

/// Whether words stand in columns anywhere in a text.
pub fn columns(text: &str) -> bool { text.match_indices("<w:cols").any(|(at, _)| first(&text[at..]).is_some_and(|tag| said(&tag, "num").and_then(|many| many.trim().parse::<u32>().ok()).is_some_and(|many| many > 1))) }

/// Twentieths of a point.
pub fn twips(tenths: u16) -> u32 { (u32::from(tenths) * 1440 + 127) / 254 }
