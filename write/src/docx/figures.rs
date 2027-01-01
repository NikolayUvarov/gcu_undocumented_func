//! What a `.docx` file has drawn, one shape or many together, as something to draw (000-APP-0406): the newer way (`wps:wsp`, `wpg:wgp`,
//! `wpc:wpc`, `lc:lockedCanvas`; ISO/IEC 29500-1, 20.1) and the older one (`v:shape` and its kin; ISO/IEC 29500-4, 19.1).
use super::boxes::{ink, named, names, no, tint, yes, Theme};
use super::boxes::{tenths, ROOM};
use super::charts;
use super::inner::{self, Raw, Ways};
use super::outline::Kind;
use super::package;
use super::reading::{length, plain, site, stands, told, EMUS};
use super::Relations;
use crate::figure::{headed, held, Figure, Head, Inner, Inside, Line, Part, Tint, Words, DASHES, POINT};
use crate::doc::{Document, Id, Stands, Thing};
use crate::office::charts::Mark;
use crate::office::forms::{self, Form};
use crate::office::xml::{children, find, first, inside};
use crate::paper::Paper;
use crate::pose::{turned, Pose};
use crate::walls::{Ground, High, Stand, Walls, NONE, WIDEST};
use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::outline::Matrix;
use mind::package::{owned, said, Files};
use mind::voice::math::{cos, sin, sqrt};
use mind::xml::Tag;

/// How deep groups stand in each other, and how many parts one figure has, at most.
const DEEP: usize = 12;
const MOST: usize = 4000;
/// So many units of drawings are a point, and so many a dot of the older way.
const POINTS: f64 = 12_700.0;

/// The kinds of shapes that a file's text says once, by their names.
#[derive(Default)]
pub struct Kinds<'a> { all: BTreeMap<String, &'a str> }
impl<'a> Kinds<'a> {
    pub fn of(text: &'a str) -> Self {
        let (mut all, mut at) = (BTreeMap::new(), 0);
        while let Some(next) = text[at..].find("<v:shapetype") {
            let from = at + next;
            let to = text[from..].find("</v:shapetype>").map_or(text.len(), |end| from + end + "</v:shapetype>".len());
            if let Some(name) = first(&text[from..to]).map(|tag| owned(&tag, "id")).filter(|name| !name.is_empty()) { all.entry(name).or_insert(&text[from..to]); }
            at = to;
        }
        Self { all }
    }
}

/// A shape's place in what it stands in: before it is mirrored and turned around its middle.
#[derive(Clone, Copy, Default)]
struct Place { x: f64, y: f64, wide: f64, high: f64, mirrored: [bool; 2], turn: f64 }
impl Place {
    /// From its own corner to where it stands.
    fn matrix(&self) -> Matrix {
        let (wide, high) = (self.wide / 2.0, self.high / 2.0);
        let turn = self.turn * core::f64::consts::PI / 180.0;
        let (sin, cos) = if self.turn == 0.0 { (0.0, 1.0) } else { (sin(turn), cos(turn)) };
        let side = |mirrored: bool| if mirrored { -1.0 } else { 1.0 };
        Matrix::moved(-wide, -high).then(&Matrix::scaled(side(self.mirrored[0]), side(self.mirrored[1]))).then(&Matrix([cos, sin, -sin, cos, 0.0, 0.0])).then(&Matrix::moved(self.x + wide, self.y + high))
    }
    fn pose(&self) -> Pose { Pose { turn: turned(self.turn as f32), ..Pose::default() } }
}

/// How words stand in their shape: the room around them, above, right, below and left, in units of drawings; how far they are turned in
/// it, in degrees; whether they are upright whatever it is; and whether a line is as long as its words are.
#[derive(Clone, Copy)]
struct Body { room: [f64; 4], stand: Stand, turn: f64, upright: bool, long: bool }
impl Default for Body { fn default() -> Self { Self { room: ROOM.map(f64::from), stand: Stand::Top, turn: 0.0, upright: false, long: false } } }

/// Where something in a shape is that `to` puts on the page: its middle, how wide and how high it is, whether it is mirrored and how far
/// it is turned, in degrees.
fn placed(to: &Matrix, [left, top, right, bottom]: [f64; 4]) -> ((f64, f64), [f64; 2], bool, f64) {
    let [a, b, c, d, ..] = to.0;
    (to.at((left + right) / 2.0, (top + bottom) / 2.0), [(right - left).max(0.0) * sqrt(a * a + b * b), (bottom - top).max(0.0) * sqrt(c * c + d * d)], a * d - b * c < 0.0, forms::angle(d, -c) * 180.0 / core::f64::consts::PI)
}

/// What is drawn of something that a file has, and the words in it, each with which of what stands in it they are; none: nothing of it
/// can be drawn. `leads`: where the addresses in its part lead.
fn figure(raw: &str, paper: &Paper, files: &Files, theme: &Theme, kinds: &Kinds, leads: &Relations) -> Option<(Figure, Vec<(usize, Raw)>)> {
    // What is said for programs that know less stands beside it: it does where the newer way has a shape that is not known here.
    let raw = if names(raw) == "mc:AlternateContent" {
        let inner = &raw[find(raw, "mc:Choice")?.inside];
        if let Some(figure) = figure(inner, paper, files, theme, kinds, leads) { return Some(figure); }
        &raw[find(raw, "mc:Fallback")?.inside]
    } else { raw };
    let mut all = Easel { files, theme, kinds, leads, parts: Vec::new(), inner: Vec::new(), words: Vec::new(), part: 1.0, whole: true };
    let mut own = match find(raw, "a:graphicData") { Some(found) => all.newer(raw, &raw[found.inside], paper)?, None => all.older(raw, paper)? };
    if all.parts.is_empty() && all.inner.is_empty() && !all.whole { return None; }
    (own.parts, own.inner, own.whole) = (all.parts, all.inner, all.whole);
    Some((own, all.words))
}

/// Whether it is not to be shown (000-APP-0417): a drawing of the newer way says so beside its name, or a part of one beside its own.
pub(super) fn hidden(raw: &str, name: &str) -> bool { find(raw, name).and_then(|found| first(&raw[found.tag])).is_some_and(|tag| yes(said(&tag, "hidden"))) }
/// One of the older way says it in its style.
pub(super) fn unseen(style: &str) -> bool { told(style, "visibility") == Some("hidden") }
/// It takes no room then.
fn free(site: crate::site::Site, hidden: bool) -> crate::site::Site { if hidden { crate::site::Site { wrap: crate::site::Wrap::Over, ..site } } else { site } }

/// Whether a line across the text is as long as that is wide.
pub fn whole(raw: &str) -> bool {
    let Some((tag, style)) = find(raw, "v:rect").and_then(|found| first(&raw[found.tag])).map(|tag| { let style = owned(&tag, "style"); (tag, style) }) else { return true };
    match number(&tag, "hrpct").filter(|part| *part > 0.0) { Some(part) => part >= 1000.0, None => told(&style, "width").is_none_or(|wide| length(wide) <= 0.0) }
}

