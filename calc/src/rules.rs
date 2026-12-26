//! Formats by conditions (259-APP-0296): rules of a sheet, each with the cells it is for, and what it makes of them. It is
//! worked out for the cells on the screen when they are drawn, from values that are all computed by then.
//!
//! They tell cells apart as LibreOffice does, whose files have them. A formula in a rule is relative to the cell it is
//! asked for, as those of cells are.
use crate::book::Book;
use crate::dates;
use crate::eval::Eval;
use crate::face::{Face, Kept, Side};
use crate::formula::{Area, At, Expression, Formula, Operator, Shift};
use crate::maths;
use crate::value::{general, same, Locale, Value};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// How many areas the rules of a sheet have at most, all together.
pub const AREAS: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Rule { /** The cells it is for, none of them twice. */ pub areas: Vec<Area>, pub kind: Kind }

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Cells that pass the test look so; the first such rule goes for a cell, and what others do with it is as [`Then`] says.
    When(Test, Rc<Paint>),
    /// The colour behind a number, from the least value's to the greatest's.
    Scale(Vec<(Mark, u32)>),
    Bar(Bar),
    /// A sign before a number by the greatest mark it reaches; `alone`: the number is not shown.
    Signs { set: Rc<str>, marks: Vec<Mark>, alone: bool, /** The largest get the set's first sign: only Excel's files say so. */ reversed: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Compare(Operator, Rc<Formula>),
    /// From one value to the other, or outside of them.
    Between(bool, Rc<Formula>, Rc<Formula>),
    Formula(Rc<Formula>),
    Text(Has, Rc<Formula>),
    /// Its value is there more than once among the rule's cells, or once only.
    Repeated(bool),
    /// Among so many of the largest numbers, or of the smallest; `share`: of 100.
    Among { largest: bool, share: bool, count: Rc<Formula> },
    Average { above: bool, /** The average itself is too. */ same: bool },
    Error(bool),
    Day(Span),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Has { Within, Not, Begins, Ends }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span { Yesterday, Today, Tomorrow, Last7, LastWeek, ThisWeek, NextWeek, LastMonth, ThisMonth, NextMonth, LastYear, ThisYear, NextYear }

/// Where a colour, a bar or a sign begins.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark { Least, Most, /** 0, if there is nothing below it. */ LeastOr0, MostOr0, Number(f64), /** Of the way from the least to the greatest. */ Percent(f64), /** So many of 100 numbers are below it. */ Percentile(f64), Formula(Rc<Formula>) }

/// A bar behind a number, as long as the number is large; the lengths in parts of the cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar { pub from: Mark, pub to: Mark, pub ink: u32, /** Of numbers below 0. */ pub below: u32, pub shortest: f64, pub longest: f64, pub axis: Axis, pub alone: bool, /** What the file says of it that is not shown. */ pub kept: Vec<(&'static str, Rc<str>)> }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis { /** Bars of numbers below 0 go to the left. */ #[default] Zero, Middle, None }

/// What a condition changes of a cell's look: what it says nothing of stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint { /** The file's name for it. */ pub name: Rc<str>, pub bold: Option<bool>, pub slanted: Option<bool>, pub side: Option<Side>, pub ink: Option<Option<u32>>, pub ground: Option<Option<u32>>, /** Of numbers. */ pub format: Option<Rc<str>>, pub kept: Kept,
    pub then: Then }

/// Which of the rules after this one go for a cell that has passed its test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Then { /** Scales, bars and signs, as in LibreOffice. */ #[default] Marks, /** All, as in Excel: a look by a condition has what those before say nothing of. */ All, /** None: Excel's "stop if true". */ Nothing }
impl Then { fn takes(self, rule: &Rule) -> bool { match self { Self::Marks => !matches!(rule.kind, Kind::When(..)), Self::All => true, Self::Nothing => false } } }

impl Rule {
    /// Whether some cell would look otherwise if other rules of `later`, those after this one, went for it.
    pub fn differs(&self, later: &[Rc<Rule>], then: Then) -> bool {
        let Kind::When(_, paint) = &self.kind else { return false };
        later.iter().any(|rule| paint.then.takes(rule) != then.takes(rule) && rule.areas.iter().any(|area| self.areas.iter().any(|own| meet(*own, *area).is_some())))
    }
}

