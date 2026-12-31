//! A book on its way from the worker that read its file to the program (259-APP-0335). The worker holds the file's bytes
//! alone, so whatever a file does to it stays there (MC-11.11). What it answers is trusted no more than the file was: each
//! number in it is checked against what a book is built on, and an answer with anything else in it is refused whole.
//!
//! Numbers are written seven bits at a time, the low ones first; a text or a formula that several cells have, once.
use crate::book::{Book, Cell, Filter, Look, State, Test as Shown, CELLS, SHEETS};
use crate::cell_styles;
use crate::charset::{self, Charset};
use crate::chart::{self, Bounds, Chart, Named, Place, Series, Stack, CHARTS, SERIES};
use crate::column::Column;
use crate::conditions;
use crate::csv::{Manner, Reading};
use crate::face::{Face, Side};
use crate::files::{Kind, Parsed};
use crate::formula::{Area, At, Axis, Corner, Expression, Formula, Operator, Range, Shape, COLUMNS, DEPTH, ROWS};
use crate::functions;
use crate::rules::{self, Bar, Has, Mark, Paint, Rule, Span, Test, Then, AREAS};
use crate::value::{Error, Locale, Value};
use crate::xlsx::Sort;
use alloc::borrow::Cow;
use alloc::collections::btree_map::Entry;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// How deep a formula's tree goes: at each pair of parentheses the five levels of operators, and signs before and after.
const DEEPEST: usize = (DEPTH + 1) * (6 + crate::formula::PERCENTS);
/// The longest words of a reader that are shown.
const WORDS: usize = 300;
/// The edition of the form a book is kept in (000-APP-0390): the functions go by their numbers in it.
pub const FORM: u32 = (functions::ALL.len() as u32) << 8 | 1;
/// The parts of charts' documents that are kept, by their names.
const PARTS: [&str; 6] = ["content.xml", "styles.xml", "chart", "chartStyle", "chartColorStyle", "themeOverride"];

/// What a worker is asked, beside the bytes, in the one word it gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ask { /** Only the first rows of a text, to see what comes of a way to read it. */ pub first: bool, pub locale: Locale, pub reading: Reading }

impl Ask {
    pub fn word(&self) -> u64 {
        let of = |value: Option<bool>| value.map_or(0, |value| 1 + value as u64);
        let reading = &self.reading;
        let charset = reading.charset.and_then(|charset| charset::ALL.iter().position(|&other| other == charset)).map_or(0, |at| at as u64 + 1);
        self.first as u64 | (self.locale.comma as u64) << 1 | (self.locale.russian as u64) << 2 | of(reading.comma) << 3 | of(reading.day_first) << 5 | charset << 7 | reading.separator.map_or(0, |sign| sign as u64 + 1) << 10
    }
    pub fn of_word(word: u64) -> Self {
        let of = |at: u32| match word >> at & 3 { 0 => None, value => Some(value == 2) };
        let is = |at: u32| word >> at & 1 == 1;
        let reading = Reading {
            comma: of(3), day_first: of(5), charset: (word >> 7 & 7).checked_sub(1).and_then(|at| charset::ALL.get(at as usize)).copied(),
            separator: (word >> 10 & 0x3F_FFFF).checked_sub(1).and_then(|sign| char::from_u32(sign as u32)),
        };
        Self { first: is(0), locale: Locale { comma: is(1), russian: is(2) }, reading }
    }
}

/// What comes of reading a file: a book, or why there is none.
pub type Answer = Result<Parsed, &'static str>;

/// How many bytes [`put`] writes.
pub fn length(answer: &Answer) -> usize { written(answer, None) }
/// Writes the answer.
pub fn put(answer: &Answer, out: &mut [u8]) { written(answer, Some(out)); }
fn written(answer: &Answer, out: Option<&mut [u8]>) -> usize {
    let mut to = Put::new(out);
    match answer { Err(why) => { to.byte(0); Cow::Borrowed(*why).put(&mut to); } Ok(parsed) => { to.byte(1); parsed.put(&mut to); } }
    to.at
}

/// The answer in these bytes.
pub fn take(bytes: &[u8], locale: Locale) -> Result<Parsed, String> {
    let mut from = Take::new(bytes, locale);
    let answer = match from.byte() { Some(0) => Cow::take(&mut from).map(|why| Err(why.into_owned())), Some(1) => Parsed::take(&mut from).map(Ok), _ => None };
    answer.filter(|_| from.left.is_empty()).unwrap_or_else(|| Err(String::from("its reader gave no book")))
}

/// A book that is worked on, as it is now, and the cell it is at; none if that takes more than `most` bytes.
pub fn pack(book: &Book, at: At, most: usize) -> Option<Vec<u8>> {
    let packed = |out: Option<&mut [u8]>| {
        let mut to = Put::new(out);
        (book.locale.comma, book.locale.russian).put(&mut to);
        put_book(book, &mut to);
        at.put(&mut to);
        to.at
    };
    let length = packed(None);
    if length > most { return None; }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).ok()?;
    bytes.resize(length, 0);
    packed(Some(&mut bytes));
    Some(bytes)
}
/// The book in these bytes; its sheets have other numbers than they had.
pub fn unpack(bytes: &[u8]) -> Option<(Book, At)> {
    let mut from = Take::new(bytes, Locale::default());
    let (comma, russian) = Wire::take(&mut from)?;
    from.locale = Locale { comma, russian };
    let found = (take_book(&mut from)?, At::take(&mut from)?);
    from.left.is_empty().then_some(found)
}

