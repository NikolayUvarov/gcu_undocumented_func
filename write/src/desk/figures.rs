//! What is drawn of things that a document has no place for, as dots (000-APP-0406).
use crate::figure::{Ink, Line, Part, Tint};
use crate::pose::Pose;
use mind::faces::{mixed, Dots};
use mind::outline::{pixels, Cap, Join, Line as Pen, Matrix, Path, Step};
use mind::raster::{Raster, Rule, Sweep};
use alloc::vec::Vec;

/// A line as a pen draws it, `scale` times as large.
pub fn pen(line: &Line, scale: f64) -> Pen {
    let width = (f64::from(line.thick) * scale).max(1.0);
    let dashes = line.dashes().into_iter().map(|part| f64::from(part) * width).collect();
    Pen { width, cap: if line.round { Cap::Round } else { Cap::Butt }, join: if line.sharp { Join::Miter } else { Join::Round }, miter: 8.0, dashes, from: 0.0 }
}

// Moved to its dots.
fn moved(path: &Path, to: &Matrix) -> Path {
    let mut out = Path::default();
    for step in &path.steps {
        let at = |x: f64, y: f64| to.at(x, y);
        match *step {
            Step::Move(x, y) => { let (x, y) = at(x, y); out.move_to(x, y); }
            Step::Line(x, y) => { let (x, y) = at(x, y); out.line_to(x, y); }
            Step::Curve([a, b, c, d, x, y]) => { let ((a, b), (c, d), (x, y)) = (at(a, b), at(c, d), at(x, y)); out.curve_to([a, b, c, d, x, y]); }
            Step::Close => out.close(),
        }
    }
    out
}
// Level and upright lines of whole dots cover whole ones: `odd`: how many these are.
fn sharpened(path: &Path, odd: bool) -> Path {
    if path.steps.iter().any(|step| matches!(step, Step::Curve(_))) { return path.clone(); }
    let on = |n: f64| if odd { mind::outline::floor(n) + 0.5 } else { mind::outline::floor(n + 0.5) };
    let mut out = Path::default();
    for (points, closed) in path.lines(1.0) {
        let count = points.len();
        let own: Vec<(f64, f64)> = (0..count).map(|nth| {
            let (x, y) = points[nth];
            let beside = [nth.checked_sub(1).or(closed.then_some(count - 1)), if nth + 1 < count { Some(nth + 1) } else { closed.then_some(0) }];
            let near = |far: &dyn Fn((f64, f64)) -> f64| beside.iter().flatten().any(|&other| other != nth && far(points[other]).abs() < 0.02);
            (if near(&|other| other.0 - x) { on(x) } else { x }, if near(&|other| other.1 - y) { on(y) } else { y })
        }).collect();
        for (nth, &(x, y)) in own.iter().enumerate() { if nth == 0 { out.move_to(x, y); } else { out.line_to(x, y); } }
        if closed { out.close(); }
    }
    out
}

