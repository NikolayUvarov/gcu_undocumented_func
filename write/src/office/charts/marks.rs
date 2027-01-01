//! The small things of a chart: what stands at a line's numbers, what is said of them, and the legend.
use super::{long, plain, written, Chart, Legend, Line, Look, Marker, Series, Sheet, Side, Sign, Sort, Stack, Tells, Type, Words, HIGH};
use alloc::string::String;
use alloc::vec::Vec;
use core::f64::consts::PI;
use mind::outline::{ceil, floor, Path};
use mind::voice::math::{cos, sin};

/// A sign around a point.
pub fn sign(path: &mut Path, sign: Sign, (x, y): (f64, f64), size: f64) {
    let r = size / 2.0;
    let mut lines = |all: &[[f64; 4]]| for [a, b, c, d] in all { path.move_to(x + a * r, y + b * r); path.line_to(x + c * r, y + d * r); };
    match sign {
        Sign::Cross => lines(&[[-1.0, -1.0, 1.0, 1.0], [-1.0, 1.0, 1.0, -1.0]]),
        Sign::Star => lines(&[[-1.0, -1.0, 1.0, 1.0], [-1.0, 1.0, 1.0, -1.0], [0.0, -1.0, 0.0, 1.0]]),
        Sign::Plus => lines(&[[-1.0, 0.0, 1.0, 0.0], [0.0, -1.0, 0.0, 1.0]]),
        Sign::Dash => path.rectangle(x - r, y - r / 4.0, size, r / 2.0),
        Sign::Square => path.rectangle(x - r, y - r, size, size),
        Sign::Circle => { path.move_to(x + r, y); path.arc([r, r], 0.0, 2.0 * PI); path.close(); }
        Sign::Diamond => { path.move_to(x, y - r); path.line_to(x + r, y); path.line_to(x, y + r); path.line_to(x - r, y); path.close(); }
        Sign::Triangle => { path.move_to(x, y - r); path.line_to(x + r, y + r); path.line_to(x - r, y + r); path.close(); }
    }
}
/// The signs of a series at these places, those that look alike as one outline.
pub fn signs(to: &mut Sheet, series: &Series, places: &[(usize, (f64, f64))]) {
    let Some(marker) = series.marker else { return };
    let mut usual = Path::default();
    for &(nth, at) in places {
        match series.looks.get(&nth).filter(|look| look.ground.is_some()) {
            Some(look) => { let mut one = Path::default(); sign(&mut one, marker.sign, at, marker.size); to.shape(one, Look { ground: look.ground, line: marker.look.line }); }
            None => sign(&mut usual, marker.sign, at, marker.size),
        }
    }
    to.shape(usual, marker.look);
}

/// Words in lines that are no longer, as far as they have blanks.
pub fn wrapped(words: &str, how: &Type, wide: f64) -> Words {
    let mut lines: Vec<String> = Vec::new();
    for line in words.split('\n') {
        let mut now = String::new();
        for word in line.split_whitespace() {
            if !now.is_empty() && long(&now, how) + long(" ", how) + long(word, how) > wide { lines.push(core::mem::take(&mut now)); }
            if !now.is_empty() { now.push(' '); }
            now.push_str(word);
        }
        lines.push(now);
    }
    Words::of(&lines.join("\n"), how)
}

