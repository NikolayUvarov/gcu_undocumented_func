//! Computing a formula (259-APP-0288): its operators, the values its functions take, and the cells it asks for. A cell
//! that is not computed yet stops the formula, which is computed again after it: no depth of cells takes any stack.
use crate::book::{Book, State};
use crate::dates;
use crate::formula::{Area, At, Expression, Operator};
use crate::functions;
use crate::maths;
use crate::value::{general, read, same, sum, Error, Locale, Value, DIGITS};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// Characters in a cell's text.
pub const TEXT: usize = 32_767;

/// Why there is no value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop { Error(Error), /** Cells of this area are to be computed first. */ Need(Area) }
impl From<Error> for Stop { fn from(error: Error) -> Self { Stop::Error(error) } }
pub type Answer<T> = Result<T, Stop>;

/// What a part of a formula is: a value, or cells that are not read yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand { Value(Value), Area(Area) }

impl From<Value> for Operand { fn from(value: Value) -> Self { Operand::Value(value) } }
impl From<f64> for Operand { fn from(number: f64) -> Self { Operand::Value(Value::number(number)) } }
impl From<bool> for Operand { fn from(logical: bool) -> Self { Operand::Value(Value::Logical(logical)) } }
impl From<&str> for Operand { fn from(text: &str) -> Self { Operand::Value(Value::text(text)) } }

/// A formula of the cell `at` of a book.
pub struct Eval<'a> { pub book: &'a Book, pub at: At }

/// A number or a date that a text is.
pub fn number_in(text: &str, locale: Locale) -> Option<f64> { read(text, locale).or_else(|| dates::read_date(text, locale).map(|(number, _)| number)) }

/// The sum of many numbers with what each addition loses put back at the end (Neumaier): ten times 0.1 is 1.
#[derive(Clone, Copy, Default)]
pub struct Sum { sum: f64, lost: f64 }
impl Sum {
    pub fn add(&mut self, number: f64) {
        let next = self.sum + number;
        self.lost += if self.sum.abs() >= number.abs() { (self.sum - next) + number } else { (number - next) + self.sum };
        self.sum = next;
    }
    pub fn total(self) -> f64 { let total = self.sum + self.lost; if total.is_finite() { total } else { self.sum } }
}