/// The most dots that are drawn for something that is turned.
const MOST: f64 = 2_000_000.0;
/// Draws something so wide and so high around a middle, turned as `pose` says: `made` draws it upright, with its corner at a dot and so
/// large a part of its size. It is drawn on white and on black, which tells how much of the paper is seen through it.
pub fn turned(to: &mut Dots, (x, y): (f64, f64), (wide, high): (f64, f64), pose: &Pose, made: &mut dyn FnMut(&mut Dots, f64)) {
    let around = pose.around((wide as f32, high as f32));
    let window = |middle: f64, long: f32, all: usize| ((middle - f64::from(long) / 2.0) as i64 - 1).clamp(0, all as i64) as usize..((middle + f64::from(long) / 2.0) as i64 + 2).clamp(0, all as i64) as usize;
    let (columns, rows) = (window(x, around.0, to.width), window(y, around.1, to.height));
    if columns.is_empty() || rows.is_empty() || wide < 1.0 || high < 1.0 { return; }
    let part = if wide * high > MOST { mind::voice::math::sqrt(MOST / (wide * high)) } else { 1.0 };
    let (w, h) = ((wide * part) as usize + 1, (high * part) as usize + 1);
    let on = [0xFF_FFFF, 0].map(|paper| { let mut dots = alloc::vec![paper; w * h]; made(&mut Dots { dots: &mut dots, width: w, height: h }, part); dots });
    let (sin, cos) = pose.sines();
    let (sin, cos) = (f64::from(sin), f64::from(cos));
    for row in rows {
        for column in columns.clone() {
            let (a, b) = (column as f64 + 0.5 - x, row as f64 + 0.5 - y);
            let (a, b) = (((a * cos + b * sin + wide / 2.0) * part - 0.5) * 256.0, ((b * cos - a * sin + high / 2.0) * part - 0.5) * 256.0);
            if a <= -256.0 || b <= -256.0 || a >= (w * 256) as f64 || b >= (h * 256) as f64 { continue; }
            let (a, b) = (mind::outline::floor(a + 0.5) as i32, mind::outline::floor(b + 0.5) as i32);
            let ((left, up), (after, below)) = ((a >> 8, b >> 8), ((a & 255) as u32, (b & 255) as u32));
            // Beside it there is nothing but paper.
            let own = [(0xFF_FFFF, &on[0]), (0, &on[1])].map(|(paper, dots)| {
                let at = |x: i32, y: i32| if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) { dots[y as usize * w + x as usize] } else { paper };
                mixed(mixed(at(left, up), at(left + 1, up), after), mixed(at(left, up + 1), at(left + 1, up + 1), after), below)
            });
            if own[0] == 0xFF_FFFF && own[1] == 0 { continue; }
            let dot = &mut to.dots[row * to.width + column];
            let one = |shift: u32| { let [white, black, under] = [own[0], own[1], *dot].map(|dot| dot >> shift & 255); (black + under * white.saturating_sub(black) / 255).min(255) << shift };
            *dot = one(16) | one(8) | one(0);
        }
    }
}

/// Draws parts of a figure that has its corner at a dot, `scale` dots for each of its lengths; `colour`: what a colour is on this paper.
pub fn draw(to: &mut Dots, parts: &[Part], (left, top): (i32, i32), scale: f64, colour: &dyn Fn(Ink) -> u32) {
    let place = Matrix::scaled(scale, scale).then(&Matrix::moved(left.into(), top.into()));
    let window = [0, 0, to.width as i32, to.height as i32];
    let (mut raster, mut sweep) = (Raster::new(pixels()), Sweep::default());
    for part in parts {
        let path = moved(&part.path(), &place);
        let around = path.around(&Matrix::SAME);
        let far = part.line.map_or(0.0, |line| f64::from(line.thick) * scale * 5.0) + 2.0;
        if around[2] + far < 0.0 || around[3] + far < 0.0 || around[0] - far > to.width as f64 || around[1] - far > to.height as f64 { continue; }
        let mut paint = |raster: &Raster, rule: Rule, tint: &Tint| {
            let (ink, there, wide) = (colour(tint.ink), u32::from(tint.there), to.width);
            raster.sweep(window, rule, &mut sweep, &mut |y, x, cover| {
                for (dot, &part) in to.dots[y as usize * wide + x as usize..].iter_mut().zip(cover) { if part > 0 { *dot = mixed(*dot, ink, if there == 255 { part.into() } else { u32::from(part) * there / 255 }); } }
            });
        };
        let mut pen = part.line.map(|line| (pen(&line, scale), line.tint));
        let mut path = path;
        // A line is as many dots thick as it is about, if it is a thin one.
        if let Some((pen, _)) = &mut pen { if pen.width < 8.0 { let whole = mind::outline::floor(pen.width + 0.5); let own = sharpened(&path, whole as i32 % 2 == 1); if own != path { (path, pen.width) = (own, whole); } } }
        if let Some(ground) = &part.ground { raster.again(pixels()); path.fill(&Matrix::SAME, &mut raster); paint(&raster, Rule::EvenOdd, ground); }
        if let Some((pen, tint)) = &pen { raster.again(pixels()); pen.draw(&path, &Matrix::SAME, &mut raster); paint(&raster, Rule::NonZero, tint); }
    }
}