struct Easel<'a> { files: &'a Files<'a>, theme: &'a Theme, kinds: &'a Kinds<'a>, leads: &'a Relations, parts: Vec<Part>, inner: Vec<Inner>, words: Vec<(usize, Raw)>, /** How large words are that the drawing language says itself. */ part: f64, whole: bool }

/// The colours of a shape: its ground and its line, with what that begins and ends with.
#[derive(Clone, Copy, Default)]
struct Dress { ground: Option<Tint>, line: Option<Line>, ends: [Option<(Head, u8, u8)>; 2] }

/// A name without what it is of.
pub(super) fn bare(name: &str) -> &str { name.rsplit(':').next().unwrap_or(name) }
pub(super) fn number(tag: &Tag, name: &str) -> Option<f64> { said(tag, name)?.trim().parse().ok().filter(|n: &f64| n.is_finite()) }
pub(super) fn there(part: f32) -> u8 { (part.clamp(0.0, 1.0) * 255.0 + 0.5) as u8 }
/// The mean of colours, none where there are none.
fn mean(all: &[Tint]) -> Option<Tint> {
    let part = |of: &dyn Fn(&Tint) -> u8| (all.iter().map(|one| usize::from(of(one))).sum::<usize>() / all.len()) as u8;
    (!all.is_empty()).then(|| Tint { ink: core::array::from_fn(|nth| part(&|one| one.ink[nth])), there: part(&|one| one.there) })
}
/// A ground lighter or darker by so many hundredths.
fn shaded(tint: Tint, by: i8) -> Tint { let to = if by < 0 { 0 } else { 255 }; Tint { ink: tint.ink.map(|part| (i32::from(part) + (to - i32::from(part)) * i32::from(by).abs() / 100) as u8), ..tint } }

