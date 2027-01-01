//! Boxes with words of a `.docx` file (000-APP-0383): a shape that stands at a place of its own, upright and with straight sides, in
//! the newer way of drawing (`wps:wsp`) or in the older one (`v:shape`). What else is said of one stays as it is.
use super::reading::{length, sides, site, styled, told, EMUS};
use super::writing::{holder, stood};
use crate::boxes::Boxed;
use crate::doc::{Document, Thing};
use crate::office::own::Inks;
use crate::office::xml::{children, find, first, inside, past};
use crate::office::colour;
use crate::paper::Paper;
use crate::pose::Pose;
use crate::site::Site;
use crate::walls::{Drawn, Ground, High, Stand, Stroke, Walls, ABOVE, BELOW, HIGH, LEFT, NONE, RIGHT, THICKEST, WIDEST};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::{owned, said};
use mind::xml::{Event, Reader, Tag};

/// The names of what a box is drawn with, which an element says itself: not all files know them.
const MIXED: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const SHAPES: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";

pub(super) type Ink = [u8; 3];

/// What a file has shapes drawn with that say only a number: its colours by their names, its grounds and its lines.
#[derive(Clone, Debug, Default)]
pub struct Theme { inks: BTreeMap<String, Ink>, pub(super) fills: Vec<String>, pub(super) lines: Vec<String> }
impl Theme {
    pub fn read(xml: &str) -> Theme {
        let list = |name: &str| find(xml, name).map_or(Vec::new(), |found| children(&xml[found.inside]).into_iter().map(|(_, whole)| String::from(whole)).collect());
        let inks = find(xml, "a:clrScheme").map_or(Vec::new(), |found| children(&xml[found.inside]));
        let inks = inks.into_iter().filter_map(|(name, whole)| Some((String::from(name.strip_prefix("a:")?), said_ink(&first(inside(whole))?)?))).collect();
        Theme { inks, fills: list("a:fillStyleLst"), lines: list("a:lnStyleLst") }
    }
    pub(super) fn ink(&self, name: &str) -> Option<Ink> {
        let name = match name { "bg1" => "lt1", "tx1" => "dk1", "bg2" => "lt2", "tx2" => "dk2", name => name };
        self.inks.get(name).copied().or(match name {
            "lt1" => Some([0xFF; 3]), "dk1" => Some([0; 3]),
            // A file without a theme has the colours that new ones have.
            "accent1" => Some([0x44, 0x72, 0xC4]), "accent2" => Some([0xED, 0x7D, 0x31]), "accent3" => Some([0xA5; 3]), "accent4" => Some([0xFF, 0xC0, 0]), "accent5" => Some([0x5B, 0x9B, 0xD5]), "accent6" => Some([0x70, 0xAD, 0x47]),
            _ => None,
        })
    }
}
fn said_ink(tag: &Tag) -> Option<Ink> {
    match tag.name {
        b"a:srgbClr" => colour(&format!("#{}", said(tag, "val")?)),
        b"a:sysClr" => colour(&format!("#{}", said(tag, "lastClr")?)),
        b"a:prstClr" => named(said(tag, "val")?),
        _ => None,
    }
}
/// A colour by its name, or by its numbers in the older way.
pub(super) fn named(name: &str) -> Option<Ink> { mind::css::colour(name.as_bytes()).flatten() }

