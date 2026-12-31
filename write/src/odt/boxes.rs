//! Boxes with words of an `.odt` file (000-APP-0383): a frame with a text in it that stands at a place of its own (OpenDocument 1.3,
//! part 3, 10.4.2 and 10.4.3). What else is said of one, by itself or by its style, stays as it is.
use super::cells::{bordered, lines, padded, rooms};
use super::reading::site;
use super::styles::{inches, Family, Parts, Styles};
use super::writing::drop;
use crate::boxes::{Boxed, USUAL, WIDE};
use crate::office::colour;
use crate::office::xml::{find, first, past, put, value, Attributes};
use crate::paper::{millimetres, Paper};
use crate::site::Site;
use crate::walls::{Drawn, Ground, High, Stand, Stroke, Walls, HIGH, NONE, THICKEST};
use alloc::format;
use alloc::string::String;
use core::ops::Range;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

const FILL: &str = "draw:fill";
const INK: &str = "draw:fill-color";
const THERE: &str = "draw:opacity";
const BEHIND: &str = "fo:background-color";
const STANDS: &str = "draw:textarea-vertical-align";

/// Where the words of the frame that something of the file begins with stand in it, if it is a box here: one that is anchored to a
/// place in the text, upright, whose words do not go on in another one.
pub fn words(raw: &str) -> Option<Range<usize>> {
    let mut reader = Reader::new(raw.as_bytes());
    let Some(Event::Start(frame)) = reader.next() else { return None };
    if frame.name != b"draw:frame" || frame.empty || !matches!(said(&frame, "anchor-type"), Some("paragraph" | "char")) || said(&frame, "transform").is_some() { return None; }
    let mut words = None;
    loop {
        match reader.next()? {
            Event::End(_) => return words,
            Event::Start(tag) if tag.name == b"draw:text-box" => {
                if tag.empty || words.is_some() || said(&tag, "chain-next-name").is_some() { return None; }
                let from = reader.at();
                past(&mut reader, tag.name);
                words = Some(from..from + raw[from..reader.at()].rfind("</")?);
            }
            Event::Start(tag) => {
                if !matches!(local(tag.name), b"title" | b"desc" | b"glue-point" | b"contour-polygon" | b"contour-path" | b"event-listeners") { return None; }
                if !tag.empty { past(&mut reader, tag.name); }
            }
            _ => {}
        }
    }
}

/// A length that an element says; a part of something else is none.
fn long(tag: &Option<Tag>, name: &str) -> Option<f32> { said(tag.as_ref()?, name).filter(|text| !text.trim_end().ends_with('%')).map(inches).filter(|long| *long > 0.0) }
fn tenths(long: f32) -> u16 { (long * 254.0 + 0.5).clamp(0.0, f32::from(*HIGH.end())) as u16 }
/// The least height that a frame says for its words.
pub fn least(raw: &str) -> Option<f32> { long(&find(raw, "draw:text-box").and_then(|found| first(&raw[found.tag])), "min-height") }

/// How such a box stands and looks, without a name.
pub fn look(raw: &str, styles: &Styles, paper: &Paper) -> Boxed {
    let (frame, body) = (first(raw), find(raw, "draw:text-box").and_then(|found| first(&raw[found.tag])));
    let name = frame.as_ref().map_or(String::new(), |frame| owned(frame, "style-name"));
    let of = |names: &[&str]| styles.first(Family::Frame, &name, names).map(|(_, said)| said);
    // A width that no box can have was never laid out: then the part of the text's holds.
    let part = frame.as_ref().and_then(|frame| said(frame, "rel-width")).and_then(|part| part.strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|part| (1.0..=100.0).contains(part)).map(|part| paper.text() * part / 100.0);
    let wide = long(&frame, "width").filter(|wide| part.is_none() || tenths(*wide) >= *WIDE.start()).or(part).or_else(|| long(&body, "min-width"));
    let high = match (least(raw), long(&frame, "height")) { (Some(least), _) => High::Least(tenths(least)), (None, Some(own)) => High::Exact(tenths(own).max(1)), _ => High::Own };
    let stand = match of(&[STANDS]).as_deref() { Some("middle") => Stand::Middle, Some("bottom") => Stand::Bottom, _ => Stand::Top };
    // A drawing with words has the line of a drawing.
    let drawn = bare(raw, styles).then(|| of(&["draw:stroke"])).flatten().filter(|kind| kind != "none").map(|kind| {
        let thick = of(&["svg:stroke-width"]).map_or(0.0, |wide| inches(&wide)) * 576.0 + 0.5;
        Stroke { thick: (thick as u32).clamp(1, u32::from(THICKEST)) as u8, drawn: if kind == "solid" { Drawn::Solid } else { Drawn::Dashed }, ink: of(&["svg:stroke-color"]).and_then(|ink| colour(&ink)).unwrap_or([0; 3]) }
    });
    let walls = Walls { lines: drawn.map_or_else(|| lines(&of), |line| [line; 4]), ground: ground(styles, &name), stand, high, room: rooms(&of) };
    Boxed { name: String::new(), site: site(raw, styles, paper).unwrap_or(Site::LEFT), wide: wide.map_or(USUAL, tenths), walls }.sound()
}
// The newer way says what fills it, the older one only a colour.
fn ground(styles: &Styles, name: &str) -> Ground {
    let of = |name: &str, what: &str| styles.first(Family::Frame, name, &[what]).map(|(_, said)| said);
    let ink = |what: &str| of(name, what).and_then(|ink| colour(&ink));
    let part = |what: &str| of(name, what).and_then(|part| part.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).map(|part| part.clamp(0.0, 100.0) / 100.0);
    let (ink, there) = match styles.first(Family::Frame, name, &[FILL, BEHIND]) {
        Some((which, fill)) if which == FILL => match fill.as_str() { "none" => (None, 0.0), "solid" => (ink(INK).or_else(|| ink(BEHIND)), part(THERE).unwrap_or(1.0)), _ => (ink(BEHIND).or_else(|| ink(INK)), 1.0) },
        Some((_, own)) => (colour(&own), 1.0 - part("style:background-transparency").unwrap_or(0.0)),
        None => (None, 0.0),
    };
    // On white paper.
    ink.filter(|_| there > 0.02).map_or(Ground::Bare, |ink| Ground::Ink(ink.map(|part| (255.0 - (255.0 - f32::from(part)) * there + 0.5) as u8)))
}