struct Put<'a> { /** None: it is only counted. */ out: Option<&'a mut [u8]>, at: usize, /** Which one in their order a sheet of this number is. */ sheets: Vec<u32>, /** Those written already, by where they are. */ texts: BTreeMap<usize, u64>, formulas: BTreeMap<usize, u64> }
impl<'a> Put<'a> {
    fn new(out: Option<&'a mut [u8]>) -> Self { Self { out, at: 0, sheets: Vec::new(), texts: BTreeMap::new(), formulas: BTreeMap::new() } }
    /// One that is gone is as many as there are.
    fn sheet(&mut self, number: u32) { let at = self.sheets.get(number as usize).copied().unwrap_or(number); self.count(at as u64); }
    fn bytes(&mut self, bytes: &[u8]) {
        if let Some(out) = &mut self.out { out[self.at..self.at + bytes.len()].copy_from_slice(bytes); }
        self.at += bytes.len();
    }
    fn byte(&mut self, byte: u8) { self.bytes(&[byte]); }
    fn count(&mut self, mut count: u64) {
        while count > 0x7F { self.byte(count as u8 | 0x80); count >>= 7; }
        self.byte(count as u8);
    }
}

struct Take<'a> { left: &'a [u8], locale: Locale, sheets: u32, /** Something is of a sheet that is gone. */ gone: bool, /** The numbers the styles have here. */ styles: Vec<u16>, texts: Vec<Rc<str>>, formulas: Vec<Rc<Formula>>, depth: usize }
impl<'a> Take<'a> {
    fn new(left: &'a [u8], locale: Locale) -> Self { Self { left, locale, sheets: 0, gone: false, styles: Vec::new(), texts: Vec::new(), formulas: Vec::new(), depth: 0 } }
    fn sheet(&mut self) -> Option<u32> { let sheet = self.below(self.sheets + 1)?; self.gone |= sheet == self.sheets; Some(sheet) }
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> { let (taken, left) = self.left.split_at_checked(count)?; self.left = left; Some(taken) }
    fn byte(&mut self) -> Option<u8> { Some(self.bytes(1)?[0]) }
    fn count(&mut self) -> Option<u64> {
        let mut count = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            count |= ((byte & 0x7F) as u64) << shift;
            if byte < 0x80 { return Some(count); }
        }
        None
    }
    fn below(&mut self, end: u32) -> Option<u32> { u32::try_from(self.count()?).ok().filter(|&count| count < end) }
    /// So many things follow, each of a byte or more.
    fn many(&mut self) -> Option<usize> { usize::try_from(self.count()?).ok().filter(|&count| count <= self.left.len()) }
    fn span(&mut self, end: u32) -> Option<(u32, u32)> { let first = self.below(end)?; Some((first, self.below(end)?)).filter(|span| span.0 <= span.1) }
    fn style(&mut self) -> Option<u16> { let at = self.count()?; self.styles.get(usize::try_from(at).ok()?).copied() }
}

trait Wire: Sized { fn put(&self, to: &mut Put); fn take(from: &mut Take) -> Option<Self>; }

// --- What everything is made of ---

impl Wire for bool { fn put(&self, to: &mut Put) { to.byte(*self as u8); } fn take(from: &mut Take) -> Option<Self> { match from.byte()? { 0 => Some(false), 1 => Some(true), _ => None } } }
impl Wire for u32 { fn put(&self, to: &mut Put) { to.count(*self as u64); } fn take(from: &mut Take) -> Option<Self> { from.count()?.try_into().ok() } }
impl Wire for usize { fn put(&self, to: &mut Put) { to.count(*self as u64); } fn take(from: &mut Take) -> Option<Self> { from.count()?.try_into().ok() } }
// Below 0 the odd ones.
impl Wire for i32 { fn put(&self, to: &mut Put) { to.count(((*self << 1) ^ (*self >> 31)) as u32 as u64); } fn take(from: &mut Take) -> Option<Self> { let count = u32::take(from)?; Some((count >> 1) as i32 ^ -((count & 1) as i32)) } }
impl Wire for char { fn put(&self, to: &mut Put) { to.count(*self as u64); } fn take(from: &mut Take) -> Option<Self> { char::from_u32(u32::take(from)?) } }
impl Wire for u8 { fn put(&self, to: &mut Put) { to.byte(*self); } fn take(from: &mut Take) -> Option<Self> { from.byte() } }

