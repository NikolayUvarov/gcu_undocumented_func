//! What `write`'s own files say in braces (docs/write/format.md): `{.title align=center page-break}` on a line before a block,
//! `[words]{.underline color=#c00000}` in a text, `{width=50% align=left}` after a picture. Whatever is not known makes the braces text.
use crate::boxes::{self, Boxed};
use crate::doc::*;
use crate::paper::Paper;
use crate::pose::Pose;
use crate::site::{Said, Site, WIDEST};
use crate::stops::Stops;
use crate::styles::{between, from_between, from_points, millimetres, points, Font, Says, APART, FONTS, SIZES};
use crate::walls::{Told, Walls};
use crate::signs::Signs;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attributes { /** What the items of a list begin with. */ pub signs: Option<Box<Signs>>, /** What references call the paragraph. */ pub name: String, pub title: bool, pub caption: bool, /** It is the title of a list of the headings down to this level; 0: it is none. */ pub contents: u8, pub page: Opens, pub align: Align, pub marks: Marks, pub colour: Option<[u8; 3]>, pub behind: Option<[u8; 3]>, pub font: Option<Font>, pub size: Option<u16>, pub apart: Option<i16>, pub width: u8, pub down: u16, pub across: u16, /** What a paragraph says of itself. */ pub own: Says, /** And where its tabs lead to. */ pub stops: Stops, /** How wide a table's columns are, and how far in it stands: `Spread`. */ pub columns: Vec<u16>, pub part: bool, pub indent: i16, /** How the cells of a table look, or one of them. */ pub walls: Told, /** Where a picture stands, beside `align`. */ pub site: Said, /** And how it is shown. */ pub pose: Pose }
impl Attributes {
    /// What is said of a table.
    pub fn spread(&self) -> Spread { Spread { columns: self.columns.clone(), part: self.part, align: self.align, indent: self.indent }.sound().unwrap_or_default() }
    pub fn of_table(spread: &Spread) -> Attributes { Attributes { columns: spread.columns.clone(), part: spread.part, align: spread.align, indent: spread.indent, ..Attributes::default() } }
}

const MARKS: [(&str, Marks); 8] = [(".strong", STRONG), (".emphasis", EMPHASIS), (".struck", STRUCK), (".underline", UNDERLINE), (".super", RAISED), (".sub", LOWERED), (".caps", CAPITALS), (".smallcaps", SMALL)];
const ALIGNS: [(&str, Align); 4] = [("left", Align::Left), ("center", Align::Centre), ("right", Align::Right), ("justify", Align::Both)];