impl Easel<'_> {
    fn draw(&mut self, forms: &[Form], to: &Matrix, dress: &Dress) {
        for form in forms {
            if self.parts.len() >= MOST { self.whole = false; return; }
            let (ground, line) = (form.ground.and_then(|by| Some(shaded(dress.ground?, by))).filter(|tint| tint.there > 4), dress.line.filter(|line| form.line && line.tint.there > 4));
            if ground.is_none() && line.is_none() { continue; }
            let mut part = Part::of(&form.path, to, ground, line);
            let ends = headed(&mut part, dress.ends);
            self.parts.push(part);
            self.parts.extend(ends);
        }
    }
    // Words in a shape that `to` puts on the page, in this part of it.
    fn worded(&mut self, words: String, within: [f64; 4], to: &Matrix, body: &Body, ink: Option<[u8; 3]>) {
        if plain(&words, 200).trim().is_empty() && !["<w:drawing", "<w:pict", "<w:object"].iter().any(|sign| words.contains(sign)) { return; }
        if self.inner.len() >= MOST { self.whole = false; return; }
        let ((x, y), [mut wide, mut high], _, mut turn) = placed(to, within);
        let quarters = |turn: f64| mind::outline::floor(turn / 90.0 + 0.5) as i64;
        // Of a shape that lies on its side words that do not are as wide as that is high.
        if body.upright { if quarters(turn) % 2 != 0 { core::mem::swap(&mut wide, &mut high); } turn = 0.0; }
        let mut room = body.room;
        // The room is that of the shape's sides, whichever way the words go.
        for _ in 0..quarters(body.turn).rem_euclid(4) { room.rotate_left(1); }
        if quarters(body.turn) % 2 != 0 { core::mem::swap(&mut wide, &mut high); }
        let (wide, high) = (held(wide).max(1), held(high).max(1));
        // What is behind their middle is behind them.
        let ground = self.parts.iter().rev().find(|part| part.ground.is_some_and(|ground| ground.there > 127) && part.behind(x, y)).and_then(|part| part.ground).map(|ground| ground.ink);
        let walls = Walls { lines: [NONE; 4], ground: Ground::Bare, stand: body.stand, high: High::Own, room: room.map(|room| tenths(room as f32).min(WIDEST)) };
        self.words.push((self.inner.len(), Raw { words, walls, ink }));
        self.inner.push(Inner { after: self.parts.len(), what: Inside::Words(Words { of: Rc::default(), id: 0, place: [held(x) - wide / 2, held(y) - high / 2, wide, high], turn: turned((turn + body.turn) as f32), long: body.long, ground }) });
    }
    // A picture of the file by the name of its relation, in this part of what `to` puts on the page.
    fn pictured(&mut self, id: Option<&str>, within: [f64; 4], to: &Matrix, cut: [i16; 4]) {
        let from = id.and_then(|id| self.leads.get(id)).filter(|lead| !lead.outside).map(|lead| lead.to.as_str()).unwrap_or("");
        // SVG and TIFF are not drawn.
        let known = from.rsplit('.').next().is_some_and(|kind| ["png", "jpg", "jpeg", "jpe", "jfif", "gif", "bmp", "webp", "emf", "wmf"].iter().any(|one| kind.eq_ignore_ascii_case(one)));
        if !known || self.inner.len() >= MOST { self.whole = false; return; }
        let ((x, y), [wide, high], mirrored, turn) = placed(to, within);
        let (wide, high) = (held(wide).max(1), held(high).max(1));
        self.inner.push(Inner { after: self.parts.len(), what: Inside::Picture { from: from.into(), place: [held(x) - wide / 2, held(y) - high / 2, wide, high], pose: Pose { cut, mirrored, turn: turned(turn as f32), ..Pose::default() } } });
    }

    // --- The newer way ---

    fn newer(&mut self, raw: &str, data: &str, paper: &Paper) -> Option<Figure> {
        let hidden = hidden(raw, "wp:docPr");
        let (name, whole) = children(data).into_iter().find(|(name, _)| hidden || matches!(bare(name), "wsp" | "wgp" | "wpc" | "lockedCanvas" | "chart"))?;
        let extent = find(raw, "wp:extent").and_then(|found| { let tag = first(&raw[found.tag])?; Some((number(&tag, "cx")?, number(&tag, "cy")?)) });
        let own = moved(whole);
        let (wide, high) = extent.unwrap_or((own.wide, own.high));
        if !(0.0..1e9).contains(&wide) || !(0.0..1e9).contains(&high) { return None; }
        // What it says of a place of its own holds for nothing: it stands where the page has it.
        let place = Place { x: 0.0, y: 0.0, wide, high, ..own };
        let pose = place.pose();
        let (across, down) = pose.around((wide as f32, high as f32));
        let (across, down) = (f64::from(across), f64::from(down));
        let to = Place { x: (across - wide) / 2.0, y: (down - high) / 2.0, ..place };
        let scale = Matrix::scaled(f64::from(POINT) / POINTS, f64::from(POINT) / POINTS);
        if !hidden { self.one(name, whole, Some(to), &scale, None, 0); }
        let site = find(raw, "wp:anchor").and_then(|_| site(raw, paper, &pose).or(Some(crate::site::Site::LEFT))).map(|site| free(site, hidden));
        Some(Figure { wide: held(across * f64::from(POINT) / POINTS), high: held(down * f64::from(POINT) / POINTS), site, ..Figure::default() })
    }
    // `place`: where it stands, if that is not what it says itself; `group`: the ground of the group it is in.
    fn one(&mut self, name: &str, raw: &str, place: Option<Place>, to: &Matrix, group: Option<Tint>, deep: usize) {
        if deep > DEEP { self.whole = false; return; }
        if children(inside(raw)).iter().any(|(name, own)| match bare(name) { "cNvPr" => hidden(own, name), "nvSpPr" | "nvGrpSpPr" | "nvPicPr" | "nvCxnSpPr" => children(inside(own)).iter().any(|(name, own)| bare(name) == "cNvPr" && hidden(own, name)), _ => false }) { return; }
        let place = place.unwrap_or_else(|| moved(raw));
        // What another program drew has the names of the drawing language itself, with the same parts in them.
        match bare(name) {
            "wsp" | "sp" | "cxnSp" => self.shape(raw, &place, to, group),
            "wgp" | "grpSp" | "lockedCanvas" => {
                let parts = children(inside(raw));
                let own = parts.iter().find(|(name, _)| bare(name) == "grpSpPr").map_or("", |(_, whole)| *whole);
                let group = children(inside(own)).into_iter().find_map(|(name, whole)| self.fill(name, whole, None, group)).unwrap_or(group);
                // What stands in it is said in lengths of its own.
                let side = |tag: &str, names: [&str; 2]| find(own, tag).and_then(|found| { let tag = first(&own[found.tag])?; Some((number(&tag, names[0])?, number(&tag, names[1])?)) });
                let (x, y) = side("a:chOff", ["x", "y"]).unwrap_or_default();
                let (wide, high) = side("a:chExt", ["cx", "cy"]).unwrap_or((place.wide, place.high));
                let part = |of: f64, by: f64| if by.abs() > 0.0 { of / by } else { 1.0 };
                let within = Matrix::moved(-x, -y).then(&Matrix::scaled(part(place.wide, wide), part(place.high, high))).then(&place.matrix()).then(to);
                // What another program drew is there as a whole: its words are made smaller with it.
                if bare(name) == "lockedCanvas" { let [a, b, ..] = within.0; self.part = (sqrt(a * a + b * b) * POINTS / f64::from(POINT)).clamp(0.01, 100.0); }
                for (name, whole) in parts { if !matches!(bare(name), "grpSpPr" | "nvGrpSpPr" | "cNvPr" | "cNvGrpSpPr" | "extLst") { self.one(name, whole, None, &within, group, deep + 1); } }
            }
            "wpc" => {
                for (name, whole) in children(inside(raw)) {
                    let sheet = |ground, line| Dress { ground, line, ..Dress::default() };
                    let mut path = mind::outline::Path::default();
                    path.rectangle(0.0, 0.0, place.wide, place.high);
                    let form = [Form { path, ground: Some(0), line: true }];
                    match name {
                        "wpc:bg" => { let ground = children(inside(whole)).into_iter().find_map(|(name, whole)| self.fill(name, whole, None, None)).flatten(); self.draw(&form, &place.matrix().then(to), &sheet(ground, None)); }
                        "wpc:whole" => { let line = find(whole, "a:ln").and_then(|found| self.line(&whole[found.whole], "", None).0); self.draw(&form, &place.matrix().then(to), &sheet(None, line)); }
                        "wpc:extLst" => {}
                        _ => self.one(name, whole, None, &place.matrix().then(to), None, deep + 1),
                    }
                }
            }
            "graphicFrame" => match find(raw, "a:graphicData") {
                Some(found) => { let place = framed(raw); for (name, whole) in children(&raw[found.inside]) { self.one(name, whole, Some(place), to, group, deep + 1); } }
                None => self.whole = false,
            },
            "chart" => self.chart(raw, &place, to),
            "AlternateContent" => match find(raw, "mc:Choice") { Some(found) => for (name, whole) in children(&raw[found.inside]) { self.one(name, whole, None, to, group, deep + 1); }, None => self.whole = false },
            "pic" => {
                let own = children(inside(raw)).into_iter().find(|(name, _)| bare(name) == "spPr").map_or("", |(_, whole)| whole);
                let (says, to) = (children(inside(own)), place.matrix().then(to));
                let ground = says.iter().find_map(|(name, whole)| self.fill(name, whole, None, group)).flatten();
                let (line, _) = self.line(says.iter().find(|(name, _)| *name == "a:ln").map_or("", |(_, whole)| *whole), "", None);
                let form = says.iter().find(|(name, _)| *name == "a:prstGeom").and_then(|(_, form)| preset(form, place.wide, place.high)).or_else(|| forms::named("rect", &[], place.wide, place.high)).map_or(Vec::new(), |(forms, _)| forms);
                // It is drawn with all of its corners.
                if says.iter().any(|(name, form)| *name == "a:custGeom" || *name == "a:prstGeom" && first(form).is_some_and(|tag| said(&tag, "prst") != Some("rect"))) { self.whole = false; }
                self.draw(&form, &to, &Dress { ground, ..Dress::default() });
                self.pictured(find(raw, "a:blip").and_then(|found| first(&raw[found.tag])).as_ref().and_then(|tag| said(tag, "embed")), [0.0, 0.0, place.wide, place.high], &to, super::reading::posed(raw).cut);
                self.draw(&form, &to, &Dress { line, ..Dress::default() });
            }
            // A chart, what was written by hand.
            _ => self.whole = false,
        }
    }
    fn shape(&mut self, raw: &str, place: &Place, to: &Matrix, group: Option<Tint>) {
        let parts = children(inside(raw));
        let part = |name: &str| parts.iter().find(|(other, _)| bare(other) == name).map_or("", |(_, whole)| *whole);
        let says = children(inside(part("spPr")));
        // What the theme has for it by a number, in a colour of its own; the number 0 says that there is none.
        let style = children(inside(part("style")));
        let by = |name: &str| style.iter().find(|(other, _)| *other == name).and_then(|(_, whole)| Some((said(&first(whole)?, "idx")?.parse::<usize>().ok()?.checked_sub(1)?, ink(inside(whole), self.theme, None))));
        let (ground, line) = (by("a:fillRef"), by("a:lnRef"));
        let (theme, tinted) = (self.theme, |own: Option<_>| own.map(Tint::whole));
        let ground = match says.iter().find_map(|(name, whole)| self.fill(name, whole, None, group)) { Some(ground) => ground, None => ground.and_then(|(nth, own)| match theme.fills.get(nth) { Some(whole) => self.fill(names(whole), whole, own, group).flatten(), None => tinted(own) }) };
        let under = line.map(|(nth, own)| (theme.lines.get(nth).map_or("", |line| line.as_str()), own));
        let (line, ends) = self.line(says.iter().find(|(name, _)| *name == "a:ln").map_or("", |(_, whole)| *whole), under.map_or("", |(whole, _)| whole), under.and_then(|(_, own)| own));
        let dress = Dress { ground, line, ends };
        let (to, mut within) = (place.matrix().then(to), [0.0, 0.0, place.wide, place.high]);
        if let Some((name, form)) = says.iter().find(|(name, _)| matches!(*name, "a:prstGeom" | "a:custGeom")) {
            let known = if *name == "a:custGeom" { Some(forms::own(form, place.wide, place.high)) } else { preset(form, place.wide, place.high) };
            // A picture for a ground is one that fills straight sides.
            let filled = says.iter().find(|(name, _)| *name == "a:blipFill").map(|(_, whole)| *whole);
            let straight = filled.is_some_and(|whole| find(whole, "a:stretch").is_some()) && first(form).is_some_and(|tag| said(&tag, "prst") == Some("rect"));
            if filled.is_some() && !straight { self.whole = false; }
            if let Some(whole) = filled.filter(|_| straight) { self.pictured(find(whole, "a:blip").and_then(|found| first(&whole[found.tag])).as_ref().and_then(|tag| said(tag, "embed")), within, &to, [0; 4]); }
            match known { Some((forms, words)) => { within = words; self.draw(&forms, &to, &dress); } None => self.whole = false }
        }
        let ink = style.iter().find(|(name, _)| *name == "a:fontRef").and_then(|(_, whole)| ink(inside(whole), self.theme, None)).filter(|ink| *ink != [0; 3]);
        let body = |raw: &str| {
            let tag = first(raw);
            let says = |name: &str| tag.as_ref().and_then(|tag| said(tag, name));
            let room = |name: &str, usual: f32| says(name).and_then(|room| room.parse().ok()).unwrap_or(f64::from(usual));
            let turn = match says("vert") { Some("vert" | "eaVert") => 90.0, Some("vert270") => 270.0, _ => 0.0 };
            Body {
                room: [room("tIns", ROOM[0]), room("rIns", ROOM[1]), room("bIns", ROOM[2]), room("lIns", ROOM[3])],
                stand: match says("anchor") { Some("ctr" | "just" | "dist") => Stand::Middle, Some("b") => Stand::Bottom, _ => Stand::Top },
                turn: turn + says("rot").and_then(|turn| turn.parse::<f64>().ok()).unwrap_or(0.0) / 60_000.0, upright: yes(says("upright")), long: says("wrap") == Some("none"),
            }
        };
        if let Some(found) = find(part("txbx"), "w:txbxContent") { self.worded(part("txbx")[found.inside].into(), within, &to, &body(part("bodyPr")), ink); }
        // In a canvas of another program's it is in one more element than over a chart.
        let told = match part("txBody") { "" => find(part("txSp"), "a:txBody").map(|found| &part("txSp")[found.whole]), raw => Some(raw) };
        if let Some(raw) = told { let own = body(find(raw, "a:bodyPr").map_or("", |found| &raw[found.whole])); self.worded(inner::told(raw, self.theme, self.part as f32), within, &to, &Body { room: own.room.map(|room| room * self.part), ..own }, ink); }
        if !part("linkedTxbx").is_empty() { self.whole = false; }
    }
    fn fill(&self, name: &str, whole: &str, own: Option<[u8; 3]>, group: Option<Tint>) -> Option<Option<Tint>> { fill(self.theme, name, whole, own, group) }
    fn line(&self, raw: &str, under: &str, own: Option<[u8; 3]>) -> (Option<Line>, [Option<(Head, u8, u8)>; 2]) { line(self.theme, raw, under, own) }
    // A chart by the name of its relation: its outlines, its words in the lines they are in, and what was drawn over it.
    fn chart(&mut self, raw: &str, place: &Place, to: &Matrix) {
        let read = |path: &str| self.files.read(path).ok()?.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let Some(lead) = first(raw).and_then(|tag| self.leads.get(said(&tag, "id")?)).filter(|lead| !lead.outside) else { self.whole = false; return };
        let Some((chart, whole, shapes)) = read(&lead.to).and_then(|text| charts::read(&text, self.theme)) else { self.whole = false; return };
        let leads = |path: &str| read(&package::related(path)).map_or_else(Relations::new, |text| package::relations(&text, path));
        let shapes = shapes.map(|id| leads(&lead.to).remove(&id).and_then(|lead| Some((read(&lead.to)?, leads(&lead.to)))));
        self.whole &= whole;
        self.marks(&chart, place, to);
        match shapes { None => {} Some(None) => self.whole = false, Some(Some((text, leads))) => self.over(&text, &leads, place, to) }
    }
    // What was drawn over a chart; where each thing is, is said in parts of that.
    fn over(&mut self, text: &str, leads: &Relations, place: &Place, to: &Matrix) {
        let mut own = Easel { leads, parts: Vec::new(), inner: Vec::new(), words: Vec::new(), ..*self };
        for (name, anchor) in children(find(text, "c:userShapes").map_or("", |found| &text[found.inside])) {
            let two = |tag: &str, names: [&str; 2]| children(inside(anchor)).into_iter().find(|(name, _)| bare(name) == tag).and_then(|(_, whole)| { let all = children(inside(whole)); let [x, y] = names.map(|name| all.iter().find(|(other, _)| bare(other) == name).and_then(|(_, whole)| inside(whole).trim().parse::<f64>().ok())); Some((x?, y?)) });
            let Some((x, y)) = two("from", ["x", "y"]).map(|(x, y)| (x * place.wide, y * place.high)) else { continue };
            let end = if bare(name) == "absSizeAnchor" {
                children(inside(anchor)).into_iter().find(|(name, _)| bare(name) == "ext").and_then(|(_, whole)| first(whole)).and_then(|tag| Some((x + number(&tag, "cx")?, y + number(&tag, "cy")?)))
            } else { two("to", ["x", "y"]).map(|(x, y)| (x * place.wide, y * place.high)) };
            let Some((right, bottom)) = end else { own.whole = false; continue };
            for (name, whole) in children(inside(anchor)) {
                if matches!(bare(name), "from" | "to" | "ext") { continue; }
                let (own_place, mut wide, mut high) = (moved(whole), (right - x).max(0.0), (bottom - y).max(0.0));
                let middle = (x + wide / 2.0, y + high / 2.0);
                // Of one that lies on its side it is said where it is once it does.
                if mind::outline::floor(own_place.turn / 90.0 + 0.5) as i64 % 2 != 0 { core::mem::swap(&mut wide, &mut high); }
                own.one(name, whole, Some(Place { x: middle.0 - wide / 2.0, y: middle.1 - high / 2.0, wide, high, ..own_place }), &place.matrix().then(to), None, 1);
            }
        }
        let (parts, inner) = (self.parts.len(), self.inner.len());
        let Easel { parts: drawn, inner: within, words, whole, .. } = own;
        self.parts.extend(drawn);
        self.inner.extend(within.into_iter().map(|one| Inner { after: one.after + parts, ..one }));
        self.words.extend(words.into_iter().map(|(at, raw)| (at + inner, raw)));
        self.whole = whole;
    }
    fn marks(&mut self, chart: &crate::office::charts::Chart, place: &Place, to: &Matrix) {
        let to = Matrix::scaled(POINTS, POINTS).then(&place.matrix()).then(to);
        for mark in crate::office::charts::drawn(chart, place.wide / POINTS, place.high / POINTS) {
            if self.parts.len().max(self.inner.len()) >= MOST { self.whole = false; return; }
            match mark {
                Mark::Shape { path, look } => {
                    self.parts.push(Part::of(&path, &to, look.ground.filter(|tint| tint.there > 4), look.line.filter(|line| line.tint.there > 4)));
                }
                Mark::Words { words, middle: (x, y), room: (wide, high), turn, side } => {
                    let (sin, cos) = if turn == 0.0 { (0.0, 1.0) } else { let turn = turn * core::f64::consts::PI / 180.0; (sin(turn), cos(turn)) };
                    let to = Matrix([cos, sin, -sin, cos, x, y]).then(&to);
                    let body = Body { room: [0.0; 4], stand: Stand::Middle, long: true, ..Body::default() };
                    self.worded(inner::lines(&words, side), [-wide / 2.0, -high / 2.0, wide / 2.0, high / 2.0], &to, &body, None);
                }
            }
        }
    }

    // --- The older way ---

    fn older(&mut self, raw: &str, paper: &Paper) -> Option<Figure> {
        // Of what another program made there is a picture for those that do not know it.
        let object = names(raw) == "w:object";
        if !object && names(raw) != "w:pict" || object && find(raw, "v:imagedata").is_none() { return None; }
        let mut all = children(inside(raw)).into_iter().filter(|(name, _)| name.starts_with("v:") && *name != "v:shapetype");
        let (name, whole) = all.next()?;
        if all.next().is_some() { self.whole = false; }
        let tag = first(whole)?;
        let mut style = owned(&tag, "style");
        if yes(said(&tag, "hr")) { return self.ruled(&tag, &style, paper); }
        let mut place = Place::default();
        if let Some([x, y, wide, high]) = through(name, &tag, &|one| f64::from(length(one) * EMUS)) {
            // Where it stands is where its points are.
            style = format!("margin-left:{}pt;margin-top:{}pt;{style}", x / POINTS, y / POINTS);
            (place.wide, place.high) = (wide, high);
        } else {
            let side = |name: &str| told(&style, name).map_or(0.0, |side| f64::from(length(side) * EMUS));
            (place.wide, place.high) = (side("width"), side("height"));
            if object && place.wide * place.high == 0.0 { if let Some(tag) = first(raw) { let side = |name| said(&tag, name).and_then(|side| side.parse::<f64>().ok()).unwrap_or(0.0) * POINTS / 20.0; (place.wide, place.high) = (side("dxaOrig"), side("dyaOrig")); } }
        }
        let sides = (place.wide as f32 / EMUS, place.high as f32 / EMUS);
        if !(0.0..1e9).contains(&place.wide) || !(0.0..1e9).contains(&place.high) { return None; }
        (place.mirrored, place.turn) = posed(&style);
        let pose = place.pose();
        let (across, down) = pose.around((place.wide as f32, place.high as f32));
        let (across, down) = (f64::from(across), f64::from(down));
        (place.x, place.y) = ((across - place.wide) / 2.0, (down - place.high) / 2.0);
        self.old(name, whole, &place, &Matrix::scaled(f64::from(POINT) / POINTS, f64::from(POINT) / POINTS), 0);
        Some(Figure { wide: held(across * f64::from(POINT) / POINTS), high: held(down * f64::from(POINT) / POINTS), site: stands(whole, &style, sides, paper, &pose).or_else(|| (told(&style, "position") == Some("absolute")).then_some(crate::site::Site::LEFT)).map(|site| free(site, unseen(&style))), ..Figure::default() })
    }
    // A line across the text.
    fn ruled(&mut self, tag: &Tag, style: &str, paper: &Paper) -> Option<Figure> {
        let text = f64::from(paper.text() * 72.0);
        let part = said(tag, "hrpct").and_then(|part| part.parse::<f64>().ok()).filter(|part| *part > 0.0);
        let own = told(style, "width").map_or(0.0, |wide| f64::from(length(wide) * 72.0));
        let wide = match part { Some(part) => text * part / 1000.0, None if own > 0.0 => own, None => text }.min(text);
        let high = f64::from(told(style, "height").map_or(1.5, |high| length(high) * 72.0)).clamp(0.25, 100.0);
        let ink = said(tag, "fillcolor").and_then(colour).unwrap_or(if yes(said(tag, "hrnoshade")) { [0; 3] } else { [0xA0; 3] });
        let mut path = mind::outline::Path::default();
        // It has a line of the text of its own, and says where it is on it.
        let left = match said(tag, "hralign") { Some("center") => (text - wide) / 2.0, Some("right") => text - wide, _ => 0.0 };
        path.rectangle(left, 0.0, wide, high);
        let point = f64::from(POINT);
        self.parts.push(Part::of(&path, &Matrix::scaled(point, point), Some(Tint::whole(ink)), None));
        Some(Figure { wide: held(text * point), high: held(high * point), ..Figure::default() })
    }
    fn old(&mut self, name: &str, raw: &str, place: &Place, to: &Matrix, deep: usize) {
        if deep > DEEP { self.whole = false; return; }
        let Some(tag) = first(raw).filter(|tag| !unseen(&owned(tag, "style"))) else { return };
        let to = place.matrix().then(to);
        if name == "v:group" {
            let two = |name: &str| said(&tag, name).map(|both| pair(both)).filter(|both| both.0 != 0.0 || both.1 != 0.0);
            let ((wide, high), (x, y)) = (two("coordsize").unwrap_or((1000.0, 1000.0)), two("coordorigin").unwrap_or_default());
            let part = |of: f64, by: f64| if by.abs() > 0.0 { of / by } else { 1.0 };
            let within = Matrix::moved(-x, -y).then(&Matrix::scaled(part(place.wide, wide), part(place.high, high))).then(&to);
            for (name, whole) in children(inside(raw)) {
                if matches!(name, "v:shapetype" | "w10:wrap" | "o:lock" | "o:diagram" | "w10:anchorlock") { continue; }
                let Some(tag) = first(whole).filter(|_| name.starts_with("v:")) else { self.whole = false; continue };
                let style = owned(&tag, "style");
                let (mirrored, turn) = posed(&style);
                // In a group lengths are its own units.
                let side = |name: &str| told(&style, name).map_or(0.0, plainly);
                let [x, y, wide, high] = through(name, &tag, &plainly).unwrap_or([side("left"), side("top"), side("width"), side("height")]);
                self.old(name, whole, &Place { x, y, wide, high, mirrored, turn }, &within, deep + 1);
            }
            return;
        }
        let kind = said(&tag, "type").map(|kind| kind.trim_start_matches('#'));
        let of = kind.and_then(|kind| self.kinds.all.get(kind).copied()).unwrap_or("");
        let of_tag = first(of);
        // Said by the shape, or else by its kind.
        let says = |name: &str| said(&tag, name).or_else(|| said(of_tag.as_ref()?, name));
        let (inner, outer) = (children(inside(raw)), children(inside(of)));
        let part = |name: &str| [&inner, &outer].into_iter().find_map(|parts| parts.iter().find(|(other, _)| *other == name).and_then(|(_, whole)| first(whole)));
        if inner.iter().any(|(name, _)| *name == "v:textpath") { self.whole = false; }
        // Letters along a line are none of this yet.
        if inner.iter().any(|(name, whole)| *name == "v:textpath" && !no(first(whole).as_ref().and_then(|tag| said(tag, "on")))) { return; }
        let (behind, around, way) = (part("v:fill"), part("v:stroke"), part("v:path"));
        let of = |tag: &Option<Tag>, name: &str| tag.as_ref().and_then(|tag| said(tag, name).map(String::from));
        let share = |tag: &Option<Tag>| of(tag, "opacity").map_or(255, |part| there(match part.strip_suffix('f') { Some(parts) => parts.parse::<f32>().unwrap_or(65_536.0) / 65_536.0, None => match part.strip_suffix('%') { Some(part) => part.parse::<f32>().unwrap_or(100.0) / 100.0, None => part.parse().unwrap_or(1.0) } }));
        let ink = says("fillcolor").and_then(colour).unwrap_or([0xFF; 3]);
        let ground = if no(says("filled")) || no(of(&behind, "on").as_deref()) { None } else {
            let there = share(&behind);
            let own = Tint { ink, there };
            match of(&behind, "type").as_deref() {
                Some("gradient" | "gradientRadial" | "gradientradial" | "pattern") => mean(&[own, of(&behind, "color2").and_then(|ink| colour(&ink)).map_or(own, |ink| Tint { ink, there })]),
                Some("frame" | "tile") => { self.whole = false; None }
                _ => Some(own),
            }
        };
        let line = (!no(says("stroked")) && !no(of(&around, "on").as_deref())).then(|| Line {
            tint: Tint { ink: says("strokecolor").and_then(colour).unwrap_or([0; 3]), there: share(&around) },
            thick: says("strokeweight").map_or(thick(9525.0), |wide| thick(f64::from(length(wide) * EMUS))),
            dash: of(&around, "dashstyle").map_or(0, |kind| dashed(&kind)),
            round: of(&around, "endcap").as_deref() == Some("round"),
            sharp: of(&around, "joinstyle").as_deref() == Some("miter"),
        });
        let ends = ["start", "end"].map(|end| {
            let head = match of(&around, &format!("{end}arrow"))?.as_str() { "block" => Head::Triangle, "classic" => Head::Stealth, "diamond" => Head::Diamond, "oval" => Head::Oval, "open" => Head::Open, _ => return None };
            let size = |name: &str| match of(&around, &format!("{end}arrow{name}")).as_deref() { Some("narrow" | "short") => 2, Some("wide" | "long") => 5, _ => 3 };
            Some((head, size("width"), size("length")))
        });
        let dress = Dress { ground: ground.filter(|_| !no(of(&way, "fillok").as_deref())), line: line.filter(|_| !no(of(&way, "strokeok").as_deref())), ends };
        let one = |path| alloc::vec![Form { path, ground: Some(0), line: true }];
        let mut within = [0.0, 0.0, place.wide, place.high];
        let mut usual = |name: &str, own: &[(String, f64)]| forms::named(name, own, place.wide, place.high).map(|(forms, words)| { within = words; forms });
        let forms = match name {
            "v:rect" | "v:image" => usual("rect", &[]),
            "v:oval" => usual("ellipse", &[]),
            "v:roundrect" => { let part = says("arcsize").map_or(0.2, |size| match size.strip_suffix('f') { Some(parts) => parts.parse().unwrap_or(0.0) / 65_536.0, None => match size.strip_suffix('%') { Some(part) => part.parse().unwrap_or(0.0) / 100.0, None => size.parse().unwrap_or(0.0) } }); usual("roundRect", &[("adj".into(), part * 100_000.0)]) }
            "v:line" | "v:polyline" | "v:curve" => {
                let mut path = mind::outline::Path::default();
                let far = |one: &str| if deep == 0 { f64::from(length(one) * EMUS) } else { plainly(one) };
                let points = points(name, &tag, &far);
                let (x, y) = points.iter().fold((f64::MAX, f64::MAX), |least, one| (least.0.min(one.0), least.1.min(one.1)));
                let points: Vec<_> = points.into_iter().map(|one| (one.0 - x, one.1 - y)).collect();
                match (name, points.as_slice()) { ("v:curve", &[a, b, c, d]) => { path.move_to(a.0, a.1); path.curve_to([b.0, b.1, c.0, c.1, d.0, d.1]); } (_, all) => for (nth, one) in all.iter().enumerate() { if nth == 0 { path.move_to(one.0, one.1); } else { path.line_to(one.0, one.1); } } }
                if name == "v:polyline" && points.len() > 2 && points[0] == points[points.len() - 1] { path.close(); }
                Some(alloc::vec![Form { path, ground: (name != "v:line").then_some(0), line: true }])
            }
            "v:arc" => {
                let turn = |name: &str, usual: f64| says(name).map_or(usual, degrees);
                let (from, to) = (turn("startangle", 0.0).max(-720.0), turn("endangle", 90.0));
                let mut path = mind::outline::Path::default();
                let (a, by) = ((from - 90.0) * core::f64::consts::PI / 180.0, (to - from) * core::f64::consts::PI / 180.0);
                path.move_to(place.wide / 2.0 * (1.0 + cos(a)), place.high / 2.0 * (1.0 + sin(a)));
                path.arc([place.wide / 2.0, place.high / 2.0], a, by);
                Some(one(path))
            }
            "v:shape" => match says("path").filter(|path| !path.is_empty()) {
                Some(path) => {
                    let kind = Kind { path, formulas: [&inner, &outer].into_iter().find_map(|parts| parts.iter().find(|(name, _)| *name == "v:formulas")).map_or("", |(_, whole)| *whole), own: said(&tag, "adj").unwrap_or(""), usual: of_tag.as_ref().and_then(|tag| said(tag, "adj")).unwrap_or(""), size: says("coordsize").map(pair).filter(|size| size.0 > 0.0 && size.1 > 0.0).unwrap_or((1000.0, 1000.0)), origin: says("coordorigin").map(pair).unwrap_or_default() };
                    Some(kind.forms(place.wide, place.high))
                }
                None => kind.and_then(numbered).and_then(|name| usual(name, &[])),
            },
            _ => None,
        };
        let picture = inner.iter().find(|(name, _)| *name == "v:imagedata").and_then(|(_, whole)| first(whole));
        let drawn = |ground, line| Dress { ground, line, ends };
        let forms = forms.or_else(|| picture.as_ref().and_then(|_| usual("rect", &[])));
        match forms {
            // A picture is between its ground and its line, of which it has none if nothing is said.
            Some(forms) if picture.is_some() => {
                self.draw(&forms, &to, &drawn(dress.ground.filter(|_| yes(says("filled"))), None));
                self.pictured(picture.as_ref().and_then(|tag| said(tag, "id")), [0.0, 0.0, place.wide, place.high], &to, super::reading::posed(&format!("<w:pict>{raw}</w:pict>")).cut);
                self.draw(&forms, &to, &drawn(None, dress.line.filter(|_| yes(says("stroked")))));
            }
            Some(forms) => self.draw(&forms, &to, &dress),
            None => self.whole = false,
        }
        let Some((_, whole)) = inner.iter().find(|(name, _)| *name == "v:textbox") else { return };
        let Some(found) = find(whole, "w:txbxContent") else { if !plain(whole, 200).trim().is_empty() { self.whole = false; } return };
        let own = first(whole);
        let its = own.as_ref().map_or(String::new(), |tag| owned(tag, "style"));
        let mut room = own.as_ref().and_then(|tag| said(tag, "inset")).unwrap_or("").split(',').map(|one| Some(one.trim()).filter(|one| !one.is_empty()).map(|one| f64::from(length(one) * EMUS)));
        let [left, above, right, below] = [3, 0, 1, 2].map(|side| room.next().flatten().unwrap_or(f64::from(ROOM[side])));
        let style = says("style").unwrap_or("");
        let body = Body {
            room: [above, right, below, left],
            stand: match told(style, "v-text-anchor") { Some(at) if at.starts_with("middle") => Stand::Middle, Some(at) if at.starts_with("bottom") => Stand::Bottom, _ => Stand::Top },
            turn: if told(&its, "layout-flow").is_some_and(|flow| flow.starts_with("vertical")) { if told(&its, "mso-layout-flow-alt") == Some("bottom-to-top") { 270.0 } else { 90.0 } } else { 0.0 },
            // Before the newer way was there words did not turn with their shape, and what Word makes of such a shape says so.
            upright: true, long: told(style, "mso-wrap-style") == Some("none"),
        };
        self.worded(whole[found.inside].into(), within, &to, &body, None);
    }
}

