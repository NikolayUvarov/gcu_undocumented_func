//! How the cells of a table of a `.docx` file look (000-APP-0378): what its style says, the table, its rows and the cells
//! themselves, one over the other (ECMA-376-1, 17.4.66 and 17.7.6); and what is to be said for them to look otherwise.
use super::section::inches;
use super::styles::{inside, Styles};
use super::writing::{around, joined, put, told, CELL};
use crate::doc::*;
use crate::office::colour;
use crate::office::xml::{children, first};
use crate::walls::{self, Drawn, Ground, High, Stand, Stroke, Told, Walls, ABOVE, BELOW, LEFT, NONE, RIGHT, WIDEST};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::said;
use mind::xml::Tag;

/// The names of the sides, in the order of a cell's lines; strict files say `start` and `end`.
pub const SIDES: [[&str; 2]; 4] = [["w:top", "w:top"], ["w:right", "w:end"], ["w:bottom", "w:bottom"], ["w:left", "w:start"]];
const LINES: [&str; 10] = ["w:top", "w:start", "w:left", "w:bottom", "w:end", "w:right", "w:insideH", "w:insideV", "w:tl2br", "w:tr2bl"];
/// The parts of a table that its style tells of, in the order in which one goes over the other.
const PARTS: [&str; 12] = ["band1Vert", "band2Vert", "band1Horz", "band2Horz", "firstRow", "lastRow", "firstCol", "lastCol", "nwCell", "neCell", "swCell", "seCell"];
const BASED: usize = 32;

/// What one place says of cells.
#[derive(Clone, Copy, Default, PartialEq)]
struct Layer { lines: [Option<Stroke>; 4], /** Between rows, and between columns. */ within: [Option<Stroke>; 2], ground: Option<Option<[u8; 3]>>, stand: Option<Stand>, room: [Option<u16>; 4] }
impl Layer {
    fn with(self, over: Layer) -> Layer {
        Layer { lines: core::array::from_fn(|side| over.lines[side].or(self.lines[side])), within: core::array::from_fn(|nth| over.within[nth].or(self.within[nth])), ground: over.ground.or(self.ground), stand: over.stand.or(self.stand), room: core::array::from_fn(|side| over.room[side].or(self.room[side])) }
    }
    /// What is said of a table, or of cells.
    fn of(raw: &str) -> Layer {
        let mut own = Layer::default();
        for (name, whole) in children(raw) {
            match name {
                "w:tblBorders" | "w:tcBorders" => for (name, whole) in children(inside(whole)) {
                    let Some(line) = first(whole).as_ref().and_then(stroke) else { continue };
                    if let Some(side) = SIDES.iter().position(|names| names.contains(&name)) { own.lines[side] = Some(line); }
                    if let Some(nth) = ["w:insideH", "w:insideV"].iter().position(|other| *other == name) { own.within[nth] = Some(line); }
                },
                "w:tblCellMar" | "w:tcMar" => for (name, whole) in children(inside(whole)) { if let Some(side) = SIDES.iter().position(|names| names.contains(&name)) { own.room[side] = first(whole).map(|tag| room(&tag)); } },
                // A table that says that it has no ground has that of its style.
                "w:shd" => if let Some(tag) = first(whole) { own.ground = Some(shade(&tag)); },
                "w:vAlign" => own.stand = first(whole).map(|tag| match said(&tag, "val") { Some("center") => Stand::Middle, Some("bottom") => Stand::Bottom, _ => Stand::Top }),
                _ => {}
            }
        }
        own
    }
}
fn ink(text: Option<&str>) -> Option<[u8; 3]> { colour(&format!("#{}", text?)) }
pub fn stroke(tag: &Tag) -> Option<Stroke> {
    let thick = said(tag, "sz").and_then(|text| text.trim().parse::<f32>().ok()).unwrap_or(4.0).clamp(1.0, f32::from(walls::THICKEST)) as u8;
    let drawn = match said(tag, "val")? {
        "nil" | "none" => return Some(NONE),
        "dotted" => Drawn::Dotted,
        "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" | "dashDotStroked" => Drawn::Dashed,
        double if double == "double" || double == "triple" || double.starts_with("thinThick") || double.starts_with("thickThin") || double == "doubleWave" => Drawn::Double,
        _ => Drawn::Solid,
    };
    Some(Stroke { thick, drawn, ink: ink(said(tag, "color")).unwrap_or_default() })
}
// The colour that a ground has all in all; none if it is seen through.
pub fn shade(tag: &Tag) -> Option<[u8; 3]> {
    let (fill, colour) = (ink(said(tag, "fill")), ink(said(tag, "color")).unwrap_or_default());
    let part = match said(tag, "val").unwrap_or("clear") {
        "clear" | "nil" => return fill,
        "solid" => 100,
        part => part.strip_prefix("pct").and_then(|part| part.parse::<u32>().ok()).unwrap_or(if part.starts_with("thin") { 25 } else { 50 }).min(100),
    };
    let fill = fill.unwrap_or([0xFF; 3]);
    Some(core::array::from_fn(|nth| ((u32::from(colour[nth]) * part + u32::from(fill[nth]) * (100 - part) + 50) / 100) as u8))
}
fn room(tag: &Tag) -> u16 { if matches!(said(tag, "type"), Some("nil" | "auto" | "pct")) { 0 } else { inches(tag, "w").map_or(0, |wide| (wide * 254.0 + 0.5).clamp(0.0, f32::from(WIDEST)) as u16) } }
fn high(row: &str) -> High {
    let Some(tag) = children(row).into_iter().filter(|(name, _)| *name == "w:trPr").flat_map(|(_, whole)| children(inside(whole))).find(|(name, _)| *name == "w:trHeight").and_then(|(_, whole)| first(whole)) else { return High::Own };
    let tall = inches(&tag, "val").map_or(0, |high| (high * 254.0 + 0.5).clamp(0.0, f32::from(*walls::HIGH.end())) as u16);
    match said(&tag, "hRule") { _ if tall == 0 => High::Own, Some("auto") => High::Own, Some("exact") => High::Exact(tall), _ => High::Least(tall) }
}

