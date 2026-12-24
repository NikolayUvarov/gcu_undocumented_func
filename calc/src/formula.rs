//! Formulas (259-APP-0288): read from what a user types, kept as a tree whose references count from the cell that holds
//! it, and written back. A formula copied along a column is thus the same tree in every cell, held once.
//!
//! The operators and their order are OpenFormula's (ODF 1.3 part 4, 5.5): a sign before a number binds closer than `^`,
//! so that `-2^2` is 4, and `^` goes from left to right, so that `2^3^2` is 64.
use crate::functions;
use crate::value::{read, Error, Locale};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// A sheet's size, as other spreadsheets have it: columns A to XFD.
pub const ROWS: u32 = 1 << 20;
pub const COLUMNS: u32 = 1 << 14;
/// Characters in a formula, and how deep its parentheses, signs and functions go.
pub const LENGTH: usize = 8192;
pub const DEPTH: usize = 64;

/// A cell of a book: the sheet's number, which it keeps under another name or place, the column and the row from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct At { pub sheet: u32, pub column: u32, pub row: u32 }

/// Cells of one sheet, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area { pub sheet: u32, pub columns: (u32, u32), pub rows: (u32, u32) }

impl Area {
    pub fn cell(at: At) -> Self { Self { sheet: at.sheet, columns: (at.column, at.column), rows: (at.row, at.row) } }
    pub fn width(&self) -> u32 { self.columns.1 - self.columns.0 + 1 }
    pub fn height(&self) -> u32 { self.rows.1 - self.rows.0 + 1 }
    /// The only cell of it, if there is one.
    pub fn single(&self) -> Option<At> { (self.width() == 1 && self.height() == 1).then_some(At { sheet: self.sheet, column: self.columns.0, row: self.rows.0 }) }
    pub fn has(&self, at: At) -> bool { at.sheet == self.sheet && (self.columns.0..=self.columns.1).contains(&at.column) && (self.rows.0..=self.rows.1).contains(&at.row) }
}

/// A row or a column in a reference: `$5` is the fifth wherever the formula is, `5` so many from the formula's cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis { pub fixed: bool, pub at: i32 }