impl Eval<'_> {
    pub fn locale(&self) -> Locale { self.book.locale }

    /// The value of the whole formula.
    pub fn whole(&self, expression: &Expression) -> Answer<Value> {
        let operand = self.operand(expression)?;
        Ok(match self.scalar(operand)? {
            // A formula that is an empty cell shows 0.
            Value::Empty => Value::Number(0.0),
            Value::Text(text) if text.len() > TEXT && text.chars().count() > TEXT => return Err(Error::Value.into()),
            value => value,
        })
    }

    pub fn operand(&self, expression: &Expression) -> Answer<Operand> {
        Ok(match expression {
            Expression::Number(number) => Value::Number(*number).into(),
            Expression::Text(text) => Value::Text(text.clone()).into(),
            Expression::Logical(logical) => Value::Logical(*logical).into(),
            Expression::Error(error) => return Err((*error).into()),
            Expression::Range(range) => { let area = range.area(self.at).ok_or(Error::Ref)?; self.book.sheet(area.sheet).ok_or(Error::Ref)?; Operand::Area(area) }
            Expression::Name(name) => Operand::Area(self.book.named(name)?),
            Expression::Missing => Value::Empty.into(),
            Expression::Group(inner) => return self.operand(inner),
            Expression::Plus(inner) => return self.value(inner).map(Operand::Value),
            Expression::Minus(inner) => (-self.number(inner)?).into(),
            Expression::Percent(inner) => (self.number(inner)? / 100.0).into(),
            Expression::Chain(first, rest) => {
                let mut left = self.value(first)?;
                for (operator, right) in rest { left = self.operate(left, *operator, right)?; }
                left.into()
            }
            Expression::Call(function, arguments) => return (functions::ALL[*function as usize].run)(self, arguments),
            Expression::Unknown(..) => return Err(Error::Name.into()),
        })
    }

    fn operate(&self, left: Value, operator: Operator, right: &Expression) -> Answer<Value> {
        let right = self.value(right)?;
        if operator == Operator::Join {
            let (left, right) = (self.to_text(&left), self.to_text(&right));
            let mut text = String::with_capacity(left.len() + right.len());
            self.join(&mut text, &left)?;
            self.join(&mut text, &right)?;
            return Ok(Value::text(&text));
        }
        let compared = |f: fn(Ordering) -> bool| Value::Logical(f(compare(&left, &right)));
        let numbers = |f: fn(f64, f64) -> f64| -> Answer<Value> { Ok(Value::number(f(self.to_number(&left)?, self.to_number(&right)?))) };
        match operator {
            Operator::Add => numbers(sum),
            Operator::Subtract => numbers(|a, b| sum(a, -b)),
            Operator::Multiply => numbers(|a, b| a * b),
            Operator::Divide => { if self.to_number(&right)? == 0.0 { self.to_number(&left)?; return Err(Error::Div0.into()); } numbers(|a, b| a / b) }
            Operator::Power => power(self.to_number(&left)?, self.to_number(&right)?).map(Value::number),
            Operator::Same => Ok(compared(Ordering::is_eq)),
            Operator::Other => Ok(compared(Ordering::is_ne)),
            Operator::Less => Ok(compared(Ordering::is_lt)),
            Operator::LessOrSame => Ok(compared(Ordering::is_le)),
            Operator::More => Ok(compared(Ordering::is_gt)),
            Operator::MoreOrSame => Ok(compared(Ordering::is_ge)),
            Operator::Join => Err(Error::Value.into()),
        }
    }

    // --- Values of arguments ---

    /// One value: of several cells the one in the formula's own row or column.
    pub fn scalar(&self, operand: Operand) -> Answer<Value> {
        let value = match operand {
            Operand::Value(value) => value,
            Operand::Area(area) => {
                let row = if area.height() == 1 { Some(area.rows.0) } else { (area.rows.0..=area.rows.1).contains(&self.at.row).then_some(self.at.row) };
                let column = if area.width() == 1 { Some(area.columns.0) } else { (area.columns.0..=area.columns.1).contains(&self.at.column).then_some(self.at.column) };
                let (Some(row), Some(column)) = (row, column) else { return Err(Error::Value.into()) };
                if area.height() > 1 && area.width() > 1 { return Err(Error::Value.into()); }
                self.cell(At { sheet: area.sheet, column, row })?.clone()
            }
        };
        if let Value::Error(error) = value { Err(error.into()) } else { Ok(value) }
    }

    pub fn value(&self, expression: &Expression) -> Answer<Value> { let operand = self.operand(expression)?; self.scalar(operand) }
    pub fn number(&self, expression: &Expression) -> Answer<f64> { if let Expression::Number(number) = expression { return Ok(*number); } self.to_number(&self.value(expression)?) }
    pub fn text(&self, expression: &Expression) -> Answer<Rc<str>> { Ok(self.to_text(&self.value(expression)?)) }
    pub fn logical(&self, expression: &Expression) -> Answer<bool> { self.to_logical(&self.value(expression)?) }
    /// The argument `at`, or `other` where it is left out.
    pub fn number_or(&self, arguments: &[Expression], at: usize, other: f64) -> Answer<f64> { match arguments.get(at) { None | Some(Expression::Missing) => Ok(other), Some(argument) => self.number(argument) } }
    /// A whole number, what is after its decimal sign left out.
    pub fn integer(&self, expression: &Expression) -> Answer<i64> { self.number(expression).map(whole) }
    pub fn integer_or(&self, arguments: &[Expression], at: usize, other: i64) -> Answer<i64> { match arguments.get(at) { None | Some(Expression::Missing) => Ok(other), Some(argument) => self.integer(argument) } }
    /// A date: its day.
    pub fn day(&self, expression: &Expression) -> Answer<i64> { let day = maths::floor(self.number(expression)?); if (dates::FIRST as f64..=dates::LAST as f64).contains(&day) { Ok(day as i64) } else { Err(Error::Num.into()) } }
    /// The cells an argument is.
    pub fn area(&self, expression: &Expression) -> Answer<Area> { match self.operand(expression)? { Operand::Area(area) => Ok(area), Operand::Value(Value::Error(error)) => Err(error.into()), Operand::Value(_) => Err(Error::Value.into()) } }

    pub fn to_number(&self, value: &Value) -> Answer<f64> {
        match value {
            Value::Number(number) => Ok(*number),
            Value::Empty => Ok(0.0),
            Value::Logical(logical) => Ok(*logical as u8 as f64),
            Value::Text(text) => number_in(text, self.locale()).ok_or(Error::Value.into()),
            Value::Error(error) => Err((*error).into()),
        }
    }
    pub fn to_text(&self, value: &Value) -> Rc<str> {
        match value {
            Value::Text(text) => text.clone(),
            Value::Number(number) => general(*number, DIGITS, self.locale()).as_str().into(),
            Value::Logical(logical) => if *logical { "TRUE" } else { "FALSE" }.into(),
            Value::Empty => "".into(),
            Value::Error(error) => error.name().into(),
        }
    }
    pub fn to_logical(&self, value: &Value) -> Answer<bool> {
        match value {
            Value::Logical(logical) => Ok(*logical),
            Value::Number(number) => Ok(*number != 0.0),
            Value::Empty => Ok(false),
            Value::Text(text) if text.eq_ignore_ascii_case("true") => Ok(true),
            Value::Text(text) if text.eq_ignore_ascii_case("false") => Ok(false),
            Value::Text(_) => Err(Error::Value.into()),
            Value::Error(error) => Err((*error).into()),
        }
    }

    /// `text` with `more` after it, unless no cell could hold it.
    pub fn join(&self, text: &mut String, more: &str) -> Answer<()> {
        if text.len() + more.len() > 4 * TEXT { return Err(Error::Value.into()); }
        text.push_str(more);
        Ok(())
    }

    // --- Cells ---

    /// A cell's value; an error is a value here.
    pub fn cell(&self, at: At) -> Answer<&Value> {
        const EMPTY: &Value = &Value::Empty;
        match self.book.cell(at) { None => Ok(EMPTY), Some(cell) if cell.state == State::Done => Ok(&cell.value), Some(_) => Err(Stop::Need(Area::cell(at))) }
    }

    /// Asks for all cells of `area`: a function needs the whole of what it is given, whichever cell of it settles the
    /// matter, or what is a circle would depend on what was computed before.
    pub fn ready(&self, area: Area) -> Answer<()> {
        let sheet = self.book.sheet(area.sheet).ok_or(Error::Ref)?;
        if sheet.columns_in(area.columns).any(|(_, cells)| cells.range(area.rows.0..=area.rows.1).any(|(_, cell)| cell.state != State::Done)) { Err(Stop::Need(area)) } else { Ok(()) }
    }

    /// Every cell of `area` that holds something, column after column, until `f` answers no: its column and row from the
    /// area's first.
    pub fn each<'a>(&'a self, area: Area, f: &mut dyn FnMut(u32, u32, &'a Value) -> Answer<bool>) -> Answer<()> {
        let sheet = self.book.sheet(area.sheet).ok_or(Error::Ref)?;
        let mut answer = Ok(true);
        for (column, cells) in sheet.columns_in(area.columns) {
            for (row, cell) in cells.range(area.rows.0..=area.rows.1) {
                if cell.state != State::Done { return Err(Stop::Need(area)); }
                if answer == Ok(true) && cell.value != Value::Empty { answer = f(column - area.columns.0, row - area.rows.0, &cell.value); }
            }
        }
        answer.map(|_| ())
    }

    /// The same row after row.
    pub fn each_by_rows<'a>(&'a self, area: Area, f: &mut dyn FnMut(u32, u32, &'a Value) -> Answer<bool>) -> Answer<()> {
        let sheet = self.book.sheet(area.sheet).ok_or(Error::Ref)?;
        let mut columns: Vec<_> = sheet.columns_in(area.columns).map(|(column, cells)| (column, cells.range(area.rows.0..=area.rows.1).peekable())).collect();
        while let Some(row) = columns.iter_mut().filter_map(|(_, cells)| cells.peek().map(|(row, _)| **row)).min() {
            for (column, cells) in &mut columns {
                let Some((_, cell)) = cells.next_if(|(at, _)| **at == row) else { continue };
                if cell.state != State::Done { return Err(Stop::Need(area)); }
                if cell.value == Value::Empty { continue; }
                match f(*column - area.columns.0, row - area.rows.0, &cell.value) { Ok(true) => {} answer => { self.ready(area)?; return answer.map(|_| ()); } }
            }
        }
        Ok(())
    }

    /// All numbers of the arguments: of cells those that hold one, of values what can be read as one.
    pub fn numbers(&self, arguments: &[Expression], f: &mut dyn FnMut(f64)) -> Answer<()> {
        for argument in arguments {
            match self.operand(argument)? {
                Operand::Area(area) => self.each_by_rows_if_wide(area, &mut |_, _, value| { match value { Value::Number(number) => f(*number), Value::Error(error) => return Err((*error).into()), _ => {} } Ok(true) })?,
                Operand::Value(value) => f(self.to_number(&value)?),
            }
        }
        Ok(())
    }
    // One column is in the order of its rows already.
    fn each_by_rows_if_wide<'a>(&'a self, area: Area, f: &mut dyn FnMut(u32, u32, &'a Value) -> Answer<bool>) -> Answer<()> { if area.width() == 1 { self.each(area, f) } else { self.each_by_rows(area, f) } }

    /// The numbers from the smallest.
    pub fn sorted(&self, arguments: &[Expression]) -> Answer<Vec<f64>> {
        let mut numbers = Vec::new();
        self.numbers(arguments, &mut |number| numbers.push(number))?;
        numbers.sort_by(f64::total_cmp);
        Ok(numbers)
    }

    /// The logical values of the arguments, numbers taken as such; an error where there is none.
    pub fn logicals(&self, arguments: &[Expression], f: &mut dyn FnMut(bool)) -> Answer<()> {
        let mut any = false;
        for argument in arguments {
            match self.operand(argument)? {
                Operand::Area(area) => self.each(area, &mut |_, _, value| { match value { Value::Logical(_) | Value::Number(_) | Value::Error(_) => { f(self.to_logical(value)?); any = true; } _ => {} } Ok(true) })?,
                Operand::Value(value) => { f(self.to_logical(&value)?); any = true; }
            }
        }
        if any { Ok(()) } else { Err(Error::Value.into()) }
    }

    /// The cells of `values` (or of the first area when there are none) whose fellows in the areas of `tests` all pass
    /// them; `f` gets the values. Areas and their criteria come in turn.
    pub fn passing(&self, values: Option<Area>, tests: &[Expression], f: &mut dyn FnMut(&Value) -> Answer<()>) -> Answer<()> {
        let mut pairs = Vec::new();
        for pair in tests.chunks(2) {
            let [area, criterion] = pair else { return Err(Error::Value.into()) };
            let area = self.area(area)?;
            self.ready(area)?;
            pairs.push((area, Criterion::new(&self.criterion(criterion)?, self.locale())));
        }
        let first = values.unwrap_or(pairs[0].0);
        if pairs.iter().any(|(area, _)| (area.width(), area.height()) != (first.width(), first.height())) { return Err(Error::Value.into()); }
        let passes = |column: u32, row: u32| -> Answer<bool> {
            for (area, criterion) in &pairs { if !criterion.passes(self.cell_in(*area, column, row)?) { return Ok(false); } }
            Ok(true)
        };
        if values.is_some() || !pairs[0].1.passes(&Value::Empty) {
            return self.each(first, &mut |column, row, value| { if passes(column, row)? { f(value)?; } Ok(true) });
        }
        // Empty cells pass the first test: all places are looked at as far as any sheet holds something, those after them
        // are empty everywhere.
        let far = pairs.iter().filter_map(|(area, _)| self.book.sheet(area.sheet).map(|sheet| (sheet.used(), area))).fold((0, 0), |far: (u32, u32), ((columns, rows), area)| (far.0.max(columns.saturating_sub(area.columns.0)), far.1.max(rows.saturating_sub(area.rows.0))));
        let (columns, rows) = (far.0.min(first.width()), far.1.min(first.height()));
        for column in 0..columns { for row in 0..rows { if passes(column, row)? { f(self.cell_in(first, column, row)?)?; } } }
        if pairs.iter().all(|(_, criterion)| criterion.passes(&Value::Empty)) {
            let rest = first.width() as u64 * first.height() as u64 - columns as u64 * rows as u64;
            for _ in 0..rest.min(MANY) { f(&Value::Empty)?; }
        }
        Ok(())
    }

    /// A cell of an area by its place in it.
    pub fn cell_in(&self, area: Area, column: u32, row: u32) -> Answer<&Value> { self.cell(At { sheet: area.sheet, column: area.columns.0 + column, row: area.rows.0 + row }) }

    // What a criterion is: an empty cell stands for 0.
    fn criterion(&self, expression: &Expression) -> Answer<Value> { Ok(match self.value(expression)? { Value::Empty => Value::Number(0.0), value => value }) }

    // --- Looking for a value ---

    /// Where `what` is in a row or column of cells: the first that is the same; texts may have `*` and `?` when `masks`.
    pub fn find(&self, what: &Value, area: Area, masks: bool, last: bool) -> Answer<Option<u32>> {
        let mask = match what { Value::Text(text) if masks && text.contains(['*', '?', '~']) => Some(Mask::new(text)), _ => None };
        let mut found = None;
        self.each(area, &mut |column, row, value| {
            let same = match (&mask, value) { (Some(mask), Value::Text(text)) => mask.matches(text), (Some(_), _) => false, (None, value) => kind(value) == kind(what) && value.order(what) == Ordering::Equal };
            if same { found = Some(column + row); }
            Ok(!same || last)
        })?;
        Ok(found)
    }

    /// Where the largest value not above `what` is, the last of the same ones; with `above`, the smallest not below it.
    pub fn nearest(&self, what: &Value, area: Area, above: bool) -> Answer<Option<u32>> {
        let mut best: Option<(&Value, u32)> = None;
        self.each(area, &mut |column, row, value| {
            if kind(value) != kind(what) { return Ok(true); }
            let side = |order: Ordering| if above { order.is_ge() } else { order.is_le() };
            if side(value.order(what)) && best.is_none_or(|(best, _)| side(best.order(value))) { best = Some((value, column + row)); }
            Ok(true)
        })?;
        Ok(best.map(|(_, at)| at))
    }
}

