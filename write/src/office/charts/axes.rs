//! The axes of a chart: from where to where they go, and where on the page a number of theirs is.
use super::amounts::{day, plain, written};
use super::{Axis, Chart, Crosses, Group, Sort, Stack};
use alloc::string::String;
use alloc::vec::Vec;
use mind::outline::{ceil, floor};
use mind::voice::math::{ln, pow};

/// More steps than these an axis has not.
const STEPS: usize = 200;

/// An axis on the page: `start` and `long` are where it begins and how far it goes, from the left or from above. That of names goes from
/// name to name: the first one's middle is at 0.5 where each has room of its own, and else at 0.
#[derive(Clone, Debug, Default)]
pub struct Way { pub across: bool, pub start: f64, pub long: f64, pub from: f64, pub to: f64, pub step: f64, pub power: Option<f64>, pub turned: bool }
impl Way {
    /// What part of the way a number is at.
    pub fn part(&self, value: f64) -> f64 {
        let part = match self.power {
            Some(_) => if value > 0.0 { (ln(value) - ln(self.from)) / (ln(self.to) - ln(self.from)) } else { 0.0 },
            None => (value - self.from) / (self.to - self.from),
        };
        let part = if part.is_finite() { part.clamp(-50.0, 50.0) } else { 0.0 };
        if self.turned { 1.0 - part } else { part }
    }
    pub fn at(&self, value: f64) -> f64 { let part = self.part(value); self.start + self.long * if self.across { part } else { 1.0 - part } }
    /// The same, and no farther than its ends.
    pub fn within(&self, value: f64) -> f64 { self.at(value.clamp(self.from.min(self.to), self.from.max(self.to))) }
    /// Its numbers that have a line.
    pub fn lines(&self) -> Vec<f64> {
        let mut all = Vec::new();
        if let Some(power) = self.power {
            let mut now = self.from;
            while now <= self.to * 1.000_001 && all.len() < STEPS { all.push(now); now *= power.max(1.1); }
            return all;
        }
        let count = floor((self.to - self.from) / self.step + 1e-6);
        for nth in 0..=(count.clamp(0.0, STEPS as f64) as usize) {
            let value = self.from + self.step * nth as f64;
            all.push(if value.abs() < self.step * 1e-9 { 0.0 } else { value });
        }
        all
    }
    /// Where this axis crosses another one.
    pub fn crossed(&self, by: &Crosses) -> f64 {
        match by { Crosses::Zero => if self.power.is_some() { self.from } else { 0f64.clamp(self.from, self.to) }, Crosses::Least => self.from, Crosses::Most => self.to, Crosses::At(value) => value.clamp(self.from, self.to) }
    }
}

/// A step of 1, 2 or 5 with a power of ten, no smaller than that.
fn even(least: f64) -> f64 {
    if !(least > 1e-290 && least < 1e290) { return 1.0; }
    let mut one = 1.0;
    while one > least { one /= 10.0; }
    while one * 10.0 <= least { one *= 10.0; }
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|by| by * one).find(|step| *step >= least * 0.999_999).unwrap_or(one * 10.0)
}
/// From where to where an axis of numbers goes, in so many steps at most.
pub fn scaled(axis: &Axis, least: f64, most: f64, share: bool, steps: f64) -> Way {
    let way = Way { across: axis.across, turned: axis.turned, ..Way::default() };
    if let Some(power) = axis.power.filter(|power| *power > 1.0) {
        let (mut from, mut to) = (1.0, 1.0);
        // None of them may have one.
        let (least, most) = if least > 0.0 && least <= most { (least, most) } else { (1.0, 1.0) };
        while from > least && from > 1e-12 { from /= power; }
        while from * power <= least { from *= power; }
        while to < most && to < 1e300 { to *= power; }
        let (from, to) = (axis.from.filter(|n| *n > 0.0).unwrap_or(from), axis.to.filter(|n| *n > 0.0).unwrap_or(to));
        return Way { from, to: if to > from { to } else { from * power }, step: power, power: Some(power), ..way };
    }
    let (mut least, mut most) = if least <= most { (least, most) } else { (0.0, 1.0) };
    if share { (least, most) = (if least < 0.0 { least } else { 0.0 }, if most > 0.0 { most } else { 0.0 }); }
    if least == most { if least == 0.0 { most = 1.0; } else if least > 0.0 { least = 0.0; } else { most = 0.0; } }
    // Numbers that lie close together do not begin with nothing.
    let far = most - least;
    let (low, high) = if least >= 0.0 { (if far > most / 6.0 { 0.0 } else { least - far / 2.0 }, most) } else if most <= 0.0 { (least, if far > -least / 6.0 { 0.0 } else { most + far / 2.0 }) } else { (least, most) };
    let more = if share { 0.0 } else { 0.05 * (high - low) };
    let (low, high) = (axis.from.unwrap_or(if low < 0.0 || low > 0.0 { low - if low == least { more } else { 0.0 } } else { 0.0 }), axis.to.unwrap_or(if high == most && high != 0.0 { high + more } else { high }));
    let high = if high > low { high } else { low + 1.0 };
    let step = axis.step.filter(|step| *step > 0.0 && (high - low) / step < STEPS as f64).unwrap_or_else(|| even((high - low) / steps.clamp(1.0, 50.0)));
    let from = axis.from.unwrap_or_else(|| floor(low / step + 1e-9) * step);
    let to = axis.to.unwrap_or_else(|| ceil(high / step - 1e-9) * step);
    Way { from, to: if to > from { to } else { from + step }, step, ..way }
}

