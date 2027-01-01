//! The numbers of a document's lists as a word processor counts them (266-APP-0279): levels within levels, each with its
//! way of writing a number and the text around it. For `read` and `write`. No system calls: tested on the host by
//! tests/read_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const LEVELS: usize = 9;

/// How a number is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form { #[default] Decimal, Zero, Roman, LowerRoman, Letter, LowerLetter, Russian, LowerRussian, Ordinal, Dashes, Signs, Bullet, Nothing }

impl Form {
    pub fn named(name: &[u8]) -> Self {
        match name {
            b"decimalZero" => Self::Zero, b"upperRoman" => Self::Roman, b"lowerRoman" => Self::LowerRoman, b"upperLetter" => Self::Letter, b"lowerLetter" => Self::LowerLetter,
            b"russianUpper" => Self::Russian, b"russianLower" => Self::LowerRussian, b"ordinal" => Self::Ordinal, b"numberInDash" => Self::Dashes, b"chicago" => Self::Signs, b"bullet" => Self::Bullet, b"none" => Self::Nothing,
            _ => Self::Decimal,
        }
    }
    pub fn write(self, number: u32) -> String {
        // A letter for each number, and after the last of them each letter twice, three times and so on.
        let letters = |all: &str| {
            let count = all.chars().count() as u32;
            let Some(ch) = number.checked_sub(1).and_then(|at| all.chars().nth((at % count) as usize)) else { return format!("{}", number) };
            core::iter::repeat_n(ch, ((number - 1) / count + 1).min(30) as usize).collect()
        };
        match self {
            Self::Decimal => format!("{}", number),
            Self::Zero => format!("{:02}", number),
            Self::Roman => roman(number),
            Self::LowerRoman => roman(number).to_lowercase(),
            Self::Letter => letters("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            Self::LowerLetter => letters("abcdefghijklmnopqrstuvwxyz"),
            // Without ё, й, ъ and ь (ECMA-376, part 1, 17.18.59).
            Self::Russian => letters("АБВГДЕЖЗИКЛМНОПРСТУФХЦЧШЩЫЭЮЯ"),
            Self::LowerRussian => letters("абвгдежзиклмнопрстуфхцчшщыэюя"),
            Self::Ordinal => format!("{}{}", number, match (number % 100, number % 10) { (11..=13, _) => "th", (_, 1) => "st", (_, 2) => "nd", (_, 3) => "rd", _ => "th" }),
            Self::Dashes => format!("- {} -", number),
            Self::Signs => letters("*†‡§"),
            Self::Bullet | Self::Nothing => String::new(),
        }
    }
}

fn roman(number: u32) -> String {
    const SIGNS: [(u32, &str); 13] = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    if number == 0 || number > 9999 { return format!("{}", number); }
    let (mut left, mut out) = (number, String::new());
    for (value, sign) in SIGNS { while left >= value { out.push_str(sign); left -= value; } }
    out
}

/// A level of a list. In `text` a `%1` stands for the number of the first level, and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level { pub start: u32, pub form: Form, pub text: String, /** It begins anew after a level up to this one, from 1; 0: never. */ pub restart: Option<u32>, /** The paragraphs of this style are of it. */ pub style: String, /** Its numbers are all written as decimal ones. */ pub legal: bool, /** Where its words begin, in twentieths of a point, and how much further the first line does. */ pub left: Option<i32>, pub first: Option<i32>, /** What stands between the number and the words. */ pub gap: Option<char>, /** The letters its sign has, if that says which. */ pub face: String }

impl Default for Level { fn default() -> Self { Self { start: 1, form: Form::Decimal, text: String::new(), restart: None, style: String::new(), legal: false, left: None, first: None, gap: Some('\t'), face: String::new() } } }

/// A way of numbering, which lists share, and its numbers so far.
#[derive(Clone, Debug, Default)]
pub struct Scheme { pub id: u32, pub levels: Vec<Level>, /** Another scheme is meant: the one of this style. */ pub link: String, /** The style whose scheme this is. */ pub named: String, now: [Option<u32>; LEVELS] }

/// A list: its scheme, and what it has of its own.
#[derive(Clone, Debug, Default)]
pub struct List { pub id: u32, pub scheme: u32, pub starts: [Option<u32>; LEVELS], pub levels: Vec<(usize, Level)>, begun: bool }

impl Scheme { pub fn new(id: u32) -> Self { Self { id, levels: alloc::vec![Level::default(); LEVELS], ..Self::default() } } }
impl List { pub fn new(id: u32) -> Self { Self { id, ..Self::default() } } }

#[derive(Clone, Default)]
pub struct Numbers { pub schemes: Vec<Scheme>, pub lists: Vec<List> }

/// What stands before a paragraph of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark { Bullet, Text(String) }

impl Numbers {
    // They stand in the order of their numbers nearly always.
    fn list(&self, id: u32) -> Option<usize> { self.lists.binary_search_by_key(&id, |list| list.id).ok().or_else(|| self.lists.iter().position(|list| list.id == id)) }
    fn scheme(&self, id: u32) -> Option<usize> {
        let at = self.schemes.binary_search_by_key(&id, |scheme| scheme.id).ok().or_else(|| self.schemes.iter().position(|scheme| scheme.id == id))?;
        let link = &self.schemes[at].link;
        if link.is_empty() { return Some(at); }
        self.schemes.iter().position(|scheme| scheme.named == *link).or(Some(at))
    }

