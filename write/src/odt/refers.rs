//! References in an `.odt` file: `<text:bookmark-ref>`, `<text:reference-ref>` and `<text:sequence-ref>` (OpenDocument 1.3, part 3,
//! 7.7.5, 7.7.6 and 7.7.8; 000-APP-0377).
use crate::doc::By;
use crate::office::refers::{tidy, Field, CAPTION, MARK, WHOLE};
use crate::office::xml::{escaped, first};
use alloc::format;
use alloc::string::String;
use mind::package::{owned, said};
use mind::xml::{local, unescape, Event, Reader, Tag};

/// Where one leads and what it says of that; none if it is no reference, or one of a kind that is none here.
fn told(tag: &Tag) -> Option<(String, By)> {
    let mut to = owned(tag, "ref-name");
    if to.is_empty() || to.contains(WHOLE) { return None; }
    let sign = match tag.name { b"text:bookmark-ref" => None, b"text:reference-ref" => Some(MARK), b"text:sequence-ref" => Some(CAPTION), _ => return None };
    if let Some(sign) = sign { to.insert(0, sign); }
    let caption = sign == Some(CAPTION);
    let by = match said(tag, "reference-format").unwrap_or("page") {
        "page" => By::Page,
        "text" => By::Words,
        "category-and-value" if caption => By::Number,
        "value" if caption => By::Digits,
        "caption" if caption => By::Rest,
        "number-no-superior" if !caption => By::Number,
        "number" | "number-all-superior" if !caption => { to.push(WHOLE); By::Number }
        _ => return None,
    };
    Some((to, by))
}
/// `says`: the beginning of its element.
pub fn form(says: &str) -> Option<(String, By)> { told(&first(says)?) }
/// What a new one says.
pub fn says(to: &str, by: By) -> String {
    let (what, name) = to.strip_prefix(CAPTION).map_or(("bookmark", to), |name| ("sequence", name));
    let format = match by { By::Page => "page", By::Words => "text", By::Number if what == "sequence" => "category-and-value", By::Number => "number-no-superior", By::Digits => "value", By::Rest => "caption" };
    format!("<text:{what}-ref text:reference-format=\"{format}\" text:ref-name=\"{}\">", escaped(name))
}

/// What one of these elements is, if there is nothing beside its words.
pub fn field(file: &str) -> Option<Field> {
    let mut reader = Reader::new(file.as_bytes());
    let Event::Start(tag) = reader.next()? else { return None };
    let (to, by) = told(&tag).filter(|_| !tag.empty)?;
    let (says, mut out) = (String::from(&file[..reader.at()]), String::new());
    loop {
        match reader.next()? {
            Event::Text(text) => unescape(core::str::from_utf8(text).ok()?, &mut out),
            Event::Data(text) => out.push_str(core::str::from_utf8(text).ok()?),
            Event::Start(tag) if local(tag.name) == b"s" => { out.push(' '); if !tag.empty { crate::office::xml::past(&mut reader, tag.name); } }
            Event::Start(_) => return None,
            Event::End(_) => break,
        }
    }
    Some(Field { to, by, says, words: tidy(&out) }).filter(|field| !field.words.is_empty())
}
/// One of these, whole.
pub fn written(says: &str, words: &str) -> String { let name = says.trim_start_matches('<').split([' ', '>']).next().unwrap_or(""); format!("{says}{}</{name}>", escaped(words)) }
