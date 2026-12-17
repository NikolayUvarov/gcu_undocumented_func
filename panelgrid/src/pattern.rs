// panelgrid's pictures (100005-APP-0213): each pattern at the raster's own pixels, never stretched, a 1-pixel white
// line on the raster's edge, and its label in the middle. 100005-MOB-0078 item 3's markers and rulers are MOB's; its
// generator takes these bodies' place once it is on main. No system calls: tests/panelgrid_host.rs.
use crate::commands::{Pattern, Phase};

pub const WHITE: u32 = 0xFFFFFF;
pub const BLACK: u32 = 0x000000;
/// The field behind lines and labels.
pub const DARK: u32 = 0x081522;
/// The lit field (`show light`), and the band along the edges where grid lines are drawn white.
pub const LIT: u32 = 0xDCEAF4;
const GREY: u32 = 0x486172;
const CYAN: u32 = 0x41E1FF;
const GOLD: u32 = 0xFFC063;
/// The colours of the checkerboards' lit squares.
pub const RGB_CMY: [u32; 6] = [0xFF0000, 0x00FF00, 0x0000FF, 0x00FFFF, 0xFF00FF, 0xFFFF00];
/// The frames' insets from the edge, in pixels, as the 0077 bench's first page numbers them.
pub const INSETS: [usize; 11] = [0, 4, 8, 12, 16, 24, 32, 40, 48, 64, 80];
/// How far from the edge a grid's lines are white, so a mask over the edge shows against them.
pub const EDGE_BAND: usize = 96;
/// The smallest raster that gets a label (8 × 16 glyphs, three lines).
pub const LABEL_MIN: (usize, usize) = (320, 320);

/// The colour of native pixel (x, y) of a `w` × `h` raster; black outside it.
pub fn colour(pattern: Pattern, w: usize, h: usize, x: usize, y: usize) -> u32 {
    if x >= w || y >= h { return BLACK; }
    let edge = x.min(w - 1 - x).min(y.min(h - 1 - y));
    if edge == 0 { return WHITE; }
    match pattern {
        Pattern::Frames => match INSETS.iter().position(|&i| i == edge) { Some(n) => [WHITE, CYAN, GOLD][n % 3], None => DARK },
        Pattern::Grid { step, offset } => {
            let on = |v: usize| (v + step as usize - offset as usize) % step as usize == 0;
            if on(x) || on(y) { if edge < EDGE_BAND { WHITE } else { GREY } } else { DARK }
        }
        Pattern::Light => LIT,
        Pattern::Checks { pitch, phase } => {
            let (col, row) = (x / pitch as usize, y / pitch as usize);
            // Phase A lights the squares whose column and row add to an even number, B the others: each square lit once.
            if (col + row + (phase == Phase::B) as usize) % 2 != 0 { return BLACK; }
            RGB_CMY[(col / 2 + 2 * row) % RGB_CMY.len()]
        }
    }
}

/// One row of the picture into `row` (the raster's width of pixels).
pub fn fill_row(pattern: Pattern, w: usize, h: usize, y: usize, row: &mut [u32]) {
    for (x, pixel) in row.iter_mut().enumerate().take(w) { *pixel = colour(pattern, w, h, x, y); }
}

/// Where the label's lines go: the top-left pixel of each, centred, 22 pixels apart; none on a raster too small.
pub fn label_at(w: usize, h: usize, lines: &[&str]) -> impl Iterator<Item = (usize, usize)> {
    let fits = w >= LABEL_MIN.0 && h >= LABEL_MIN.1;
    let top = (h / 2).saturating_sub(lines.len() * 22 / 2);
    let widths: [usize; 4] = core::array::from_fn(|i| lines.get(i).map_or(0, |l| l.chars().count() * 8));
    (0..lines.len().min(4)).filter(move |_| fits).map(move |i| (w.saturating_sub(widths[i]) / 2, top + i * 22))
}