/// What is said of a number: `part` of all.
pub fn said(tells: &Tells, series: &Series, nth: usize, name: &str, value: f64, part: f64) -> Words {
    if let Some(words) = &tells.words { return words.clone(); }
    let mut parts: Vec<String> = Vec::new();
    if tells.series { parts.push(series.name.clone()); }
    if tells.place { parts.push(name.into()); }
    let format = tells.format.as_deref().filter(|format| !format.eq_ignore_ascii_case("general"));
    if tells.value { parts.push(written(value, format.unwrap_or(&series.format))); }
    if tells.size { if let Some(size) = series.sizes.get(nth).copied().flatten() { parts.push(plain(size)); } }
    // The format of a share with its number is that of the number.
    if tells.share { parts.push(written(part, format.filter(|format| !tells.value && format.contains('%')).unwrap_or("0%"))); }
    parts.retain(|part| !part.is_empty());
    Words::of(&parts.join(if tells.between.is_empty() { ", " } else { &tells.between }), &tells.how)
}
/// Puts it over all else, with this part of it at a point.
pub fn tell(to: &mut Sheet, tells: &Tells, words: Words, at: (f64, f64), side: (f64, f64), (wide, high): (f64, f64)) {
    if words.is_empty() { return; }
    let at = (at.0 + tells.far.0 * wide, at.1 + tells.far.1 * high);
    let mut own = Sheet::default();
    let (long, tall) = (words.long(), words.high());
    let (long, tall) = if tells.turn == 0.0 { (long, tall) } else { let (sin, cos) = (sin(tells.turn * PI / 180.0).abs(), cos(tells.turn * PI / 180.0).abs()); (long * cos + tall * sin, long * sin + tall * cos) };
    own.plate([at.0 - long * side.0 - 2.0, at.1 - tall * side.1 - 1.0, long + 4.0, tall + 2.0], tells.look);
    if tells.turn == 0.0 { own.words(words, at, side); } else { own.turned(words, (at.0 - long * (side.0 - 0.5), at.1 - tall * (side.1 - 0.5)), tells.turn); }
    to.over.append(&mut own.marks);
}