/// How much light a colour gives, by the curve of sRGB, and what gives so much.
fn light(seen: f32) -> f32 { if seen <= 0.040_45 { seen / 12.92 } else { root((seen + 0.055) / 1.055, 12, 5) } }
fn seen(light: f32) -> f32 { if light <= 0.003_130_8 { light * 12.92 } else { root(light, 5, 12) * 1.055 - 0.055 } }
fn root(of: f32, up: usize, down: usize) -> f32 {
    let power = |of: f32, to: usize| (0..to).fold(1.0, |all, _| all * of);
    let (to, mut low, mut high) = (power(of.clamp(0.0, 1.0), up), 0.0, 1.0);
    for _ in 0..16 { let middle = (low + high) / 2.0; if power(middle, down) < to { low = middle; } else { high = middle; } }
    (low + high) / 2.0
}
/// A colour's hue in sixths of the round, how full it is and how light, and back.
fn turned([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (light, far) = ((most + least) / 2.0, most - least);
    if far <= 0.0 { return [0.0, 0.0, light]; }
    let hue = if most == r { (g - b) / far + if g < b { 6.0 } else { 0.0 } } else if most == g { (b - r) / far + 2.0 } else { (r - g) / far + 4.0 };
    [hue, far / if light > 0.5 { 2.0 - most - least } else { most + least }, light]
}
fn back([hue, full, light]: [f32; 3]) -> [f32; 3] {
    let far = full * light.min(1.0 - light);
    [0.0, 8.0, 4.0].map(|n| { let mut k = n + hue * 2.0; while k >= 12.0 { k -= 12.0; } light - far * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) })
}

/// The colour an element says with what is done to it; none: it is seen through. `own`: that of the shape for what the theme says.
pub(super) fn ink(raw: &str, theme: &Theme, own: Option<Ink>) -> Option<Ink> {
    let (now, there) = tint(raw, theme, own)?;
    // On white paper.
    (there > 0.02).then(|| now.map(|part| ((1.0 - (1.0 - f32::from(part) / 255.0) * there) * 255.0 + 0.5) as u8))
}
/// The same, and how much of what is behind it is covered, of 1.
pub(super) fn tint(raw: &str, theme: &Theme, own: Option<Ink>) -> Option<(Ink, f32)> {
    let (_, whole) = children(raw).into_iter().find(|(name, _)| name.ends_with("Clr"))?;
    let tag = first(whole)?;
    let of = if tag.name == b"a:schemeClr" { match said(&tag, "val")? { "phClr" => own?, name => theme.ink(name)? } } else { said_ink(&tag)? };
    let (mut now, mut there) = (of.map(|part| f32::from(part) / 255.0), 1.0);
    for (name, change) in children(inside(whole)) {
        // In thousandths of a hundredth, or in hundredths with their sign.
        let Some(by) = first(change).and_then(|tag| { let by = said(&tag, "val")?; match by.strip_suffix('%') { Some(by) => by.parse::<f32>().ok().map(|by| by / 100.0), None => by.parse::<f32>().ok().map(|by| by / 100_000.0) } }) else { continue };
        match name {
            "a:shade" => now = now.map(|part| seen(light(part) * by)),
            "a:tint" => now = now.map(|part| seen(1.0 - (1.0 - light(part)) * by)),
            "a:lumMod" => { let [hue, full, light] = turned(now); now = back([hue, full, (light * by).clamp(0.0, 1.0)]); }
            "a:lumOff" => { let [hue, full, light] = turned(now); now = back([hue, full, (light + by).clamp(0.0, 1.0)]); }
            "a:satMod" => { let [hue, full, light] = turned(now); now = back([hue, (full * by).clamp(0.0, 1.0), light]); }
            "a:alpha" => there = by.clamp(0.0, 1.0),
            _ => {}
        }
    }
    Some((now.map(|part| (part.clamp(0.0, 1.0) * 255.0 + 0.5) as u8), there))
}
/// The one colour that a ground is nearest to; none: the element says nothing of a ground.
fn fill(name: &str, whole: &str, theme: &Theme, own: Option<Ink>) -> Option<Option<Ink>> {
    let mean = |all: Vec<Ink>| if all.is_empty() { None } else { Some(core::array::from_fn(|nth| (all.iter().map(|ink| usize::from(ink[nth])).sum::<usize>() / all.len()) as u8)) };
    Some(match name {
        "a:solidFill" => ink(inside(whole), theme, own),
        "a:gradFill" => mean(find(whole, "a:gsLst").map_or(Vec::new(), |found| children(&whole[found.inside]).into_iter().filter_map(|(_, stop)| ink(inside(stop), theme, own)).collect())),
        "a:pattFill" => mean(children(inside(whole)).into_iter().filter_map(|(_, part)| ink(inside(part), theme, own)).collect()),
        "a:noFill" | "a:blipFill" => None,
        _ => return None,
    })
}

