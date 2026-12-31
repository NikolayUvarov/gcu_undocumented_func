//! How the cells of a table of an OpenDocument text look (000-APP-0378): what the styles of the cells, their rows, the columns
//! and the table say (OpenDocument 1.3, part 3, 17.15 to 17.18), and the styles of cells that are to look otherwise.
use super::styles::{inches, Family, Parts, Styles};
use super::writing::{drop, told};
use crate::doc::*;
use crate::office::colour;
use crate::office::xml::{put, value, Attributes};
use crate::paper::millimetres;
use crate::walls::{self, Drawn, Ground, High, Stand, Stroke, Walls, HIGH, NONE, THICKEST, WIDEST};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const LINES: [&str; 4] = ["fo:border-top", "fo:border-right", "fo:border-bottom", "fo:border-left"];
const PARTED: [&str; 4] = ["style:border-line-width-top", "style:border-line-width-right", "style:border-line-width-bottom", "style:border-line-width-left"];
const ROOMS: [&str; 4] = ["fo:padding-top", "fo:padding-right", "fo:padding-bottom", "fo:padding-left"];
const BEHIND: &str = "fo:background-color";
const STANDS: &str = "style:vertical-align";
const LEAST: &str = "style:min-row-height";
const EXACT: &str = "style:row-height";

/// A line as a border says it; `parted`: how a double one is parted into a line, the room between and the other line.
fn line(said: &str, parted: Option<&str>) -> Stroke {
    let (mut wide, mut drawn, mut ink) = (0.75 / 72.0, None, [0; 3]);
    for word in said.split_whitespace() {
        match word {
            "none" | "hidden" => return NONE,
            "thin" => wide = 0.75 / 72.0,
            "medium" => wide = 2.25 / 72.0,
            "thick" => wide = 3.75 / 72.0,
            "solid" | "groove" | "ridge" | "inset" | "outset" => drawn = Some(Drawn::Solid),
            "dotted" => drawn = Some(Drawn::Dotted),
            "dashed" | "fine-dashed" | "dash-dot" | "dash-dot-dot" => drawn = Some(Drawn::Dashed),
            "double" | "double-thin" => drawn = Some(Drawn::Double),
            _ if word.starts_with(|c: char| c.is_ascii_digit() || c == '.') => wide = inches(word),
            _ => if let Some(own) = colour(word) { ink = own; },
        }
    }
    let Some(drawn) = drawn else { return NONE };
    if drawn == Drawn::Double {
        wide = match parted.map(|own| own.split_whitespace().map(inches).collect::<Vec<f32>>()).as_deref() { Some([one, _, other]) => one.max(*other), _ => wide / 3.0 };
    }
    if wide.is_nan() || wide <= 0.0 { return NONE; }
    Stroke { thick: ((wide * 576.0 + 0.5) as u32).clamp(1, THICKEST.into()) as u8, drawn, ink }
}
fn long(said: &str, most: u16) -> u16 { ((inches(said) * 254.0).max(0.0) + 0.5).min(f32::from(most)) as u16 }

/// A cell, and what is said in the file of its row and of itself.
#[derive(Clone, Copy)]
pub struct One<'a> { pub cell: Cell, pub row: &'a str, pub own: &'a str, /** It is in the file, and no room between others. */ pub there: bool }
/// The style of a cell: its own, or the one that its row or its column has for cells without.
pub fn styled(own: &Attributes, row: &Attributes, column: Option<&Attributes>) -> String {
    let usual = |of: &Attributes| value(of, "table:default-cell-style-name").map(String::from);
    value(own, "table:style-name").map(String::from).or_else(|| usual(row)).or_else(|| usual(column?)).unwrap_or_default()
}

/// What a cell's style says; no ground is one that is seen through.
#[derive(Clone, Copy)]
struct Layer { lines: [Stroke; 4], ground: Option<[u8; 3]>, stand: Stand, room: [u16; 4] }
impl Layer {
    fn of(styles: &Styles, name: &str) -> Layer {
        let of = |names: &[&str]| styles.first(Family::Cell, name, names).map(|(_, said)| said);
        Layer {
            lines: lines(&of),
            ground: of(&[BEHIND]).and_then(|ink| colour(&ink)),
            stand: match of(&[STANDS]).as_deref() { Some("middle") => Stand::Middle, Some("bottom") => Stand::Bottom, _ => Stand::Top },
            room: rooms(&of),
        }
    }
}
/// How high a row with this style is, and the ground behind it.
fn row(styles: &Styles, name: &str) -> (High, Option<[u8; 3]>) {
    let high = match styles.first(Family::Row, name, &[EXACT, LEAST]) { Some((which, tall)) => match long(&tall, *HIGH.end()) { 0 => High::Own, tall if which == EXACT => High::Exact(tall), tall => High::Least(tall) }, None => High::Own };
    (high, styles.first(Family::Row, name, &[BEHIND]).and_then(|(_, ink)| colour(&ink)))
}

