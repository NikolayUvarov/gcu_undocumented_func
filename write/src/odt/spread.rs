//! How a table of an OpenDocument text is spread out (258-APP-0359): the widths of its columns and where it stands, read from
//! the styles of the table and of its columns, and said in such.
use super::styles::{inches, Family, Parts, Styles};
use super::writing::{drop, told};
use crate::doc::*;
use crate::office::xml::{attributes, put, value, Attributes};
use crate::paper::millimetres;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::xml::{local, Event, Reader};

const WIDE: &str = "style:column-width";
const OPTIMAL: &str = "style:use-optimal-column-width";
const RELATIVE: &str = "style:rel-column-width";

/// What is said of each column in the elements before a table's rows, `count` of them.
pub fn columns(ahead: &str, count: usize) -> Vec<Attributes> {
    let (mut all, mut reader) = (Vec::new(), Reader::new(ahead.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if local(tag.name) != b"table-column" { continue; }
        let mut own = attributes(&tag);
        let again = value(&own, "table:number-columns-repeated").and_then(|many| many.parse().ok()).unwrap_or(1usize).max(1);
        drop(&mut own, &["table:number-columns-repeated"]);
        all.extend(core::iter::repeat_n(own, again.min(count.saturating_sub(all.len()))));
    }
    all
}

fn percent(text: &str) -> Option<f32> { text.trim().strip_suffix('%')?.trim().parse().ok().filter(|part: &f32| *part > 0.0) }

/// `style`: that of the table; `columns`: what is said of each.
pub fn read(styles: &Styles, style: &str, columns: &[Attributes]) -> Spread {
    let of = |names: &[&str]| styles.first(Family::Table, style, names);
    let align = of(&["table:align"]).map_or(String::new(), |(_, align)| align);
    let left = of(&["fo:margin-left", "fo:margin"]).filter(|(_, room)| !room.contains('%')).map_or(0.0, |(_, room)| inches(&room));
    let right = of(&["fo:margin-right", "fo:margin"]).filter(|(_, room)| !room.contains('%')).map_or(0.0, |(_, room)| inches(&room));
    // As wide as the text, but for what is told to be left beside it.
    let whole = matches!(align.as_str(), "margins" | "") && (left + right).abs() < 0.004;
    // The nearer style of those that say one or the other.
    let mut part = if whole { Some(1.0) } else { styles.parted(style).and_then(|part| percent(&part)).map(|part| part / 100.0) };
    let mut optimal = !columns.is_empty();
    let mut wide: Vec<f32> = columns.iter().map(|own| {
        let name = value(own, "table:style-name").unwrap_or("");
        optimal &= styles.first(Family::Column, name, &[OPTIMAL]).is_some_and(|(_, said)| said == "true");
        styles.first(Family::Column, name, &[WIDE]).map_or(0.0, |(_, wide)| inches(&wide)).max(0.0)
    }).collect();
    // Parts of the table's width, where nothing else is told.
    if wide.iter().any(|&own| own <= 0.0) {
        let parts: Vec<f32> = columns.iter().filter_map(|own| styles.first(Family::Column, value(own, "table:style-name").unwrap_or(""), &[RELATIVE])?.1.trim().strip_suffix('*')?.trim().parse().ok().filter(|part: &f32| part.is_finite() && *part > 0.0)).collect();
        if parts.len() == columns.len() {
            let all = of(&["style:width"]).map_or(0.0, |(_, wide)| inches(&wide)) / parts.iter().sum::<f32>();
            if part.is_none() && all <= 0.0 { part = Some(1.0); }
            wide = parts.into_iter().map(|part| if all > 0.0 { part * all } else { part }).collect();
        }
    }
    let bounded = |columns: Vec<u16>, range: core::ops::RangeInclusive<u16>| columns.into_iter().map(|own| own.clamp(*range.start(), *range.end())).collect::<Vec<u16>>();
    let (columns, part) = if optimal || wide.len() > COLUMNS || wide.iter().any(|&own| own <= 0.0) { (Vec::new(), false) } else { match part {
        Some(part) => (bounded(Spread::shares(&wide, part * 1000.0), PART), true),
        None => (bounded(wide.iter().map(|own| (own * 254.0 + 0.5) as u16).collect(), COLUMN), false),
    } };
    let indent = left * 254.0;
    let align = match align.as_str() { "center" => Align::Centre, "right" => Align::Right, _ => Align::Own };
    let indent = ((indent + if indent < 0.0 { -0.5 } else { 0.5 }) as i32).clamp(i32::from(*INDENT.start()), i32::from(*INDENT.end())) as i16;
    Spread { columns, part, align, indent }.sound().unwrap_or_default()
}

/// A table's style for one that is spread out so. `wide`: how wide its columns are where the text is.
pub fn dressed(parts: &mut Parts, spread: &Spread, wide: &[u16]) {
    drop(&mut parts.block, &["style:rel-width", "fo:margin", "fo:margin-right"]);
    let whole: u32 = spread.columns.iter().map(|&own| u32::from(own)).sum();
    let all = spread.part && (998..=1002).contains(&whole) && spread.align == Align::Own && spread.indent == 0;
    put(&mut parts.block, "style:width", &long(wide.iter().map(|&own| i32::from(own)).sum()));
    if spread.part && !all { put(&mut parts.block, "style:rel-width", &format!("{}%", tenths(whole))); }
    put(&mut parts.block, "table:align", match spread.align { _ if all => "margins", Align::Centre => "center", Align::Right => "right", _ => "left" });
    put(&mut parts.block, "fo:margin-left", &long(spread.indent.into()));
    if all { put(&mut parts.block, "fo:margin-right", "0mm"); }
}
/// The style of a column; `own`: nothing else is said of how wide it is.
pub fn column(wide: u16, own: bool) -> Parts {
    let mut block = told(&format!("{WIDE}=\"{}\"", long(wide.into())));
    if own { put(&mut block, OPTIMAL, "true"); }
    Parts { block, ..Parts::default() }
}

fn tenths(n: u32) -> String { if n % 10 == 0 { format!("{}", n / 10) } else { format!("{}.{}", n / 10, n % 10) } }
fn long(n: i32) -> String { format!("{}{}mm", if n < 0 { "-" } else { "" }, if n.unsigned_abs() < 65_536 { millimetres(n.unsigned_abs() as u16) } else { tenths(n.unsigned_abs()) }) }