/// A line as far as something says it: how wide it is, in units of drawings, its colour, and how it is drawn.
#[derive(Clone, Copy, Default)]
struct Line { wide: Option<f32>, ink: Option<Option<Ink>>, drawn: Option<Drawn> }
impl Line {
    fn of(raw: &str, theme: &Theme, own: Option<Ink>) -> Line {
        let Some(tag) = first(raw) else { return Line::default() };
        let double = said(&tag, "cmpd").map(|kind| if kind == "sng" { Drawn::Solid } else { Drawn::Double });
        let mut line = Line { wide: said(&tag, "w").and_then(|wide| wide.parse().ok()), ink: None, drawn: double };
        for (name, whole) in children(inside(raw)) {
            if let Some(ink) = fill(name, whole, theme, own) { line.ink = Some(ink); }
            if name == "a:prstDash" && line.drawn != Some(Drawn::Double) { line.drawn = first(whole).and_then(|tag| said(&tag, "val").map(dashed)); }
        }
        line
    }
    fn over(self, under: Line) -> Line { Line { wide: self.wide.or(under.wide), ink: self.ink.or(under.ink), drawn: self.drawn.or(under.drawn) } }
    fn stroke(self) -> Stroke {
        let Some(ink) = self.ink.flatten() else { return NONE };
        let drawn = self.drawn.unwrap_or_default();
        // Of a double one each of the two is as thick as what is between them.
        let wide = self.wide.unwrap_or(9525.0) / if drawn == Drawn::Double { 3.0 } else { 1.0 };
        Stroke { thick: ((wide * 8.0 / 12_700.0 + 0.5) as u32).clamp(1, u32::from(THICKEST)) as u8, drawn, ink }
    }
}
fn dashed(name: &str) -> Drawn { match name { "solid" => Drawn::Solid, "dot" | "sysDot" | "1 1" => Drawn::Dotted, _ => Drawn::Dashed } }

/// Whether something said of a shape is that it is so.
pub(super) fn yes(value: Option<&str>) -> bool { matches!(value, Some("t" | "true" | "1" | "on")) }
pub(super) fn no(value: Option<&str>) -> bool { matches!(value, Some("f" | "false" | "0" | "off")) }

/// Where the words of something drawn stand in it, if it is a box here: one shape alone, upright and with straight sides, at a place
/// of its own, whose words do not go on in another one.
pub fn words(raw: &str) -> Option<Range<usize>> {
    let (mut reader, mut words, mut stands, mut shapes, mut straight) = (Reader::new(raw.as_bytes()), None, false, 0, false);
    let mut names: Vec<String> = Vec::new();
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        let turned = |name: &str| said(&tag, name).is_some_and(|by| by != "0");
        match tag.name {
            // What the older way says beside it is the same.
            b"mc:Fallback" | b"v:shapetype" => if !tag.empty { past(&mut reader, tag.name); },
            b"mc:Choice" => if said(&tag, "Requires") != Some("wps") { return None; },
            b"wp:anchor" => stands = true,
            b"wp:docPr" => if yes(said(&tag, "hidden")) { return None; },
            b"wp:inline" | b"wps:linkedTxbx" | b"v:group" | b"v:imagedata" | b"pic:pic" | b"w:object" => return None,
            name if name.starts_with(b"wpg:") || name.starts_with(b"wpc:") => return None,
            b"wps:wsp" => shapes += 1,
            b"a:xfrm" => if turned("rot") || yes(said(&tag, "flipV")) { return None; },
            b"a:prstGeom" => straight = matches!(said(&tag, "prst"), Some("rect" | "roundRect")),
            b"wps:txbx" => if said(&tag, "id").is_some_and(|id| id != "0") { return None; },
            b"wps:bodyPr" => if turned("rot") || said(&tag, "vert").is_some_and(|way| way != "horz") { return None; },
            b"v:shape" | b"v:rect" | b"v:roundrect" => {
                let style = owned(&tag, "style");
                shapes += 1;
                (stands, straight) = (told(&style, "position") == Some("absolute"), tag.name == b"v:rect" || said(&tag, "type").is_some_and(|kind| matches!(kind.trim_start_matches('#'), "_x0000_t202" | "_x0000_t1")));
                if super::figures::unseen(&style) || told(&style, "rotation").is_some_and(|by| by != "0") || told(&style, "flip").is_some_and(|flip| flip.contains('y')) { return None; }
                names = ["id", "spid"].iter().filter_map(|name| said(&tag, name)).map(|name| format!("#{name}")).collect();
            }
            b"v:textbox" => {
                let style = owned(&tag, "style");
                let on = |name: &str, not: &[&str]| told(&style, name).is_some_and(|value| !not.contains(&value));
                if on("layout-flow", &["horizontal"]) || told(&style, "mso-next-textbox").is_some_and(|next| !names.iter().any(|name| name == next)) { return None; }
            }
            b"w:txbxContent" => {
                if tag.empty || words.is_some() { return None; }
                let from = reader.at();
                past(&mut reader, tag.name);
                words = Some(from..from + raw[from..reader.at()].rfind("</")?);
            }
            _ => {}
        }
    }
    words.filter(|_| stands && straight && shapes == 1)
}

