//! Shapes on a page, of PDF files and of office documents: where points go (ISO 32000-1, 8.3), outlines of lines and curves, and the outline of a line drawn along
//! them with a pen, its ends, corners and dashes (8.4.3).
use alloc::vec::Vec;
use crate::opentype::Pen;
use crate::raster::{Raster, Scale};
use crate::voice::math::{cos, sin, sqrt};

/// Parts of a pixel in which points are given to the raster.
const PARTS: f64 = 256.0;
/// Points further from the page than this many pixels are held there.
const FAR: f64 = 30_000.0;
/// A number in whole parts, of which `one` make one; held where its sums along a line of dots do not overflow.
pub fn fixed(n: f64, one: f64) -> i64 { const MOST: f64 = (1u64 << 46) as f64; (n * one).clamp(-MOST, MOST) as i64 }
/// How many straight pieces a curve becomes at most, and dashes a line.
const MOST_PIECES: usize = 200;
const MOST_DASHES: usize = 20_000;

/// `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [f64; 6]);

impl Matrix {
    pub const SAME: Matrix = Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    pub fn moved(x: f64, y: f64) -> Self { Self([1.0, 0.0, 0.0, 1.0, x, y]) }
    pub fn scaled(x: f64, y: f64) -> Self { Self([x, 0.0, 0.0, y, 0.0, 0.0]) }
    /// This one first, and then the other.
    pub fn then(&self, o: &Matrix) -> Self {
        let ([a, b, c, d, e, f], o) = (self.0, o.0);
        Self([a * o[0] + b * o[2], a * o[1] + b * o[3], c * o[0] + d * o[2], c * o[1] + d * o[3], e * o[0] + f * o[2] + o[4], e * o[1] + f * o[3] + o[5]])
    }
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) { let [a, b, c, d, e, f] = self.0; (a * x + c * y + e, b * x + d * y + f) }
    /// The same without the move.
    pub fn way(&self, x: f64, y: f64) -> (f64, f64) { let [a, b, c, d, ..] = self.0; (a * x + c * y, b * x + d * y) }
    pub fn size(&self) -> f64 { let [a, b, c, d, ..] = self.0; a * d - b * c }
    /// How long a line of 1 becomes, taken over both ways.
    pub fn scale(&self) -> f64 { sqrt(self.size().abs()) }
    pub fn back(&self) -> Option<Self> {
        let ([a, b, c, d, e, f], size) = (self.0, self.size());
        if !(size.abs() > 1e-18) || !size.is_finite() { return None; }
        Some(Self([d / size, -b / size, -c / size, a / size, (c * f - d * e) / size, (b * e - a * f) / size]))
    }
    /// Whether level lines stay level or become upright ones.
    pub fn is_square(&self) -> bool { let [a, b, c, d, ..] = self.0; let small = 1e-6 * (a.abs() + b.abs() + c.abs() + d.abs()); b.abs() <= small && c.abs() <= small || a.abs() <= small && d.abs() <= small }
    /// The box around a rectangle once it is moved.
    pub fn around(&self, r: [f64; 4]) -> [f64; 4] {
        let all = [self.at(r[0], r[1]), self.at(r[2], r[1]), self.at(r[2], r[3]), self.at(r[0], r[3])];
        all.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
    }
}

pub fn floor(x: f64) -> f64 { let n = x as i64 as f64; if n > x { n - 1.0 } else { n } }
pub fn ceil(x: f64) -> f64 { -floor(-x) }

