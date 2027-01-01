//! Charts at axes: bars, lines, areas, points and bubbles.
use super::axes::{bounds, days, heaps, root, scaled, told, Days, Way};
use super::marks::{fitted, said, signs, tell, wrapped, Fit};
use super::{long, plain, written, Axis, Beside, Chart, Crosses, Gaps, Group, Look, Series, Sheet, Sort, Stack, Stands, Tells, Ticks, Type, Words, HIGH, MOST};
use alloc::string::String;
use alloc::vec::Vec;
use core::f64::consts::PI;
use mind::outline::Path;
use mind::voice::math::{cos, sin};

/// How long a tick is, and how far words are from it.
const TICK: f64 = 3.5;
const NEAR: f64 = 3.0;

/// An axis with what stands at it.
struct Own<'a> { axis: &'a Axis, way: Way, count: usize, days: Option<Days>, texts: Vec<(f64, String)>, fit: Fit }
/// From the left, from above, from the right and from below.
type Room = [f64; 4];

fn of<'a>(chart: &'a Chart, nth: usize) -> Vec<&'a Group> { chart.groups.iter().filter(|group| group.axes.contains(&nth)).collect() }
fn own<'a>(chart: &'a Chart, nth: usize, plot: &Room, high: f64) -> Option<Own<'a>> {
    let (axis, groups) = (chart.axes.get(nth)?, of(chart, nth));
    let first = groups.first()?;
    let (start, long_) = if axis.across { (plot[0], plot[2] - plot[0]) } else { (plot[1], plot[3] - plot[1]) };
    let line = axis.how.size * HIGH;
    let none = |way, count, days, texts| Own { axis, way, count, days, texts, fit: Fit { skip: 1, turn: 0.0, high: line, wide: 0.0, most: f64::MAX } };
    if axis.names {
        let days = first.series.first().filter(|_| axis.dates).and_then(|one| days(chart, &one.across));
        let count = days.as_ref().map_or_else(|| groups.iter().flat_map(|group| &group.series).map(|one| one.values.len()).max().unwrap_or(0).max(chart.names.len()), |days| days.count).clamp(1, MOST);
        let (from, to) = if axis.between || count < 2 { (0.0, count as f64) } else { (0.5, count as f64 - 0.5) };
        let way = Way { across: axis.across, start, long: long_, from, to, step: 1.0, power: None, turned: axis.turned };
        let names: Vec<String> = (0..count).map(|nth| match &days {
            Some(days) => written(days.at(nth), axis.format.as_deref().unwrap_or("m/d/yyyy")),
            None if chart.names.is_empty() => plain(nth as f64 + 1.0),
            None => chart.names.get(nth).cloned().unwrap_or_default(),
        }).collect();
        let apart = long_ / (to - from);
        let fit = if axis.across { fitted(&names, &axis.how, apart, axis.turn, axis.skip, high * 0.35) } else {
            let skip = axis.skip.unwrap_or_else(|| (mind::outline::ceil(line * 0.95 / apart.max(0.01)) as usize).max(1));
            Fit { skip, turn: 0.0, high: line, wide: 0.0, most: f64::MAX }
        };
        let texts = names.into_iter().enumerate().map(|(nth, name)| (nth as f64 + 0.5, name)).collect();
        return Some(Own { fit, ..none(way, count, days, texts) });
    }
    let share = groups.iter().any(|group| group.stack == Stack::Share && group.axes[1] == nth);
    let values = first.axes[1] == nth;
    let (least, most) = bounds(&groups, values, axis.power.is_some());
    let format = first.series.first().map_or("", |one| if values { &one.format } else { "" });
    let steps = if axis.across {
        let wide = [least, most].iter().map(|value| told_width(axis, *value, format, share)).fold(0.0, f64::max);
        (long_ / if share { wide + 4.0 } else { wide * 1.3 + 5.0 }).min(10.0)
    } else { long_ / (line * if share { 1.05 } else { 1.9 }) };
    let way = Way { start, long: long_, ..scaled(axis, least, most, share, steps) };
    let texts = told(axis, &way, format, share);
    let wide = texts.iter().map(|(_, text)| long(text, &axis.how)).fold(0.0, f64::max);
    // Words that are turned on purpose are so for numbers too; too many of them leave some out.
    let apart = long_ / (texts.len().max(2) - 1) as f64;
    let fit = match axis.turn.filter(|turn| axis.across && *turn != 0.0) {
        Some(turn) => { let (sin, cos) = (sin(turn * PI / 180.0).abs(), cos(turn * PI / 180.0).abs()); Fit { skip: 1, turn, high: wide * sin + line * cos, wide: wide * cos + line * sin, most: f64::MAX } }
        None => Fit { skip: (mind::outline::ceil(if axis.across { wide + 2.0 } else { line * 0.9 } / apart.max(0.01)) as usize).max(1), turn: 0.0, high: line, wide, most: f64::MAX },
    };
    Some(Own { fit, ..none(way, 0, None, texts) })
}
fn told_width(axis: &Axis, value: f64, format: &str, share: bool) -> f64 {
    let format = axis.format.as_deref().unwrap_or(if share { "0%" } else { format });
    // What is between has a digit more.
    long(&if format.is_empty() || format.eq_ignore_ascii_case("general") { plain(mind::outline::floor(value)) } else { written(value, format) }, &axis.how)
}

