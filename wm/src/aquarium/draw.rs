//! The aquarium's grid of glyphs and how a point of the reef lands in it (000-APP-0171): the camera's projection onto
//! cells of the 8 × 16 font, the water's colour, fog, the glyph ramps, the fish's outline and the light shafts.
use super::math::{self, clamp01, div, exp_neg, mix, mul, q, rgb, shade, sin, spin, F, ONE, V3};
use alloc::vec::Vec;

/// One cell: an ASCII glyph (a space for open water), its colour and the water's colour behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cell { pub ch: u8, pub fg: u32, pub bg: u32 }

/// What drew a cell last: the outline pass looks for fish, the motes for open water.
pub const WATER: u8 = 0;
pub const FISH: u8 = 1;
pub const FIN: u8 = 2;
pub const REEF: u8 = 3;
pub const SAND: u8 = 4;
pub const MOTE: u8 = 5;

/// The largest grid: a 4K screen at 100% in 8 × 16 cells is 480 × 135.
pub const MAX_COLS: usize = 512;
pub const MAX_ROWS: usize = 256;

/// The scene as cells, with each cell's depth (units from the camera) and owner.
pub struct Grid { pub cols: usize, pub rows: usize, pub cells: Vec<Cell>, pub depth: Vec<F>, pub owner: Vec<u8> }

impl Grid {
    /// A grid of `cols` × `rows` (at most `MAX_COLS` × `MAX_ROWS`), or None when its memory is refused.
    pub fn new(cols: usize, rows: usize) -> Option<Self> {
        let (cols, rows) = (cols.clamp(1, MAX_COLS), rows.clamp(1, MAX_ROWS));
        let n = cols * rows;
        let (mut cells, mut depth, mut owner) = (Vec::new(), Vec::new(), Vec::new());
        cells.try_reserve_exact(n).ok()?;
        depth.try_reserve_exact(n).ok()?;
        owner.try_reserve_exact(n).ok()?;
        cells.resize(n, Cell::default());
        depth.resize(n, F::MAX);
        owner.resize(n, WATER);
        Some(Self { cols, rows, cells, depth, owner })
    }

    /// The bytes the grid holds.
    pub fn bytes(&self) -> usize { self.cells.capacity() * core::mem::size_of::<Cell>() + self.depth.capacity() * 4 + self.owner.capacity() }

    /// Open water everywhere: each row's colour, the sand's below the horizon `horizon` (a row, Q16).
    pub fn clear(&mut self, view: &View) {
        for row in 0..self.rows {
            let bg = view.background(row as i32);
            for col in 0..self.cols {
                let i = row * self.cols + col;
                (self.cells[i], self.depth[i], self.owner[i]) = (Cell { ch: b' ', fg: bg, bg }, F::MAX, WATER);
            }
        }
    }

    /// The cell (col, row) takes `ch` in `fg` when it is on the grid and nothing nearer than `z` is there.
    #[inline]
    pub fn put(&mut self, col: i64, row: i64, z: F, ch: u8, fg: u32, owner: u8) -> bool {
        if col < 0 || row < 0 || col >= self.cols as i64 || row >= self.rows as i64 { return false; }
        let i = row as usize * self.cols + col as usize;
        if z >= self.depth[i] { return false; }
        (self.cells[i].ch, self.cells[i].fg, self.depth[i], self.owner[i]) = (ch, fg, z, owner);
        true
    }

    pub fn cell(&self, col: usize, row: usize) -> Option<&Cell> { (col < self.cols && row < self.rows).then(|| &self.cells[row * self.cols + col]) }

    /// Every colour times `k` (Q16): the brightness setting, or the dimmed corner under the clock.
    pub fn dim(&mut self, cols: core::ops::Range<usize>, rows: core::ops::Range<usize>, k: F) {
        for row in rows.start..rows.end.min(self.rows) {
            for col in cols.start..cols.end.min(self.cols) {
                let c = &mut self.cells[row * self.cols + col];
                (c.fg, c.bg) = (shade(c.fg, k), shade(c.bg, k));
            }
        }
    }
}

/// Where nothing is drawn any more, and where the fog begins and is whole (units from the camera).
pub const NEAR: F = q!(0.25);
pub const FOG_NEAR: F = q!(9.0);
pub const FOG_FAR: F = q!(28.0);

/// Shallow water at the top of the screen, deep at the bottom; the sand at the far range.
const SHALLOW: u32 = rgb(16, 44, 70);
const DEEP: u32 = rgb(3, 10, 22);
const SAND_FAR: u32 = rgb(10, 18, 26);
const SAND_NEAR: u32 = rgb(46, 40, 30);

