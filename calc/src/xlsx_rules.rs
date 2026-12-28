//! Formats by conditions in an Office Open XML workbook (ECMA-376 part 1, 18.3.1.10 and 18.18.12; 259-APP-0297): the rules
//! every Excel since 2007 has, and with them what Excel adds in an extension of its own (\[MS-XLSX\] 2.6.40): bars with an
//! axis, more sets of signs, and rules that ask other sheets.
use crate::book::Book;
use crate::formula::{column_name, exact, Area, At, Expression, Formula, Names, Operator, Way};
use crate::number_styles::escape;
use crate::package::{owned, said};
use crate::rules::{apart, Axis, Bar, Has, Kind, Mark, Paint, Rule, Span, Test, Then};
use crate::value::{Locale, Value};
use crate::xlsx_styles::{inner, is_true, skip, Colours, Written};
use crate::xml::{local, Event, Reader, Tag};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

const SPANS: [(&str, Span); 10] = [
    ("yesterday", Span::Yesterday), ("today", Span::Today), ("tomorrow", Span::Tomorrow), ("last7Days", Span::Last7), ("lastWeek", Span::LastWeek), ("thisWeek", Span::ThisWeek), ("nextWeek", Span::NextWeek),
    ("lastMonth", Span::LastMonth), ("thisMonth", Span::ThisMonth), ("nextMonth", Span::NextMonth),
];
const TEXTS: [(&str, &str, Has); 4] = [("containsText", "containsText", Has::Within), ("notContainsText", "notContains", Has::Not), ("beginsWith", "beginsWith", Has::Begins), ("endsWith", "endsWith", Has::Ends)];
const COMPARED: [(&str, Operator); 6] = [("lessThan", Operator::Less), ("lessThanOrEqual", Operator::LessOrSame), ("equal", Operator::Same), ("notEqual", Operator::Other), ("greaterThanOrEqual", Operator::MoreOrSame), ("greaterThan", Operator::More)];
/// Sets of signs only the extension has.
const NEWER: [&str; 3] = ["3Stars", "3Triangles", "5Boxes"];
const SETS: [&str; 17] = ["3Arrows", "3ArrowsGray", "3Flags", "3TrafficLights1", "3TrafficLights2", "3Signs", "3Symbols", "3Symbols2", "4Arrows", "4ArrowsGray", "4RedToBlack", "4Rating", "4TrafficLights", "5Arrows", "5ArrowsGray", "5Rating", "5Quarters"];

// --- Reading ---

