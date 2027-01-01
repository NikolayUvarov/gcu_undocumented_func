//! A metafile's picture as dots, of any size.
use super::{Clip, Dots, Drawn, How, Ink, Mark, Place, Sheet};
use crate::faces::mixed;
use crate::outline::{floor, pixels, Matrix, Path};
use crate::raster::{Raster, Rule, Sweep};
use alloc::rc::Rc;
use alloc::vec::Vec;

fn round(n: f64) -> i32 { floor(n.clamp(-1e6, 1e6) + 0.5) as i32 }
/// The dots that a rectangle covers, one each way at least: what stands beside it begins where it ends.
fn whole([left, top, right, low]: [f64; 4]) -> [i32; 4] {
    let (a, b, c, d) = (round(left), round(top), round(right), round(low));
    [a, b, if c > a || right <= left { c } else { a + 1 }, if d > b || low <= top { d } else { b + 1 }]
}
fn common(a: [i32; 4], b: [i32; 4]) -> [i32; 4] { [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])] }

/// Where something may be drawn: a part of the picture, and how much of each of its dots.
struct Seen { window: [i32; 4], cover: Option<Vec<u8>> }

struct Easel<'a> { dots: &'a mut [u32], wide: usize, high: usize, by: Matrix, raster: Raster, sweep: Sweep, /** How many dots may be looked at yet. */ left: i64 }
impl Easel<'_> {
    fn seen(&mut self, clip: Option<&Rc<Clip>>) -> Seen {
        let all = [0, 0, self.wide as i32, self.high as i32];
        let mut seen = Seen { window: all, cover: None };
        let mut next = clip;
        let mut shapes = Vec::new();
        while let Some(clip) = next {
            let level = if let Place::In(path, _) = &clip.place { path.as_rectangle(&self.by) } else { None };
            if let Some(place) = level { seen.window = common(seen.window, whole(place)); } else { shapes.push(&clip.place); }
            next = clip.under.as_ref();
        }
        for place in shapes {
            self.left -= (self.wide * self.high) as i64;
            let out = !matches!(place, Place::In(..));
            let mut cover = alloc::vec![if out { 255u8 } else { 0 }; self.wide * self.high];
            let (wide, before) = (self.wide, seen.cover.take());
            match place {
                Place::In(path, rule) | Place::Out(path, rule) => {
                    self.raster.again(pixels());
                    path.fill(&self.by, &mut self.raster);
                    self.raster.sweep(seen.window, *rule, &mut self.sweep, &mut |y, x, part| for (to, &part) in cover[y as usize * wide + x as usize..][..part.len()].iter_mut().zip(part) { *to = if out { 255 - part } else { part }; });
                }
                Place::Holes(holes) => for hole in holes {
                    let [left, top, right, low] = self.by.around(*hole);
                    let [left, top, right, low] = common([round(left), round(top), round(right), round(low)], seen.window);
                    if left < right { for y in top..low { cover[y as usize * wide + left as usize..y as usize * wide + right as usize].fill(0); } self.left -= i64::from(right - left) * i64::from((low - top).max(0)); }
                },
            }
            if let Some(before) = before { for (now, was) in cover.iter_mut().zip(before) { *now = (u32::from(*now) * u32::from(was) / 255) as u8; } }
            seen.cover = Some(cover);
        }
        seen
    }

    /// Lays what the raster holds.
    fn lay(&mut self, rule: Rule, ink: Ink, seen: &Seen) {
        let own = common(self.raster.bounds(), seen.window);
        self.left -= i64::from((own[2] - own[0]).max(0)) * i64::from((own[3] - own[1]).max(0));
        let Self { dots, wide, raster, sweep, .. } = self;
        raster.sweep(seen.window, rule, sweep, &mut |y, x, part| {
            let at = y as usize * *wide + x as usize;
            let own = seen.cover.as_ref().map(|cover| &cover[at..at + part.len()]);
            for (nth, (dot, &part)) in dots[at..at + part.len()].iter_mut().zip(part).enumerate() { let part = match own { Some(own) => u32::from(part) * u32::from(own[nth]) / 255, None => u32::from(part) }; if part > 0 { *dot = put(*dot, ink, part); } }
        });
    }
    fn fill(&mut self, place: [i32; 4], ink: Ink, seen: &Seen) {
        let [left, top, right, low] = common(place, seen.window);
        if left >= right { return; }
        self.left -= i64::from(right - left) * i64::from((low - top).max(0));
        for y in top..low { for x in left..right { let at = y as usize * self.wide + x as usize; let part = seen.cover.as_ref().map_or(255, |cover| u32::from(cover[at])); if part > 0 { self.dots[at] = put(self.dots[at], ink, part); } } }
    }

    /// Turns the dots whose middle is within an outline: twice the same is nothing at all, and of shapes beside one another each dot is
    /// of one.
    fn turn(&mut self, path: &Path, rule: Rule, ink: Ink, seen: &Seen) {
        let [left, top, right, low] = seen.window;
        let mut all: Vec<(i32, f64, i32)> = Vec::new();
        for (points, _) in path.lines(0.1 / self.by.scale().max(1e-9)) {
            let points: Vec<(f64, f64)> = points.iter().map(|p| self.by.at(p.0, p.1)).collect();
            for (nth, &a) in points.iter().enumerate() {
                let b = points[(nth + 1) % points.len()];
                let ((a, b), way) = if a.1 <= b.1 { ((a, b), 1) } else { ((b, a), -1) };
                // The rows whose middle the line goes through.
                let (first, last) = ((-floor(0.5 - a.1)).max(f64::from(top)), (-floor(0.5 - b.1)).min(f64::from(low)));
                let mut row = first as i32;
                while f64::from(row) < last { all.push((row, a.0 + (b.0 - a.0) * (f64::from(row) + 0.5 - a.1) / (b.1 - a.1), way)); row += 1; }
            }
        }
        self.left -= all.len() as i64 * 16;
        all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut turns = 0;
        for (nth, &(row, x, way)) in all.iter().enumerate() {
            if nth == 0 || all[nth - 1].0 != row { turns = 0; }
            turns += way;
            let inside = match rule { Rule::NonZero => turns != 0, Rule::EvenOdd => turns % 2 != 0 };
            let Some(&(next, to, _)) = all.get(nth + 1).filter(|_| inside) else { continue };
            if next != row { continue; }
            let middle = |x: f64| (-floor(0.5 - x)).clamp(f64::from(left), f64::from(right)) as usize;
            for column in middle(x)..middle(to) { let at = row as usize * self.wide + column; if seen.cover.as_ref().is_none_or(|cover| cover[at] >= 128) { self.dots[at] ^= ink.rgb; } }
            self.left -= (middle(to) - middle(x)) as i64;
        }
    }

    fn image(&mut self, own: &Dots, place: &Matrix, seen: &Seen) {
        let Matrix([a, b, c, d, x, y]) = place.then(&self.by);
        let small = 1e-6 * (a.abs() + d.abs());
        // One that stands upright covers whole dots, as rectangles do.
        let level = b.abs() <= small && c.abs() <= small;
        let (window, by) = if level {
            let window = whole([x.min(x + a), y.min(y + d), x.max(x + a), y.max(y + d)]);
            let (wide, high) = (f64::from(window[2] - window[0]), f64::from(window[3] - window[1]));
            (window, Matrix([if a < 0.0 { -wide } else { wide }, 0.0, 0.0, if d < 0.0 { -high } else { high }, f64::from(if a < 0.0 { window[2] } else { window[0] }), f64::from(if d < 0.0 { window[3] } else { window[1] })]))
        } else { let by = Matrix([a, b, c, d, x, y]); (whole(by.around([0.0, 0.0, 1.0, 1.0])), by) };
        let (Some(back), [left, top, right, low]) = (by.back(), common(window, seen.window)) else { return };
        if left >= right || top >= low { return; }
        self.left -= 8 * i64::from(right - left) * i64::from(low - top) + own.dots.len() as i64;
        // Of many dots that fall on one their mean counts.
        let many = |count: usize, way: (f64, f64)| ((count as f64 / super::length(way.0, way.1).max(1.0)) as usize).clamp(1, count);
        let (across, down) = (many(own.wide, (by.0[0], by.0[1])), many(own.high, (by.0[2], by.0[3])));
        let made;
        let own = if across > 1 || down > 1 { made = fewer(own, across, down); &made } else { own };
        let (wide, high) = (own.wide as f64, own.high as f64);
        for row in top..low {
            for column in left..right {
                let (a, b) = back.at(f64::from(column) + 0.5, f64::from(row) + 0.5);
                if !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&b) { continue; }
                let dot = between(own, a * wide - 0.5, b * high - 0.5);
                let at = row as usize * self.wide + column as usize;
                let part = (dot >> 24) * seen.cover.as_ref().map_or(255, |cover| u32::from(cover[at])) / 255;
                if part > 0 { self.dots[at] = mixed(self.dots[at], dot & 0xFF_FFFF, part); }
            }
        }
    }
}