/// What a table's style says: of all cells, and of its parts; and how many rows and columns a band has.
struct Style { whole: Layer, parts: [Option<Layer>; 12], bands: [u32; 2] }
impl Style {
    fn of(styles: &Styles, name: &str) -> Style {
        let mut chain: Vec<&str> = Vec::new();
        let mut next = styles.table(name);
        while let Some((based, raw)) = next.filter(|_| chain.len() < BASED) { chain.push(raw); next = if based.is_empty() { None } else { styles.table(based).filter(|(_, other)| !core::ptr::eq(*other, raw)) }; }
        let mut style = Style { whole: Layer::default(), parts: [None; 12], bands: [1; 2] };
        // The one it is based on says less than what is based on it.
        for raw in chain.into_iter().rev() {
            for (name, whole) in children(raw) {
                match name {
                    "w:tblPr" | "w:tcPr" => { style.whole = style.whole.with(Layer::of(inside(whole))); style.banded(inside(whole)); }
                    "w:tblStylePr" => if let Some(at) = first(whole).and_then(|tag| PARTS.iter().position(|part| said(&tag, "type") == Some(part))) {
                        for (name, whole) in children(inside(whole)) { if matches!(name, "w:tblPr" | "w:tcPr") { style.parts[at] = Some(style.parts[at].unwrap_or_default().with(Layer::of(inside(whole)))); } }
                    } else if first(whole).is_some_and(|tag| said(&tag, "type") == Some("wholeTable")) {
                        for (name, whole) in children(inside(whole)) { if matches!(name, "w:tblPr" | "w:tcPr") { style.whole = style.whole.with(Layer::of(inside(whole))); } }
                    },
                    _ => {}
                }
            }
        }
        style
    }
    fn banded(&mut self, raw: &str) {
        for (name, whole) in children(raw) {
            let Some(nth) = ["w:tblStyleRowBandSize", "w:tblStyleColBandSize"].iter().position(|other| *other == name) else { continue };
            if let Some(size) = first(whole).and_then(|tag| said(&tag, "val")?.trim().parse::<u32>().ok()).filter(|size| (1..1000).contains(size)) { self.bands[nth] = size; }
        }
    }
}

/// Which parts of its style a table shows: its first and last row and column, and its bands of rows and of columns.
fn shown(own: &str) -> [bool; 6] {
    let Some(tag) = children(own).into_iter().find(|(name, _)| *name == "w:tblLook").and_then(|(_, whole)| first(whole)) else { return [false, false, false, false, true, true] };
    let bits = said(&tag, "val").and_then(|bits| u32::from_str_radix(bits.trim(), 16).ok()).unwrap_or(0);
    let is = |name: &str, bit: u32| match said(&tag, name) { Some(own) => !matches!(own, "0" | "false" | "off"), None => bits & bit != 0 };
    [is("firstRow", 0x20), is("lastRow", 0x40), is("firstColumn", 0x80), is("lastColumn", 0x100), !is("noHBand", 0x200), !is("noVBand", 0x400)]
}

/// A cell, and what is said in the file of its row and of itself; of one that takes several rows, also in the last of them.
#[derive(Clone, Copy)]
pub struct One<'a> { pub cell: Cell, pub row: &'a str, pub own: &'a str, pub foot: &'a str, /** It is in the file, and no room between others. */ pub there: bool }

/// How a line is said to be, and by what: by the table, by a part of its style, or by the cell itself.
type Line = (Stroke, u8);

