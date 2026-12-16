//! `wm`'s desk over its screens (177-APP-0094, on KRN's 177-KRN-0274; three at once on the Ryzen, the maintainer's word of
//! 2026-11-27): the first screen and each other placed on a side of an earlier one, aligned at its top or left edge, as
//! one desk of cells; which screen a cell is on; the screen beside another; a window moved to another screen, keeping
//! its place there as it had it on its own. No system calls: tests/wm_host.rs.
use crate::tui::Rect;
use alloc::vec::Vec;

/// Where the second screen is, beside the first (`display.wit` 1.5's `side`, as planned).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Right, Left, Above, Below }

impl Side {
    pub fn name(self) -> &'static str { match self { Side::Right => "right", Side::Left => "left", Side::Above => "above", Side::Below => "below" } }
    pub fn from_name(word: &str) -> Option<Side> {
        match word { "right" => Some(Side::Right), "left" => Some(Side::Left), "above" => Some(Side::Above), "below" => Some(Side::Below), _ => None }
    }
    /// The words before "this one": "to the right of", "above".
    pub fn words(self) -> &'static str { match self { Side::Right => "to the right of", Side::Left => "to the left of", Side::Above => "above", Side::Below => "below" } }
}

/// The desk of the screens: its size in cells and each screen's rectangle in it, the first screen first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout { pub cols: usize, pub rows: usize, pub screens: Vec<Rect> }

/// A screen beside one placed before it: its size in cells, the side of that screen it is on, and that screen (0 the
/// first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beside { pub size: (usize, usize), pub side: Side, pub of: usize }

/// The desk for the first screen of `first` cells and each of `others` in turn on its side of an earlier screen (the
/// first when `of` names none placed yet), aligned at that one's top or left edge, and past any screen already on that
/// side. What no screen covers, when their sizes differ, is in the desk but on no screen.
pub fn layout(first: (usize, usize), others: &[Beside]) -> Layout {
    let mut placed: Vec<(i64, i64, i64, i64)> = alloc::vec![(0, 0, first.0 as i64, first.1 as i64)];
    let overlap = |a: (i64, i64, i64, i64), b: (i64, i64, i64, i64)| a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3;
    for b in others {
        let of = placed[if b.of < placed.len() { b.of } else { 0 }];
        let (w, h) = (b.size.0 as i64, b.size.1 as i64);
        let mut r = match b.side {
            Side::Right => (of.0 + of.2, of.1, w, h),
            Side::Left => (of.0 - w, of.1, w, h),
            Side::Below => (of.0, of.1 + of.3, w, h),
            Side::Above => (of.0, of.1 - h, w, h),
        };
        // Each step goes past one screen, on that side: so at most one step a screen placed.
        while let Some(&o) = placed.iter().find(|&&o| overlap(r, o)) {
            match b.side { Side::Right => r.0 = o.0 + o.2, Side::Left => r.0 = o.0 - w, Side::Below => r.1 = o.1 + o.3, Side::Above => r.1 = o.1 - h }
        }
        placed.push(r);
    }
    let (x0, y0) = (placed.iter().map(|r| r.0).min().unwrap_or(0), placed.iter().map(|r| r.1).min().unwrap_or(0));
    let screens: Vec<Rect> = placed.iter().map(|r| Rect::new((r.0 - x0) as usize, (r.1 - y0) as usize, r.2 as usize, r.3 as usize)).collect();
    let cols = screens.iter().map(|r| r.x + r.w).max().unwrap_or(0);
    let rows = screens.iter().map(|r| r.y + r.h).max().unwrap_or(0);
    Layout { cols, rows, screens }
}

/// A screen as `display.wit` 1.7's `screens` gives it (177-KRN-0274): its place on the desk and its size, in pixels, and
/// whether it is the first, the firmware's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed { pub x: usize, pub y: usize, pub width: usize, pub height: usize, pub first: bool }