impl Own<'_> {
    /// Where the other axis, `self`, is crossed by one that says so.
    fn crossed(&self, by: &Crosses) -> f64 {
        match by { Crosses::At(value) if self.axis.names => (value - if self.axis.between { 1.0 } else { 0.5 }).clamp(self.way.from, self.way.to), _ => self.way.crossed(by) }
    }
    /// The words at an axis that goes from below up, in lines.
    fn beside(&self, text: &str, wide: f64) -> Words { if self.axis.names { wrapped(text, &self.axis.how, wide * 0.35) } else { Words::of(text, &self.axis.how) } }
    /// How far its words and ticks reach from it.
    fn deep(&self, wide: f64) -> f64 {
        if !self.axis.shown || self.axis.beside == Beside::None { return 0.0; }
        NEAR + TICK + if self.axis.across { self.fit.high } else { self.texts.iter().step_by(self.fit.skip.max(1)).map(|(_, text)| self.beside(text, wide).long()).fold(0.0, f64::max) }
    }
}
/// The title of an axis: along it, it is as long as the most of the chart, and across it a fifth.
fn title_words(axis: &Axis, (wide, high): (f64, f64)) -> Option<Words> {
    let title = axis.title.as_ref().filter(|_| axis.shown)?;
    Some(title.words.within(if axis.across { wide * 0.8 } else if title.turn.unwrap_or(0.0).abs() > 45.0 { high * 0.8 } else { wide * 0.2 }))
}
/// How wide a title of an axis is, and how high, as it is turned.
fn title_size(axis: &Axis, size: (f64, f64)) -> (f64, f64) {
    let Some(words) = title_words(axis, size) else { return (0.0, 0.0) };
    let (wide, high) = (words.long(), words.high());
    let Some(title) = &axis.title else { return (0.0, 0.0) };
    if title.turn.unwrap_or(0.0).abs() > 45.0 { (high, wide) } else { (wide, high) }
}
/// Whether the words at an axis are at the far side of the plot: above it, or on its right.
fn far(own: &Own, other: &Own) -> bool {
    let most = match own.axis.beside { Beside::High => true, Beside::Low => false, _ => matches!(own.axis.crosses, Crosses::Most) || matches!(own.axis.crosses, Crosses::At(_)) && other.crossed(&own.axis.crosses) >= other.way.to };
    most != other.way.turned
}

