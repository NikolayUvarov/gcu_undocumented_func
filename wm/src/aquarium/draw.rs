//! The aquarium's grid of glyphs and how a point of the reef lands in it (000-APP-0171): the camera's projection onto
//! cells of the 8 × 16 font, the water's colour, fog, the glyph ramps, the fish's outline and the light shafts.
use super::math::{self, clamp01, cos, div, exp_neg, hash, mix, mul, q, rgb, shade, sin, spin, F, ONE, V3};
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
/// The reef's food (000-APP-0173).
pub const FOOD: u8 = 6;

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

    /// Whether `put` at (col, row) and `z` would draw: the cell is on the grid and nothing as near is there.
    #[inline]
    pub fn takes(&self, col: i64, row: i64, z: F) -> bool {
        col >= 0 && row >= 0 && col < self.cols as i64 && row < self.rows as i64 && z < self.depth[row as usize * self.cols + col as usize]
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

/// The reef's near plane and where the fog begins and is whole (units from the camera).
pub const NEAR: F = q!(0.015);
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

/// The camera: at `cam`, its axes in the reef `right`, `up` and `fwd` (length one); `level` when they are x, y and z,
/// the view along +z of `aquarium` and `travel`. A cell is twice as tall as it is wide (the 8 × 16 font), so a unit
/// covers half as many rows as columns. `bg` is each row's water, worked out once a view.
/// `top` and `span`: the rows the water's shading runs down, from shallow to deep; `left` the screen's first column in a
/// wider frame (100005-APP-0214).
#[derive(Clone, Debug)]
pub struct View { pub eye: F, pub wide: F, pub cam: V3, pub right: V3, pub up: V3, pub fwd: V3, pub level: bool, pub focal: F, pub cx: F, pub cy: F, pub cols: usize, pub rows: usize, pub floor: F, tint: Tint, bg: [u32; MAX_ROWS],
                  top: F, span: usize, left: F }

/// Where a view's lens stands on a grid of `cols` × `rows` (100005-APP-0214): the columns a unit covers at depth one, the
/// lens's middle (Q16 column and row), and the water's shading from shallow at row `top` (Q16) over `span` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame { pub cols: usize, pub rows: usize, pub focal: F, pub cx: F, pub cy: F, pub top: F, pub span: usize, pub at: (usize, usize) }

impl Frame {
    /// A screen's own: 0.75 × cols columns a unit at depth 1, the horizon of a level view three eighths of the way down.
    pub fn of(cols: usize, rows: usize) -> Self {
        Frame { cols, rows, focal: (cols as F * ONE) * 3 / 4, cx: cols as F * ONE / 2, cy: rows as F * ONE * 3 / 8, top: 0, span: rows, at: (0, 0) }
    }
}

/// The frame around a screen of `cols` × `rows` cells that holds it turned by `angle` (turns, clockwise as a wheel) about
/// its lens's middle (100005-APP-0214): the screen's lens and shading, a cell more than the turned corners need on each
/// side (as many on the left as on the right), at most `MAX_COLS` × `MAX_ROWS`. A cell is twice as tall as it is wide.
pub fn turned_frame(cols: usize, rows: usize, angle: F) -> Frame {
    let screen = Frame::of(cols, rows);
    let (c, s) = (cos(angle) as i64, sin(angle) as i64);
    // the corners from the lens's middle, in widths of a cell (Q16), turned
    let (left, up) = (-(screen.cx as i64), -2 * screen.cy as i64);
    let (right, down) = (((cols as i64) << 16) + left, ((rows as i64) << 17) + up);
    let mut wide = (0i64, 0i64, 0i64); // the farthest across, up and down
    for (dx, dy) in [(left, up), (right, up), (left, down), (right, down)] {
        let (x, y) = ((dx * c - dy * s) >> 16, (dx * s + dy * c) >> 16);
        wide = (wide.0.max(x.abs()), wide.1.max(-y), wide.2.max(y));
    }
    around(screen, wide)
}

/// The frame every turn of a screen of `cols` × `rows` fits in (100005-APP-0214): its farthest corner's reach every way.
pub fn widest_frame(cols: usize, rows: usize) -> Frame {
    let screen = Frame::of(cols, rows);
    let (across, up, down) = (screen.cx as i64, 2 * screen.cy as i64, 2 * (((rows as i64) << 16) - screen.cy as i64));
    let reach = math::sqrt64(across * across + up.max(down) * up.max(down)) as i64 + ONE as i64;
    around(screen, (reach, reach, reach))
}

// The screen's frame with cells added round it for a turned picture that reaches `wide` (widths of a cell, Q16) across
// either way, up and down from the lens's middle.
fn around(screen: Frame, wide: (i64, i64, i64)) -> Frame {
    let (cols, rows) = (screen.cols, screen.rows);
    let beyond = |need: i64, have: i64| (((need - have).max(0) + 0xFFFF) >> 16) as usize + 1;
    let side = beyond(wide.0, screen.cx as i64).min(MAX_COLS.saturating_sub(cols) / 2);
    let above = beyond(wide.1 / 2, screen.cy as i64).min(MAX_ROWS.saturating_sub(rows));
    let below = beyond(wide.2 / 2, ((rows as i64) << 16) - screen.cy as i64).min(MAX_ROWS.saturating_sub(rows + above));
    Frame { cols: cols + 2 * side, rows: rows + above + below, focal: screen.focal, cx: screen.cx + (side as F) * ONE, cy: screen.cy + (above as F) * ONE,
            top: (above as F) * ONE, span: rows, at: (side, above) }
}

/// The screen's grid taken from `wide`, drawn in `frame` around it, turned by `angle` (100005-APP-0214): each cell the one
/// its middle falls on there, turned about the lens's middle; nearest the edge where the frame holds no more.
pub fn sample(screen: &mut Grid, wide: &Grid, frame: &Frame, angle: F) {
    let own = Frame::of(screen.cols, screen.rows);
    let (c, s) = (cos(angle) as i64, sin(angle) as i64);
    let (last_col, last_row) = (wide.cols as i64 - 1, wide.rows as i64 - 1);
    for row in 0..screen.rows {
        let dy = 2 * (((row as i64) << 16) + ONE as i64 / 2 - own.cy as i64);
        for col in 0..screen.cols {
            let dx = ((col as i64) << 16) + ONE as i64 / 2 - own.cx as i64;
            let (x, y) = ((dx * c - dy * s) >> 16, (dx * s + dy * c) >> 16);
            let (wc, wr) = (((frame.cx as i64 + x) >> 16).clamp(0, last_col), ((frame.cy as i64 + y / 2) >> 16).clamp(0, last_row));
            let (i, j) = (row * screen.cols + col, wr as usize * wide.cols + wc as usize);
            (screen.cells[i], screen.depth[i], screen.owner[i]) = (wide.cells[j], wide.depth[j], wide.owner[j]);
        }
    }
}

/// Which of the background's colours are painted (000-APP-0175): the water's, black when not; the sand's, the water's
/// colour there when not; and the light's palette (000-APP-0181).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint { pub water: bool, pub sand: bool, pub palette: Palette }

impl Default for Tint { fn default() -> Self { Self { water: true, sand: true, palette: Palette::Bright } } }

/// How the beams light what is behind them (000-APP-0181): `Bright`, the deeper water between them, as before
/// 000-APP-0176, and on black water the light the water's colour would have shown; `Soft`, 000-APP-0176's brighter
/// light and sunlight on all the water. Neither changes the scene, only its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Palette { #[default] Bright, Soft }

impl Palette {
    pub const ALL: [Palette; 2] = [Palette::Bright, Palette::Soft];
    pub fn name(self) -> &'static str { match self { Palette::Bright => "bright", Palette::Soft => "soft" } }
    pub fn parse(name: &str) -> Option<Self> { Self::ALL.into_iter().find(|p| p.name() == name) }
    // How much a beam brightens the glyphs and the water behind it, and whether it adds sunlight to all the water.
    fn light(self) -> ((F, F), bool) { match self { Palette::Bright => ((q!(0.42), q!(0.30)), false), Palette::Soft => ((q!(0.57), q!(0.38)), true) } }
    // How much a beam's pool brightens the sand, and the sunlight it adds there: two thirds of 000-APP-0179's (000-APP-0189).
    fn pool(self) -> (F, u32) { match self { Palette::Bright => (q!(0.33), rgb(13, 15, 11)), Palette::Soft => (q!(0.47), rgb(20, 23, 19)) } }
}

impl View {
    /// The view along +z, for a grid of `cols` × `rows` and a sea floor at height `floor`.
    pub fn new(cam: V3, cols: usize, rows: usize, floor: F) -> Self { Self::turned(cam, ONE / 4, 0, cols, rows, floor) }

    /// Looking along `yaw` (turns about y, as a fish's: 0 is +x, ¼ is +z) and up by `pitch` (turns): 0.75 × cols columns
    /// a unit at depth 1, the horizon of a level view three eighths of the way down.
    pub fn turned(cam: V3, yaw: F, pitch: F, cols: usize, rows: usize, floor: F) -> Self { Self::framed(cam, yaw, pitch, Frame::of(cols, rows), floor) }

    /// The same on the grid `frame` says, its lens where the frame puts it (100005-APP-0214).
    pub fn framed(cam: V3, yaw: F, pitch: F, frame: Frame, floor: F) -> Self {
        // the horizon above the middle: a lens shifted down, so the camera looks down on the reef without tilting
        let level = (yaw & 0xFFFF) == ONE / 4 && pitch == 0;
        let (cy, sy, cp, sp) = (cos(yaw), sin(yaw), cos(pitch), sin(pitch));
        let (right, up, fwd) = if level { (V3::new(ONE, 0, 0), V3::new(0, ONE, 0), V3::new(0, 0, ONE)) }
                               else { (V3::new(sy, 0, -cy), V3::new(-mul(cy, sp), cp, -mul(sy, sp)), V3::new(mul(cy, cp), sp, mul(sy, cp))) };
        let Frame { cols, rows, focal, cx, cy: middle, top, span, at } = frame;
        let mut v = Self { eye: 0, wide: 0, cam, right, up, fwd, level, focal, cx, cy: middle, cols, rows, floor, tint: Tint::default(), bg: [0; MAX_ROWS],
                           top, span, left: at.0 as F * ONE };
        for row in 0..rows.min(MAX_ROWS) { v.bg[row] = v.water(row as i32); }
        v
    }

    pub fn through(mut self, lens: super::Lens, eye: F) -> Self {
        self.eye = eye;
        if lens == super::Lens::Fisheye && eye > 0 {
            self.wide = eye;
            // The screen's own rows and half its width, also in a frame wider than the screen (100005-APP-0214).
            let (rows, half) = (self.span as F * ONE, self.cx - self.left);
            let y = self.top + mul(rows, q!(0.46));
            self.cy = math::lerp(self.cy, y, eye);
            // Limit the corner angle throughout the blend, including portrait grids.
            let corner = V3::new(half, 2 * (self.top + rows - self.cy), 0).len();
            let radius = self.angular_radius(q!(89.0 / 360.0));
            self.focal = math::lerp(self.focal, div(half, q!(1.30899694)), eye).max(div(corner, radius));
            for row in 0..self.rows.min(MAX_ROWS) { self.bg[row] = self.water(row as i32); }
        }
        self
    }

    /// The view with the background's colours `tint` chooses.
    pub fn tinted(mut self, tint: Tint) -> Self {
        let same = (tint.water, tint.sand) == (self.tint.water, self.tint.sand);
        self.tint = tint;
        if !same { for row in 0..self.rows.min(MAX_ROWS) { self.bg[row] = self.water(row as i32); } }
        self
    }

    /// `p` in the camera's own coordinates: x right, y up, z ahead (its depth).
    #[inline]
    pub fn local(&self, p: V3) -> V3 {
        let d = p.sub(self.cam);
        if self.level { d } else { V3::new(d.dot(self.right), d.dot(self.up), d.dot(self.fwd)) }
    }

    /// How far ahead of the camera `p` is.
    pub fn depth(&self, p: V3) -> F { if self.level { p.z - self.cam.z } else { p.sub(self.cam).dot(self.fwd) } }

    pub fn project(&self, p: V3) -> Option<P2> { self.screen(self.local(p)) }

    /// A point in the camera's coordinates onto the grid; None nearer than `NEAR`.
    pub fn screen(&self, l: V3) -> Option<P2> {
        if l.z < NEAR { return None; }
        let s = if self.wide == 0 { div(self.focal, l.z) } else { self.scale_at(l) };
        let x = self.cx as i64 + ((s as i64 * l.x as i64) >> 16);
        let y = self.cy as i64 - ((s as i64 * l.y as i64) >> 17);
        Some(P2 { x, y, z: l.z, s })
    }

    // Clip fins, horns and feelers in camera space while either end remains in sight.
    pub fn segment(&self, head: V3, tip: V3) -> Option<(P2, P2)> {
        let (mut a, mut b) = (self.local(head), self.local(tip));
        if a.z < NEAR && b.z < NEAR { return None; }
        let cut = |p: V3, q: V3| {
            let d = q.sub(p);
            let mut c = p.add(d.scale(div(NEAR - p.z, d.z)));
            c.z = NEAR;
            c
        };
        if a.z < NEAR { a = cut(a, b); }
        if b.z < NEAR { b = cut(b, a); }
        Some((self.screen(a)?, self.screen(b)?))
    }

    /// The ray from the camera through the middle of cell (col, row), in the reef, its depth one along it.
    pub fn ray(&self, col: i64, row: i64) -> V3 {
        let (x, y) = ((col << 16) + (ONE as i64 / 2) - self.cx as i64, (row << 16) + (ONE as i64 / 2) - self.cy as i64);
        let l = V3::new(((x << 16) / self.focal as i64) as F, (-(y << 17) / self.focal as i64) as F, ONE);
        let l = if self.wide == 0 { l } else { self.inverse(l) };
        if self.level { l } else { self.right.scale(l.x).add(self.up.scale(l.y)).add(self.fwd) }
    }

    /// How far into the fog depth `z` is: 0 clear, ONE gone.
    pub fn fog(z: F) -> F { clamp01(div(z - FOG_NEAR, FOG_FAR - FOG_NEAR)) }

    /// The water's colour on `row`, the sand's below the horizon.
    pub fn background(&self, row: i32) -> u32 { self.bg[(row.max(0) as usize).min(self.rows.clamp(1, MAX_ROWS) - 1)] }

    // The water's colour on `row`: shallow above, deep below, and the floor's sand, fogged, where the row's ray meets it;
    // black for the water `tint` leaves out, the water's colour for the sand.
    fn water(&self, row: i32) -> u32 {
        let rows = self.span.max(1) as F;
        let below = (row as i64) * ONE as i64 + ONE as i64 / 2 - self.cy as i64;
        let height = self.cam.y - self.floor;
        let (tint, sea) = (self.tint, |t: F| if self.tint.water { mix(SHALLOW, DEEP, t) } else { 0 });
        if self.level {
            let water = sea((row * ONE - self.top) / rows);
            if below <= 0 || height <= 0 || !tint.sand { return water; }
            // The floor's depth on this row: height × focal / (2 × rows below the middle).
            let z = ((height as i64 * self.focal as i64) / (2 * below)).min(F::MAX as i64) as F;
            return mix(mix(SAND_NEAR, SAND_FAR, clamp01(div(z, q!(12.0)))), water, Self::fog(z));
        }
        // The middle column's ray: how steeply it rises in the reef, and the row a level view shows that rise on.
        let rise = (-(below << 17) / self.focal as i64) as F;
        let d = self.up.scale(rise).add(self.fwd);
        let flat = math::sqrt64(d.x as i64 * d.x as i64 + d.z as i64 * d.z as i64).max(1);
        let slope = div(d.y, flat);
        let at = self.cy as i64 - ((slope as i64 * self.focal as i64) >> 17) - ONE as i64 / 2; // Q16 rows
        let water = sea(((at - self.top as i64) / rows as i64).clamp(0, ONE as i64) as F);
        if d.y >= 0 || height <= 0 || !tint.sand { return water; }
        let z = div(height, -d.y);
        mix(mix(SAND_NEAR, SAND_FAR, clamp01(div(z, q!(12.0)))), water, Self::fog(z))
    }

    /// `colour` at depth `z` on `row`, faded into the water there.
    pub fn fade(&self, colour: u32, z: F, row: i64) -> u32 {
        let f = Self::fog(z);
        if f == 0 { return colour; }
        mix(colour, self.background(row.clamp(0, self.rows as i64 - 1) as i32), f)
    }
}

/// The way along `yaw` across the floor, length one: +z exactly for the view along it.
pub fn ahead(yaw: F) -> V3 { if (yaw & 0xFFFF) == ONE / 4 { V3::new(0, 0, ONE) } else { V3::new(cos(yaw), 0, sin(yaw)) } }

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

/// Where a fish's flank meets the water, its edge in its own colour, a little broken (ASCII Lab's outline pass); broken
/// by the cell's place on the screen, whose first cell is `at` on the grid (100005-APP-0214).
pub fn outline(grid: &mut Grid, tick: u64, at: (usize, usize)) {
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
            let (sr, sc) = ((r - at.1 as i64) as u64, (c - at.0 as i64) as u64 & 0xF_FFFF);
            if math::hash(tick / 7, sr << 20 | sc) & 0xFF < 31 { continue; } // a soft, broken line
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

/// Where the beams stand: one in about three cells of five of a lattice across the reef (units, x and the absolute z).
const BEAM_X: F = q!(3.0);
const BEAM_Z: i64 = q!(4.0) as i64;
/// A beam rises from the floor to the surface, leaning towards the sun (up, left and the camera's side of `aquarium`).
pub(super) const SURFACE: F = q!(8.0);
const LEAN: (F, F) = (q!(-0.30), q!(-0.12));
/// Nearer than this a beam is not drawn, and it fades in over the next units (so a beam the camera passes never fills the
/// screen or streaks across it); towards the fog's far end it fades out over the last units, gone where the fog is whole.
const BEAM_NEAR: F = q!(1.5);
const BEAM_FADE: F = q!(2.5);
const BEAM_FAR_FADE: F = q!(8.0);
/// The sunlight a beam adds to the water in `Palette::Soft`: so a beam shows on black water too (000-APP-0175).
const SUN: u32 = rgb(18, 34, 44);
/// A beam's pool on the sand (000-APP-0179): its radius in the beam's widths, a fifth wider than at first for a gentler
/// edge (000-APP-0189), and how far out it is drawn, in radii: as far as before.
const POOL_WIDE: F = q!(1.8);
const POOL_REACH: F = q!(2.5);
/// Dust: three places a unit up each beam, in half widths across it; one in this many of them shows.
const DUST_UP: i64 = 3;
const DUST_ONE_IN: u64 = 7;

/// Beams of sunlight standing in the reef (000-APP-0172, 0173's light in the world): each a slanted line from the floor
/// to the surface, projected through the view as the reef is, so it moves on the screen as the camera moves and turns.
/// Whatever is behind a beam is brighter, what is nearer than it is not; open water in a bright one shows its dust,
/// points fixed up and across the beam. The surface's waves move each beam on the scene's clock (000-APP-0176): its
/// source drifts more than its foot, so it leans this way and that, and it widens and brightens a little, each beam out
/// of step with the others and a wave passing across the lattice; the phases come from a beam's place in the lattice,
/// so moving the window's origin changes none. `seed` places them, `base` is the absolute z (Q16) of z = 0, `t` seconds;
/// `beams` of each hundred of them stand (`aquarium-beams`, 000-APP-0180), always the same ones.
pub fn shafts(grid: &mut Grid, view: &View, t: F, seed: u64, base: i64, beams: u8) {
    let reach = FOG_FAR + q!(4.0);
    let (cx, cz) = (view.cam.x, base + view.cam.z as i64);
    // black water in `Bright` shows the light the water's colour would have: that colour, row by row
    let sea = (view.tint.palette == Palette::Bright && !view.tint.water).then(|| view.clone().tinted(Tint { water: true, sand: false, ..view.tint }));
    let (i0, i1) = ((cx - reach).div_euclid(BEAM_X), (cx + reach).div_euclid(BEAM_X));
    let (j0, j1) = ((cz - reach as i64).div_euclid(BEAM_Z), (cz + reach as i64).div_euclid(BEAM_Z));
    let source = |i, j| {
        if !stands(seed, i, j, beams) { return [None; 3]; }
        let Some(b) = beam_at(seed, i, j, t, base, view.floor) else { return [None; 3] };
        if view.eye == 0 { return [Some(b), None, None]; }
        // First person tracks the ripple itself, removing the independent third-person sway.
        let mut anchor = beam_anchor(seed, i, j, base, view.floor);
        anchor.power = b.power;
        anchor.wide = b.wide;
        let mut rays = super::optics::refract(anchor, base, t, view.eye);
        if let Some(old) = &mut rays[0] { *old = Beam { power: old.power, ..b }; }
        rays
    };
    // the pools on the sand first, then the beams over them
    for j in j0..=j1 {
        for i in i0..=i1 {
            for b in source(i, j).into_iter().flatten() { pool(grid, view, b.foot, b.wide, b.power); }
        }
    }
    for j in j0..=j1 {
        for i in i0..=i1 {
            for b in source(i, j).into_iter().flatten() { beam(grid, view, sea.as_ref(), b.foot, b.top, b.wide, b.power, (i as i64).wrapping_mul(31) ^ j); }
        }
    }
}

/// The pool of light where a beam reaches the sand (000-APP-0179): a soft disc on the floor about its foot, as wide as
/// the beam's width makes it and as strong as its power, so it breathes with the beam. It is drawn cell by cell where
/// the cell's ray meets the floor, so it lies along the floor in every camera mode, within the box its square of the
/// floor projects to, and on each row only the columns that square spans at the row's depth. What is nearer than the
/// floor there keeps its colours; near the camera it fades in as the beam does, and into the fog faster than the sand.
pub fn pool(grid: &mut Grid, view: &View, foot: V3, wide: F, power: F) {
    let (gain, colour) = view.tint.palette.pool();
    let radius = mul(wide, POOL_WIDE);
    if power < q!(0.02) { return; }
    // exp(-r²) times the source power is already below the drawing threshold beyond this radius.
    let limit = if view.wide == 0 { POOL_REACH } else if power <= ONE / 4 { q!(1.62) }
                else if power <= ONE / 2 { q!(1.82) } else if power <= q!(1.65) { q!(2.12) } else { POOL_REACH };
    let reach = mul(radius, limit);
    let corners = [(-reach, -reach), (reach, -reach), (-reach, reach), (reach, reach)].map(|(x, z)| view.local(foot.add(V3::new(x, 0, z))));
    if corners.iter().all(|l| l.z < BEAM_NEAR) || corners.iter().all(|l| l.z > FOG_FAR) { return; }
    // the box: the corners ahead where they are, and every corner at the near depth when one is nearer
    let behind = corners.iter().any(|l| l.z < BEAM_NEAR);
    let range = |f: fn(&V3) -> F| corners.iter().fold((F::MAX, F::MIN), |(a, b), l| (a.min(f(l)), b.max(f(l))));
    let ((xmin, xmax), (zmin, zmax)) = (range(|l| l.x), range(|l| l.z));
    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    if view.wide > 0 {
        let (l, r, top, bottom) = view.bounds(&corners, BEAM_NEAR);
        (x0, x1, y0, y1) = (l << 16, r << 16, top << 16, bottom << 16);
    } else {
        for l in corners {
            for at in [(l.z >= BEAM_NEAR).then_some(l), behind.then_some(V3::new(l.x, l.y, BEAM_NEAR))].into_iter().flatten() {
                if let Some(p) = view.screen(at) { (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)); }
            }
        }
    }
    if x0 > x1 { return; }
    let (c0, c1) = ((x0 >> 16).max(0), (x1 >> 16).min(grid.cols as i64 - 1));
    let (r0, r1) = ((y0 >> 16).max(0), (y1 >> 16).min(grid.rows as i64 - 1));
    let (drop, wide2) = (view.floor - view.cam.y, mul(radius, radius).max(1));
    if c0 > c1 || r0 > r1 { return; }
    let depth = |y: F| if y < 0 { div(drop, y) } else { F::MAX };
    let sample = |z: F, far: F| {
        if !(BEAM_NEAR..FOG_FAR).contains(&z) || !(zmin..=zmax).contains(&z) { return None; }
        let share = clamp01(div(radius, far.saturating_sub(z).max(1)));
        let clear = ONE - View::fog(z);
        let fade = mul(mul(clamp01(div(z - BEAM_NEAR, BEAM_FADE)), mul(clear, clear)), share);
        (mul(power, fade) >= q!(0.02)).then_some((z, fade))
    };
    // One floor intersection per cell under the curved lens, one per row in perspective.
    let mut previous = [F::MAX; MAX_COLS];
    let last = if view.wide == 0 { c0 } else { c1 };
    for c in c0..=last { previous[c as usize] = depth(view.ray(c, r0 - 1).y); }
    for r in r0..=r1 {
        let (start, end, row) = if view.wide == 0 {
            let z = depth(view.ray(c0, r).y);
            let far = core::mem::replace(&mut previous[c0 as usize], z);
            let Some(pair) = sample(z, far) else { continue };
            let at = |x: F| (view.cx as i64 + (view.focal as i64 * x as i64) / pair.0 as i64) >> 16;
            (at(xmin).max(c0), at(xmax).min(c1), Some(pair))
        } else { (c0, c1, None) };
        for c in start..=end {
            let ray = view.ray(c, r);
            let Some((z, fade)) = row.or_else(|| {
                let z = depth(ray.y);
                sample(z, core::mem::replace(&mut previous[c as usize], z))
            }) else { continue };
            let i = r as usize * grid.cols + c as usize;
            // nearer than the floor there: a fish, food or the reef in front of the pool; the sand's glyphs are the floor
            // whatever depth the row's middle gives, and a mote hides none of it
            let (behind, owner) = (grid.depth[i] >= z - q!(0.3), grid.owner[i]);
            if !behind && !matches!(owner, SAND | MOTE) { continue; }
            let p = view.cam.add(ray.scale(z));
            let (dx, dz) = (p.x - foot.x, p.z - foot.z);
            let off = div(mul(dx, dx) + mul(dz, dz), wide2);
            if off >= mul(POOL_REACH, POOL_REACH) { continue; }
            let lit = mul(mul(power, fade), exp_neg(off));
            if lit < q!(0.02) { continue; }
            let cell = &mut grid.cells[i];
            if behind || owner == SAND { cell.fg = shade(cell.fg, ONE + mul(gain, lit)); }
            cell.bg = math::add(shade(cell.bg, ONE + mul(gain, lit)), shade(colour, lit));
        }
    }
}

/// A beam: its foot on the floor and its top at the surface (units, z from the window's origin), its width and strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beam { pub foot: V3, pub top: V3, pub wide: F, pub power: F }

// The lattice place (i, j)'s numbers, from the seed alone.
fn place(seed: u64, i: F, j: i64) -> u64 { hash(seed ^ 0x5AF7, (i as u64) << 32 ^ (j as u64 & 0xFFFF_FFFF)) }

/// Whether the beam of the lattice's place (i, j) is among the `beams` of each hundred that stand (000-APP-0180): by
/// its own number, so fewer keep some of the same and more add others.
pub fn stands(seed: u64, i: F, j: i64, beams: u8) -> bool { (place(seed, i, j) >> 56) * 100 < beams.min(100) as u64 * 256 }

fn beam_anchor(seed: u64, i: F, j: i64, base: i64, floor: F) -> Beam {
    let h = place(seed, i, j);
    let x = i * BEAM_X + mul(BEAM_X, ((h >> 24) & 0xFFFF) as F);
    let z = (j * BEAM_Z + ((BEAM_Z * ((h >> 40) & 0xFFFF) as i64) >> 16) - base) as F;
    let foot = V3::new(x, floor, z);
    let rise = SURFACE - floor;
    let top = foot.add(V3::new(mul(LEAN.0, rise), rise, mul(LEAN.1, rise)));
    Beam { foot, top, wide: q!(0.45), power: q!(0.8) }
}

/// The beam of the lattice's place (i, j) at `t` seconds, if one stands there; `base` is the absolute z of z = 0.
pub fn beam_at(seed: u64, i: F, j: i64, t: F, base: i64, floor: F) -> Option<Beam> {
    let h = place(seed, i, j);
    if h & 0xFF >= 154 { return None; }
    let k = (h >> 8) as F & 0xFFFF; // its own phase, in turns
    // a wave across the surface: each beam a little behind the one before it
    let along = i.wrapping_mul(q!(0.17)).wrapping_add((j as F).wrapping_mul(q!(0.11)));
    let wave = |freq: F, m: F| sin(spin(freq, t).wrapping_add(k.wrapping_mul(m)).wrapping_sub(along));
    let anchor = beam_anchor(seed, i, j, base, floor);
    let sway = V3::new(mul(q!(0.18), wave(q!(0.136), 1)), 0, 0);
    let foot = anchor.foot.add(sway);
    let drift = V3::new(mul(q!(0.55), wave(q!(0.071), 3)) + mul(q!(0.2), wave(q!(0.113), 7)), 0, mul(q!(0.3), wave(q!(0.089), 11)));
    let top = anchor.top.add(sway).add(drift);
    let wide = q!(0.45) + mul(q!(0.08), wave(q!(0.182), 5)) + mul(q!(0.05), wave(q!(0.29), 13));
    let power = q!(0.8) + mul(q!(0.12), wave(q!(0.097), 17)) + mul(q!(0.07), wave(q!(0.157), 19));
    Some(Beam { foot, top, wide, power })
}

// One beam from `foot` to `top`, `wide` units across and as bright as `power`: row by row where its axis crosses the row,
// the depth there in perspective, the light falling off across it, with the height and the fog. Its end rows take the
// share of the row it covers, so an end that moves across a row brightens it by degrees, not at once.
fn beam(grid: &mut Grid, view: &View, sea: Option<&View>, foot: V3, top: V3, wide: F, power: F, tag: i64) {
    let (mut a, mut b) = (view.local(foot), view.local(top));
    if a.z < BEAM_NEAR && b.z < BEAM_NEAR { return; }
    if a.z > FOG_FAR && b.z > FOG_FAR { return; }
    let height = top.y - foot.y;
    let (mut ya, mut yb) = (0, height); // heights above the floor at each end, for the light's strength
    // The near plane: the end behind it moved along the axis to it.
    let cut = |p: V3, q: V3| { let f = div(BEAM_NEAR - p.z, (q.z - p.z).max(1)); (p.add(q.sub(p).scale(f)), f) };
    if a.z < BEAM_NEAR { let (p, f) = cut(a, b); a = p; ya = mul(height, f); }
    if b.z < BEAM_NEAR { let (p, f) = cut(b, a); b = p; yb = height - mul(height, f); }
    // Split in camera space so the shaft follows the same curve as the projected reef.
    let parts = if view.wide > 0 { 16 } else { 1 };
    let (mut point, mut y) = (a, ya);
    for k in 1..=parts {
        let u = k * ONE / parts;
        let (next, next_y) = (a.add(b.sub(a).scale(u)), math::lerp(ya, yb, u));
        beam_part(grid, view, sea, point, next, y, next_y, height, wide, power, tag);
        (point, y) = (next, next_y);
    }
}

fn beam_part(grid: &mut Grid, view: &View, sea: Option<&View>, a: V3, b: V3, ya: F, yb: F, height: F, wide: F, power: F, tag: i64) {
    let (Some(pa), Some(pb)) = (view.screen(a), view.screen(b)) else { return };
    let (cols, rows) = (grid.cols as i64, grid.rows as i64);
    let (y0, y1) = (pa.y.min(pb.y), pa.y.max(pb.y));
    let (r0, r1) = ((y0 >> 16).max(0), (y1 >> 16).min(rows - 1));
    let d = b.sub(a);
    // its dust slants as the beam does on the screen
    let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
    let ch = if dx.abs() * 10 < dy.abs() * 3 { b'|' } else if (dx < 0) == (dy < 0) { b'\\' } else { b'/' };
    let (glow, sun_on_colour) = view.tint.palette.light();
    let mut last_up: Option<i64> = None;
    for r in r0..=r1 {
        let cover = (((r + 1) << 16).min(y1) - (r << 16).max(y0)).clamp(0, ONE as i64) as F;
        if cover == 0 { continue; }
        let (s, z, centre, w) = if view.wide > 0 {
            let row = (r << 16) + ONE as i64 / 2;
            let s = (((row - pa.y) << 16) / dy).clamp(0, ONE as i64) as F;
            let w = mul(math::lerp(pa.s, pb.s, s), wide).max(ONE / 2);
            (s, a.z + mul(d.z, s), pa.x + ((dx * s as i64) >> 16), w as i64)
        } else {
            // Where on the axis the row's middle is: y/z = k there; an end row's beyond the end, the end.
            let k = (((view.cy as i64 - ((r << 16) + ONE as i64 / 2)) << 17) / view.focal as i64) as F;
            let under = d.y as i64 - ((k as i64 * d.z as i64) >> 16);
            if under == 0 { continue; }
            let s = (((((k as i64 * a.z as i64) >> 16) - a.y as i64) << 16) / under).clamp(0, ONE as i64) as F;
            let z = a.z + mul(d.z, s);
            if z < BEAM_NEAR { continue; }
            let x = a.x + mul(d.x, s);
            let centre = view.cx as i64 + ((view.focal as i64 * x as i64) / z as i64);
            let w = ((view.focal as i64 * wide as i64) / z as i64).max(ONE as i64 / 2);
            (s, z, centre, w)
        };
        // brighter near the surface, faded near the camera and into the fog, gone where the fog is whole
        let above = ya + mul(yb - ya, s);
        let up = clamp01(div(above, height.max(1)));
        // light carries further in the water than the reef can be seen: the fog takes only part of it, until its far end
        let fade = mul(clamp01(div(z - BEAM_NEAR, BEAM_FADE)), clamp01(div(FOG_FAR - z, BEAM_FAR_FADE)));
        let entry = ONE - mul(view.eye, mul(q!(0.72), math::smooth((up - q!(0.86)) * 7)));
        let entry = entry + mul(view.eye, math::smooth((up - q!(0.96)) * 25));
        let strength = mul(mul(mul(mul(mul(power, entry), q!(0.45) + mul(q!(0.55), up)), fade), ONE - mul(q!(0.6), View::fog(z))), cover);
        // the dust's places up the beam this row passes since the last one
        let here = (above as i64 * DUST_UP) >> 16;
        let (from, to) = match last_up { Some(l) if l < here => (l + 1, here), Some(l) if l > here => (here, l - 1), Some(_) => (1, 0), None => (here, here) };
        last_up = Some(here);
        if strength < q!(0.02) { continue; }
        // what the light adds to the water besides: sunlight in `Soft`; in `Bright` on a row of black water, the
        // light the water's colour would have shown (one colour a row, so beams that cross add up the same either way)
        let add = if sun_on_colour { SUN } else { sea.filter(|_| view.background(r as i32) == 0).map_or(0, |sea| shade(sea.background(r as i32), glow.1)) };
        let lit_at = |c: i64| { let off = (((c << 16) + ONE as i64 / 2 - centre) << 16) / w; mul(strength, exp_neg(((off * off) >> 16).min(8 << 16) as F)) };
        let (c0, c1) = (((centre - 5 * w / 2) >> 16).max(0), ((centre + 5 * w / 2) >> 16).min(cols - 1));
        for c in c0..=c1 {
            let i = (r * cols + c) as usize;
            // nearer than the beam: in front of it, though a mote hides none of the water behind it
            let behind = grid.depth[i] >= z;
            if !behind && grid.owner[i] != MOTE { continue; }
            let lit = lit_at(c);
            if lit < q!(0.02) { continue; }
            let cell = &mut grid.cells[i];
            if behind { cell.fg = shade(cell.fg, ONE + mul(glow.0, lit)); }
            if view.eye > 0 && view.tint.water && up > q!(0.96) && grid.owner[i] == WATER {
                let focus = mul(mul(view.eye, lit), math::smooth((up - q!(0.96)) * 25));
                cell.bg = math::add(cell.bg, shade(rgb(35, 87, 98), focus));
            }
            cell.bg = math::add(shade(cell.bg, ONE + mul(glow.1, lit)), shade(add, lit));
        }
        // Dust in a bright beam: a point at each of its places that shows, in the column it is across the axis.
        for up in from..=to.min(from + 8) {
            for half in -4i64..4 {
                if hash(tag as u64 ^ 0xD057, (up as u64) << 8 ^ (half as u64 & 0xFF)) % DUST_ONE_IN != 0 { continue; }
                let c = (centre + (2 * half + 1) * w / 4) >> 16;
                if c < 0 || c >= cols { continue; }
                let i = (r * cols + c) as usize;
                let lit = lit_at(c);
                if grid.owner[i] != WATER || grid.depth[i] < z || lit <= q!(0.45) { continue; }
                let cell = &mut grid.cells[i];
                (cell.ch, cell.fg) = (ch, shade(rgb(46, 84, 108), ONE + lit));
            }
        }
    }
}