/// The desk of cells of `cell` pixels over a desk of `desk` pixels and its screens, the first screen first: each screen
/// has the cells wholly on it; a cell across two screens' edge, or where none is, is in the desk but on no screen.
pub fn from_pixels(desk: (usize, usize), screens: &[Placed], cell: (usize, usize)) -> Layout {
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let first = screens.iter().filter(|s| s.first).chain(screens.iter().filter(|s| !s.first));
    let cells = |s: &Placed| {
        let (x0, y0) = (s.x.div_ceil(cw), s.y.div_ceil(ch));
        let (x1, y1) = ((s.x + s.width) / cw, (s.y + s.height) / ch);
        Rect::new(x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
    };
    let screens: Vec<Rect> = first.map(cells).collect();
    let cols = (desk.0 / cw).max(screens.iter().map(|r| r.x + r.w).max().unwrap_or(0));
    let rows = (desk.1 / ch).max(screens.iter().map(|r| r.y + r.h).max().unwrap_or(0));
    Layout { cols, rows, screens }
}

/// Where the pointer at pixel (x, y) of the desk goes when no screen of `screens` shows it, as screens of different
/// sizes leave parts of the desk on none: the nearest pixel of the nearest screen; None when one shows it already, or
/// none has pixels (177-APP-0094, put there by libmind's `pointer_to`, 177-KRN-0347).
pub fn put_back(screens: &[Placed], x: usize, y: usize) -> Option<(usize, usize)> {
    let shown = screens.iter().filter(|s| s.width > 0 && s.height > 0);
    if shown.clone().any(|s| x >= s.x && x < s.x + s.width && y >= s.y && y < s.y + s.height) { return None; }
    let nearest = |s: &Placed| (x.clamp(s.x, s.x + s.width - 1), y.clamp(s.y, s.y + s.height - 1));
    let far = |(nx, ny): (usize, usize)| { let (dx, dy) = (nx.abs_diff(x) as u64, ny.abs_diff(y) as u64); dx * dx + dy * dy };
    shown.map(nearest).min_by_key(|&p| far(p))
}

fn holds(r: &Rect, x: usize, y: usize) -> bool { x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h }

impl Layout {
    /// The screen cell (x, y) is on; in the corner neither covers, the nearest one.
    pub fn screen_of(&self, x: usize, y: usize) -> usize {
        if let Some(i) = self.screens.iter().position(|r| holds(r, x, y)) { return i; }
        let distance = |r: &Rect| {
            let dx = if x < r.x { r.x - x } else { x.saturating_sub(r.x + r.w - 1) };
            let dy = if y < r.y { r.y - y } else { y.saturating_sub(r.y + r.h - 1) };
            dx + dy
        };
        (0..self.screens.len()).min_by_key(|&i| distance(&self.screens[i])).unwrap_or(0)
    }

    /// The screen on `side` of screen `from`: of those that lie wholly on that side and share some of its rows (or
    /// columns), the nearest.
    pub fn beside(&self, from: usize, side: Side) -> Option<usize> {
        let f = *self.screens.get(from)?;
        let shares = |a: usize, a_len: usize, b: usize, b_len: usize| a < b + b_len && b < a + a_len;
        let gap = |r: &Rect| match side {
            Side::Right if r.x >= f.x + f.w && shares(r.y, r.h, f.y, f.h) => Some(r.x - (f.x + f.w)),
            Side::Left if r.x + r.w <= f.x && shares(r.y, r.h, f.y, f.h) => Some(f.x - (r.x + r.w)),
            Side::Below if r.y >= f.y + f.h && shares(r.x, r.w, f.x, f.w) => Some(r.y - (f.y + f.h)),
            Side::Above if r.y + r.h <= f.y && shares(r.x, r.w, f.x, f.w) => Some(f.y - (r.y + r.h)),
            _ => None,
        };
        (0..self.screens.len()).filter(|&i| i != from).filter_map(|i| gap(&self.screens[i]).map(|g| (g, i))).min().map(|(_, i)| i)
    }

    /// A window of `window` (in the desk) moved from its screen to screen `to`: at the same place within it, in
    /// proportion to the screens' sizes, its size kept as far as the screen holds it, and inside it.
    pub fn moved(&self, window: Rect, to: usize) -> Rect { carried(window, self.screens[self.screen_of(window.x, window.y)], self.screens[to]) }
}

/// A window of `window` in rectangle `from` carried into `dest`: at the same place in proportion, its size kept as far
/// as `dest` holds it, and inside it.
pub fn carried(window: Rect, from: Rect, dest: Rect) -> Rect {
    let (w, h) = (window.w.min(dest.w), window.h.min(dest.h));
    let scale = |offset: usize, from_len: usize, to_len: usize, len: usize| {
        let room = to_len.saturating_sub(len);
        if from_len <= 1 { 0 } else { (offset * to_len / from_len).min(room) }
    };
    let x = dest.x + scale(window.x.saturating_sub(from.x), from.w, dest.w, w);
    let y = dest.y + scale(window.y.saturating_sub(from.y), from.h, dest.h, h);
    Rect::new(x, y, w, h)
}

/// A window of `window` in rectangle `from` given the same share of `dest`: its edges scaled, for one that fills a
/// half, a quarter or the whole of a screen's area.
pub fn scaled(window: Rect, from: Rect, dest: Rect) -> Rect {
    let along = |at: usize, start: usize, from_len: usize, to_start: usize, to_len: usize| to_start + at.saturating_sub(start).min(from_len) * to_len / from_len.max(1);
    let (x0, x1) = (along(window.x, from.x, from.w, dest.x, dest.w), along(window.right(), from.x, from.w, dest.x, dest.w));
    let (y0, y1) = (along(window.y, from.y, from.h, dest.y, dest.h), along(window.bottom(), from.y, from.h, dest.y, dest.h));
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The cells where windows go on screen `s` of `layout`: the first below the top bar and above the status line, which
/// are its own; another screen whole.
pub fn area(layout: &Layout, s: usize) -> Rect {
    match layout.screens.get(s) {
        Some(&r) if s > 0 => r,
        _ => { let r = layout.screens[0]; Rect::new(r.x, r.y + 1, r.w, r.h.saturating_sub(2)) }
    }
}

/// A screen's safe area in pixels, as `display.wit` 1.8's `safe-area` gives it (100005-KRN-0385): the insets of the top,
/// right, bottom and left edges, then the corners' radius.
pub type Edges = [u16; 5];

/// The insets of the top, right, bottom and left edges in cells of `cell` pixels that keep a rectangle on a screen of
/// `size` cells clear of `edges` (100005-APP-0198): each edge's own inset, and at each rounded corner enough on one or
/// both of its edges that the rectangle's corner lies inside the arc; of the ways to do so, the one leaving most cells.
pub fn clear_of(edges: Edges, size: (usize, usize), cell: (usize, usize)) -> [usize; 4] {
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let [t, r, b, l, radius] = edges.map(usize::from);
    // The inset one edge needs at a corner when the other edge there is `other` pixels in.
    let need = |other: usize| if other >= radius { 0 } else { radius - root((radius * radius - (radius - other) * (radius - other)) as u64) as usize };
    let rows = |px: usize| px.div_ceil(ch);
    let cols = |px: usize| px.div_ceil(cw);
    let mut best: Option<(usize, [usize; 4])> = None;
    // The top and bottom tried from their own insets to past the corners; the sides then as little as the corners need.
    for top in rows(t)..=rows(t.max(radius)) {
        for bottom in rows(b)..=rows(b.max(radius)) {
            let (tp, bp) = (top * ch, bottom * ch);
            let left = cols(l.max(need(tp)).max(need(bp)));
            let right = cols(r.max(need(tp)).max(need(bp)));
            let cells = size.0.saturating_sub(left + right) * size.1.saturating_sub(top + bottom);
            if best.is_none_or(|(most, _)| cells > most) { best = Some((cells, [top, right, bottom, left])); }
        }
    }
    best.map_or([0; 4], |(_, insets)| insets)
}

// The integer square root of `n`, rounded down.
fn root(n: u64) -> u64 {
    let (mut low, mut high) = (0u64, n.min(u32::MAX as u64) + 1);
    while high - low > 1 { let mid = (low + high) / 2; if mid * mid <= n { low = mid } else { high = mid } }
    low
}

/// The first screen of `layout`, of cells of `cell` pixels, kept clear of `edges` (100005-APP-0198): wm's bars, windows,
/// menus and controls go inside; the wallpaper still covers the whole desk. Unchanged when it would leave fewer cells
/// than Settings need (`scale::FEWEST`).
pub fn inset(layout: &mut Layout, cell: (usize, usize), edges: Edges) {
    let Some(screen) = layout.screens.first_mut() else { return };
    let [top, right, bottom, left] = clear_of(edges, (screen.w, screen.h), cell);
    let (w, h) = (screen.w.saturating_sub(left + right), screen.h.saturating_sub(top + bottom));
    if w >= crate::scale::FEWEST.0 && h >= crate::scale::FEWEST.1 { *screen = Rect::new(screen.x + left, screen.y + top, w, h); }
}
