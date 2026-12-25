//! Outlines filled with smooth edges (256-APP-0324): each pixel gets the part of it that the outline covers, exactly, in
//! whole numbers. Where parts of an outline lie over one another the sum of their turns counts, as in FreeType.

use crate::opentype::Pen;
use alloc::vec::Vec;

/// Parts of a pixel in which edges are told.
const ONE: i32 = 256;
/// How many straight pieces a curve becomes at most.
const MOST_PIECES: i32 = 256;

/// How an outline gets onto the screen: pixels for each unit of its own (16.16 of 1/64 for 1/64), and where its zero lies
/// (1/64 of a pixel). Down is more on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scale { pub x: i32, pub y: i32, pub left: i32, pub top: i32 }

impl Scale {
    /// `size` pixels an em (26.6), of a font with `units` an em.
    pub fn new(size: i32, units: u16) -> Self { let n = ((size as i64) << 16) / (units.max(1) as i64); Self { x: n as i32, y: n as i32, left: 0, top: 0 } }
    /// The same with the small letters' height made whole pixels, so that their tops are as sharp as their feet; `height`
    /// in units.
    pub fn fitted(self, height: i32) -> Self {
        let own = self.up(height);
        if own <= 0 { return self; }
        Self { y: (self.y as i64 * ((own + 32) / 64 * 64).max(64) as i64 / own as i64) as i32, ..self }
    }
    /// Units of a font as 1/64 of a pixel.
    pub fn across(&self, units: i32) -> i32 { ((units as i64 * self.x as i64 + (1 << 15)) >> 16) as i32 }
    pub fn up(&self, units: i32) -> i32 { ((units as i64 * self.y as i64 + (1 << 15)) >> 16) as i32 }
    // A point of an outline (1/64 of a unit) in parts of a pixel.
    fn place(&self, x: i32, y: i32) -> (i32, i32) {
        let to = |n: i32, scale: i32| (n as i64 * scale as i64 + (1 << 19)) >> 20;
        let held = |n: i64| n.clamp(-(1 << 24), 1 << 24) as i32;
        (held(to(x, self.x) + 4 * self.left as i64), held(4 * self.top as i64 - to(y, self.y)))
    }
}

/// A filled shape: how much of each pixel is covered, and where its first pixel lies.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Mask { pub left: i32, pub top: i32, pub width: usize, pub height: usize, pub cover: Vec<u8> }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule { /** Inside is where the turns around a point do not cancel out. */ NonZero, /** Inside is where they are an odd number. */ EvenOdd }

/// Collects an outline as straight edges, and fills it.
pub struct Raster { scale: Scale, first: (i32, i32), at: (i32, i32), edges: Vec<[i32; 4]>, box_: [i32; 4] }

impl Raster {
    pub fn new(scale: Scale) -> Self { Self { scale, first: (0, 0), at: (0, 0), edges: Vec::new(), box_: [i32::MAX, i32::MAX, i32::MIN, i32::MIN] } }
    /// Begins another outline and keeps the memory.
    pub fn again(&mut self, scale: Scale) { self.edges.clear(); *self = Self { edges: core::mem::take(&mut self.edges), ..Self::new(scale) }; }

