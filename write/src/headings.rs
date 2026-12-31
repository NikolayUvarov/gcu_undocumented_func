//! The numbers of headings (000-APP-0376): how those of each level are written, and which one each heading has. The headings of a
//! level without a rule are not counted. The numbers are made wherever they are shown, so none is ever old. No system calls:
//! tested on the host by tests/write_headings.rs.
use crate::attributes::telling;
use crate::doc::*;
use crate::series;
use crate::styles::allowed;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::{Form, Level, List, Mark, Numbers, Scheme};

pub const LEVELS: usize = 6;

/// Few words, which are copied with what has them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Short { length: u8, bytes: [u8; Short::MOST] }
impl Short {
    /// So many bytes at most.
    pub const MOST: usize = 63;
    /// None if there are more, or signs that are none.
    pub fn of(text: &str) -> Option<Short> {
        let mut short = Short { length: u8::try_from(text.len()).ok()?, bytes: [0; Self::MOST] };
        if text.chars().any(|c| c.is_control() || matches!(c, SOFT | HARD | OBJECT)) { return None; }
        short.bytes.get_mut(..text.len())?.copy_from_slice(text.as_bytes());
        Some(short)
    }
    pub fn text(&self) -> &str { core::str::from_utf8(&self.bytes[..usize::from(self.length)]).unwrap_or("") }
}
impl Default for Short { fn default() -> Self { Short { length: 0, bytes: [0; Self::MOST] } } }
impl core::fmt::Debug for Short { fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { write!(f, "{:?}", self.text()) } }

/// What stands between a number and the words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gap { #[default] Space, Tab, Nothing }
pub const GAPS: [(Gap, &str, &str, &str); 3] = [(Gap::Space, "A space", "space", " "), (Gap::Tab, "A tab", "tab", "\t"), (Gap::Nothing, "Nothing", "nothing", "")];
impl Gap { pub fn sign(self) -> &'static str { GAPS[self as usize].3 } }

/// How the headings of a level are numbered: in `text` a `%1` stands for the number of the first level, and so on; `form`: how that
/// of this level is written there; `through`: it goes on over the headings above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule { pub text: Short, pub form: Form, pub start: u16, pub gap: Gap, pub through: bool }
impl Default for Rule { fn default() -> Self { Rule { text: Short::default(), form: Form::Decimal, start: 1, gap: Gap::Space, through: false } } }
/// That of each level; a level without one is not counted.
pub type Rules = [Option<Rule>; LEVELS];
/// The list of a `.docx` file that the headings of each level are of, and its level, if they are counted.
pub type Places = [Option<(u32, usize)>; LEVELS];

/// The ways a number can be written, for people and in a file.
pub const FIGURES: [(Form, &str, &str); 12] = [
    (Form::Decimal, "1, 2, 3", "decimal"), (Form::Zero, "01, 02, 03", "zero"), (Form::Roman, "I, II, III", "roman"), (Form::LowerRoman, "i, ii, iii", "lower-roman"), (Form::Letter, "A, B, C", "letters"), (Form::LowerLetter, "a, b, c", "lower-letters"),
    (Form::Russian, "А, Б, В", "russian"), (Form::LowerRussian, "а, б, в", "lower-russian"), (Form::Ordinal, "1st, 2nd, 3rd", "ordinal"), (Form::Dashes, "- 1 -, - 2 -", "dashes"), (Form::Signs, "*, †, ‡", "signs"), (Form::Nothing, "None", "none"),
];

/// The names of a rule's words in a file; the first of them says that there is one.
pub const WORDS: [&str; 5] = ["number", "figures", "from", "gap", "goes-on"];

impl Rule {
    pub fn new(text: &str, form: Form) -> Option<Rule> { Some(Rule { text: Short::of(text)?, form, ..Rule::default() }) }
    /// Whether it can be said in a file.
    pub fn sound(&self) -> bool { FIGURES.iter().any(|(form, ..)| *form == self.form) }