/// The least and the most of what stands at an axis of numbers; `values`: it is that of the values, and not that of the places;
/// `power`: of its powers, which has nothing below nothing.
pub fn bounds(groups: &[&Group], values: bool, power: bool) -> (f64, f64) {
    let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
    // Sums of the largest numbers are no numbers.
    let mut take = |value: f64| if let (value, true) = (value.clamp(-1e280, 1e280), !power || value > 0.0) { (least, most) = (least.min(value), most.max(value)); };
    for group in groups {
        if !values { for one in &group.series { if one.across.is_empty() { take(1.0); take(one.values.len() as f64); } one.across.iter().flatten().for_each(|value| take(*value)); } continue; }
        if group.stack == Stack::Beside || matches!(group.sort, Sort::Points | Sort::Bubbles { .. }) { for one in &group.series { one.values.iter().flatten().for_each(|value| take(*value)); } } else {
            for (low, high) in heaps(group).into_iter().flatten().flatten() { take(low); take(high); }
        }
    }
    (least, most)
}
/// From where to where each number of each series reaches, where they stand on each other.
pub fn heaps(group: &Group) -> Vec<Vec<Option<(f64, f64)>>> {
    let count = group.series.iter().map(|one| one.values.len()).max().unwrap_or(0);
    let bars = matches!(group.sort, Sort::Bars { .. });
    let mut out: Vec<Vec<Option<(f64, f64)>>> = group.series.iter().map(|_| Vec::with_capacity(count)).collect();
    for nth in 0..count {
        let of = |one: &super::Series| one.values.get(nth).copied().flatten();
        let all: f64 = group.series.iter().filter_map(of).map(f64::abs).sum();
        let part = if group.stack == Stack::Share && all > 0.0 { 1.0 / all } else { 1.0 };
        let (mut up, mut down) = (0.0, 0.0);
        for (one, out) in group.series.iter().zip(&mut out) {
            out.push(of(one).map(|value| value * part).map(|value| {
                // Bars below nothing go down from it; lines only go on.
                let now = if bars && value < 0.0 { &mut down } else { &mut up };
                let from = *now; *now += value;
                (from, *now)
            }));
        }
    }
    out
}

/// What an axis says at each of its lines.
pub fn told(axis: &Axis, way: &Way, format: &str, share: bool) -> Vec<(f64, String)> {
    let format = axis.format.as_deref().filter(|format| !share || format.contains('%')).unwrap_or(if share { "0%" } else { format });
    way.lines().into_iter().map(|value| (value, if format.is_empty() || format.eq_ignore_ascii_case("general") { plain(value) } else { written(value, format) })).collect()
}

/// Places that are days: how many days or months are between two next to each other, and for each number which place it has.
pub struct Days { pub first: f64, pub months: i64, pub apart: f64, pub count: usize, pub places: Vec<f64> }
pub fn days(chart: &Chart, across: &[Option<f64>]) -> Option<Days> {
    let all: Vec<f64> = if across.len() == chart.names.len() { across.iter().copied().collect::<Option<_>>()? } else { return None };
    let (first, last) = (all.iter().copied().fold(f64::INFINITY, f64::min), all.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let apart = sorted.windows(2).map(|two| two[1] - two[0]).filter(|far| *far > 0.0).fold(f64::INFINITY, f64::min);
    if !(1.0..1e7).contains(&first) || !(1.0..=366_000.0).contains(&apart) { return None; }
    let month = |value: f64| { let (year, month, _) = day(floor(value) as i64); year * 12 + month as i64 };
    let months = if apart >= 360.0 { 12 } else if apart >= 28.0 { 1 } else { 0 };
    let apart = if months > 0 { 1.0 } else { 1f64.max(floor(apart)) };
    let place = |value: f64| if months > 0 { ((month(value) - month(first)) / months) as f64 } else { (value - first) / apart };
    let count = place(last) as usize + 1;
    (count <= super::MOST).then(|| Days { first, months, apart, count, places: all.iter().map(|value| place(*value)).collect() })
}
impl Days {
    /// The day that a place is, about.
    pub fn at(&self, place: usize) -> f64 {
        if self.months == 0 { return self.first + self.apart * place as f64; }
        let (year, month, date) = day(floor(self.first) as i64);
        let all = year * 12 + month as i64 + self.months * place as i64;
        // The first of that month, found from a day within it.
        let mut value = floor(self.first) + floor(30.436_875 * (self.months * place as i64) as f64);
        for _ in 0..62 { let (year, month, now) = day(value as i64); let have = year * 12 + month as i64; if have == all && now == date.min(28) { break; } value += if have < all || have == all && now < date.min(28) { 1.0 } else { -1.0 }; }
        value
    }
}
/// How large a power is, for bubbles.
pub fn root(value: f64) -> f64 { pow(value.max(0.0), 0.5) }