    /// The level of a list that the paragraphs of a style are of.
    pub fn level_of(&self, list: u32, style: &str) -> Option<usize> {
        let list = &self.lists[self.list(list)?];
        self.schemes[self.scheme(list.scheme)?].levels.iter().position(|level| !style.is_empty() && level.style == style)
    }

    /// A level of a list as it is there.
    pub fn level(&self, list: u32, level: usize) -> Option<&Level> {
        let list = &self.lists[self.list(list)?];
        list.levels.iter().find(|one| one.0 == level).map(|one| &one.1).or(self.schemes[self.scheme(list.scheme)?].levels.get(level))
    }
    /// The scheme of a list.
    pub fn scheme_of(&self, list: u32) -> Option<&Scheme> { self.schemes.get(self.scheme(self.lists.get(self.list(list)?)?.scheme)?) }
    /// Whether two lists are counted together.
    pub fn joined(&self, one: u32, other: u32) -> bool { let scheme = |id: u32| self.list(id).and_then(|at| self.scheme(self.lists[at].scheme)); one == other || scheme(one).is_some_and(|at| scheme(other) == Some(at)) }
    /// Where a list begins at a level.
    pub fn start(&self, list: u32, level: usize) -> Option<u32> { let own = self.level(list, level)?.start; Some(self.lists[self.list(list)?].starts.get(level).copied().flatten().unwrap_or(own)) }
    /// The number a list has come to at a level.
    pub fn now(&self, list: u32, level: usize) -> Option<u32> { *self.schemes[self.scheme(self.lists[self.list(list)?].scheme)?].now.get(level)? }

    /// The next paragraph of a list at `level`: its mark, if it has one.
    pub fn next(&mut self, list: u32, level: usize) -> Option<Mark> {
        let level = level.min(LEVELS - 1);
        let at = self.list(list)?;
        let scheme = self.scheme(self.lists[at].scheme)?;
        let (list, scheme) = (&mut self.lists[at], &mut self.schemes[scheme]);
        // A list with a beginning of its own begins there once.
        if !core::mem::replace(&mut list.begun, true) { for (now, start) in scheme.now.iter_mut().zip(list.starts) { if start.is_some() { *now = None; } } }
        let of = |at: usize| list.levels.iter().find(|one| one.0 == at).map(|one| &one.1).or(scheme.levels.get(at));
        let start = |at: usize| list.starts[at].or(of(at).map(|level| level.start)).unwrap_or(1);
        let mut now = scheme.now;
        now[level] = Some(now[level].map_or(start(level), |number| number.saturating_add(1)));
        for upper in 0..level { now[upper] = now[upper].or(Some(start(upper))); }
        for deeper in level + 1..LEVELS { if of(deeper).and_then(|deeper| deeper.restart).is_none_or(|restart| level < restart as usize) { now[deeper] = None; } }
        let this = of(level).cloned();
        let mut mark = String::new();
        if let Some(this) = &this {
            let mut text = this.text.chars().peekable();
            while let Some(ch) = text.next() {
                let digit = if ch == '%' { text.next_if(|ch| matches!(ch, '1'..='9')) } else { None };
                let Some(digit) = digit else { mark.push(ch); continue };
                let upper = digit as usize - '1' as usize;
                let form = of(upper).map_or(Form::Decimal, |level| level.form);
                if let Some(number) = now[upper] { mark.push_str(&if this.legal && form != Form::Nothing { Form::Decimal } else { form }.write(number)); }
            }
        }
        scheme.now = now;
        match this { Some(Level { form: Form::Bullet, .. }) => Some(Mark::Bullet), _ => Some(Mark::Text(mark)).filter(|mark| *mark != Mark::Text(String::new())) }
    }
}
