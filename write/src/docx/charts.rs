//! The charts of `.docx` files (000-APP-0413; ISO/IEC 29500-1, 21.2): what their parts say, with the numbers and names that the file
//! keeps of them, as a chart to draw. What is said of solid forms is drawn flat.
use super::boxes::{no, tint, yes, Theme};
use super::figures::{bare, fill, line, number, there};
use crate::figure::{Ink, Tint};
use crate::figure::Line;
use crate::office::charts::{plain, written, Axis, Beside, Chart, Crosses, Gaps, Group, Legend, Look, Marker, Series, Side, Sign, Sort, Stack, Stands, Tells, Ticks, Title, Type, Words, MOST, SERIES};
use crate::office::xml::{children, find, first, inside};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::{owned, said};
use mind::xml::unescape;

/// Units of drawings that an automatic line and that of a series have.
const THIN: f64 = 9_525.0;
const THICK: f64 = 28_575.0;
const SIGNS: [Sign; 9] = [Sign::Diamond, Sign::Square, Sign::Triangle, Sign::Cross, Sign::Star, Sign::Circle, Sign::Plus, Sign::Dash, Sign::Dash];

/// An element with what stands right in it.
struct Node<'x>(Vec<(&'x str, &'x str)>);
impl<'x> Node<'x> {
    fn of(whole: &'x str) -> Self { Self(children(inside(whole))) }
    fn all<'n>(&'n self, name: &'n str) -> impl Iterator<Item = &'x str> + 'n { self.0.iter().filter(move |(other, _)| bare(other) == name).map(|(_, whole)| *whole) }
    fn get(&self, name: &str) -> Option<&'x str> { self.0.iter().find(|(other, _)| bare(other) == name).map(|(_, whole)| *whole) }
    fn node(&self, name: &str) -> Option<Node<'x>> { self.get(name).map(Node::of) }
    fn val(&self, name: &str) -> Option<&'x str> { said(&first(self.get(name)?)?, "val") }
    fn number(&self, name: &str) -> Option<f64> { self.val(name)?.trim_end_matches('%').trim().parse().ok().filter(|n: &f64| n.is_finite()) }
    /// One that is there and says nothing says yes.
    fn on(&self, name: &str) -> Option<bool> { self.get(name).map(|whole| !no(first(whole).and_then(|tag| said(&tag, "val")))) }
}
fn text(whole: &str) -> String { let mut out = String::new(); unescape(inside(whole), &mut out); out }

/// The numbers or the names that a file keeps, by their places, and how they are written.
fn kept<T: Clone>(of: &str, read: impl Fn(&str) -> Option<T>) -> (Vec<Option<T>>, String) {
    let node = Node::of(of);
    let mut all = Vec::new();
    for one in node.all("pt") {
        let Some(nth) = first(one).and_then(|tag| said(&tag, "idx")?.parse::<usize>().ok()).filter(|nth| *nth < MOST) else { continue };
        if all.len() <= nth { all.resize(nth + 1, None); }
        all[nth] = Node::of(one).get("v").and_then(&read);
    }
    let count = node.number("ptCount").map_or(0, |count| count.clamp(0.0, MOST as f64) as usize);
    if all.len() < count { all.resize(count, None); }
    (all, node.get("formatCode").map_or(String::new(), text))
}
/// Where the numbers or the names are: beside what they are from, or said themselves.
fn cache<'x>(whole: &'x str, names: &[&str]) -> Option<&'x str> {
    let node = Node::of(whole);
    names.iter().find_map(|name| node.get(name)).or_else(|| node.0.iter().find_map(|(_, part)| { let node = Node::of(part); names.iter().find_map(|name| node.get(name)) }))
}
fn numbers(whole: Option<&str>) -> (Vec<Option<f64>>, String) { whole.and_then(|whole| cache(whole, &["numCache", "numLit"])).map_or_else(Default::default, |of| kept(of, |one| text(one).trim().parse().ok().filter(|n: &f64| n.is_finite()))) }

