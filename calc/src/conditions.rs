//! Formats by conditions in an OpenDocument spreadsheet (259-APP-0296): LibreOffice's own elements, which can say all of
//! them, are read and written; what ODF itself has for them (`style:map`, ODF 1.3 part 3, 16.3) is read where a file has
//! only that.
use crate::book::Book;
use crate::formula::{exact, file_prefix, read_address, Area, At, Formula, Operator, Way};
use crate::number_styles::escape;
use crate::package::{owned, said};
use crate::rules::{apart, Axis, Bar, Has, Kind, Mark, Paint, Rule, Span, Test};
use crate::value::Locale;
use crate::xml::{local, Event, Reader, Tag};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

const SPANS: [(&str, Span); 13] = [
    ("yesterday", Span::Yesterday), ("today", Span::Today), ("tomorrow", Span::Tomorrow), ("last-7-days", Span::Last7), ("last-week", Span::LastWeek), ("this-week", Span::ThisWeek), ("next-week", Span::NextWeek),
    ("last-month", Span::LastMonth), ("this-month", Span::ThisMonth), ("next-month", Span::NextMonth), ("last-year", Span::LastYear), ("this-year", Span::ThisYear), ("next-year", Span::NextYear),
];
const TEXTS: [(&str, Has); 4] = [("not-contains-text", Has::Not), ("contains-text", Has::Within), ("begins-with", Has::Begins), ("ends-with", Has::Ends)];
const AMONG: [(&str, bool, bool); 4] = [("top-elements", true, false), ("bottom-elements", false, false), ("top-percent", true, true), ("bottom-percent", false, true)];
const PLAIN: [(&str, Test); 8] = [
    ("duplicate", Test::Repeated(true)), ("unique", Test::Repeated(false)), ("is-error", Test::Error(true)), ("is-no-error", Test::Error(false)),
    ("above-average", Test::Average { above: true, same: false }), ("below-average", Test::Average { above: false, same: false }), ("above-equal-average", Test::Average { above: true, same: true }), ("below-equal-average", Test::Average { above: false, same: true }),
];
const COMPARED: [(&str, Operator); 7] = [(">=", Operator::MoreOrSame), ("<=", Operator::LessOrSame), ("!=", Operator::Other), ("<>", Operator::Other), ("=", Operator::Same), (">", Operator::More), ("<", Operator::Less)];

// --- Reading ---

// The part in brackets of `name(…)`.
fn inside<'a>(text: &'a str, name: &str) -> Option<&'a str> { text.strip_prefix(name)?.trim_start().strip_prefix('(')?.trim_end().strip_suffix(')') }
// Where the first comma is that parts two formulas: in no text, reference or brackets.
fn comma(text: &str) -> Option<usize> {
    let (mut depth, mut quote) = (0i32, None);
    text.char_indices().find(|&(_, c)| {
        match quote { Some(open) => { if c == open { quote = None; } } None => match c { '"' | '\'' => quote = Some(c), '(' | '[' | '{' => depth += 1, ')' | ']' | '}' => depth -= 1, _ => {} } }
        c == ',' && quote.is_none() && depth == 0
    }).map(|(at, _)| at)
}

/// The test a file's condition is, its formulas those of the cell `at`: LibreOffice's words and ODF's.
pub fn test(text: &str, at: At, book: &Book) -> Option<Test> {
    let formula = |text: &str| Formula::read(text.trim(), at, book, Way::File).ok().map(Rc::new);
    let text = text.trim();
    let text = text.strip_prefix("of:").unwrap_or(text);
    let pair = |text: &str| { let comma = comma(text)?; Some((formula(&text[..comma])?, formula(&text[comma + 1..])?)) };
    if let Some((_, test)) = PLAIN.iter().find(|(name, _)| text.trim_end_matches("()") == *name) { return Some(test.clone()); }
    if let Some(whole) = inside(text, "formula-is").or_else(|| inside(text, "is-true-formula")) { return Some(Test::Formula(formula(whole)?)); }
    for (name, inner) in [("between", true), ("not-between", false), ("cell-content-is-between", true), ("cell-content-is-not-between", false)] { if let Some(both) = inside(text, name) { let (first, second) = pair(both)?; return Some(Test::Between(inner, first, second)); } }
    if let Some((what, has)) = TEXTS.iter().find_map(|(name, has)| Some((inside(text, name)?, *has))) { return Some(Test::Text(has, formula(what)?)); }
    if let Some((count, largest, share)) = AMONG.iter().find_map(|(name, largest, share)| Some((inside(text, name)?, *largest, *share))) { return Some(Test::Among { largest, share, count: formula(count)? }); }
    let text = text.strip_prefix("cell-content()").unwrap_or(text).trim_start();
    let (value, operator) = COMPARED.iter().find_map(|(sign, operator)| Some((text.strip_prefix(sign)?, *operator)))?;
    Some(Test::Compare(operator, formula(value)?))
}