impl Paint {
    // Both on one cell, this one first.
    fn with(&self, next: &Self) -> Self {
        let kept = self.kept.iter().chain(next.kept.iter().filter(|(at, _)| self.kept.iter().all(|(own, _)| own != at))).cloned().collect();
        Self { name: self.name.clone(), bold: self.bold.or(next.bold), slanted: self.slanted.or(next.slanted), side: self.side.or(next.side), ink: self.ink.or(next.ink), ground: self.ground.or(next.ground), format: self.format.clone().or_else(|| next.format.clone()), kept, then: next.then }
    }
    pub fn over(&self, face: &Face) -> Face {
        let mut face = face.clone();
        if let Some(bold) = self.bold { face.bold = bold; }
        if let Some(slanted) = self.slanted { face.slanted = slanted; }
        if let Some(side) = self.side { face.side = side; }
        if let Some(ink) = self.ink { face.ink = ink; }
        if let Some(ground) = self.ground { face.ground = ground; }
        face.kept.retain(|(other, _)| !self.kept.iter().any(|(at, _)| crate::face::covers(*at, *other)));
        for (at, value) in &self.kept { match face.kept.iter_mut().find(|(other, _)| other == at) { Some((_, was)) => *was = value.clone(), None => face.kept.push((*at, value.clone())) } }
        face
    }
}

/// What the rules make of one cell.
#[derive(Clone, Debug, Default)]
pub struct Dress { pub paint: Option<Rc<Paint>>, /** The colour a scale puts behind it. */ pub ground: Option<u32>, /** From where to where in the cell, and its colour. */ pub bar: Option<(f64, f64, u32)>, pub sign: Option<(char, u32)>, /** The number itself is not shown. */ pub alone: bool }

// --- Areas ---

fn meet(a: Area, b: Area) -> Option<Area> {
    let part = |a: (u32, u32), b: (u32, u32)| { let part = (a.0.max(b.0), a.1.min(b.1)); (part.0 <= part.1).then_some(part) };
    if a.sheet != b.sheet { return None; }
    Some(Area { sheet: a.sheet, columns: part(a.columns, b.columns)?, rows: part(a.rows, b.rows)? })
}
// What of `area` is not in `out`: above it, below it and at its sides.
fn less(area: Area, out: Area, left: &mut Vec<Area>) {
    let Some(gone) = meet(area, out) else { left.push(area); return };
    if gone.rows.0 > area.rows.0 { left.push(Area { rows: (area.rows.0, gone.rows.0 - 1), ..area }); }
    if gone.rows.1 < area.rows.1 { left.push(Area { rows: (gone.rows.1 + 1, area.rows.1), ..area }); }
    if gone.columns.0 > area.columns.0 { left.push(Area { columns: (area.columns.0, gone.columns.0 - 1), rows: gone.rows, ..area }); }
    if gone.columns.1 < area.columns.1 { left.push(Area { columns: (gone.columns.1 + 1, area.columns.1), rows: gone.rows, ..area }); }
}
/// The same places, none of them in two areas.
pub fn apart(mut areas: Vec<Area>) -> Vec<Area> {
    areas.sort_unstable_by_key(|area| (area.rows, area.columns));
    let (mut all, mut near): (Vec<Area>, Vec<Area>) = (Vec::new(), Vec::new());
    for area in areas {
        // Those that end above it meet none of the areas to come.
        near.retain(|other| { let stays = other.rows.1 >= area.rows.0; if !stays { all.push(*other); } stays });
        let mut parts = Vec::from([area]);
        for other in &near { if meet(*other, area).is_some() { let mut left = Vec::new(); for part in parts { less(part, *other, &mut left); } parts = left; } }
        near.extend(parts);
    }
    all.extend(near);
    joined(all)
}
/// The same places in fewer areas, the first ones first.
pub fn joined(mut areas: Vec<Area>) -> Vec<Area> {
    loop {
        let before = areas.len();
        areas.sort_unstable_by_key(|area| (area.columns, area.rows));
        areas.dedup_by(|next, last| { let joins = last.columns == next.columns && last.rows.1 + 1 == next.rows.0; if joins { last.rows.1 = next.rows.1; } joins });
        areas.sort_unstable_by_key(|area| (area.rows, area.columns));
        areas.dedup_by(|next, last| { let joins = last.rows == next.rows && last.columns.1 + 1 == next.columns.0; if joins { last.columns.1 = next.columns.1; } joins });
        if areas.len() == before { areas.sort_unstable_by_key(|area| (area.rows.0, area.columns)); return areas; }
    }
}