/// 0 and the number's own bytes, or one more than a whole one.
impl Wire for f64 {
    fn put(&self, to: &mut Put) {
        let whole = *self as i64;
        if whole.unsigned_abs() < 1 << 48 && (whole as f64).to_bits() == self.to_bits() { to.count(((whole << 1) ^ (whole >> 63)) as u64 + 1); } else { to.byte(0); to.bytes(&self.to_le_bytes()); }
    }
    fn take(from: &mut Take) -> Option<Self> {
        match from.count()? {
            0 => Some(f64::from_le_bytes(from.bytes(8)?.try_into().ok()?)).filter(|number| number.is_finite()),
            count => { let count = count - 1; Some(((count >> 1) as i64 ^ -((count & 1) as i64)) as f64) }
        }
    }
}

impl Wire for String {
    fn put(&self, to: &mut Put) { to.count(self.len() as u64); to.bytes(self.as_bytes()); }
    fn take(from: &mut Take) -> Option<Self> { let count = from.many()?; core::str::from_utf8(from.bytes(count)?).ok().map(String::from) }
}
/// 0: it comes now; 1: the same, and it comes again; from 2 on those that came.
impl Wire for Rc<str> {
    fn put(&self, to: &mut Put) {
        let next = to.texts.len() as u64;
        if Rc::strong_count(self) < 2 { to.byte(0); } else {
            match to.texts.entry(self.as_ptr() as usize) { Entry::Occupied(known) => { let at = *known.get(); return to.count(at + 2); } Entry::Vacant(new) => { new.insert(next); } }
            to.byte(1);
        }
        to.count(self.len() as u64);
        to.bytes(self.as_bytes());
    }
    fn take(from: &mut Take) -> Option<Self> {
        let kind = from.count()?;
        if let Some(at) = kind.checked_sub(2) { return from.texts.get(usize::try_from(at).ok()?).cloned(); }
        let count = from.many()?;
        let text: Rc<str> = core::str::from_utf8(from.bytes(count)?).ok()?.into();
        if kind == 1 { from.texts.push(text.clone()); }
        Some(text)
    }
}
/// Words of a reader, which are shown.
impl Wire for Cow<'static, str> {
    fn put(&self, to: &mut Put) { to.count(self.len() as u64); to.bytes(self.as_bytes()); }
    fn take(from: &mut Take) -> Option<Self> { String::take(from).filter(|words| words.len() <= WORDS && !words.contains(char::is_control)).map(Cow::Owned) }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, to: &mut Put) { self.is_some().put(to); if let Some(its) = self { its.put(to); } }
    fn take(from: &mut Take) -> Option<Self> { Some(if bool::take(from)? { Some(T::take(from)?) } else { None }) }
}
impl<T: Wire> Wire for Vec<T> {
    fn put(&self, to: &mut Put) { to.count(self.len() as u64); for its in self { its.put(to); } }
    fn take(from: &mut Take) -> Option<Self> { (0..from.many()?).map(|_| T::take(from)).collect() }
}
impl<T: Wire, const N: usize> Wire for [T; N] {
    fn put(&self, to: &mut Put) { for its in self { its.put(to); } }
    fn take(from: &mut Take) -> Option<Self> { (0..N).map(|_| T::take(from)).collect::<Option<Vec<T>>>()?.try_into().ok() }
}
impl<A: Wire, B: Wire> Wire for (A, B) { fn put(&self, to: &mut Put) { self.0.put(to); self.1.put(to); } fn take(from: &mut Take) -> Option<Self> { Some((A::take(from)?, B::take(from)?)) } }

// Kinds that have nothing beside them, by their place in a list.
macro_rules! one_of { ($($type:ty: $list:expr),* $(,)?) => { $(impl Wire for $type {
    fn put(&self, to: &mut Put) { to.byte($list.iter().position(|other| other == self).map_or(u8::MAX, |at| at as u8)); }
    fn take(from: &mut Take) -> Option<Self> { $list.get(from.byte()? as usize).copied() }
})* } }
one_of! {
    Error: [Error::Null, Error::Div0, Error::Value, Error::Ref, Error::Name, Error::Num, Error::NA, Error::Circ],
    Operator: [Operator::Add, Operator::Subtract, Operator::Multiply, Operator::Divide, Operator::Power, Operator::Join, Operator::Same, Operator::Other, Operator::Less, Operator::LessOrSame, Operator::More, Operator::MoreOrSame],
    Side: [Side::Usual, Side::Left, Side::Middle, Side::Right],
    Has: [Has::Within, Has::Not, Has::Begins, Has::Ends],
    Span: [Span::Yesterday, Span::Today, Span::Tomorrow, Span::Last7, Span::LastWeek, Span::ThisWeek, Span::NextWeek, Span::LastMonth, Span::ThisMonth, Span::NextMonth, Span::LastYear, Span::ThisYear, Span::NextYear],
    rules::Axis: [rules::Axis::Zero, rules::Axis::Middle, rules::Axis::None],
    Then: [Then::Marks, Then::All, Then::Nothing],
    chart::Kind: chart::KINDS.map(|(kind, _)| kind),
    Stack: chart::STACKS.map(|(stack, _)| stack),
    Charset: charset::ALL,
    Shape: [Shape::Cell, Shape::Cells, Shape::Columns, Shape::Rows],
}
// Kinds that are their parts one after another.
macro_rules! parts_of { ($($type:ty { $($part:ident),* $(,)? })*) => { $(impl Wire for $type {
    fn put(&self, to: &mut Put) { $(self.$part.put(to);)* }
    fn take(from: &mut Take) -> Option<Self> { Some(Self { $($part: Wire::take(from)?),* }) }
})* } }
parts_of! {
    Bounds { from, to, step }
    Series { name, values, across, colour }
    Rule { areas, kind }
    Manner { separator, comma, mark, returns }
    Reading { separator, charset, comma, day_first }
}
macro_rules! in_rc { ($($type:ty),*) => { $(impl Wire for Rc<$type> { fn put(&self, to: &mut Put) { (**self).put(to); } fn take(from: &mut Take) -> Option<Self> { <$type>::take(from).map(Rc::new) } })* } }
in_rc!(Rule, Paint, Chart, chart::Kept);