/// How far a point is turned from the right, as the hand of a clock goes.
pub fn angle(x: f64, y: f64) -> f64 {
    if x == 0.0 && y == 0.0 { return 0.0; }
    // Halved until the series is short; the sum of what is left is right to the last figures of a page.
    let (a, b) = (x.abs(), y.abs());
    let mut part = if a > b { b / a } else { a / b };
    for _ in 0..3 { part /= 1.0 + sqrt(1.0 + part * part); }
    let (mut all, mut one, mut nth) = (0.0, part, 1.0);
    while nth < 30.0 { all += one / nth; one *= -part * part; nth += 2.0; }
    let near = all * 8.0;
    let near = if a > b { near } else { core::f64::consts::PI / 2.0 - near };
    let near = if x < 0.0 { core::f64::consts::PI - near } else { near };
    if y < 0.0 { -near } else { near }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step { Move(f64, f64), Line(f64, f64), Curve([f64; 6]), Close }

/// An outline in the units of the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path { pub steps: Vec<Step>, first: (f64, f64), pub at: (f64, f64) }

impl Path {
    pub fn is_empty(&self) -> bool { self.steps.is_empty() }
    pub fn move_to(&mut self, x: f64, y: f64) {
        // Of moves one after another the last counts.
        if let Some(Step::Move(..)) = self.steps.last() { self.steps.pop(); }
        self.steps.push(Step::Move(x, y));
        (self.first, self.at) = ((x, y), (x, y));
    }
    pub fn line_to(&mut self, x: f64, y: f64) { if self.steps.is_empty() { return self.move_to(x, y); } self.steps.push(Step::Line(x, y)); self.at = (x, y); }
    pub fn curve_to(&mut self, p: [f64; 6]) { if self.steps.is_empty() { self.move_to(p[0], p[1]); } self.steps.push(Step::Curve(p)); self.at = (p[4], p[5]); }
    /// A part of an ellipse that goes on from where the path is: `from` is where on it that point lies, and `by` how far it goes, as angles
    /// of the circle that it is once its sides are made the same; a quarter becomes one curve.
    pub fn arc(&mut self, [across, down]: [f64; 2], from: f64, by: f64) {
        if self.steps.is_empty() { return; }
        let by = by.clamp(-2.0 * core::f64::consts::PI, 2.0 * core::f64::consts::PI);
        let middle = (self.at.0 - across * cos(from), self.at.1 - down * sin(from));
        let count = (ceil(by.abs() / core::f64::consts::FRAC_PI_2 - 1e-6) as usize).max(1);
        let step = by / count as f64;
        // How long the handles are for so much of a circle.
        let far = 4.0 / 3.0 * sin(step / 4.0) / cos(step / 4.0);
        for nth in 0..count {
            let (a, b) = (from + step * nth as f64, from + step * (nth + 1) as f64);
            let ((sin_a, cos_a), (sin_b, cos_b)) = ((sin(a), cos(a)), (sin(b), cos(b)));
            let at = |x: f64, y: f64| (middle.0 + across * x, middle.1 + down * y);
            let (p, q, end) = (at(cos_a - far * sin_a, sin_a + far * cos_a), at(cos_b + far * sin_b, sin_b - far * cos_b), at(cos_b, sin_b));
            self.curve_to([p.0, p.1, q.0, q.1, end.0, end.1]);
        }
    }
    pub fn close(&mut self) { if !self.steps.is_empty() { self.steps.push(Step::Close); self.at = self.first; } }
    pub fn rectangle(&mut self, x: f64, y: f64, wide: f64, high: f64) { self.move_to(x, y); self.line_to(x + wide, y); self.line_to(x + wide, y + high); self.line_to(x, y + high); self.close(); }

    /// A box around it once it is moved, the points of its curves within.
    pub fn around(&self, matrix: &Matrix) -> [f64; 4] {
        let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut take = |x: f64, y: f64| { let (x, y) = matrix.at(x, y); all = [all[0].min(x), all[1].min(y), all[2].max(x), all[3].max(y)]; };
        for step in &self.steps { match *step { Step::Move(x, y) | Step::Line(x, y) => take(x, y), Step::Curve(c) => for two in c.chunks_exact(2) { take(two[0], two[1]); }, Step::Close => {} } }
        all
    }

    /// If it is one rectangle with level sides once it is moved: that rectangle.
    pub fn as_rectangle(&self, matrix: &Matrix) -> Option<[f64; 4]> {
        if !matrix.is_square() { return None; }
        let mut corners = [(0.0, 0.0); 4];
        let mut count = 0;
        for (i, step) in self.steps.iter().enumerate() {
            match *step {
                Step::Move(x, y) if i == 0 => { corners[0] = (x, y); count = 1; }
                Step::Line(x, y) if count < 4 => { corners[count] = (x, y); count += 1; }
                // Back at the beginning, drawn or closed.
                Step::Line(x, y) if count == 4 && (x, y) == corners[0] => {}
                Step::Close if i + 1 == self.steps.len() => {}
                _ => return None,
            }
        }
        let [a, b, c, d] = corners;
        let level = a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && d.0 == a.0 || a.0 == b.0 && b.1 == c.1 && c.0 == d.0 && d.1 == a.1;
        (count == 4 && level).then(|| matrix.around([a.0, a.1, c.0, c.1]))
    }

    /// Gives it to a raster in pixels.
    pub fn fill(&self, matrix: &Matrix, raster: &mut Raster) {
        for step in &self.steps {
            match *step {
                Step::Move(x, y) => { let (x, y) = place(matrix, x, y); raster.move_to(x, y); }
                Step::Line(x, y) => { let (x, y) = place(matrix, x, y); raster.line_to(x, y); }
                Step::Curve([a, b, c, d, x, y]) => { let ((a, b), (c, d), (x, y)) = (place(matrix, a, b), place(matrix, c, d), place(matrix, x, y)); raster.curve_to(a, b, c, d, x, y); }
                Step::Close => raster.close(),
            }
        }
        raster.close();
    }

    /// Its lines as points one after another, and whether each is closed. `fine`: how far a curve may be from its pieces.
    pub fn lines(&self, fine: f64) -> Vec<(Vec<(f64, f64)>, bool)> {
        let mut all: Vec<(Vec<(f64, f64)>, bool)> = Vec::new();
        for step in &self.steps {
            match *step {
                Step::Move(x, y) => all.push((alloc::vec![(x, y)], false)),
                step => {
                    // What is drawn after a line was closed goes on from where it began.
                    if let Some((points, true)) = all.last() { let first = points[0]; if step != Step::Close { all.push((alloc::vec![first], false)); } }
                    let Some((points, closed)) = all.last_mut() else { continue };
                    let from = points[points.len() - 1];
                    match step {
                        Step::Line(x, y) => points.push((x, y)),
                        Step::Curve([a, b, c, d, x, y]) => {
                            let bend = [from.0 - 2.0 * a + c, from.1 - 2.0 * b + d, a - 2.0 * c + x, b - 2.0 * d + y].iter().fold(0.0f64, |most, n| most.max(n.abs()));
                            let count = (sqrt(0.75 * bend * 1.5 / fine) as usize + 1).min(MOST_PIECES);
                            for i in 1..count {
                                let t = i as f64 / count as f64;
                                let s = 1.0 - t;
                                let (p, q, r, u) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
                                points.push((p * from.0 + q * a + r * c + u * x, p * from.1 + q * b + r * d + u * y));
                            }
                            points.push((x, y));
                        }
                        _ => *closed = true,
                    }
                }
            }
        }
        all
    }
}

fn place(matrix: &Matrix, x: f64, y: f64) -> (i32, i32) {
    let (x, y) = matrix.at(x, y);
    let held = |n: f64| (floor(n.clamp(-FAR, FAR) * PARTS + 0.5)) as i32;
    (held(x), held(y))
}

/// A raster that takes points in 1/256 of a pixel, down being more.
pub fn pixels() -> Scale { Scale { x: 1 << 20, y: -(1 << 20), left: 0, top: 0 } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap { Butt, Round, Square }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join { Miter, Round, Bevel }

/// How a line is drawn. The dashes and gaps are in the units of the page, as its width is.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub width: f64, pub cap: Cap, pub join: Join, pub miter: f64, pub dashes: Vec<f64>, pub from: f64 }

impl Default for Line { fn default() -> Self { Self { width: 1.0, cap: Cap::Butt, join: Join::Miter, miter: 10.0, dashes: Vec::new(), from: 0.0 } } }

impl Line {
    /// Gives a raster what a pen covers that goes along a path. A line is a pixel wide at least.
    pub fn draw(&self, path: &Path, matrix: &Matrix, raster: &mut Raster) {
        let scale = matrix.scale();
        if !(scale > 1e-9) || !scale.is_finite() { return; }
        let half = (self.width.abs() / 2.0).max(0.5 / scale);
        let mut pen = Outline { matrix, raster, half, fine: 0.1 / scale };
        for (points, closed) in path.lines(0.1 / scale) {
            let mut line: Vec<(f64, f64)> = Vec::with_capacity(points.len());
            for p in points { if line.last() != Some(&p) { line.push(p); } }
            if closed && line.len() > 1 && line[0] == line[line.len() - 1] { line.pop(); }
            if line.len() < 2 {
                // A point has only what its ends give it.
                let (x, y) = line[0];
                if self.cap != Cap::Butt && (closed || path.steps.len() > 1) { pen.cap(self.cap, (x, y), (1.0, 0.0)); pen.cap(self.cap, (x, y), (-1.0, 0.0)); }
                continue;
            }
            if self.dashes.is_empty() { self.along(&line, closed, &mut pen); } else { self.dashed(line, closed, &mut pen); }
        }
    }

    fn along(&self, line: &[(f64, f64)], closed: bool, pen: &mut Outline) {
        let count = if closed { line.len() } else { line.len() - 1 };
        let ways: Vec<(f64, f64)> = (0..count).map(|i| unit(line[i], line[(i + 1) % line.len()])).collect();
        for i in 0..count {
            pen.piece(line[i], line[(i + 1) % line.len()], ways[i]);
            if i + 1 < count { pen.join(self, line[i + 1], ways[i], ways[i + 1]); } else if closed { pen.join(self, line[0], ways[i], ways[0]); }
        }
        if !closed { pen.cap(self.cap, line[0], (-ways[0].0, -ways[0].1)); pen.cap(self.cap, line[line.len() - 1], ways[count - 1]); }
    }

    fn dashed(&self, mut line: Vec<(f64, f64)>, closed: bool, pen: &mut Outline) {
        if closed { line.push(line[0]); }
        let whole: f64 = self.dashes.iter().sum();
        if !(whole > 0.0) || !whole.is_finite() || self.dashes.iter().any(|&n| n < 0.0) { return self.along(&line, false, pen); }
        // Where in the dashes the line begins.
        let turn = whole * if self.dashes.len() % 2 == 1 { 2.0 } else { 1.0 };
        // One that begins too far for its place to be known begins with the first.
        let from = if self.from.abs() / turn < 1e12 { self.from } else { 0.0 };
        let mut left = (from - floor(from / turn) * turn).max(0.0);
        let mut nth = 0;
        while left >= self.dashes[nth % self.dashes.len()] && nth < 2 * self.dashes.len() { left -= self.dashes[nth % self.dashes.len()]; nth += 1; }
        left = (self.dashes[nth % self.dashes.len()] - left).max(0.0);
        let long: f64 = line.windows(2).map(|two| far(two[0], two[1])).sum();
        // Dashes too small to be seen are a line.
        if long / whole * self.dashes.len() as f64 > MOST_DASHES as f64 { return self.along(&line, false, pen); }
        let mut dash = if nth % 2 == 0 { alloc::vec![line[0]] } else { Vec::new() };
        for two in line.windows(2) {
            let (a, b) = (two[0], two[1]);
            let (length, way) = (far(a, b), unit(a, b));
            let mut done = 0.0;
            while length - done > left {
                done += left;
                let p = (a.0 + way.0 * done, a.1 + way.1 * done);
                if nth % 2 == 0 { dash.push(p); self.dash(&dash, way, pen); dash.clear(); } else { dash = alloc::vec![p]; }
                nth += 1;
                left = self.dashes[nth % self.dashes.len()];
            }
            left -= length - done;
            if nth % 2 == 0 { dash.push(b); }
        }
        if dash.len() > 1 { self.dash(&dash, (1.0, 0.0), pen); }
    }

    fn dash(&self, dash: &[(f64, f64)], way: (f64, f64), pen: &mut Outline) {
        let mut line: Vec<(f64, f64)> = Vec::with_capacity(dash.len());
        for &p in dash { if line.last() != Some(&p) { line.push(p); } }
        // A dash of no length is a point that knows its way.
        if line.len() < 2 { if self.cap != Cap::Butt { pen.cap(self.cap, line[0], way); pen.cap(self.cap, line[0], (-way.0, -way.1)); } return; }
        self.along(&line, false, pen);
    }
}

fn far(a: (f64, f64), b: (f64, f64)) -> f64 { let (x, y) = (b.0 - a.0, b.1 - a.1); sqrt(x * x + y * y) }
fn unit(a: (f64, f64), b: (f64, f64)) -> (f64, f64) { let n = far(a, b); if n > 0.0 { ((b.0 - a.0) / n, (b.1 - a.1) / n) } else { (1.0, 0.0) } }

// Pieces of a drawn line, each an outline that turns the same way, so that together they fill what any of them covers.
struct Outline<'a> { matrix: &'a Matrix, raster: &'a mut Raster, half: f64, fine: f64 }

impl Outline<'_> {
    fn shape(&mut self, points: &[(f64, f64)]) {
        // The way round is made the same for all.
        let turn: f64 = (0..points.len()).map(|i| { let (a, b) = (points[i], points[(i + 1) % points.len()]); a.0 * b.1 - b.0 * a.1 }).sum();
        let mut give = |i: usize, p: (f64, f64)| { let (x, y) = place(self.matrix, p.0, p.1); if i == 0 { self.raster.move_to(x, y); } else { self.raster.line_to(x, y); } };
        if turn >= 0.0 { for (i, &p) in points.iter().enumerate() { give(i, p); } } else { for (i, &p) in points.iter().rev().enumerate() { give(i, p); } }
        self.raster.close();
    }

    fn piece(&mut self, a: (f64, f64), b: (f64, f64), way: (f64, f64)) {
        let (x, y) = (-way.1 * self.half, way.0 * self.half);
        self.shape(&[(a.0 + x, a.1 + y), (a.0 - x, a.1 - y), (b.0 - x, b.1 - y), (b.0 + x, b.1 + y)]);
    }

    fn join(&mut self, line: &Line, p: (f64, f64), a: (f64, f64), b: (f64, f64)) {
        let (turn, same) = (a.0 * b.1 - a.1 * b.0, a.0 * b.0 + a.1 * b.1);
        if turn.abs() < 1e-9 && same > 0.0 { return; }
        // The outer side is the one the line turns away from.
        let side = if turn > 0.0 { -self.half } else { self.half };
        let (from, to) = ((-a.1 * side, a.0 * side), (-b.1 * side, b.0 * side));
        let outer = |v: (f64, f64)| (p.0 + v.0, p.1 + v.1);
        match line.join {
            Join::Round => self.round(p, from, to),
            // The miter's length over the line's width: one over the sine of half the angle.
            Join::Miter if (1.0 + same) * line.miter * line.miter >= 2.0 && same > -0.9999 => {
                let middle = ((from.0 + to.0) / (1.0 + same), (from.1 + to.1) / (1.0 + same));
                self.shape(&[p, outer(from), outer(middle), outer(to)]);
            }
            _ => self.shape(&[p, outer(from), outer(to)]),
        }
    }

    // The part of a circle around `p` from one of its spokes to another, by the shorter way.
    fn round(&mut self, p: (f64, f64), from: (f64, f64), to: (f64, f64)) {
        let mut points = alloc::vec![p, (p.0 + from.0, p.1 + from.1)];
        self.arc(p, from, to, 0, &mut points);
        points.push((p.0 + to.0, p.1 + to.1));
        self.shape(&points);
    }

    fn arc(&self, p: (f64, f64), from: (f64, f64), to: (f64, f64), deep: usize, points: &mut Vec<(f64, f64)>) {
        let (x, y) = (from.0 + to.0, from.1 + to.1);
        let long = sqrt(x * x + y * y);
        // The middle of two spokes that lie opposite one another is upright to them.
        let middle = if long > self.half * 1e-6 { (x * self.half / long, y * self.half / long) } else { (-from.1, from.0) };
        let deviates = far((x / 2.0, y / 2.0), middle);
        if deep >= 8 || deviates <= self.fine { return; }
        self.arc(p, from, middle, deep + 1, points);
        points.push((p.0 + middle.0, p.1 + middle.1));
        self.arc(p, middle, to, deep + 1, points);
    }

    // The end of a line that goes `way`.
    fn cap(&mut self, cap: Cap, p: (f64, f64), way: (f64, f64)) {
        let half = self.half;
        let (x, y) = (-way.1 * half, way.0 * half);
        match cap {
            Cap::Butt => {}
            Cap::Square => { let (dx, dy) = (way.0 * half, way.1 * half); self.shape(&[(p.0 + x, p.1 + y), (p.0 - x, p.1 - y), (p.0 - x + dx, p.1 - y + dy), (p.0 + x + dx, p.1 + y + dy)]); }
            Cap::Round => {
                let top = (way.0 * half, way.1 * half);
                let mut points = alloc::vec![(p.0 - x, p.1 - y)];
                self.arc(p, (-x, -y), top, 0, &mut points);
                points.push((p.0 + top.0, p.1 + top.1));
                self.arc(p, top, (x, y), 0, &mut points);
                points.push((p.0 + x, p.1 + y));
                self.shape(&points);
            }
        }
    }
}