impl Axis {
    fn new(fixed: bool, at: u32, from: u32) -> Self { Self { fixed, at: if fixed { at as i32 } else { at as i32 - from as i32 } } }
    /// The row or column it is for a formula at `from`, if the sheet has it.
    pub fn place(self, from: u32, size: u32) -> Option<u32> { let at = if self.fixed { self.at } else { self.at + from as i32 }; (0..size as i32).contains(&at).then_some(at as u32) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner { pub column: Axis, pub row: Axis }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape { Cell, Cells, /** A:C */ Columns, /** 1:3 */ Rows }

/// A reference: a cell or a range, of the formula's own sheet or of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range { pub sheet: Option<u32>, pub shape: Shape, pub from: Corner, pub to: Corner }

fn ordered(a: u32, b: u32) -> (u32, u32) { (a.min(b), a.max(b)) }

impl Range {
    /// The cells it is for a formula at `at`; none where the sheet ends before them.
    pub fn area(&self, at: At) -> Option<Area> {
        let columns = ordered(self.from.column.place(at.column, COLUMNS)?, self.to.column.place(at.column, COLUMNS)?);
        let rows = ordered(self.from.row.place(at.row, ROWS)?, self.to.row.place(at.row, ROWS)?);
        Some(Area { sheet: self.sheet.unwrap_or(at.sheet), columns, rows })
    }
    /// The reference to `area` from a formula at `at`, with `$` everywhere.
    pub fn fixed(area: Area) -> Self {
        let corner = |column: u32, row: u32| Corner { column: Axis { fixed: true, at: column as i32 }, row: Axis { fixed: true, at: row as i32 } };
        let shape = if area.single().is_some() { Shape::Cell } else if area.rows == (0, ROWS - 1) { Shape::Columns } else if area.columns == (0, COLUMNS - 1) { Shape::Rows } else { Shape::Cells };
        Self { sheet: Some(area.sheet), shape, from: corner(area.columns.0, area.rows.0), to: corner(area.columns.1, area.rows.1) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator { Add, Subtract, Multiply, Divide, Power, Join, Same, Other, Less, LessOrSame, More, MoreOrSame }

impl Operator {
    pub fn sign(self) -> &'static str { match self { Self::Add => "+", Self::Subtract => "-", Self::Multiply => "*", Self::Divide => "/", Self::Power => "^", Self::Join => "&", Self::Same => "=", Self::Other => "<>", Self::Less => "<", Self::LessOrSame => "<=", Self::More => ">", Self::MoreOrSame => ">=" } }
}

/// The operators from the last done to the first; those of a row go from left to right.
const LEVELS: [&[(&str, Operator)]; 5] = [
    &[("<>", Operator::Other), ("<=", Operator::LessOrSame), (">=", Operator::MoreOrSame), ("=", Operator::Same), ("<", Operator::Less), (">", Operator::More)],
    &[("&", Operator::Join)],
    &[("+", Operator::Add), ("-", Operator::Subtract), ("\u{2212}", Operator::Subtract)],
    &[("*", Operator::Multiply), ("/", Operator::Divide)],
    &[("^", Operator::Power)],
];

#[derive(Clone, Debug, PartialEq)]
pub enum Expression {
    Number(f64),
    Text(Rc<str>),
    Logical(bool),
    Error(Error),
    Range(Range),
    /// A named range, looked up when the formula is computed.
    Name(Rc<str>),
    /// An argument left out: the second one of `IF(A1;;5)`.
    Missing,
    /// Parentheses are kept as the user put them.
    Group(Box<Expression>),
    Minus(Box<Expression>),
    Plus(Box<Expression>),
    Percent(Box<Expression>),
    /// Operators of one level in a row: a long sum is not a deep tree.
    Chain(Box<Expression>, Vec<(Operator, Expression)>),
    /// The function's number in [`functions::ALL`].
    Call(u16, Vec<Expression>),
    /// A function there is none of: kept, shown, and `#NAME?` when computed.
    Unknown(Rc<str>, Vec<Expression>),
}

/// The names a formula uses for sheets.
pub trait Names {
    fn sheet(&self, name: &str) -> Option<u32>;
    fn sheet_name(&self, sheet: u32) -> Option<&str>;
}

/// What is wrong with a formula, and at which character of it, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wrong { pub at: usize, pub why: &'static str }

#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub expression: Expression,
    /// All references in it, for what depends on what.
    pub ranges: Box<[Range]>,
    pub names: Box<[Rc<str>]>,
    /// It has TODAY, NOW or RAND.
    pub volatile: bool,
}

impl Formula {
    /// The formula `text` is, without the `=` before it, for the cell `at`.
    pub fn new(text: &str, at: At, names: &dyn Names, locale: Locale) -> Result<Self, Wrong> {
        let text: Vec<char> = text.chars().collect();
        if text.len() > LENGTH { return Err(Wrong { at: LENGTH, why: "the formula is too long" }); }
        let mut parser = Parser { text: &text, at: 0, cell: at, names, locale, depth: 0 };
        let expression = parser.level(0)?;
        parser.spaces();
        if parser.at < text.len() { return Err(parser.wrong(if text[parser.at] == ')' { "a ) without its (" } else { "an operator is expected here" })); }
        Ok(Self::of(expression))
    }

    pub fn of(expression: Expression) -> Self {
        let (mut ranges, mut names, mut volatile) = (Vec::new(), Vec::new(), false);
        expression.each(&mut |part| match part {
            Expression::Range(range) => if !ranges.contains(range) { ranges.push(*range) },
            Expression::Name(name) => names.push(name.clone()),
            Expression::Call(function, _) => volatile |= functions::ALL[*function as usize].volatile,
            _ => {}
        });
        Self { expression, ranges: ranges.into(), names: names.into(), volatile }
    }

    /// As the user reads it in the cell `at`, without the `=`.
    pub fn text(&self, at: At, names: &dyn Names, locale: Locale) -> String {
        let mut out = String::new();
        self.expression.write(&mut out, at, names, locale);
        out
    }

    /// The formula as it is after `shift`, when its cell went from `from` to `to`; none if it stays the same.
    pub fn shifted(&self, shift: Shift, from: At, to: At) -> Option<Self> {
        let touched = |range: &Range| range.shifted(shift, from, to) != Some(*range);
        if !self.ranges.iter().any(touched) { return None; }
        Some(Self::of(self.expression.mapped(&|range| range.shifted(shift, from, to))))
    }
}

/// Rows or columns put into a sheet before `at`, or taken out from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift { pub sheet: u32, pub rows: bool, pub at: u32, /** Below 0: taken out. */ pub count: i32 }

impl Shift {
    fn size(&self) -> u32 { if self.rows { ROWS } else { COLUMNS } }
    /// Where a row or column goes; none if it is taken out or leaves the sheet.
    pub fn place(&self, at: u32) -> Option<u32> { self.span((at, at)).map(|span| span.0) }
    /// Where rows or columns from the first to the last go: a range grows by what is put into it.
    pub fn span(&self, (first, last): (u32, u32)) -> Option<(u32, u32)> {
        let count = self.count.unsigned_abs();
        if self.count >= 0 {
            let first = if first >= self.at { first.checked_add(count)? } else { first };
            let last = if last >= self.at { last.saturating_add(count) } else { last };
            (first < self.size()).then_some((first, last.min(self.size() - 1)))
        } else {
            let end = self.at.saturating_add(count);
            let first = if first >= end { first - count } else { first.min(self.at) };
            // The one after the last, so that it does not go below 0.
            let after = if last >= end { last + 1 - count } else { (last + 1).min(self.at) };
            (first < after).then(|| (first, after - 1))
        }
    }
}

impl Range {
    fn shifted(&self, shift: Shift, from: At, to: At) -> Option<Self> {
        let Some(area) = self.area(from) else { return Some(*self) };
        let mut range = *self;
        let axes = |corner: Corner| if shift.rows { corner.row } else { corner.column };
        let (base, base_to) = if shift.rows { (from.row, to.row) } else { (from.column, to.column) };
        let whole = matches!((self.shape, shift.rows), (Shape::Columns, true) | (Shape::Rows, false));
        let span = if shift.rows { area.rows } else { area.columns };
        let moved = if area.sheet == shift.sheet && !whole { shift.span(span)? } else { span };
        // The corners stay in the order the user gave them.
        let turned = axes(self.from).place(base, shift.size()) > axes(self.to).place(base, shift.size());
        let (first, last) = if turned { (moved.1, moved.0) } else { moved };
        for (corner, at) in [(&mut range.from, first), (&mut range.to, last)] {
            let axis = if shift.rows { &mut corner.row } else { &mut corner.column };
            *axis = Axis::new(axis.fixed, at, base_to);
        }
        Some(range)
    }
}

impl Expression {
    fn each(&self, f: &mut dyn FnMut(&Expression)) {
        f(self);
        match self {
            Self::Group(inner) | Self::Minus(inner) | Self::Plus(inner) | Self::Percent(inner) => inner.each(f),
            Self::Chain(first, rest) => { first.each(f); for (_, part) in rest { part.each(f); } }
            Self::Call(_, arguments) | Self::Unknown(_, arguments) => for argument in arguments { argument.each(f); },
            _ => {}
        }
    }

    // The same with other references; one that is no more is #REF!.
    fn mapped(&self, f: &dyn Fn(&Range) -> Option<Range>) -> Self {
        let inside = |inner: &Expression| Box::new(inner.mapped(f));
        let all = |arguments: &[Expression]| arguments.iter().map(|argument| argument.mapped(f)).collect();
        match self {
            Self::Range(range) => f(range).map_or(Self::Error(Error::Ref), Self::Range),
            Self::Group(inner) => Self::Group(inside(inner)),
            Self::Minus(inner) => Self::Minus(inside(inner)),
            Self::Plus(inner) => Self::Plus(inside(inner)),
            Self::Percent(inner) => Self::Percent(inside(inner)),
            Self::Chain(first, rest) => Self::Chain(inside(first), rest.iter().map(|(operator, part)| (*operator, part.mapped(f))).collect()),
            Self::Call(function, arguments) => Self::Call(*function, all(arguments)),
            Self::Unknown(name, arguments) => Self::Unknown(name.clone(), all(arguments)),
            other => other.clone(),
        }
    }

    fn write(&self, out: &mut String, at: At, names: &dyn Names, locale: Locale) {
        match self {
            Self::Number(number) => *out += &exact(*number, locale),
            Self::Text(text) => { out.push('"'); *out += &text.replace('"', "\"\""); out.push('"'); }
            Self::Logical(logical) => *out += if *logical { "TRUE" } else { "FALSE" },
            Self::Error(error) => *out += error.name(),
            Self::Range(range) => range.write(out, at, names),
            Self::Name(name) => *out += name,
            Self::Missing => {}
            Self::Group(inner) => { out.push('('); inner.write(out, at, names, locale); out.push(')'); }
            Self::Minus(inner) => { out.push('-'); inner.write(out, at, names, locale); }
            Self::Plus(inner) => { out.push('+'); inner.write(out, at, names, locale); }
            Self::Percent(inner) => { inner.write(out, at, names, locale); out.push('%'); }
            Self::Chain(first, rest) => {
                first.write(out, at, names, locale);
                for (operator, part) in rest { *out += operator.sign(); part.write(out, at, names, locale); }
            }
            Self::Call(..) | Self::Unknown(..) => {
                let (name, arguments) = match self { Self::Call(function, arguments) => (functions::ALL[*function as usize].name, arguments), Self::Unknown(name, arguments) => (&**name, arguments), _ => return };
                *out += name;
                out.push('(');
                for (n, argument) in arguments.iter().enumerate() {
                    if n > 0 { out.push(if locale.comma { ';' } else { ',' }); }
                    argument.write(out, at, names, locale);
                }
                out.push(')');
            }
        }
    }
}

/// A number with all the digits it has, as it is typed back.
pub fn exact(number: f64, locale: Locale) -> String {
    let size = number.abs();
    let text = if size != 0.0 && !(1e-5..1e15).contains(&size) { alloc::format!("{:E}", number) } else { alloc::format!("{}", number) };
    if locale.comma { text.replace('.', ",") } else { text }
}

/// A column's letters: A, Z, AA, XFD.
pub fn column_name(mut column: u32) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push((b'A' + (column % 26) as u8) as char);
        column /= 26;
        if column == 0 { break; }
        column -= 1;
    }
    letters.iter().rev().collect()
}

/// Whether a sheet's name stands in a formula without quotes.
fn plain(name: &str) -> bool {
    let looks_like_cell = { let text: Vec<char> = name.chars().collect(); corner_at(&text, 0).is_some_and(|(_, end)| end == text.len()) };
    name.starts_with(|c: char| c.is_alphabetic() || c == '_') && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !looks_like_cell
}

impl Range {
    fn write(&self, out: &mut String, at: At, names: &dyn Names) {
        let Some(area) = self.area(at) else { *out += Error::Ref.name(); return };
        if let Some(sheet) = self.sheet {
            let Some(name) = names.sheet_name(sheet) else { *out += Error::Ref.name(); return };
            if plain(name) { *out += name; } else { out.push('\''); *out += &name.replace('\'', "''"); out.push('\''); }
            out.push('!');
        }
        let _ = area;
        let column = |out: &mut String, axis: Axis| { if axis.fixed { out.push('$'); } *out += &column_name(axis.place(at.column, COLUMNS).unwrap_or(0)); };
        let row = |out: &mut String, axis: Axis| { if axis.fixed { out.push('$'); } *out += &alloc::format!("{}", axis.place(at.row, ROWS).unwrap_or(0) + 1); };
        let corner = |out: &mut String, corner: Corner| { if self.shape != Shape::Rows { column(out, corner.column); } if self.shape != Shape::Columns { row(out, corner.row); } };
        corner(out, self.from);
        if self.shape != Shape::Cell { out.push(':'); corner(out, self.to); }
    }
}

// `$AB` or `$12` in `text` from `at`: whether it is fixed, its number from 0 and where it ends.
fn column_at(text: &[char], at: usize) -> Option<(bool, u32, usize)> {
    let fixed = text.get(at) == Some(&'$');
    let (start, mut column) = (at + fixed as usize, 0u32);
    let mut end = start;
    while let Some(c) = text.get(end).filter(|c| c.is_ascii_alphabetic()) { if end - start == 3 { return None; } column = column * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1); end += 1; }
    (end > start && column <= COLUMNS).then(|| (fixed, column - 1, end))
}
fn row_at(text: &[char], at: usize) -> Option<(bool, u32, usize)> {
    let fixed = text.get(at) == Some(&'$');
    let (start, mut row) = (at + fixed as usize, 0u32);
    let mut end = start;
    while let Some(digit) = text.get(end).and_then(|c| c.to_digit(10)) { if end - start == 7 { return None; } row = row * 10 + digit; end += 1; }
    (end > start && (1..=ROWS).contains(&row)).then(|| (fixed, row - 1, end))
}
type Place = ((bool, u32), (bool, u32));
fn corner_at(text: &[char], at: usize) -> Option<(Place, usize)> { let (fixed_column, column, middle) = column_at(text, at)?; let (fixed_row, row, end) = row_at(text, middle)?; Some((((fixed_column, column), (fixed_row, row)), end)) }

/// The cell or range `text` names, such as `B7`, `Sheet2!A1:C3` or `C:C`: what "go to" takes.
pub fn read_range(text: &str, at: At, names: &dyn Names) -> Option<Area> {
    let text: Vec<char> = text.trim().chars().collect();
    let mut parser = Parser { text: &text, at: 0, cell: at, names, locale: Locale::default(), depth: 0 };
    let range = parser.range().ok()??;
    if parser.at == text.len() { range.area(at) } else { None }
}

struct Parser<'a> { text: &'a [char], at: usize, cell: At, names: &'a dyn Names, locale: Locale, depth: usize }

impl Parser<'_> {
    fn wrong(&self, why: &'static str) -> Wrong { Wrong { at: self.at, why } }
    fn spaces(&mut self) { while self.text.get(self.at).is_some_and(|c| c.is_whitespace()) { self.at += 1; } }
    fn next_is(&self, sign: &str) -> bool { sign.chars().enumerate().all(|(n, c)| self.text.get(self.at + n) == Some(&c)) }

    fn level(&mut self, level: usize) -> Result<Expression, Wrong> {
        let Some(operators) = LEVELS.get(level) else { return self.signed() };
        let first = self.level(level + 1)?;
        let mut rest = Vec::new();
        loop {
            self.spaces();
            let Some(&(sign, operator)) = operators.iter().find(|(sign, _)| self.next_is(sign)) else { break };
            self.at += sign.chars().count();
            rest.push((operator, self.level(level + 1)?));
        }
        Ok(if rest.is_empty() { first } else { Expression::Chain(Box::new(first), rest) })
    }

    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, Wrong>) -> Result<T, Wrong> {
        if self.depth == DEPTH { return Err(self.wrong("too many parentheses inside one another")); }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    fn signed(&mut self) -> Result<Expression, Wrong> {
        self.spaces();
        let mut expression = match self.text.get(self.at) {
            Some('-' | '\u{2212}') => { self.at += 1; return self.deeper(Self::signed).map(|inner| Expression::Minus(Box::new(inner))); }
            Some('+') => { self.at += 1; return self.deeper(Self::signed).map(|inner| Expression::Plus(Box::new(inner))); }
            _ => self.one()?,
        };
        loop {
            self.spaces();
            if !self.next_is("%") { return Ok(expression); }
            self.at += 1;
            // Each sign makes the tree one deeper.
            if self.text[..self.at].iter().rev().take_while(|c| matches!(c, '%' | ' ')).count() > DEPTH { return Err(self.wrong("too many % signs")); }
            expression = Expression::Percent(Box::new(expression));
        }
    }

    fn one(&mut self) -> Result<Expression, Wrong> {
        let Some(&c) = self.text.get(self.at) else { return Err(self.wrong("the formula ends too early")) };
        if let Some(range) = self.range()? { return Ok(Expression::Range(range)); }
        match c {
            '(' => {
                let open = self.at;
                self.at += 1;
                let inner = self.deeper(|parser| parser.level(0))?;
                self.spaces();
                if !self.next_is(")") { return Err(if self.at < self.text.len() { self.wrong("an operator or ) is expected here") } else { Wrong { at: open, why: "a ( without its )" } }); }
                self.at += 1;
                Ok(Expression::Group(Box::new(inner)))
            }
            '"' => self.quoted('"').map(|text| Expression::Text(text.as_str().into())),
            '#' => {
                let rest: String = self.text[self.at..].iter().take(8).collect();
                let error = Error::at_start(&rest).ok_or(self.wrong("no error is named so"))?;
                self.at += error.name().len();
                Ok(Expression::Error(error))
            }
            c if c.is_ascii_digit() || c == self.locale.point() => self.number(),
            c if c.is_alphabetic() || c == '_' => self.word(),
            '=' | '<' | '>' | '&' | '*' | '/' | '^' | '%' | ')' | ';' | ',' => Err(self.wrong("a value is expected here")),
            _ => Err(self.wrong("no formula has this character here")),
        }
    }

    // A text between quotes, a double one for one of them.
    fn quoted(&mut self, quote: char) -> Result<String, Wrong> {
        let (open, mut text) = (self.at, String::new());
        self.at += 1;
        loop {
            match self.text.get(self.at) {
                Some(&c) if c == quote => { self.at += 1; if self.text.get(self.at) != Some(&quote) { return Ok(text); } text.push(quote); }
                Some(&c) => text.push(c),
                None => return Err(Wrong { at: open, why: "a quote without its end" }),
            }
            self.at += 1;
        }
    }

    fn number(&mut self) -> Result<Expression, Wrong> {
        let start = self.at;
        let digits = |parser: &mut Self| { let from = parser.at; while parser.text.get(parser.at).is_some_and(char::is_ascii_digit) { parser.at += 1; } parser.at - from };
        digits(self);
        if self.text.get(self.at) == Some(&self.locale.point()) { self.at += 1; digits(self); }
        if let Some('e' | 'E') = self.text.get(self.at) {
            let before = self.at;
            self.at += 1;
            if let Some('+' | '-') = self.text.get(self.at) { self.at += 1; }
            if digits(self) == 0 { self.at = before; }
        }
        let text: String = self.text[start..self.at].iter().collect();
        read(&text, self.locale).map(Expression::Number).ok_or(Wrong { at: start, why: "no number is written so" })
    }

    fn word(&mut self) -> Result<Expression, Wrong> {
        let start = self.at;
        while self.text.get(self.at).is_some_and(|&c| c.is_alphanumeric() || c == '_' || c == '.') { self.at += 1; }
        let word: String = self.text[start..self.at].iter().collect();
        self.spaces();
        if !self.next_is("(") {
            return Ok(if word.eq_ignore_ascii_case("true") { Expression::Logical(true) } else if word.eq_ignore_ascii_case("false") { Expression::Logical(false) } else { Expression::Name(word.as_str().into()) });
        }
        let open = self.at;
        self.at += 1;
        let arguments = self.deeper(|parser| parser.arguments(open))?;
        let name = word.to_uppercase();
        let Some(number) = functions::find(&name) else { return Ok(Expression::Unknown(name.as_str().into(), arguments)) };
        let function = &functions::ALL[number];
        if arguments.len() < function.least as usize { return Err(Wrong { at: self.at - 1, why: "the function needs more arguments" }); }
        if arguments.len() > function.most as usize { return Err(Wrong { at: self.at - 1, why: "the function takes fewer arguments" }); }
        Ok(Expression::Call(number as u16, arguments))
    }

    // After the `(`, up to and with the `)`.
    fn arguments(&mut self, open: usize) -> Result<Vec<Expression>, Wrong> {
        let mut arguments = Vec::new();
        self.spaces();
        if self.next_is(")") { self.at += 1; return Ok(arguments); }
        loop {
            self.spaces();
            let ends = |c: Option<&char>, locale: Locale| matches!(c, Some(')' | ';')) || c == Some(&',') && !locale.comma;
            arguments.push(if ends(self.text.get(self.at), self.locale) { Expression::Missing } else { self.level(0)? });
            self.spaces();
            match self.text.get(self.at) {
                Some(')') => { self.at += 1; return Ok(arguments); }
                c if ends(c, self.locale) => self.at += 1,
                Some(_) => return Err(self.wrong(if self.locale.comma { "an operator, ; or ) is expected here" } else { "an operator, a comma or ) is expected here" })),
                None => return Err(Wrong { at: open, why: "a ( without its )" }),
            }
            if arguments.len() == u8::MAX as usize { return Err(self.wrong("too many arguments")); }
        }
    }

    // A reference here, if there is one: nothing is taken otherwise.
    fn range(&mut self) -> Result<Option<Range>, Wrong> {
        let start = self.at;
        let sheet = self.sheet()?;
        let found = self.cells(sheet);
        if found.is_none() { if sheet.is_some() { return Err(self.wrong("a cell is expected after the sheet's name")); } self.at = start; }
        Ok(found)
    }

    // `Sheet2!` or `'My sheet'!`.
    fn sheet(&mut self) -> Result<Option<u32>, Wrong> {
        let start = self.at;
        let name = if self.next_is("'") { self.quoted('\'')? } else {
            let end = self.text[start..].iter().position(|&c| !(c.is_alphanumeric() || c == '_')).map_or(self.text.len(), |n| start + n);
            if self.text.get(end) != Some(&'!') { return Ok(None); }
            self.at = end;
            self.text[start..end].iter().collect()
        };
        if !self.next_is("!") { return Err(self.wrong("a ! is expected after the sheet's name")); }
        let sheet = self.names.sheet(&name).ok_or(Wrong { at: start, why: "no sheet is named so" })?;
        self.at += 1;
        Ok(Some(sheet))
    }

    fn cells(&mut self, sheet: Option<u32>) -> Option<Range> {
        let cell = self.cell;
        let make = |(column, row): Place| Corner { column: Axis::new(column.0, column.1, cell.column), row: Axis::new(row.0, row.1, cell.row) };
        // A name or a function may begin as a cell does: LOG10(, A1B.
        let ends = |at: usize| !self.text.get(at).is_some_and(|&c| c.is_alphanumeric() || matches!(c, '_' | '.' | '(' | '$' | '!'));
        let colon = |at: usize| self.text.get(at) == Some(&':');
        let (range, end) = if let Some((first, end)) = corner_at(self.text, self.at) {
            match colon(end).then(|| corner_at(self.text, end + 1)).flatten() {
                Some((second, end)) if ends(end) => (Range { sheet, shape: Shape::Cells, from: make(first), to: make(second) }, end),
                _ if ends(end) && !colon(end) => (Range { sheet, shape: Shape::Cell, from: make(first), to: make(first) }, end),
                _ => return None,
            }
        } else if let Some((first, second, end)) = column_at(self.text, self.at).filter(|&(_, _, end)| colon(end)).and_then(|first| column_at(self.text, first.2 + 1).map(|second| ((first.0, first.1), (second.0, second.1), second.2))) {
            if !ends(end) { return None; }
            (Range { sheet, shape: Shape::Columns, from: make((first, (true, 0))), to: make((second, (true, ROWS - 1))) }, end)
        } else {
            let first = row_at(self.text, self.at).filter(|&(_, _, end)| colon(end))?;
            let second = row_at(self.text, first.2 + 1).filter(|&(_, _, end)| ends(end))?;
            (Range { sheet, shape: Shape::Rows, from: make(((true, 0), (first.0, first.1))), to: make(((true, COLUMNS - 1), (second.0, second.1))) }, second.2)
        };
        self.at = end;
        Some(range)
    }
}