/// A rule as the file has it.
#[derive(Default)]
pub(crate) struct Raw {
    cells: String, kind: String, operator: String, text: Option<String>, period: String, formulas: Vec<String>, paint: Option<Rc<Paint>>, priority: i64, stops: bool,
    below: bool, with_average: bool, deviation: bool, rank: f64, share: bool, bottom: bool,
    marks: Vec<(String, String)>, colours: Vec<u32>, set: String, reversed: bool, alone: bool, /** What no rule here can say. */ other: bool, lengths: (Option<f64>, Option<f64>), axis: Option<Axis>, negative: Option<u32>, more: Vec<(&'static str, Rc<str>)>,
    /** The name by which the extension knows it. */ id: String,
}

/// The rules of an element `conditionalFormatting` that has begun: the sheet's own, or the extension's.
pub(crate) fn read(reader: &mut Reader, of: &Tag, paints: &[Rc<Paint>], colours: &Colours, raws: &mut Vec<Raw>) {
    let (first, cells) = (raws.len(), owned(of, "sqref"));
    let mut named = String::new();
    while let Some(tag) = inner(reader, of) {
        match local(tag.name) { b"cfRule" => raws.push(rule(reader, &tag, paints, colours)), b"sqref" => named = text(reader, &tag), _ => {} }
    }
    for raw in &mut raws[first..] { raw.cells = if named.is_empty() { cells.clone() } else { named.clone() }; }
}

/// The text of an element that has begun.
pub(crate) fn text(reader: &mut Reader, of: &Tag) -> String {
    let mut out = String::new();
    if of.empty { return out; }
    while let Some(event) = reader.next() {
        match event {
            Event::End(name) if name == of.name => break,
            Event::Text(text) => crate::xml::unescape(core::str::from_utf8(text).unwrap_or("\u{FFFD}"), &mut out),
            Event::Data(text) => out += core::str::from_utf8(text).unwrap_or("\u{FFFD}"),
            _ => {}
        }
    }
    out
}

fn rule(reader: &mut Reader, of: &Tag, paints: &[Rc<Paint>], colours: &Colours) -> Raw {
    let on = |name: &str| said(of, name).is_some_and(is_true);
    let mut raw = Raw {
        kind: owned(of, "type"), operator: owned(of, "operator"), text: of.attribute("text").map(|_| owned(of, "text")), period: owned(of, "timePeriod"), paint: said(of, "dxfId").and_then(|at| paints.get(at.parse::<usize>().ok()?)).cloned(),
        priority: said(of, "priority").and_then(|priority| priority.parse().ok()).unwrap_or(i64::MAX), stops: on("stopIfTrue"), below: said(of, "aboveAverage").is_some_and(|above| !is_true(above)), with_average: on("equalAverage"),
        deviation: said(of, "stdDev").is_some_and(|count| count != "0"), rank: said(of, "rank").and_then(|rank| rank.parse().ok()).unwrap_or(10.0), share: on("percent"), bottom: on("bottom"), id: owned(of, "id"), ..Raw::default()
    };
    while let Some(tag) = inner(reader, of) {
        let is = |name: &str| said(&tag, name).is_some_and(is_true);
        let not = |name: &str| said(&tag, name).is_some_and(|value| !is_true(value));
        match local(tag.name) {
            b"formula" => raw.formulas.push(text(reader, &tag)),
            // In the extension a mark's value is an element too.
            b"f" => { let text = text(reader, &tag); match raw.marks.last_mut() { Some((_, value)) => *value = text, None => raw.formulas.push(text) } }
            b"cfvo" => { raw.marks.push((owned(&tag, "type"), owned(&tag, "val"))); raw.other |= not("gte"); }
            b"color" | b"fillColor" => raw.colours.push(colours.of(&tag).map_or(0, |colour| colour.or(0))),
            b"negativeFillColor" => raw.negative = colours.of(&tag).map(|colour| colour.or(0)),
            b"axisColor" => if let Some(colour) = colours.of(&tag) { raw.more.push(("axis-color", Rc::from(format!("#{:06x}", colour.or(0))))); },
            b"dataBar" => {
                let length = |name: &str| said(&tag, name).and_then(|length| length.parse::<f64>().ok()).filter(|length| (0.0..=100.0).contains(length));
                raw.lengths = (length("minLength"), length("maxLength"));
                raw.alone = not("showValue");
                raw.axis = Some(match said(&tag, "axisPosition") { Some("none") => Axis::None, Some("middle") => Axis::Middle, _ => Axis::Zero });
                if not("gradient") { raw.more.push(("gradient", "false".into())); }
            }
            b"iconSet" => { raw.set = if tag.attribute("iconSet").is_some() { owned(&tag, "iconSet") } else { "3TrafficLights1".into() }; raw.alone = not("showValue"); raw.reversed = is("reverse"); raw.other |= is("custom"); }
            b"dxf" => raw.paint = Some(Rc::new(crate::xlsx_styles::paint(reader, &tag, colours))),
            // Of the sheet's own rule: the name of its other half.
            b"id" => raw.id = text(reader, &tag),
            b"cfIcon" => skip(reader, &tag),
            _ => {}
        }
    }
    raw
}

// Excel's formula for a text in the cell `name`; `what` that may be no text is made one.
fn looks_for(has: Has, what: &str, name: &str, any: bool) -> String {
    let same = if any { "&\"\"" } else { "" };
    match has {
        Has::Within => format!("NOT(ISERROR(SEARCH({},{})))", what, name),
        // Where one of the two is an error there is nothing to say of the text.
        Has::Not if any => format!("AND(ISERROR(SEARCH({0},{1})),NOT(ISERROR({0}&{1})))", what, name),
        Has::Not => format!("ISERROR(SEARCH({},{}))", what, name),
        Has::Begins => format!("LEFT({},LEN({}))={}{}", name, what, what, same), Has::Ends => format!("RIGHT({},LEN({}))={}{}", name, what, what, same),
    }
}
// The text SEARCH looks for with `text`; None: with some of its signs it means any.
fn as_it_is(text: &str) -> Option<String> {
    let (mut out, mut signs) = (String::new(), text.chars().peekable());
    while let Some(c) = signs.next() { match c { '~' if matches!(signs.peek(), Some('~' | '*' | '?')) => out.extend(signs.next()), '*' | '?' => return None, c => out.push(c) } }
    Some(out)
}

// The arguments of the first call of `name` in a formula.
fn argument<'a>(formula: &'a str, name: &str) -> Option<&'a str> {
    let from = formula.find(name)? + name.len();
    // Texts and the names of sheets may have any signs in them.
    let (mut depth, mut quoted) = (0, None);
    formula[from..].char_indices().find(|&(_, c)| { match (c, quoted) { ('"' | '\'', None) => quoted = Some(c), (_, Some(quote)) => if c == quote { quoted = None; }, ('(', _) => depth += 1, (')', _) => depth -= 1, _ => {} } quoted.is_none() && (depth < 0 || depth == 0 && c == ',') }).map(|(end, _)| &formula[from..from + end])
}

