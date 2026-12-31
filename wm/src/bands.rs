//! The background's pixels drawn in bands of rows, the pointer ahead of them (205-APP-0193). Between two bands, and
//! before a frame's scene and its pixels, wm reads the input that came: a move is drawn at once, so it waits for one band
//! and not for a whole frame. What was read is kept, in order, for the loop's next pass, which takes it before any new
//! input, so a burst loses nothing and keeps its order. No system calls: tests/wm_host.rs.
use alloc::collections::VecDeque;

/// The bands a frame's rows are drawn in, at most.
pub const BANDS: usize = 16;

/// The events kept between bands, at most: beyond them input waits in the kernel's queue until the next pass.
pub const HELD: usize = 256;

/// The rows of a band for a grid of `rows`: `BANDS` bands at most, two rows at least.
pub fn rows_per_band(rows: usize) -> usize { rows.div_ceil(BANDS).max(2) }

/// The grid's `rows` in bands of `per`: each band's first row and the row after its last.
pub fn bands(rows: usize, per: usize) -> impl Iterator<Item = (usize, usize)> {
    let per = per.max(1);
    (0..rows.div_ceil(per)).map(move |k| (k * per, ((k + 1) * per).min(rows)))
}

/// A step of a frame drawn in bands: a band's rows, or the moment between two bands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Band(usize, usize), Between }

/// A frame's `rows` drawn band by band: `step` for each band, and between each two.
pub fn in_bands(rows: usize, mut step: impl FnMut(Step)) {
    for (k, (first, end)) in bands(rows, rows_per_band(rows)).enumerate() {
        if k > 0 { step(Step::Between); }
        step(Step::Band(first, end));
    }
}

/// Whether pixel rows `top..bottom` meet the `height` rows from `y`.
pub fn meets(top: usize, bottom: usize, y: usize, height: usize) -> bool { height > 0 && y < bottom && top < y + height }

/// Input read between bands, oldest first, for the loop's next pass; with when the oldest not yet shown was read.
#[derive(Debug)]
pub struct Held<T> { items: VecDeque<T>, pub since: Option<u64>, pub counted: u32 }

impl<T> Default for Held<T> { fn default() -> Self { Self { items: VecDeque::new(), since: None, counted: 0 } } }

impl<T> Held<T> {
    /// Whether another can be kept.
    pub fn room(&self) -> bool { self.items.len() < HELD }

    /// `item`, after those kept before it; false when full, and it is not kept.
    pub fn push(&mut self, item: T) -> bool { if !self.room() { return false; } self.items.push_back(item); true }

    /// The oldest kept.
    pub fn pop(&mut self) -> Option<T> { self.items.pop_front() }

    /// How many are kept.
    pub fn len(&self) -> usize { self.items.len() }

    /// Whether none is kept.
    pub fn is_empty(&self) -> bool { self.items.is_empty() }

    /// Reads with `read` while it gives input and there is room; how many it read.
    pub fn take(&mut self, mut read: impl FnMut() -> Option<T>) -> usize {
        let mut n = 0;
        while self.room() {
            let Some(item) = read() else { break };
            self.items.push_back(item);
            n += 1;
        }
        n
    }
}