/// The rules of a sheet, in the order they go for a cell. A change of the look around them does not copy them.
pub type Rules = Vec<Rc<Rule>>;
fn areas(rules: &[Rc<Rule>]) -> usize { rules.iter().map(|rule| rule.areas.len()).sum() }

/// The parts of the rules that lie in `area`.
pub fn within(rules: &[Rc<Rule>], area: Area) -> Vec<Rule> {
    rules.iter().filter_map(|rule| { let areas: Vec<Area> = rule.areas.iter().filter_map(|its| meet(*its, area)).collect(); (!areas.is_empty()).then(|| Rule { areas, kind: rule.kind.clone() }) }).collect()
}
/// Rules for other places: `to` says where an area of theirs goes.
pub fn placed(mut rules: Vec<Rule>, to: impl Fn(Area) -> Area) -> Vec<Rule> { for area in rules.iter_mut().flat_map(|rule| &mut rule.areas) { *area = to(*area); } rules }

/// The places of `area` have no rules any more.
pub fn clear(rules: &mut Rules, area: Area) {
    if !rules.iter().flat_map(|rule| &rule.areas).any(|its| meet(*its, area).is_some()) { return; }
    rules.retain_mut(|rule| {
        if !rule.areas.iter().any(|its| meet(*its, area).is_some()) { return true; }
        let mut left = Vec::new();
        for its in &rule.areas { less(*its, area, &mut left); }
        Rc::make_mut(rule).areas = joined(left);
        !rule.areas.is_empty()
    });
}
/// More places for the rules, which had none there: a rule that is there already gets them.
pub fn add(rules: &mut Rules, more: Vec<Rule>) -> Option<()> {
    if more.is_empty() { return Some(()); }
    if areas(rules) + more.iter().map(|rule| rule.areas.len()).sum::<usize>() > AREAS { return None; }
    let mut grown = Vec::new();
    for rule in more {
        let at = match rules.iter().position(|other| other.kind == rule.kind) { Some(at) => { Rc::make_mut(&mut rules[at]).areas.extend(rule.areas); at } None => { rules.push(Rc::new(rule)); rules.len() - 1 } };
        if !grown.contains(&at) { grown.push(at); }
    }
    for at in grown { let rule = Rc::make_mut(&mut rules[at]); rule.areas = joined(core::mem::take(&mut rule.areas)); }
    Some(())
}
/// What the rules `own`, of places of `from`, are over `to`, once and again; none if they would have too many areas.
pub fn tiled(own: &[Rule], from: Area, to: Area) -> Option<Vec<Rule>> {
    // Along one side: where the part from `first` to `last` of each copy lies; one that takes the whole side goes on.
    let along = |part: (u32, u32), from: (u32, u32), to: (u32, u32)| -> Vec<(u32, u32)> {
        if part == from { return Vec::from([to]); }
        let size = from.1 - from.0 + 1;
        (to.0..=to.1).step_by(size as usize).filter_map(|start| { let first = start + (part.0 - from.0); (first <= to.1).then(|| (first, (start + (part.1 - from.0)).min(to.1))) }).collect()
    };
    let mut count = 0;
    let mut rules = Vec::new();
    for rule in own {
        let mut places = Vec::new();
        for area in &rule.areas {
            let copies = |part: (u32, u32), from: (u32, u32), to: (u32, u32)| if part == from { 1 } else { ((to.1 - to.0) / (from.1 - from.0 + 1)) as u64 + 1 };
            count += copies(area.columns, from.columns, to.columns) * copies(area.rows, from.rows, to.rows);
            if count > AREAS as u64 { return None; }
            let rows = along(area.rows, from.rows, to.rows);
            for columns in along(area.columns, from.columns, to.columns) { places.extend(rows.iter().map(|&rows| Area { sheet: to.sheet, columns, rows })); }
        }
        if !places.is_empty() { rules.push(Rule { areas: places, kind: rule.kind.clone() }); }
    }
    Some(rules)
}