fn colour(text: Option<&str>) -> Option<u32> { u32::from_str_radix(text?.strip_prefix('#').filter(|digits| digits.len() == 6)?, 16).ok() }
fn mark(tag: &Tag, at: At, book: &Book) -> Option<Mark> {
    let number = || said(tag, "value")?.trim().parse::<f64>().ok().filter(|number| number.is_finite());
    Some(match said(tag, "type")? {
        "minimum" => Mark::Least, "maximum" => Mark::Most, "auto-minimum" => Mark::LeastOr0, "auto-maximum" => Mark::MostOr0,
        "number" => Mark::Number(number()?), "percent" => Mark::Percent(number()?), "percentile" => Mark::Percentile(number()?),
        "formula" => Mark::Formula(Rc::new(Formula::read(owned(tag, "value").trim().trim_start_matches('='), at, book, Way::File).ok()?)),
        _ => return None,
    })
}

/// The areas a list of them names, none of them twice; none if one of them is no area of this sheet.
fn areas(text: &str, sheet: u32, book: &Book) -> Option<Vec<Area>> {
    let mut quoted = false;
    let all: Option<Vec<Area>> = text.split(|c: char| { quoted ^= c == '\''; c == ' ' && !quoted }).filter(|part| !part.is_empty()).map(|part| read_address(part, book).filter(|area| area.sheet == sheet)).collect();
    all.filter(|all| !all.is_empty()).map(apart)
}

/// The rules up to the end of `calcext:conditional-formats`, and how many are not among them; `paint` gives a style by the
/// name it is shown by.
pub fn read(reader: &mut Reader, sheet: u32, book: &Book, paint: &mut dyn FnMut(&str) -> Rc<Paint>) -> (Vec<Rule>, usize) {
    let (mut rules, mut lost) = (Vec::new(), 0);
    let mut cells: Option<Vec<Area>> = None;
    // What has begun: its marks, and their colours.
    let (mut marks, mut entries): (Vec<(Mark, u32)>, usize) = (Vec::new(), 0);
    let mut open: Option<Kind> = None;
    while let Some(event) = reader.next() {
        let (name, tag) = match &event { Event::Start(tag) => (local(tag.name), Some(tag)), Event::End(name) => (local(name), None), _ => continue };
        let first = cells.as_ref().and_then(|cells| cells.first()).map_or(At { sheet, column: 0, row: 0 }, |area| At { sheet, column: area.columns.0, row: area.rows.0 });
        let mut found = |kind: Option<Kind>| match (kind, &cells) { (Some(kind), Some(cells)) => rules.push(Rule { areas: cells.clone(), kind }), _ => lost += 1 };
        match (name, tag) {
            (b"conditional-formats", None) => break,
            (b"conditional-format", Some(tag)) => cells = areas(&owned(tag, "target-range-address"), sheet, book),
            (b"condition", Some(tag)) => {
                // The formulas are those of this cell.
                let base = read_address(&owned(tag, "base-cell-address"), book).map_or(first, |area| At { sheet: area.sheet, column: area.columns.0, row: area.rows.0 });
                found(test(&owned(tag, "value"), base, book).map(|test| Kind::When(test, paint(&owned(tag, "apply-style-name")))));
            }
            (b"date-is", Some(tag)) => found(said(tag, "date").and_then(|date| SPANS.iter().find(|(name, _)| *name == date)).map(|(_, span)| Kind::When(Test::Day(*span), paint(&owned(tag, "style"))))),
            (b"color-scale" | b"data-bar" | b"icon-set", Some(tag)) => {
                (marks, entries) = (Vec::new(), 0);
                let length = |name: &str, usual: f64| said(tag, name).and_then(|length| length.parse::<f64>().ok()).filter(|length| (0.0..=100.0).contains(length)).unwrap_or(usual) / 100.0;
                let alone = said(tag, "show-value") == Some("false");
                open = Some(match name {
                    b"color-scale" => Kind::Scale(Vec::new()),
                    b"icon-set" => Kind::Signs { set: owned(tag, "icon-set-type").as_str().into(), marks: Vec::new(), alone, reversed: false },
                    _ => {
                        let ink = colour(said(tag, "positive-color")).unwrap_or(0x638EC6);
                        Kind::Bar(Bar {
                            from: Mark::LeastOr0, to: Mark::MostOr0, ink, below: colour(said(tag, "negative-color")).unwrap_or(ink), shortest: length("min-length", 0.0), longest: length("max-length", 100.0),
                            axis: match said(tag, "axis-position") { Some("none") => Axis::None, Some("middle") => Axis::Middle, _ => Axis::Zero }, alone,
                            kept: KEPT.iter().filter_map(|&name| Some((name, Rc::from(said(tag, name).filter(|value| value.len() < 40)?)))).collect(),
                        })
                    }
                });
                if tag.empty { open = None; found(None); }
            }
            (b"color-scale-entry" | b"formatting-entry", Some(tag)) => {
                entries += 1;
                if let Some(mark) = mark(tag, first, book) { marks.push((mark, colour(said(tag, "color")).unwrap_or(0xFFFFFF))); }
                if let Some(Kind::Signs { alone, .. } | Kind::Bar(Bar { alone, .. })) = &mut open { *alone |= said(tag, "show-value") == Some("false"); }
            }
            (b"color-scale" | b"data-bar" | b"icon-set", None) => {
                let marks = core::mem::take(&mut marks);
                // One that is not understood would move the others.
                let whole = marks.len() == entries;
                found(open.take().filter(|_| whole).and_then(|kind| match kind {
                    Kind::Scale(_) => (2..=16).contains(&marks.len()).then_some(Kind::Scale(marks)),
                    Kind::Signs { set, alone, .. } => (2..=16).contains(&marks.len()).then(|| Kind::Signs { set, marks: marks.into_iter().map(|(mark, _)| mark).collect(), alone, reversed: false }),
                    Kind::Bar(bar) => { let mut marks = marks.into_iter().map(|(mark, _)| mark); Some(Kind::Bar(Bar { from: marks.next()?, to: marks.next()?, ..bar })) }
                    Kind::When(..) => None,
                }));
            }
            _ => {}
        }
    }
    (rules, lost)
}
// Of a bar, not shown here.
pub(crate) const KEPT: [&str; 2] = ["gradient", "axis-color"];