pub fn rows(chart: &Chart, to: &mut Sheet, room: Room, (wide, high): (f64, f64)) {
    let inner = chart.at.is_some() && chart.inner;
    let mut plot = room;
    let mut all: Vec<Option<Own>> = Vec::new();
    // What stands at the axes takes room, and that says how many steps they have.
    for turn in 0..4 {
        all = (0..chart.axes.len()).map(|nth| own(chart, nth, &plot, high)).collect();
        if inner || turn == 3 { break; }
        let mut need = [0.0f64; 4];
        for one in all.iter().flatten().filter(|one| one.axis.shown) {
            let Some(Some(other)) = all.get(one.axis.other) else { continue };
            let (far, part) = (far(one, other), other.way.part(other.crossed(&one.axis.crosses)));
            let span = if one.axis.across { plot[3] - plot[1] } else { plot[2] - plot[0] };
            let edge = if one.axis.beside == Beside::Axis { span * if far { 1.0 - part } else { part } } else { 0.0 };
            let title = title_size(one.axis, (wide, high));
            let title = match &one.axis.title { Some(own) if own.over => 0.0, _ => if one.axis.across { title.1 } else { title.0 } };
            // A table has the names of its places.
            let deep = (if chart.table.is_some() && one.axis.across && one.axis.names { 0.0 } else { one.deep(wide) } - edge).max(0.0) + if title > 0.0 { title + NEAR } else { 0.0 };
            let side = match (one.axis.across, far) { (false, false) => 0, (true, true) => 1, (false, true) => 2, (true, false) => 3 };
            need[side] = need[side].max(deep);
            // The first and the last of them reach beyond the ends.
            if one.axis.beside != Beside::None && !(one.axis.names && one.axis.between) {
                let over = if one.axis.across { if one.fit.turn == 0.0 { one.texts.last().map_or(0.0, |(_, text)| long(text, &one.axis.how).min(one.fit.wide) / 2.0) } else { 0.0 } } else { one.axis.how.size * HIGH / 2.0 };
                for side in if one.axis.across { [0, 2] } else { [1, 3] } { need[side] = need[side].max(over); }
            }
        }
        if let Some((_, how, _)) = &chart.table {
            let names = chart.groups.iter().flat_map(|group| &group.series).map(|one| long(&one.name, how)).fold(0.0, f64::max).min(wide * 0.3);
            need[0] = need[0].max(names + how.size * 1.8);
            need[3] += tall(chart, how);
        }
        // At least a part of it stays.
        let (across, down) = ((room[2] - room[0]) * 0.8, (room[3] - room[1]) * 0.8);
        let (x, y) = ((across / (need[0] + need[2]).max(0.01)).min(1.0), (down / (need[1] + need[3]).max(0.01)).min(1.0));
        plot = [room[0] + need[0] * x, room[1] + need[1] * y, room[2] - need[2] * x, room[3] - need[3] * y];
    }
    to.plate([plot[0], plot[1], plot[2] - plot[0], plot[3] - plot[1]], chart.plot);
    for one in all.iter().flatten() { grid(one, to, &plot); }
    // Areas are behind bars, and lines over both.
    for turn in 0..3 {
        for group in chart.groups.iter().filter(|group| match group.sort { Sort::Area => 0, Sort::Bars { .. } => 1, _ => 2 } == turn) {
            let (Some(Some(places)), Some(Some(values))) = (all.get(group.axes[0]), all.get(group.axes[1])) else { continue };
            let at = At { chart, group, places, values, plot, size: (wide, high) };
            match group.sort { Sort::Bars { lying } => at.bars(to, lying), Sort::Area => at.area(to), Sort::Points | Sort::Bubbles { .. } => at.points(to), _ => at.lines(to) }
        }
    }
    for one in all.iter().flatten() {
        let Some(Some(other)) = all.get(one.axis.other).filter(|_| one.axis.shown) else { continue };
        let under = chart.table.as_ref().filter(|_| one.axis.across).map_or(0.0, |(_, how, _)| tall(chart, how));
        axis(one, other, to, &plot, (wide, high), under);
    }
    if chart.table.is_some() { under(chart, &all, to, &plot); }
}

/// The lines across the plot.
fn grid(one: &Own, to: &mut Sheet, plot: &Room) {
    let line = |at: f64| if one.axis.across { [at, plot[1], at, plot[3]] } else { [plot[0], at, plot[2], at] };
    let major: Vec<f64> = if one.axis.names { (0..=one.count).step_by(one.axis.skip.unwrap_or(1).max(1)).map(|nth| nth as f64 + if one.axis.between { 0.0 } else { 0.5 }).filter(|at| *at <= one.way.to).collect() } else { one.way.lines() };
    if one.axis.fine.is_some() && !one.axis.names && major.len() < 60 {
        let mut all = Vec::new();
        for two in major.windows(2) { for nth in 1..5 { all.push(line(one.way.at(two[0] + (two[1] - two[0]) * f64::from(nth) / 5.0))); } }
        to.rule(&all, one.axis.fine);
    }
    to.rule(&major.iter().map(|value| line(one.way.at(*value))).collect::<Vec<_>>(), one.axis.grid);
}