/// What stands beside a name in the legend.
enum Key { Ground(Look), Line(Option<Line>, Option<Marker>) }
fn entries(chart: &Chart, legend: &Legend) -> Vec<(String, Key)> {
    let mut all = Vec::new();
    for group in &chart.groups {
        let lined = matches!(group.sort, Sort::Lines | Sort::Points | Sort::Web { filled: false });
        let first = all.len();
        // A pie says what its slices are.
        let places = group.vary && !lined && (group.series.len() == 1 || matches!(group.sort, Sort::Pie { .. }));
        if let Some(one) = group.series.first().filter(|_| places) {
            let count = group.series.iter().map(|one| one.values.len()).max().unwrap_or(0).max(if matches!(group.sort, Sort::Pie { .. }) { chart.names.len() } else { 0 });
            for nth in 0..count { all.push((chart.names.get(nth).cloned().unwrap_or_else(|| plain(nth as f64 + 1.0)), Key::Ground(one.look(nth)))); }
        } else {
            for one in &group.series { all.push((one.name.clone(), if lined { Key::Line(one.look.line, one.marker) } else { Key::Ground(one.look) })); }
            // Beside the chart they are in the order they stand there.
            let stacked = matches!(group.sort, Sort::Bars { .. } | Sort::Area | Sort::Lines) && group.stack != Stack::Beside;
            if matches!(legend.side, Side::Right | Side::Left | Side::Corner) && stacked != (group.sort == Sort::Bars { lying: true }) { all[first..].reverse(); }
        }
    }
    let mut nth = 0;
    all.retain(|_| { nth += 1; !legend.without.contains(&(nth - 1)) });
    all
}
/// How the entries of a legend stand: in so many columns and lines.
struct Laying { how: Type, names: Vec<Words>, key: f64, gap: f64, apart: f64, columns: usize, lines: usize, line: f64, widths: Vec<f64>, beside: bool }
/// At which side it is. One that has a place of its own is at the side where that is, or at none.
fn side_of(legend: &Legend, wide: f64, high: f64) -> Option<Side> {
    let Some([x, y, part, down]) = legend.at.filter(|at| at[2] > 0.0 && at[3] > 0.0) else { return Some(legend.side) };
    let (across, middle, lies) = (x + part / 2.0, y + down / 2.0, part * wide > down * high * 1.5);
    if lies && middle < 0.35 { Some(Side::Top) } else if lies && middle > 0.65 { Some(Side::Bottom) } else if across > 0.65 { Some(Side::Right) } else if across < 0.35 { Some(Side::Left) } else { None }
}
/// How they stand with words so written, and how high its place is.
fn laying(how: &Type, legend: &Legend, all: &[(String, Key)], room: [f64; 4], side: Option<Side>, (wide, high): (f64, f64)) -> (Laying, f64) {
    let (size, sized) = (how.size, legend.at.filter(|at| at[2] > 0.0 && at[3] > 0.0));
    let key = if all.iter().any(|(_, key)| matches!(key, Key::Line(..))) { size * 2.2 } else { size * 0.6 };
    let (gap, apart) = (size * 0.35, size * 0.9);
    let beside = matches!(side, Some(Side::Right | Side::Left | Side::Corner) | None);
    let space = sized.map_or(if beside { wide * 0.4 } else { room[2] - room[0] }, |at| at[2] * wide).max(size * 3.0);
    let names: Vec<Words> = all.iter().map(|(name, _)| wrapped(name, how, space - key - gap)).collect();
    let most = names.iter().map(Words::long).fold(0.0, f64::max) + key + gap;
    let line = names.iter().map(Words::high).fold(0.0, f64::max) * 1.15;
    let tall = sized.map_or(room[3] - room[1], |at| at[3] * high);
    // As few columns as have room beside it, as many as there is room for under it.
    let count = all.len();
    let whole = names.iter().map(|name| name.long() + key + gap).sum::<f64>();
    let fit = floor((space + apart + 0.5) / (most + apart)).max(1.0) as usize;
    let down = floor((tall + 0.5) / line).max(1.0) as usize;
    // What nearly has room in one line stands in one, closer to each other.
    let one = !beside && whole + size * 0.3 * (count - 1) as f64 <= space * 1.05;
    let apart = if one { apart.min((space - whole) / (count.max(2) - 1) as f64).max(size * 0.3) } else { apart };
    let columns = if one { count } else if sized.is_some() { count.div_ceil(floor((tall + 0.5) / (line * 0.75)).max(1.0) as usize).min(fit).max(if beside { 1 } else { fit.min(count) }) } else if beside { count.div_ceil(down).min(fit.max(3)) } else { fit.min(count) }.max(1);
    let lines = count.div_ceil(columns);
    // One line is as long as its names are.
    let widths = if lines == 1 { names.iter().map(|name| name.long() + key + gap).collect() } else { alloc::vec![most; columns] };
    (Laying { how: how.clone(), names, key, gap, apart, columns, lines, line, widths, beside }, tall)
}
/// Draws the legend and takes its room.
pub fn legend(chart: &Chart, to: &mut Sheet, room: &mut [f64; 4], (wide, high): (f64, f64)) {
    let Some(legend) = &chart.legend else { return };
    let all = entries(chart, legend);
    if all.is_empty() { return; }
    // One that says only where it begins is as large as it needs.
    let sized = legend.at.filter(|at| at[2] > 0.0 && at[3] > 0.0);
    // Words that have no room in the place the file says are made smaller.
    let mut laid = None;
    for part in [1.0, 0.9, 0.8, 0.7, 0.6] {
        let (own, tall) = laying(&Type { size: legend.how.size * part, ..legend.how.clone() }, legend, &all, *room, side_of(legend, wide, high), (wide, high));
        let fits = sized.is_none() || own.line * own.lines as f64 * 0.8 <= tall;
        laid = Some((own, tall));
        if fits { break; }
    }
    let Some((Laying { how, names, key, gap, apart, columns, lines, line, widths, beside }, tall)) = laid else { return };
    let (side, size) = (side_of(legend, wide, high), how.size);
    // Where they are to have less room than that they stand closer.
    let line = if sized.is_some() { line.min(tall / lines as f64).max(line * 0.75) } else { line };
    let (long, deep) = (widths.iter().sum::<f64>() + apart * (columns - 1) as f64, line * lines as f64);
    let middle = (room[1] + room[3]) / 2.0;
    let (left, top) = match (legend.at, legend.side) {
        (Some([x, y, part, down]), _) => (x * wide + (part * wide - long).max(0.0) / 2.0, y * high + (down * high - deep).max(0.0) / 2.0),
        (_, Side::Right) => (room[2] - long, middle - deep / 2.0),
        (_, Side::Corner) => (room[2] - long, room[1]),
        (_, Side::Left) => (room[0], middle - deep / 2.0),
        (_, Side::Top) => ((wide - long) / 2.0, room[1]),
        (_, Side::Bottom) => ((wide - long) / 2.0, room[3] - deep),
    };
    match sized { Some([x, y, part, down]) => to.plate([x * wide, y * high, part * wide, down * high], legend.look), None => to.plate([left - 3.0, top - 1.0, long + 6.0, deep + 2.0], legend.look) }
    for (nth, ((_, key_of), name)) in all.iter().zip(names).enumerate() {
        let (column, row) = if beside { (nth / lines, nth % lines) } else { (nth % columns, nth / columns) };
        let x = left + widths[..column].iter().sum::<f64>() + apart * column as f64;
        let y = top + line * (row as f64 + 0.5);
        if y + line / 2.0 > high + 1.0 { break; }
        match key_of {
            Key::Ground(look) => { let side = size * 0.6; to.plate([x + (key - side) / 2.0, y - side / 2.0, side, side], *look); }
            Key::Line(drawn, marker) => {
                to.rule(&[[x, y, x + key, y]], *drawn);
                if let Some(marker) = marker { let mut path = Path::default(); sign(&mut path, marker.sign, (x + key / 2.0, y), marker.size.min(line)); to.shape(path, marker.look); }
            }
        }
        to.words(name, (x + key + gap, y), (0.0, 0.5));
    }
    if legend.over || legend.at.is_some() && chart.at.is_some() { return; }
    let pad = size * 0.6;
    // One that has a place of its own takes the room at the side it is at.
    match side {
        None => {}
        Some(Side::Right | Side::Corner) => room[2] = (left - pad).min(room[2]).max(room[0] + wide * 0.2),
        Some(Side::Left) => room[0] = (left + long + pad).max(room[0]).min(room[2] - wide * 0.2),
        Some(Side::Top) => room[1] = (top + deep + pad).max(room[1]).min(room[3] - high * 0.2),
        Some(Side::Bottom) => room[3] = (top - pad).min(room[3]).max(room[1] + high * 0.2),
    }
}