    /// Its words in a file: `number="%1.%2" figures=roman from=3 gap=tab goes-on=yes`, what is usual left out.
    pub fn words(&self) -> String {
        let mut out = String::new();
        // In the file's first lines a colon or a `#` with a space beside it means something else.
        telling(&mut out, &[(WORDS[0], &String::from(self.text.text()))]);
        let mut out = if out.is_empty() { format!("{}=\"\"", WORDS[0]) } else { String::from(out[1..].replace(": ", "&#58; ").replace(" #", " &#35;")) };
        let name = FIGURES.iter().find(|(form, ..)| *form == self.form).map_or("none", |(.., name)| *name);
        if self.form != Form::Decimal { out += &format!(" {}={name}", WORDS[1]); }
        if self.start != 1 { out += &format!(" {}={}", WORDS[2], self.start); }
        if self.gap != Gap::Space { out += &format!(" {}={}", WORDS[3], GAPS[self.gap as usize].2); }
        if self.through { out += &format!(" {}=yes", WORDS[4]); }
        out
    }
    /// One of its words read; none if it is not known.
    pub fn takes(&mut self, name: &str, value: &str) -> Option<()> {
        match name {
            "number" => self.text = Short::of(value)?,
            "figures" => self.form = FIGURES.iter().find(|(.., name)| *name == value)?.0,
            "from" => self.start = value.parse().ok().filter(|_| value.bytes().all(|b| b.is_ascii_digit()))?,
            "gap" => self.gap = GAPS.iter().find(|(_, _, name, _)| *name == value)?.0,
            "goes-on" => self.through = match value { "yes" => true, "no" => false, _ => return None },
            _ => return None,
        }
        Some(())
    }
}

/// A text with something else for the numbers of some levels, counted from 0; `other`: none for one that stays.
/// A sign of percent of its own names no level after that either: something unseen stands behind it.
pub fn replaced(text: &str, mut other: impl FnMut(usize) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    let put = |out: &mut String, words: &str| { if out.ends_with('%') && words.starts_with(|c| matches!(c, '1'..='9')) { out.push('\u{2060}'); } out.push_str(words); };
    while let Some(at) = rest.find('%') {
        put(&mut out, &rest[..at]);
        let level = rest.as_bytes().get(at + 1).filter(|digit| (b'1'..=b'9').contains(digit)).map(|digit| usize::from(digit - b'1'));
        let to = at + 1 + usize::from(level.is_some());
        match level.and_then(&mut other) { Some(words) => put(&mut out, &words), None => out.push_str(&rest[at..to]) }
        rest = &rest[to..];
    }
    put(&mut out, rest);
    out
}
/// The first level that names a number which is not there: of a level under it.
pub fn astray(rules: &Rules) -> Option<usize> {
    rules.iter().enumerate().position(|(level, rule)| { let mut deeper = false; if let Some(rule) = rule { replaced(rule.text.text(), |named| { deeper |= named > level; None }); } deeper })
}
/// The same rules in the same words, as other files have them: a level without one is always at its beginning, so its number is 1,
/// and one without figures is not named; and the last levels need none that shows nothing.
pub fn plain(rules: &Rules) -> Rules {
    let other = |level: usize| match rules.get(level)? { None => Some("1".into()), Some(rule) => (rule.form == Form::Nothing).then(String::new) };
    let mut rules = rules.map(|rule| rule.map(|rule| Rule { text: Short::of(&replaced(rule.text.text(), other)).unwrap_or(rule.text), ..rule }));
    if let Some(rule) = &mut rules[0] { rule.through = false; }
    for rule in rules.iter_mut().rev() { if rule.is_some_and(|rule| !rule.text.text().trim().is_empty()) { break; } *rule = None; }
    rules
}

/// How the numbers of all levels are written, by a rule for each.
fn engine(rules: &Rules) -> Numbers {
    let mut scheme = Scheme::new(1);
    for (level, rule) in scheme.levels.iter_mut().zip(rules) {
        if let Some(rule) = rule { *level = Level { start: rule.start.into(), form: rule.form, text: rule.text.text().into(), restart: rule.through.then_some(0), ..Level::default() }; }
    }
    let mut numbers = Numbers::default();
    numbers.schemes.push(scheme);
    let mut list = List::new(1);
    list.scheme = 1;
    numbers.lists.push(list);
    numbers
}

/// The level of a heading, from 0, if it could have a number: one in a note, a head or a foot has none, nor one that was taken out.
pub fn level(document: &Document, paragraph: &Paragraph) -> Option<usize> { ranked(paragraph).filter(|_| stands(document, paragraph)) }
/// The same whether or not it was taken out.
pub fn ranked(paragraph: &Paragraph) -> Option<usize> { if let Kind::Heading(level) = paragraph.kind { series::counted(&paragraph.within).then_some(usize::from(level.clamp(1, LEVELS as u8)) - 1) } else { None } }
/// Whether a paragraph is there to be counted.
pub fn stands(document: &Document, paragraph: &Paragraph) -> bool { series::counted(&paragraph.within) && (paragraph.text().is_empty() || !paragraph.rich.spans().all(|(_, look)| document.gone(look.change))) }
/// The same of one that is counted.
pub fn counted(document: &Document, paragraph: &Paragraph) -> Option<usize> { level(document, paragraph).filter(|&level| document.styles.numbers[level].is_some() && allowed(paragraph, paragraph.own).number.is_none()) }

/// The numbers of the headings, by their paragraphs; those that show nothing have none here.
pub fn numbers(document: &Document) -> BTreeMap<usize, String> {
    let rules = &document.styles.numbers;
    if rules.iter().all(Option::is_none) { return BTreeMap::new(); }
    let mut engine = engine(rules);
    document.paragraphs.iter().enumerate().filter_map(|(nth, paragraph)| match engine.next(1, counted(document, paragraph)?) { Some(Mark::Text(text)) => Some((nth, text)), _ => None }).collect()
}

/// What stands between the number of a heading and its words.
pub fn gap(document: &Document, paragraph: &Paragraph) -> Gap { if let Kind::Heading(level) = paragraph.kind { document.styles.numbers[usize::from(level.clamp(1, LEVELS as u8)) - 1].map_or(Gap::Space, |rule| rule.gap) } else { Gap::Space } }

/// A number before words on one line.
pub fn before(number: &str, words: &str) -> String { let number = number.trim(); if number.is_empty() { words.into() } else { format!("{number} {words}") } }

/// How the first three headings of a level would be numbered, for people.
pub fn told(rules: &Rules, level: usize) -> String {
    let mut engine = engine(rules);
    for upper in 0..level { if rules[upper].is_some() { engine.next(1, upper); } }
    let all: Vec<String> = (0..2).filter_map(|_| match engine.next(1, level) { Some(Mark::Text(text)) => Some(text), _ => None }).collect();
    all.join(", ")
}

/// Ways of all levels that are ready: their name, and the text and the figures of each level.
pub struct Way { pub name: &'static str, pub levels: [(&'static str, Form); LEVELS] }
const D: Form = Form::Decimal;
pub const WAYS: [Way; 5] = [
    Way { name: "1   1.1   1.1.1", levels: [("%1", D), ("%1.%2", D), ("%1.%2.%3", D), ("%1.%2.%3.%4", D), ("%1.%2.%3.%4.%5", D), ("%1.%2.%3.%4.%5.%6", D)] },
    Way { name: "1.   1.1.   1.1.1.", levels: [("%1.", D), ("%1.%2.", D), ("%1.%2.%3.", D), ("%1.%2.%3.%4.", D), ("%1.%2.%3.%4.%5.", D), ("%1.%2.%3.%4.%5.%6.", D)] },
    Way { name: "I.   A.   1.   a)", levels: [("%1.", Form::Roman), ("%2.", Form::Letter), ("%3.", D), ("%4)", Form::LowerLetter), ("(%5)", D), ("(%6)", Form::LowerLetter)] },
    Way { name: "Chapter 1.   1.1   1.1.1", levels: [("Chapter %1.", D), ("%1.%2", D), ("%1.%2.%3", D), ("%1.%2.%3.%4", D), ("%1.%2.%3.%4.%5", D), ("%1.%2.%3.%4.%5.%6", D)] },
    Way { name: "Глава 1.   1.1   1.1.1", levels: [("Глава %1.", D), ("%1.%2", D), ("%1.%2.%3", D), ("%1.%2.%3.%4", D), ("%1.%2.%3.%4.%5", D), ("%1.%2.%3.%4.%5.%6", D)] },
];
impl Way { pub fn rules(&self) -> Rules { self.levels.map(|(text, form)| Rule::new(text, form)) } }
