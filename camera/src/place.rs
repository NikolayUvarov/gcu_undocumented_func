//! Where a frame goes in the space there is for it. No system calls: tests/camera_host.rs.
use alloc::vec::Vec;

/// A frame's place: its corner, and the frame's column and row each pixel shows, worked out once a size.
pub struct Place { pub x0: usize, pub y0: usize, pub columns: Vec<usize>, pub rows: Vec<usize> }

impl Place {
    /// A frame of `width` × `height` in the middle of a `space`: as large as it holds whole, its aspect kept, with `fit`;
    /// at its own size else, what is past the space left out.
    pub fn new(space: (usize, usize), width: usize, height: usize, fit: bool) -> Self {
        let size = if !fit { (width, height) }
                   else if space.0 * height <= space.1 * width { (space.0, (space.0 * height / width).max(1)) }
                   else { ((space.1 * width / height).max(1), space.1) };
        let (w, h) = (size.0.min(space.0), size.1.min(space.1));
        Self { x0: (space.0 - w) / 2, y0: (space.1 - h) / 2, columns: (0..w).map(|x| x * width / size.0).collect(), rows: (0..h).map(|y| y * height / size.1).collect() }
    }

    /// Draws a frame of `width` pixels a row there, into `out` of `stride` pixels a row: the nearest pixel of the frame
    /// for each one, so at its own size it is copied unchanged.
    pub fn draw(&self, pixels: &[u32], width: usize, out: &mut [u32], stride: usize) {
        for (y, &row) in self.rows.iter().enumerate() {
            let at = (self.y0 + y) * stride + self.x0;
            // The same row of the frame again is copied, not made again.
            if y > 0 && self.rows[y - 1] == row { out.copy_within(at - stride..at - stride + self.columns.len(), at); continue; }
            let from = &pixels[row * width..(row + 1) * width];
            for (pixel, &column) in out[at..at + self.columns.len()].iter_mut().zip(&self.columns) { *pixel = from[column]; }
        }
    }
}
