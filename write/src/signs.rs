//! What a list's items begin with where that is not as usual (000-APP-0424). A list says it once for all its items: in a text `%n`
//! stands for the number of the item, `%1` for that of the outermost item around it, `%2` for the next one's, and so on; the signs
//! of a list without numbers are such a text without one. The words are made wherever they are shown, so none is ever old. No system
//! calls: tested on the host by tests/write_signs.rs.
use crate::attributes::{telling, told};
use crate::doc::*;
use crate::headings::{Short, FIGURES};
use crate::containers::broad;
use alloc::borrow::Cow;
use alloc::format;
use alloc::string::String;
use mind::numbers::Form;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signs { pub text: Short, /** How the item's own number is written. */ pub form: Form }

/// The bullets of lists within lists, if nothing is said of them.
pub const BULLETS: [char; 3] = ['•', '○', '▪'];
/// How items around an item are named.
pub const OUTER: usize = 9;

/// Ready ways for a list to begin its items: for people, the text, and how the item's own number is written. Without a text: the
/// numbers of all items around it and its own.
pub const WAYS: [(&str, &str, Form); 17] = [
    ("1. 2. 3.", "%n.", Form::Decimal), ("1) 2) 3)", "%n)", Form::Decimal), ("(1) (2) (3)", "(%n)", Form::Decimal), ("1.1 1.2 1.3, by the items around", "", Form::Decimal),
    ("a. b. c.", "%n.", Form::LowerLetter), ("a) b) c)", "%n)", Form::LowerLetter), ("(a) (b) (c)", "(%n)", Form::LowerLetter), ("A. B. C.", "%n.", Form::Letter),
    ("i. ii. iii.", "%n.", Form::LowerRoman), ("(i) (ii) (iii)", "(%n)", Form::LowerRoman), ("I. II. III.", "%n.", Form::Roman), ("а) б) в)", "%n)", Form::LowerRussian),
    ("• a dot", "•", Form::Decimal), ("○ a ring", "○", Form::Decimal), ("▪ a square", "▪", Form::Decimal), ("– a dash", "–", Form::Decimal), ("✓ a tick", "✓", Form::Decimal),
];
/// The text and the figures of a ready way where so many items are around.
pub fn way(nth: usize, depth: usize) -> (String, Form) {
    let (_, text, form) = WAYS[nth.min(WAYS.len() - 1)];
    (if text.is_empty() { (1..=depth.min(OUTER)).map(|outer| format!("%{outer}.")).collect::<String>() + "%n" } else { text.into() }, form)
}

/// What is to be before the items of a list, if that is to change: signs (none: the usual ones), whether they have numbers and, if so,
/// their first one, and whether the lists that are as deep in the same one and have the signs of this one get them too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish { pub signs: Option<Signs>, pub numbered: bool, pub from: Option<u32>, pub alike: bool }

/// The signs typed at the beginning of a line that a list has from then on, and its first number: `1)`, `(1)`, `a)`, `(a)`, `i)`.
pub fn typed(text: &str) -> Option<(Signs, u32)> {
    let inner = text.strip_suffix(')')?;
    let (inner, signs) = match inner.strip_prefix('(') { Some(inner) => (inner, "(%n)"), None => (inner, "%n)") };
    let (form, from) = match inner {
        "a" => (Form::LowerLetter, 1), "A" => (Form::Letter, 1), "а" => (Form::LowerRussian, 1), "А" => (Form::Russian, 1), "i" => (Form::LowerRoman, 1), "I" => (Form::Roman, 1),
        digits if (1..=3).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) => (Form::Decimal, digits.parse().ok()?),
        _ => return None,
    };
    Some((Signs::new(signs, form)?, from))
}

/// What is named in a text: the item's own number, or that of an item around it, counted from 0 at the outermost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part { Own, Outer(usize) }

/// A text with something else for its numbers; none for one that stays. What only looks like one then has something unseen in it.
pub fn replaced(text: &str, mut other: impl FnMut(Part) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    let put = |out: &mut String, words: &str| { if out.ends_with('%') && words.starts_with(|c| matches!(c, '1'..='9' | 'n')) { out.push('\u{2060}'); } out.push_str(words); };
    while let Some(at) = rest.find('%') {
        put(&mut out, &rest[..at]);
        let part = match rest.as_bytes().get(at + 1) { Some(b'n') => Some(Part::Own), Some(digit @ b'1'..=b'9') => Some(Part::Outer(usize::from(digit - b'1'))), _ => None };
        let to = at + 1 + usize::from(part.is_some());
        match part.and_then(&mut other) { Some(words) => put(&mut out, &words), None => out.push_str(&rest[at..to]) }
        rest = &rest[to..];
    }
    put(&mut out, rest);
    out
}

impl Signs {
    pub fn new(text: &str, form: Form) -> Option<Signs> { Some(Signs { text: Short::of(text)?, form }).filter(Signs::sound) }
    /// Whether there is something to see, and it can be said in a file.
    pub fn sound(&self) -> bool { !self.text.text().trim().is_empty() && self.form != Form::Nothing && FIGURES.iter().any(|(form, ..)| *form == self.form) }
    /// Whether an item's own number is in it.
    pub fn counts(&self) -> bool { let mut own = false; replaced(self.text.text(), |part| { own |= part == Part::Own; None }); own }
    /// The outermost of the items around that is not there if so many are.
    pub fn astray(&self, around: usize) -> bool { let mut far = false; replaced(self.text.text(), |part| { far |= matches!(part, Part::Outer(nth) if nth >= around); None }); far }
    /// Whether items around are named.
    pub fn nests(&self) -> bool { self.astray(0) }

