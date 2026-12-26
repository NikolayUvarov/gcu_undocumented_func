//! Charts in a workbook (ECMA-376 part 1, 20.5 and 21.2; 259-APP-0301): a sheet names a drawing, a drawing says where each
//! chart is over the sheet, and a chart is a document of its own.
//!
//! As with those of `.ods`, what of a chart is not shown is told, and its document is kept, without the numbers it had from
//! its cells, until the chart is changed here.
use crate::book::{Book, Look};
use crate::chart::{colour, Bounds, Chart, Data, Kept, Kind, Named, Place, Series, Stack, SERIES};
use crate::formula::{Area, At, Expression, Formula, Names, Way, COLUMNS, ROWS};
use crate::maths;
use crate::number_styles::escape;
use crate::ods_charts::{changed, Framed, Seen, TOO_LONG};
use crate::package::{owned, said};
use crate::value::Value;
use crate::xlsx::{address, Relation, MARGIN};
use crate::xlsx_styles::{is_true, skip, Colours};
use crate::xml::{local, unescape, Event, Reader, Tag};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// The longest document that is kept.
const KEPT: usize = 256 << 10;
/// What goes with a chart's document and is kept with it: the last part of its relation's type, that type, and what it is.
pub(crate) const BESIDE: [(&str, &str, &str); 3] = [
    ("chartStyle", "http://schemas.microsoft.com/office/2011/relationships/chartStyle", "application/vnd.ms-office.chartstyle+xml"),
    ("chartColorStyle", "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle", "application/vnd.ms-office.chartcolorstyle+xml"),
    ("themeOverride", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/themeOverride", "application/vnd.openxmlformats-officedocument.themeOverride+xml"),
];
/// Lengths are counted in these, 914 400 to an inch.
const EMU: f64 = 914_400.0;
/// The height of a row, which `calc` has all alike: 15 points. A character is 7 dots wide.
const ROW: f64 = 15.0 / 72.0;
const DOTS: f64 = 96.0;

pub(crate) const OTHERS: &str = "charts of kinds calc has not";

// --- Where they are ---

/// How wide a column is, in inches.
fn wide(look: &Look, column: u32) -> f64 { maths::round((look.width(column) as f64 - MARGIN).max(0.0) * 7.0) / DOTS }

/// A place whose offset stays inside its cell, as Excel has it.
fn within((mut column, mut row): (u32, u32), (mut x, mut y): (f64, f64), look: &Look) -> ((u32, u32), (f64, f64)) {
    while x > 0.0 && column + 1 < COLUMNS { let width = wide(look, column); if x < width { break; } (x, column) = (x - width, column + 1); }
    while y > 0.0 && row + 1 < ROWS { let height = if look.hides(row) { 0.0 } else { ROW }; if y < height { break; } (y, row) = (y - height, row + 1); }
    ((column, row), (x, y))
}

/// Where something over a sheet begins and ends.
#[derive(Default)]
struct Anchor { /** Column and row, and how far into them; the ends of a second pair may be missing. */ corners: [[f64; 4]; 2], both: bool, at: Option<(f64, f64)>, size: Option<(f64, f64)>, name: String, charts: Vec<String>, begun: bool }

impl Anchor {
    fn place(&self, sheet: u32, book: &Book) -> Place {
        let [from, to] = self.corners;
        let cell = |corner: [f64; 4]| (corner[0].clamp(0.0, COLUMNS as f64 - 1.0) as u32, corner[2].clamp(0.0, ROWS as f64 - 1.0) as u32);
        let into = |corner: [f64; 4]| (corner[1].max(0.0) / EMU, corner[3].max(0.0) / EMU);
        let mut place = Place { cell: self.at.is_none().then(|| cell(from)), offset: self.at.map_or(into(from), |(x, y)| (x / EMU, y / EMU)), ..Place::default() };
        if let Some((width, height)) = self.size.filter(|size| size.0 > 0.0 && size.1 > 0.0) { place.size = (width / EMU, height / EMU); }
        else if let (true, Some(held)) = (self.both, book.sheet(sheet)) {
            // It reaches over so many columns and rows, whatever these are wide here.
            let ((left, top), (right, bottom)) = (cell(from), cell(to));
            let across: f64 = (left..right.min(left + 1000)).map(|column| wide(&held.look, column)).sum();
            let down = (top..bottom.min(top + 1000)).filter(|&row| !held.look.hides(row)).count() as f64 * ROW;
            let (into, end) = (into(from), into(to));
            let size = (across - into.0 + end.0, down - into.1 + end.1);
            if size.0 > 0.1 && size.1 > 0.1 { place.size = size; }
        }
        place
    }
}

/// The charts of a drawing, and how many of its things are no charts `calc` can read: those of newer kinds, and pictures.
pub(crate) fn placed(drawing: &[u8], relations: &[Relation], sheet: u32, book: &Book) -> (Vec<Framed>, usize, usize) {
    let (mut all, mut newer, mut others) = (Vec::new(), 0, 0);
    let mut reader = Reader::new(drawing);
    let (mut now, mut corner, mut field): (Option<Anchor>, usize, Option<usize>) = (None, 0, None);
    let mut text = String::new();
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => {
                let name = local(tag.name);
                if matches!(name, b"twoCellAnchor" | b"oneCellAnchor" | b"absoluteAnchor") { now = (!tag.empty).then(|| Anchor { both: name == b"twoCellAnchor", ..Anchor::default() }); continue; }
                let Some(anchor) = &mut now else { continue };
                let number = |name: &str| said(&tag, name).and_then(|number| number.parse::<f64>().ok()).filter(|number| number.is_finite()).unwrap_or(0.0);
                match name {
                    b"from" => corner = 0,
                    b"to" => corner = 1,
                    b"col" | b"colOff" | b"row" | b"rowOff" if !anchor.begun => { field = [&b"col"[..], b"colOff", b"row", b"rowOff"].iter().position(|other| *other == name); text.clear(); }
                    b"pos" if !anchor.begun => anchor.at = Some((number("x"), number("y"))),
                    // Of its own size one between two cells says it again, or 0.
                    b"ext" => if anchor.size.is_none_or(|size| size.0 <= 0.0) { anchor.size = Some((number("cx"), number("cy"))); },
                    b"graphicFrame" | b"sp" | b"pic" | b"grpSp" | b"cxnSp" | b"contentPart" => anchor.begun = true,
                    b"cNvPr" => if anchor.name.is_empty() { anchor.name = owned(&tag, "name"); },
                    b"chart" => anchor.charts.push(owned(&tag, "id")),
                    _ => {}
                }
            }
            Event::Text(part) => if field.is_some() { text += core::str::from_utf8(part).unwrap_or(""); },
            Event::End(name) => match local(name) {
                b"twoCellAnchor" | b"oneCellAnchor" | b"absoluteAnchor" => {
                    let Some(anchor) = now.take() else { continue };
                    if anchor.charts.is_empty() { others += 1; }
                    let place = anchor.place(sheet, book);
                    for id in &anchor.charts {
                        match relations.iter().find(|relation| relation.id == *id) { Some(relation) if relation.kind == "chart" => all.push(Framed { sheet, object: relation.target.clone(), name: anchor.name.clone(), place }), _ => newer += 1 }
                    }
                }
                _ => if let (Some(at), Some(anchor)) = (field.take(), &mut now) { anchor.corners[corner][at] = text.trim().parse().ok().filter(|number: &f64| number.is_finite()).unwrap_or(0.0); },
            },
            Event::Data(_) => {}
        }
    }
    (all, newer, others)
}