/// How many empty cells a function may be given one by one: more than a sheet's column has.
const MANY: u64 = 1 << 24;

fn kind(value: &Value) -> u8 { match value { Value::Empty => 0, Value::Number(_) => 1, Value::Text(_) => 2, Value::Logical(_) => 3, Value::Error(_) => 4 } }

/// A number without what is after its decimal sign, but for its last bits.
pub fn whole(number: f64) -> i64 { let near = maths::round(number); if same(number, near) { near as i64 } else { maths::trunc(number) as i64 } }

/// How two values compare: an empty cell is 0, no text or FALSE, as the other asks.
pub fn compare(left: &Value, right: &Value) -> Ordering {
    let like = |other: &Value| match other { Value::Text(_) => Value::text(""), Value::Logical(_) => Value::Logical(false), _ => Value::Number(0.0) };
    match (left, right) {
        (Value::Empty, Value::Empty) => Ordering::Equal,
        (Value::Empty, right) => like(right).order(right),
        (left, Value::Empty) => left.order(&like(left)),
        _ => left.order(right),
    }
}

pub fn power(base: f64, exponent: f64) -> Answer<f64> {
    if base == 0.0 && exponent == 0.0 { return Err(Error::Num.into()); }
    if base == 0.0 && exponent < 0.0 { return Err(Error::Div0.into()); }
    Ok(maths::pow(base, exponent))
}

