//! The lists of a `.docx` file: its `numbering.xml` read, and what it gets for new ones.
use crate::headings::{Gap, Rule, Rules};
use crate::office::xml::escaped;
use crate::signs::{replaced, Part, Signs};
use alloc::format;
use alloc::string::String;
use mind::charset::symbol;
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
                            b"w:rFonts" => level.face = said(&tag, "ascii").or(said(&tag, "hAnsi")).unwrap_or("").into(),
                            b"w:lvlRestart" => level.restart = of("val"),
                            b"w:pStyle" => level.style = owned(&tag, "val"),
                            b"w:isLgl" => level.legal = !matches!(said(&tag, "val"), Some("0" | "false" | "off")),
                            b"w:suff" => level.gap = match said(&tag, "val") { Some("space") => Some(' '), Some("nothing") => None, _ => Some('\t') },
                            b"w:ind" => {
                                let number = |name: &str| said(&tag, name).and_then(|n| n.trim().parse::<i32>().ok());
                                level.left = number("left").or(number("start"));
                                level.first = number("hanging").map(i32::saturating_neg).or(number("firstLine"));
                            }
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

/// The scheme of the headings by their rules, and the list that has it; `styles`: those of each level.
pub fn headed([scheme, list]: [u32; 2], rules: &Rules, styles: &[String]) -> [String; 2] {
    let mut out = format!("<w:abstractNum w:abstractNumId=\"{scheme}\"><w:multiLevelType w:val=\"multilevel\"/>");
    for level in 0..LEVELS {
        let rule = rules.get(level).copied().flatten();
        let own = rule.unwrap_or(Rule { form: Form::Nothing, gap: Gap::Nothing, ..Rule::default() });
        let form = NAMES.iter().find(|(form, _)| *form == own.form).map_or("none", |(_, name)| *name);
        let restart = if own.through && level > 0 { "<w:lvlRestart w:val=\"0\"/>" } else { "" };
        let style = styles.get(level).filter(|style| rule.is_some() && !style.is_empty()).map_or(String::new(), |style| format!("<w:pStyle w:val=\"{}\"/>", escaped(style)));
        let gap = match own.gap { Gap::Tab => "tab", Gap::Space => "space", Gap::Nothing => "nothing" };
        out += &format!("<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{form}\"/>{restart}{style}<w:suff w:val=\"{gap}\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/></w:lvl>", own.start, escaped(own.text.text()));
    }
    [out + "</w:abstractNum>", format!("<w:num w:numId=\"{list}\"><w:abstractNumId w:val=\"{scheme}\"/></w:num>")]
}
/// The names of the ways to write a number (ECMA-376-1, 17.18.59).
const NAMES: [(Form, &str); 12] = [
    (Form::Decimal, "decimal"), (Form::Zero, "decimalZero"), (Form::Roman, "upperRoman"), (Form::LowerRoman, "lowerRoman"), (Form::Letter, "upperLetter"), (Form::LowerLetter, "lowerLetter"),
    (Form::Russian, "russianUpper"), (Form::LowerRussian, "russianLower"), (Form::Ordinal, "ordinal"), (Form::Dashes, "numberInDash"), (Form::Signs, "chicago"), (Form::Nothing, "none"),
];

/// What the items of a level without numbers begin with.
pub fn bullet(level: &Level) -> Option<Signs> {
    let mut all = level.text.trim().chars();
    let (one, more) = (all.next()?, all.next().is_some());
    if more { return Signs::new(level.text.trim(), Form::Decimal); }
    Signs::new(pictured(&level.face, one as u32).encode_utf8(&mut [0; 4]), Form::Decimal)
}

/// What a character of a font of small pictures says: a near one that there are letters for.
pub fn pictured(font: &str, code: u32) -> char {
    // Such a font has them at their own places, or a page of Unicode's private ones higher.
    let low = (code <= 0xFF || matches!(code, 0xF000..=0xF0FF)).then_some(code & 0xFF);
    match (font, low) {
        ("Courier New", _) if code == 0x6F => '○',
        // Its minus is what such lists have for a dash.
        ("Symbol", Some(0x2D)) => '–',
        ("Symbol", Some(low @ 0x21..)) => char::from_u32(0xF000 | low).map_or('•', symbol),
        ("Wingdings", Some(0xFC)) | ("Wingdings 2", Some(0x50)) => '✓', ("Wingdings", Some(0xFB)) | ("Wingdings 2", Some(0x4F)) => '✗',
        ("Wingdings", Some(0xFD | 0xFE | 0x78)) | ("Wingdings 2", Some(0x51..=0x54)) => '☒', ("Wingdings", Some(0x6F..=0x72 | 0xA8)) | ("Wingdings 2", Some(0xA3)) => '☐',
        ("Wingdings", Some(0xA7)) => '▪', ("Wingdings", Some(0x6E)) => '■', ("Wingdings", Some(0x6C)) => '●', ("Wingdings", Some(0x6D | 0xA1)) => '○', ("Wingdings", Some(0x73..=0x77)) => '◆', ("Wingdings", Some(0x9E)) => '·', ("Wingdings", Some(0xD8)) => '►',
        ("Wingdings", Some(0xDF | 0xE7 | 0xEF)) => '←', ("Wingdings", Some(0xDC | 0xE0 | 0xE8 | 0xF0)) => '→',
        ("Wingdings" | "Wingdings 2" | "Wingdings 3" | "Webdings", Some(_)) => '•',
        _ => char::from_u32(code).filter(|c| !c.is_control() && *c != ' ' && !matches!(c, '\u{E000}'..='\u{F8FF}')).unwrap_or('•'),
    }
}

/// How far the words of each level of a new list stand from those of the one around it.
pub const STEP: i32 = 720;

/// The scheme of new lists, numbered or not.
pub fn scheme(id: u32, numbered: bool) -> String {
    let mut out = format!("<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"multilevel\"/>");
    for level in 0..LEVELS {
        let (form, sign) = if numbered { ("decimal", format!("%{}.", level + 1)) } else { ("bullet", String::from(["•", "◦", "▪"][level % 3])) };
        out += &one(level, form, &sign, 360);
    }
    out + "</w:abstractNum>"
}
fn one(level: usize, form: &str, sign: &str, hanging: i32) -> String {
    let left = STEP * (level as i32 + 1);
    format!("<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{form}\"/><w:lvlText w:val=\"{sign}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"{}\"/></w:pPr></w:lvl>", hanging.min(left))
}
/// A level of a list whose items begin with these signs; `from`: its first number, if it has any; `at`: the levels of the items around.
pub fn leveled(signs: &Signs, from: Option<u32>, level: usize, at: impl Fn(usize) -> Option<usize>) -> String {
    let text = replaced(signs.text.text(), |part| Some(match part { Part::Own => format!("%{}", level + 1), Part::Outer(nth) => at(nth).map_or(String::new(), |at| format!("%{}", at + 1)) }));
    let form = if from.is_some() { NAMES.iter().find(|(form, _)| *form == signs.form).map_or("decimal", |(_, name)| *name) } else if signs.nests() { "none" } else { "bullet" };
    one(level, form, &escaped(&text), signs.room(from.unwrap_or(1)))
}