fn put(under: u32, ink: Ink, part: u32) -> u32 { match ink.how { How::Over => mixed(under, ink.rgb, part), How::Turned => if part >= 128 { under ^ ink.rgb } else { under }, How::Darker => mixed(under, under & ink.rgb, part) } }

/// The colour of dots and how much of them is there, told so that they can be added.
fn sum(all: &mut [u64; 4], dot: u32, times: u64) { let there = u64::from(dot >> 24) * times; all[3] += there; for (nth, sum) in all[..3].iter_mut().enumerate() { *sum += u64::from(dot >> (16 - 8 * nth) & 255) * there; } }
fn told(all: [u64; 4], times: u64) -> u32 { let there = all[3]; if there == 0 { return 0; } all[..3].iter().fold(((there + times / 2) / times.max(1)).min(255) as u32, |dot, sum| dot << 8 | ((sum + there / 2) / there).min(255) as u32) }

fn fewer(of: &Dots, across: usize, down: usize) -> Dots {
    let (wide, high) = (of.wide.div_ceil(across), of.high.div_ceil(down));
    let mut dots = Vec::with_capacity(wide * high);
    for y in 0..high { for x in 0..wide {
        let (mut all, mut count) = ([0; 4], 0);
        for row in y * down..((y + 1) * down).min(of.high) { for dot in &of.dots[row * of.wide + x * across..row * of.wide + ((x + 1) * across).min(of.wide)] { sum(&mut all, *dot, 1); count += 1; } }
        dots.push(told(all, count));
    } }
    Dots { wide, high, dots }
}
/// What is between the middles of four dots.
fn between(of: &Dots, x: f64, y: f64) -> u32 {
    let place = |at: f64, count: usize| { let at = at.clamp(0.0, (count - 1) as f64); let first = at as usize; (first, (first + 1).min(count - 1), ((at - first as f64) * 256.0) as u64) };
    let ((left, right, after), (up, low, below)) = (place(x, of.wide), place(y, of.high));
    let at = |x: usize, y: usize| of.dots[y * of.wide + x];
    if after == 0 && below == 0 { return at(left, up); }
    let mut all = [0; 4];
    for (dot, times) in [(at(left, up), (256 - after) * (256 - below)), (at(right, up), after * (256 - below)), (at(left, low), (256 - after) * below), (at(right, low), after * below)] { sum(&mut all, dot, times); }
    told(all, 1 << 16)
}