// --- Formulas ---

impl Kind {
    fn formulas(&self, f: &mut dyn FnMut(&Rc<Formula>)) {
        let mut mark = |mark: &Mark| if let Mark::Formula(formula) = mark { f(formula); };
        match self {
            Kind::When(Test::Between(_, first, second), _) => { f(first); f(second); }
            Kind::When(Test::Compare(_, formula) | Test::Formula(formula) | Test::Text(_, formula) | Test::Among { count: formula, .. }, _) => f(formula),
            Kind::When(..) => {}
            Kind::Scale(marks) => marks.iter().for_each(|(its, _)| mark(its)),
            Kind::Bar(bar) => { mark(&bar.from); mark(&bar.to); }
            Kind::Signs { marks, .. } => marks.iter().for_each(mark),
        }
    }
    // The same with other formulas, where `to` gives one.
    fn mapped(&self, to: &dyn Fn(&Formula) -> Option<Formula>) -> Option<Self> {
        let mut touched = false;
        self.formulas(&mut |formula| touched |= to(formula).is_some());
        if !touched { return None; }
        let new = |formula: &Rc<Formula>| to(formula).map_or_else(|| formula.clone(), Rc::new);
        let mark = |mark: &Mark| if let Mark::Formula(formula) = mark { Mark::Formula(new(formula)) } else { mark.clone() };
        Some(match self {
            Kind::When(test, paint) => Kind::When(match test {
                Test::Compare(operator, formula) => Test::Compare(*operator, new(formula)),
                Test::Between(inside, first, second) => Test::Between(*inside, new(first), new(second)),
                Test::Formula(formula) => Test::Formula(new(formula)),
                Test::Text(has, formula) => Test::Text(*has, new(formula)),
                Test::Among { largest, share, count } => Test::Among { largest: *largest, share: *share, count: new(count) },
                other => other.clone(),
            }, paint.clone()),
            Kind::Scale(marks) => Kind::Scale(marks.iter().map(|(its, colour)| (mark(its), *colour)).collect()),
            Kind::Bar(bar) => Kind::Bar(Bar { from: mark(&bar.from), to: mark(&bar.to), ..bar.clone() }),
            Kind::Signs { set, marks, alone, reversed } => Kind::Signs { set: set.clone(), marks: marks.iter().map(mark).collect(), alone: *alone, reversed: *reversed },
        })
    }
}

impl Rule {
    /// The cell its formulas are written for.
    pub fn first(&self) -> At { self.areas.first().map_or(At { sheet: 0, column: 0, row: 0 }, |area| At { sheet: area.sheet, column: area.columns.0, row: area.rows.0 }) }
    pub fn has(&self, at: At) -> bool { self.areas.iter().any(|area| area.has(at)) }

