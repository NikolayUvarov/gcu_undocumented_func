//! Colours that go over into one another (ISO 32000-1, 8.7.4.5): by a function of the place, along a line, between two
//! circles, and over nets of triangles and curved patches.
use super::colour::Space;
use super::file::File;
use super::function::{numbers, Function};
use super::layer::Layer;
use super::pages::four;
use mind::outline::{ceil, floor, Matrix};
use super::value::{Dict, Value};
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::voice::math::sqrt;

/// Colours in the table of one that goes along one number.
const STEPS: usize = 256;
/// Corners of nets.
const MOST: usize = 1 << 18;

type Point = (f64, f64);
/// A corner of a triangle in dots, and its colour: its numbers, or one that a function takes.
#[derive(Clone)]
struct Corner { at: Point, colour: Rc<[f64]> }

enum Kind {
    Place { function: Function, domain: [f64; 4], matrix: Matrix },
    Axis([f64; 4]),
    Circles([f64; 6]),
    Net(Vec<[Corner; 3]>),
}

pub struct Shade { kind: Kind, matrix: Matrix, space: Rc<Space>, domain: [f64; 2], extend: [bool; 2], table: Vec<u32>, ground: Option<u32>, around: Option<[f64; 4]> }

impl Shade {
    /// Reads a shading; `matrix` places its own units on the dots.
    pub fn new(file: &File, value: &Value, matrix: &Matrix) -> Option<Self> {
        let value = file.value(value);
        let dict = value.dict()?;
        let space = Space::new(file, dict.get("ColorSpace"))?;
        let function = Some(dict.get("Function")).filter(|value| !value.is_null()).and_then(|value| Function::new(file, value));
        let domain: Vec<f64> = numbers(file, dict.get("Domain"));
        let kind = file.get(dict, "ShadingType").whole()?;
        let coordinates = numbers(file, dict.get("Coords"));
        let mut own = domain.get(..2).map_or([0.0, 1.0], |two| [two[0], two[1]]);
        let kind = match kind {
            1 => Kind::Place { function: Function::new(file, dict.get("Function"))?, domain: domain.try_into().unwrap_or([0.0, 1.0, 0.0, 1.0]), matrix: numbers(file, dict.get("Matrix")).try_into().map_or(Matrix::SAME, Matrix) },
            2 => Kind::Axis(coordinates.get(..4)?.try_into().ok()?),
            3 => Kind::Circles(coordinates.get(..6)?.try_into().ok()?),
            4..=7 => {
                let stream = value.stream()?;
                let data = file.unpacked(stream, 32 << 20).data;
                let net = Net::new(file, dict, &data, if function.is_some() { 1 } else { space.count() })?;
                // The function takes what the corners have.
                if function.is_some() { own = net.colours.first().copied().unwrap_or(own); }
                Kind::Net(net.read(kind, file.get(dict, "VerticesPerRow").count().unwrap_or(0), matrix))
            }
            _ => return None,
        };
        let table = match &function {
            Some(function) if !matches!(kind, Kind::Place { .. }) => (0..STEPS).map(|i| 0xFF00_0000 | space.look(&function.of(&[own[0] + (own[1] - own[0]) * i as f64 / (STEPS - 1) as f64]))).collect(),
            None if matches!(kind, Kind::Axis(_) | Kind::Circles(_)) => return None,
            _ => Vec::new(),
        };
        let truth = |nth: usize| file.get(dict, "Extend").list().and_then(|list| list.get(nth)).map(|one| file.value(one)).and_then(|one| one.truth()).unwrap_or(false);
        let ground = Some(numbers(file, dict.get("Background"))).filter(|all| !all.is_empty()).map(|all| 0xFF00_0000 | space.look(&all));
        Some(Self { kind, matrix: *matrix, domain: own, extend: [truth(0), truth(1)], table, ground, around: four(file, &file.get(dict, "BBox")), space })
    }

    // The colour at a part of the way.
    fn along(&self, t: f64) -> u32 { self.table[((t.clamp(0.0, 1.0) * (STEPS - 1) as f64) + 0.5) as usize] }