/// How high the table under a plot is.
fn tall(chart: &Chart, how: &Type) -> f64 { (chart.groups.iter().map(|group| group.series.len()).sum::<usize>() + 1) as f64 * how.size * HIGH * 1.1 + 3.0 }

/// The line of an axis with its ticks, words and title; `table`: how high one under it is, which has the names.
fn axis(one: &Own, other: &Own, to: &mut Sheet, plot: &Room, (wide, high): (f64, f64), table: f64) {
    let bare = table > 0.0 && one.axis.names;
    let (axis, way) = (one.axis, &one.way);
    let cross = other.way.at(other.crossed(&axis.crosses));
    let far = far(one, other);
    // Away from the plot.
    let out = if far == axis.across { -1.0 } else { 1.0 };
    let mut lines = alloc::vec![if axis.across { [plot[0], cross, plot[2], cross] } else { [cross, plot[1], cross, plot[3]] }];
    let places: Vec<f64> = if axis.names { (0..=one.count).step_by(one.fit.skip.max(1)).map(|nth| nth as f64 + if axis.between { 0.0 } else { 0.5 }).filter(|at| *at <= way.to).collect() } else { way.lines() };
    let (back, front) = match axis.ticks { Ticks::None => (0.0, 0.0), Ticks::Out => (0.0, TICK), Ticks::In => (TICK, 0.0), Ticks::Cross => (TICK, TICK) };
    if axis.ticks != Ticks::None { for value in places { let at = way.at(value); lines.push(if axis.across { [at, cross - out * back, at, cross + out * front] } else { [cross - out * back, at, cross + out * front, at] }); } }
    to.rule(&lines, axis.line);
    let edge = match (axis.beside == Beside::Axis, axis.across, far) { (true, ..) => cross, (_, true, true) => plot[1], (_, true, false) => plot[3], (_, false, true) => plot[2], (_, false, false) => plot[0] };
    let from = edge + out * (NEAR + if front > 0.0 { TICK } else { 1.0 });
    if axis.beside != Beside::None && !bare {
        let apart = way.long / (way.to - way.from).abs().max(1e-300) * one.fit.skip as f64;
        for (value, text) in one.texts.iter().step_by(one.fit.skip.max(1)) {
            let at = way.at(*value);
            if !axis.across { to.words(one.beside(text, wide), (from, at), (if out < 0.0 { 1.0 } else { 0.0 }, 0.5)); continue; }
            if one.fit.turn == 0.0 {
                let words = if axis.names { wrapped(text, &axis.how, apart - 2.0) } else { Words::of(text, &axis.how) };
                to.words(words, (at, from), (0.5, if out < 0.0 { 1.0 } else { 0.0 }));
                continue;
            }
            let (words, angle) = (if axis.names { wrapped(text, &axis.how, one.fit.most) } else { Words::of(text, &axis.how) }, one.fit.turn * PI / 180.0);
            // The end that is nearer stands at the tick.
            let (long, tall) = (words.long() / 2.0, words.high() / 2.0);
            let side = if (one.fit.turn < 0.0) == (out > 0.0) { -1.0 } else { 1.0 };
            to.turned(words, (at + side * long * cos(angle), from + out * (long * sin(angle).abs() + tall * cos(angle).abs())), one.fit.turn);
        }
    }
    if let Some(title) = &axis.title {
        let (long, tall) = title_size(axis, (wide, high));
        let words = title_words(axis, (wide, high)).unwrap_or_default();
        let middle = match title.at {
            Some((x, y)) => (x * wide + long / 2.0, y * high + tall / 2.0),
            None => {
                let deep = table + if bare { 0.0 } else { one.deep(wide) };
                let side = match (axis.across, far) { (true, true) => plot[1].min(edge - deep), (true, false) => plot[3].max(edge + deep), (false, true) => plot[2].max(edge + deep), (false, false) => plot[0].min(edge - deep) };
                let at = side + out * (NEAR + if axis.across { tall } else { long } / 2.0);
                if axis.across { ((plot[0] + plot[2]) / 2.0, at) } else { (at, (plot[1] + plot[3]) / 2.0) }
            }
        };
        to.plate([middle.0 - long / 2.0 - 2.0, middle.1 - tall / 2.0 - 1.0, long + 4.0, tall + 2.0], title.look);
        match title.turn.filter(|turn| *turn != 0.0) { Some(turn) => to.turned(words, middle, turn), None => to.words(words, middle, (0.5, 0.5)) }
    }
}

