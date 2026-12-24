//! The dialogs of formats by conditions (259-APP-0296): the list of a sheet's rules, the conditions to choose from, and a
//! form for one rule. What is typed as a value is read as in a cell, a formula as the first of the rule's cells has it.
use crate::book::Book;
use crate::face::{Face, Side};
use crate::form::Form;
use crate::formula::{exact, read_range, Area, At, Formula, Operator};
use crate::rules::{apart, Axis, Bar, Has, Kind, Mark, Paint, Rule, Span, Test, AREAS};
use crate::value::Value;
use crate::work::area_name;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// What a rule asks of a cell, or shows of a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Which { Compare(Operator), Between(bool), Formula, Text(Has), Repeated(bool), Among(bool, bool), Average(bool, bool), Error(bool), Day(Span), /** Two or three colours. */ Colours(&'static [u32]), Bars(u32), /** The set's name in a file. */ Signs(&'static str) }

pub const ALL: [(&str, Which); 45] = [
    ("it is more than", Which::Compare(Operator::More)), ("it is less than", Which::Compare(Operator::Less)), ("it is at least", Which::Compare(Operator::MoreOrSame)), ("it is at most", Which::Compare(Operator::LessOrSame)),
    ("it is equal to", Which::Compare(Operator::Same)), ("it is not equal to", Which::Compare(Operator::Other)), ("it is between", Which::Between(true)), ("it is not between", Which::Between(false)),
    ("its text has", Which::Text(Has::Within)), ("its text has not", Which::Text(Has::Not)), ("its text begins with", Which::Text(Has::Begins)), ("its text ends with", Which::Text(Has::Ends)),
    ("a formula is true", Which::Formula), ("it is there more than once", Which::Repeated(true)), ("it is there only once", Which::Repeated(false)),
    ("it is one of the largest", Which::Among(true, false)), ("it is one of the smallest", Which::Among(false, false)), ("it is in the largest % of all", Which::Among(true, true)), ("it is in the smallest % of all", Which::Among(false, true)),
    ("it is above the average", Which::Average(true, false)), ("it is below the average", Which::Average(false, false)), ("it is the average or more", Which::Average(true, true)), ("it is the average or less", Which::Average(false, true)),
    ("it is an error", Which::Error(true)), ("it is no error", Which::Error(false)),
    ("its day is today", Which::Day(Span::Today)), ("its day was yesterday", Which::Day(Span::Yesterday)), ("its day is tomorrow", Which::Day(Span::Tomorrow)), ("its day is in the last 7", Which::Day(Span::Last7)),
    ("its day is in this week", Which::Day(Span::ThisWeek)), ("its day was in the last week", Which::Day(Span::LastWeek)), ("its day is in the next week", Which::Day(Span::NextWeek)),
    ("its day is in this month", Which::Day(Span::ThisMonth)), ("its day was in the last month", Which::Day(Span::LastMonth)), ("its day is in the next month", Which::Day(Span::NextMonth)),
    ("its day is in this year", Which::Day(Span::ThisYear)), ("its day was in the last year", Which::Day(Span::LastYear)), ("its day is in the next year", Which::Day(Span::NextYear)),
    ("colours: red, yellow, green", Which::Colours(&[0xF8696B, 0xFFEB84, 0x63BE7B])), ("colours: green, yellow, red", Which::Colours(&[0x63BE7B, 0xFFEB84, 0xF8696B])), ("colours: white to blue", Which::Colours(&[0xFFFFFF, 0x5A8AC6])),
    ("bars, as long as the number is large", Which::Bars(0x4A86C8)), ("green bars", Which::Bars(0x4FA860)),
    ("arrows before the numbers", Which::Signs("3Arrows")), ("lights before the numbers", Which::Signs("3TrafficLights1")),
];