/// A point projected: its column and row (Q16, fractional), its depth and the columns a unit covers there (Q16).
#[derive(Clone, Copy, Debug)]
pub struct P2 { pub x: i64, pub y: i64, pub z: F, pub s: F }

impl P2 {
    pub fn col(&self) -> i64 { self.x >> 16 }
    pub fn row(&self) -> i64 { self.y >> 16 }
}

/// The camera: at `cam`, looking along +z; a cell is twice as tall as it is wide (the 8 × 16 font), so a unit covers
/// half as many rows as columns.
#[derive(Clone, Copy, Debug)]
pub struct View { pub cam: V3, pub focal: F, pub cx: F, pub cy: F, pub cols: usize, pub rows: usize, pub floor: F }

impl View {
    /// For a grid of `cols` × `rows`, a sea floor at height `floor`: 0.75 × cols columns a unit at depth 1, the horizon
    /// three eighths of the way down.
    pub fn new(cam: V3, cols: usize, rows: usize, floor: F) -> Self {
        // the horizon above the middle: a lens shifted down, so the camera looks down on the reef without tilting
        Self { cam, focal: (cols as F * ONE) * 3 / 4, cx: cols as F * ONE / 2, cy: rows as F * ONE * 3 / 8, cols, rows, floor }
    }

    pub fn project(&self, p: V3) -> Option<P2> {
        let dz = p.z - self.cam.z;
        if dz < NEAR { return None; }
        let s = div(self.focal, dz);
        let x = self.cx as i64 + ((s as i64 * (p.x - self.cam.x) as i64) >> 16);
        let y = self.cy as i64 - ((s as i64 * (p.y - self.cam.y) as i64) >> 17);
        Some(P2 { x, y, z: dz, s })
    }

    /// The ray from the camera through the middle of cell (col, row), as a direction whose z is one.
    pub fn ray(&self, col: i64, row: i64) -> V3 {
        let (x, y) = ((col << 16) + (ONE as i64 / 2) - self.cx as i64, (row << 16) + (ONE as i64 / 2) - self.cy as i64);
        V3::new(((x << 16) / self.focal as i64) as F, (-(y << 17) / self.focal as i64) as F, ONE)
    }

    /// How far into the fog depth `z` is: 0 clear, ONE gone.
    pub fn fog(z: F) -> F { clamp01(div(z - FOG_NEAR, FOG_FAR - FOG_NEAR)) }

    /// The water's colour on `row`, the sand's below the horizon.
    pub fn background(&self, row: i32) -> u32 {
        let rows = self.rows.max(1) as F;
        let water = mix(SHALLOW, DEEP, row * ONE / rows);
        let below = (row as i64) * ONE as i64 + ONE as i64 / 2 - self.cy as i64;
        let height = self.cam.y - self.floor;
        if below <= 0 || height <= 0 { return water; }
        // The floor's depth on this row: height × focal / (2 × rows below the middle).
        let z = ((height as i64 * self.focal as i64) / (2 * below)).min(F::MAX as i64) as F;
        mix(mix(SAND_NEAR, SAND_FAR, clamp01(div(z, q!(12.0)))), water, Self::fog(z))
    }

    /// `colour` at depth `z` on `row`, faded into the water there.
    pub fn fade(&self, colour: u32, z: F, row: i64) -> u32 {
        let f = Self::fog(z);
        if f == 0 { return colour; }
        mix(colour, self.background(row.clamp(0, self.rows as i64 - 1) as i32), f)
    }
}

/// The heaviest letters first (ASCII Lab's ramp): a bright point takes a heavy glyph.
const RAMP: &[u8] = b"$QB%8&0#@oauenjzt[]{}<>rcvx+=1il!;:,";
/// Stone is quiet: dots, lighter on top.
pub const ROCK: &[u8] = b" . .:.:;:=+";
/// The inside of an anemone's arm, dim to bright.
pub const FILL: &[u8] = b".::;;ioo08";

/// The glyph of a lit surface, `lum` 0 (dark) to ONE (bright).
pub fn ramp(lum: F) -> u8 {
    let d = ONE - clamp01(lum);
    let curve = (d * 7 + mul(d, d) * 3) / 10; // about d^1.3
    RAMP[(curve as usize * (RAMP.len() - 1)) >> 16]
}

/// A glyph of `set` for `level` 0..ONE.
pub fn pick(set: &[u8], level: F) -> u8 { set[((clamp01(level) as usize * set.len()) >> 16).min(set.len() - 1)] }

/// Which of | - / \ lies closest to a direction on the screen of `dx` columns and `dy` rows (down), judged in pixels.
pub fn line(dx: i64, dy: i64) -> u8 {
    let (px, py) = (dx.abs(), 2 * dy.abs());
    if py > 2 * px { b'|' } else if px > 2 * py { b'-' } else if (dx < 0) != (dy < 0) { b'/' } else { b'\\' }
}