/// A form that has a name, with its numbers.
fn preset(raw: &str, wide: f64, high: f64) -> Option<(Vec<Form>, [f64; 4])> {
    let own: Vec<(String, f64)> = find(raw, "a:avLst").map_or(Vec::new(), |found| children(&raw[found.inside]).into_iter().filter_map(|(_, guide)| { let tag = first(guide)?; Some((owned(&tag, "name"), said(&tag, "fmla")?.trim().strip_prefix("val")?.trim().parse().ok()?)) }).collect());
    forms::named(said(&first(raw)?, "prst")?, &own, wide, high)
}
/// What a shape or a group says of where it stands.
fn moved(raw: &str) -> Place {
    let own = children(inside(raw)).into_iter().find(|(name, _)| matches!(bare(name), "spPr" | "grpSpPr")).map_or("", |(_, whole)| whole);
    let Some(found) = find(own, "a:xfrm") else { return Place::default() };
    let raw = &own[found.whole];
    let two = |tag: &str, names: [&str; 2]| find(raw, tag).and_then(|found| { let tag = first(&raw[found.tag])?; Some((number(&tag, names[0])?, number(&tag, names[1])?)) }).unwrap_or_default();
    let ((x, y), (wide, high), tag) = (two("a:off", ["x", "y"]), two("a:ext", ["cx", "cy"]), first(raw));
    let on = |name: &str| yes(tag.as_ref().and_then(|tag| said(tag, name)));
    Place { x, y, wide, high, mirrored: [on("flipH"), on("flipV")], turn: tag.as_ref().and_then(|tag| number(tag, "rot")).unwrap_or(0.0) / 60_000.0 }
}
// Outer none: it says nothing of a ground; inner: there is none.
pub(super) fn fill(theme: &Theme, name: &str, whole: &str, own: Option<[u8; 3]>, group: Option<Tint>) -> Option<Option<Tint>> {
    let one = |whole: &str| tint(whole, theme, own).map(|(ink, part)| Tint { ink, there: there(part) });
    Some(match name {
        "a:solidFill" => one(inside(whole)),
        "a:gradFill" => mean(&find(whole, "a:gsLst").map_or(Vec::new(), |found| children(&whole[found.inside]).into_iter().filter_map(|(_, stop)| one(inside(stop))).collect::<Vec<_>>())),
        "a:pattFill" => mean(&children(inside(whole)).into_iter().filter_map(|(_, part)| one(inside(part))).collect::<Vec<_>>()),
        "a:grpFill" => group,
        "a:noFill" => None,
        "a:blipFill" => None,
        _ => return None,
    })
}
/// `under`: what the theme has for it, `own`: in this colour.
pub(super) fn line(theme: &Theme, raw: &str, under: &str, own: Option<[u8; 3]>) -> (Option<Line>, [Option<(Head, u8, u8)>; 2]) {
    let ways = [(raw, None), (under, own)].map(|(whole, own)| (first(whole), children(inside(whole)), own));
    let tint = ways.iter().find_map(|(_, parts, own)| parts.iter().find_map(|(name, whole)| fill(theme, name, whole, *own, None))).unwrap_or(own.map(Tint::whole));
    let Some(tint) = tint else { return (None, [None; 2]) };
    let says = |name: &str| ways.iter().find_map(|(tag, ..)| said(tag.as_ref()?, name));
    let part = |name: &str| ways.iter().find_map(|(_, parts, _)| parts.iter().find(|(other, _)| *other == name).and_then(|(_, whole)| first(whole)));
    let wide = says("w").and_then(|wide| wide.parse::<f64>().ok()).unwrap_or(9525.0);
    let dash = part("a:prstDash").and_then(|tag| said(&tag, "val").and_then(|kind| DASHES.iter().position(|(name, _)| *name == kind))).or_else(|| part("a:custDash").map(|_| 2)).unwrap_or(0) as u8;
    let line = Line { tint, thick: thick(wide), dash, round: says("cap") == Some("rnd"), sharp: part("a:miter").is_some() };
    (Some(line), ["a:headEnd", "a:tailEnd"].map(|name| {
        let tag = part(name)?;
        let head = match said(&tag, "type")? { "triangle" => Head::Triangle, "stealth" => Head::Stealth, "diamond" => Head::Diamond, "oval" => Head::Oval, "arrow" => Head::Open, _ => return None };
        let size = |name: &str| match said(&tag, name) { Some("sm") => 2, Some("lg") => 5, _ => 3 };
        Some((head, size("w"), size("len")))
    }))
}
/// Where a chart in a group stands: it says so in a way of its own.
fn framed(raw: &str) -> Place {
    let own = children(inside(raw)).into_iter().find(|(name, _)| bare(name) == "xfrm").map_or("", |(_, whole)| whole);
    let two = |tag: &str, names: [&str; 2]| find(own, tag).and_then(|found| { let tag = first(&own[found.tag])?; Some((number(&tag, names[0])?, number(&tag, names[1])?)) }).unwrap_or_default();
    let ((x, y), (wide, high)) = (two("a:off", ["x", "y"]), two("a:ext", ["cx", "cy"]));
    Place { x, y, wide, high, ..Place::default() }
}
/// How thick a line of so many units of drawings is on a page; one of none is as thin as can be seen.
pub(super) fn thick(units: f64) -> i32 { held(units.clamp(3175.0, 1_600.0 * POINTS) * f64::from(POINT) / POINTS) }