/// Tenths of a millimetre of so many units of drawings.
pub(super) fn tenths(units: f32) -> u16 { (units / 3600.0 + 0.5).clamp(0.0, f32::from(*HIGH.end())) as u16 }
/// The room beside the words of which nothing is said: a tenth of an inch, and half of that above and below them.
pub(super) const ROOM: [f32; 4] = [45_720.0, 91_440.0, 45_720.0, 91_440.0];

/// Such a box with a sign for its words, which no file has: what those have of drawings is not said of it.
fn hollow(raw: &str) -> Option<String> { words(raw).map(|at| [&raw[..at.start], "\0", &raw[at.end..]].concat()) }

/// How such a box stands and looks, without a name.
pub fn look(raw: &str, paper: &Paper, theme: &Theme) -> Boxed {
    let Some(raw) = &hollow(raw) else { return Boxed::usual() };
    let own = match find(raw, "wps:wsp") { Some(found) => newer(raw, &raw[found.inside], theme), None => older(raw) };
    Boxed { site: site(raw, paper, &Pose::default()).unwrap_or(Site::LEFT), ..own }.sound()
}
/// The colours that shapes have for words which say none (`a:fontRef`), by the boxes that they are here; black is none.
pub fn inks(document: &Document, theme: &Theme) -> Inks {
    let of = |raw: &str| { let shape = &raw[find(raw, "wps:wsp")?.inside]; ink(inside(&shape[find(shape, "a:fontRef")?.whole]), theme, None).filter(|ink| *ink != [0; 3]) };
    document.originals.iter().filter(|(&id, raw)| raw.contains("<a:fontRef") && matches!(document.get(id), Some(Thing::Box(_)))).filter_map(|(&id, raw)| Some((id, of(raw)?))).collect()
}
fn newer(raw: &str, shape: &str, theme: &Theme) -> Boxed {
    let parts = children(shape);
    let part = |name: &str| parts.iter().find(|(other, _)| *other == name).map_or("", |(_, whole)| *whole);
    let (says, body) = (children(inside(part("wps:spPr"))), part("wps:bodyPr"));
    let [wide, high] = ["cx", "cy"].map(|side| find(raw, "wp:extent").and_then(|found| said(&first(&raw[found.tag])?, side)?.parse::<f32>().ok()));
    // What the theme has for it by a number, in a colour of its own.
    let by = |name: &str| children(inside(part("wps:style"))).into_iter().find(|(other, _)| *other == name).and_then(|(_, whole)| Some((said(&first(whole)?, "idx")?.parse::<usize>().ok()?.checked_sub(1)?, ink(inside(whole), theme, None))));
    let ground = says.iter().find_map(|(name, whole)| fill(name, whole, theme, None)).unwrap_or_else(|| by("a:fillRef").and_then(|(nth, own)| match theme.fills.get(nth) { Some(whole) => fill(names(whole), whole, theme, own).flatten(), None => own }));
    let line = says.iter().find(|(name, _)| *name == "a:ln").map_or(Line::default(), |(_, whole)| Line::of(whole, theme, None));
    let under = by("a:lnRef").map_or(Line::default(), |(nth, own)| Line { ink: Some(own), ..theme.lines.get(nth).map_or(Line::default(), |whole| Line::of(whole, theme, own)) });
    let tag = first(body);
    let room = ["tIns", "rIns", "bIns", "lIns"].map(|name| tag.as_ref().and_then(|tag| said(tag, name)?.parse::<f32>().ok()));
    let stand = match tag.as_ref().and_then(|tag| said(tag, "anchor")) { Some("ctr" | "just" | "dist") => Stand::Middle, Some("b") => Stand::Bottom, _ => Stand::Top };
    walled(wide, high.filter(|_| find(body, "a:spAutoFit").is_none()), line.over(under).stroke(), ground, stand, room)
}
pub(super) fn names(whole: &str) -> &str { whole.trim_start_matches('<').split([' ', '>', '/']).next().unwrap_or("") }
fn walled(wide: Option<f32>, high: Option<f32>, line: Stroke, ground: Option<Ink>, stand: Stand, room: [Option<f32>; 4]) -> Boxed {
    let room = core::array::from_fn(|side| tenths(room[side].unwrap_or(ROOM[side])).min(WIDEST));
    let own = Walls { lines: [line; 4], ground: ground.map_or(Ground::Bare, Ground::Ink), stand, high: high.map(tenths).filter(|high| *high > 0).map_or(High::Own, High::Exact), room };
    Boxed { wide: wide.map(tenths).filter(|wide| *wide > 0).unwrap_or(crate::boxes::USUAL), walls: own, ..Boxed::usual() }
}
// The older way says all of it in points and in words of its own; what it does not say is a black line and a white ground.
fn older(raw: &str) -> Boxed {
    let Some((tag, style)) = styled(raw) else { return Boxed::usual() };
    // What stands before it is said of all shapes of its kind.
    let raw = &raw[tag.start..];
    let (tag, part) = (first(raw), |name: &str| find(raw, name).and_then(|found| first(&raw[found.tag])));
    let says = |name: &str| tag.as_ref().and_then(|tag| said(tag, name));
    let (wide, high) = sides(&style);
    // The number of a colour of the theme may stand behind it.
    let ink = |text: &str| named(text.split_whitespace().next()?);
    let (behind, around) = (part("v:fill"), part("v:stroke"));
    let of = |tag: &Option<Tag>, name: &str| tag.as_ref().and_then(|tag| said(tag, name).map(String::from));
    let bare = no(says("filled")) || no(of(&behind, "on").as_deref()) || of(&behind, "opacity").is_some_and(|part| matches!(part.as_str(), "0" | "0f"));
    let ground = if bare { None } else { says("fillcolor").and_then(ink).or(Some([0xFF; 3])) };
    let drawn = match (of(&around, "linestyle"), of(&around, "dashstyle")) { (Some(kind), _) if kind != "single" => Drawn::Double, (_, Some(kind)) => dashed(&kind), _ => Drawn::Solid };
    let line = if no(says("stroked")) || no(of(&around, "on").as_deref()) { NONE } else { Line { wide: Some(says("strokeweight").map_or(9525.0, |wide| length(wide) * EMUS)), ink: Some(says("strokecolor").and_then(ink).or(Some([0; 3]))), drawn: Some(drawn) }.stroke() };
    let within = part("v:textbox");
    let own = of(&within, "style").unwrap_or_default();
    let inset = of(&within, "inset").unwrap_or_default();
    let mut inset = inset.split(',').map(|one| Some(one.trim()).filter(|one| !one.is_empty()).map(|one| length(one) * EMUS));
    let [left, above, right, below] = [(); 4].map(|_| inset.next().flatten());
    let stand = match told(&style, "v-text-anchor") { Some(at) if at.starts_with("middle") => Stand::Middle, Some(at) if at.starts_with("bottom") => Stand::Bottom, _ => Stand::Top };
    let fits = yes(told(&own, "mso-fit-shape-to-text"));
    let mut room = [None; 4];
    (room[ABOVE], room[RIGHT], room[BELOW], room[LEFT]) = (above, right, below, left);
    walled(Some(wide * EMUS), Some(high * EMUS).filter(|_| !fits), line, ground, stand, room)
}

