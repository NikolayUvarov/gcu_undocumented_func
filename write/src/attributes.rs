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
