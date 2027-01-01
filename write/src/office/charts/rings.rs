//! Charts around a middle: pies, rings and webs.
use super::axes::{bounds, scaled, told};
use super::marks::{said, signs, tell};
use super::{long, Chart, Look, Series, Sheet, Sort, Stands, Type, Words, HIGH};
use alloc::vec::Vec;
use core::f64::consts::PI;
use mind::outline::Path;
use mind::voice::math::{cos, sin};

/// Where the words of a slice stand in it, of its radius, and how far from it those outside are.
const INNER: f64 = 0.65;
const BESIDE: f64 = 3.0;
/// More words than these are not moved apart.
const CROWD: usize = 200;

/// A rectangle with round corners.
pub fn rounded([left, top, wide, high]: [f64; 4], far: f64) -> Path {
    let (mut path, far, quarter) = (Path::default(), far.min(wide / 2.0).min(high / 2.0), PI / 2.0);
    path.move_to(left + far, top);
    for (nth, (x, y)) in [(left + wide - far, top), (left + wide, top + high - far), (left + far, top + high), (left, top + far)].into_iter().enumerate() { path.line_to(x, y); path.arc([far, far], quarter * (nth as f64 - 1.0), quarter); }
    path.close();
    path
}

/// A point so far from the middle, `part` of the way around, from above to the right.
fn around((x, y): (f64, f64), far: f64, part: f64) -> (f64, f64) { let angle = (part - 0.25) * 2.0 * PI; (x + far * cos(angle), y + far * sin(angle)) }
/// A slice of a ring or of a pie.
fn slice(middle: (f64, f64), [inner, outer]: [f64; 2], from: f64, by: f64) -> Path {
    let (mut path, angle) = (Path::default(), |part: f64| (part - 0.25) * 2.0 * PI);
    let (a, b) = (around(middle, outer, from), around(middle, inner, from + by));
    if by > 0.999_99 {
        path.move_to(a.0, a.1); path.arc([outer, outer], angle(from), 2.0 * PI); path.close();
        if inner > 0.0 { path.move_to(b.0, b.1); path.arc([inner, inner], angle(from + by), -2.0 * PI); path.close(); }
        return path;
    }
    if inner > 0.0 { path.move_to(a.0, a.1); } else { path.move_to(middle.0, middle.1); path.line_to(a.0, a.1); }
    path.arc([outer, outer], angle(from), by * 2.0 * PI);
    if inner > 0.0 { path.line_to(b.0, b.1); path.arc([inner, inner], angle(from + by), -by * 2.0 * PI); }
    path.close();
    path
}

