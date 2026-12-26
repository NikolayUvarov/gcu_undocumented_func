//! The lists of a `.docx` file: its `numbering.xml` read, and what it gets for new ones.
use alloc::format;
use alloc::string::String;
use mind::numbers::{Form, Level, List, Numbers, Scheme, LEVELS};
use mind::package::{owned, said};
use mind::xml::{Event, Reader};

/// How many lists are read.
const LISTS: usize = 1 << 18;

pub fn read(xml: &str) -> Numbers {
    let mut out = Numbers::default();
    let (mut reader, mut level, mut listed) = (Reader::new(xml.as_bytes()), None::<(usize, Level)>, false);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => {
                let of = |name: &str| said(&tag, name).and_then(|number| number.trim().parse::<u32>().ok());
                match tag.name {
                    b"w:abstractNum" if out.schemes.len() < LISTS => { listed = false; out.schemes.push(Scheme::new(of("abstractNumId").unwrap_or(0))); }
                    b"w:num" if out.lists.len() < LISTS => { listed = true; out.lists.push(List::new(of("numId").unwrap_or(0))); }
                    b"w:abstractNumId" => if let Some(list) = out.lists.last_mut() { list.scheme = of("val").unwrap_or(0); },
                    b"w:numStyleLink" => if let Some(scheme) = out.schemes.last_mut() { scheme.link = owned(&tag, "val"); },
                    b"w:styleLink" => if let Some(scheme) = out.schemes.last_mut() { scheme.named = owned(&tag, "val"); },
                    // One that does not say where it begins, begins at 0.
                    b"w:lvlOverride" | b"w:lvl" => { let at = of("ilvl").unwrap_or(0) as usize; if at < LEVELS && !tag.empty { level = Some((at, Level { start: 0, ..Level::default() })); } }
                    b"w:startOverride" => if let (Some((at, _)), Some(list)) = (&level, out.lists.last_mut()) { list.starts[*at] = of("val"); },
                    _ => if let Some((_, level)) = &mut level {
                        match tag.name {
                            b"w:start" => level.start = of("val").unwrap_or(0),
                            b"w:numFmt" => level.form = Form::named(said(&tag, "val").unwrap_or("").as_bytes()),
                            b"w:lvlText" => level.text = owned(&tag, "val"),
                            // A picture stands before its paragraphs.
                            b"w:lvlPicBulletId" => if level.text.is_empty() { level.text.push('•'); },
                            b"w:lvlRestart" => level.restart = of("val"),
                            b"w:pStyle" => level.style = owned(&tag, "val"),
                            b"w:isLgl" => level.legal = !matches!(said(&tag, "val"), Some("0" | "false" | "off")),
                            b"w:ind" => level.left = said(&tag, "left").or(said(&tag, "start")).and_then(|left| left.trim().parse().ok()),
                            _ => {}
                        }
                    },
                }
            }
            Event::End(b"w:lvl") => {
                let Some((at, level)) = level.take() else { continue };
                if listed { if let Some(list) = out.lists.last_mut() { list.levels.push((at, level)); } } else if let Some(scheme) = out.schemes.last_mut() { scheme.levels[at] = level; }
            }
            Event::End(b"w:lvlOverride") => level = None,
            _ => {}
        }
    }
    out
}

/// How far the words of each level of a new list stand from those of the one around it.
pub const STEP: i32 = 720;

/// The scheme of new lists, numbered or not.
pub fn scheme(id: u32, numbered: bool) -> String {
    let mut out = format!("<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"multilevel\"/>");
    for level in 0..LEVELS {
        let (form, sign) = if numbered { ("decimal", format!("%{}.", level + 1)) } else { ("bullet", String::from(["•", "◦", "▪"][level % 3])) };
        out += &format!("<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{form}\"/><w:lvlText w:val=\"{sign}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", STEP * (level as i32 + 1));
    }
    out + "</w:abstractNum>"
}