/// How the cells of a table look of which `own` is said. The rows and the columns begin at 0.
pub fn given(styles: &Styles, own: &str, cells: &[One]) -> Vec<Walls> {
    let (rows, columns) = cells.iter().fold((0, 0), |(rows, columns), one| (rows.max(one.cell.row + u32::from(one.cell.down)), columns.max(u32::from(one.cell.column) + u32::from(one.cell.across))));
    let name = children(own).into_iter().find(|(name, _)| *name == "w:tblStyle").and_then(|(_, whole)| first(whole)).and_then(|tag| said(&tag, "val").map(String::from)).unwrap_or_default();
    let mut style = Style::of(styles, &name);
    style.banded(own);
    let [first_row, last_row, first_column, last_column, flat, tall] = shown(own);
    // All rows of the table's head are what the style has for the first one: so Word tells of them (`w:cnfStyle`).
    let heads = if first_row { cells.iter().filter(|one| one.cell.head).map(|one| one.cell.row + 1).max().unwrap_or(1) } else { 0 };
    let table = Layer::of(own);
    let mut known: BTreeMap<&str, Layer> = BTreeMap::new();
    let mut of = |raw| *known.entry(raw).or_insert_with(|| Layer::of(raw));
    let mut said: BTreeMap<&str, (Layer, High)> = BTreeMap::new();
    let mut lines: Vec<[Line; 4]> = Vec::with_capacity(cells.len());
    let mut all: Vec<Walls> = Vec::with_capacity(cells.len());
    for one in cells {
        let cell = one.cell;
        let (row, column, below, beside) = (cell.row, u32::from(cell.column), cell.row + u32::from(cell.down), u32::from(cell.column) + u32::from(cell.across));
        let (other, high) = *said.entry(one.row).or_insert_with(|| (children(one.row).into_iter().filter(|(name, _)| *name == "w:tblPrEx").fold(Layer::default(), |all, (_, whole)| all.with(Layer::of(inside(whole)))), high(one.row)));
        let (mut seen, mut ground, mut stand, mut room): ([Line; 4], _, _, _) = ([(NONE, 0); 4], None, Stand::Top, [0, 19, 0, 19]);
        if one.there {
            let edges = [row == 0, beside >= columns, below >= rows, column == 0];
            let mut take = |layer: &Layer, edges: [bool; 4], by: u8| {
                for side in 0..4 {
                    if let Some(line) = if edges[side] { layer.lines[side] } else { layer.within[side % 2] } { seen[side] = (line, by); }
                    if let Some(own) = layer.room[side] { room[side] = own; }
                }
                if let Some(own) = layer.ground { ground = own; }
                if let Some(own) = layer.stand { stand = own; }
            };
            take(&style.whole, edges, 0);
            // A table's own ground is behind that of the parts of its style, and one that it has not is none of theirs.
            for layer in [&table, &other] { if layer.ground.flatten().is_some() { take(&Layer { ground: layer.ground, ..Layer::default() }, edges, 0); } }
            // A band has some rows, or columns, those of the head and of the end not among them.
            let band = |on: bool, at: u32, end: u32, from: u32, after: bool, all: u32, size: u32| {
                if !on || at < from || after && end >= all { return None; }
                let nth = (at - from) / size;
                Some((nth % 2, from + nth * size, (from + (nth + 1) * size).min(all - u32::from(after))))
            };
            let mut part = |nth: usize, edges: [bool; 4]| if let Some(layer) = &style.parts[nth] { take(layer, edges, 1); };
            if let Some((odd, from, to)) = band(tall, column, beside, u32::from(first_column), last_column, columns, style.bands[1]) { part(odd as usize, [edges[ABOVE], beside >= to, edges[BELOW], column == from]); }
            if let Some((odd, from, to)) = band(flat, row, below, heads, last_row, rows, style.bands[0]) { part(2 + odd as usize, [row == from, edges[RIGHT], below >= to, edges[LEFT]]); }
            let (top, bottom, left, right) = (row < heads, last_row && below >= rows, first_column && column == 0, last_column && beside >= columns);
            if top { part(4, [row == 0, edges[RIGHT], below >= heads, edges[LEFT]]); }
            if bottom { part(5, [true, edges[RIGHT], true, edges[LEFT]]); }
            if left { part(6, [edges[ABOVE], true, edges[BELOW], true]); }
            if right { part(7, [edges[ABOVE], true, edges[BELOW], true]); }
            for (nth, is) in [top && left, top && right, bottom && left, bottom && right].into_iter().enumerate() { if is { part(8 + nth, [true; 4]); } }
            for layer in [&table, &other] { take(&Layer { ground: None, ..*layer }, edges, 0); }
            // Where a cell of several rows ends its last row says how.
            let (own, foot) = (of(one.own), of(one.foot));
            take(&own, [true; 4], 2);
            if let Some(line) = foot.lines[BELOW] { seen[BELOW] = (line, 2); }
        }
        all.push(Walls { lines: seen.map(|(line, _)| line), ground: Walls::grounded(ground, cell.head), stand, high, room }.sound());
        lines.push(seen);
    }
    walls::agreed(&cells.iter().map(|one| one.cell).collect::<Vec<_>>(), &mut all, &|nth, side| lines[nth][side].1);
    all
}