/// A text with `*` for any characters, `?` for one and `~` before one of the three itself. Capitals and small letters are
/// the same.
#[derive(Clone, Debug)]
pub struct Mask { signs: Vec<Sign> }
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sign { Any, One, Same(char) }

impl Mask {
    pub fn new(text: &str) -> Self {
        let (mut signs, mut letters) = (Vec::new(), text.chars().flat_map(char::to_lowercase).peekable());
        while let Some(c) = letters.next() {
            signs.push(match c { '*' => { if signs.last() == Some(&Sign::Any) { continue; } Sign::Any } '?' => Sign::One, '~' => match letters.next_if(|c| matches!(c, '*' | '?' | '~')) { Some(c) => Sign::Same(c), None => Sign::Same('~') }, c => Sign::Same(c) });
        }
        Self { signs }
    }
    /// Whether the whole text is as the mask says.
    pub fn matches(&self, text: &str) -> bool { let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect(); self.at(&text, true) }
    // Going back is only ever to the last `*`: an earlier one gains nothing by taking more.
    fn at(&self, text: &[char], to_end: bool) -> bool {
        let (mut sign, mut letter, mut back) = (0, 0, None);
        loop {
            match self.signs.get(sign) {
                None if letter == text.len() || !to_end => return true,
                Some(Sign::Any) => { sign += 1; back = Some((sign, letter)); continue; }
                Some(&other) if letter < text.len() && (other == Sign::One || other == Sign::Same(text[letter])) => { sign += 1; letter += 1; continue; }
                _ => {}
            }
            match &mut back { Some((after, from)) if *from < text.len() => { *from += 1; (sign, letter) = (*after, *from); } _ => return false }
        }
    }
    /// The first character from `from` on where the text goes on as the mask says.
    pub fn find(&self, text: &str, from: usize) -> Option<usize> {
        // Letter by letter, so that places are those of the text as it is.
        let text: Vec<char> = text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
        (from..=text.len()).find(|&start| self.at(&text[start..], false))
    }
}