// The places from the highest row and the first column there are cells in to the last ones; a rule's formulas are those of
// the first.
fn about(areas: &[Area]) -> Area {
    let Some(first) = areas.first() else { return Area { sheet: 0, columns: (0, 0), rows: (0, 0) } };
    areas.iter().fold(*first, |all, area| Area { columns: (all.columns.0.min(area.columns.0), all.columns.1.max(area.columns.1)), rows: (all.rows.0.min(area.rows.0), all.rows.1.max(area.rows.1)), ..all })
}
fn first_of(cells: Area) -> At { At { sheet: cells.sheet, column: cells.columns.0, row: cells.rows.0 } }
fn formula(text: &str, cells: Area, book: &Book) -> Option<Rc<Formula>> { Formula::read(text.trim(), first_of(cells), book, Way::Office).ok().map(|formula| Rc::new(formula.over_edges(cells, false))) }

impl Raw {
    // The test of a rule whose formulas are those of the first of `cells`; None: calc has none like it.
    fn test(&self, cells: Area, book: &Book) -> Option<Test> {
        let at = first_of(cells);
        let formula = |text: &str| formula(text, cells, book);
        let one = |at: usize| formula(self.formulas.get(at)?);
        let name = format!("{}{}", column_name(at.column), at.row + 1);
        Some(match &*self.kind {
            "cellIs" => match &*self.operator {
                "between" | "notBetween" => Test::Between(self.operator == "between", one(0)?, one(1)?),
                operator => Test::Compare(COMPARED.iter().find(|(name, _)| *name == operator)?.1, one(0)?),
            },
            "expression" => {
                // What a text is looked for by a formula that way, with the text in a cell, is such a test too.
                let whole = self.formulas.first().map_or("", |formula| formula);
                let of = |has: Has| { let what = argument(whole, if matches!(has, Has::Within | Has::Not) { "SEARCH(" } else { "LEN(" })?; if whole != looks_for(has, what, &name, true) { return None; } formula(what).filter(|what| matches!(what.expression, Expression::Range(_))).map(|what| Test::Text(has, what)) };
                [Has::Within, Has::Not, Has::Begins, Has::Ends].into_iter().find_map(of).map_or_else(|| Some(Test::Formula(one(0)?)), Some)?
            }
            "containsText" | "notContainsText" | "beginsWith" | "endsWith" => {
                let has = TEXTS.iter().find(|(name, ..)| *name == self.kind)?.2;
                // The text asked for may be in a cell, which only the formula says.
                let whole = self.formulas.first().map_or("", |formula| formula);
                let what = match has { Has::Within | Has::Not => argument(whole, "SEARCH("), _ => argument(whole, "LEN(").filter(|what| whole.ends_with(&format!("={}", what))) };
                // Excel takes `*` and `?` for any signs there.
                let what = what.and_then(|what| formula(what)).map(|what| match &what.expression { Expression::Text(text) if matches!(has, Has::Within | Has::Not) => Some(Rc::new(Formula::of(Expression::Text(as_it_is(text)?.into())))), _ => Some(what) });
                if what == Some(None) { return Some(Test::Formula(one(0)?)); }
                match what.flatten().or_else(|| Some(Rc::new(Formula::of(Expression::Text(self.text.as_deref()?.into()))))) { Some(what) => Test::Text(has, what), None => Test::Formula(one(0)?) }
            }
            "containsBlanks" => Test::Formula(one(0).or_else(|| formula(&format!("LEN(TRIM({}))=0", name)))?),
            "notContainsBlanks" => Test::Formula(one(0).or_else(|| formula(&format!("LEN(TRIM({}))>0", name)))?),
            "containsErrors" => Test::Error(true), "notContainsErrors" => Test::Error(false),
            "duplicateValues" => Test::Repeated(true), "uniqueValues" => Test::Repeated(false),
            "timePeriod" => Test::Day(SPANS.iter().find(|(name, _)| *name == self.period)?.1),
            "top10" => Test::Among { largest: !self.bottom, share: self.share, count: Rc::new(Formula::of(Expression::Number(self.rank))) },
            "aboveAverage" if !self.deviation => Test::Average { above: !self.below, same: self.with_average },
            _ => return None,
        })
    }
    fn mark(&self, number: usize, cells: Area, book: &Book) -> Option<Mark> {
        let (kind, value) = self.marks.get(number)?;
        let number = || value.trim().parse::<f64>().ok().filter(|number| number.is_finite());
        Some(match &**kind {
            "min" => Mark::Least, "max" => Mark::Most, "autoMin" => Mark::LeastOr0, "autoMax" => Mark::MostOr0,
            "num" if number().is_some() => Mark::Number(number()?), "percent" if number().is_some() => Mark::Percent(number()?), "percentile" if number().is_some() => Mark::Percentile(number()?),
            "num" | "formula" => Mark::Formula(formula(value.trim().trim_start_matches('='), cells, book)?),
            _ => return None,
        })
    }
    fn kind(&self, cells: Area, book: &Book) -> Option<Kind> {
        if self.other { return None; }
        let marks = || (0..self.marks.len()).map(|number| self.mark(number, cells, book)).collect::<Option<Vec<Mark>>>();
        Some(match &*self.kind {
            "colorScale" => { let marks = marks()?; if marks.len() < 2 || marks.len() != self.colours.len() { return None; } Kind::Scale(marks.into_iter().zip(self.colours.iter().copied()).collect()) }
            "iconSet" => { let marks = marks()?; if self.set.get(..1)?.parse() != Ok(marks.len()) { return None; } Kind::Signs { set: self.set.as_str().into(), marks, alone: self.alone, reversed: self.reversed } }
            "dataBar" => {
                let mut marks = marks()?.into_iter();
                let ink = self.colours.first().copied().unwrap_or(0x638EC6);
                Kind::Bar(Bar { from: marks.next()?, to: marks.next()?, ink, below: self.negative.unwrap_or(ink), shortest: self.lengths.0.unwrap_or(10.0) / 100.0, longest: self.lengths.1.unwrap_or(90.0) / 100.0, axis: self.axis.unwrap_or_default(), alone: self.alone, kept: self.more.clone() })
            }
            _ => {
                let mut paint = self.paint.clone().unwrap_or_default();
                Rc::make_mut(&mut paint).then = if self.stops { Then::Nothing } else { Then::All };
                Kind::When(self.test(cells, book)?, paint)
            }
        })
    }
}