/// How the cells of a table with this style look. `columns`: what is said of each.
pub fn given(styles: &Styles, table: &str, columns: &[Attributes], cells: &[One]) -> Vec<Walls> {
    let whole = styles.first(Family::Table, table, &[BEHIND]).and_then(|(_, ink)| colour(&ink));
    let mut layers: BTreeMap<String, Layer> = BTreeMap::new();
    let mut rows: BTreeMap<&str, (Attributes, High, Option<[u8; 3]>)> = BTreeMap::new();
    let mut all: Vec<Walls> = Vec::with_capacity(cells.len());
    for one in cells {
        let (its, high, behind) = rows.entry(one.row).or_insert_with(|| { let own = told(one.row); let (high, behind) = row(styles, value(&own, "table:style-name").unwrap_or("")); (own, high, behind) });
        if !one.there { all.push(Walls { lines: [NONE; 4], ground: Walls::grounded(None, one.cell.head), stand: Stand::Top, high: *high, room: [0; 4] }); continue; }
        let name = styled(&told(one.own), its, columns.get(usize::from(one.cell.column)));
        let layer = *layers.entry(name).or_insert_with_key(|name| Layer::of(styles, name));
        all.push(Walls { lines: layer.lines, ground: Walls::grounded(layer.ground.or(*behind).or(whole), one.cell.head), stand: layer.stand, high: *high, room: layer.room }.sound());
    }
    walls::agreed(&cells.iter().map(|one| one.cell).collect::<Vec<_>>(), &mut all, &|_, _| 0);
    all
}

/// The style of a cell that looks as the first one does, for it to look as the other; `name`: the style it has.
pub fn dressed(styles: &Styles, name: &str, is: &Walls, want: &Walls, head: bool) -> Parts {
    let mut parts = styles.parts(Family::Cell, name);
    let of = |names: &[&str]| styles.first(Family::Cell, name, names).map(|(_, said)| said);
    let own = &mut parts.block;
    if is.lines != want.lines {
        bordered(own, &of, &is.lines, &want.lines);
    }
    if is.room != want.room {
        padded(own, &of, &is.room, &want.room);
    }
    if is.behind(head) != want.behind(head) {
        // Behind a cell without one the ground of its row or its table would be seen: paper is white.
        let ground = match (want.behind(head), of(&[BEHIND]).and_then(|ink| colour(&ink))) { (Some([r, g, b]), _) => format!("#{r:02x}{g:02x}{b:02x}"), (None, Some(_)) => "transparent".into(), (None, None) => "#ffffff".into() };
        put(own, BEHIND, &ground);
    }
    if is.stand != want.stand { put(own, STANDS, ["top", "middle", "bottom"][want.stand as usize]); }
    parts
}
/// The lines at the four sides, and the room beside them; `of`: the first of some properties that a style says.
pub fn lines(of: &dyn Fn(&[&str]) -> Option<String>) -> [Stroke; 4] { core::array::from_fn(|side| of(&[LINES[side], "fo:border"]).map_or(NONE, |own| line(&own, of(&[PARTED[side], "style:border-line-width"]).as_deref()))) }
pub fn rooms(of: &dyn Fn(&[&str]) -> Option<String>) -> [u16; 4] { core::array::from_fn(|side| of(&[ROOMS[side], "fo:padding"]).map_or(0, |own| long(&own, WIDEST))) }
/// Other lines at the sides of a cell, a paragraph or a box, whose style says what `of` tells.
pub fn bordered(own: &mut Attributes, of: &dyn Fn(&[&str]) -> Option<String>, is: &[Stroke; 4], want: &[Stroke; 4]) {
    // The sides that stay say what they said.
    let sides: [(String, Option<String>); 4] = core::array::from_fn(|side| if is[side] == want[side] && of(&[LINES[side], "fo:border"]).is_some_and(|own| line(&own, of(&[PARTED[side], "style:border-line-width"]).as_deref()) == want[side]) {
        let said = of(&[LINES[side], "fo:border"]).unwrap_or_default();
        let parted = of(&[PARTED[side], "style:border-line-width"]).filter(|_| want[side].drawn == Drawn::Double);
        (said, parted)
    } else { border(want[side]) });
    let gone: Vec<&str> = LINES.iter().chain(&PARTED).copied().chain(["fo:border", "style:border-line-width"]).collect();
    drop(own, &gone);
    let double = sides.iter().any(|(_, parted)| parted.is_some());
    if sides.iter().all(|side| *side == sides[0]) {
        put(own, "fo:border", &sides[0].0);
        if let Some(parted) = &sides[0].1 { put(own, "style:border-line-width", parted); }
    } else {
        for (side, (said, parted)) in sides.iter().enumerate() {
            put(own, LINES[side], said);
            if let Some(parted) = parted.as_deref().filter(|_| double) { put(own, PARTED[side], parted); }
        }
    }
}
/// Other room beside the lines.
pub fn padded(own: &mut Attributes, of: &dyn Fn(&[&str]) -> Option<String>, is: &[u16; 4], want: &[u16; 4]) {
    let sides: [String; 4] = core::array::from_fn(|side| if is[side] == want[side] { of(&[ROOMS[side], "fo:padding"]).unwrap_or_else(|| "0mm".into()) } else { wide(want[side]) });
    drop(own, &["fo:padding", ROOMS[0], ROOMS[1], ROOMS[2], ROOMS[3]]);
    if sides.iter().all(|side| *side == sides[0]) { put(own, "fo:padding", &sides[0]); } else { for (side, said) in sides.iter().enumerate() { put(own, ROOMS[side], said); } }
}

