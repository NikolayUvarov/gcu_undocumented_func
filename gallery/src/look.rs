//! How large a picture is shown and which part of it (267-APP-0281), and its pixels put there. No system calls: tested on
//! the host by tests/gallery_host.rs.
use crate::turn::Turn;
use alloc::vec::Vec;
use crate::picture::shrunk;

/// The sizes a step goes to, in percent.
pub const STEPS: [u32; 10] = [2, 3, 6, 12, 25, 50, 100, 200, 400, 800];
/// The centre is kept in parts of the picture so small.
const WHOLE: u32 = 32;
/// The most pixels a pixel shown is the mean of, across and down.
const SAMPLES: usize = 4;

/// A picture of `size` pixels, as it lies, in an area of the screen. At no size of its own it is fitted into the area, and
/// never enlarged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look { size: (usize, usize), area: (usize, usize), percent: Option<u32>, centre: (u64, u64), /** Fitted, it fills the area even when it is smaller. */ fills: bool }

impl Look {
    pub fn new(size: (usize, usize), area: (usize, usize)) -> Self { Self { size: (size.0.max(1), size.1.max(1)), area: (area.0.max(1), area.1.max(1)), percent: None, centre: (1 << (WHOLE - 1), 1 << (WHOLE - 1)), fills: false } }
    /// One that fills the area: a video.
    pub fn filling(self) -> Self { Self { fills: true, ..self } }

    pub fn fitted(&self) -> bool { self.percent.is_none() }
    pub fn area(&self) -> (usize, usize) { self.area }
    /// The size it is shown at, whole.
    pub fn total(&self) -> (usize, usize) { match self.percent { None if self.fills => filled(self.size, self.area), None => shrunk(self.size, self.area), Some(percent) => { let part = |side: usize| (side * percent as usize / 100).max(1); (part(self.size.0), part(self.size.1)) } } }
    /// As a part of its own, in percent.
    pub fn percent(&self) -> u32 { self.percent.unwrap_or_else(|| ((self.total().0 * 100 + self.size.0 / 2) / self.size.0) as u32) }
    /// Whether it is larger than the area.
    pub fn moves(&self) -> bool { let total = self.total(); total.0 > self.area.0 || total.1 > self.area.1 }

    // The first pixel of `total` shown, on one axis.
    fn first(centre: u64, total: usize, area: usize) -> usize { (((centre as u128 * total as u128) >> WHOLE) as usize).saturating_sub(area / 2).min(total.saturating_sub(area)) }
    /// The first pixel shown, across and down, of all there are at that size.
    pub fn from(&self) -> (usize, usize) { let total = self.total(); (Self::first(self.centre.0, total.0, self.area.0), Self::first(self.centre.1, total.1, self.area.1)) }
    /// Where in the area it is, and what of it shows: the left, the top, the width and the height.
    pub fn part(&self) -> (usize, usize, usize, usize) {
        let ((w, h), (across, down)) = (self.total(), self.area);
        (across.saturating_sub(w) / 2, down.saturating_sub(h) / 2, w.min(across), h.min(down))
    }

    // Puts the pixel `at` of all there are in the middle of the area, as near as the edges let it.
    fn put(&mut self, at: (i64, i64)) {
        let total = self.total();
        let one = |at: i64, total: usize, area: usize| {
            if total <= area { return 1 << (WHOLE - 1); }
            let at = at.clamp((area / 2) as i64, (total - area + area / 2) as i64) as u64;
            (at << WHOLE).div_ceil(total as u64)
        };
        self.centre = (one(at.0, total.0, self.area.0), one(at.1, total.1, self.area.1));
    }

    /// Moves what is seen by so many pixels.
    pub fn shift(&mut self, dx: isize, dy: isize) {
        let from = self.from();
        self.put(((from.0 + self.area.0 / 2) as i64 + dx as i64, (from.1 + self.area.1 / 2) as i64 + dy as i64));
    }

    /// The area has another size.
    pub fn resize(&mut self, area: (usize, usize)) { self.area = (area.0.max(1), area.1.max(1)); self.shift(0, 0); }
    /// The picture lies another way.
    pub fn turned(&mut self, size: (usize, usize)) { *self = Self { percent: self.percent, fills: self.fills, ..Self::new(size, self.area) }; }

