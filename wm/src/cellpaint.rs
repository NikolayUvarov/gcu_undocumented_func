//! A cell of the 8 × 16 font drawn a row at a time (000-APP-0188): the pixels `mind::gfx::Screen::glyph16` writes one by
//! one, each row built first and written as eight at once. It draws only cells wholly on the pixels; the caller draws the
//! others as before.

/// Pixels `stride` apart from row to row: wm's own screen or the desk it lends.
#[derive(Clone, Copy)]
pub struct Pixels { at: *mut u32, pub width: usize, pub height: usize, pub stride: usize }

/// The eight pixels of a glyph's row `bits`, the high bit leftmost: `fg` where a bit is set, `bg` elsewhere.
#[inline]
pub fn row(bits: u8, fg: u32, bg: u32) -> [u32; 8] {
    core::array::from_fn(|i| { let set = 0u32.wrapping_sub(((bits >> (7 - i)) & 1) as u32); (fg & set) | (bg & !set) })
}

impl Pixels {
    /// # Safety
    /// `at` must map `stride * height` writable pixels for as long as these are used, and `width` must not exceed `stride`.
    pub unsafe fn at(at: *mut u32, width: usize, height: usize, stride: usize) -> Self { Self { at, width: width.min(stride), height, stride } }

    /// The glyph's 16 rows `rows` in the cell of 8 × 16 at (x, y): false, and nothing drawn, unless all of it is on the pixels.
    pub fn glyph(&self, x: usize, y: usize, rows: &[u8; 16], fg: u32, bg: u32) -> bool {
        if x + 8 > self.width || y + 16 > self.height { return false; }
        for (r, &bits) in rows.iter().enumerate() {
            let line = row(bits, fg, bg);
            // within the pixels `at` maps: the cell is on them, and a row of it within its width
            unsafe { core::ptr::copy_nonoverlapping(line.as_ptr(), self.at.add((y + r) * self.stride + x), 8) }
        }
        true
    }
}