/// The numbers under the plot, as a table.
fn under(chart: &Chart, all: &[Option<Own>], to: &mut Sheet, plot: &Room) {
    let Some((look, how, keys)) = &chart.table else { return };
    let Some(places) = chart.groups.first().and_then(|group| all.get(group.axes[0])?.as_ref()) else { return };
    // Under bars that lie it stands below the numbers of their axis.
    let deep = if places.axis.across { 1.0 } else { all.iter().flatten().filter(|one| one.axis.across).map(|one| one.deep(0.0)).fold(1.0, f64::max) + 2.0 };
    let series: Vec<&Series> = chart.groups.iter().flat_map(|group| &group.series).collect();
    let (line, apart) = (how.size * HIGH * 1.1, (plot[2] - plot[0]) / places.count as f64);
    let (top, left) = (plot[3] + deep, plot[0] - series.iter().map(|one| long(&one.name, how)).fold(0.0, f64::max).min(plot[0]) - how.size * 1.6);
    let bottom = top + line * (series.len() + 1) as f64;
    let mut lines = alloc::vec![[left, top + line, left, bottom], [plot[0], top, plot[2], top]];
    for nth in 0..=places.count { let x = plot[0] + apart * nth as f64; lines.push([x, top, x, bottom]); }
    for nth in 1..=series.len() + 1 { let y = top + line * nth as f64; lines.push([left, y, plot[2], y]); }
    to.rule(&lines, look.line);
    for (nth, (_, name)) in places.texts.iter().enumerate() { to.words(Words::of(name, how), (plot[0] + apart * (nth as f64 + 0.5), top + line / 2.0), (0.5, 0.5)); }
    for (row, one) in series.iter().enumerate() {
        let y = top + line * (row as f64 + 1.5);
        if *keys { let side = how.size * 0.6; if one.look.ground.is_some() { to.plate([left + 3.0, y - side / 2.0, side, side], one.look); } else { to.rule(&[[left + 2.0, y, left + 4.0 + side, y]], one.look.line); } }
        to.words(Words::of(&one.name, how), (left + how.size, y), (0.0, 0.5));
        for (nth, value) in one.values.iter().enumerate().take(places.count) { if let Some(value) = value { to.words(Words::of(&written(*value, &one.format), how), (plot[0] + apart * (nth as f64 + 0.5), y), (0.5, 0.5)); } }
    }
}

