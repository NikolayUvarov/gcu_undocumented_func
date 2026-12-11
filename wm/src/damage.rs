//! What a frame changed on the desk `wm` lends the compositor (177-APP-0094, `display.wit` 1.7's `desk-drawn`): the
//! rectangles drawn, in pixels, joined into one box for each screen they touch, so that a frame costs one call for each
//! screen it changed and none for the others. No system calls: tests/wm_host.rs.
use alloc::vec::Vec;

/// A rectangle in pixels: x, y, width, height.
pub type Px = (usize, usize, usize, usize);

/// The screens' rectangles on the desk, and on each the box (left, top, right, bottom) of what changed since `take`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Damage { screens: Vec<Px>, boxes: Vec<Option<(usize, usize, usize, usize)>> }

impl Damage {
    /// For the desk's `screens`; with none, nothing is kept.
    pub fn new(screens: &[Px]) -> Self { Self { screens: screens.to_vec(), boxes: alloc::vec![None; screens.len()] } }

    /// A rectangle drawn: the box of each screen it touches grows to hold its part there.
    pub fn add(&mut self, (x, y, w, h): Px) {
        if w == 0 || h == 0 { return; }
        for (s, b) in self.screens.iter().zip(self.boxes.iter_mut()) {
            let (x0, y0, x1, y1) = (x.max(s.0), y.max(s.1), (x + w).min(s.0 + s.2), (y + h).min(s.1 + s.3));
            if x0 >= x1 || y0 >= y1 { continue; }
            *b = Some(b.map_or((x0, y0, x1, y1), |(l, t, r, d)| (l.min(x0), t.min(y0), r.max(x1), d.max(y1))));
        }
    }

    /// Cell `index` of a grid `cols` wide, its cells of `cell` pixels from `origin`, drawn.
    pub fn cell(&mut self, index: usize, cols: usize, origin: (usize, usize), cell: (usize, usize)) {
        if cols == 0 { return; }
        self.add((origin.0 + index % cols * cell.0, origin.1 + index / cols * cell.1, cell.0, cell.1));
    }

    /// Every screen whole: a frame drawn from nothing.
    pub fn all(&mut self) { for (s, b) in self.screens.iter().zip(self.boxes.iter_mut()) { *b = Some((s.0, s.1, s.0 + s.2, s.1 + s.3)); } }

    /// Nothing changed since the last `take`.
    pub fn is_empty(&self) -> bool { self.boxes.iter().all(Option::is_none) }

    /// What changed on each screen, as one rectangle a screen, the screens in their order; then nothing again.
    pub fn take(&mut self) -> Vec<Px> { self.boxes.iter_mut().filter_map(|b| b.take()).map(|(l, t, r, d)| (l, t, r - l, d - t)).collect() }
}