/// What is to be said of a cell that looks as the one does, for it to look as the other; not how high its row is.
pub fn lacks(is: &Walls, want: &Walls, head: bool) -> Told {
    let ground = want.behind(head);
    Told {
        lines: core::array::from_fn(|side| Some(want.lines[side]).filter(|line| *line != is.lines[side])), room: core::array::from_fn(|side| Some(want.room[side]).filter(|room| *room != is.room[side])),
        ground: (is.behind(head) != ground).then(|| ground.map_or(Ground::Bare, Ground::Ink)), stand: Some(want.stand).filter(|stand| *stand != is.stand), high: None,
    }
}

pub fn line(name: &str, line: Stroke, room: u16) -> String {
    if line.thick == 0 { return format!("<{name} w:val=\"nil\"/>"); }
    let [r, g, b] = line.ink;
    format!("<{name} w:val=\"{}\" w:sz=\"{}\" w:space=\"{room}\" w:color=\"{r:02X}{g:02X}{b:02X}\"/>", match line.drawn { Drawn::Solid => "single", Drawn::Dotted => "dotted", Drawn::Dashed => "dashed", Drawn::Double => "double" }, line.thick)
}
fn wide(name: &str, room: u16) -> String { format!("<{name} w:w=\"{}\" w:type=\"dxa\"/>", super::section::twips(room)) }
/// What a table says of itself in which most cells look so.
pub fn table(most: &Walls) -> String {
    let [above, right, below, left] = most.lines;
    let lines: String = [("w:top", above), ("w:left", left), ("w:bottom", below), ("w:right", right), ("w:insideH", below), ("w:insideV", right)].into_iter().map(|(name, own)| line(name, own, 0)).collect();
    let room: String = [("w:top", ABOVE), ("w:left", LEFT), ("w:bottom", BELOW), ("w:right", RIGHT)].into_iter().map(|(name, side)| wide(name, most.room[side])).collect();
    format!("<w:tblBorders>{lines}</w:tblBorders><w:tblCellMar>{room}</w:tblCellMar>")
}
/// A ground, or none.
pub fn behind(ground: Ground) -> String {
    let fill = match ground { Ground::Ink([r, g, b]) => format!("{r:02X}{g:02X}{b:02X}"), _ => "auto".into() };
    format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/>")
}
/// Says it in what is said of a cell.
pub fn say(own: &mut super::writing::Said, more: &Told) {
    let sides = |own: &super::writing::Said, name: &str, new: [Option<String>; 4]| {
        let mut all = own.iter().find(|(other, _)| other == name).map(|(_, whole)| told(inside(whole))).unwrap_or_default();
        for (side, new) in new.into_iter().enumerate() { if let Some(new) = new { super::writing::drop(&mut all, &SIDES[side]); put(&mut all, SIDES[side][0], &LINES, new); } }
        around(name, &joined(&all))
    };
    if more.lines.iter().any(Option::is_some) { let all = sides(own, "w:tcBorders", core::array::from_fn(|side| more.lines[side].map(|own| line(SIDES[side][0], own, 0)))); put(own, "w:tcBorders", &CELL, all); }
    if more.room.iter().any(Option::is_some) { let all = sides(own, "w:tcMar", core::array::from_fn(|side| more.room[side].map(|own| wide(SIDES[side][0], own)))); put(own, "w:tcMar", &CELL, all); }
    match more.ground { None => {} Some(ground) => put(own, "w:shd", &CELL, behind(ground)) }
    if let Some(stand) = more.stand { put(own, "w:vAlign", &CELL, format!("<w:vAlign w:val=\"{}\"/>", ["top", "center", "bottom"][stand as usize])); }
}
/// What is said of a row, with another height.
pub fn tall(row: &str, high: High) -> String {
    let mut own = told(row);
    super::writing::drop(&mut own, &["w:trHeight"]);
    let (tall, rule) = match high { High::Own => return joined(&own), High::Least(tall) => (tall, "atLeast"), High::Exact(tall) => (tall, "exact") };
    // It goes before what tells that the row came or went.
    let at = own.iter().position(|(name, _)| matches!(name.as_str(), "w:ins" | "w:del" | "w:trPrChange")).unwrap_or(own.len());
    own.insert(at, ("w:trHeight".into(), format!("<w:trHeight w:val=\"{}\" w:hRule=\"{rule}\"/>", super::section::twips(tall))));
    joined(&own)
}