    /// The rule after rows or columns were put in or taken out; none if its cells are gone.
    pub fn shifted(&self, shift: Shift) -> Option<Self> {
        // The first of its cells that stays: the formulas change as that one's would.
        let kept = |area: &Area| {
            if area.sheet != shift.sheet { let at = At { sheet: area.sheet, column: area.columns.0, row: area.rows.0 }; return Some((at, at)); }
            let (first, last) = if shift.rows { area.rows } else { area.columns };
            let from = if shift.count < 0 && first >= shift.at { first.max(shift.at + shift.count.unsigned_abs()) } else { first };
            let to = shift.place(from).filter(|_| from <= last)?;
            let at = |line: u32| if shift.rows { At { sheet: area.sheet, column: area.columns.0, row: line } } else { At { sheet: area.sheet, column: line, row: area.rows.0 } };
            Some((at(from), at(to)))
        };
        let (from, to) = self.areas.iter().find_map(kept)?;
        let areas: Vec<Area> = self.areas.iter().filter_map(|area| if area.sheet != shift.sheet { Some(*area) } else if shift.rows { Some(Area { rows: shift.span(area.rows)?, ..*area }) } else { Some(Area { columns: shift.span(area.columns)?, ..*area }) }).collect();
        if areas.is_empty() { return None; }
        Some(Self { areas: joined(areas), kind: self.kind.mapped(&|formula| formula.shifted(shift, from, to)).unwrap_or_else(|| self.kind.clone()) })
    }
    /// The rule after the cells of `area` went to `new`: what it refers to there is followed. `moves`: its own cells are
    /// among them.
    pub fn moved(&self, area: Area, new: At, moves: bool) -> Self {
        let from = self.first();
        let to = |at: At| At { sheet: new.sheet, column: at.column - area.columns.0 + new.column, row: at.row - area.rows.0 + new.row };
        let kind = self.kind.mapped(&|formula| formula.moved(area, new, from, if moves { to(from) } else { from })).unwrap_or_else(|| self.kind.clone());
        let place = |its: &Area| { let (first, last) = (to(At { sheet: its.sheet, column: its.columns.0, row: its.rows.0 }), to(At { sheet: its.sheet, column: its.columns.1, row: its.rows.1 })); Area { sheet: new.sheet, columns: (first.column, last.column), rows: (first.row, last.row) } };
        Self { areas: if moves { self.areas.iter().map(place).collect() } else { self.areas.clone() }, kind }
    }
}

// --- What they make of a cell ---

/// What a rule has to know of all its cells: their numbers in order, and how often a text is there.
#[derive(Debug, Default)]
pub struct Facts { numbers: Vec<f64>, average: f64, texts: BTreeMap<String, usize> }

impl Facts {
    fn of(book: &Book, rule: &Rule) -> Self {
        let (mut facts, mut sum) = (Self::default(), crate::eval::Sum::default());
        for area in &rule.areas {
            let Some(sheet) = book.sheet(area.sheet) else { continue };
            for (_, cells) in sheet.columns_in(area.columns) {
                for (_, cell) in cells.range(area.rows.0..=area.rows.1) {
                    match &cell.value { Value::Text(text) => if !text.is_empty() { *facts.texts.entry(text.to_lowercase()).or_default() += 1; }, value => if let Some(number) = number(value) { facts.numbers.push(number); sum.add(number); } }
                }
            }
        }
        facts.numbers.sort_unstable_by(f64::total_cmp);
        facts.average = sum.total() / facts.numbers.len().max(1) as f64;
        facts
    }
    fn below(&self, number: f64) -> usize { self.numbers.partition_point(|&other| other < number) }
    fn above(&self, number: f64) -> usize { self.numbers.len() - self.numbers.partition_point(|&other| other <= number) }
    fn percentile(&self, share: f64) -> f64 {
        let last = self.numbers.len().saturating_sub(1);
        let place = (share / 100.0).clamp(0.0, 1.0) * last as f64;
        let at = maths::floor(place) as usize;
        let (low, high) = (self.numbers.get(at).copied().unwrap_or(0.0), self.numbers.get((at + 1).min(last)).copied().unwrap_or(0.0));
        low + (high - low) * (place - at as f64)
    }
}

fn number(value: &Value) -> Option<f64> { match value { Value::Number(number) => Some(*number), Value::Logical(logical) => Some(*logical as u8 as f64), _ => None } }
// A cell's text for tests of texts: that which is seen, where LibreOffice has 1 for TRUE.
pub(crate) fn text(value: &Value) -> Option<String> { match value { Value::Text(text) => Some(String::from(&**text)), Value::Empty => Some(String::new()), Value::Logical(logical) => Some(String::from(if *logical { "TRUE" } else { "FALSE" })), value => number(value).map(|number| general(number, 15, Locale::default())) } }

/// What was found out of a sheet's rules, for as long as nothing changes: `version` and the sheet say of what.
#[derive(Debug, Default)]
pub struct Known { of: (u64, u32), facts: BTreeMap<usize, Rc<Facts>>, cells: BTreeMap<At, Dress> }
/// How many cells are remembered: more than a screen has.
const REMEMBERED: usize = 50_000;

/// The rules that may touch the cells of `window`.
pub struct Dresser<'a> { book: &'a Book, rules: Vec<(usize, &'a Rule)>, known: &'a mut Known }

