//! Charts in an OpenDocument file (ODF 1.3 part 3, 11; 259-APP-0300): each is a document of its own beside the sheets', and a
//! frame over a sheet names it.
//!
//! What of a chart is not shown is told, and its document is kept: it is written again with its cells' new addresses until
//! the chart is changed here.
use crate::book::Book;
use crate::chart::{colour, Bounds, Chart, Data, Kept, Kind, Named, Place, Series, Stack, SERIES};
use crate::formula::{column_name, file_prefix, read_address, Area, Names};
use crate::number_styles::escape;
use crate::package::{owned, said};
use crate::xml::{local, unescape, Event, Reader, Tag};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

pub const KIND: &str = "application/vnd.oasis.opendocument.chart";
/// The longest document that is kept.
const KEPT: usize = 256 << 10;

/// A chart, and what of it is neither shown nor kept.
pub(crate) type Seen = (Chart, Vec<&'static str>);
pub(crate) const TOO_LONG: &str = "looks of charts too long to be kept";

/// A frame over a sheet with an object in it.
pub(crate) struct Framed { pub sheet: u32, /** The object's directory in the file. */ pub object: String, pub name: String, pub place: Place }

/// What a style says that a chart here has.
#[derive(Clone, Default)]
struct Says { vertical: bool, stacked: bool, shares: bool, /** Hidden cells are left out; without a word on it they are not. */ seen: bool, reversed: bool, deep: bool, logarithmic: bool, labelled: bool, bounds: Bounds, fill: Option<u32>, stroke: Option<u32> }
impl Says {
    fn add(&mut self, tag: &Tag) {
        let is = |name: &str| said(tag, name) == Some("true");
        let number = |name: &str| said(tag, name).and_then(|value| value.trim().parse::<f64>().ok());
        let ink = |name: &str| said(tag, name).and_then(|value| u32::from_str_radix(value.strip_prefix('#').filter(|value| value.len() == 6)?, 16).ok());
        match local(tag.name) {
            b"chart-properties" => {
                (self.vertical, self.stacked, self.shares, self.seen) = (is("vertical"), is("stacked"), is("percentage"), said(tag, "include-hidden-cells") == Some("false"));
                (self.reversed, self.deep, self.logarithmic) = (is("reverse-direction"), is("three-dimensional"), is("logarithmic"));
                self.labelled = is("data-label-text") || said(tag, "data-label-number").is_some_and(|what| what != "none");
                self.bounds = Bounds { from: number("minimum"), to: number("maximum"), step: number("interval-major") };
            }
            b"graphic-properties" => (self.fill, self.stroke) = (ink("fill-color").filter(|_| said(tag, "fill") != Some("none")), ink("stroke-color").filter(|_| said(tag, "stroke") != Some("none"))),
            _ => {}
        }
    }
}

/// A series' own name stands in quotes, as a text in a formula.
fn unquoted(text: &str) -> String { text.strip_prefix('"').and_then(|text| text.strip_suffix('"')).map_or_else(|| String::from(text), |text| text.replace("\"\"", "\"")) }

/// The chart in the document of an object; None: it is no chart. What it is where the book can have none of the kind.
pub(crate) fn read(document: &[u8], styles: Option<Vec<u8>>, framed: &Framed, book: &Book) -> Option<Result<Seen, &'static str>> {
    let mut reader = Reader::new(document);
    let (mut looks, mut now) = (BTreeMap::<String, Says>::new(), None::<(String, Says)>);
    let mut chart = Chart { name: framed.name.clone(), legend: false, place: framed.place, ..Chart::default() };
    let (mut class, mut more, mut addresses, mut table) = (None::<String>, Vec::<&'static str>::new(), Vec::new(), None::<(usize, usize)>);
    // Whose title a text is, and which axis it is in.
    let (mut within, mut axis): (Option<usize>, Option<usize>) = (None, None);
    let mut titles = [const { String::new() }; 4];
    let mut raw: Vec<(String, Option<String>, Vec<String>, String, bool)> = Vec::new();
    let mut categories = None;
    let mut note = |what: &'static str| if !more.contains(&what) { more.push(what); };
    let class_of = |tag: &Tag| said(tag, "class").map(|class| String::from(class.rsplit(':').next().unwrap_or(class)));
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => {
                let name = local(tag.name);
                let look = || looks.get(said(&tag, "style-name").unwrap_or("")).cloned().unwrap_or_default();
                match name {
                    b"style" => { now = Some((owned(&tag, "name"), Says::default())); if tag.empty { now = None; } }
                    b"chart-properties" | b"graphic-properties" => if let Some((_, says)) = &mut now { says.add(&tag); },
                    b"chart" if tag.name.starts_with(b"chart:") => class = class_of(&tag),
                    b"title" if !tag.empty => within = Some(axis.map_or(0, |axis| axis + 1)),
                    b"subtitle" | b"footer" if !tag.empty => { note("the line under its title"); within = Some(3); }
                    b"p" => if let Some(which) = within { if !titles[which].is_empty() { titles[which].push(' '); } },
                    b"legend" => chart.legend = true,
                    b"plot-area" => { let says = look(); chart.stack = if says.shares { Stack::Share } else if says.stacked { Stack::Sum } else { Stack::Beside }; chart.hidden = !says.seen; if says.vertical { chart.kind = Kind::Bars; } if says.deep { note("three dimensions"); } if says.labelled { note("the values at its marks"); } }
                    b"axis" => {
                        let second = said(&tag, "name").is_some_and(|name| name.starts_with("secondary"));
                        let which = match said(&tag, "dimension") { Some("x") => 0, Some("y") => 1, _ => 2 };
                        if second { note("a second scale"); }
                        axis = (!tag.empty && !second).then_some(which);
                        let says = look();
                        if says.logarithmic { note("a logarithmic scale"); }
                        let (round, points) = (matches!(class.as_deref(), Some("circle" | "ring" | "radar" | "filled-radar")), class.as_deref() == Some("scatter"));
                        match which {
                            0 => { chart.upwards = !says.reversed; if says.reversed && !round && chart.kind != Kind::Bars { note("its places the other way round"); } if points && says.bounds != Bounds::default() { note("the ends of its scale across"); } }
                            1 if !second => { chart.bounds = says.bounds; if says.reversed && !round { note("a scale the other way round"); } }
                            _ => {}
                        }
                    }
                    b"categories" => categories = tag.attribute("cell-range-address").map(|_| owned(&tag, "cell-range-address")),
                    b"series" => {
                        let says = look();
                        if says.labelled { note("the values at its marks"); }
                        let round = |class: &str| matches!(class, "circle" | "ring");
                        if class_of(&tag).is_some_and(|own| class.as_ref().is_some_and(|class| *class != own && !(round(class) && round(&own)))) { note("series of other kinds beside the first"); }
                        let bar = matches!(class.as_deref(), Some("bar" | "circle" | "ring" | "area"));
                        let ink = if bar { says.fill } else { says.stroke.or(says.fill) };
                        raw.push((owned(&tag, "values-cell-range-address"), tag.attribute("label-cell-address").map(|_| owned(&tag, "label-cell-address")), Vec::new(), owned(&tag, "label-string"), false));
                        chart.series.push(Series { name: Named::No, values: Area { sheet: 0, columns: (0, 0), rows: (0, 0) }, across: None, colour: ink });
                    }
                    b"domain" => if let Some(last) = raw.last_mut() { last.2.push(owned(&tag, "cell-range-address")); },
                    b"regression-curve" | b"error-indicator" | b"mean-value" => note("trend lines and error bars"),
                    b"data-label" => note("the values at its marks"),
                    // What the cells were when the file was written.
                    b"table" if !tag.empty => { table = table.or(Some((start_of(document, tag.name)?, 0))); skip(&mut reader, tag.name); table = table.map(|(from, _)| (from, end_of(document, tag.name).unwrap_or(from))); }
                    _ => {}
                }
            }
            Event::End(name) => match local(name) { b"style" => if let Some((name, says)) = now.take() { looks.insert(name, says); }, b"title" | b"subtitle" | b"footer" => within = None, b"axis" => axis = None, _ => {} },
            Event::Text(text) => if let (Some(which), Ok(text)) = (within, core::str::from_utf8(text)) { unescape(text, &mut titles[which]); },
            Event::Data(_) => {}
        }
    }
    let class = class?;
    match class.as_str() {
        "bar" => {}
        "line" => chart.kind = Kind::Lines,
        "area" => { chart.kind = Kind::Lines; note("areas: they are shown as lines"); }
        "radar" | "filled-radar" => { chart.kind = Kind::Lines; note("a net: it is shown as lines"); }
        "stock" => { chart.kind = Kind::Lines; note("prices: they are shown as lines"); }
        "circle" => chart.kind = Kind::Pie,
        "ring" => { chart.kind = Kind::Pie; note("rings: the first is shown as a pie"); }
        "scatter" => chart.kind = Kind::Points,
        _ => return Some(Err("charts of kinds calc has not")),
    }
    if chart.kind != Kind::Bars { chart.upwards = false; }
    let titles = titles.map(|title| String::from(title.trim()));
    let [title, across, up, _] = titles;
    (chart.title, chart.titles) = (title, [across, up]);
    if chart.series.is_empty() || chart.series.len() > SERIES { return Some(Err("charts without cells of their own")); }
    // The cells: of points the first series says which x they share.
    let own = |address: &str| if address.starts_with("local-table") || address.is_empty() { "charts with numbers of their own" } else { "charts of cells in several places" };
    let points = chart.kind == Kind::Points;
    let shared = if points { raw.iter().find_map(|series| series.2.first().cloned()) } else { categories };
    chart.names = shared.as_ref().and_then(|address| read_address(address, book));
    if chart.names.is_some() { addresses.extend(shared.clone()); }
    for (series, (values, label, domains, text, _)) in chart.series.iter_mut().zip(&raw) {
        match label.as_ref().and_then(|label| Some((label, read_address(label, book)?))) { Some((label, area)) => { series.name = Named::Cells(area); addresses.push(label.clone()); } None if !text.is_empty() => series.name = Named::Text(unquoted(text).into()), None => {} }
        if let Some((domain, area)) = domains.first().filter(|domain| points && Some(*domain) != shared.as_ref()).and_then(|domain| Some((domain, read_address(domain, book)?))) { series.across = Some(area); addresses.push(domain.clone()); }
        match read_address(values, book) { Some(area) => series.values = area, None => return Some(Err(own(values))) }
        addresses.push(values.clone());
    }
    let mut content = document.to_vec();
    if let Some((from, to)) = table { content.drain(from..to); }
    let styles = styles.unwrap_or_default();
    // Kept only if all its addresses are found again.
    let mut left: Vec<&String> = addresses.iter().collect();
    each_address(&content, &mut |address, _| { left.retain(|other| **other != address); None });
    if left.is_empty() && content.len() + styles.len() <= KEPT {
        chart.kept = Some(Rc::new(Kept { office: false, every: true, parts: [("content.xml", content), ("styles.xml", styles)].into_iter().filter(|(_, bytes)| !bytes.is_empty()).collect(), addresses, more: more.into_iter().map(Into::into).collect() }));
        return Some(Ok((chart, Vec::new())));
    }
    more.push(TOO_LONG);
    Some(Ok((chart, more)))
}