// --- Writing ---

/// The looks of a book's rules, each with the name it has in the file.
pub struct Names(Vec<(Rc<Paint>, String)>);
impl Names {
    pub fn of(book: &Book) -> Self {
        let mut names: Vec<(Rc<Paint>, String)> = Vec::new();
        let rules = book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).flat_map(|sheet| &sheet.look.rules);
        for paint in rules.filter_map(|rule| if let Kind::When(_, paint) = &rule.kind { Some(paint) } else { None }) {
            if names.iter().any(|(other, _)| Rc::ptr_eq(other, paint) || other == paint) { continue; }
            let is_free = |name: &str| name != crate::ods::USUAL && names.iter().all(|(_, other)| other != name);
            let own = Some(String::from(&*paint.name)).filter(|name| !name.is_empty() && is_free(name));
            let name = own.unwrap_or_else(|| (1..).map(|n| format!("Condition {}", n)).find(|name| is_free(name)).unwrap_or_default());
            names.push((paint.clone(), name));
        }
        Self(names)
    }
    fn name(&self, paint: &Rc<Paint>) -> &str { self.0.iter().find(|(other, _)| Rc::ptr_eq(other, paint) || other == paint).map_or("", |(_, name)| name) }
    /// The styles as elements.
    pub fn styles(&self, book: &Book) -> String {
        let mut out = String::new();
        for (number, (paint, name)) in self.0.iter().enumerate() {
            let format = paint.format.as_ref().and_then(|format| crate::format::Format::new(format).ok());
            if let Some(format) = &format { crate::number_styles::write(format, &format!("NC{}", number), &mut out); }
            out += &format!("<style:style style:name=\"cond{}\" style:display-name=\"{}\" style:family=\"table-cell\" style:parent-style-name=\"{}\"", number, escape(name), crate::ods::USUAL);
            if format.is_some() { out += &format!(" style:data-style-name=\"NC{}\"", number); }
            out.push('>');
            crate::cell_styles::write_paint(paint, book.face(0), &book.usual, &mut out);
            out += "</style:style>";
        }
        out
    }
}