/// Where a fish's flank meets the water, its edge in its own colour, a little broken (ASCII Lab's outline pass).
pub fn outline(grid: &mut Grid, tick: u64) {
    let (cols, rows) = (grid.cols, grid.rows);
    let fish = |g: &Grid, c: i64, r: i64| c >= 0 && r >= 0 && c < cols as i64 && r < rows as i64 && g.owner[r as usize * cols + c as usize] == FISH;
    let fin = |g: &Grid, c: i64, r: i64| c >= 0 && r >= 0 && c < cols as i64 && r < rows as i64 && g.owner[r as usize * cols + c as usize] == FIN;
    let mut edges: Vec<(usize, u8)> = Vec::new();
    for r in 0..rows as i64 {
        for c in 0..cols as i64 {
            if !fish(grid, c, r) { continue; }
            let (up, down, left, right) = (!fish(grid, c, r - 1), !fish(grid, c, r + 1), !fish(grid, c - 1, r), !fish(grid, c + 1, r));
            if !(up || down || left || right) { continue; }
            if fin(grid, c, r - 1) || fin(grid, c, r + 1) || fin(grid, c - 1, r) || fin(grid, c + 1, r) { continue; }
            if math::hash(tick / 7, (r as u64) << 20 | c as u64) & 0xFF < 31 { continue; } // a soft, broken line
            let ch = match (up, down, left, right) {
                (true, _, true, _) => b'/',
                (_, true, true, _) => b'\\',
                (true, _, _, true) => b'\\',
                (_, true, _, true) => b'/',
                (_, true, _, _) => b'_',
                (_, _, true, _) | (_, _, _, true) => b'(',
                _ => b'-',
            };
            let ch = if ch == b'(' && right && !left { b')' } else { ch };
            edges.push((r as usize * cols + c as usize, ch));
        }
    }
    for (i, ch) in edges {
        let c = &mut grid.cells[i];
        c.ch = ch;
        c.fg = math::add(shade(c.fg, q!(0.78)), rgb(25, 25, 25));
    }
}

/// Slanted beams of sunlight standing in the water and swaying, a little parallax as they are far: whatever is in
/// one is brighter, and open water in a bright one shows its dust. `x` is the camera's, `t` seconds.
pub fn shafts(grid: &mut Grid, view: &View, t: F) {
    let (cols, rows) = (grid.cols as i64, grid.rows as i64);
    const SPACING: F = q!(2.4);
    let at = view.focal / 12; // columns a unit covers at the beams' depth (12 units)
    let first = (view.cam.x - q!(14.0)).div_euclid(SPACING) as i64;
    let wide_base = (cols << 16) / 40;
    for k in first..first + 13 {
        let x0 = k as F * SPACING + mul(q!(0.22), sin(spin(q!(0.136), t) + mul(q!(0.27), k as F * ONE)));
        let foot = view.cx as i64 + ((at as i64 * (x0 - view.cam.x) as i64) >> 16);
        let wide = wide_base + ((wide_base * sin(spin(q!(0.182), t) + (k as F).wrapping_mul(q!(0.366))) as i64) >> 18);
        let power = q!(0.65) + mul(q!(0.35), sin(spin(q!(0.364), t) + (k as F).wrapping_mul(q!(0.175))));
        if wide <= 0 { continue; }
        for r in 0..rows {
            let depth = clamp01(q!(1.15) - div(mul(q!(0.55), (r as F) << 16), (rows as F) << 16)).max(q!(0.3));
            let lean = foot - (r * ONE as i64 - view.cy as i64) * 6 / 10;
            let (c0, c1) = (((lean - 3 * wide) >> 16).max(0), ((lean + 3 * wide) >> 16).min(cols - 1));
            for c in c0..=c1 {
                let d = (((c << 16) + (ONE as i64 / 2) - lean) << 16) / wide;
                let lit = mul(mul(power, exp_neg(((d * d) >> 16).min(8 << 16) as F)), depth);
                if lit < q!(0.02) { continue; }
                let i = (r * cols + c) as usize;
                let gain = ONE + mul(q!(0.42), lit);
                let cell = &mut grid.cells[i];
                (cell.fg, cell.bg) = (shade(cell.fg, gain), shade(cell.bg, ONE + mul(q!(0.3), lit)));
                // dust in a bright beam, sparse and still in it
                if grid.owner[i] == WATER && lit > q!(0.45) && (r * 2 + c - k as i64 * 3).rem_euclid(9) == 0 && (r * 7 + c) % 3 == 0 {
                    (cell.ch, cell.fg) = (b'/', shade(rgb(46, 84, 108), ONE + lit));
                }
            }
        }
    }
}