// --- Reading ---

/// An axis: what is written beside it, and its scale.
#[derive(Default)]
struct Axis { id: String, title: String, bounds: Bounds, reversed: bool, logarithmic: bool, deleted: bool }

/// A series as the file has it: its name, the names of its places or its x, and its values.
#[derive(Default)]
struct Raw { name: Option<String>, text: Option<String>, places: Option<String>, values: Option<String>, literal: bool, order: u32, /** Of what is filled, of its line, and of its marks. */ inks: [Option<u32>; 3], bare: bool }

/// The cells a formula of a chart names.
fn cells(text: &str, book: &Book) -> Option<Area> {
    let at = At { sheet: *book.sheets().first()?, column: 0, row: 0 };
    let name = text.rsplit('!').next().unwrap_or(text);
    match Formula::read(text.trim(), at, book, Way::Office).map(|formula| formula.expression) {
        Ok(Expression::Range(range)) => range.area(at),
        // A name for cells, by itself or after the name of a sheet or of the book.
        _ => book.named(name.trim()).ok(),
    }
}

// The colour an element holds, `<a:solidFill>` or one of its kin, read to its end.
fn ink(reader: &mut Reader, of: &Tag, colours: &Colours) -> Option<u32> {
    let (mut colour, mut depth) = (None, 1);
    if of.empty { return None; }
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => {
                match local(tag.name) { b"srgbClr" | b"schemeClr" | b"sysClr" => colour = colour.or_else(|| colours.drawn(&tag)), name => if let (Some(was), Some(part)) = (colour, said(&tag, "val").and_then(|part| part.parse::<f64>().ok())) { colour = Some(Colours::changed(was, name, part / 100_000.0)); } }
                if !tag.empty { depth += 1; }
            }
            Event::End(_) => { depth -= 1; if depth == 0 { break; } }
            _ => {}
        }
    }
    colour
}