/// 0xRRGGBB.
struct Colour(u32);
impl Wire for Colour { fn put(&self, to: &mut Put) { self.0.put(to); } fn take(from: &mut Take) -> Option<Self> { from.below(1 << 24).map(Self) } }
fn colour(from: &mut Take) -> Option<u32> { Some(Colour::take(from)?.0) }
fn some_colour(from: &mut Take) -> Option<Option<u32>> { Some(<Option<Colour> as Wire>::take(from)?.map(|colour| colour.0)) }

// --- Places and formulas ---

impl Wire for At {
    fn put(&self, to: &mut Put) { to.sheet(self.sheet); self.column.put(to); self.row.put(to); }
    fn take(from: &mut Take) -> Option<Self> { let sheets = from.sheets; Some(Self { sheet: from.below(sheets)?, column: from.below(COLUMNS)?, row: from.below(ROWS)? }) }
}
impl Wire for Area {
    fn put(&self, to: &mut Put) { to.sheet(self.sheet); self.columns.put(to); self.rows.put(to); }
    fn take(from: &mut Take) -> Option<Self> { Some(Self { sheet: from.sheet()?, columns: from.span(COLUMNS)?, rows: from.span(ROWS)? }) }
}

impl Wire for Range {
    fn put(&self, to: &mut Put) {
        self.shape.put(to);
        self.sheet.is_some().put(to);
        if let Some(sheet) = self.sheet { to.sheet(sheet); }
        for corner in [self.from, self.to] { for axis in [corner.column, corner.row] { axis.fixed.put(to); axis.at.put(to); } }
    }
    fn take(from: &mut Take) -> Option<Self> {
        let shape = Shape::take(from)?;
        let sheet = if bool::take(from)? { Some(from.sheet()?) } else { None };
        let mut axis = |size: u32| { let (fixed, at) = <(bool, i32)>::take(from)?; (at.unsigned_abs() < size && (at >= 0 || !fixed)).then_some(Axis { fixed, at }) };
        let mut corner = || Some(Corner { column: axis(COLUMNS)?, row: axis(ROWS)? });
        Some(Self { sheet, shape, from: corner()?, to: corner()? })
    }
}

impl Wire for Expression {
    fn put(&self, to: &mut Put) {
        match self {
            Self::Number(number) => { to.byte(0); number.put(to); }
            Self::Text(text) => { to.byte(1); text.put(to); }
            Self::Logical(logical) => to.byte(2 + *logical as u8),
            Self::Error(error) => { to.byte(4); error.put(to); }
            Self::Range(range) => { to.byte(5); range.put(to); }
            Self::Name(name) => { to.byte(6); name.put(to); }
            Self::Missing => to.byte(7),
            Self::Group(inner) => { to.byte(8); inner.put(to); }
            Self::Minus(inner) => { to.byte(9); inner.put(to); }
            Self::Plus(inner) => { to.byte(10); inner.put(to); }
            Self::Percent(inner) => { to.byte(11); inner.put(to); }
            Self::Chain(first, rest) => { to.byte(12); first.put(to); rest.put(to); }
            Self::Call(function, arguments) => { to.byte(13); to.count(*function as u64); arguments.put(to); }
            Self::Unknown(name, arguments) => { to.byte(14); name.put(to); arguments.put(to); }
        }
    }
    fn take(from: &mut Take) -> Option<Self> {
        if from.depth == DEEPEST { return None; }
        from.depth += 1;
        let expression = match from.byte()? {
            0 => Self::Number(f64::take(from)?),
            1 => Self::Text(Wire::take(from)?),
            2 => Self::Logical(false),
            3 => Self::Logical(true),
            4 => Self::Error(Error::take(from)?),
            5 => Self::Range(Range::take(from)?),
            6 => Self::Name(Wire::take(from)?),
            7 => Self::Missing,
            8 => Self::Group(Self::take(from)?.into()),
            9 => Self::Minus(Self::take(from)?.into()),
            10 => Self::Plus(Self::take(from)?.into()),
            11 => Self::Percent(Self::take(from)?.into()),
            12 => Self::Chain(Self::take(from)?.into(), <Vec<(Operator, Self)>>::take(from).filter(|rest| !rest.is_empty())?),
            // A function counts on having as many as it says.
            13 => {
                let number = from.below(functions::ALL.len() as u32)?;
                let function = &functions::ALL[number as usize];
                Self::Call(number as u16, <Vec<Self>>::take(from).filter(|arguments| (function.least as usize..=function.most as usize).contains(&arguments.len()))?)
            }
            14 => Self::Unknown(Wire::take(from)?, <Vec<Self>>::take(from).filter(|arguments| arguments.len() <= u8::MAX as usize)?),
            _ => return None,
        };
        from.depth -= 1;
        Some(expression)
    }
}

