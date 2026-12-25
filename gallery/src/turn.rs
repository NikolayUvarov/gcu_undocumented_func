//! How a picture lies against how it is stored (267-APP-0281): mirrored, or turned by quarters, as its camera says or the
//! user asks. No system calls: tested on the host by tests/gallery_host.rs.

/// Mirrored left to right first, then turned clockwise by so many quarters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn { pub mirrored: bool, pub quarters: u8 }

/// Where in what is stored the pixel shown at (x, y) is: at `first` + x * `across` + y * `down`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way { pub first: isize, pub across: isize, pub down: isize }

impl Turn {
    /// EXIF's orientation, 1 to 8; any other is none.
    pub fn of(orientation: u32) -> Self {
        let (mirrored, quarters) = match orientation { 2 => (true, 0), 3 => (false, 2), 4 => (true, 2), 5 => (true, 3), 6 => (false, 1), 7 => (true, 1), 8 => (false, 3), _ => (false, 0) };
        Self { mirrored, quarters }
    }

    /// Turned on, clockwise.
    pub fn on(self, quarters: u8) -> Self { Self { quarters: (self.quarters + quarters) & 3, ..self } }

    /// The size shown of one stored, and the other way round.
    pub fn size(self, (w, h): (usize, usize)) -> (usize, usize) { if self.quarters & 1 == 1 { (h, w) } else { (w, h) } }

    /// The way through a picture stored in rows of `w` pixels, `h` of them.
    pub fn way(self, (w, h): (usize, usize)) -> Way {
        let (w, h) = (w as isize, h as isize);
        // The column and the row stored of the first pixel shown, and what a step across and one down add to them.
        let (mut column, row) = match self.quarters & 3 { 0 => ((0, 1, 0), (0, 0, 1)), 1 => ((0, 0, 1), (h - 1, -1, 0)), 2 => ((w - 1, -1, 0), (h - 1, 0, -1)), _ => ((w - 1, 0, -1), (0, 1, 0)) };
        if self.mirrored { column = (w - 1 - column.0, -column.1, -column.2); }
        Way { first: row.0 * w + column.0, across: row.1 * w + column.1, down: row.2 * w + column.2 }
    }
}