    /// What stands before an item with this number; `outer`: the number of an item around it, as that is written.
    pub fn said(&self, number: u32, mut outer: impl FnMut(usize) -> Option<String>) -> String {
        replaced(self.text.text(), |part| Some(match part { Part::Own => self.form.write(number), Part::Outer(nth) => outer(nth).unwrap_or_default() }))
    }
    /// The same without the items around that are not there or have no number, each with the dot behind it.
    pub fn only(&self, mut there: impl FnMut(usize) -> bool) -> Signs {
        if !self.nests() { return *self; }
        let mut text = String::from(self.text.text());
        for nth in 0..OUTER { if !there(nth) { for name in [format!("%{}.", nth + 1), format!("%{}", nth + 1)] { text = text.replace(&name, ""); } } }
        Signs { text: Short::of(&text).unwrap_or(self.text), ..*self }
    }
    /// How far the words stand from where such a sign begins, in twentieths of a point among letters of 11 points; `from`: the first number.
    pub fn room(&self, from: u32) -> i32 { (self.said(from.saturating_add(7), |_| Some("1".into())).chars().map(broad).sum::<usize>() as i32 * 22 / 10 + 100).max(360) }

    /// The same of a list that stands so many items deeper than it stood at `depth`: what named the item's own number and those around
    /// it names the new ones between them too.
    pub fn deeper(&self, depth: usize) -> Signs {
        if !self.nests() || depth >= OUTER { return *self; }
        Short::of(&replaced(self.text.text(), |part| (part == Part::Own).then(|| format!("%{}.%n", depth + 1)))).map_or(*self, |text| Signs { text, ..*self })
    }

    /// The same of one that stands an item less deep than that: what was put in for this goes again.
    pub fn flatter(&self, depth: usize) -> Signs {
        if depth == 0 || depth > OUTER { return *self; }
        Short::of(&self.text.text().replace(&format!("%{depth}.%n"), "%n")).map_or(*self, |text| Signs { text, ..*self })
    }

    /// Its words in a file: `.list sign="(%n)" figures=lower-letters`.
    pub fn words(&self) -> String {
        let mut out = String::from(".list");
        telling(&mut out, &[("sign", &String::from(self.text.text()))]);
        if self.form != Form::Decimal { out += &format!(" figures={}", FIGURES.iter().find(|(form, ..)| *form == self.form).map_or("none", |(.., name)| *name)); }
        out
    }
}

/// The signs that braces say a text begins with, and the bytes they take.
pub fn read(text: &str) -> Option<(Signs, usize)> {
    if !text.starts_with("{.list") { return None; }
    let (mut is, mut sign, mut form) = (false, None, Form::Decimal);
    let used = told(text, |name, value| {
        match (name, value) {
            (".list", None) => is = true,
            ("sign", Some(value)) => sign = Some(value),
            ("figures", Some(value)) => form = FIGURES.iter().find(|(.., name)| *name == value)?.0,
            _ => return None,
        }
        Some(())
    })?;
    Some((Signs::new(&sign.filter(|_| is)?, form)?, used))
}

/// The signs of a list a file has: `text` names the levels from 1 with `%1` and so on, as such files do, and the list is of `level`,
/// counted from 0. `written`: how the number a level has now is written there; `outer`: the item around that shows just that, if there
/// is one. A number that none of them has is a word like the others.
pub fn taken(text: &str, level: usize, form: Form, mut written: impl FnMut(usize) -> String, mut outer: impl FnMut(usize) -> Option<usize>) -> Option<Signs> {
    let text = if text.contains("%n") { Cow::Owned(text.replace("%n", "%\u{2060}n")) } else { Cow::Borrowed(text) };
    // A number that is never shown is none.
    let (own, form) = if form == Form::Nothing { ("", Form::Decimal) } else { ("%n", form) };
    let text = crate::headings::replaced(&text, |named| Some(if named == level { String::from(own) } else { match outer(named).filter(|&nth| nth < OUTER) { Some(nth) => format!("%{}", nth + 1), None => written(named).replace('%', "%\u{2060}") } }));
    Signs::new(&text, form)
}

/// The signs of a list, numbered or not, that so many items are around; none: they are the usual ones, or no such list has them.
pub fn unusual(signs: Option<Signs>, numbered: bool, depth: usize) -> Option<Signs> {
    let signs = signs.filter(|signs| if numbered { signs.counts() || signs.nests() } else { !signs.counts() })?;
    // Another program's small ring is the one of the lists within lists here.
    let signs = if signs.text.text() == "◦" { Signs { text: Short::of("○")?, ..signs } } else { signs };
    // How its numbers are written is said of a list that has some.
    let signs = if numbered { signs } else { Signs { form: Form::Decimal, ..signs } };
    let text = signs.text.text();
    let usual = if numbered { text == "%n." && signs.form == Form::Decimal } else { text.chars().eq([BULLETS[depth % BULLETS.len()]]) };
    (!usual).then_some(signs)
}

impl Document {
    /// What the items of a list with this number begin with; none: what is usual.
    pub fn signs(&self, id: Id) -> Option<&Signs> { match self.get(id) { Some(Thing::Signs(signs)) if id != 0 => Some(signs), _ => None } }
    /// The number for the signs of a list, numbered or not, that so many items are around: 0 if they are the usual ones.
    pub fn signed(&mut self, signs: Option<Signs>, numbered: bool, depth: usize) -> Id {
        let Some(signs) = unusual(signs, numbered, depth) else { return 0 };
        let thing = Thing::Signs(signs);
        // Lists are few, and those side by side mostly have the same.
        match self.things.iter().rev().take(64).position(|one| *one == thing) { Some(back) => (self.things.len() - back) as Id, None => self.thing(thing) }
    }
}