/// As a text; a cell's formula is held by the run of its cells too.
impl Wire for Rc<Formula> {
    fn put(&self, to: &mut Put) {
        let next = to.formulas.len() as u64;
        if Rc::strong_count(self) < 3 { to.byte(0); } else {
            match to.formulas.entry(Rc::as_ptr(self) as usize) { Entry::Occupied(known) => { let at = *known.get(); return to.count(at + 2); } Entry::Vacant(new) => { new.insert(next); } }
            to.byte(1);
        }
        self.expression.put(to);
    }
    fn take(from: &mut Take) -> Option<Self> {
        let kind = from.count()?;
        if let Some(at) = kind.checked_sub(2) { return from.formulas.get(usize::try_from(at).ok()?).cloned(); }
        from.depth = 0;
        let formula = Rc::new(Formula::of(Expression::take(from)?));
        if kind == 1 { from.formulas.push(formula.clone()); }
        Some(formula)
    }
}

// --- How it looks ---

impl Wire for Face {
    fn put(&self, to: &mut Put) { self.bold.put(to); self.slanted.put(to); self.side.put(to); self.ink.put(to); self.ground.put(to); self.kept.put(to); }
    fn take(from: &mut Take) -> Option<Self> { Some(Self { bold: Wire::take(from)?, slanted: Wire::take(from)?, side: Wire::take(from)?, ink: some_colour(from)?, ground: some_colour(from)?, kept: kept(from)? }) }
}
// What a file says of a look beside it: by numbers of a list.
fn kept(from: &mut Take) -> Option<crate::face::Kept> { crate::face::Kept::take(from).filter(|kept| kept.iter().all(|(at, _)| cell_styles::is_kept(*at))) }

impl Wire for Paint {
    fn put(&self, to: &mut Put) { self.name.put(to); self.bold.put(to); self.slanted.put(to); self.side.put(to); self.ink.put(to); self.ground.put(to); self.format.put(to); self.kept.put(to); self.then.put(to); }
    fn take(from: &mut Take) -> Option<Self> {
        let colour = |from: &mut Take| Some(if bool::take(from)? { Some(some_colour(from)?) } else { None });
        Some(Self { name: Wire::take(from)?, bold: Wire::take(from)?, slanted: Wire::take(from)?, side: Wire::take(from)?, ink: colour(from)?, ground: colour(from)?, format: Wire::take(from)?, kept: kept(from)?, then: Wire::take(from)? })
    }
}

impl Wire for Mark {
    fn put(&self, to: &mut Put) {
        match self {
            Self::Least => to.byte(0),
            Self::Most => to.byte(1),
            Self::LeastOr0 => to.byte(2),
            Self::MostOr0 => to.byte(3),
            Self::Number(number) => { to.byte(4); number.put(to); }
            Self::Percent(share) => { to.byte(5); share.put(to); }
            Self::Percentile(share) => { to.byte(6); share.put(to); }
            Self::Formula(formula) => { to.byte(7); formula.put(to); }
        }
    }
    fn take(from: &mut Take) -> Option<Self> {
        Some(match from.byte()? {
            0 => Self::Least, 1 => Self::Most, 2 => Self::LeastOr0, 3 => Self::MostOr0,
            4 => Self::Number(Wire::take(from)?), 5 => Self::Percent(Wire::take(from)?), 6 => Self::Percentile(Wire::take(from)?), 7 => Self::Formula(Wire::take(from)?),
            _ => return None,
        })
    }
}