/// The rules of a sheet in the order they go, from the sheet's own and those of the extension, and how many are not among
/// them; `area` reads a reference on the sheet.
pub(crate) fn rules(mut own: Vec<Raw>, more: Vec<Raw>, book: &Book, area: &dyn Fn(&str) -> Option<Area>) -> (Vec<Rule>, usize) {
    // A bar of Excel 2007 is all on one side.
    for raw in &mut own { if raw.kind == "dataBar" { raw.axis = Some(Axis::None); } }
    for raw in more {
        match own.iter_mut().find(|other| !raw.id.is_empty() && other.id == raw.id) {
            Some(first) => {
                // The extension has all of a bar but its first colour.
                let colours = if raw.colours.is_empty() { core::mem::take(&mut first.colours) } else { raw.colours };
                let negative = raw.negative.or(colours.first().copied());
                *first = Raw { colours, negative, priority: first.priority, cells: core::mem::take(&mut first.cells), lengths: (raw.lengths.0.or(Some(10.0)), raw.lengths.1.or(Some(90.0))), ..raw };
            }
            None => own.push(raw),
        }
    }
    own.sort_by_key(|raw| raw.priority);
    let (mut rules, mut lost) = (Vec::new(), 0);
    for raw in own {
        let areas: Option<Vec<Area>> = raw.cells.split_whitespace().map(area).collect();
        let Some(areas) = areas.filter(|areas| !areas.is_empty()) else { lost += 1; continue };
        let cells = about(&areas);
        let areas = apart(areas);
        match raw.kind(cells, book) { Some(kind) => rules.push(Rule { areas, kind }), None => lost += 1 }
    }
    (rules, lost)
}