impl<'a> Dresser<'a> {
    pub fn new(book: &'a Book, window: Area, version: u64, known: &'a mut Known) -> Self {
        if known.of != (version, window.sheet) { *known = Known { of: (version, window.sheet), ..Known::default() }; }
        let rules = book.sheet(window.sheet).map_or(&[][..], |sheet| &sheet.look.rules);
        Self { book, rules: rules.iter().enumerate().filter(|(_, rule)| rule.areas.iter().any(|area| meet(*area, window).is_some())).map(|(index, rule)| (index, &**rule)).collect(), known }
    }
    pub fn is_empty(&self) -> bool { self.rules.is_empty() }

    pub fn at(&mut self, at: At) -> Dress {
        if self.rules.is_empty() { return Dress::default(); }
        if let Some(dress) = self.known.cells.get(&at) { return dress.clone(); }
        let dress = self.found(at);
        if self.known.cells.len() >= REMEMBERED { self.known.cells.clear(); }
        self.known.cells.insert(at, dress.clone());
        dress
    }
    fn found(&mut self, at: At) -> Dress {
        let mut dress = Dress::default();
        for turn in 0..self.rules.len() {
            let (index, rule) = self.rules[turn];
            if !rule.has(at) { continue; }
            let its = number(self.book.value(at));
            match &rule.kind {
                Kind::When(test, paint) => if dress.paint.as_ref().is_none_or(|before| before.then == Then::All) && self.passes(index, rule, test, at) {
                    let paint = match dress.paint.take() { None => paint.clone(), Some(before) => Rc::new(before.with(paint)) };
                    let ends = paint.then == Then::Nothing;
                    dress.paint = Some(paint);
                    if ends { break; }
                },
                Kind::Scale(marks) => if let Some(number) = its.filter(|_| dress.ground.is_none()) { dress.ground = self.colour(index, rule, marks, number, at); },
                Kind::Bar(bar) => if let Some(number) = its.filter(|_| dress.bar.is_none()) { dress.bar = self.bar(index, rule, bar, number, at); dress.alone |= bar.alone; },
                Kind::Signs { set, marks, alone, reversed } => if let Some(number) = its.filter(|_| dress.sign.is_none()) {
                    let reached = marks.iter().skip(1).take_while(|mark| self.mark(index, rule, mark, at).is_some_and(|mark| number >= mark)).count();
                    dress.sign = Some(sign(set, if *reversed { marks.len().max(1) - 1 - reached } else { reached }, marks.len()));
                    dress.alone |= alone;
                },
            }
        }
        dress
    }

    fn facts(&mut self, index: usize, rule: &Rule) -> Rc<Facts> { let book = self.book; self.known.facts.entry(index).or_insert_with(|| Rc::new(Facts::of(book, rule))).clone() }
    fn value(&self, formula: &Formula, at: At) -> Option<Value> { (Eval { book: self.book, at }).whole(&formula.expression).ok().filter(|value| !matches!(value, Value::Error(_))) }