pub fn pie(chart: &Chart, to: &mut Sheet, [left, top, right, bottom]: [f64; 4], size: (f64, f64)) {
    let Some(group) = chart.groups.first() else { return };
    let Sort::Pie { first, hole } = group.sort else { return };
    to.plate([left, top, right - left, bottom - top], chart.plot);
    let parts = |one: &Series| -> Vec<f64> { let all: f64 = one.values.iter().flatten().map(|value| value.abs()).sum(); one.values.iter().map(|value| if all > 0.0 { value.unwrap_or(0.0).abs() / all } else { 0.0 }).collect() };
    // One pie has one series; rings have each their own, the first within.
    let series = if hole > 0.0 { &group.series[..] } else { &group.series[..group.series.len().min(1)] };
    if series.is_empty() { return; }
    let (wide, high) = (right - left, bottom - top);
    let name = |nth: usize| chart.names.get(nth).map_or("", |name| name.as_str());
    let words = |one: &Series, nth: usize, part: f64| one.told(nth).map(|tells| (tells.clone(), said(tells, one, nth, name(nth), one.values.get(nth).copied().flatten().unwrap_or(0.0), part).within(size.0 * 0.3)));
    // Whether words in the middle of a slice are all in it; `half`: where that is.
    let fits = |words: &Words, radius: f64, part: f64, half: f64| {
        let ((x, y), (a, b)) = (around((0.0, 0.0), 1.0, half), (words.long() / 2.0, words.high() / 2.0));
        part > 0.999 || [(-a, -b), (a, -b), (a, b), (-a, b)].iter().all(|(a, b)| { let (a, b) = (x * radius * INNER + a, y * radius * INNER + b); let far = mind::voice::math::sqrt(a * a + b * b); far <= radius && a * x + b * y >= far * cos(PI * part) })
    };
    // One that was moved is so from beyond the slice's end.
    let outer = |tells: &super::Tells, words: &Words, radius: f64, part: f64, half: f64| match tells.stands { _ if hole > 0.0 => false, Stands::Outside => true, Stands::Usual => tells.far != (0.0, 0.0) || !fits(words, radius, part, half), _ => false };
    let radius = wide.min(high) / 2.0;
    // What stands outside needs room: how large the pie is with it, at each of its words.
    let mut free = radius;
    for one in series {
        let mut from = first / 360.0;
        for (nth, part) in parts(one).into_iter().enumerate() {
            let (half, (x, y)) = (from + part / 2.0, around((0.0, 0.0), 1.0, from + part / 2.0));
            from += part;
            let Some((_, words)) = words(one, nth, part).filter(|(tells, words)| part > 0.0 && tells.far == (0.0, 0.0) && outer(tells, words, radius, part, half)) else { continue };
            for (way, long, room) in [(x.abs(), words.long(), wide / 2.0), (y.abs(), words.high(), high / 2.0)] { if way > 0.05 { free = free.min((room - long * (1.0 + way) / 2.0) / way - BESIDE); } }
        }
    }
    let out = series.iter().map(|one| one.outs.values().copied().fold(one.out, f64::max)).fold(0.0, f64::max).clamp(0.0, 400.0) / 100.0;
    let radius = if chart.at.is_some() && chart.inner { radius / (1.0 + out) } else { free.max(radius * 0.4) / (1.0 + out) };
    let middle = ((left + right) / 2.0, (top + bottom) / 2.0);
    let (inside, thick) = { let inside = radius * (hole / 100.0).clamp(0.0, 0.9); (inside, (radius - inside) / series.len() as f64) };
    let mut labels = Vec::new();
    for (ring, one) in series.iter().enumerate() {
        let mut from = first / 360.0;
        for (nth, part) in parts(one).into_iter().enumerate() {
            if part <= 0.0 { continue; }
            let moved = one.outs.get(&nth).copied().unwrap_or(one.out).clamp(0.0, 400.0) / 100.0;
            let middle = around(middle, radius * moved, from + part / 2.0);
            let sides = [inside + thick * ring as f64, inside + thick * (ring + 1) as f64];
            to.shape(slice(middle, sides, from, part), if group.vary { one.look(nth) } else { one.looks.get(&nth).copied().unwrap_or(one.look) });
            if let Some((tells, words)) = words(one, nth, part) {
                let half = from + part / 2.0;
                let ((x, y), beyond) = (around((0.0, 0.0), 1.0, half), outer(&tells, &words, radius, part, half));
                let far = match tells.stands { _ if beyond => radius + BESIDE, _ if hole > 0.0 => (sides[0] + sides[1]) / 2.0, Stands::Middle => radius / 2.0, Stands::End => (radius - words.high().max(words.long() * 0.7) * 0.75).max(radius / 2.0), _ => if part > 0.999 { 0.0 } else { radius * INNER } };
                let (at, side) = (around(middle, far, half), if beyond { ((1.0 - x) / 2.0, (1.0 - y) / 2.0) } else { (0.5, 0.5) });
                labels.push(Label { tells, words, at, side, edge: around(middle, radius, half), beyond });
            }
            from += part;
        }
    }
    // Words beyond the slices that would stand on others go to the nearest place that is free.
    let mut taken: Vec<[f64; 4]> = Vec::new();
    for label in labels {
        let (long, tall) = (label.words.long(), label.words.high());
        let corner = (label.at.0 + label.tells.far.0 * size.0 - long * label.side.0, label.at.1 + label.tells.far.1 * size.1 - tall * label.side.1);
        let plate = |(x, y): (f64, f64)| [corner.0 + x, corner.1 + y, corner.0 + x + long, corner.1 + y + tall];
        let free = |[a, b, c, d]: [f64; 4]| taken.iter().all(|[left, top, right, bottom]| c <= *left || a >= *right || d <= *top || b >= *bottom);
        let mut moved = (0.0, 0.0);
        if label.beyond && taken.len() < CROWD && !free(plate(moved)) {
            let mut least = f64::INFINITY;
            for down in -12i32..=12 { for across in -8i32..=8 {
                let by = (f64::from(across) * tall.max(long / 3.0) / 2.0, f64::from(down) * tall / 2.0);
                let [a, b, c, d] = plate(by);
                let far = by.0 * by.0 + by.1 * by.1;
                // The nearest it comes to the pie's middle.
                let (x, y) = (middle.0.clamp(a, c) - middle.0, middle.1.clamp(b, d) - middle.1);
                if far < least && a >= 0.0 && c <= size.0 && b >= top && d <= size.1 && x * x + y * y > radius * radius * (1.0 + out) && free([a, b, c, d]) { (least, moved) = (far, by); }
            } }
        }
        let [a, b, c, d] = plate(moved);
        taken.push([a, b, c, d]);
        // From the slice to what is far from it.
        let to_ = (label.edge.0.clamp(a, c), label.edge.1.clamp(b, d));
        let (x, y) = (to_.0 - label.edge.0, to_.1 - label.edge.1);
        let away = (to_.0 - middle.0, to_.1 - middle.1);
        if label.beyond && x * x + y * y > 4.0 * tall.min(15.0) * tall.min(15.0) && away.0 * away.0 + away.1 * away.1 > radius * radius { to.rule(&[[label.edge.0, label.edge.1, to_.0, to_.1]], label.tells.leads); }
        tell(to, &label.tells, label.words, (label.at.0 + moved.0, label.at.1 + moved.1), label.side, size);
    }
}
/// Words of a slice: where they stand with which part of them, and where the slice's end is.
struct Label { tells: super::Tells, words: Words, at: (f64, f64), side: (f64, f64), edge: (f64, f64), beyond: bool }