/// A criterion of SUMIF, COUNTIF and the like: a value, or a text such as `>10`, `<>no` or `inv*`.
#[derive(Clone, Debug)]
pub struct Criterion { test: Operator, value: Value, mask: Option<Mask> }

impl Criterion {
    pub fn new(value: &Value, locale: Locale) -> Self {
        let Value::Text(text) = value else { return Self { test: Operator::Same, value: value.clone(), mask: None } };
        let signs = [("<=", Operator::LessOrSame), (">=", Operator::MoreOrSame), ("<>", Operator::Other), ("<", Operator::Less), (">", Operator::More), ("=", Operator::Same)];
        let (test, rest) = signs.iter().find_map(|&(sign, test)| text.strip_prefix(sign).map(|rest| (test, rest))).unwrap_or((Operator::Same, text));
        let signed = rest.len() < text.len();
        let value = if rest.is_empty() { if signed { Value::Empty } else { Value::text("") } }
            else if let Some(number) = number_in(rest, locale) { Value::Number(number) }
            else if rest.eq_ignore_ascii_case("true") { Value::Logical(true) }
            else if rest.eq_ignore_ascii_case("false") { Value::Logical(false) }
            else { Value::text(rest) };
        let mask = match &value { Value::Text(text) if matches!(test, Operator::Same | Operator::Other) && !text.is_empty() => Some(Mask::new(text)), _ => None };
        Self { test, value, mask }
    }

    pub fn passes(&self, cell: &Value) -> bool {
        let same = || match (&self.value, &self.mask, cell) {
            (Value::Empty, _, cell) => *cell == Value::Empty,
            // The empty text is no text and an empty cell alike.
            (Value::Text(text), None, cell) if text.is_empty() => *cell == Value::Empty || matches!(cell, Value::Text(text) if text.is_empty()),
            (_, Some(mask), Value::Text(text)) => mask.matches(text),
            (_, Some(_), _) => false,
            (value, None, cell) => kind(value) == kind(cell) && value.order(cell).is_eq(),
        };
        match self.test {
            Operator::Same => same(),
            Operator::Other => !same(),
            test => kind(cell) == kind(&self.value) && { let order = cell.order(&self.value); match test { Operator::Less => order.is_lt(), Operator::LessOrSame => order.is_le(), Operator::More => order.is_gt(), _ => order.is_ge() } },
        }
    }
}