    fn passes(&mut self, index: usize, rule: &Rule, test: &Test, at: At) -> bool {
        let cell = self.book.value(at);
        let is_error = matches!(cell, Value::Error(_));
        // What is in error is in no order with others, nor are there days or parts of a text in it.
        if is_error && !matches!(test, Test::Error(_) | Test::Formula(_)) { return false; }
        let its = number(cell);
        match test {
            Test::Error(error) => is_error == *error,
            Test::Formula(formula) => self.value(formula, at).is_some_and(|value| number(&value).is_some_and(|number| number != 0.0)),
            Test::Compare(operator, formula) => self.value(formula, at).is_some_and(|value| match order(cell, &value) {
                None => *operator == Operator::Other,
                Some(order) => match operator { Operator::Same => order.is_eq(), Operator::Other => order.is_ne(), Operator::Less => order.is_lt(), Operator::LessOrSame => order.is_le(), Operator::More => order.is_gt(), _ => order.is_ge() },
            }),
            Test::Between(inside, first, second) => {
                let (Some(first), Some(second)) = (self.value(first, at), self.value(second, at)) else { return false };
                let (Some(turned), Some(from), Some(to)) = (order(&first, &second), order(cell, &first), order(cell, &second)) else { return false };
                (if turned.is_gt() { to.is_ge() && from.is_le() } else { from.is_ge() && to.is_le() }) == *inside
            }
            Test::Text(has, formula) => {
                // A place where the text to look for is still to be typed has no 0 in it: as in Excel, it is in every text.
                let nothing = matches!(&formula.expression, Expression::Range(range) if range.area(at).and_then(|area| area.single()).is_some_and(|place| *self.book.value(place) == Value::Empty));
                let what = if nothing { Some(String::new()) } else { self.value(formula, at).and_then(|value| text(&value)) };
                let (Some(cell), Some(what)) = (text(cell), what) else { return false };
                let (cell, what) = (cell.to_lowercase(), what.to_lowercase());
                match has { Has::Within => cell.contains(&what), Has::Not => !cell.contains(&what), Has::Begins => cell.starts_with(&what), Has::Ends => cell.ends_with(&what) }
            }
            // An empty cell has no value that could be there again.
            Test::Repeated(often) => {
                let facts = self.facts(index, rule);
                let count = match (cell, its) { (Value::Text(text), _) if !text.is_empty() => facts.texts.get(&text.to_lowercase()).copied().unwrap_or(0), (_, Some(number)) => facts.numbers.len() - facts.below(number) - facts.above(number), _ => return false };
                (count > 1) == *often
            }
            Test::Among { largest, share, count } => {
                let (Some(its), Some(count)) = (its, self.value(count, at).and_then(|value| number(&value))) else { return false };
                let facts = self.facts(index, rule);
                let before = if *largest { facts.above(its) } else { facts.below(its) } as f64;
                before < if *share { maths::floor(facts.numbers.len() as f64 * count / 100.0) } else { count }
            }
            Test::Average { above, same: with } => {
                let (Some(its), facts) = (its, self.facts(index, rule)) else { return false };
                if same(its, facts.average) { *with } else { (its > facts.average) == *above }
            }
            Test::Day(span) => its.is_some_and(|number| span.has(maths::floor(number) as i64, maths::floor(self.book.now()) as i64)),
        }
    }

    fn mark(&mut self, index: usize, rule: &Rule, mark: &Mark, at: At) -> Option<f64> {
        let facts = self.facts(index, rule);
        let (least, most) = (*facts.numbers.first()?, *facts.numbers.last()?);
        Some(match mark {
            Mark::Least => least, Mark::Most => most, Mark::LeastOr0 => least.min(0.0), Mark::MostOr0 => most.max(0.0), Mark::Number(number) => *number,
            Mark::Percent(share) => least + (most - least) * share / 100.0, Mark::Percentile(share) => facts.percentile(*share),
            Mark::Formula(formula) => self.value(formula, at).and_then(|value| number(&value))?,
        })
    }
    fn colour(&mut self, index: usize, rule: &Rule, marks: &[(Mark, u32)], number: f64, at: At) -> Option<u32> {
        // A share is one of the way from the first mark to the last, where these are numbers: LibreOffice has it so.
        let (first, last) = (&marks.first()?.0, &marks.last()?.0);
        let is_number = |mark: &Mark| matches!(mark, Mark::Number(_) | Mark::Formula(_));
        let (from, to) = (self.mark(index, rule, if is_number(first) { first } else { &Mark::Least }, at)?, self.mark(index, rule, if is_number(last) { last } else { &Mark::Most }, at)?);
        let marks: Vec<(f64, u32)> = marks.iter().filter_map(|(mark, colour)| Some((if let Mark::Percent(share) = mark { from + (to - from) * share / 100.0 } else { self.mark(index, rule, mark, at)? }, *colour))).collect();
        let (first, last) = (*marks.first()?, *marks.last()?);
        if last.0 < first.0 { return None; }
        if number <= first.0 { return Some(first.1); }
        let mut low = first;
        for &high in &marks[1..] {
            if number <= high.0 {
                let share = (number - low.0) / (high.0 - low.0);
                return Some([16, 8, 0].iter().fold(0, |all, shift| { let (from, to) = ((low.1 >> shift & 0xFF) as f64, (high.1 >> shift & 0xFF) as f64); all | ((from + (to - from) * share) as u32) << shift }));
            }
            low = high;
        }
        Some(low.1)
    }
    fn bar(&mut self, index: usize, rule: &Rule, bar: &Bar, number: f64, at: At) -> Option<(f64, f64, u32)> {
        let (low, high) = (self.mark(index, rule, &bar.from, at)?, self.mark(index, rule, &bar.to, at)?);
        let ink = if number < 0.0 { bar.below } else { bar.ink };
        // As LibreOffice shows them: only bars without an axis begin at the shortest length.
        let (from, to) = match bar.axis {
            Axis::None => (0.0, bar.shortest + (bar.longest - bar.shortest) * if number <= low { 0.0 } else if number >= high { 1.0 } else { (number - low) / (high - low) }),
            Axis::Middle => { let its = if number >= high && number >= 0.0 { high } else { number.max(low) }; (0.5, 0.5 + bar.longest * its / low.abs().max(high.abs()) / 2.0) }
            Axis::Zero => {
                let zero = if low >= 0.0 { 0.0 } else if high <= 0.0 { 1.0 } else { -low / (high - low) };
                if zero > 0.0 && number < 0.0 { let inner = high.min(0.0); (zero, zero - zero * ((number - inner) / (low - inner)).clamp(0.0, 1.0)) } else { let inner = low.max(0.0); (zero, zero + (1.0 - zero) * ((number - inner) / (high - inner)).clamp(0.0, 1.0)) }
            }
        };
        if !(from.is_finite() && to.is_finite()) { return Some((0.0, 0.0, ink)); }
        Some((from.min(to).max(0.0), from.max(to).min(1.0), ink))
    }
}