pub(crate) fn colour(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

/// The longest braces looked into: a table's may name many columns.
const LONGEST: usize = 8192;

/// Tenths of a millimetre out of `12.5`.
pub fn tenths(text: &str) -> Option<i32> {
    let (sign, digits) = text.strip_prefix('-').map_or((1, text), |digits| (-1, digits));
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = |text: &str, most: usize| (1..=most).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
    (plain(whole, 5) && plain(part, 1)).then(|| sign * (whole.parse::<i32>().unwrap_or(0) * 10 + part.parse::<i32>().unwrap_or(0)))
}

/// How a table is spread out, by these words without their braces.
pub fn spread(words: &str) -> Spread { read(&format!("{{{words}}}")).map_or(Spread::default(), |(found, _)| found.spread()) }

/// How a cell looks by words like those of braces.
pub fn walls(words: &str) -> Walls { read(&format!("{{{words}}}")).map_or(Walls::default(), |(found, _)| found.walls.on(&Walls::default())) }

/// The attributes a text begins with, and the bytes they take.
pub fn read(text: &str) -> Option<(Attributes, usize)> {
    let end = text.strip_prefix('{')?.bytes().take(LONGEST).position(|byte| matches!(byte, b'}' | b'{')).filter(|&end| text.as_bytes()[end + 1] == b'}')? + 1;
    let mut found = Attributes::default();
    let (mut any, mut levels, mut paper) = (false, None, None);
    for word in text[1..end].split_ascii_whitespace() {
        any = true;
        if let Some(name) = word.strip_prefix('#') { found.name = Some(name).filter(|name| found.name.is_empty() && crate::refers::sound(name))?.into(); continue; }
        if let Some((_, mark)) = MARKS.iter().find(|(name, _)| *name == word) { found.marks |= mark; continue; }
        match word { ".title" => { found.title = true; continue; } ".caption" => { found.caption = true; continue; } ".contents" => { found.contents = crate::contents::USUAL; continue; } "page-break" => { found.page = Opens::page(); continue; } _ => {} }
        let Some((name, value)) = word.split_once('=') else { if found.pose.takes(word, None)? { continue; } return None };
        match name {
            "stretch" | "cut" | "turn" => { found.pose.takes(name, Some(value))?; }
            "paper" => paper.insert(Paper::default()).takes(name, value)?,
            "margins" | "ends" => paper.as_mut()?.takes(name, value)?,
            "levels" => levels = Some(value.parse().ok().filter(|levels| (1..=6).contains(levels))?),
            "align" => found.align = ALIGNS.iter().find(|(name, _)| *name == value)?.1,
            "color" => found.colour = Some(colour(value)?),
            // Of words, or of cells.
            "background" => { found.walls.takes(name, value)?; found.behind = colour(value); }
            "lines" | "line-above" | "line-right" | "line-below" | "line-left" | "stands" | "height" | "room" => found.walls.takes(name, value)?,
            // Letters of one width are code, which has signs of its own.
            "font" => found.font = Some(FONTS.iter().find(|(font, _, name)| *name == value && *font != Font::Mono)?.0),
            "size" => found.size = Some(from_points(value.strip_suffix("pt")?).filter(|size| SIZES.contains(size))?),
            "spacing" => found.apart = Some(from_between(value.strip_suffix("pt")?).filter(|apart| APART.contains(apart))?),
            "width" => found.width = value.strip_suffix('%')?.parse().ok().filter(|width| (1..=WIDEST).contains(width))?,
            "from-left" | "lower" | "from-top" | "wrap" => found.site.takes(name, value)?,
            "down" => found.down = value.parse().ok().filter(|&rows| rows > 0)?,
            "above" | "below" | "line" | "left" | "right" | "first" if value != "body" => found.own.takes(word)?,
            "room-between" if value != "body" => found.own.takes(word)?,
            "bold" | "italic" | "underlined" | "capitals" | "small-capitals" | "new-page" | "number" if value == "no" => found.own.takes(word)?,
            "tabs" => found.stops = crate::stops::read(value)?,
            "columns" => {
                let (all, part) = match value.strip_suffix('%') { Some(all) => (all, true), None => (value.strip_suffix("mm")?, false) };
                let range = if part { PART } else { COLUMN };
                found.columns = all.split(',').map(|one| tenths(one).and_then(|wide| u16::try_from(wide).ok()).filter(|wide| range.contains(wide))).collect::<Option<Vec<u16>>>().filter(|all| all.len() <= COLUMNS)?;
                found.part = part;
            }
            "indent" => found.indent = tenths(value.strip_suffix("mm")?).and_then(|n| i16::try_from(n).ok()).filter(|n| INDENT.contains(n))?,
            "across" => found.across = value.parse().ok().filter(|&columns| columns > 0)?,
            _ => return None,
        }
    }
    if let Some(paper) = paper { found.page = paper.sound()?.into(); }
    if let Some(levels) = levels { if found.contents == 0 { return None; } found.contents = levels; }
    (any && found.own.sound()).then_some((found, end + 1))
}

const COUNTS: [(&str, Count); 2] = [("{.page-number}", Count::Page), ("{.page-count}", Count::Pages)];
/// What is counted of pages, and the bytes that says it.
pub fn count(text: &str) -> Option<(Count, usize)> { COUNTS.iter().find(|(words, _)| text.starts_with(words)).map(|(words, count)| (*count, words.len())) }
pub fn counted(count: Count) -> &'static str { COUNTS[count as usize].0 }

/// The series that a number after `[#]` is of, `{.number of="Figure"}`, and the bytes that says it.
pub fn series(text: &str) -> Option<(String, usize)> {
    let (mut is, mut of) = (false, None);
    let used = told(text, |name, value| { match (name, value) { (".number", None) => is = true, ("of", Some(value)) => of = crate::series::named(&value).filter(|name| *name == value), _ => return None } Some(()) })?;
    Some((of.filter(|_| is)?, used))
}
pub fn numbered(of: &str) -> String { let mut out = String::from("{.number"); telling(&mut out, &[("of", &String::from(of))]); out.push('}'); out }

/// What a reference after `[#]` says of what, `{.reference to="bridge" by=page}`, and the bytes that says it.
pub fn reference(text: &str) -> Option<(String, By, usize)> {
    let (mut is, mut to, mut by) = (false, None, By::Number);
    let used = told(text, |name, value| {
        match (name, value) { (".reference", None) => is = true, ("to", Some(value)) => to = Some(value).filter(|name| crate::refers::sound(name)), ("by", Some(value)) => by = crate::refers::WAYS.iter().find(|(.., name)| *name == value)?.0, _ => return None }
        Some(())
    })?;
    Some((to.filter(|_| is)?, by, used))
}
pub fn referring(to: &str, by: By) -> String { format!("{{.reference to=\"{to}\" by={}}}", crate::refers::WAYS[by as usize].3) }

/// What a mark of a comment says, as Pandoc has it: `{.comment-start id="1" author="Ann" date="2026-12-26T10:00:00"}` after the
/// comment's words in brackets, and `{.comment-end id="1"}`. `.done` says that it is settled, `parent` which one it answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark { pub ends: bool, pub id: String, pub author: String, pub date: String, pub parent: String, pub done: bool }

/// The longest braces of a mark.
const FAR: usize = 4096;

/// The braces a text begins with, and the bytes they take: `say` is told of each word there, and of its value if it has one.
pub(crate) fn told(text: &str, mut say: impl FnMut(&str, Option<String>) -> Option<()>) -> Option<usize> {
    let mut at = text.strip_prefix("{").map(|_| 1)?;
    loop {
        at += text[at..].len() - text[at..].trim_start_matches([' ', '\t', '\n', '\r']).len();
        let rest = &text[at..];
        if at > FAR { return None; }
        if rest.starts_with('}') { return Some(at + 1); }
        let end = rest.find([' ', '\t', '\n', '\r', '}', '='])?;
        at += end;
        let Some(value) = text[at..].strip_prefix('=') else { say(&rest[..end], None)?; continue };
        at += 1;
        if let Some(value) = value.strip_prefix('"') {
            let (mut raw, mut chars) = (String::new(), value.char_indices());
            let used = loop {
                match chars.next()? { (nth, '"') => break nth, (_, '\\') => { let (_, c) = chars.next()?; if !matches!(c, '"' | '\\') { raw.push('\\'); } raw.push(c); } (_, '\n' | '\r') => raw.push(' '), (nth, c) => { if nth > FAR { return None; } raw.push(c); } }
            };
            say(&rest[..end], Some(crate::inline::decoded(&raw)))?;
            at += used + 2;
        } else {
            let ends = value.find([' ', '\t', '\n', '\r', '}'])?;
            say(&rest[..end], Some(String::from(&value[..ends])))?;
            at += ends;
        }
    }
}
/// Names and what they are, as they are written in braces; what is empty is left out.
pub(crate) fn telling(out: &mut String, all: &[(&str, &String)]) {
    for (name, value) in all {
        if value.is_empty() { continue; }
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        for (at, c) in value.char_indices() {
            match c { '"' | '\\' => { out.push('\\'); out.push(c); } '&' if crate::inline::entity(&value[at..]).is_some() => out.push_str("&amp;"), '|' => out.push_str("&#124;"), c if c.is_control() => out.push(' '), c => out.push(c) }
        }
        out.push('"');
    }
}

/// The mark a text begins with, and the bytes it takes.
pub fn mark(text: &str) -> Option<(Mark, usize)> {
    let mut found = Mark::default();
    let mut said = None;
    let used = told(text, |name, value| {
        match (name, value) {
            (".comment-start", None) => said = Some(false),
            (".comment-end", None) => said = Some(true),
            (".done", None) => found.done = true,
            ("id", Some(value)) => found.id = value,
            ("author", Some(value)) => found.author = value,
            ("date", Some(value)) => found.date = value,
            ("parent", Some(value)) => found.parent = value,
            _ => return None,
        }
        Some(())
    })?;
    found.ends = said?;
    Some((found, used))
}
/// The mark as it is written.
pub fn marking(mark: &Mark) -> String {
    let mut out = String::from(if mark.ends { "{.comment-end" } else { "{.comment-start" });
    if mark.done { out.push_str(" .done"); }
    telling(&mut out, &[("id", &mark.id), ("parent", &mark.parent), ("author", &mark.author), ("date", &mark.date)]);
    out.push('}');
    out
}

/// What was done to words, as Pandoc has it: `[words]{.insertion author="Ann" date="2026-12-26T10:00:00"}` and `.deletion`; `ends`:
/// to the end of a paragraph, where its text has `[]{.paragraph-insertion …}` or `[]{.paragraph-deletion …}` last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done { pub gone: bool, pub ends: bool, pub author: String, pub date: String }

/// The change a text begins with, and the bytes it takes.
pub fn done(text: &str) -> Option<(Done, usize)> {
    let mut found = Done::default();
    let mut said = None;
    let used = told(text, |name, value| {
        match (name, value) {
            (".insertion", None) => said = Some((false, false)),
            (".deletion", None) => said = Some((true, false)),
            (".paragraph-insertion", None) => said = Some((false, true)),
            (".paragraph-deletion", None) => said = Some((true, true)),
            ("author", Some(value)) => found.author = value,
            ("date", Some(value)) => found.date = value,
            _ => return None,
        }
        Some(())
    })?;
    (found.gone, found.ends) = said?;
    Some((found, used))
}
/// The change as it is written.
pub fn doing(done: &Done) -> String {
    let mut out = String::from(match (done.ends, done.gone) { (false, false) => "{.insertion", (false, true) => "{.deletion", (true, false) => "{.paragraph-insertion", (true, true) => "{.paragraph-deletion" });
    telling(&mut out, &[("author", &done.author), ("date", &done.date)]);
    out.push('}');
    out
}

/// Attributes as they are written, without the braces; empty: there are none.
pub fn written(attributes: &Attributes) -> String {
    let mut words: Vec<String> = Vec::new();
    if !attributes.name.is_empty() { words.push(format!("#{}", attributes.name)); }
    if attributes.title { words.push(".title".into()); }
    if attributes.caption { words.push(".caption".into()); }
    if attributes.contents > 0 { words.push(format!(".contents levels={}", attributes.contents)); }
    for (name, mark) in MARKS { if attributes.marks & mark != 0 { words.push(name.into()); } }
    if let Some((name, _)) = ALIGNS.iter().find(|(_, align)| *align == attributes.align) { words.push(format!("align={name}")); }
    for (name, colour) in [("color", attributes.colour), ("background", attributes.behind)] { if let Some([r, g, b]) = colour { words.push(format!("{name}=#{r:02x}{g:02x}{b:02x}")); } }
    if let Some((.., name)) = FONTS.iter().find(|(font, ..)| Some(*font) == attributes.font) { words.push(format!("font={name}")); }
    if let Some(size) = attributes.size { words.push(format!("size={}pt", points(size))); }
    if let Some(apart) = attributes.apart { words.push(format!("spacing={}pt", between(apart))); }
    if attributes.width > 0 { words.push(format!("width={}%", attributes.width)); }
    for (name, count) in [("down", attributes.down), ("across", attributes.across)] { if count > 1 { words.push(format!("{name}={count}")); } }
    words.extend(attributes.own.words(&Says::default()));
    if let Some(stops) = &attributes.stops { words.push(format!("tabs={}", crate::stops::written(stops))); }
    if !attributes.columns.is_empty() { words.push(format!("columns={}{}", attributes.columns.iter().map(|&wide| millimetres(wide as i16)).collect::<Vec<_>>().join(","), if attributes.part { "%" } else { "mm" })); }
    if attributes.indent != 0 { words.push(format!("indent={}mm", millimetres(attributes.indent))); }
    attributes.walls.words(&mut words);
    if attributes.page.on() { words.push(attributes.page.sheet().map_or("page-break".into(), Paper::said)); }
    words.join(" ")
}

impl Attributes {
    /// None of it is what only a picture can say.
    pub fn of_words(&self) -> bool { !self.site.any() && self.width <= 100 && self.pose == Pose::default() }
}
/// What stands after the sign of a box, `{from-left=60mm width=50mm wrap=left background=#fff2cc}`: where it stands and how it looks,
/// and the bytes that says it. Its width says that it is one.
pub fn boxed(text: &str, name: &str) -> Option<(Boxed, usize)> {
    let (mut said, mut align, mut wide, mut walls) = (Said::default(), Align::Own, None, Told::default());
    let used = told(text, |name, value| {
        let value = value?;
        match name {
            "align" => align = [Align::Left, Align::Centre, Align::Right].into_iter().find(|align| ALIGNS.contains(&(value.as_str(), *align)))?,
            "from-left" | "lower" | "from-top" | "wrap" => said.takes(name, &value)?,
            "width" => wide = Some(tenths(value.strip_suffix("mm")?).and_then(|n| u16::try_from(n).ok()).filter(|n| boxes::WIDE.contains(n))?),
            "background" if value == "head" => return None,
            _ => walls.takes(name, &value)?,
        }
        Some(())
    })?;
    Some((Boxed { name: name.into(), site: said.site(align)??, wide: wide?, walls: walls.on(&Boxed::plain()) }.sound(), used))
}
/// What is said of a box, without the braces.
pub fn boxing(of: &Boxed) -> String {
    let mut words: Vec<String> = Vec::new();
    of.site.words(&mut words);
    words.push(format!("width={}mm", millimetres(of.wide as i16)));
    Told::between(&Boxed::plain(), &of.walls).words(&mut words);
    words.join(" ")
}
/// What is said of a picture, without the braces.
pub fn pictured(width: u8, site: Option<&Site>, pose: &Pose) -> String {
    let mut words: Vec<String> = Vec::new();
    if let Some(site) = site { site.words(&mut words); }
    if width > 0 { words.push(format!("width={width}%")); }
    pose.words(&mut words);
    words.join(" ")
}