    /// Draws it on a layer. `ground`: whether what is around it has the colour that is told for that.
    pub fn draw(&self, layer: &mut Layer, ground: bool) {
        if let Some(colour) = self.ground.filter(|_| ground) { layer.pixels.fill(colour); }
        let area = layer.area;
        layer.used = area;
        let wide = layer.wide();
        if wide == 0 { return; }
        if let Kind::Net(net) = &self.kind { for three in net { self.triangle(three, layer); } return; }
        let Some(back) = self.matrix.back() else { return };
        for (line, row) in layer.pixels.chunks_mut(wide).enumerate() {
            let (mut x, mut y) = back.at(area[0] as f64 + 0.5, area[1] as f64 + line as f64 + 0.5);
            let (dx, dy) = back.way(1.0, 0.0);
            match &self.kind {
                Kind::Axis([x0, y0, x1, y1]) if self.around.is_none() => {
                    // The way along the line goes by even steps.
                    let long = (x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0);
                    if long <= 0.0 { continue; }
                    let fixed = |n: f64| mind::outline::fixed(n, 16_777_216.0);
                    let (mut t, step) = (fixed(((x - x0) * (x1 - x0) + (y - y0) * (y1 - y0)) / long), fixed((dx * (x1 - x0) + dy * (y1 - y0)) / long));
                    for dot in row {
                        if (t >= 0 || self.extend[0]) && (t <= 1 << 24 || self.extend[1]) { *dot = self.table[((t.clamp(0, 1 << 24) * (STEPS as i64 - 1) + (1 << 23)) >> 24) as usize]; }
                        t += step;
                    }
                }
                _ => for dot in row { if let Some(colour) = self.at(x, y) { *dot = colour; } x += dx; y += dy; },
            }
        }
    }

    fn at(&self, x: f64, y: f64) -> Option<u32> {
        if self.around.is_some_and(|a| x < a[0] || y < a[1] || x > a[2] || y > a[3]) { return None; }
        match &self.kind {
            Kind::Place { function, domain, matrix } => {
                let (x, y) = matrix.back()?.at(x, y);
                (x >= domain[0] && x <= domain[1] && y >= domain[2] && y <= domain[3]).then(|| 0xFF00_0000 | self.space.look(&function.of(&[x, y])))
            }
            Kind::Axis([x0, y0, x1, y1]) => {
                let long = (x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0);
                let t = if long > 0.0 { ((x - x0) * (x1 - x0) + (y - y0) * (y1 - y0)) / long } else { return None };
                ((t >= 0.0 || self.extend[0]) && (t <= 1.0 || self.extend[1])).then(|| self.along(t))
            }
            Kind::Circles([x0, y0, r0, x1, y1, r1]) => {
                // The last circle of those between the two, or beyond them, that goes through the point.
                let (dx, dy, dr) = (x1 - x0, y1 - y0, r1 - r0);
                let (px, py) = (x - x0, y - y0);
                let (a, b, c) = (dx * dx + dy * dy - dr * dr, px * dx + py * dy + r0 * dr, px * px + py * py - r0 * r0);
                let good = |t: f64| (r0 + t * dr >= 0.0 && (t >= 0.0 || self.extend[0]) && (t <= 1.0 || self.extend[1])).then_some(t);
                let t = if a.abs() < 1e-9 { if b == 0.0 { return None; } good(c / (2.0 * b))? } else {
                    let under = b * b - a * c;
                    if under < 0.0 { return None; }
                    let root = sqrt(under);
                    let (one, other) = ((b + root) / a, (b - root) / a);
                    good(one.max(other)).or_else(|| good(one.min(other)))?
                };
                Some(self.along(t))
            }
            Kind::Net(_) => None,
        }
    }

    // A triangle whose colour goes over from corner to corner; dots whose middle is in it are painted.
    fn triangle(&self, three: &[Corner; 3], layer: &mut Layer) {
        let [a, b, c] = [three[0].at, three[1].at, three[2].at];
        let area = layer.area;
        let size = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if !(size.abs() > 1e-9) || !size.is_finite() { return; }
        let (top, bottom) = (floor(a.1.min(b.1).min(c.1)).max(area[1] as f64) as i32, ceil(a.1.max(b.1).max(c.1)).min(area[3] as f64) as i32);
        let wide = layer.wide();
        let mut colour = alloc::vec![0.0; three[0].colour.len()];
        for y in top..bottom {
            let at = y as f64 + 0.5;
            // Where the row goes into the triangle and out of it.
            let (mut from, mut to) = (f64::MAX, f64::MIN);
            for (p, q) in [(a, b), (b, c), (c, a)] { if (p.1 <= at) != (q.1 <= at) { let x = p.0 + (at - p.1) * (q.0 - p.0) / (q.1 - p.1); from = from.min(x); to = to.max(x); } }
            if from > to { continue; }
            // A little more on each side: no gap is left between two of a net.
            let (first, last) = (ceil((from - 0.5 - 1e-6).max(area[0] as f64)) as i32, floor((to - 0.5 + 1e-6).min(area[2] as f64 - 1.0)) as i32);
            for x in first..=last {
                let px = x as f64 + 0.5;
                let v = ((px - a.0) * (c.1 - a.1) - (at - a.1) * (c.0 - a.0)) / size;
                let w = ((b.0 - a.0) * (at - a.1) - (b.1 - a.1) * (px - a.0)) / size;
                let u = 1.0 - v - w;
                for (i, to) in colour.iter_mut().enumerate() { *to = u * three[0].colour[i] + v * three[1].colour[i] + w * three[2].colour[i]; }
                let look = if self.table.is_empty() { 0xFF00_0000 | self.space.look(&colour) } else { let long = self.domain[1] - self.domain[0]; self.along(if long != 0.0 { (colour[0] - self.domain[0]) / long } else { 0.0 }) };
                layer.pixels[(y - area[1]) as usize * wide + (x - area[0]) as usize] = look;
            }
        }
    }
}