// How a cell and a value are ordered: none where one is a text and the other is not. An empty cell is 0 or no text.
fn order(cell: &Value, value: &Value) -> Option<Ordering> {
    match (cell, value) {
        (Value::Text(cell), Value::Text(value)) => Some(cell.to_lowercase().cmp(&value.to_lowercase())),
        (Value::Empty, Value::Text(value)) => Some("".cmp(value)),
        (cell, value) => { let of = |value: &Value| if *value == Value::Empty { Some(0.0) } else { number(value) }; let (cell, value) = (of(cell)?, of(value)?); if same(cell, value) { Some(Ordering::Equal) } else { cell.partial_cmp(&value) } }
    }
}

impl Span {
    /// Whether the day is one of these when it is `today`; a week begins with Sunday, as the files' makers have it.
    fn has(self, day: i64, today: i64) -> bool {
        let week = |day: i64| (day + 6).div_euclid(7);
        let ((year, month, _), (this_year, this_month, _)) = (dates::date(day), dates::date(today));
        let (months, this) = (year * 12 + month, this_year * 12 + this_month);
        match self {
            Self::Yesterday => day == today - 1, Self::Today => day == today, Self::Tomorrow => day == today + 1, Self::Last7 => (today - 6..=today).contains(&day),
            Self::LastWeek => week(day) == week(today) - 1, Self::ThisWeek => week(day) == week(today), Self::NextWeek => week(day) == week(today) + 1,
            Self::LastMonth => months == this - 1, Self::ThisMonth => months == this, Self::NextMonth => months == this + 1,
            Self::LastYear => year == this_year - 1, Self::ThisYear => year == this_year, Self::NextYear => year == this_year + 1,
        }
    }
}

const RED: u32 = 0xFF5050;
const YELLOW: u32 = 0xFFD040;
const GREEN: u32 = 0x40D060;
// The sign for the part `at` of `of`: arrows where the file's set has arrows or the like, else a light.
fn sign(set: &str, at: usize, of: usize) -> (char, u32) {
    let last = of.max(2) - 1;
    let colour = if at == 0 { RED } else if at == last { GREEN } else { YELLOW };
    let arrows = ["Arrow", "Triangle", "Rating", "Quarter", "Boxes", "Stars"].iter().any(|kind| set.contains(kind));
    (if !arrows { '●' } else if at == 0 { '▼' } else if at == last { '▲' } else { '►' }, colour)
}