    fn edge(&mut self, x: i32, y: i32) {
        let b = &mut self.box_;
        for (x, y) in [self.at, (x, y)] { *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]; }
        // A level edge covers nothing.
        if y != self.at.1 { self.edges.push([self.at.0, self.at.1, x, y]); }
        self.at = (x, y);
    }

    /// The shape, at most `width` × `height` pixels large; `None`: it would be larger. Nothing drawn is an empty mask.
    pub fn fill(&self, width: usize, height: usize, rule: Rule) -> Option<Mask> {
        let [left, top, right, bottom] = self.bounds();
        let (across, down) = ((right - left) as usize, (bottom - top) as usize);
        if across > width || down > height { return None; }
        let mut cover = alloc::vec![0; across.checked_mul(down)?];
        self.sweep([left, top, right, bottom], rule, &mut Sweep::default(), &mut |line, from, part| cover[(line - top) as usize * across + (from - left) as usize..][..part.len()].copy_from_slice(part));
        Some(Mask { left, top, width: across, height: down, cover })
    }

    /// The pixels it touches: left, top, right, bottom; all zeros for nothing.
    pub fn bounds(&self) -> [i32; 4] {
        if self.edges.is_empty() { return [0; 4]; }
        [self.box_[0].div_euclid(ONE), self.box_[1].div_euclid(ONE), (self.box_[2] - 1).div_euclid(ONE).max(self.box_[0].div_euclid(ONE)) + 1, (self.box_[3] - 1).div_euclid(ONE) + 1]
    }

    /// Fills what of the shape lies in `window` (left, top, right, bottom): `row` gets each line it is on, the first pixel
    /// there and how much is covered of it and of those after it.
    pub fn sweep(&self, window: [i32; 4], rule: Rule, memory: &mut Sweep, row: &mut dyn FnMut(i32, i32, &[u8])) {
        let own = self.bounds();
        let (left, top, right, bottom) = (own[0].max(window[0]), own[1].max(window[1]), own[2].min(window[2]), own[3].min(window[3]));
        if self.edges.is_empty() || left >= right || top >= bottom { return; }
        let (across, down) = ((right - left) as usize, (bottom - top) as usize);
        // Two more in each row: an edge may stand on the shape's right side, and counts for the pixel after its own too.
        let wide = across + 2;
        // What is there is all zeros: each row is cleared once it is told.
        if memory.sums.len() < wide * down { memory.sums.resize(wide * down, 0); }
        memory.touched.clear();
        memory.touched.resize(down, (u32::MAX, 0));
        for &[x0, y0, x1, y1] in &self.edges {
            let (x0, y0, x1, y1) = (x0 - left * ONE, y0 - top * ONE, x1 - left * ONE, y1 - top * ONE);
            within([x0, y0, x1, y1], across as i32 * ONE, down as i32 * ONE, &mut |edge| walk(edge, &mut memory.sums, wide, &mut memory.touched));
        }
        for (line, &(first, last)) in memory.touched.iter().enumerate() {
            if first > last { continue; }
            let sums = &mut memory.sums[line * wide..][..wide];
            let (first, last) = (first as usize, last as usize);
            let mut sum = 0i32;
            let part = |sum: i32| {
                let part = (sum.wrapping_abs() as u32) >> 9; // 256: the whole pixel
                match rule {
                    Rule::NonZero => part.min(255) as u8,
                    Rule::EvenOdd => { let part = part % 512; (if part > 256 { 512 - part } else { part }).min(255) as u8 }
                }
            };
            memory.cover.clear();
            memory.cover.extend(sums[first..(last + 1).min(across)].iter().map(|&n| { sum = sum.wrapping_add(n); part(sum) }));
            // An edge right of the window is not counted: the shape goes on to the window's side.
            if last + 1 < across && part(sum) != 0 { memory.cover.resize(across - first, part(sum)); }
            sums[first..=last].fill(0);
            if first < across { row(top + line as i32, left + first as i32, &memory.cover); }
        }
    }
}

/// Memory for filling shapes one after another.
#[derive(Default)]
pub struct Sweep { sums: Vec<i32>, touched: Vec<(u32, u32)>, cover: Vec<u8> }

// The parts of an edge within so many rows and columns. Left of them it counts as on their left side; right of them it is
// left out.
fn within([mut x0, mut y0, mut x1, mut y1]: [i32; 4], across: i32, down: i32, part: &mut dyn FnMut([i32; 4])) {
    let turned = y0 > y1;
    if turned { core::mem::swap(&mut x0, &mut x1); core::mem::swap(&mut y0, &mut y1); }
    let (dx, dy) = ((x1 - x0) as i64, (y1 - y0) as i64);
    let (from, to) = (y0.max(0), y1.min(down));
    if from >= to { return; }
    let x_at = |y: i32| if y == y0 { x0 } else if y == y1 { x1 } else { x0 + (dx * (y - y0) as i64 / dy) as i32 };
    let mut give = |x0: i32, y0: i32, x1: i32, y1: i32| if y0 < y1 { part(if turned { [x1, y1, x0, y0] } else { [x0, y0, x1, y1] }) };
    let (a, b) = (x_at(from), x_at(to));
    if a.min(b) >= 0 && a.max(b) <= across { return give(a, from, b, to); }
    // Where it goes over the two sides, from its top on.
    let y_at = |x: i32| (y0 + ((x - x0) as i64 * dy / dx) as i32).clamp(from, to);
    let mut cuts = [from, to, to, to];
    let mut count = 1;
    for side in if a < b { [0, across] } else { [across, 0] } { if a.min(b) < side && side < a.max(b) { cuts[count] = y_at(side).max(cuts[count - 1]); count += 1; } }
    cuts[count] = to;
    for two in cuts[..=count].windows(2) {
        let (from, to) = (two[0], two[1]);
        let (a, b) = (x_at(from), x_at(to));
        let middle = (a as i64 + b as i64) / 2;
        if middle <= 0 { give(0, from, 0, to); } else if middle < across as i64 { give(a.clamp(0, across), from, b.clamp(0, across), to); }
    }
}