/// The chart in its document; None: it is no chart. What it is where the book can have none of the kind.
pub(crate) fn read(document: &[u8], beside: Vec<(&'static str, Vec<u8>)>, framed: &Framed, book: &Book, colours: &Colours) -> Option<Result<Seen, &'static str>> {
    let mut reader = Reader::new(document);
    // Excel says that hidden cells are left out, and nothing where they are not.
    let mut chart = Chart { name: framed.name.clone(), legend: false, hidden: true, place: framed.place, ..Chart::default() };
    let (mut kind, mut more, mut raw, mut axes): (Option<Kind>, Vec<&'static str>, Vec<Raw>, Vec<Axis>) = (None, Vec::new(), Vec::new(), Vec::new());
    // The axes of the first group of series, and how many groups there are.
    let (mut own, mut groups, mut formulas): (Vec<String>, usize, Vec<String>) = (Vec::new(), 0, Vec::new());
    let mut path: Vec<&[u8]> = Vec::new();
    let mut text = String::new();
    let mut whole = true;
    let mut is_chart = false;
    let mut note = |what: &'static str| if !more.contains(&what) { more.push(what); };
    while let Some(event) = reader.next() {
        let parent = |back: usize| path.len().checked_sub(back + 1).map_or(&b""[..], |at| path[at]);
        match event {
            Event::Start(tag) => {
                let name = local(tag.name);
                let value = said(&tag, "val");
                let on = value.is_none_or(is_true);
                // What another document or a picture has a part in is not written again.
                whole &= !tag.attributes().any(|(name, _)| name.contains(&b':') && matches!(local(name), b"id" | b"embed" | b"link"));
                text.clear();
                if matches!(name, b"extLst" | b"AlternateContent" | b"pivotFmts" | b"printSettings" | b"txPr") { skip(&mut reader, &tag); continue; }
                if parent(0) == b"plotArea" && name.ends_with(b"Chart") {
                    groups += 1;
                    if name.ends_with(b"3DChart") { note("three dimensions"); }
                    let its = match name {
                        b"barChart" | b"bar3DChart" => Kind::Columns,
                        b"lineChart" | b"line3DChart" => Kind::Lines,
                        b"areaChart" | b"area3DChart" => { note("areas: they are shown as lines"); Kind::Lines }
                        b"radarChart" => { note("a net: it is shown as lines"); Kind::Lines }
                        b"stockChart" => { note("prices: they are shown as lines"); Kind::Lines }
                        b"pieChart" | b"pie3DChart" => Kind::Pie,
                        b"doughnutChart" => { note("rings: the first is shown as a pie"); Kind::Pie }
                        b"ofPieChart" => { note("a second pie of its small parts"); Kind::Pie }
                        b"scatterChart" => Kind::Points,
                        _ => return Some(Err(OTHERS)),
                    };
                    match kind { None => kind = Some(its), Some(first) if first != its => note("series of other kinds beside the first"), _ => {} }
                }
                match name {
                    b"chart" => is_chart = true,
                    b"legend" => chart.legend = true,
                    b"plotVisOnly" => chart.hidden = !on,
                    b"barDir" => if value == Some("bar") && groups == 1 { chart.kind = Kind::Bars; },
                    b"grouping" => if groups == 1 { chart.stack = match value { Some("stacked") => Stack::Sum, Some("percentStacked") => Stack::Share, _ => Stack::Beside }; },
                    b"catAx" | b"valAx" | b"dateAx" | b"serAx" => axes.push(Axis::default()),
                    b"axId" => if parent(0).ends_with(b"Chart") { if groups == 1 { own.push(owned(&tag, "val")); } } else if let Some(axis) = axes.last_mut() { axis.id = owned(&tag, "val"); },
                    b"ser" => raw.push(Raw::default()),
                    b"dTable" => note("the table under it"),
                    b"trendline" | b"errBars" => { note("trend lines and error bars"); skip(&mut reader, &tag); continue; }
                    b"hiLowLines" | b"upDownBars" | b"dropLines" | b"serLines" => { if !path.contains(&&b"stockChart"[..]) { note("lines and bars between its series"); } skip(&mut reader, &tag); continue; }
                    b"showVal" | b"showCatName" | b"showSerName" | b"showPercent" | b"showBubbleSize" => if on { note("the values at its marks"); },
                    b"dPt" => { if !matches!(kind, Some(Kind::Pie)) { note("colours of single marks"); } skip(&mut reader, &tag); continue; }
                    b"p" => if path.contains(&&b"title"[..]) { if let Some(title) = title(&path, &mut chart, &mut axes) { if !title.is_empty() { title.push(' '); } } },
                    _ => {}
                }
                if let Some(axis) = axes.last_mut().filter(|_| path.iter().any(|part| part.ends_with(b"Ax"))) {
                    let number = value.and_then(|value| value.parse::<f64>().ok()).filter(|number| number.is_finite());
                    match name { b"min" => axis.bounds.from = number, b"max" => axis.bounds.to = number, b"majorUnit" => axis.bounds.step = number, b"orientation" => axis.reversed = value == Some("maxMin"), b"logBase" => axis.logarithmic = true, b"delete" => axis.deleted = on, _ => {} }
                }
                if let Some(last) = raw.last_mut() {
                    // Of a series, of its line, or of its marks.
                    let of = match (name, parent(0), parent(1), parent(2)) { (_, b"spPr", b"ser", _) => Some(0), (_, b"ln", b"spPr", b"ser") => Some(1), (_, b"spPr", b"marker", b"ser") => Some(2), _ => None };
                    match (name, of) {
                        (b"solidFill", Some(of)) => { last.inks[of] = ink(&mut reader, &tag, colours); continue; }
                        (b"noFill", Some(1)) => last.bare = true,
                        (b"order", _) if parent(0) == b"ser" => last.order = value.and_then(|value| value.parse().ok()).unwrap_or(0),
                        (b"numLit" | b"strLit", _) => last.literal |= matches!(parent(0), b"val" | b"yVal"),
                        _ => {}
                    }
                }
                if !tag.empty { path.push(name); }
            }
            Event::End(_) => {
                match (parent(0), parent(1)) {
                    (b"f", _) => {
                        let formula = core::mem::take(&mut text);
                        if let Some(last) = raw.last_mut().filter(|_| parent(3) == b"ser") {
                            match parent(2) { b"tx" => last.name = Some(formula.clone()), b"cat" | b"xVal" => last.places = Some(formula.clone()), b"val" | b"yVal" => last.values = Some(formula.clone()), _ => {} }
                        } else if path.contains(&&b"title"[..]) { note("a title taken from a cell: it is a text here"); }
                        formulas.push(formula);
                    }
                    (b"v", b"tx") if parent(2) == b"ser" => if let Some(last) = raw.last_mut() { last.text = Some(core::mem::take(&mut text)); },
                    (b"t", _) | (b"v", _) if path.contains(&&b"title"[..]) => { let said = core::mem::take(&mut text); if let Some(title) = title(&path, &mut chart, &mut axes) { *title += &said; } }
                    _ => {}
                }
                path.pop();
            }
            Event::Text(part) => if let (b"f" | b"v" | b"t", Ok(part)) = (parent(0), core::str::from_utf8(part)) { unescape(part, &mut text); },
            Event::Data(_) => {}
        }
    }
    if !is_chart { return None; }
    let Some(kind) = kind else { return Some(Err(OTHERS)) };
    if chart.kind != Kind::Bars { chart.kind = kind; }
    let points = kind == Kind::Points;
    if points || kind == Kind::Pie { chart.stack = Stack::Beside; }
    if raw.is_empty() || raw.len() > SERIES { return Some(Err("charts without cells of their own")); }

    // The first group's axes: of its places, and of its values.
    if axes.iter().any(|axis| !axis.deleted && !own.is_empty() && !own.contains(&axis.id)) { note("a second scale"); }
    let mut of = |at: usize| own.get(at).and_then(|id| axes.iter().position(|axis| axis.id == *id)).map(|at| axes.swap_remove(at)).unwrap_or_default();
    // Those of three dimensions have one more for the series.
    let (places, values) = (of(0), of(1));
    if values.logarithmic || points && places.logarithmic { note("a logarithmic scale"); }
    if values.reversed { note("a scale the other way round"); }
    if places.reversed && !matches!(chart.kind, Kind::Bars | Kind::Pie) { note("its places the other way round"); }
    if points && places.bounds != Bounds::default() { note("the ends of its scale across"); }
    chart.upwards = chart.kind == Kind::Bars && !places.reversed;
    chart.bounds = values.bounds;
    chart.titles = [places.title, values.title].map(|title| String::from(title.trim()));
    chart.title = String::from(chart.title.trim());

    // The cells. Those for x are shared if all series have the same.
    raw.sort_by_key(|series| series.order);
    let first = if points { raw[0].places.clone().filter(|_| raw.iter().all(|series| series.places == raw[0].places)) } else { raw.iter().find_map(|series| series.places.clone()) };
    let mut addresses = Vec::new();
    chart.names = first.as_ref().and_then(|cells| self::cells(cells, book));
    if chart.names.is_some() { addresses.extend(first.clone()); }
    if points && raw.iter().any(|series| !series.bare) { note("lines between its points"); }
    for series in &raw {
        let name = match (series.name.as_ref().and_then(|name| Some((name, cells(name, book)?))), &series.text) { (Some((name, area)), _) => { addresses.push(name.clone()); Named::Cells(area) } (None, Some(text)) if !text.is_empty() => Named::Text(text.as_str().into()), _ => Named::No };
        let across = series.places.as_ref().filter(|places| points && Some(*places) != first.as_ref()).and_then(|places| Some((places, cells(places, book)?))).map(|(places, area)| { addresses.push(places.clone()); area });
        let Some(formula) = &series.values else { return Some(Err(if series.literal { "charts with numbers of their own" } else { "charts without cells of their own" })) };
        let Some(values) = cells(formula, book) else { return Some(Err(if formula.contains("#REF!") { "charts whose cells are gone" } else if formula.contains('[') { "charts of cells in other files" } else { "charts of cells in several places" })) };
        addresses.push(formula.clone());
        let [fill, line, mark] = series.inks;
        let colour = match kind { Kind::Lines => line.or(fill), Kind::Points => mark.or(line.filter(|_| !series.bare)), _ => fill };
        chart.series.push(Series { name, values, across, colour });
    }
    // Without the numbers its cells had: every program takes them from the cells.
    let content = without_numbers(document);
    if whole && content.len() + beside.iter().map(|(_, bytes)| bytes.len()).sum::<usize>() <= KEPT {
        let every = formulas.iter().all(|formula| addresses.contains(formula));
        chart.kept = Some(Rc::new(Kept { office: true, every, parts: [("chart", content)].into_iter().chain(beside).collect(), addresses, more: more.into_iter().map(Into::into).collect() }));
        return Some(Ok((chart, Vec::new())));
    }
    more.push(if whole { TOO_LONG } else { "pictures and shapes in charts" });
    Some(Ok((chart, more)))
}

// Whose title is being read: the chart's, or that of the last axis.
fn title<'a>(path: &[&[u8]], chart: &'a mut Chart, axes: &'a mut [Axis]) -> Option<&'a mut String> { if path.iter().any(|part| part.ends_with(b"Ax")) { axes.last_mut().map(|axis| &mut axis.title) } else { Some(&mut chart.title) } }

// Where an element with this local name begins in `document[at..]`: the end of its name, and the name with its prefix.
fn opens<'a>(document: &'a [u8], at: usize, names: &[&[u8]]) -> Option<&'a [u8]> {
    if document[at] != b'<' { return None; }
    let end = document[at + 1..].iter().position(|b| matches!(b, b' ' | b'>' | b'/' | b'\t' | b'\r' | b'\n'))? + at + 1;
    let name = &document[at + 1..end];
    names.contains(&local(name)).then_some(name)
}
// The end of the element `name` whose start is at `at`.
fn closes(document: &[u8], at: usize, name: &[u8]) -> Option<usize> {
    let mut from = at + 1 + name.len();
    if document[..from + document[from..].iter().position(|&b| b == b'>')?].ends_with(b"/") { return None; }
    loop {
        from += document[from..].windows(2).position(|two| two == b"</")? + 2;
        if document[from..].starts_with(name) && !document.get(from + name.len()).is_some_and(|b| b.is_ascii_alphanumeric()) { return Some(from + document[from..].iter().position(|&b| b == b'>')? + 1); }
    }
}
// The document without what its cells had; a title taken from a cell keeps its text, which some programs show from there.
fn without_numbers(document: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(document.len());
    let (mut at, mut titled) = (0, 0);
    while at < document.len() {
        if opens(document, at, &[b"title"]).is_some() { titled += 1; } else if document[at..].starts_with(b"</") && local(document[at + 2..].split(|b| *b == b'>').next().unwrap_or(b"")) == b"title" { titled -= 1; }
        if let Some(end) = (titled <= 0).then(|| opens(document, at, &[b"numCache", b"strCache", b"multiLvlStrCache"])).flatten().and_then(|name| closes(document, at, name)) { at = end; continue; }
        out.push(document[at]);
        at += 1;
    }
    out
}

// --- Writing ---

// The document with each formula given to `f`: what it gives stands there instead.
fn each_formula(document: &[u8], f: &mut dyn FnMut(String) -> Option<String>) -> Vec<u8> {
    let mut out = Vec::with_capacity(document.len());
    let mut at = 0;
    while at < document.len() {
        let found = opens(document, at, &[b"f"]).and_then(|_| { let from = at + document[at..].iter().position(|&b| b == b'>')? + 1; let to = from + document[from..].iter().position(|&b| b == b'<')?; Some((from, to)) });
        let Some((from, to)) = found.filter(|(from, _)| document[from - 2] != b'/') else { out.push(document[at]); at += 1; continue };
        out.extend_from_slice(&document[at..from]);
        let mut formula = String::new();
        unescape(core::str::from_utf8(&document[from..to]).unwrap_or(""), &mut formula);
        match f(formula) { Some(new) => out.extend_from_slice(escape(&new).as_bytes()), None => out.extend_from_slice(&document[from..to]) }
        at = to;
    }
    out
}

/// The parts of the chart, each with what it is, its own document first; None if its cells are not all there any more.
pub(crate) fn write(chart: &Chart, book: &Book, titles: &dyn Names) -> Option<Vec<(&'static str, Vec<u8>)>> {
    if chart.is_lost(book) { return None; }
    let own = || Some(Vec::from([("chart", own(chart, book, titles)?.into_bytes())]));
    let Some(kept) = chart.kept.as_ref().filter(|kept| kept.office) else { return own() };
    let Some(new) = changed(chart, &kept.addresses, &|area| address(titles, area), &|old| cells(old, book)) else { return Some(kept.parts.clone()) };
    // Another part of it asks for cells that may have gone elsewhere too.
    if !kept.every { return own(); }
    Some(kept.parts.iter().map(|(name, bytes)| (*name, if *name == "chart" { each_formula(bytes, &mut |old| kept.addresses.iter().position(|other| *other == old).and_then(|at| new.get(at).cloned())) } else { bytes.clone() })).collect())
}

fn titled(out: &mut String, text: &str, size: u32, bold: bool, up: bool) {
    if text.is_empty() { return; }
    let look = format!(" sz=\"{}\" b=\"{}\"", size, bold as u8);
    let _ = write!(out, "<c:title><c:tx><c:rich><a:bodyPr{}/><a:lstStyle/><a:p><a:pPr><a:defRPr{look}/></a:pPr><a:r><a:rPr lang=\"en-US\"{look}/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>", if up { " rot=\"-5400000\" vert=\"horz\"" } else { "" }, escape(text));
}

// A chart's document as we make it. The order of its elements is the schema's: Excel takes no other.
fn own(chart: &Chart, book: &Book, titles: &dyn Names) -> Option<String> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:roundedCorners val=\"0\"/><c:chart>");
    let (bars, points, pie) = (matches!(chart.kind, Kind::Columns | Kind::Bars), chart.kind == Kind::Points, chart.kind == Kind::Pie);
    let fill = |colour: u32| format!("<a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", colour);
    let line = |colour: u32, wide: u32| format!("<a:ln w=\"{}\" cap=\"rnd\">{}<a:round/></a:ln>", wide, fill(colour));
    const NONE: &str = "<a:ln><a:noFill/></a:ln>";
    titled(&mut out, &chart.title, 1300, true, false);
    let _ = write!(out, "<c:autoTitleDeleted val=\"{}\"/><c:plotArea><c:layout/>", chart.title.is_empty() as u8);
    let grouping = |beside: &str| format!("<c:grouping val=\"{}\"/>", match chart.stack { Stack::Beside => beside, Stack::Sum => "stacked", Stack::Share => "percentStacked" });
    let element = match chart.kind { Kind::Columns | Kind::Bars => "barChart", Kind::Lines => "lineChart", Kind::Pie => "pieChart", Kind::Points => "scatterChart" };
    let _ = write!(out, "<c:{}>", element);
    match chart.kind {
        Kind::Columns | Kind::Bars => { let _ = write!(out, "<c:barDir val=\"{}\"/>{}<c:varyColors val=\"0\"/>", if chart.kind == Kind::Bars { "bar" } else { "col" }, grouping("clustered")); }
        Kind::Lines => { let _ = write!(out, "{}<c:varyColors val=\"0\"/>", grouping("standard")); }
        Kind::Pie => out += "<c:varyColors val=\"1\"/>",
        Kind::Points => out += "<c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>",
    }
    let data = Data::of(chart, book);
    let numbers = |cells: &str| format!("<c:numRef><c:f>{}</c:f></c:numRef>", escape(cells));
    let is_number = |area: Area| (area.rows.0..=area.rows.1.min(area.rows.0 + 50)).flat_map(|row| (area.columns.0..=area.columns.1.min(area.columns.0 + 50)).map(move |column| At { sheet: area.sheet, column, row })).map(|at| book.value(at)).find(|value| **value != Value::Empty).is_some_and(|value| matches!(value, Value::Number(_)));
    for (index, series) in chart.series.iter().enumerate() {
        let ink = series.colour.unwrap_or_else(|| colour(index));
        let _ = write!(out, "<c:ser><c:idx val=\"{0}\"/><c:order val=\"{0}\"/>", index);
        match &series.name { Named::Cells(area) => { let _ = write!(out, "<c:tx><c:strRef><c:f>{}</c:f></c:strRef></c:tx>", escape(&address(titles, *area)?)); } Named::Text(text) => { let _ = write!(out, "<c:tx><c:v>{}</c:v></c:tx>", escape(text)); } Named::No => {} }
        let mark = |out: &mut String| { let _ = write!(out, "<c:marker><c:symbol val=\"circle\"/><c:size val=\"7\"/><c:spPr>{}<a:ln w=\"9525\">{}</a:ln></c:spPr></c:marker>", fill(ink), fill(0xFF_FF_FF)); };
        match chart.kind {
            Kind::Columns | Kind::Bars => { let _ = write!(out, "<c:spPr>{}{}</c:spPr><c:invertIfNegative val=\"0\"/>", fill(ink), NONE); }
            Kind::Lines => { let _ = write!(out, "<c:spPr>{}</c:spPr><c:marker><c:symbol val=\"none\"/></c:marker>", line(ink, 22_225)); }
            Kind::Points => { let _ = write!(out, "<c:spPr>{}</c:spPr>", NONE); mark(&mut out); }
            Kind::Pie => for part in 0..data.places().min(1000) { let _ = write!(out, "<c:dPt><c:idx val=\"{}\"/><c:bubble3D val=\"0\"/><c:spPr>{}<a:ln w=\"19050\">{}</a:ln></c:spPr></c:dPt>", part, fill(colour(part)), fill(0xFF_FF_FF)); },
        }
        let values = address(titles, series.values)?;
        if points {
            if let Some(across) = series.across.or(chart.names) { let _ = write!(out, "<c:xVal>{}</c:xVal>", numbers(&address(titles, across)?)); }
            let _ = write!(out, "<c:yVal>{}</c:yVal><c:smooth val=\"0\"/>", numbers(&values));
        } else {
            if let Some(names) = chart.names {
                let cells = address(titles, names)?;
                let _ = write!(out, "<c:cat>{}</c:cat>", if names.width() > 1 && names.height() > 1 { format!("<c:multiLvlStrRef><c:f>{}</c:f></c:multiLvlStrRef>", escape(&cells)) } else if is_number(names) { numbers(&cells) } else { format!("<c:strRef><c:f>{}</c:f></c:strRef>", escape(&cells)) });
            }
            let _ = write!(out, "<c:val>{}</c:val>", numbers(&values));
            if chart.kind == Kind::Lines { out += "<c:smooth val=\"0\"/>"; }
        }
        out += "</c:ser>";
    }
    match chart.kind {
        Kind::Columns | Kind::Bars => { let _ = write!(out, "<c:gapWidth val=\"60\"/><c:overlap val=\"{}\"/>", if chart.stack == Stack::Beside { 0 } else { 100 }); }
        Kind::Lines => out += "<c:marker val=\"1\"/>",
        Kind::Pie => out += "<c:firstSliceAng val=\"0\"/>",
        Kind::Points => {}
    }
    if !pie { out += "<c:axId val=\"1001\"/><c:axId val=\"1002\"/>"; }
    let _ = write!(out, "</c:{}>", element);
    if !pie {
        let grid = format!("<c:majorGridlines><c:spPr><a:ln w=\"9525\">{}</a:ln></c:spPr></c:majorGridlines>", fill(0xE4_E4_E4));
        let bare = |bounds: Bounds| format!("{}{}", bounds.to.map_or(String::new(), |to| format!("<c:max val=\"{}\"/>", to)), bounds.from.map_or(String::new(), |from| format!("<c:min val=\"{}\"/>", from)));
        // Of bars that go down the first is at the top, and the numbers are under them all the same.
        let lying = chart.kind == Kind::Bars;
        let down = lying && !chart.upwards;
        let _ = write!(out, "<c:{}><c:axId val=\"1001\"/><c:scaling><c:orientation val=\"{}\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{}\"/>{}", if points { "valAx" } else { "catAx" }, if down { "maxMin" } else { "minMax" }, if lying { "l" } else { "b" }, if points { &grid } else { "" });
        titled(&mut out, &chart.titles[0], 900, false, lying);
        let axis = format!("<c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"low\"/><c:spPr><a:ln w=\"9525\">{}</a:ln></c:spPr>", fill(0x9A_9A_9A));
        let _ = write!(out, "<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>{}<c:crossAx val=\"1002\"/><c:crosses val=\"autoZero\"/>", axis);
        if points { out += "<c:crossBetween val=\"midCat\"/></c:valAx>"; } else { out += "<c:auto val=\"0\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>"; }
        let _ = write!(out, "<c:valAx><c:axId val=\"1002\"/><c:scaling><c:orientation val=\"minMax\"/>{}</c:scaling><c:delete val=\"0\"/><c:axPos val=\"{}\"/>{}", bare(chart.bounds), if lying { "b" } else { "l" }, grid);
        titled(&mut out, &chart.titles[1], 900, false, !lying);
        let _ = write!(out, "<c:numFmt formatCode=\"{}\"/>{}<c:crossAx val=\"1001\"/><c:crosses val=\"{}\"/><c:crossBetween val=\"{}\"/>{}</c:valAx>", if chart.stack == Stack::Share { "0%\" sourceLinked=\"0" } else { "General\" sourceLinked=\"1" }, axis, if down { "max" } else { "autoZero" }, if bars { "between" } else { "midCat" }, chart.bounds.step.filter(|step| *step > 0.0).map_or(String::new(), |step| format!("<c:majorUnit val=\"{}\"/>", step)));
    }
    let _ = write!(out, "<c:spPr><a:noFill/>{}</c:spPr></c:plotArea>", NONE);
    if chart.has_legend() { let _ = write!(out, "<c:legend><c:legendPos val=\"{}\"/><c:overlay val=\"0\"/></c:legend>", if pie { "r" } else { "t" }); }
    let _ = write!(out, "<c:plotVisOnly val=\"{}\"/><c:dispBlanksAs val=\"gap\"/></c:chart><c:spPr>{}{}</c:spPr></c:chartSpace>", !chart.hidden as u8, fill(0xFF_FF_FF), NONE);
    Some(out)
}