impl Wire for Bar {
    fn put(&self, to: &mut Put) {
        self.from.put(to); self.to.put(to); self.ink.put(to); self.below.put(to); self.shortest.put(to); self.longest.put(to); self.axis.put(to); self.alone.put(to);
        to.count(self.kept.len() as u64);
        for (name, value) in &self.kept { one(&conditions::KEPT, name, to); value.put(to); }
    }
    fn take(from: &mut Take) -> Option<Self> {
        Some(Self {
            from: Wire::take(from)?, to: Wire::take(from)?, ink: colour(from)?, below: colour(from)?, shortest: Wire::take(from)?, longest: Wire::take(from)?, axis: Wire::take(from)?, alone: Wire::take(from)?,
            kept: (0..from.many()?).map(|_| Some((name(&conditions::KEPT, from)?, Wire::take(from)?))).collect::<Option<_>>()?,
        })
    }
}
// One of the names that go into files: only those of the list ever do.
fn one(names: &[&str], name: &str, to: &mut Put) { to.byte(names.iter().position(|other| *other == name).map_or(u8::MAX, |at| at as u8)); }
fn name(names: &[&'static str], from: &mut Take) -> Option<&'static str> { names.get(from.byte()? as usize).copied() }

impl Wire for Test {
    fn put(&self, to: &mut Put) {
        match self {
            Self::Compare(operator, formula) => { to.byte(0); operator.put(to); formula.put(to); }
            Self::Between(inside, first, second) => { to.byte(1); inside.put(to); first.put(to); second.put(to); }
            Self::Formula(formula) => { to.byte(2); formula.put(to); }
            Self::Text(has, formula) => { to.byte(3); has.put(to); formula.put(to); }
            Self::Repeated(often) => { to.byte(4); often.put(to); }
            Self::Among { largest, share, count } => { to.byte(5); largest.put(to); share.put(to); count.put(to); }
            Self::Average { above, same } => { to.byte(6); above.put(to); same.put(to); }
            Self::Error(error) => { to.byte(7); error.put(to); }
            Self::Day(span) => { to.byte(8); span.put(to); }
        }
    }
    fn take(from: &mut Take) -> Option<Self> {
        Some(match from.byte()? {
            0 => Self::Compare(Wire::take(from)?, Wire::take(from)?),
            1 => Self::Between(Wire::take(from)?, Wire::take(from)?, Wire::take(from)?),
            2 => Self::Formula(Wire::take(from)?),
            3 => Self::Text(Wire::take(from)?, Wire::take(from)?),
            4 => Self::Repeated(Wire::take(from)?),
            5 => Self::Among { largest: Wire::take(from)?, share: Wire::take(from)?, count: Wire::take(from)? },
            6 => Self::Average { above: Wire::take(from)?, same: Wire::take(from)? },
            7 => Self::Error(Wire::take(from)?),
            8 => Self::Day(Wire::take(from)?),
            _ => return None,
        })
    }
}

impl Wire for rules::Kind {
    fn put(&self, to: &mut Put) {
        match self {
            Self::When(test, paint) => { to.byte(0); test.put(to); paint.put(to); }
            Self::Scale(marks) => { to.byte(1); marks.put(to); }
            Self::Bar(bar) => { to.byte(2); bar.put(to); }
            Self::Signs { set, marks, alone, reversed } => { to.byte(3); set.put(to); marks.put(to); alone.put(to); reversed.put(to); }
        }
    }
    fn take(from: &mut Take) -> Option<Self> {
        Some(match from.byte()? {
            0 => Self::When(Wire::take(from)?, Wire::take(from)?),
            1 => Self::Scale(<Vec<(Mark, Colour)>>::take(from)?.into_iter().map(|(mark, colour)| (mark, colour.0)).collect()),
            2 => Self::Bar(Wire::take(from)?),
            3 => Self::Signs { set: Wire::take(from)?, marks: Wire::take(from)?, alone: Wire::take(from)?, reversed: Wire::take(from)? },
            _ => return None,
        })
    }
}

impl Wire for Shown {
    fn put(&self, to: &mut Put) {
        match self {
            Self::Among(texts) => { to.byte(0); to.count(texts.len() as u64); for text in texts { text.put(to); } }
            Self::Where { tests, any } => { to.byte(1); tests.put(to); any.put(to); }
        }
    }
    fn take(from: &mut Take) -> Option<Self> {
        Some(match from.byte()? {
            0 => Self::Among((0..from.many()?).map(|_| String::take(from)).collect::<Option<_>>()?),
            1 => Self::Where { tests: Wire::take(from)?, any: Wire::take(from)? },
            _ => return None,
        })
    }
}
impl Wire for Filter {
    fn put(&self, to: &mut Put) { self.columns.put(to); self.rows.put(to); to.count(self.tests.len() as u64); for (column, test) in &self.tests { column.put(to); test.put(to); } }
    fn take(from: &mut Take) -> Option<Self> {
        let (columns, rows) = (from.span(COLUMNS)?, from.span(ROWS)?);
        let tests = (0..from.many()?).map(|_| Some((from.below(columns.1 + 1).filter(|column| *column >= columns.0)?, Wire::take(from)?))).collect::<Option<_>>()?;
        Some(Self { columns, rows, tests })
    }
}

// --- Charts ---

impl Wire for Named {
    fn put(&self, to: &mut Put) { match self { Self::No => to.byte(0), Self::Cells(area) => { to.byte(1); area.put(to); } Self::Text(text) => { to.byte(2); text.put(to); } } }
    fn take(from: &mut Take) -> Option<Self> { Some(match from.byte()? { 0 => Self::No, 1 => Self::Cells(Wire::take(from)?), 2 => Self::Text(Wire::take(from)?), _ => return None }) }
}
impl Wire for Place {
    fn put(&self, to: &mut Put) { self.cell.put(to); self.offset.put(to); self.size.put(to); }
    fn take(from: &mut Take) -> Option<Self> { Some(Self { cell: if bool::take(from)? { Some((from.below(COLUMNS)?, from.below(ROWS)?)) } else { None }, offset: Wire::take(from)?, size: Wire::take(from)? }) }
}
impl Wire for chart::Kept {
    fn put(&self, to: &mut Put) {
        self.office.put(to);
        to.count(self.parts.len() as u64);
        for (name, bytes) in &self.parts { one(&PARTS, name, to); to.count(bytes.len() as u64); to.bytes(bytes); }
        self.addresses.put(to); self.every.put(to); self.more.put(to);
    }
    fn take(from: &mut Take) -> Option<Self> {
        let office = bool::take(from)?;
        let parts = (0..from.many()?).map(|_| { let name = name(&PARTS, from)?; let count = from.many()?; Some((name, from.bytes(count)?.into())) }).collect::<Option<_>>()?;
        Some(Self { office, parts, addresses: Wire::take(from)?, every: Wire::take(from)?, more: Wire::take(from)? })
    }
}
/// Its number is one of this program's.
impl Wire for Chart {
    fn put(&self, to: &mut Put) {
        self.name.put(to); self.kind.put(to); self.stack.put(to); self.title.put(to); self.titles.put(to); self.bounds.put(to); self.legend.put(to);
        self.names.put(to); self.series.put(to); self.hidden.put(to); self.upwards.put(to); self.place.put(to); self.kept.put(to);
    }
    fn take(from: &mut Take) -> Option<Self> {
        Some(Self {
            id: chart::next_id(), name: Wire::take(from)?, kind: Wire::take(from)?, stack: Wire::take(from)?, title: Wire::take(from)?, titles: Wire::take(from)?, bounds: Wire::take(from)?, legend: Wire::take(from)?,
            names: Wire::take(from)?, series: <Vec<Series>>::take(from).filter(|series| series.len() <= SERIES)?, hidden: Wire::take(from)?, upwards: Wire::take(from)?, place: Wire::take(from)?, kept: Wire::take(from)?,
        })
    }
}

// --- Sheets ---

impl Wire for Look {
    fn put(&self, to: &mut Put) {
        to.count(self.widths.len() as u64);
        for (column, width) in &self.widths { column.put(to); to.count(*width as u64); }
        // Rows and runs of them go up: how far from the one before.
        to.count(self.hidden.len() as u64);
        let mut next = 0;
        for row in &self.hidden { to.count((row - next) as u64); next = row + 1; }
        self.frozen.put(to);
        self.filter.put(to);
        to.count(self.filtered.runs().len() as u64);
        for run in self.filtered.runs() { run.put(to); }
        for lines in [&self.columns, &self.rows] { to.count(lines.runs().len() as u64); for (first, last, style) in lines.runs() { (*first, *last).put(to); to.count(*style as u64); } }
        self.rules.put(to);
        self.charts.put(to);
    }
    fn take(from: &mut Take) -> Option<Self> {
        let mut look = Self::default();
        for _ in 0..from.many()? { let column = from.below(COLUMNS)?; look.widths.insert(column, from.count()?.try_into().ok()?); }
        let mut next = 0;
        for _ in 0..from.many()? { let row = from.below(ROWS - next)? + next; look.hidden.insert(row); next = row + 1; }
        look.frozen = (from.below(COLUMNS)?, from.below(ROWS)?);
        look.filter = Wire::take(from)?;
        let mut next = 0;
        for _ in 0..from.many()? { let run = from.span(ROWS).filter(|run| run.0 >= next)?; look.filtered.add(run); next = run.1 + 1; }
        for (lines, size) in [(&mut look.columns, COLUMNS), (&mut look.rows, ROWS)] { for _ in 0..from.many()? { let run = from.span(size).filter(|run| run.0 >= lines.used())?; lines.set(run, Some(from.style()?)); } }
        look.rules = Wire::take(from)?;
        look.charts = Wire::take(from)?;
        (look.rules.iter().map(|rule| rule.areas.len()).sum::<usize>() <= AREAS && look.charts.len() <= CHARTS).then_some(look)
    }
}

// A cell's first byte: what its value is, whether it has a formula, and its style if that is one of the first.
const FORMULA: u8 = 8;
const STYLE: u32 = 4;
const OTHER: u8 = 15;

fn put_cell(cell: &Cell, to: &mut Put) {
    let kind = match &cell.value { Value::Empty => 0, Value::Number(_) => 1, Value::Text(_) => 2, Value::Logical(false) => 3, Value::Logical(true) => 4, Value::Error(_) => 5 };
    let style = u8::try_from(cell.style).unwrap_or(OTHER).min(OTHER);
    to.byte(kind | if cell.formula.is_some() { FORMULA } else { 0 } | style << STYLE);
    if style == OTHER { to.count(cell.style as u64); }
    match &cell.value { Value::Number(number) => number.put(to), Value::Text(text) => text.put(to), Value::Error(error) => error.put(to), _ => {} }
    if let Some(formula) = &cell.formula { formula.put(to); }
}
fn take_cell(from: &mut Take) -> Option<Cell> {
    let kind = from.byte()?;
    let style = match kind >> STYLE { OTHER => from.style()?, at => *from.styles.get(at as usize)? };
    let value = match kind & 7 { 0 => Value::Empty, 1 => Value::Number(Wire::take(from)?), 2 => Value::Text(Wire::take(from)?), 3 => Value::Logical(false), 4 => Value::Logical(true), 5 => Value::Error(Wire::take(from)?), _ => return None };
    Some(Cell { value, formula: if kind & FORMULA != 0 { Some(Wire::take(from)?) } else { None }, style, state: State::Done })
}

/// A book in which all is computed. A sheet is known by its place in their order, as it is numbered in a book just read.
fn put_book(book: &Book, to: &mut Put) {
    to.sheets = alloc::vec![book.sheets().len() as u32; book.numbers()];
    for (place, &sheet) in (0..).zip(book.sheets()) { if let Some(number) = to.sheets.get_mut(sheet as usize) { *number = place; } }
    to.count(book.sheets().len() as u64);
    let sheets = || book.sheets().iter().filter_map(|&sheet| book.sheet(sheet));
    for sheet in sheets() { sheet.name.put(to); }
    to.count(book.styles().len() as u64);
    book.usual.put(to);
    for style in book.styles() { style.format.put(to); style.face.put(to); }
    to.count(book.names.len() as u64);
    for (name, area) in &book.names { name.put(to); area.ok().put(to); }
    for sheet in sheets() {
        sheet.look.put(to);
        let columns = || sheet.columns_in((0, COLUMNS - 1)).filter(|(_, column)| !column.is_empty());
        to.count(columns().count() as u64);
        for (column, cells) in columns() {
            column.put(to);
            to.count(cells.len() as u64);
            let mut next = 0;
            for (&row, cell) in cells.iter() { to.count((row - next) as u64); next = row + 1; put_cell(cell, to); }
        }
    }
}
fn take_book(from: &mut Take) -> Option<Book> {
    from.sheets = from.many().filter(|sheets| (1..=SHEETS).contains(sheets))? as u32;
    let mut book = Book::new(&String::take(from)?, from.locale);
    for _ in 1..from.sheets { book.add_read_sheet(&String::take(from)?); }
    let styles = from.many().filter(|&styles| styles > 0)?;
    let usual = kept(from)?;
    // The first is the usual one, whose format is no other's.
    <Rc<str>>::take(from).filter(|format| **format == *crate::book::GENERAL)?;
    book.set_usual(Face::take(from)?, usual);
    from.styles.push(0);
    for _ in 1..styles { let format = <Rc<str>>::take(from)?; let style = book.style_of(&format, Face::take(from)?).ok()?; from.styles.push(style); }
    for _ in 0..from.many()? {
        let name = <Rc<str>>::take(from)?;
        // None: its cells are gone.
        let area: Option<Area> = Wire::take(from)?;
        if area.is_some_and(|area| area.sheet == from.sheets) { return None; }
        book.name(&name, Some(area.unwrap_or(Area::cell(At { sheet: 0, column: 0, row: 0 })))).ok()?;
        if area.is_none() { if let Some((_, area)) = book.names.last_mut() { *area = Err(Error::Ref); } }
    }
    let mut left = CELLS;
    for sheet in 0..from.sheets {
        let look = Look::take(from)?;
        book.set_look(sheet, look);
        let mut first = 0;
        for _ in 0..from.many()? {
            let column = from.below(COLUMNS).filter(|column| *column >= first)?;
            first = column + 1;
            let (mut cells, mut next) = (Column::new(), 0);
            let count = from.many()?;
            left = left.checked_sub(count)?;
            for _ in 0..count { let row = from.below(ROWS - next)? + next; next = row + 1; cells.insert(row, take_cell(from)?); }
            book.sheet_mut(sheet)?.lay(column, cells);
        }
    }
    // A sheet added later is not taken for it.
    if from.gone { book.leave_number(); }
    Some(book)
}

impl Wire for Kind {
    fn put(&self, to: &mut Put) { match self { Self::Ods => to.byte(0), Self::Xlsx(_) => to.byte(1), Self::Text(manner) => { to.byte(2); manner.put(to); } } }
    fn take(from: &mut Take) -> Option<Self> { Some(match from.byte()? { 0 => Self::Ods, 1 => Self::Xlsx(Sort::default()), 2 => Self::Text(Wire::take(from)?), _ => return None }) }
}
impl Wire for Parsed {
    fn put(&self, to: &mut Put) { put_book(&self.book, to); self.at.put(to); self.kind.put(to); self.left.put(to); self.reading.put(to); }
    fn take(from: &mut Take) -> Option<Self> { Some(Self { book: take_book(from)?, at: Wire::take(from)?, kind: Wire::take(from)?, left: Wire::take(from)?, reading: Wire::take(from)? }) }
}