/// Draws a picture so many dots wide and high over the dots that are there, `0x00RRGGBB`; false: not all of it, as that would take too long.
pub fn draw(sheet: &Sheet, dots: &mut [u32], wide: usize, high: usize) -> bool {
    if wide == 0 || high == 0 || dots.len() < wide * high { return false; }
    let by = Matrix::scaled(wide as f64 / sheet.wide, high as f64 / sheet.high);
    let mut easel = Easel { dots, wide, high, by, raster: Raster::new(pixels()), sweep: Sweep::default(), left: (wide * high) as i64 * 600 + 20_000_000 };
    let mut last: Option<(*const Clip, Seen)> = None;
    for Drawn { mark, clip } in &sheet.drawn {
        // What is drawn one after another mostly has the same place.
        let now = clip.as_ref().map_or(core::ptr::null(), Rc::as_ptr);
        if last.as_ref().is_none_or(|(was, _)| *was != now) { let seen = easel.seen(clip.as_ref()); last = Some((now, seen)); }
        let Some((_, seen)) = &last else { continue };
        if easel.left < 0 { return false; }
        if seen.window[0] >= seen.window[2] || seen.window[1] >= seen.window[3] { continue; }
        match mark {
            Mark::Ground { path, rule, ink } => if let Some(place) = path.as_rectangle(&by) { easel.fill(whole(place), *ink, seen); } else if ink.how == How::Turned { easel.turn(path, *rule, *ink, seen); } else { easel.raster.again(pixels()); path.fill(&by, &mut easel.raster); easel.lay(*rule, *ink, seen); },
            Mark::Line { path, line, ink } => { easel.raster.again(pixels()); line.draw(path, &by, &mut easel.raster); easel.lay(Rule::NonZero, *ink, seen); }
            Mark::Dots { dots, place } => easel.image(dots, place, seen),
        }
    }
    true
}
