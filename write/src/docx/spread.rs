//! How a table of a `.docx` file is spread out (258-APP-0359): the widths of its columns and where it stands, read and said.
use super::section::{inches, twips};
use super::styles::{inside, side};
use super::writing::{drop, joined, put, told};
use crate::doc::*;
use crate::office::xml::{children, first};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::said;
use mind::xml::Tag;

/// The order of what is said of a table (ECMA-376-1, 17.4.59).
const TABLE: [&str; 18] = ["w:tblStyle", "w:tblpPr", "w:tblOverlap", "w:bidiVisual", "w:tblStyleRowBandSize", "w:tblStyleColBandSize", "w:tblW", "w:jc", "w:tblCellSpacing", "w:tblInd", "w:tblBorders", "w:shd", "w:tblLayout", "w:tblCellMar", "w:tblLook", "w:tblCaption", "w:tblDescription", "w:tblPrChange"];
/// The room beside the words of a cell that no table says anything of, in inches.
const BESIDE: f32 = 0.075;

/// What a file says of a width.
#[derive(Clone, Copy, PartialEq)]
enum Says { /** Inches. */ Long(f32), /** A part of what is around it. */ Part(f32), Nothing }
fn width(tag: &Tag) -> Says {
    let part = |n: f32| if n > 0.0 { Says::Part(n) } else { Says::Nothing };
    match said(tag, "type") {
        Some("auto" | "nil") => Says::Nothing,
        Some("pct") => said(tag, "w").and_then(|w| match w.trim().strip_suffix('%') { Some(n) => n.parse::<f32>().ok().map(|n| n / 100.0), None => w.trim().parse::<f32>().ok().map(|n| n / 5000.0) }).map_or(Says::Nothing, part),
        _ => inches(tag, "w").filter(|&n| n > 0.0).map_or(Says::Nothing, Says::Long),
    }
}
fn of<'a>(raw: &'a str, name: &str) -> Option<Tag<'a>> { children(raw).into_iter().find(|(other, _)| *other == name).and_then(|(_, whole)| first(whole)) }
fn tenths(inches: f32) -> f32 { inches * 254.0 }
fn rounded(n: f32) -> i32 { (n + if n < 0.0 { -0.5 } else { 0.5 }) as i32 }

// How far in the words of its cells begin.
fn beside(own: &str) -> f32 {
    children(own).into_iter().find(|(name, _)| *name == "w:tblCellMar").and_then(|(_, whole)| children(inside(whole)).into_iter().find(|(name, _)| matches!(*name, "w:left" | "w:start"))).and_then(|(_, whole)| first(whole)).and_then(|tag| inches(&tag, "w")).filter(|n| *n >= 0.0).unwrap_or(BESIDE)
}

/// What a table's own words and its grid say of it. `cells`: of each kind of cell its first column, how many it takes, and what is
/// said of it; `count`: the columns there are; `out`: its words begin where the text does.
pub fn read(own: &str, grid: &str, cells: &[(u16, u16, &str)], count: usize, out: bool) -> Spread {
    let align = of(own, "w:jc").and_then(|tag| side(&tag)).unwrap_or(Align::Own);
    let indent = of(own, "w:tblInd").filter(|tag| !matches!(said(tag, "type"), Some("pct" | "auto" | "nil"))).and_then(|tag| inches(&tag, "w")).unwrap_or(0.0) - if out { beside(own) } else { 0.0 };
    let (columns, part) = widths(own, grid, cells, count).unwrap_or_default();
    let clamped = |n: f32| rounded(tenths(n)).clamp(i32::from(*INDENT.start()), i32::from(*INDENT.end())) as i16;
    Spread { columns, part, align, indent: clamped(indent) }.sound().unwrap_or_default()
}