impl Pen for Raster {
    fn move_to(&mut self, x: i32, y: i32) { self.close(); self.first = self.scale.place(x, y); self.at = self.first; }
    fn line_to(&mut self, x: i32, y: i32) { let (x, y) = self.scale.place(x, y); self.edge(x, y); }
    fn quad_to(&mut self, x1: i32, y1: i32, x: i32, y: i32) {
        let ((x0, y0), (x1, y1), (x, y)) = (self.at, self.scale.place(x1, y1), self.scale.place(x, y));
        // How far the curve bends from a straight line: a quarter of this.
        let bend = (x0 - 2 * x1 + x).abs().max((y0 - 2 * y1 + y).abs());
        let n = pieces(bend) as i64;
        for i in 1..n {
            let (a, b, c) = ((n - i) * (n - i), 2 * i * (n - i), i * i);
            let at = |p0: i32, p1: i32, p2: i32| ((a * p0 as i64 + b * p1 as i64 + c * p2 as i64 + n * n / 2).div_euclid(n * n)) as i32;
            self.edge(at(x0, x1, x), at(y0, y1, y));
        }
        self.edge(x, y);
    }
    fn curve_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, x: i32, y: i32) {
        let ((x0, y0), (x1, y1), (x2, y2), (x, y)) = (self.at, self.scale.place(x1, y1), self.scale.place(x2, y2), self.scale.place(x, y));
        let bend = [x0 - 2 * x1 + x2, y0 - 2 * y1 + y2, x1 - 2 * x2 + x, y1 - 2 * y2 + y].iter().map(|n| n.abs()).max().unwrap_or(0);
        let n = pieces(3 * bend) as i64;
        for i in 1..n {
            let j = n - i;
            let (a, b, c, d) = (j * j * j, 3 * j * j * i, 3 * j * i * i, i * i * i);
            let at = |p0: i32, p1: i32, p2: i32, p3: i32| ((a * p0 as i64 + b * p1 as i64 + c * p2 as i64 + d * p3 as i64 + n * n * n / 2).div_euclid(n * n * n)) as i32;
            self.edge(at(x0, x1, x2, x), at(y0, y1, y2, y));
        }
        self.edge(x, y);
    }
    fn close(&mut self) { let (x, y) = self.first; if self.at != self.first { self.edge(x, y); } }
}

// How many pieces a curve is made of, each at most about 1/32 of a pixel from it.
fn pieces(bend: i32) -> i32 { (((bend as u32).div_ceil(32)).isqrt() as i32 + 1).min(MOST_PIECES) }

/// Adds what lies right of an edge to the sums of the pixels it goes through: in each row the way it goes down, in the
/// pixels it crosses only the part of them on its right.
fn walk([mut x0, mut y0, mut x1, mut y1]: [i32; 4], sums: &mut [i32], row: usize, touched: &mut [(u32, u32)]) {
    let way = if y0 < y1 { 1 } else { core::mem::swap(&mut x0, &mut x1); core::mem::swap(&mut y0, &mut y1); -1 };
    let (dx, dy) = ((x1 - x0) as i64, (y1 - y0) as i64);
    let mut from = x0;
    for line in y0 / ONE..=(y1 - 1) / ONE {
        let (top, bottom) = (y0.max(line * ONE), y1.min((line + 1) * ONE));
        // Where the edge leaves this row.
        let to = if bottom == y1 { x1 } else { x0 + (dx * (bottom - y0) as i64 / dy) as i32 };
        let sums = &mut sums[line as usize * row..][..row];
        let (left, right, down) = (from.min(to), from.max(to), bottom - top);
        let (first, last) = (left / ONE, right / ONE);
        let seen = &mut touched[line as usize];
        *seen = (seen.0.min(first as u32), seen.1.max(last as u32 + 1));
        if first == last {
            // Twice the part of the pixel left of the edge.
            let twice = left + right - 2 * first * ONE;
            sums[first as usize] += way * down * (2 * ONE - twice);
            sums[first as usize + 1] += way * down * twice;
        } else {
            let (width, mut done) = ((right - left) as i64, 0i32);
            for pixel in first..=last {
                let (a, b) = (left.max(pixel * ONE), right.min((pixel + 1) * ONE));
                // How far down the edge has come at the pixel's end.
                let here = if b == right { down } else { (down as i64 * (b - left) as i64 / width) as i32 } - done;
                done += here;
                let twice = a + b - 2 * pixel * ONE;
                sums[pixel as usize] += way * here * (2 * ONE - twice);
                sums[pixel as usize + 1] += way * here * twice;
            }
        }
        from = to;
    }
}