pub fn web(chart: &Chart, to: &mut Sheet, [left, top, right, bottom]: [f64; 4], size: (f64, f64)) {
    let Some(group) = chart.groups.first() else { return };
    to.plate([left, top, right - left, bottom - top], chart.plot);
    let count = group.series.iter().map(|one| one.values.len()).max().unwrap_or(0);
    if count < 1 { return; }
    let usual = super::Axis { shown: true, ..Default::default() };
    let (names, values) = (group.axes.first().and_then(|nth| chart.axes.get(*nth)).unwrap_or(&usual), chart.axes.get(group.axes[1]).unwrap_or(&usual));
    let line = names.how.size * HIGH;
    let widest = chart.names.iter().map(|name| long(name, &names.how)).fold(0.0, f64::max);
    let radius = ((right - left) / 2.0 - widest - 4.0).min((bottom - top) / 2.0 - line - 2.0).max((right - left).min(bottom - top) / 5.0);
    let middle = ((left + right) / 2.0, (top + bottom) / 2.0);
    let (least, most) = bounds(&[group], true, values.power.is_some());
    let way = scaled(&super::Axis { across: false, ..values.clone() }, least, most, false, radius / (values.how.size * 1.8));
    let at = |nth: usize, value: f64| around(middle, radius * way.part(value).clamp(0.0, 1.0), nth as f64 / count as f64);
    let round = |path: &mut Path, points: &[(f64, f64)]| { for (nth, (x, y)) in points.iter().enumerate() { if nth == 0 { path.move_to(*x, *y); } else { path.line_to(*x, *y); } } path.close(); };
    let mut grid = Path::default();
    for value in way.lines().into_iter().skip(1) { round(&mut grid, &(0..count).map(|nth| at(nth, value)).collect::<Vec<_>>()); }
    to.shape(grid, Look { ground: None, line: values.grid });
    for one in &group.series {
        let points: Vec<(usize, (f64, f64))> = (0..count).map(|nth| (nth, at(nth, one.values.get(nth).copied().flatten().unwrap_or(way.from)))).collect();
        let mut path = Path::default();
        round(&mut path, &points.iter().map(|(_, at)| *at).collect::<Vec<_>>());
        to.shape(path, if group.sort == (Sort::Web { filled: true }) { one.look } else { Look { ground: None, line: one.look.line } });
        signs(to, one, &points);
    }
    for one in &group.series { for nth in 0..count { if let (Some(tells), Some(value)) = (one.told(nth), one.values.get(nth).copied().flatten()) { tell(to, tells, said(tells, one, nth, chart.names.get(nth).map_or("", |name| name.as_str()), value, 0.0), at(nth, value), (0.5, 1.0), size); } } }
    let spokes: Vec<[f64; 4]> = (0..count).map(|nth| { let (x, y) = at(nth, way.to); [middle.0, middle.1, x, y] }).collect();
    if values.shown { to.rule(&spokes, values.line); }
    if names.shown { for (nth, name) in chart.names.iter().enumerate().take(count) { let (x, y) = around((0.0, 0.0), 1.0, nth as f64 / count as f64); to.words(Words::of(name, &names.how), around(middle, radius + 3.0, nth as f64 / count as f64), ((1.0 - x) / 2.0, (1.0 - y) / 2.0)); } }
    if values.shown { for (value, text) in told(values, &way, group.series.first().map_or("", |one| &one.format), false) { let (x, y) = at(0, value); to.words(Words::of(&text, &Type { ..values.how.clone() }), (x - 3.0, y), (1.0, 0.5)); } }
}