fn skip(reader: &mut Reader, name: &[u8]) {
    let mut depth = 1;
    while let Some(event) = reader.next() {
        match event { Event::Start(tag) if tag.name == name && !tag.empty => depth += 1, Event::End(other) if other == name => { depth -= 1; if depth == 0 { return; } } _ => {} }
    }
}
// Where the first element of a name begins, and where the last of them ends.
fn start_of(document: &[u8], name: &[u8]) -> Option<usize> { (0..document.len()).find(|&at| document[at] == b'<' && document[at + 1..].starts_with(name) && !document.get(at + 1 + name.len()).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-')) }
fn end_of(document: &[u8], name: &[u8]) -> Option<usize> { let at = (0..document.len()).rev().find(|&at| document[at..].starts_with(b"</") && document[at + 2..].starts_with(name) && !document.get(at + 2 + name.len()).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-'))?; Some(at + document[at..].iter().position(|&b| b == b'>')? + 1) }

// The document with each address of cells given to `f`, whether it is the whole chart's: what it gives stands there instead,
// None: it stays.
fn each_address(document: &[u8], f: &mut dyn FnMut(String, bool) -> Option<String>) -> Vec<u8> {
    const NAMES: [&[u8]; 3] = [b":values-cell-range-address=\"", b":label-cell-address=\"", b":cell-range-address=\""];
    let mut out = Vec::with_capacity(document.len());
    let (mut at, mut element) = (0, 0);
    while at < document.len() {
        if document[at] == b'<' { element = at; }
        let Some(name) = NAMES.into_iter().find(|name| document[at..].starts_with(name)) else { out.push(document[at]); at += 1; continue };
        out.extend_from_slice(name);
        at += name.len();
        let end = document[at..].iter().position(|&b| b == b'"').map_or(document.len(), |end| at + end);
        let mut address = String::new();
        unescape(core::str::from_utf8(&document[at..end]).unwrap_or(""), &mut address);
        match f(address, document[element..].starts_with(b"<chart:plot-area")) { Some(new) => out.extend_from_slice(escape(&new).as_bytes()), None => out.extend_from_slice(&document[at..end]) }
        at = end;
    }
    out
}

/// `Sales.B2:Sales.B6`, as LibreOffice writes it; an empty text if the sheet is gone.
fn address(area: Area, book: &Book) -> Option<String> {
    let name = file_prefix(book.sheet_name(area.sheet)?);
    let corner = |column: u32, row: u32| format!("{}.{}{}", &name[1..], column_name(column), row + 1);
    let first = corner(area.columns.0, area.rows.0);
    Some(if area.single().is_some() { first } else { format!("{}:{}", first, corner(area.columns.1, area.rows.1)) })
}

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:chart=\"urn:oasis:names:tc:opendocument:xmlns:chart:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" office:version=\"1.3\">";

/// The addresses of the chart's cells now, in the order of the `old` ones; None: they are the same.
pub(crate) fn changed(chart: &Chart, old: &[String], written: &dyn Fn(Area) -> Option<String>, read: &dyn Fn(&str) -> Option<Area>) -> Option<Vec<String>> {
    let all = old.iter().zip(chart.cells()).all(|(old, area)| read(old) == Some(area));
    if all { None } else { Some(chart.cells().filter_map(written).collect()) }
}

/// The parts of the chart's object, each with its name; None if none of its cells is there any more.
pub(crate) fn write(chart: &Chart, book: &Book) -> Option<Vec<(&'static str, Vec<u8>)>> {
    if chart.is_lost(book) { return None; }
    let Some(kept) = chart.kept.as_ref().filter(|kept| !kept.office) else { return Some(Vec::from([("content.xml", own(chart, book)?.into_bytes())])) };
    let Some(new) = changed(chart, &kept.addresses, &|area| address(area, book), &|old| read_address(old, book)) else { return Some(kept.parts.clone()) };
    let whole = chart.cells().reduce(|a, b| if a.sheet == b.sheet { Area { sheet: a.sheet, columns: (a.columns.0.min(b.columns.0), a.columns.1.max(b.columns.1)), rows: (a.rows.0.min(b.rows.0), a.rows.1.max(b.rows.1)) } } else { a }).and_then(|area| address(area, book)).unwrap_or_default();
    Some(kept.parts.iter().map(|(name, bytes)| (*name, if *name == "content.xml" { each_address(bytes, &mut |old, is_whole| if is_whole { Some(whole.clone()) } else { kept.addresses.iter().position(|other| *other == old).and_then(|at| new.get(at).cloned()) }) } else { bytes.clone() })).collect())
}

// A chart's document as we make it.
fn own(chart: &Chart, book: &Book) -> Option<String> {
    let mut out = String::from(HEAD);
    let (bars, points) = (matches!(chart.kind, Kind::Columns | Kind::Bars), chart.kind == Kind::Points);
    let class = match chart.kind { Kind::Columns | Kind::Bars => "bar", Kind::Lines => "line", Kind::Pie => "circle", Kind::Points => "scatter" };
    let yes = |name: &str, on: bool| if on { format!(" chart:{}=\"true\"", name) } else { String::new() };
    let bound = |name: &str, value: Option<f64>| value.map_or(String::new(), |value| format!(" chart:{}=\"{}\"", name, value));
    let style = |out: &mut String, name: &str, properties: &str| { let _ = write!(out, "<style:style style:name=\"{}\" style:family=\"chart\">{}</style:style>", name, properties); };
    out += "<office:automatic-styles>";
    style(&mut out, "chart", "<style:graphic-properties draw:stroke=\"none\" draw:fill=\"solid\" draw:fill-color=\"#ffffff\"/>");
    style(&mut out, "title", "<style:text-properties fo:font-size=\"13pt\" fo:font-weight=\"bold\"/>");
    style(&mut out, "across", "<style:text-properties fo:font-size=\"9pt\"/>");
    style(&mut out, "up", "<style:chart-properties style:rotation-angle=\"90\"/><style:text-properties fo:font-size=\"9pt\"/>");
    style(&mut out, "plot", &format!("<style:chart-properties{}{}{} chart:include-hidden-cells=\"{}\" chart:auto-position=\"true\" chart:auto-size=\"true\" chart:treat-empty-cells=\"leave-gap\"{}/>", yes("vertical", chart.kind == Kind::Bars), yes("stacked", chart.stack == Stack::Sum), yes("percentage", chart.stack == Stack::Share), chart.hidden, if points { " chart:symbol-type=\"automatic\"" } else { "" }));
    let axis = |more: String| format!("<style:chart-properties chart:display-label=\"true\" chart:logarithmic=\"false\" chart:link-data-style-to-source=\"true\"{}/><style:graphic-properties svg:stroke-color=\"#9a9a9a\"/><style:text-properties fo:font-size=\"10pt\"/>", more);
    // Of bars that go down the first is at the top, and the numbers are under them all the same.
    let down = chart.kind == Kind::Bars && !chart.upwards;
    style(&mut out, "x", &axis(yes("reverse-direction", down || chart.kind == Kind::Pie)));
    style(&mut out, "y", &axis(format!("{}{}{}{}", bound("minimum", chart.bounds.from), bound("maximum", chart.bounds.to), bound("interval-major", chart.bounds.step), if down { " chart:axis-position=\"end\"" } else { "" })));
    style(&mut out, "bare", "<style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"/>");
    style(&mut out, "grid", "<style:graphic-properties svg:stroke-color=\"#e4e4e4\"/>");
    let data = Data::of(chart, book);
    let hex = |colour: u32| format!("#{:06x}", colour);
    for (index, series) in chart.series.iter().enumerate() {
        let ink = hex(series.colour.unwrap_or_else(|| colour(index)));
        style(&mut out, &format!("s{}", index), &if bars || chart.kind == Kind::Pie { format!("<style:chart-properties chart:link-data-style-to-source=\"true\"/><style:graphic-properties draw:stroke=\"none\" draw:fill=\"solid\" draw:fill-color=\"{}\"/>", ink) }
            else if points { format!("<style:chart-properties chart:symbol-type=\"named-symbol\" chart:symbol-name=\"circle\" chart:symbol-width=\"0.2cm\" chart:symbol-height=\"0.2cm\" chart:link-data-style-to-source=\"true\"/><style:graphic-properties draw:stroke=\"none\" svg:stroke-color=\"{0}\" draw:fill-color=\"{0}\"/>", ink) }
            else { format!("<style:chart-properties chart:symbol-type=\"none\" chart:link-data-style-to-source=\"true\"/><style:graphic-properties svg:stroke-width=\"0.06cm\" svg:stroke-color=\"{0}\" draw:fill-color=\"{0}\"/>", ink) });
    }
    let parts = if chart.kind == Kind::Pie { data.places().min(1000) } else { 0 };
    for part in 0..parts { style(&mut out, &format!("p{}", part), &format!("<style:graphic-properties draw:stroke=\"solid\" svg:stroke-width=\"0.05cm\" svg:stroke-color=\"#ffffff\" draw:fill=\"solid\" draw:fill-color=\"{}\"/>", hex(colour(part)))); }
    let _ = write!(out, "</office:automatic-styles><office:body><office:chart><chart:chart svg:width=\"{:.4}in\" svg:height=\"{:.4}in\" xlink:href=\"..\" xlink:type=\"simple\" chart:class=\"chart:{}\" chart:style-name=\"chart\">", chart.place.size.0, chart.place.size.1, class);
    let title = |out: &mut String, text: &str, style: &str| if !text.is_empty() { let _ = write!(out, "<chart:title chart:style-name=\"{}\"><text:p>{}</text:p></chart:title>", style, escape(text)); };
    title(&mut out, &chart.title, "title");
    if chart.has_legend() { let _ = write!(out, "<chart:legend chart:legend-position=\"{}\" chart:style-name=\"bare\"/>", if chart.kind == Kind::Pie { "end" } else { "top" }); }
    let labels = match (chart.names.is_some(), chart.series.iter().any(|series| matches!(series.name, Named::Cells(_)))) { (true, true) => "both", (true, false) => "column", (false, true) => "row", (false, false) => "none" };
    let _ = write!(out, "<chart:plot-area chart:style-name=\"plot\" chart:data-source-has-labels=\"{}\"><chart:axis chart:dimension=\"x\" chart:name=\"primary-x\" chart:style-name=\"x\">", labels);
    title(&mut out, &chart.titles[0], "across");
    if let Some(names) = chart.names.filter(|_| !points) { let _ = write!(out, "<chart:categories table:cell-range-address=\"{}\"/>", escape(&address(names, book)?)); }
    if points { out += "<chart:grid chart:style-name=\"grid\" chart:class=\"major\"/>"; }
    out += "</chart:axis><chart:axis chart:dimension=\"y\" chart:name=\"primary-y\" chart:style-name=\"y\">";
    title(&mut out, &chart.titles[1], "up");
    out += "<chart:grid chart:style-name=\"grid\" chart:class=\"major\"/></chart:axis>";
    for (index, series) in chart.series.iter().enumerate() {
        let _ = write!(out, "<chart:series chart:style-name=\"s{}\" chart:values-cell-range-address=\"{}\"", index, escape(&address(series.values, book)?));
        match &series.name { Named::Cells(area) => { let _ = write!(out, " chart:label-cell-address=\"{}\"", escape(&address(*area, book)?)); } Named::Text(text) => { let _ = write!(out, " loext:label-string=\"{}\"", escape(&format!("\"{}\"", text.replace('"', "\"\"")))); } Named::No => {} }
        let _ = write!(out, " chart:class=\"chart:{}\">", class);
        // Those after the first have its x if they say none.
        if let Some(x) = series.across.or(chart.names.filter(|_| points && (index == 0 || chart.series[0].across.is_some()))) { let _ = write!(out, "<chart:domain table:cell-range-address=\"{}\"/>", escape(&address(x, book)?)); }
        if parts > 0 { for part in 0..parts { let _ = write!(out, "<chart:data-point chart:style-name=\"p{}\"/>", part); } } else { let _ = write!(out, "<chart:data-point chart:repeated=\"{}\"/>", data.places().max(1)); }
        out += "</chart:series>";
    }
    out += "<chart:wall chart:style-name=\"bare\"/><chart:floor chart:style-name=\"bare\"/></chart:plot-area></chart:chart></office:chart></office:body></office:document-content>";
    Some(out)
}