// The numbers of a net, by bits.
struct Net<'a> { data: &'a [u8], at: usize, place: usize, colour: usize, flag: usize, across: [f64; 2], up: [f64; 2], colours: Vec<[f64; 2]> }

impl<'a> Net<'a> {
    fn new(file: &File, dict: &Dict, data: &'a [u8], count: usize) -> Option<Self> {
        let of = |name: &str| file.get(dict, name).count();
        let decode = numbers(file, dict.get("Decode"));
        if decode.len() < 4 + 2 * count { return None; }
        let two = |nth: usize| [decode[2 * nth], decode[2 * nth + 1]];
        let (place, colour) = (of("BitsPerCoordinate")?, of("BitsPerComponent")?);
        if !(1..=32).contains(&place) || !(1..=16).contains(&colour) { return None; }
        Some(Self { data, at: 0, place, colour, flag: of("BitsPerFlag").unwrap_or(8).clamp(1, 8), across: two(0), up: two(1), colours: (0..count).map(|i| two(2 + i)).collect() })
    }
    fn bits(&mut self, count: usize) -> Option<u32> {
        if self.at + count > self.data.len() * 8 { return None; }
        let mut n = 0u32;
        for _ in 0..count { n = n << 1 | (self.data[self.at / 8] >> (7 - self.at % 8) & 1) as u32; self.at += 1; }
        Some(n)
    }
    fn number(&mut self, count: usize, [from, to]: [f64; 2]) -> Option<f64> { let top = ((1u64 << count) - 1) as f64; Some(from + self.bits(count)? as f64 * (to - from) / top) }
    fn point(&mut self, matrix: &Matrix) -> Option<Point> { let (x, y) = (self.number(self.place, self.across)?, self.number(self.place, self.up)?); Some(matrix.at(x, y)) }
    fn look(&mut self) -> Option<Rc<[f64]>> { (0..self.colours.len()).map(|i| self.number(self.colour, self.colours[i])).collect() }
    fn whole(&mut self) { self.at = self.at.div_ceil(8) * 8; }

    fn read(mut self, kind: i64, row: usize, matrix: &Matrix) -> Vec<[Corner; 3]> {
        let mut net = Vec::new();
        match kind {
            4 => {
                let mut last: Vec<Corner> = Vec::new();
                while let Some(flag) = self.bits(self.flag) {
                    let (Some(at), Some(colour)) = (self.point(matrix), self.look()) else { break };
                    self.whole();
                    let corner = Corner { at, colour };
                    match (flag & 3, last.len()) {
                        (1, 3) => { last.remove(0); }
                        (2, 3) => { last.remove(1); }
                        (_, 3) => last.clear(),
                        _ => {}
                    }
                    last.push(corner);
                    if let [a, b, c] = &last[..] { net.push([a.clone(), b.clone(), c.clone()]); }
                    if net.len() > MOST { break; }
                }
            }
            5 if row >= 2 && row <= MOST => {
                let mut above: Vec<Corner> = Vec::new();
                loop {
                    let mut own = Vec::new();
                    while own.len() < row { let (Some(at), Some(colour)) = (self.point(matrix), self.look()) else { return net }; self.whole(); own.push(Corner { at, colour }); }
                    for i in 1..row.min(above.len()) { net.push([above[i - 1].clone(), above[i].clone(), own[i - 1].clone()]); net.push([above[i].clone(), own[i - 1].clone(), own[i].clone()]); }
                    if net.len() > MOST { return net; }
                    above = own;
                }
            }
            6 | 7 => {
                let count = if kind == 6 { 12 } else { 16 };
                let (mut points, mut colours): (Vec<Point>, Vec<Rc<[f64]>>) = (Vec::new(), Vec::new());
                while let Some(flag) = self.bits(self.flag) {
                    // One that goes on from the patch before takes a side of it.
                    let (mut own, mut looks) = (Vec::with_capacity(count), Vec::with_capacity(4));
                    let side = (flag & 3) as usize;
                    if side > 0 { if points.len() < 12 { break; } for i in 0..4 { own.push(points[(3 * side + i) % 12]); } looks.push(colours[side].clone()); looks.push(colours[(side + 1) % 4].clone()); }
                    while own.len() < count { let Some(point) = self.point(matrix) else { return net }; own.push(point); }
                    while looks.len() < 4 { let Some(look) = self.look() else { return net }; looks.push(look); }
                    self.whole();
                    patch(&own, &looks, &mut net);
                    if net.len() > MOST { break; }
                    (points, colours) = (own, looks);
                }
            }
            _ => {}
        }
        net
    }
}