/// What a part says of a place of its own, in parts of the chart.
struct Layout { edge: bool, inner: bool, at: [Option<f64>; 4] }
fn layout(node: &Node) -> Option<Layout> {
    let node = node.node("layout")?.node("manualLayout")?;
    let [x, y, mut wide, mut high] = ["x", "y", "w", "h"].map(|name| node.number(name).map(|part| part.clamp(-2.0, 2.0)));
    // Some say where its right and its lower side are.
    if node.val("wMode") == Some("edge") { wide = Some(wide? - x.unwrap_or(0.0)); }
    if node.val("hMode") == Some("edge") { high = Some(high? - y.unwrap_or(0.0)); }
    Some(Layout { edge: node.val("xMode") == Some("edge") || node.val("yMode") == Some("edge"), inner: node.val("layoutTarget") == Some("inner"), at: [x, y, wide, high] })
}

struct Read<'a> { theme: &'a Theme, style: usize, /** Something of it is not drawn. */ lost: bool }
impl Read<'_> {
    fn ink(&self, name: &str) -> Ink { self.theme.ink(name).unwrap_or([0; 3]) }
    /// The colour of a series, or of a number that has one of its own, if the file says none.
    fn own(&self, nth: usize, count: usize) -> Ink {
        let mix = |ink: Ink, to: f64, by: f64| ink.map(|part| (f64::from(part) + (to - f64::from(part)) * by + 0.5).clamp(0.0, 255.0) as u8);
        let way = self.style.saturating_sub(1) % 8;
        if way == 1 {
            let ink = self.ink(&format!("accent{}", nth % 6 + 1));
            return match nth / 6 % 4 { 0 => ink, 1 => mix(ink, 0.0, 0.4), 2 => mix(ink, 255.0, 0.35), _ => mix(ink, 0.0, 0.2) };
        }
        // One colour, from the dark to the light.
        let ink = if way == 0 { mix(self.ink("dk1"), 255.0, 0.45) } else { self.ink(&format!("accent{}", way - 1)) };
        let part = (nth + 1) as f64 / (count.max(nth + 1) + 1) as f64;
        if part < 0.5 { mix(ink, 0.0, (0.5 - part) * 0.9) } else { mix(ink, 255.0, (part - 0.5) * 1.1) }
    }
    fn thin(&self) -> Option<Line> { tint("<a:schemeClr val=\"tx1\"><a:tint val=\"75000\"/></a:schemeClr>", self.theme, None).map(|(ink, _)| Line { tint: Tint::whole(ink), thick: super::figures::thick(THIN), dash: 0, round: false, sharp: false }) }
    /// What a shape says, over what it has if it says nothing.
    fn look(&self, says: Option<&str>, usual: Look) -> Look {
        let Some(node) = says.map(Node::of) else { return usual };
        let ground = node.0.iter().find_map(|(name, whole)| fill(self.theme, name, whole, None, None)).unwrap_or(usual.ground);
        let drawn = match node.get("ln") {
            None => usual.line,
            Some(whole) => {
                let (mut own, _) = line(self.theme, whole, "", usual.line.map(|line| line.tint.ink));
                if let (Some(own), Some(usual), None) = (&mut own, usual.line, first(whole).and_then(|tag| number(&tag, "w"))) { own.thick = usual.thick; }
                own
            }
        };
        Look { ground, line: drawn }
    }
    /// How words are written that an element says something of.
    fn said(&self, whole: &str, usual: &Type) -> Type {
        let (mut how, tag) = (usual.clone(), first(whole));
        let on = |name: &str, usual: bool| tag.as_ref().and_then(|tag| said(tag, name)).map_or(usual, |value| yes(Some(value)));
        if let Some(size) = tag.as_ref().and_then(|tag| number(tag, "sz")) { how.size = (size / 100.0).clamp(1.0, 400.0); }
        (how.bold, how.slanted) = (on("b", usual.bold), on("i", usual.slanted));
        let node = Node::of(whole);
        if let Some((ink, part)) = node.get("solidFill").and_then(|whole| tint(inside(whole), self.theme, None)) { if there(part) > 4 { how.ink = ink; } }
        if let Some(font) = node.get("latin").and_then(first).map(|tag| owned(&tag, "typeface")).filter(|font| !font.is_empty()) { how.font = font; }
        how
    }
    fn typed(&self, whole: Option<&str>, usual: &Type) -> Type { whole.and_then(|whole| find(whole, "a:defRPr").map(|found| self.said(&whole[found.whole], usual))).unwrap_or_else(|| usual.clone()) }
    /// How far words are turned; none: as it suits.
    fn turn(whole: Option<&str>) -> Option<f64> {
        let whole = whole?;
        let tag = first(&whole[find(whole, "a:bodyPr")?.tag])?;
        match said(&tag, "vert") { Some("vert270") => return Some(-90.0), Some("vert" | "eaVert" | "wordArtVert") => return Some(90.0), _ => {} }
        number(&tag, "rot").map(|turn| turn / 60_000.0).filter(|turn| turn.abs() <= 360.0)
    }
    /// Words that are said themselves; `field`: what stands in the place of a number or a name.
    fn rich(&self, whole: &str, usual: &Type, field: &dyn Fn(&str) -> Option<String>) -> Words {
        let mut lines = Vec::new();
        for paragraph in Node::of(whole).all("p") {
            let node = Node::of(paragraph);
            let usual = node.get("pPr").map_or_else(|| usual.clone(), |own| self.typed(Some(own), usual));
            let mut line = Vec::new();
            for (name, part) in &node.0 {
                let inner = Node::of(part);
                let how = inner.get("rPr").map_or_else(|| usual.clone(), |own| self.said(own, &usual));
                match bare(name) {
                    "br" => lines.push(core::mem::take(&mut line)),
                    // Older programs end lines within the words.
                    "r" => for (nth, words) in inner.get("t").map_or(String::new(), text).split('\n').enumerate() {
                        if nth > 0 { lines.push(core::mem::take(&mut line)); }
                        if !words.is_empty() { line.push((words.trim_end_matches('\r').into(), how.clone())); }
                    },
                    "fld" => line.push((first(part).and_then(|tag| field(said(&tag, "type")?)).unwrap_or_else(|| inner.get("t").map_or(String::new(), text)), how)),
                    _ => {}
                }
            }
            // A line without words is as high as one.
            if line.is_empty() { line.push((String::new(), usual)); }
            lines.push(line);
        }
        Words { lines }
    }
    fn title(&self, whole: &str, usual: &Type, own: &str) -> Title {
        let node = Node::of(whole);
        let how = self.typed(node.get("txPr"), usual);
        let tx = node.node("tx");
        let rich = tx.as_ref().and_then(|tx| tx.get("rich"));
        let words = match rich {
            Some(rich) => self.rich(rich, &how, &|_| None),
            None => Words::of(&tx.as_ref().and_then(|_| cache(node.get("tx")?, &["strCache", "strLit"])).map(|of| kept(of, |one| Some(text(one))).0.into_iter().flatten().collect::<Vec<_>>().join(" ")).filter(|text| !text.is_empty()).unwrap_or_else(|| own.into()), &how),
        };
        Title { words, turn: Self::turn(rich.or(node.get("txPr"))), at: layout(&node).filter(|layout| layout.edge).and_then(|layout| Some((layout.at[0]?, layout.at[1]?))), over: node.on("overlay") == Some(true), look: self.look(node.get("spPr"), Look::default()) }
    }
    /// What is said of numbers; `under`: what holds where this says nothing.
    fn tells(&self, node: &Node, under: &Tells) -> Tells {
        let on = |name: &str, usual: bool| node.on(name).unwrap_or(usual);
        Tells {
            value: on("showVal", under.value), share: on("showPercent", under.share), place: on("showCatName", under.place), series: on("showSerName", under.series), size: on("showBubbleSize", under.size),
            between: node.get("separator").map_or_else(|| under.between.clone(), text),
            stands: node.val("dLblPos").map_or(under.stands, |name| match name { "outEnd" => Stands::Outside, "inEnd" => Stands::End, "ctr" => Stands::Middle, "inBase" => Stands::Base, "l" => Stands::Left, "r" => Stands::Right, "t" => Stands::Above, "b" => Stands::Below, _ => Stands::Usual }),
            format: node.get("numFmt").map_or_else(|| under.format.clone(), format),
            how: self.typed(node.get("txPr"), &under.how), look: self.look(node.get("spPr"), under.look), words: None, far: (0.0, 0.0), leads: if node.get("showLeaderLines").is_none() { under.leads } else if node.on("showLeaderLines") == Some(true) { self.look(node.node("leaderLines").and_then(|own| own.get("spPr")), Look { ground: None, line: self.thin() }).line } else { None },
            turn: node.get("txPr").map_or(under.turn, |own| Self::turn(Some(own)).unwrap_or(0.0)),
        }
    }
}
/// The format something has of its own; none: that of its numbers.
fn format(whole: &str) -> Option<String> { let tag = first(whole)?; Some(owned(&tag, "formatCode")).filter(|code| !code.is_empty() && !yes(said(&tag, "sourceLinked"))) }