// --- What the older way says ---

fn colour(text: &str) -> Option<[u8; 3]> { named(text.split_whitespace().next()?) }
fn plainly(one: &str) -> f64 { let one = one.trim(); one.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').parse().ok().filter(|n: &f64| n.is_finite()).unwrap_or(0.0) }
fn pair(both: &str) -> (f64, f64) { let mut both = both.split(',').map(plainly); (both.next().unwrap_or(0.0), both.next().unwrap_or(0.0)) }
/// Degrees, or the 65536th parts of one.
fn degrees(text: &str) -> f64 { match text.trim().strip_suffix("fd") { Some(parts) => parts.parse().unwrap_or(0.0) / 65_536.0, None => plainly(text) } }
// How it is mirrored and turned; the turn of one that is mirrored is told the other way round, as Word's files say it in both ways.
fn posed(style: &str) -> ([bool; 2], f64) {
    let (flip, turn) = (told(style, "flip").unwrap_or(""), told(style, "rotation").map_or(0.0, degrees));
    let mirrored = [flip.contains('x'), flip.contains('y')];
    (mirrored, if mirrored[0] != mirrored[1] { -turn } else { turn })
}
fn dashed(name: &str) -> u8 {
    let name = match name { "1 1" | "shortdot" => "sysDot", "3 1" | "shortdash" => "sysDash", "3 1 1 1" | "shortdashdot" => "sysDashDot", "3 1 1 1 1 1" | "shortdashdotdot" => "sysDashDotDot", "longdash" | "longDash" => "lgDash", "dashdot" => "dashDot", "longdashdot" | "longDashDot" => "lgDashDot", "longdashdotdot" | "longDashDotDot" => "lgDashDotDot", "solid" => "solid", "dot" => "dot", _ => "dash" };
    DASHES.iter().position(|(other, _)| *other == name).unwrap_or(0) as u8
}
/// The points something is drawn through, which says these and not its sides.
fn points(name: &str, tag: &Tag, far: &dyn Fn(&str) -> f64) -> Vec<(f64, f64)> {
    let all: Cow<str> = match name {
        "v:line" => format!("{} {}", said(tag, "from").unwrap_or("0,0"), said(tag, "to").unwrap_or("10,10")).into(),
        "v:curve" => format!("{} {} {} {}", said(tag, "from").unwrap_or("0,0"), said(tag, "control1").unwrap_or("10,10"), said(tag, "control2").unwrap_or("20,0"), said(tag, "to").unwrap_or("30,20")).into(),
        "v:polyline" => said(tag, "points").unwrap_or("").into(),
        _ => return Vec::new(),
    };
    let numbers: Vec<f64> = all.split([' ', ',']).filter(|one| !one.is_empty()).map(far).collect();
    numbers.chunks_exact(2).take(MOST).map(|two| (two[0], two[1])).collect()
}
/// Where these stand and how large what they are in is.
fn through(name: &str, tag: &Tag, far: &dyn Fn(&str) -> f64) -> Option<[f64; 4]> {
    let all = points(name, tag, far);
    if all.is_empty() { return None; }
    let [x, y, right, bottom] = all.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |all, one| [all[0].min(one.0), all[1].min(one.1), all[2].max(one.0), all[3].max(one.1)]);
    Some([x, y, right - x, bottom - y])
}
/// The form of a kind that every program knows by its number, if the file does not say it.
fn numbered(kind: &str) -> Option<&'static str> {
    Some(match kind.strip_prefix("_x0000_t")?.parse::<u16>().ok()? {
        1 | 202 | 109 => "rect", 2 => "roundRect", 3 => "ellipse", 4 | 110 => "diamond", 5 => "triangle", 6 => "rtTriangle", 7 => "parallelogram", 9 => "hexagon", 10 => "octagon", 11 => "plus", 12 => "star5", 13 => "rightArrow", 15 => "homePlate", 16 => "cube", 19 => "arc", 20 | 32 => "line", 22 => "can", 23 => "donut",
        33 => "bentConnector2", 34 => "bentConnector3", 35 => "bentConnector4", 36 => "bentConnector5", 37 => "curvedConnector2", 38 => "curvedConnector3", 39 => "curvedConnector4", 40 => "curvedConnector5", 55 => "chevron", 58 => "star8", 59 => "star16", 60 => "star32", 65 => "foldedCorner", 66 => "leftArrow", 67 => "downArrow", 68 => "upArrow", 69 => "leftRightArrow", 70 => "upDownArrow",
        74 => "heart", 85 => "leftBracket", 86 => "rightBracket", 87 => "leftBrace", 88 => "rightBrace", 96 => "smileyFace", 116 => "flowChartTerminator", 117 => "flowChartPreparation", 176 => "flowChartAlternateProcess", 183 => "sun", 184 => "moon", 185 => "bracketPair", 186 => "bracePair", 187 => "star4", _ => return None,
    })
}