// --- Writing ---

/// What a file has before the words of a box and behind them. `raw`: how it has the box, if it does; `high`: how high about its words
/// are, in tenths of a millimetre; `nth`: a number for it.
pub fn written(raw: Option<&str>, own: &Boxed, high: u16, nth: usize, paper: &Paper, theme: &Theme) -> [String; 2] {
    let there = raw.and_then(hollow);
    let was = raw.map(|raw| look(raw, paper, theme));
    let same = was.as_ref().is_some_and(|was| (was.site, was.wide, was.walls) == (own.site, own.wide, own.walls));
    let high = match own.walls.high { High::Own => high, High::Least(n) => n.max(high), High::Exact(n) => n };
    let sides = [own.wide, high.max(1)].map(|side| u32::from(side) * 3600);
    let whole = match (there, was) {
        (Some(raw), _) if same => raw,
        (Some(raw), Some(was)) if raw.contains("<wps:wsp") => changed(&raw, &was, own, sides, nth).unwrap_or_else(|| new(own, sides, nth)),
        _ => new(own, sides, nth),
    };
    // What the older way says beside it has other words now.
    let whole = match find(&whole, "mc:Fallback") { Some(old) => [&whole[..old.whole.start], &whole[old.whole.end..]].concat(), None => whole };
    let (before, behind) = whole.split_once('\0').unwrap_or((&whole, ""));
    [before.into(), behind.into()]
}

