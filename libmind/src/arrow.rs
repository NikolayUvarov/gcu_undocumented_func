//! The pointer as an arrow on a screen of the program's own (267-APP-0281, 258-APP-0344); in a window the manager draws one.
use crate::gfx::Screen;

/// The dots it takes.
pub const SIZE: (usize, usize) = (12, 16);

// A row's bits from the left: its edge and its inside.
const ROWS: [(u16, u16); SIZE.1] = [
    (0x8000, 0), (0xC000, 0), (0xA000, 0x4000), (0x9000, 0x6000), (0x8800, 0x7000), (0x8400, 0x7800), (0x8200, 0x7C00), (0x8100, 0x7E00),
    (0x8080, 0x7F00), (0x87C0, 0x7800), (0x9400, 0x6800), (0xB400, 0x4800), (0xCA00, 0x0400), (0x0A00, 0x0400), (0x0500, 0x0200), (0x0600, 0)];

/// Draws it with its point at a dot of the screen.
pub fn draw(screen: &Screen, (x, y): (usize, usize)) {
    for (row, (edge, inside)) in ROWS.into_iter().enumerate() {
        for column in 0..SIZE.0 {
            let bit = 0x8000 >> column;
            if edge & bit != 0 { screen.pixel(x + column, y + row, 0); } else if inside & bit != 0 { screen.pixel(x + column, y + row, 0xFF_FFFF); }
        }
    }
}