    /// At `percent` of its size, or fitted; what is under `at`, a pixel of the area, stays there, or else the middle.
    pub fn set(&mut self, percent: Option<u32>, at: Option<(usize, usize)>) {
        let (was, from, part) = (self.total(), self.from(), self.part());
        self.percent = percent;
        let Some(at) = at else { self.shift(0, 0); return };
        let now = self.total();
        let one = |at: usize, from: usize, left: usize, size: usize, was: usize, now: usize, area: usize| {
            let on = from as i64 + (at.clamp(left, left + size - 1) - left) as i64;
            (2 * on + 1) * now as i64 / (2 * was as i64) - at as i64 + (area / 2) as i64
        };
        self.put((one(at.0, from.0, part.0, part.2, was.0, now.0, self.area.0), one(at.1, from.1, part.1, part.3, was.1, now.1, self.area.1)));
    }

    /// The next step up.
    pub fn larger(&mut self, at: Option<(usize, usize)>) { if let Some(&step) = STEPS.iter().find(|&&step| step > self.percent()) { self.set(Some(step), at); } }
    /// The next step down; fitted when that is no smaller. A small video fills the area at more than it may be now.
    pub fn smaller(&mut self, at: Option<(usize, usize)>) {
        if self.percent.is_none() { return; }
        let fitted = Self { percent: None, ..*self }.percent();
        let step = STEPS.iter().rev().copied().find(|&step| step < self.percent());
        if fitted > self.percent() { if step.is_some() { self.set(step, at); } return; }
        self.set(step.filter(|&step| step > fitted), at);
    }
}

/// The size a picture is shown at to fill as much of the area as it can.
fn filled((w, h): (usize, usize), (across, down): (usize, usize)) -> (usize, usize) {
    if w * down >= h * across { (across, (h * across / w).max(1)) } else { ((w * down / h).max(1), down) }
}

fn mean(sum: [u32; 3], count: u32) -> u32 { sum.iter().fold(0, |p, &c| p << 8 | (c + count / 2) / count) }

/// Paints what shows of a picture into `out`, whose rows are `stride` apart: `dots` holds it as it is stored, `held` its
/// size there; it lies as `turn` says, is `total` pixels as shown, and `from` is the first of those painted, `size` how
/// many. Where the dots are more than the pixels, a pixel is the mean of those that fall in it, 4 by 4 of them at most.
#[allow(clippy::too_many_arguments)]
pub fn paint(dots: &[u32], held: (usize, usize), turn: Turn, total: (usize, usize), from: (usize, usize), out: &mut [u32], stride: usize, size: (usize, usize)) {
    let (shown, way) = (turn.size(held), turn.way(held));
    // The dots a pixel takes on one axis: the first, how many are looked at, and how far apart.
    let span = |at: usize, total: usize, side: usize| {
        // Shrunk, as `Picture` shrinks: a dot is in the pixel its first edge falls in.
        let edge = |at: usize| if total < side { (at * side).div_ceil(total) } else { at * side / total };
        let first = edge(at);
        let count = edge(at + 1).max(first + 1) - first;
        let step = count.div_ceil(SAMPLES);
        (first as isize, count.div_ceil(step) as isize, step as isize)
    };
    let columns: Vec<(isize, isize, isize)> = (0..size.0).map(|x| span(from.0 + x, total.0, shown.0)).collect();
    let single = columns.iter().all(|column| column.1 == 1);
    let mut before = None;
    for y in 0..size.1.min(out.len().div_ceil(stride)) {
        let row = span(from.1 + y, total.1, shown.1);
        let (above, line) = out.split_at_mut(y * stride);
        // Enlarged, many a line is the one above it again: a video's frame is painted in the time it lasts.
        if before.replace(row) == Some(row) { let across = size.0.min(line.len()); line[..across].copy_from_slice(&above[(y - 1) * stride..][..across]); continue; }
        let first = way.first + row.0 * way.down;
        if single && row.1 == 1 { for (p, column) in line.iter_mut().zip(&columns) { *p = dots[(first + column.0 * way.across) as usize]; } continue; }
        for (p, column) in line.iter_mut().zip(&columns) {
            let mut sum = [0u32; 3];
            for down in 0..row.1 {
                for across in 0..column.1 {
                    let dot = dots[(first + down * row.2 * way.down + (column.0 + across * column.2) * way.across) as usize];
                    for (sum, shift) in sum.iter_mut().zip([16, 8, 0]) { *sum += dot >> shift & 255; }
                }
            }
            *p = mean(sum, (row.1 * column.1) as u32);
        }
    }
}