/// How the figures of a document that was read are drawn; `deep`: in how many others it is.
pub fn drawn(document: &mut Document, ways: &mut Ways, deep: usize) {
    let mut all: BTreeMap<usize, Vec<(Id, Figure, Vec<(usize, Raw)>)>> = BTreeMap::new();
    let faces: BTreeMap<Id, Id> = document.paragraphs.iter().flat_map(|paragraph| &paragraph.rich.runs).filter(|run| run.look.object != 0).map(|run| (run.look.object, run.look.face)).collect();
    for (index, thing) in document.things.iter().enumerate() {
        let Thing::Kept(kept) = thing else { continue };
        if kept.stands != Stands::Object || !["<w:drawing", "<w:pict", "<w:object", "<mc:AlternateContent"].iter().any(|name| kept.file.starts_with(name)) { continue; }
        let id = (index + 1) as Id;
        let part = document.originals.get(&id).and_then(|part| part.parse().ok()).filter(|part| *part < ways.around.relations.len()).unwrap_or(0);
        let Some((mut figure, words)) = figure(&kept.file, &document.source.paper_of(id, &kept.file), ways.files, ways.theme, &ways.kinds, &ways.around.relations[part]) else { continue };
        // Its run says how far it is moved up, in halves of a point.
        if figure.site.is_none() {
            let up = faces.get(&id).and_then(|face| if let Some(Thing::Style(raw)) = document.get(*face) { let own = find(raw, "w:position")?; said(&first(&raw[own.whole])?, "val")?.parse::<f64>().ok() } else { None });
            figure.lower = held(-up.unwrap_or(0.0) * f64::from(POINT) / 2.0).clamp(-figure.high, figure.high);
        }
        // The words of a part are one document for all of its shapes.
        all.entry(part).or_default().push((id, figure, words));
    }
    for (part, mut all) in all {
        let words: Vec<&Raw> = all.iter().flat_map(|(.., words)| words).map(|(_, raw)| raw).collect();
        let read = if words.is_empty() { None } else { ways.read(&words, part, deep + 1) };
        let mut nth = 0;
        for (_, figure, words) in &mut all {
            for (at, _) in words.iter() {
                if let Inside::Words(words) = &mut figure.inner[*at].what { if let Some((of, Some(id))) = read.as_ref().map(|(of, ids)| (of, ids[nth])) { (words.of, words.id) = (of.clone(), id); } }
                nth += 1;
            }
            // Those that could not be read are not there.
            let count = figure.inner.len();
            figure.inner.retain(|one| !matches!(&one.what, Inside::Words(words) if words.id == 0));
            figure.whole &= figure.inner.len() == count;
        }
        for (id, figure, _) in all { if let Some(Thing::Kept(kept)) = document.things.get_mut(id as usize - 1) { kept.drawn = Some(Rc::new(figure)); } }
    }
}