fn new(own: &Boxed, sides: [u32; 2], nth: usize) -> String {
    let [cx, cy] = sides;
    let rest = format!("<wp:docPr id=\"{0}\" name=\"Text Box {0}\"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri=\"{SHAPES}\">{1}</a:graphicData></a:graphic>", 9000 + nth, shape("", None, own, sides));
    format!("<mc:AlternateContent xmlns:mc=\"{MIXED}\" xmlns:wps=\"{SHAPES}\"><mc:Choice Requires=\"wps\"><w:drawing>{}</w:drawing></mc:Choice></mc:AlternateContent>", holder(Some(&own.site), (0.0, 0.0), nth, "", &format!("<wp:extent cx=\"{cx}\" cy=\"{cy}\"/>"), &rest))
}
// The file's own one where it says something else now.
fn changed(raw: &str, was: &Boxed, own: &Boxed, sides: [u32; 2], nth: usize) -> Option<String> {
    let old = find(raw, "wps:wsp")?;
    let out = [&raw[..old.whole.start], &shape(&raw[old.whole.clone()], Some(was), own, sides), &raw[old.whole.end..]].concat();
    if (was.site, was.wide, was.walls.high) == (own.site, own.wide, own.walls.high) { return Some(out); }
    let extent = find(&out, "wp:extent")?.whole;
    let out = format!("{}<wp:extent cx=\"{}\" cy=\"{}\"/>{}", &out[..extent.start], sides[0], sides[1], &out[extent.end..]);
    stood(&out, Some(&own.site), &Pose::default(), nth)
}
// A shape with a sign for its words. `was`: how it was; what of that is so now stays as it is said.
fn shape(raw: &str, was: Option<&Boxed>, own: &Boxed, [cx, cy]: [u32; 2]) -> String {
    let now = &own.walls;
    let stays = |same: &dyn Fn(&Walls) -> bool| was.is_some_and(|was| same(&was.walls));
    let parts = children(inside(raw));
    let part = |name: &str| parts.iter().find(|(other, _)| *other == name).map_or("", |(_, whole)| *whole);
    let begin = |whole: &str, name: &str, but: &[&str], more: &str| {
        let kept: String = first(whole).map_or(String::new(), |tag| tag.attributes().filter(|(name, _)| !but.iter().any(|other| other.as_bytes() == *name)).map(|(name, value)| format!(" {}=\"{}\"", String::from_utf8_lossy(name), String::from_utf8_lossy(value).replace('"', "&quot;"))).collect());
        format!("<{name}{kept}{more}>")
    };
    let says = children(inside(part("wps:spPr")));
    let filled = |name: &str| matches!(name, "a:noFill" | "a:solidFill" | "a:gradFill" | "a:blipFill" | "a:pattFill" | "a:grpFill");
    let of = |all: &mut dyn Iterator<Item = &(&str, &str)>| all.map(|(_, whole)| *whole).collect::<String>();
    let ink = |[r, g, b]: Ink| format!("<a:solidFill><a:srgbClr val=\"{r:02X}{g:02X}{b:02X}\"/></a:solidFill>");
    let mut form = of(&mut says.iter().filter(|(name, _)| matches!(*name, "a:prstGeom" | "a:custGeom")));
    if form.is_empty() { form = "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>".into(); }
    let ground = if stays(&|was| was.ground == now.ground) { of(&mut says.iter().filter(|(name, _)| filled(name))) } else { match now.ground { Ground::Ink(own) => ink(own), _ => "<a:noFill/>".into() } };
    let line = if stays(&|was| was.lines == now.lines) { part_of(&says, "a:ln") } else {
        let Stroke { thick, drawn, ink: own } = now.lines[ABOVE];
        let double = drawn == Drawn::Double;
        if thick == 0 { "<a:ln><a:noFill/></a:ln>".into() } else { format!("<a:ln w=\"{}\"{}>{}{}</a:ln>", u32::from(thick) * 3175 / 2 * if double { 3 } else { 1 }, if double { " cmpd=\"dbl\"" } else { "" }, ink(own), match drawn { Drawn::Dotted => "<a:prstDash val=\"sysDot\"/>", Drawn::Dashed => "<a:prstDash val=\"dash\"/>", _ => "" }) }
    };
    let rest = of(&mut says.iter().filter(|(name, _)| !matches!(*name, "a:xfrm" | "a:prstGeom" | "a:custGeom" | "a:ln") && !filled(name)));
    let look = format!("{}<a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>{form}{ground}{line}{rest}</wps:spPr>", begin(part("wps:spPr"), "wps:spPr", &[], ""));
    let body = part("wps:bodyPr");
    let body = if stays(&|was| (was.stand, was.room, was.high == High::Own) == (now.stand, now.room, now.high == High::Own)) { String::from(body) } else {
        let [above, right, below, left] = now.room.map(|room| u32::from(room) * 3600);
        let inside = children(inside(body));
        let more = format!(" lIns=\"{left}\" tIns=\"{above}\" rIns=\"{right}\" bIns=\"{below}\" anchor=\"{}\"", match now.stand { Stand::Top => "t", Stand::Middle => "ctr", Stand::Bottom => "b" });
        let first = if body.is_empty() { "<wps:bodyPr rot=\"0\" vert=\"horz\" wrap=\"square\">" } else { body };
        format!("{}{}{}{}</wps:bodyPr>", begin(first, "wps:bodyPr", &["lIns", "tIns", "rIns", "bIns", "anchor"], &more), part_of(&inside, "a:prstTxWarp"), if matches!(now.high, High::Exact(_)) { "<a:noAutofit/>" } else { "<a:spAutoFit/>" }, of(&mut inside.iter().filter(|(name, _)| !matches!(*name, "a:prstTxWarp" | "a:noAutofit" | "a:normAutofit" | "a:spAutoFit"))))
    };
    const WORDS: &str = "<w:txbxContent>\0</w:txbxContent></wps:txbx>";
    if raw.is_empty() { return format!("<wps:wsp><wps:cNvSpPr txBox=\"1\"/>{look}<wps:txbx>{WORDS}{body}</wps:wsp>"); }
    let inner: String = parts.iter().map(|(name, whole)| match *name { "wps:spPr" => look.clone(), "wps:bodyPr" => body.clone(), "wps:txbx" => [&begin(whole, "wps:txbx", &[], ""), WORDS].concat(), _ => String::from(*whole) }).collect();
    format!("{}{inner}</wps:wsp>", begin(raw, "wps:wsp", &[], ""))
}
fn part_of(all: &[(&str, &str)], name: &str) -> String { all.iter().find(|(other, _)| *other == name).map_or(String::new(), |(_, whole)| String::from(*whole)) }