// --- Writing ---

/// Whether a workbook can hold the rule.
pub(crate) fn fits(rule: &Rule) -> bool {
    match &rule.kind {
        Kind::Scale(marks) => marks.len() <= 3,
        Kind::Signs { set, .. } => SETS.contains(&&**set) || NEWER.contains(&&**set),
        Kind::When(Test::Among { count, .. }, _) => rank(count).is_some(),
        _ => true,
    }
}
/// Whether the rules after this one, `later`, go for its cells in a workbook as they do here: those of LibreOffice stop
/// only some.
pub(crate) fn keeps(rule: &Rule, later: &[Rc<Rule>]) -> bool { !rule.differs(later, Then::All) || !rule.differs(later, Then::Nothing) }
fn rank(count: &Formula) -> Option<u32> { match count.expression { Expression::Number(count) if (1.0..=1000.0).contains(&count) && count == count as u32 as f64 => Some(count as u32), _ => None } }

fn cells(areas: &[Area]) -> String { let all: Vec<String> = areas.iter().map(|area| crate::xlsx::reference(*area)).collect(); all.join(" ") }

/// The rules of a sheet as its elements, and those of the extension.
pub(crate) fn write(book: &Book, sheet: u32, names: &dyn Names, styles: &mut Written) -> (String, String) {
    let (mut own, mut more) = (String::new(), String::new());
    let Some(held) = book.sheet(sheet) else { return (own, more) };
    let mut priority = 0;
    for (index, rule) in held.look.rules.iter().enumerate().filter(|(_, rule)| fits(rule)) {
        let stops = |rule: &Rule| rule.differs(&held.look.rules[index + 1..], Then::All);
        // A test of each cell by itself may be told area by area, each with a first cell of its own that all agree on.
        let alone = matches!(&rule.kind, Kind::When(Test::Compare(..) | Test::Between(..) | Test::Formula(_) | Test::Text(..) | Test::Error(_) | Test::Day(_), _));
        if first_of(about(&rule.areas)) != rule.first() && alone { for area in &rule.areas { priority += 1; let part = Rule { areas: Vec::from([*area]), kind: rule.kind.clone() }; one(&part, (priority, stops(&part)), names, book.locale, styles, (&mut own, &mut more)); } }
        else { priority += 1; one(rule, (priority, stops(rule)), names, book.locale, styles, (&mut own, &mut more)); }
    }
    (own, more)
}

