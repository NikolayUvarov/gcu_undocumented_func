//! What `write` is seen on (258-APP-0344): the program's screen, or in `wm` a window of dots. Its menus, dialogs and the text
//! are cells of a [`Terminal`]; where these are left clear the document's pages show, drawn in memory and copied there.
use alloc::vec::Vec;
use mind::abi::BootInfo;
use mind::arrow;
use mind::faces::Dots;
use mind::gfx::Screen as Dotted;
use mind::input::Pointer;
use mind::tui::Terminal;
use mind::windowed;
use write::paged::{clear, CELL};
use write::screen::Screen;

pub struct Glass {
    pub term: Terminal,
    windowed: bool,
    fb: *mut u32,
    stride: usize,
    // The pages' dots, and where they are among the cells': the left upper corner and the size.
    dots: Vec<u32>,
    area: (usize, usize, usize, usize),
    // The cells the pages were seen in the last time.
    seen: Vec<bool>,
    // On a screen of its own the pointer over the pages: where its arrow was drawn.
    arrow: Option<(usize, usize)>,
    // All of it is to be drawn again.
    fresh: bool,
}

impl Glass {
    /// The window, or the screen.
    pub fn open(info: &'static BootInfo) -> Option<Self> {
        if !windowed::requested() { return Self::on(info, false); }
        // Room for a sheet with its text at its full size, as far as the screen has it.
        let size = ((info.width * 5 / 8).clamp(320, 1200) / CELL.0 * CELL.0, (info.height * 3 / 4).clamp(240, 1000) / CELL.1 * CELL.1);
        let info = windowed::pixels(info, size.0, size.1, "write");
        // A window of dots says itself that it is typed in.
        if let Some(surface) = windowed::surface() { surface.set_wants_text(true); }
        Self::on(info, windowed::active())
    }
    fn on(info: &BootInfo, windowed: bool) -> Option<Self> { Some(Self::with(Terminal::new(Dotted::new(info)?)?, info, windowed)) }
    /// A terminal that is open on the program's screen.
    pub fn with(term: Terminal, info: &BootInfo, windowed: bool) -> Self { Self { term, windowed, fb: info.fb_ptr, stride: info.stride, dots: Vec::new(), area: (0, 0, 0, 0), seen: Vec::new(), arrow: None, fresh: true } }

    /// Whether it is a window.
    pub fn windowed(&self) -> bool { self.windowed }

    /// The window at the size its manager asked for.
    pub fn resized(&mut self) { if let Some(glass) = windowed::pixels_resized().and_then(|info| Self::on(&info, true)) { *self = glass; } }

    /// Before something else than the document is drawn on it: the pointer is a cell again.
    pub fn lends(&mut self) { self.lifts(); self.term.show_pointer(!self.windowed); }
    /// Something else was drawn on it.
    pub fn again(&mut self) { self.term.invalidate(); self.fresh = true; }

    /// The dot a pointer's event is at, from the first cell on.
    pub fn at(&self, pointer: &Pointer) -> (usize, usize) {
        let (_, x, y) = self.place();
        if self.windowed { (pointer.x.saturating_sub(x), pointer.y.saturating_sub(y)) } else { mind::input::pointer_pixel().unwrap_or((pointer.x * CELL.0, pointer.y * CELL.1)) }
    }
    // The screen, and where its first cell is.
    fn place(&self) -> (Dotted, usize, usize) { self.term.screen().unwrap_or((unsafe { Dotted::at(self.fb, 0, 0, self.stride) }, 0, 0)) }

    // Room for the pages' dots.
    fn room(&mut self, count: usize) -> bool {
        self.dots.clear();
        self.dots.shrink_to(count);
        if self.dots.try_reserve_exact(count).is_err() { return false; }
        self.dots.resize(count, 0);
        true
    }

    // Copies the dots of so many cells beside one another to the screen.
    fn copy(&self, column: usize, row: usize, count: usize) {
        let ((screen, x0, y0), (left, top, wide, high)) = (self.place(), self.area);
        let (x, y, count) = (column * CELL.0, row * CELL.1, count * CELL.0);
        if x < left || y < top || x - left + count > wide || y - top + CELL.1 > high || x0 + x + count > screen.width || y0 + y + CELL.1 > screen.height { return; }
        for line in 0..CELL.1 { unsafe { core::ptr::copy_nonoverlapping(self.dots.as_ptr().add((y - top + line) * wide + x - left), self.fb.add((y0 + y + line) * self.stride + x0 + x), count) } }
    }

    // Takes the arrow away.
    fn lifts(&mut self) {
        let Some((x, y)) = self.arrow.take() else { return };
        for row in y / CELL.1..=((y + arrow::SIZE.1 - 1) / CELL.1).min(self.term.rows() - 1) {
            for column in x / CELL.0..=((x + arrow::SIZE.0 - 1) / CELL.0).min(self.term.cols() - 1) {
                if self.seen.get(row * self.term.cols() + column) == Some(&true) { self.copy(column, row, 1); } else { self.term.touch(column, row); }
            }
        }
    }

    /// Shows what the screen has drawn into the cells, and the pages where these leave them clear. False: there is no memory
    /// for the pages.
    pub fn present(&mut self, screen: &mut Screen) -> bool {
        let (pages, cols, rows) = (screen.pages(), self.term.cols(), self.term.rows());
        self.term.show_pointer(!pages && !self.windowed);
        let at = if pages && !self.windowed { mind::input::pointer_pixel() } else { None };
        if at != self.arrow { self.lifts(); }
        let area = if pages { screen.area_dots() } else { (0, 0, 0, 0) };
        let anew = pages && self.area != area;
        if (anew || !pages && !self.dots.is_empty()) && !self.room(area.2 * area.3) { return false; }
        self.area = area;
        let drawn = pages && screen.paint(&mut Dots { dots: &mut self.dots, width: area.2, height: area.3 }, anew);
        self.term.present();
        let fresh = core::mem::replace(&mut self.fresh, false);
        self.seen.resize(cols * rows, false);
        for row in 0..rows {
            // The first of the cells beside one another that are to be copied.
            let mut from = 0;
            for column in 0..cols {
                let open = pages && clear(self.term.grid().get(column, row));
                let was = core::mem::replace(&mut self.seen[row * cols + column], open);
                if open && (drawn || fresh || !was) { continue; }
                self.copy(from, row, column - from);
                from = column + 1;
            }
            self.copy(from, row, cols - from);
        }
        let (glass, x0, y0) = self.place();
        if fresh && (x0 > 0 || y0 > 0) { self.edges(&glass, x0, y0); }
        self.arrow = at;
        if let Some((x, y)) = at { arrow::draw(&glass, (x0 + x, y0 + y)); }
        true
    }

    // What is beside the cells has the colour of those next to it.
    fn edges(&mut self, glass: &Dotted, x0: usize, y0: usize) {
        let (right, bottom) = (x0 + self.term.cols() * CELL.0, y0 + self.term.rows() * CELL.1);
        let (cols, rows) = (self.term.cols(), self.term.rows());
        let grid = self.term.grid();
        for y in 0..glass.height {
            let row = (y.saturating_sub(y0) / CELL.1).min(rows - 1);
            let (first, last) = (grid.get(0, row).style.bg, grid.get(cols - 1, row).style.bg);
            if y < y0 || y >= bottom { glass.fill(0, y, glass.width, 1, first); continue; }
            glass.fill(0, y, x0, 1, first);
            glass.fill(right, y, glass.width - right, 1, last);
        }
    }
}