impl Which {
    pub fn of(kind: &Kind) -> Self {
        match kind {
            Kind::When(Test::Compare(operator, _), _) => Self::Compare(*operator),
            Kind::When(Test::Between(inside, ..), _) => Self::Between(*inside),
            Kind::When(Test::Formula(_), _) => Self::Formula,
            Kind::When(Test::Text(has, _), _) => Self::Text(*has),
            Kind::When(Test::Repeated(often), _) => Self::Repeated(*often),
            Kind::When(Test::Among { largest, share, .. }, _) => Self::Among(*largest, *share),
            Kind::When(Test::Average { above, same }, _) => Self::Average(*above, *same),
            Kind::When(Test::Error(error), _) => Self::Error(*error),
            Kind::When(Test::Day(span), _) => Self::Day(*span),
            Kind::Scale(_) => Self::Colours(&[]),
            Kind::Bar(_) => Self::Bars(0),
            Kind::Signs { .. } => Self::Signs(""),
        }
    }
    /// The labels of the values it is given.
    fn values(self) -> &'static [&'static str] {
        match self {
            Self::Compare(_) => &["A number, a day, a text, or a formula after =:"],
            Self::Between(_) => &["From (a number, a day, or a formula after =):", "To:"],
            Self::Text(_) => &["The text, or a formula after =:"],
            Self::Formula => &["The formula:"],
            Self::Among(_, false) => &["How many:"],
            Self::Among(_, true) => &["How many of 100:"],
            _ => &[],
        }
    }
    /// Cells it goes for get a look of their own.
    fn looks(self) -> bool { !matches!(self, Self::Colours(_) | Self::Bars(_) | Self::Signs(_)) }
    fn words(self) -> &'static str {
        match self { Self::Colours(_) => "a colour by the number", Self::Bars(_) => "a bar by the number", Self::Signs(_) => "a sign by the number", which => ALL.iter().find(|(_, other)| *other == which).map_or("", |(words, _)| words) }
    }
}

fn values(kind: &Kind) -> Vec<&Rc<Formula>> {
    match kind {
        Kind::When(Test::Compare(_, value) | Test::Formula(value) | Test::Text(_, value) | Test::Among { count: value, .. }, _) => Vec::from([value]),
        Kind::When(Test::Between(_, from, to), _) => Vec::from([from, to]),
        _ => Vec::new(),
    }
}
// A value as it is typed: a constant as itself.
fn typed(formula: &Formula, at: At, book: &Book) -> String {
    let text = formula.text(at, book, book.locale);
    if let Some(inner) = text.strip_prefix('"').and_then(|text| text.strip_suffix('"')) {
        let plain = inner.replace("\"\"", "\"");
        // Only one text, not two and a sign between them.
        if plain.replace('"', "\"\"") == inner { return book.typed_value(&Value::text(&plain), at); }
    }
    match book.read_typed(&text) { value @ (Value::Number(_) | Value::Logical(_)) => book.typed_value(&value, at), _ => format!("={}", text) }
}
fn value(text: &str, at: At, book: &Book) -> Result<Rc<Formula>, &'static str> {
    let formula = match text.strip_prefix('=').filter(|rest| !rest.trim().is_empty()) {
        Some(formula) => String::from(formula),
        None => match book.read_typed(text) {
            Value::Empty => return Err("a value is needed"),
            Value::Number(number) => exact(number, book.locale),
            Value::Logical(value) => String::from(if value { "TRUE" } else { "FALSE" }),
            Value::Error(_) => return Err("an error is no value: there is a condition for errors"),
            Value::Text(text) => format!("\"{}\"", text.replace('"', "\"\"")),
        },
    };
    Formula::new(&formula, at, book, book.locale).map(Rc::new).map_err(|wrong| wrong.why)
}

/// What the rule asks, in words: `it is between 2 and 5`.
pub fn in_words(rule: &Rule, book: &Book) -> String {
    let which = Which::of(&rule.kind);
    let values: Vec<String> = values(&rule.kind).iter().map(|value| typed(value, rule.first(), book)).collect();
    match (which, &values[..]) {
        (Which::Formula, [value]) => value.clone(),
        (Which::Among(largest, share), [count]) => format!("it is one of the {} {}{}", count, if share { "% " } else { "" }, if largest { "largest" } else { "smallest" }),
        (_, [value]) => format!("{} {}", which.words(), value),
        (_, [from, to]) => format!("{} {} and {}", which.words(), from, to),
        _ => String::from(which.words()),
    }
}
/// `B2:B9 D2`, as many as there is room for.
pub fn cells(rule: &Rule, width: usize) -> String {
    let mut text = String::new();
    for area in &rule.areas {
        let name = area_name(*area);
        if !text.is_empty() { if text.len() + 1 + name.len() + 2 > width { text += " …"; break; } text.push(' '); }
        text += &name;
    }
    text
}
// More areas than these are kept, but not shown to be typed over.
const TYPED: usize = 40;

