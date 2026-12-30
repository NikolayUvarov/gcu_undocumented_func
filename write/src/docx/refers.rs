//! References in a `.docx` file: fields that say `REF name \h`, `REF name \n \h` or `PAGEREF name \h` (ECMA-376-1, 17.16.5.51 and 17.16.5.45; 000-APP-0377).
use super::captions::run;
use super::fields::find;
use crate::doc::By;
use crate::office::refers::{tidy, Field, WHOLE};
use crate::office::xml::{escaped, past};
use alloc::format;
use alloc::string::String;
use mind::xml::{unescape, Event, Reader};

/// Where a field leads and what it says of that; none if it is no reference, or one of a kind that is none here.
pub fn form(says: &str) -> Option<(String, By)> {
    let says = says.replace("\\*", " \\* ");
    let mut words = says.split_whitespace();
    let page = match words.next()? { name if name.eq_ignore_ascii_case("REF") => false, name if name.eq_ignore_ascii_case("PAGEREF") => true, _ => return None };
    let mut to: String = words.next()?.trim_matches('"').into();
    if to.is_empty() || to.starts_with('\\') || to.contains(WHOLE) { return None; }
    let mut by = if page { By::Page } else { By::Words };
    while let Some(word) = words.next() {
        match word {
            "\\h" => {}
            "\\*" if matches!(words.next()?.to_ascii_uppercase().as_str(), "MERGEFORMAT" | "CHARFORMAT") || page && says.to_ascii_uppercase().contains("ARABIC") => {}
            "\\n" | "\\r" | "\\w" if by == By::Words => { by = By::Number; if word != "\\n" { to.push(WHOLE); } }
            _ => return None,
        }
    }
    Some((to, by))
}
/// What a new one says.
pub fn says(to: &str, by: By) -> String { format!(" {}REF {to} {}\\h ", if by == By::Page { "PAGE" } else { "" }, if by == By::Number { "\\n " } else { "" }) }

/// The words that a field gives, if there is nothing beside them.
pub fn words(given: &str) -> Option<String> {
    let (mut out, mut reader) = (String::new(), Reader::new(given.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        match tag.name {
            b"w:r" | b"w:proofErr" | b"w:lastRenderedPageBreak" => {}
            b"w:rPr" => if !tag.empty { past(&mut reader, b"w:rPr"); },
            b"w:t" | b"w:delText" => if !tag.empty {
                let name = tag.name;
                loop { match reader.next()? { Event::Text(text) => unescape(core::str::from_utf8(text).ok()?, &mut out), Event::Data(text) => out.push_str(core::str::from_utf8(text).ok()?), Event::End(end) if end == name => break, _ => return None } }
            },
            b"w:tab" => out.push(' '),
            b"w:noBreakHyphen" => out.push('\u{2011}'),
            _ => return None,
        }
    }
    Some(tidy(&out)).filter(|words| !words.is_empty())
}
/// What a field that stands in one stretch of runs is.
pub fn field(file: &str) -> Option<Field> {
    let fields = find(file, 0..file.len());
    let field = fields.all.values().next().filter(|field| fields.all.len() == 1 && field.whole() && !field.rich)?;
    let (to, by) = form(&field.says)?;
    Some(Field { to, by, words: words(&file[field.gives.as_ref()?.at.end..field.ends.as_ref()?.at.start])?, says: field.says.clone() })
}

/// One whose runs look so.
pub fn written(own: &str, says: &str, words: &str) -> String { run(own, &escaped(says), &escaped(words)) }