/// What the style of a paragraph says of the lines around it and of what is behind it; `of`: the first of some properties that it says,
/// or one it is made from.
pub fn around(of: &dyn Fn(&[&str]) -> Option<String>) -> Walls {
    Walls { lines: lines(of), ground: of(&[BEHIND]).and_then(|ink| colour(&ink)).map_or(Ground::Bare, Ground::Ink), room: rooms(of), ..Walls::default() }.around()
}
/// Says it so.
pub fn surrounded(own: &mut Attributes, of: &dyn Fn(&[&str]) -> Option<String>, is: &Walls, want: &Walls) {
    if is.lines != want.lines { bordered(own, of, &is.lines, &want.lines); }
    // Where no line is there is no room for it.
    let room = |walls: &Walls| core::array::from_fn(|side| if walls.lines[side].thick > 0 { walls.room[side] } else { 0 });
    if room(is) != room(want) { padded(own, of, &room(is), &room(want)); }
    if is.ground != want.ground { put(own, BEHIND, &match want.ground { Ground::Ink([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"), _ => "transparent".into() }); }
}
/// How much farther the words begin at the left and end at the right than the margins of their paragraph, which are outside its lines.
pub fn aside(walls: &Walls) -> [i16; 2] {
    [walls::LEFT, walls::RIGHT].map(|side| { let line = walls.lines[side]; if line.thick == 0 { 0 } else { walls.room[side] as i16 + ((i32::from(line.thick) * if line.drawn == Drawn::Double { 3 } else { 1 } * 254 + 288) / 576) as i16 } })
}
fn wide(room: u16) -> String { format!("{}mm", millimetres(room)) }
// A line in words, and the parts of a double one.
fn border(line: Stroke) -> (String, Option<String>) {
    if line.thick == 0 { return ("none".into(), None); }
    let [r, g, b] = line.ink;
    let double = line.drawn == Drawn::Double;
    let points = |eighths: u32| { let text = format!("{}.{:03}", eighths / 8, eighths % 8 * 125); String::from(text.trim_end_matches('0').trim_end_matches('.')) };
    let thick = u32::from(line.thick);
    (format!("{}pt {} #{r:02x}{g:02x}{b:02x}", points(if double { thick * 3 } else { thick }), ["solid", "dotted", "dashed", "double"][line.drawn as usize]), double.then(|| { let one = points(thick); format!("{one}pt {one}pt {one}pt") }))
}
/// The style of a row, with another height.
pub fn tall(styles: &Styles, name: &str, high: High) -> Parts {
    let mut parts = styles.parts(Family::Row, name);
    drop(&mut parts.block, &[EXACT, LEAST, "style:use-optimal-row-height"]);
    match high {
        // What it is made from may say one.
        High::Own => if parts.block.is_empty() || value(&parts.own, "style:parent-style-name").is_some() { put(&mut parts.block, LEAST, "0mm"); },
        High::Least(tall) => put(&mut parts.block, LEAST, &wide(tall)),
        High::Exact(tall) => put(&mut parts.block, EXACT, &wide(tall)),
    }
    parts
}