/// A sheet's drawing: where its charts are, each with its number in the drawing.
pub(crate) fn drawing<'a>(charts: impl Iterator<Item = &'a Chart>, look: &Look) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">");
    let long = |inches: f64, least: f64| maths::round(inches.clamp(least, 100.0) * EMU) as u64;
    for (number, chart) in (1..).zip(charts) {
        let Place { cell, offset, size } = chart.place;
        let element = if cell.is_some() { "oneCellAnchor" } else { "absoluteAnchor" };
        let _ = write!(out, "<xdr:{}>", element);
        let _ = match cell {
            Some(cell) => { let ((column, row), offset) = within(cell, offset, look); write!(out, "<xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from>", column, long(offset.0, 0.0), row, long(offset.1, 0.0)) }
            None => write!(out, "<xdr:pos x=\"{}\" y=\"{}\"/>", long(offset.0, 0.0), long(offset.1, 0.0)),
        };
        let name = if chart.name.is_empty() { format!("Chart {}", number) } else { chart.name.clone() };
        let _ = write!(out, "<xdr:ext cx=\"{}\" cy=\"{}\"/><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{}\" name=\"{}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart r:id=\"rId{}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:{}>", long(size.0, 0.1), long(size.1, 0.1), number + 1, escape(&name), number, element);
    }
    out + "</xdr:wsDr>"
}