// A patch of four curved sides as triangles.
fn patch(p: &[Point], looks: &[Rc<[f64]>], net: &mut Vec<[Corner; 3]>) {
    // The points of its net of 4 by 4, by row and column; the file goes round it, and then to the four within.
    const PLACES: [(usize, usize); 16] = [(0, 0), (0, 1), (0, 2), (0, 3), (1, 3), (2, 3), (3, 3), (3, 2), (3, 1), (3, 0), (2, 0), (1, 0), (1, 1), (1, 2), (2, 2), (2, 1)];
    let mut m = [[(0.0, 0.0); 4]; 4];
    for (&point, (i, j)) in p.iter().zip(PLACES) { m[i][j] = point; }
    if p.len() == 12 {
        // The points within follow from those around (8.7.4.5.7).
        let mean = |own: Point, near: [Point; 2], corners: [Point; 2], opposite: [Point; 2], far: Point| {
            let of = |f: fn(Point) -> f64| (-4.0 * f(own) + 6.0 * (f(near[0]) + f(near[1])) - 2.0 * (f(corners[0]) + f(corners[1])) + 3.0 * (f(opposite[0]) + f(opposite[1])) - f(far)) / 9.0;
            (of(|p| p.0), of(|p| p.1))
        };
        m[1][1] = mean(m[0][0], [m[0][1], m[1][0]], [m[0][3], m[3][0]], [m[3][1], m[1][3]], m[3][3]);
        m[1][2] = mean(m[0][3], [m[0][2], m[1][3]], [m[0][0], m[3][3]], [m[3][2], m[1][0]], m[3][0]);
        m[2][1] = mean(m[3][0], [m[3][1], m[2][0]], [m[3][3], m[0][0]], [m[0][1], m[2][3]], m[0][3]);
        m[2][2] = mean(m[3][3], [m[3][2], m[2][3]], [m[3][0], m[0][3]], [m[0][2], m[2][0]], m[0][0]);
    }
    let (low, high) = m.iter().flatten().fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(low, high), p| ((low.0.min(p.0), low.1.min(p.1)), (high.0.max(p.0), high.1.max(p.1))));
    let pieces = (((high.0 - low.0).max(high.1 - low.1) / 12.0) as usize).min(20) + 4;
    let curve = |t: f64| { let s = 1.0 - t; [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t] };
    let corner = |i: usize, j: usize| {
        let (u, v) = (i as f64 / pieces as f64, j as f64 / pieces as f64);
        let (a, b) = (curve(u), curve(v));
        let mut at = (0.0, 0.0);
        for (r, row) in m.iter().enumerate() { for (c, p) in row.iter().enumerate() { let part = a[r] * b[c]; at.0 += part * p.0; at.1 += part * p.1; } }
        // The colours are those of the corners in the file's order.
        let colour = (0..looks[0].len()).map(|n| (1.0 - u) * ((1.0 - v) * looks[0][n] + v * looks[1][n]) + u * ((1.0 - v) * looks[3][n] + v * looks[2][n])).collect();
        Corner { at, colour }
    };
    let mut above: Vec<Corner> = (0..=pieces).map(|j| corner(0, j)).collect();
    for i in 1..=pieces {
        let own: Vec<Corner> = (0..=pieces).map(|j| corner(i, j)).collect();
        for j in 1..=pieces { net.push([above[j - 1].clone(), above[j].clone(), own[j - 1].clone()]); net.push([above[j].clone(), own[j - 1].clone(), own[j].clone()]); }
        above = own;
    }
}