fn widths(own: &str, grid: &str, cells: &[(u16, u16, &str)], count: usize) -> Option<(Vec<u16>, bool)> {
    if count == 0 || count > COLUMNS { return None; }
    let whole = of(own, "w:tblW").map_or(Says::Nothing, |tag| width(&tag));
    let fixed = of(own, "w:tblLayout").is_some_and(|tag| said(&tag, "type") == Some("fixed"));
    let mut grid: Vec<f32> = children(grid).into_iter().filter(|(name, _)| *name == "w:gridCol").map(|(_, whole)| first(whole).and_then(|tag| inches(&tag, "w")).unwrap_or(0.0).max(0.0)).collect();
    let mut told: Vec<Says> = alloc::vec![Says::Nothing; count];
    let mut any = false;
    for &(column, across, raw) in cells {
        let says = of(raw, "w:tcW").map_or(Says::Nothing, |tag| width(&tag));
        any |= says != Says::Nothing;
        if let Some(one) = told.get_mut(usize::from(column)).filter(|one| across == 1 && **one == Says::Nothing) { *one = says; }
    }
    let sum = |columns: &[f32]| columns.iter().sum::<f32>();
    let there = grid.len() >= count && sum(&grid[..count]) > 0.0;
    let near = |wide: f32| (sum(&grid) - wide).abs() <= wide * 0.05;
    // What the cells say, if all columns have such and in one manner.
    let long: Option<Vec<f32>> = told.iter().map(|one| if let Says::Long(n) = one { Some(*n) } else { None }).collect();
    let part: Option<Vec<f32>> = told.iter().map(|one| if let Says::Part(n) = one { Some(*n) } else { None }).collect();
    // A grid of even columns that is not as wide as the table was not reckoned: the cells say it then.
    let even = there && grid[..count].iter().all(|own| (own - grid[0]).abs() <= grid[0] * 0.01);
    let reckoned = there && match whole { Says::Long(wide) => near(wide), Says::Part(_) => !even || long.is_none() && part.is_none(), Says::Nothing => any || fixed };
    grid.truncate(count);
    let bounded = |columns: Vec<u16>, range: core::ops::RangeInclusive<u16>| columns.into_iter().map(|own| own.clamp(*range.start(), *range.end())).collect::<Vec<u16>>();
    let exactly = |columns: &[f32]| bounded(columns.iter().map(|&n| rounded(tenths(n)).clamp(0, 65_535) as u16).collect(), COLUMN);
    let shares = |columns: &[f32], whole: f32| bounded(Spread::shares(columns, whole * 1000.0), PART);
    match whole {
        Says::Part(whole) => { let columns = if reckoned { grid } else { part.or(long)? }; Some((shares(&columns, whole), true)) }
        _ if reckoned => Some((exactly(&grid), false)),
        Says::Long(whole) => { let columns = long.or(part).or(there.then_some(grid))?; let sum = sum(&columns); Some((exactly(&columns.iter().map(|own| own * whole / sum).collect::<Vec<_>>()), false)) }
        Says::Nothing => match (long, part) { (Some(long), _) => Some((exactly(&long), false)), (_, Some(part)) => { let whole = sum(&part); Some((shares(&part, whole), true)) } _ => None },
    }
}

/// What a table is to say of itself to be spread out so. `out`: its words begin where the text does unless it says otherwise.
pub fn dressed(own: &str, spread: &Spread, out: bool) -> String {
    let mut all = told(own);
    drop(&mut all, &["w:tblW", "w:jc", "w:tblInd"]);
    if spread.columns.is_empty() { drop(&mut all, &["w:tblLayout"]); }
    if !spread.columns.is_empty() { put(&mut all, "w:tblLayout", &TABLE, "<w:tblLayout w:type=\"fixed\"/>".into()); }
    put(&mut all, "w:tblW", &TABLE, wide("w:tblW", spread, 0..spread.columns.len()));
    match spread.align { Align::Centre => put(&mut all, "w:jc", &TABLE, "<w:jc w:val=\"center\"/>".into()), Align::Right => put(&mut all, "w:jc", &TABLE, "<w:jc w:val=\"right\"/>".into()), _ => {} }
    let indent = rounded(f32::from(spread.indent) / 254.0 * 1440.0 + if out && spread.align == Align::Own { beside(own) * 1440.0 } else { 0.0 });
    if indent != 0 { put(&mut all, "w:tblInd", &TABLE, format!("<w:tblInd w:w=\"{indent}\" w:type=\"dxa\"/>")); }
    joined(&all)
}

/// How wide these columns are, in an element of that name: of a part of the text's width the table is that, and a cell its part.
pub fn wide(name: &str, spread: &Spread, columns: Range<usize>) -> String {
    let own = spread.columns.get(columns).filter(|own| !own.is_empty());
    let (wide, sort) = match own {
        Some(own) if spread.part => { let sum = own.iter().map(|&one| u32::from(one)).sum::<u32>(); (if name == "w:tblW" { sum * 5 } else { (sum * 5000 + spread.whole() / 2) / spread.whole().max(1) }, "pct") }
        Some(own) => (own.iter().map(|&one| twips(one)).sum(), "dxa"),
        None => (0, "auto"),
    };
    format!("<{name} w:w=\"{wide}\" w:type=\"{sort}\"/>")
}