#[allow(clippy::too_many_arguments)]
fn one(rule: &Rule, (priority, stops): (u32, bool), names: &dyn Names, locale: Locale, styles: &mut Written, (own, more): (&mut String, &mut String)) {
    let about = about(&rule.areas);
    let at = first_of(about);
    let written = |formula: &Formula| escape(&formula.over_edges(about, true).written(at, names, Way::Office));
    let number = |number: f64| exact(number, Locale::default());
    let id = format!("{{00000000-0000-4000-8000-{:04X}{:08X}}}", at.sheet, priority);
    // The type and the value of a mark; `newer`: as the extension has them.
    let mark = |mark: &Mark, newer: bool| {
        let (kind, value) = match mark {
            Mark::Least => ("min", None), Mark::Most => ("max", None), Mark::LeastOr0 => (if newer { "autoMin" } else { "min" }, None), Mark::MostOr0 => (if newer { "autoMax" } else { "max" }, None),
            Mark::Number(value) => ("num", Some(number(*value))), Mark::Percent(value) => ("percent", Some(number(*value))), Mark::Percentile(value) => ("percentile", Some(number(*value))), Mark::Formula(formula) => ("formula", Some(written(formula))),
        };
        match value { None => format!("<{}cfvo type=\"{}\"/>", if newer { "x14:" } else { "" }, kind), Some(value) if newer => format!("<x14:cfvo type=\"{}\"><xm:f>{}</xm:f></x14:cfvo>", kind, value), Some(value) => format!("<cfvo type=\"{}\" val=\"{}\"/>", kind, value) }
    };
    let cells = cells(&rule.areas);
    let mut out = String::new();
    match &rule.kind {
        Kind::When(test, paint) => {
            let name = format!("{}{}", column_name(at.column), at.row + 1);
            let (kind, formulas) = when(test, &name, &|formula| formula.over_edges(about, true).written(at, names, Way::Office));
            out += &format!("<cfRule {} dxfId=\"{}\" priority=\"{}\"{}>", kind, styles.paint(paint, locale), priority, if stops { " stopIfTrue=\"1\"" } else { "" });
            for formula in formulas { out += &format!("<formula>{}</formula>", formula); }
            out += "</cfRule>";
        }
        Kind::Scale(marks) => {
            out += &format!("<cfRule type=\"colorScale\" priority=\"{}\"><colorScale>", priority);
            for (its, _) in marks { out += &mark(its, false); }
            for (_, colour) in marks { out += &format!("<color rgb=\"FF{:06X}\"/>", colour); }
            out += "</colorScale></cfRule>";
        }
        Kind::Signs { set, marks, alone, reversed } => {
            let hidden = format!("{}{}", if *alone { " showValue=\"0\"" } else { "" }, if *reversed { " reverse=\"1\"" } else { "" });
            if NEWER.contains(&&**set) {
                *more += &format!("<x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:cfRule type=\"iconSet\" priority=\"{}\" id=\"{}\"><x14:iconSet iconSet=\"{}\"{}>{}</x14:iconSet></x14:cfRule><xm:sqref>{}</xm:sqref></x14:conditionalFormatting>", priority, id, set, hidden, marks.iter().map(|its| mark(its, true)).collect::<String>(), cells);
                return;
            }
            out += &format!("<cfRule type=\"iconSet\" priority=\"{}\"><iconSet iconSet=\"{}\"{}>{}</iconSet></cfRule>", priority, set, hidden, marks.iter().map(|its| mark(its, false)).collect::<String>());
        }
        Kind::Bar(bar) => {
            let (hidden, percent) = (if bar.alone { " showValue=\"0\"" } else { "" }, |part: f64| crate::maths::round(part * 100.0));
            let plain = bar.axis == Axis::None && !matches!(bar.from, Mark::LeastOr0) && !matches!(bar.to, Mark::MostOr0) && bar.below == bar.ink && bar.kept.is_empty();
            out += &format!("<cfRule type=\"dataBar\" priority=\"{}\"><dataBar minLength=\"{}\" maxLength=\"{}\"{}>{}{}<color rgb=\"FF{:06X}\"/></dataBar>", priority, percent(bar.shortest), percent(bar.longest), hidden, mark(&bar.from, false), mark(&bar.to, false), bar.ink);
            if !plain {
                out += &format!("<extLst><ext xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" uri=\"{{B025F937-C7B1-47D3-B67F-A62EFF666E3E}}\"><x14:id>{}</x14:id></ext></extLst>", id);
                let kept = |name: &str| bar.kept.iter().find(|(other, _)| *other == name).map(|(_, value)| &**value);
                let axis = kept("axis-color").and_then(|colour| colour.strip_prefix('#')).filter(|colour| colour.len() == 6 && colour.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or("000000");
                *more += &format!("<x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:cfRule type=\"dataBar\" id=\"{}\"><x14:dataBar minLength=\"{}\" maxLength=\"{}\"{}{}{}>{}{}<x14:negativeFillColor rgb=\"FF{:06X}\"/><x14:axisColor rgb=\"FF{}\"/></x14:dataBar></x14:cfRule><xm:sqref>{}</xm:sqref></x14:conditionalFormatting>",
                    id, percent(bar.shortest), percent(bar.longest), hidden, if kept("gradient") == Some("false") { " gradient=\"0\"" } else { "" }, match bar.axis { Axis::Zero => "", Axis::Middle => " axisPosition=\"middle\"", Axis::None => " axisPosition=\"none\"" }, mark(&bar.from, true), mark(&bar.to, true), bar.below, axis.to_uppercase(), cells);
            }
            out += "</cfRule>";
        }
    }
    *own += &format!("<conditionalFormatting sqref=\"{}\">{}</conditionalFormatting>", cells, out);
}

// The type of a test with what belongs to it, and its formulas: Excel goes by these where a test has both.
fn when(test: &Test, name: &str, bare: &dyn Fn(&Formula) -> String) -> (String, Vec<String>) {
    let day = format!("ROUNDDOWN({},0)", name);
    let written = |formula: &Formula| escape(&bare(formula));
    match test {
        Test::Compare(operator, formula) => (format!("type=\"cellIs\" operator=\"{}\"", COMPARED.iter().find(|(_, other)| other == operator).map_or("equal", |(name, _)| name)), [written(formula)].into()),
        Test::Between(inside, first, second) => (format!("type=\"cellIs\" operator=\"{}\"", if *inside { "between" } else { "notBetween" }), [written(first), written(second)].into()),
        Test::Formula(formula) => (String::from("type=\"expression\""), [written(formula)].into()),
        Test::Text(has, formula) => {
            let text = match &formula.expression { Expression::Text(text) => Some(String::from(&**text)), Expression::Number(number) => crate::rules::text(&Value::Number(*number)), Expression::Logical(logical) => crate::rules::text(&Value::Logical(*logical)), _ => None };
            // One in a cell is asked for by a formula: LibreOffice goes by the attribute, which has the text only.
            let Some(text) = text else {
                let what = if matches!(formula.expression, Expression::Range(_)) { bare(formula) } else { format!("({})", bare(formula)) };
                return (String::from("type=\"expression\""), [escape(&looks_for(*has, &what, name, true))].into());
            };
            let (kind, operator, _) = TEXTS.iter().find(|(_, _, other)| other == has).copied().unwrap_or(TEXTS[0]);
            let what = if matches!(has, Has::Within | Has::Not) { text.replace('~', "~~").replace('*', "~*").replace('?', "~?") } else { text.clone() };
            (format!("type=\"{}\" operator=\"{}\" text=\"{}\"", kind, operator, escape(&text)), [looks_for(*has, &written(&Formula::of(Expression::Text(what.into()))), name, false)].into())
        }
        Test::Repeated(often) => (format!("type=\"{}\"", if *often { "duplicateValues" } else { "uniqueValues" }), Vec::new()),
        Test::Among { largest, share, count } => (format!("type=\"top10\"{}{} rank=\"{}\"", if *share { " percent=\"1\"" } else { "" }, if *largest { "" } else { " bottom=\"1\"" }, rank(count).unwrap_or(10)), Vec::new()),
        Test::Average { above, same } => (format!("type=\"aboveAverage\"{}{}", if *above { "" } else { " aboveAverage=\"0\"" }, if *same { " equalAverage=\"1\"" } else { "" }), Vec::new()),
        Test::Error(error) => if *error { (String::from("type=\"containsErrors\""), [format!("ISERROR({})", name)].into()) } else { (String::from("type=\"notContainsErrors\""), [format!("NOT(ISERROR({}))", name)].into()) },
        Test::Day(span) => {
            let month = |by: &str| format!("AND(MONTH({0})=MONTH(EDATE(TODAY(),{1})),YEAR({0})=YEAR(EDATE(TODAY(),{1})))", name, by);
            let formula = match span {
                Span::Yesterday => format!("{}=TODAY()-1", day), Span::Today => format!("{}=TODAY()", day), Span::Tomorrow => format!("{}=TODAY()+1", day),
                Span::Last7 => format!("AND(TODAY()-{0}&lt;=6,{0}&lt;=TODAY())", day),
                Span::LastWeek => format!("AND(TODAY()-{0}&gt;=WEEKDAY(TODAY()),TODAY()-{0}&lt;WEEKDAY(TODAY())+7)", day),
                Span::ThisWeek => format!("AND(TODAY()-{0}&lt;=WEEKDAY(TODAY())-1,{0}-TODAY()&lt;=7-WEEKDAY(TODAY()))", day),
                Span::NextWeek => format!("AND({0}-TODAY()&gt;7-WEEKDAY(TODAY()),{0}-TODAY()&lt;15-WEEKDAY(TODAY()))", day),
                Span::LastMonth => month("-1"), Span::ThisMonth => month("0"), Span::NextMonth => month("1"),
                // Excel has no words for years.
                Span::LastYear => return (String::from("type=\"expression\""), [format!("YEAR({})=YEAR(TODAY())-1", name)].into()),
                Span::ThisYear => return (String::from("type=\"expression\""), [format!("YEAR({})=YEAR(TODAY())", name)].into()),
                Span::NextYear => return (String::from("type=\"expression\""), [format!("YEAR({})=YEAR(TODAY())+1", name)].into()),
            };
            (format!("type=\"timePeriod\" timePeriod=\"{}\"", SPANS.iter().find(|(_, other)| other == span).map_or("", |(name, _)| name)), [formula].into())
        }
    }
}