/// A chart, whether all of it is drawn, and where its own shapes are, if it has some.
pub fn read(xml: &str, theme: &Theme) -> Option<(Chart, bool, Option<String>)> {
    let space = Node::of(&xml[find(xml, "c:chartSpace")?.whole]);
    let own = space.node("chart")?;
    let area = own.node("plotArea")?;
    // What newer programs say of the style is that of the older ones and a hundred.
    let style = space.val("style").or_else(|| space.get("AlternateContent").and_then(|whole| find(whole, "c:style").and_then(|found| said(&first(&whole[found.tag])?, "val")))).and_then(|style| style.parse().ok()).unwrap_or(2usize);
    let mut read = Read { theme, style: style % 100, lost: false };
    let usual = Type { ink: read.ink("tx1"), ..Type::default() };
    let base = read.typed(space.get("txPr"), &usual);
    let days = if space.on("date1904") == Some(true) { 1462.0 } else { 0.0 };
    let mut chart = Chart { gaps: match own.val("dispBlanksAs") { Some("zero") => Gaps::Zero, Some("span") => Gaps::Span, _ => Gaps::Gap }, round: space.on("roundedCorners") == Some(true), ..Chart::default() };
    let axes: Vec<(&str, Node)> = area.0.iter().filter(|(name, _)| matches!(bare(name), "catAx" | "valAx" | "dateAx" | "serAx")).map(|(name, whole)| (bare(name), Node::of(whole))).collect();
    let called = |id: Option<&str>| id.and_then(|id| axes.iter().position(|(_, node)| node.val("axId") == Some(id)));
    let count = area.0.iter().filter(|(name, _)| name.ends_with("Chart")).map(|(_, whole)| Node::of(whole).all("ser").count()).sum::<usize>();
    let mut lying = false;
    // The first slice of a solid pie is where that is turned to.
    let turned = own.node("view3D").and_then(|view| view.number("rotY")).unwrap_or(0.0);
    let (mut named, mut codes) = (Vec::new(), String::new());
    for (name, whole) in &area.0 {
        let Some(kind) = bare(name).strip_suffix("Chart") else { continue };
        let node = Node::of(whole);
        let vary = node.on("varyColors");
        // A part of a pie that has a pie of its own is one slice.
        if kind == "ofPie" { read.lost = true; }
        let (sort, vary) = match kind {
            "bar" | "bar3D" => { let down = node.val("barDir") == Some("bar"); lying |= down; (Sort::Bars { lying: down }, vary == Some(true)) }
            "line" | "line3D" | "stock" => (Sort::Lines, vary == Some(true)),
            "area" | "area3D" => (Sort::Area, false),
            "pie" | "pie3D" | "ofPie" => (Sort::Pie { first: if kind == "pie3D" { turned } else { node.number("firstSliceAng").unwrap_or(0.0) }, hole: 0.0 }, vary != Some(false)),
            "doughnut" => (Sort::Pie { first: node.number("firstSliceAng").unwrap_or(0.0), hole: node.number("holeSize").unwrap_or(50.0).clamp(1.0, 90.0) }, vary != Some(false)),
            "scatter" => (Sort::Points, vary == Some(true)),
            "bubble" => (Sort::Bubbles { part: node.number("bubbleScale").unwrap_or(100.0) }, vary == Some(true)),
            "radar" => (Sort::Web { filled: node.val("radarStyle") == Some("filled") }, false),
            _ => { read.lost = true; continue; }
        };
        let pie = matches!(sort, Sort::Pie { .. });
        let ids: Vec<Option<usize>> = node.all("axId").map(|one| called(first(one).as_ref().and_then(|tag| said(tag, "val")))).collect();
        let (a, b) = (ids.first().copied().flatten(), ids.get(1).copied().flatten());
        // Of two axes of numbers that of the places lies.
        let (a, b) = match (a, b) { (Some(a), Some(b)) if axes[a].0 == "valAx" && (axes[b].0 != "valAx" || matches!(axes[a].1.val("axPos"), Some("l" | "r"))) => (Some(b), Some(a)), both => both };
        if !pie && (a.is_none() || b.is_none()) { read.lost = true; continue; }
        let stack = match node.val("grouping") { Some("stacked") => Stack::Sum, Some("percentStacked") => Stack::Share, _ => Stack::Beside };
        let mut group = Group { sort, stack, gap: node.number("gapWidth").unwrap_or(150.0), over: node.number("overlap").unwrap_or(0.0), axes: [a.unwrap_or(0), b.unwrap_or(0)], vary, ..Group::default() };
        if kind == "stock" || kind == "line" {
            group.span = node.node("hiLowLines").and_then(|own| read.look(own.get("spPr"), Look { ground: None, line: read.thin() }).line);
            group.moves = node.node("upDownBars").map(|own| [("upBars", "lt1"), ("downBars", "dk1")].map(|(name, ink)| read.look(own.node(name).and_then(|own| own.get("spPr")), Look { ground: Some(Tint::whole(read.ink(ink))), line: read.thin() })));
        }
        let lined = matches!(sort, Sort::Lines | Sort::Points | Sort::Web { filled: false });
        let marked = match kind { "line" | "line3D" => node.on("marker") == Some(true), "scatter" => node.val("scatterStyle") != Some("line"), "radar" => node.val("radarStyle") == Some("marker"), _ => false };
        let empty = Tells { how: base.clone(), ..Tells::default() };
        let under = node.node("dLbls").filter(|own| own.on("delete") != Some(true)).map(|own| read.tells(&own, &empty));
        for whole in node.all("ser") {
            if group.series.len() >= SERIES { read.lost = true; break; }
            let own = Node::of(whole);
            let nth = own.number("idx").unwrap_or(group.series.len() as f64).clamp(0.0, 1e6) as usize;
            let (values, code) = numbers(own.get("val").or(own.get("yVal")));
            let (across, _) = numbers(own.get("xVal"));
            let mut one = Series { values, across, format: code, smooth: own.on("smooth") == Some(true), out: own.number("explosion").unwrap_or(0.0), sizes: numbers(own.get("bubbleSize")).0, ..Series::default() };
            one.name = own.get("tx").and_then(|tx| cache(tx, &["strCache", "strLit", "v"])).map(|of| if of.starts_with("<c:v") { text(of) } else { kept(of, |one| Some(text(one))).0.into_iter().flatten().collect::<Vec<_>>().join(" ") }).unwrap_or_default();
            if let Some(whole) = own.get("cat") {
                let dated = cache(whole, &["numCache", "numLit"]).map(|_| numbers(Some(whole)));
                if let Some((all, code)) = &dated { one.across = all.iter().map(|value| value.map(|value| value + days)).collect(); if codes.is_empty() { codes = code.clone(); } }
                if named.is_empty() {
                    named = match dated { Some((_, code)) => one.across.iter().map(|value| value.map_or(String::new(), |value| if code.is_empty() { plain(value) } else { written(value, &code) })).collect(), None => names(whole) };
                }
            }
            let automatic = |nth: usize, count: usize| { let ink = read.own(nth, count); if lined { Look { ground: None, line: Some(Line { tint: Tint::whole(ink), thick: super::figures::thick(THICK), dash: 0, round: true, sharp: false }) } } else { Look { ground: Some(Tint::whole(ink)), line: None } } };
            let says = own.get("spPr");
            one.look = read.look(says, automatic(nth, count));
            let points = one.values.len();
            if vary && (pie || node.all("ser").count() == 1) { for nth in 0..points { one.looks.insert(nth, read.look(says, automatic(nth, points))); } }
            for dot in own.all("dPt").map(Node::of) {
                let Some(at) = dot.number("idx").map(|at| at.clamp(0.0, 1e6) as usize).filter(|at| *at < MOST) else { continue };
                if let Some(out) = dot.number("explosion") { one.outs.insert(at, out); }
                if let Some(says) = dot.get("spPr") { one.looks.insert(at, read.look(Some(says), one.look(at))); }
                if let Some(says) = dot.node("marker").and_then(|own| own.get("spPr")).filter(|_| lined) { one.looks.insert(at, read.look(Some(says), Look::default())); }
            }
            let marker = own.node("marker");
            let symbol = marker.as_ref().and_then(|own| own.val("symbol"));
            let sign = match symbol { Some("none") => None, Some("square") => Some(Sign::Square), Some("diamond") => Some(Sign::Diamond), Some("triangle") => Some(Sign::Triangle), Some("x") => Some(Sign::Cross), Some("star") => Some(Sign::Star), Some("circle") => Some(Sign::Circle), Some("plus") => Some(Sign::Plus), Some("dot" | "dash") => Some(Sign::Dash), _ => marked.then(|| SIGNS[nth % SIGNS.len()]) };
            if let Some(sign) = sign.filter(|_| lined) {
                let ink = Tint::whole(read.own(nth, count));
                let thin = Line { tint: ink, thick: super::figures::thick(THIN), dash: 0, round: false, sharp: false };
                let open = matches!(sign, Sign::Cross | Sign::Star | Sign::Plus);
                let mut look = read.look(marker.as_ref().and_then(|own| own.get("spPr")), Look { ground: (!open).then_some(ink), line: Some(thin) });
                if open { look.ground = None; }
                one.marker = Some(Marker { sign, size: marker.as_ref().and_then(|own| own.number("size")).unwrap_or(if symbol.is_some() { 5.0 } else { 7.0 }).clamp(2.0, 72.0), look });
            }
            if let Some(own) = own.node("dLbls") {
                if own.on("delete") != Some(true) { one.tells = read.tells(&own, under.as_ref().unwrap_or(&empty)); }
                for one_of in own.all("dLbl").map(Node::of) {
                    let Some(at) = one_of.number("idx").map(|at| at.clamp(0.0, 1e6) as usize).filter(|at| *at < MOST) else { continue };
                    if one_of.on("delete") == Some(true) { one.own.insert(at, None); continue; }
                    let mut tells = read.tells(&one_of, &one.tells);
                    if let Some([Some(x), Some(y), ..]) = layout(&one_of).map(|layout| layout.at) { tells.far = (x, y); }
                    if let Some(rich) = one_of.node("tx").and_then(|tx| tx.get("rich")) {
                        let value = one.values.get(at).copied().flatten().unwrap_or(0.0);
                        let all: f64 = one.values.iter().flatten().map(|value| value.abs()).sum();
                        let words = read.rich(rich, &tells.how, &|kind| Some(match kind {
                            "VALUE" | "YVALUE" => written(value, tells.format.as_deref().unwrap_or(&one.format)),
                            "XVALUE" => one.across.get(at).copied().flatten().map_or_else(String::new, plain),
                            "PERCENTAGE" => written(if all > 0.0 { value.abs() / all } else { 0.0 }, "0%"),
                            "CATEGORYNAME" => named.get(at).cloned().unwrap_or_default(),
                            "SERIESNAME" => one.name.clone(),
                            _ => return None,
                        }));
                        tells.words = Some(words);
                    }
                    one.own.insert(at, Some(tells));
                }
            } else if let Some(under) = &under { one.tells = under.clone(); }
            if own.get("trendline").is_some() || own.get("errBars").is_some() { read.lost = true; }
            group.series.push(one);
        }
        if !group.series.is_empty() { chart.groups.push(group); }
    }
    for (name, node) in &axes {
        let other = called(node.val("crossAx"));
        let names = *name != "valAx";
        let across = if lying { !names } else if names { true } else { match other { Some(other) if axes[other].0 == "valAx" => !matches!(node.val("axPos"), Some("l" | "r")), _ => false } };
        let scaling = node.node("scaling").unwrap_or(Node(Vec::new()));
        let usual = Look { ground: None, line: read.thin() };
        let grid = |name: &str| node.node(name).and_then(|own| read.look(own.get("spPr"), usual).line);
        let how = read.typed(node.get("txPr"), &base);
        let bold = Type { bold: true, ..base.clone() };
        let mut title = node.get("title").map(|whole| read.title(whole, &bold, "Axis Title"));
        if let Some(title) = title.as_mut().filter(|title| !across && title.turn.is_none()) { title.turn = Some(-90.0); }
        // Whether names stand between the ticks is said by the axis of the numbers.
        let between = other.is_none_or(|other| axes[other].1.val("crossBetween") != Some("midCat")) || chart.groups.iter().any(|group| matches!(group.sort, Sort::Bars { .. }));
        let own = node.get("numFmt").and_then(format).filter(|code| !code.eq_ignore_ascii_case("general"));
        chart.axes.push(Axis {
            across, names, dates: *name == "dateAx", shown: node.on("delete") != Some(true),
            from: scaling.number("min"), to: scaling.number("max"), power: scaling.number("logBase"), turned: scaling.val("orientation") == Some("maxMin"),
            step: node.number("majorUnit").filter(|_| !names),
            crosses: match (node.number("crossesAt"), node.val("crosses")) { (Some(at), _) => Crosses::At(at), (_, Some("min")) => Crosses::Least, (_, Some("max")) => Crosses::Most, _ => Crosses::Zero },
            other: other.unwrap_or(usize::MAX), between,
            line: read.look(node.get("spPr"), usual).line, grid: grid("majorGridlines"), fine: grid("minorGridlines"),
            ticks: match node.val("majorTickMark") { Some("out") => Ticks::Out, Some("in") => Ticks::In, Some("none") => Ticks::None, _ => Ticks::Cross },
            beside: match node.val("tickLblPos") { Some("none") => Beside::None, Some("low") => Beside::Low, Some("high") => Beside::High, _ => Beside::Axis },
            turn: Read::turn(node.get("txPr")), how,
            format: own.or_else(|| (*name == "dateAx" && !codes.is_empty() && !codes.eq_ignore_ascii_case("general")).then(|| codes.clone())),
            skip: node.number("tickLblSkip").map(|skip| skip.clamp(1.0, 1e4) as usize), title,
        });
    }
    chart.names = named;
    // A title without words is the name of the only series.
    let only = match &chart.groups[..] { [group] if group.series.len() == 1 => group.series.first().map(|one| one.name.clone()).filter(|name| !name.is_empty()), _ => None };
    let deleted = own.on("autoTitleDeleted");
    let title = own.get("title").filter(|whole| deleted != Some(true) || find(whole, "c:tx").is_some());
    if title.is_some() || deleted == Some(false) {
        let how = Type { size: if space.get("txPr").is_some_and(|whole| find(whole, "a:defRPr").is_some_and(|found| whole[found.tag].contains(" sz="))) { base.size * 1.2 } else { 18.0 }, bold: true, ..base.clone() };
        chart.title = match title { Some(whole) => Some(read.title(whole, &how, only.as_deref().unwrap_or("Chart Title"))), None => only.map(|name| Title { words: Words::of(&name, &how), ..Title::default() }) };
    }
    for (nth, one) in chart.groups.iter_mut().flat_map(|group| &mut group.series).enumerate() { if one.name.is_empty() { one.name = format!("Series{}", nth + 1); } }
    if let Some(node) = own.node("legend") {
        let mut legend = Legend { side: match node.val("legendPos") { Some("l") => Side::Left, Some("t") => Side::Top, Some("b") => Side::Bottom, Some("tr") => Side::Corner, _ => Side::Right }, over: node.on("overlay") == Some(true), how: read.typed(node.get("txPr"), &base), look: read.look(node.get("spPr"), Look::default()), ..Legend::default() };
        if let Some(Layout { at: [Some(x), Some(y), wide, high], edge: true, .. }) = layout(&node) { legend.at = Some([x, y, wide.unwrap_or(0.0), high.unwrap_or(0.0)]); }
        for one in node.all("legendEntry").map(Node::of) { if let Some(nth) = one.number("idx").filter(|_| one.on("delete") == Some(true)) { legend.without.insert(nth.clamp(0.0, 1e6) as usize); } }
        chart.legend = Some(legend);
    }
    if let Some(Layout { at: [Some(x), Some(y), Some(wide), Some(high)], inner, .. }) = layout(&area) { if wide > 0.01 && high > 0.01 { (chart.at, chart.inner) = (Some([x, y, wide, high]), inner); } }
    // A solid pie lies on its side: one that does not has more room above and below.
    if let (Some([_, y, _, high]), true) = (&mut chart.at, area.get("pie3DChart").is_some()) { let more = (*high * 0.15).min(*y).min(1.0 - *y - *high).max(0.0); *y -= more; *high += 2.0 * more; }
    chart.plot = read.look(area.get("spPr"), Look::default());
    // A chart that says nothing of it has a thin light line around it.
    chart.look = read.look(space.get("spPr"), Look { ground: Some(Tint::whole(read.ink("bg1"))), line: read.thin().map(|line| Line { tint: Tint::whole([0xD9; 3]), ..line }) });
    chart.table = area.node("dTable").map(|own| (read.look(own.get("spPr"), Look { ground: None, line: read.thin() }), read.typed(own.get("txPr"), &base), own.on("showKeys") == Some(true)));
    // Pictures as grounds are not drawn.
    if xml.contains("<a:blipFill") { read.lost = true; }
    let shapes = space.get("userShapes").and_then(first).map(|tag| owned(&tag, "id")).filter(|id| !id.is_empty());
    Some((chart, !read.lost, shapes))
}
/// The names of the places; where they are in groups, each group's name stands under its first.
fn names(whole: &str) -> Vec<String> {
    if let Some(of) = cache(whole, &["strCache", "strLit"]) { return kept(of, |one| Some(text(one))).0.into_iter().map(Option::unwrap_or_default).collect(); }
    let Some(of) = cache(whole, &["multiLvlStrCache"]) else { return Vec::new() };
    let node = Node::of(of);
    let mut all: BTreeMap<usize, String> = BTreeMap::new();
    for level in node.all("lvl") {
        for (nth, name) in kept(level, |one| Some(text(one))).0.into_iter().enumerate() { if let Some(name) = name { let own = all.entry(nth).or_default(); if !own.is_empty() { own.push('\n'); } own.push_str(&name); } }
    }
    let count = all.keys().last().map_or(0, |last| last + 1).max(node.number("ptCount").map_or(0, |count| count.clamp(0.0, MOST as f64) as usize));
    (0..count).map(|nth| all.remove(&nth).unwrap_or_default()).collect()
}