/// Whether the style of a frame is made from no other one.
pub fn bare(raw: &str, styles: &Styles) -> bool { first(raw).is_none_or(|frame| value(&styles.parts(Family::Frame, &owned(&frame, "style-name")).own, "style:parent-style-name").is_none()) }
/// Whether two are the same but for their names.
pub fn same(a: &Boxed, b: &Boxed) -> bool { (a.site, a.wide, a.walls) == (b.site, b.wide, b.walls) }

/// A style that says other lines, another ground or other room, or another place of the words; `was`: how the box with the style of
/// this name looked, if there is one.
pub fn dressed(parts: &mut Parts, styles: &Styles, name: &str, was: Option<&Walls>, own: &Walls) {
    let of = |names: &[&str]| if was.is_some() { styles.first(Family::Frame, name, names).map(|(_, said)| said) } else { None };
    let block = &mut parts.block;
    if was.is_none_or(|was| was.lines != own.lines) { bordered(block, &of, &was.map_or([NONE; 4], |was| was.lines), &own.lines); }
    if was.is_none_or(|was| was.room != own.room) { padded(block, &of, &was.map_or([u16::MAX; 4], |was| was.room), &own.room); }
    if was.is_none_or(|was| was.ground != own.ground) {
        drop(block, &["draw:fill-image-name", "draw:fill-gradient-name", "draw:fill-hatch-name", "draw:opacity-name", "style:background-transparency"]);
        while let Some(found) = find(&parts.inside, "style:background-image") { parts.inside.replace_range(found.whole, ""); }
        match own.ground {
            Ground::Ink([r, g, b]) => { let ink = format!("#{r:02x}{g:02x}{b:02x}"); put(block, FILL, "solid"); put(block, INK, &ink); put(block, THERE, "100%"); put(block, BEHIND, &ink); }
            _ => { put(block, FILL, "none"); put(block, BEHIND, "transparent"); }
        }
    }
    if was.is_none_or(|was| was.stand != own.stand) { put(block, STANDS, ["top", "middle", "bottom"][own.stand as usize]); }
}
/// The frame and the text in it say how wide and how high it is.
pub fn sized(frame: &mut Attributes, body: &mut Attributes, was: Option<&Boxed>, own: &Boxed) {
    if was.is_none_or(|was| was.wide != own.wide) { drop(frame, &["style:rel-width"]); drop(body, &["fo:min-width", "fo:max-width"]); put(frame, "svg:width", &format!("{}mm", millimetres(own.wide))); }
    if was.is_some_and(|was| was.walls.high == own.walls.high) { return; }
    drop(frame, &["svg:height", "style:rel-height"]);
    drop(body, &["fo:min-height", "fo:max-height"]);
    // One without either would be as high as programs have a new one.
    match own.walls.high { High::Exact(high) => put(frame, "svg:height", &format!("{}mm", millimetres(high))), High::Least(high) => put(body, "fo:min-height", &format!("{}mm", millimetres(high))), High::Own => put(body, "fo:min-height", "0.5mm") }
}