fn condition(test: &Test, at: At, book: &Book) -> String {
    let text = |formula: &Formula| formula.written(at, book, Way::File);
    match test {
        Test::Compare(operator, formula) => format!("{}{}", COMPARED.iter().find(|(_, other)| other == operator).map_or("=", |(sign, _)| sign), text(formula)),
        Test::Between(inner, first, second) => format!("{}between({},{})", if *inner { "" } else { "not-" }, text(first), text(second)),
        Test::Formula(formula) => format!("formula-is({})", text(formula)),
        Test::Text(has, formula) => format!("{}({})", TEXTS.iter().find(|(_, other)| other == has).map_or("", |(name, _)| name), text(formula)),
        Test::Among { largest, share, count } => format!("{}({})", AMONG.iter().find(|(_, first, second)| first == largest && second == share).map_or("", |(name, ..)| name), text(count)),
        other => String::from(PLAIN.iter().find(|(_, plain)| plain == other).map_or("", |(name, _)| name)),
    }
}
fn mark_written(mark: &Mark, at: At, book: &Book) -> String {
    let number = |number: &f64| exact(*number, Locale::default());
    let (kind, value) = match mark {
        Mark::Least => ("minimum", String::from("0")), Mark::Most => ("maximum", String::from("0")), Mark::LeastOr0 => ("auto-minimum", String::from("0")), Mark::MostOr0 => ("auto-maximum", String::from("0")),
        Mark::Number(value) => ("number", number(value)), Mark::Percent(value) => ("percent", number(value)), Mark::Percentile(value) => ("percentile", number(value)), Mark::Formula(formula) => ("formula", formula.written(at, book, Way::File)),
    };
    format!(" calcext:value=\"{}\" calcext:type=\"{}\"", escape(&value), kind)
}

/// `Sheet2.A1:Sheet2.C3`.
fn address(area: Area, prefix: &str) -> String {
    let corner = |column: u32, row: u32| format!("{}.{}{}", prefix, crate::formula::column_name(column), row + 1);
    let first = corner(area.columns.0, area.rows.0);
    if area.single().is_some() { first } else { format!("{}:{}", first, corner(area.columns.1, area.rows.1)) }
}

/// The rules of a sheet as elements after its rows.
pub fn write(book: &Book, sheet: u32, names: &Names) -> String {
    let mut out = String::new();
    let Some(held) = book.sheet(sheet).filter(|held| !held.look.rules.is_empty()) else { return out };
    let prefix = file_prefix(&held.name);
    let prefix = prefix.strip_prefix('$').unwrap_or(&prefix);
    out += "<calcext:conditional-formats>";
    let mut last: Option<&Rule> = None;
    for rule in &held.look.rules {
        // Rules one after another for the same cells are parts of one format.
        if last.is_none_or(|last| last.areas != rule.areas) {
            if last.is_some() { out += "</calcext:conditional-format>"; }
            let cells: Vec<String> = rule.areas.iter().map(|area| address(*area, prefix)).collect();
            out += &format!("<calcext:conditional-format calcext:target-range-address=\"{}\">", escape(&cells.join(" ")));
        }
        last = Some(rule);
        let at = rule.first();
        let entry = |mark: &Mark, more: &str| format!("<calcext:formatting-entry{}{}/>", more, mark_written(mark, at, book));
        const ALONE: &str = " calcext:show-value=\"false\"";
        match &rule.kind {
            Kind::When(Test::Day(span), paint) => out += &format!("<calcext:date-is calcext:style=\"{}\" calcext:date=\"{}\"/>", escape(names.name(paint)), SPANS.iter().find(|(_, other)| other == span).map_or("", |(name, _)| name)),
            Kind::When(test, paint) => out += &format!("<calcext:condition calcext:apply-style-name=\"{}\" calcext:value=\"{}\" calcext:base-cell-address=\"{}\"/>", escape(names.name(paint)), escape(&condition(test, at, book)), escape(&address(Area::cell(at), prefix))),
            Kind::Scale(marks) => {
                out += "<calcext:color-scale>";
                for (mark, colour) in marks { out += &format!("<calcext:color-scale-entry{} calcext:color=\"#{:06x}\"/>", mark_written(mark, at, book), colour); }
                out += "</calcext:color-scale>";
            }
            Kind::Bar(bar) => {
                out += &format!("<calcext:data-bar calcext:min-length=\"{}\" calcext:max-length=\"{}\" calcext:negative-color=\"#{:06x}\" calcext:positive-color=\"#{:06x}\"", exact(bar.shortest * 100.0, Locale::default()), exact(bar.longest * 100.0, Locale::default()), bar.below, bar.ink);
                match bar.axis { Axis::Zero => {} Axis::Middle => out += " calcext:axis-position=\"middle\"", Axis::None => out += " calcext:axis-position=\"none\"" }
                for (name, value) in &bar.kept { out += &format!(" calcext:{}=\"{}\"", name, escape(value)); }
                out += &format!("{}>{}{}</calcext:data-bar>", if bar.alone { ALONE } else { "" }, entry(&bar.from, ""), entry(&bar.to, ""));
            }
            Kind::Signs { set, marks, alone, .. } => {
                out += &format!("<calcext:icon-set calcext:icon-set-type=\"{}\">", escape(set));
                for (at, mark) in marks.iter().enumerate() { out += &entry(mark, if *alone && at == 0 { ALONE } else { "" }); }
                out += "</calcext:icon-set>";
            }
        }
    }
    out += "</calcext:conditional-format></calcext:conditional-formats>";
    out
}