/// Which names have room, if each has so much: every so manyth, in lines or turned.
/// `most`: how long a line of a turned one is.
pub struct Fit { pub skip: usize, pub turn: f64, pub high: f64, pub wide: f64, pub most: f64 }
/// How names stand under an axis, so much apart.
pub fn fitted(names: &[String], how: &Type, apart: f64, turn: Option<f64>, skip: Option<usize>, most: f64) -> Fit {
    let word = |name: &String| name.split_whitespace().map(|word| long(word, how)).fold(0.0, f64::max);
    let (longest, whole) = (names.iter().map(word).fold(0.0, f64::max), names.iter().map(|name| long(name, how)).fold(0.0, f64::max));
    let line = how.size * HIGH;
    let free = apart * skip.unwrap_or(1) as f64;
    let turn = match turn { Some(turn) => turn, None if whole <= free || longest <= free * 0.98 && names.len() < 40 => 0.0, None if skip.is_none() && names.iter().all(|name| !name.contains(' ')) && names.len() > 24 && whole * 6.0 < apart * names.len() as f64 => 0.0, None => -45.0 };
    if turn == 0.0 {
        // Where none has room for its longest word, some go.
        let skip = skip.unwrap_or_else(|| (ceil((longest + 2.0) / apart.max(0.01)) as usize).max(1));
        let high = names.iter().step_by(skip).map(|name| wrapped(name, how, apart * skip as f64 - 2.0).high()).fold(line, f64::max);
        return Fit { skip, turn, high: high.min(most.max(line)), wide: whole.min(apart * skip as f64), most: f64::MAX };
    }
    let (sin, cos) = (sin(turn * PI / 180.0).abs(), cos(turn * PI / 180.0).abs());
    let skip = skip.unwrap_or_else(|| (ceil(line / sin.max(0.2) / apart.max(0.01)) as usize).max(1));
    let most = most / sin.max(0.2);
    let (whole, line) = names.iter().step_by(skip).map(|name| wrapped(name, how, most)).fold((0.0, line), |(wide, high): (f64, f64), name| (wide.max(name.long()), high.max(name.high())));
    Fit { skip, turn, high: whole * sin + line * cos, wide: whole * cos + line * sin, most }
}