// The cell whose formulas the form shows and takes, whatever cells are typed.
fn asked_of(was: Option<&Rule>, area: Area) -> At { was.map_or(At { sheet: area.sheet, column: area.columns.0, row: area.rows.0 }, Rule::first) }
/// A form for the rule, or for a new one on `area`.
pub fn form(which: Which, was: Option<&Rule>, area: Area, book: &Book, colour: impl Fn(Form, &'static str, Option<u32>, &str) -> Form) -> Form {
    let labels = which.values();
    let first = asked_of(was, area);
    let words = if labels.is_empty() { String::from(which.words()) } else { format!("{} (formulas as {} has them)", which.words(), area_name(Area::cell(first))) };
    let values: Vec<String> = was.map_or(Vec::new(), |rule| values(&rule.kind).iter().map(|value| typed(value, first, book)).collect());
    let mut form = Form::new(if was.is_some() { "Format by a condition" } else { "New format by a condition" }).note(words);
    for (index, label) in labels.iter().enumerate() { form = form.text(label, values.get(index).map_or(if matches!(which, Which::Among(..)) { "10" } else { "" }, String::as_str)); }
    if which.looks() {
        // A new one is seen at once.
        let paint = match was { Some(Rule { kind: Kind::When(_, paint), .. }) => (**paint).clone(), _ => Paint { ink: Some(Some(0xC00000)), ground: Some(Some(0xFFC7CE)), ..Paint::default() } };
        form = form.tick("Bold", paint.bold == Some(true)).tick("Italic", paint.slanted == Some(true));
        form = colour(colour(form, "Letters:", paint.ink.flatten(), "as they are"), "Behind them:", paint.ground.flatten(), "as it is");
    } else if !matches!(which, Which::Colours(_)) {
        form = form.tick("The numbers themselves are not shown", matches!(was, Some(Rule { kind: Kind::Bar(Bar { alone: true, .. }) | Kind::Signs { alone: true, .. }, .. })));
    }
    form = form.text("For the cells:", &was.map_or_else(|| area_name(area), typed_cells));
    if was.is_some() { form.tick("Take this format away", false) } else { form }
}
fn typed_cells(rule: &Rule) -> String { if rule.areas.len() > TYPED { format!("{} areas", rule.areas.len()) } else { cells(rule, usize::MAX) } }

/// Whether cells get a look of their own by it.
pub fn shows(which: Which) -> bool { which.looks() }

/// The look the form has chosen, of what `was`; `colour` gives one of its fields.
pub fn painted(which: Which, form: &Form, was: Option<&Rule>, book: &Book, colour: impl Fn(usize, Option<u32>) -> Option<u32>) -> Paint {
    let old = match was { Some(Rule { kind: Kind::When(_, paint), .. }) => (**paint).clone(), _ => Paint::default() };
    let (first, usual) = (which.values().len(), if was.is_some() { (old.ink.flatten(), old.ground.flatten()) } else { (Some(0xC00000), Some(0xFFC7CE)) });
    let tick = |field: usize, was: Option<bool>| if form.ticked(field) == (was == Some(true)) { was } else { Some(form.ticked(field)).filter(|on| *on) };
    // A file's style for it has all that the usual cell's says, so it goes for cells that have another colour too.
    let said = |own: Option<Option<u32>>, usual: Option<u32>| own.or(usual.map(Some));
    let one = |field: usize, usual: Option<u32>, was: Option<Option<u32>>| { let new = colour(field, usual); if new == was.flatten() { was } else { new.map(Some) } };
    let mut kept = old.kept.clone();
    for its in &book.usual { if !kept.iter().any(|(at, _)| *at == its.0) { kept.push(its.clone()); } }
    kept.sort();
    let its = book.face(0);
    Paint { bold: tick(first, old.bold).or(its.bold.then_some(true)), slanted: tick(first + 1, old.slanted).or(its.slanted.then_some(true)), side: old.side.or((its.side != Side::Usual).then_some(its.side)), ink: said(one(first + 2, usual.0, old.ink), its.ink), ground: said(one(first + 3, usual.1, old.ground), its.ground), kept, ..old }
}

/// The rule a form asks for; none if it is to be taken away.
pub fn made(which: Which, form: &Form, was: Option<&Rule>, area: Area, book: &Book, paint: Paint) -> Result<Option<Rule>, &'static str> {
    let (count, sheet, first) = (which.values().len(), area.sheet, asked_of(was, area));
    let field = count + if which.looks() { 4 } else { !matches!(which, Which::Colours(_)) as usize };
    if was.is_some() && form.ticked(field + 1) { return Ok(None); }
    let areas = match was {
        Some(rule) if form.typed(field) == typed_cells(rule) => rule.areas.clone(),
        _ => {
            let parts = form.typed(field).split([' ', ',', ';']).filter(|part| !part.is_empty());
            let areas: Option<Vec<Area>> = parts.map(|part| read_range(part, first, book).filter(|area| area.sheet == sheet)).collect();
            let areas = areas.filter(|areas| !areas.is_empty()).ok_or("cells of this sheet are needed, like B2:B9 D4")?;
            if areas.len() > AREAS { return Err("too many cells apart from each other"); }
            apart(areas)
        }
    };
    let rule = Rule { areas, kind: Kind::Scale(Vec::new()) };
    // What was not typed over means what it did, wherever the rule's first cell is now.
    let old = was.map_or(Vec::new(), |rule| values(&rule.kind).into_iter().map(|value| (typed(value, rule.first(), book), value.clone())).collect());
    let value = |index: usize| match old.get(index) { Some((text, value)) if text == form.typed(index) => Ok(value.clone()), _ if which == Which::Formula => value(&format!("={}", form.typed(index).trim().trim_start_matches('=')), first, book), _ => value(form.typed(index), first, book) };
    let alone = form.ticked(count);
    let when = |test: Test| Kind::When(test, Rc::new(paint.clone()));
    let kind = match (which, was.map(|rule| &rule.kind)) {
        (Which::Compare(operator), _) => when(Test::Compare(operator, value(0)?)),
        (Which::Between(inside), _) => when(Test::Between(inside, value(0)?, value(1)?)),
        (Which::Formula, _) => when(Test::Formula(value(0)?)),
        (Which::Text(has), _) => when(Test::Text(has, value(0)?)),
        (Which::Repeated(often), _) => when(Test::Repeated(often)),
        (Which::Among(largest, share), _) => when(Test::Among { largest, share, count: value(0)? }),
        (Which::Average(above, same), _) => when(Test::Average { above, same }),
        (Which::Error(error), _) => when(Test::Error(error)),
        (Which::Day(span), _) => when(Test::Day(span)),
        (Which::Bars(_), Some(Kind::Bar(bar))) => Kind::Bar(Bar { alone, ..bar.clone() }),
        (Which::Signs(_), Some(Kind::Signs { set, marks, reversed, .. })) => Kind::Signs { set: set.clone(), marks: marks.clone(), alone, reversed: *reversed },
        (_, Some(kind)) => kind.clone(),
        (Which::Colours([low, middle, high]), None) => Kind::Scale(Vec::from([(Mark::Least, *low), (Mark::Percentile(50.0), *middle), (Mark::Most, *high)])),
        (Which::Colours(colours), None) => Kind::Scale([Mark::Least, Mark::Most].into_iter().zip(colours.iter().copied()).collect()),
        (Which::Bars(ink), None) => Kind::Bar(Bar { from: Mark::LeastOr0, to: Mark::MostOr0, ink, below: 0xE04040, shortest: 0.0, longest: 1.0, axis: Axis::Zero, alone, kept: Vec::new() }),
        (Which::Signs(set), None) => Kind::Signs { set: set.into(), marks: Vec::from([Mark::Percent(0.0), Mark::Percent(33.0), Mark::Percent(67.0)]), alone, reversed: false },
    };
    Ok(Some(Rule { kind, ..rule }))
}

/// A sample of what the rule makes of a cell: a look, or a colour behind it.
pub fn sample(rule: &Rule) -> Face {
    match &rule.kind {
        Kind::When(_, paint) => Face { side: Side::Usual, ..paint.over(&Face::default()) },
        Kind::Scale(marks) => Face { ground: marks.last().map(|(_, colour)| *colour), ..Face::default() },
        Kind::Bar(bar) => Face { ground: Some(bar.ink), ..Face::default() },
        Kind::Signs { .. } => Face::default(),
    }
}