/// A group at its axes.
struct At<'a> { chart: &'a Chart, group: &'a Group, places: &'a Own<'a>, values: &'a Own<'a>, plot: Room, size: (f64, f64) }
/// The part of a line that is in the plot.
fn cut(a: (f64, f64), b: (f64, f64), room: &Room) -> Option<[(f64, f64); 2]> {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (by, far) in [(-x, a.0 - room[0]), (x, room[2] - a.0), (-y, a.1 - room[1]), (y, room[3] - a.1)] {
        if by == 0.0 { if far < -0.01 { return None; } continue; }
        let part = (far + 0.01) / by;
        if by < 0.0 { from = from.max(part); } else { to = to.min(part); }
    }
    (from <= to).then(|| [(a.0 + x * from, a.1 + y * from), (a.0 + x * to, a.1 + y * to)])
}
impl At<'_> {
    /// Where the middle of a place is.
    fn place(&self, nth: usize) -> f64 { self.places.days.as_ref().map_or(nth as f64, |days| days.places.get(nth).copied().unwrap_or(0.0)) + 0.5 }
    fn point(&self, place: f64, value: f64) -> (f64, f64) { let (place, value) = (self.places.way.at(place), self.values.way.at(value)); if self.places.axis.across { (place, value) } else { (value, place) } }
    fn base(&self) -> f64 { self.values.crossed(&self.places.axis.crosses) }
    fn name(&self, nth: usize) -> &str { self.chart.names.get(nth).map_or("", |name| name.as_str()) }
    fn in_plot(&self, (x, y): (f64, f64)) -> bool { let [left, top, right, bottom] = self.plot; (left - 0.1..=right + 0.1).contains(&x) && (top - 0.1..=bottom + 0.1).contains(&y) }
    fn part(&self, nth: usize, value: f64) -> f64 { let all: f64 = self.group.series.iter().filter_map(|one| one.values.get(nth).copied().flatten()).map(f64::abs).sum(); if all > 0.0 { value.abs() / all } else { 0.0 } }
    fn tell(&self, to: &mut Sheet, tells: &Tells, one: &Series, nth: usize, at: (f64, f64), side: (f64, f64)) {
        let value = one.values.get(nth).copied().flatten().unwrap_or(0.0);
        tell(to, tells, said(tells, one, nth, self.name(nth), value, self.part(nth, value)).within(self.size.0 / 5.0), at, side, self.size);
    }

    fn bars(&self, to: &mut Sheet, lying: bool) {
        let group = self.group;
        let beside = group.stack == Stack::Beside;
        let heaps = heaps(group);
        let over = group.over.clamp(-100.0, 100.0) / 100.0;
        let count = if beside { group.series.len() } else { 1 } as f64;
        let long = 1.0 / (count - (count - 1.0) * over + group.gap.clamp(0.0, 500.0) / 100.0);
        let base = self.base();
        for (row, one) in group.series.iter().enumerate() {
            let mut usual = Path::default();
            let mut own: Vec<(Path, Look)> = Vec::new();
            for (nth, value) in one.values.iter().enumerate() {
                let Some(value) = value else { continue };
                let (from, until) = if beside { (base, *value) } else { heaps[row].get(nth).copied().flatten().unwrap_or((0.0, 0.0)) };
                let start = self.place(nth) - 0.5 + long * (group.gap.clamp(0.0, 500.0) / 200.0 + if beside { (1.0 - over) * row as f64 } else { 0.0 });
                let (a, b) = (self.places.way.at(start), self.places.way.at(start + long));
                let (c, d) = (self.values.way.within(from), self.values.way.within(until));
                let plate = if lying { [c.min(d), a.min(b), (d - c).abs(), (b - a).abs()] } else { [a.min(b), c.min(d), (b - a).abs(), (d - c).abs()] };
                match one.looks.get(&nth) {
                    Some(look) => { let mut path = Path::default(); path.rectangle(plate[0], plate[1], plate[2], plate[3]); own.push((path, *look)); }
                    None => usual.rectangle(plate[0], plate[1], plate[2], plate[3]),
                }
                let Some(tells) = one.told(nth) else { continue };
                let (middle, up) = ((a + b) / 2.0, if d == c { *value < 0.0 } else { d > c });
                // The side of the words that is at the bar's end, for those within it and those beyond.
                let (within, beyond) = if up { (1.0, 0.0) } else { (0.0, 1.0) };
                let sign = if up { 1.0 } else { -1.0 };
                let (at, side) = match tells.stands {
                    Stands::Middle => ((c + d) / 2.0, 0.5),
                    Stands::Usual if !beside => ((c + d) / 2.0, 0.5),
                    Stands::End => (d - sign * 2.0, within),
                    Stands::Base => (c + sign * 2.0, beyond),
                    _ => (d + sign * 2.0, beyond),
                };
                if lying { self.tell(to, tells, one, nth, (at, middle), (side, 0.5)); } else { self.tell(to, tells, one, nth, (middle, at), (0.5, side)); }
            }
            to.shape(usual, one.look);
            for (path, look) in own { to.shape(path, look); }
        }
    }

    /// The places of a series' numbers, None where there is none.
    fn way(&self, row: usize, one: &Series, heaps: &[Vec<Option<(f64, f64)>>]) -> Vec<Option<(usize, (f64, f64))>> {
        let mut all: Vec<Option<(usize, (f64, f64))>> = one.values.iter().enumerate().map(|(nth, value)| {
            let value = if self.group.stack == Stack::Beside { *value } else { heaps[row].get(nth).copied().flatten().map(|(_, until)| until) };
            value.or((self.chart.gaps == Gaps::Zero).then_some(0.0)).map(|value| (nth, self.point(self.place(nth), value)))
        }).collect();
        if self.chart.gaps == Gaps::Span { all.retain(Option::is_some); }
        if let Some(days) = &self.places.days { let at = |one: &Option<(usize, (f64, f64))>| one.map_or(0.0, |(nth, _)| days.places.get(nth).copied().unwrap_or(0.0)); all.sort_by(|a, b| at(a).total_cmp(&at(b))); }
        all
    }
    fn line(&self, to: &mut Sheet, one: &Series, points: &[Option<(usize, (f64, f64))>]) {
        let mut path = Path::default();
        for run in points.split(Option::is_none) {
            let run: Vec<(f64, f64)> = run.iter().flatten().map(|(_, at)| *at).collect();
            if one.smooth && run.len() > 2 && run.iter().all(|at| self.in_plot(*at)) {
                path.move_to(run[0].0, run[0].1);
                for nth in 1..run.len() {
                    let (a, b, c, d) = (run[nth.saturating_sub(2)], run[nth - 1], run[nth], run[(nth + 1).min(run.len() - 1)]);
                    path.curve_to([b.0 + (c.0 - a.0) / 6.0, b.1 + (c.1 - a.1) / 6.0, c.0 - (d.0 - b.0) / 6.0, c.1 - (d.1 - b.1) / 6.0, c.0, c.1]);
                }
                continue;
            }
            let mut last = None;
            for two in run.windows(2) {
                let Some([a, b]) = cut(two[0], two[1], &self.plot) else { last = None; continue };
                if last != Some(a) { path.move_to(a.0, a.1); }
                path.line_to(b.0, b.1);
                last = Some(b);
            }
        }
        to.shape(path, Look { ground: None, line: one.look.line });
    }
    /// Words beside a point.
    fn beside(&self, to: &mut Sheet, one: &Series, points: &[(usize, (f64, f64))], away: impl Fn(usize) -> f64) {
        for &(nth, at) in points.iter().filter(|(_, at)| self.in_plot(*at)) {
            let Some(tells) = one.told(nth) else { continue };
            let far = away(nth) + 2.0;
            let (x, y, side) = match tells.stands { Stands::Left => (-far, 0.0, (1.0, 0.5)), Stands::Above | Stands::Outside => (0.0, -far, (0.5, 1.0)), Stands::Below => (0.0, far, (0.5, 0.0)), Stands::Middle => (0.0, 0.0, (0.5, 0.5)), _ => (far, 0.0, (0.0, 0.5)) };
            self.tell(to, tells, one, nth, (at.0 + x, at.1 + y), side);
        }
    }
    fn lines(&self, to: &mut Sheet) {
        let group = self.group;
        let heaps = heaps(group);
        let slot = self.places.way.long / (self.places.way.to - self.places.way.from);
        let count = group.series.iter().map(|one| one.values.len()).max().unwrap_or(0);
        if group.span.is_some() || group.moves.is_some() {
            let mut spans = Vec::new();
            let at = |row: usize, nth: usize| if group.stack == Stack::Beside { group.series.get(row)?.values.get(nth).copied().flatten() } else { heaps.get(row)?.get(nth).copied().flatten().map(|(_, until)| until) };
            for nth in 0..count {
                let all = || (0..group.series.len()).filter_map(|row| at(row, nth));
                let (least, most) = (all().fold(f64::INFINITY, f64::min), all().fold(f64::NEG_INFINITY, f64::max));
                if least > most { continue; }
                let (a, b) = (self.point(self.place(nth), least), self.point(self.place(nth), most));
                spans.push([a.0, a.1, b.0, b.1]);
            }
            to.rule(&spans, group.span);
            for nth in 0..count {
                let (Some(moves), Some(from), Some(until)) = (&group.moves, at(0, nth), at(group.series.len().saturating_sub(1), nth)) else { continue };
                let (a, b, half) = (self.point(self.place(nth), from), self.point(self.place(nth), until), slot / 5.0);
                to.plate([a.0 - half, a.1.min(b.1), 2.0 * half, (a.1 - b.1).abs()], moves[usize::from(until < from)]);
            }
        }
        for (row, one) in group.series.iter().enumerate() {
            let points = self.way(row, one, &heaps);
            self.line(to, one, &points);
            let points: Vec<_> = points.into_iter().flatten().filter(|(_, at)| self.in_plot(*at)).collect();
            signs(to, one, &points);
            self.beside(to, one, &points, |_| one.marker.map_or(0.0, |marker| marker.size / 2.0));
        }
    }
    fn area(&self, to: &mut Sheet) {
        let group = self.group;
        let heaps = heaps(group);
        let base = self.base();
        for (row, one) in group.series.iter().enumerate() {
            let mut places: Vec<(f64, f64, f64)> = (0..one.values.len()).map(|nth| {
                let (from, until) = if group.stack == Stack::Beside { (base, one.values[nth].unwrap_or(0.0)) } else {
                    heaps[row].get(nth).copied().flatten().unwrap_or_else(|| { let under = heaps[..row].iter().rev().find_map(|one| one.get(nth).copied().flatten()).map_or(0.0, |(_, until)| until); (under, under) })
                };
                (self.place(nth), from, until)
            }).collect();
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
            let at = |place: f64, value: f64| { let (place, value) = (self.places.way.at(place), self.values.way.within(value)); if self.places.axis.across { (place, value) } else { (value, place) } };
            let mut path = Path::default();
            for (nth, (place, _, until)) in places.iter().enumerate() { let (x, y) = at(*place, *until); if nth == 0 { path.move_to(x, y); } else { path.line_to(x, y); } }
            for (place, from, _) in places.iter().rev() { let (x, y) = at(*place, *from); path.line_to(x, y); }
            path.close();
            if places.len() > 1 { to.shape(path, one.look); }
            for (nth, (place, from, until)) in places.iter().enumerate() { if let Some(tells) = one.told(nth).filter(|_| one.values[nth].is_some()) { self.tell(to, tells, one, nth, at(*place, (from + until) / 2.0), (0.5, 0.5)); } }
        }
    }
    fn points(&self, to: &mut Sheet) {
        let group = self.group;
        let most = group.series.iter().flat_map(|one| one.sizes.iter().flatten()).fold(0.0f64, |most, size| most.max(size.abs()));
        let largest = (self.plot[2] - self.plot[0]).min(self.plot[3] - self.plot[1]) / 8.0;
        for one in &group.series {
            let points: Vec<Option<(usize, (f64, f64))>> = one.values.iter().enumerate().map(|(nth, value)| {
                // Without places of their own they stand at 1, 2 and so on.
                let across = if one.across.is_empty() { Some(nth as f64 + 1.0) } else { one.across.get(nth).copied().flatten() };
                Some((nth, self.point(across?, (*value)?)))
            }).collect();
            let Sort::Bubbles { part } = group.sort else {
                self.line(to, one, &points);
                let points: Vec<_> = points.into_iter().flatten().filter(|(_, at)| self.in_plot(*at)).collect();
                signs(to, one, &points);
                self.beside(to, one, &points, |_| one.marker.map_or(0.0, |marker| marker.size / 2.0));
                continue;
            };
            let far = |nth: usize| one.sizes.get(nth).copied().flatten().filter(|size| *size > 0.0 && most > 0.0).map_or(0.0, |size| largest * root(size / most) * (part / 100.0).clamp(0.0, 3.0));
            let points: Vec<_> = points.into_iter().flatten().filter(|(nth, at)| self.in_plot(*at) && far(*nth) > 0.0).collect();
            for &(nth, at) in &points { let mut path = Path::default(); super::marks::sign(&mut path, super::Sign::Circle, at, 2.0 * far(nth)); to.shape(path, one.look(nth)); }
            self.beside(to, one, &points, far);
        }
    }
}
