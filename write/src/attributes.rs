//! What `write`'s own files say in braces (docs/write/format.md): `{.title align=center page-break}` on a line before a block,
//! `[words]{.underline color=#c00000}` in a text, `{width=50%}` after a picture. Whatever is not known makes the braces text.
use crate::doc::*;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attributes { pub title: bool, pub page: bool, pub align: Align, pub marks: u8, pub colour: Option<[u8; 3]>, pub behind: Option<[u8; 3]>, pub width: u8, pub down: u16, pub across: u16 }

const MARKS: [(&str, u8); 6] = [(".strong", STRONG), (".emphasis", EMPHASIS), (".struck", STRUCK), (".underline", UNDERLINE), (".super", RAISED), (".sub", LOWERED)];
const ALIGNS: [(&str, Align); 4] = [("left", Align::Left), ("center", Align::Centre), ("right", Align::Right), ("justify", Align::Both)];

fn colour(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

/// The longest braces looked into.
const LONGEST: usize = 256;

/// The attributes a text begins with, and the bytes they take.
pub fn read(text: &str) -> Option<(Attributes, usize)> {
    let end = text.strip_prefix('{')?.bytes().take(LONGEST).position(|byte| byte == b'}')? + 1;
    let mut found = Attributes::default();
    let mut any = false;
    for word in text[1..end].split_ascii_whitespace() {
        any = true;
        if let Some((_, mark)) = MARKS.iter().find(|(name, _)| *name == word) { found.marks |= mark; continue; }
        match word { ".title" => { found.title = true; continue; } "page-break" => { found.page = true; continue; } _ => {} }
        let (name, value) = word.split_once('=')?;
        match name {
            "align" => found.align = ALIGNS.iter().find(|(name, _)| *name == value)?.1,
            "color" => found.colour = Some(colour(value)?),
            "background" => found.behind = Some(colour(value)?),
            "width" => found.width = value.strip_suffix('%')?.parse().ok().filter(|width| (1..=100).contains(width))?,
            "down" => found.down = value.parse().ok().filter(|&rows| rows > 0)?,
            "across" => found.across = value.parse().ok().filter(|&columns| columns > 0)?,
            _ => return None,
        }
    }
    any.then_some((found, end + 1))
}

/// What a mark of a comment says, as Pandoc has it: `{.comment-start id="1" author="Ann" date="2026-12-26T10:00:00"}` after the
/// comment's words in brackets, and `{.comment-end id="1"}`. `.done` says that it is settled, `parent` which one it answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark { pub ends: bool, pub id: String, pub author: String, pub date: String, pub parent: String, pub done: bool }

/// The longest braces of a mark.
const FAR: usize = 4096;

/// The mark a text begins with, and the bytes it takes.
pub fn mark(text: &str) -> Option<(Mark, usize)> {
    let mut found = Mark::default();
    let mut said = None;
    let mut at = text.strip_prefix("{").map(|_| 1)?;
    loop {
        at += text[at..].len() - text[at..].trim_start_matches([' ', '\t', '\n', '\r']).len();
        let rest = &text[at..];
        if at > FAR { return None; }
        if rest.starts_with('}') { found.ends = said?; return Some((found, at + 1)); }
        let end = rest.find([' ', '\t', '\n', '\r', '}', '='])?;
        at += end;
        match &rest[..end] { ".comment-start" => { said = Some(false); continue; } ".comment-end" => { said = Some(true); continue; } ".done" => { found.done = true; continue; } _ => {} }
        let to = match &rest[..end] { "id" => &mut found.id, "author" => &mut found.author, "date" => &mut found.date, "parent" => &mut found.parent, _ => return None };
        let value = text[at..].strip_prefix('=')?;
        at += 1;
        if let Some(value) = value.strip_prefix('"') {
            let (mut raw, mut chars) = (String::new(), value.char_indices());
            let used = loop {
                match chars.next()? { (nth, '"') => break nth, (_, '\\') => { let (_, c) = chars.next()?; if !matches!(c, '"' | '\\') { raw.push('\\'); } raw.push(c); } (_, '\n' | '\r') => raw.push(' '), (nth, c) => { if nth > FAR { return None; } raw.push(c); } }
            };
            *to = crate::inline::decoded(&raw);
            at += used + 2;
        } else {
            let end = value.find([' ', '\t', '\n', '\r', '}'])?;
            *to = String::from(&value[..end]);
            at += end;
        }
    }
}
/// The mark as it is written.
pub fn marking(mark: &Mark) -> String {
    let mut out = String::from(if mark.ends { "{.comment-end" } else { "{.comment-start" });
    if mark.done { out.push_str(" .done"); }
    for (name, value) in [("id", &mark.id), ("parent", &mark.parent), ("author", &mark.author), ("date", &mark.date)] {
        if value.is_empty() { continue; }
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        for (at, c) in value.char_indices() {
            match c { '"' | '\\' => { out.push('\\'); out.push(c); } '&' if crate::inline::entity(&value[at..]).is_some() => out.push_str("&amp;"), '|' => out.push_str("&#124;"), c if c.is_control() => out.push(' '), c => out.push(c) }
        }
        out.push('"');
    }
    out.push('}');
    out
}

/// Attributes as they are written, without the braces; empty: there are none.
pub fn written(attributes: &Attributes) -> String {
    let mut words: Vec<String> = Vec::new();
    if attributes.title { words.push(".title".into()); }
    for (name, mark) in MARKS { if attributes.marks & mark != 0 { words.push(name.into()); } }
    if let Some((name, _)) = ALIGNS.iter().find(|(_, align)| *align == attributes.align) { words.push(format!("align={name}")); }
    for (name, colour) in [("color", attributes.colour), ("background", attributes.behind)] { if let Some([r, g, b]) = colour { words.push(format!("{name}=#{r:02x}{g:02x}{b:02x}")); } }
    if attributes.width > 0 { words.push(format!("width={}%", attributes.width)); }
    for (name, count) in [("down", attributes.down), ("across", attributes.across)] { if count > 1 { words.push(format!("{name}={count}")); } }
    if attributes.page { words.push("page-break".into()); }
    words.join(" ")
}
