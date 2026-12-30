// An 8 × 16 glyph over a larger cell by coverage (100005-KRN-0391): each cell pixel mixes by the lit share it covers.

/// The largest cell drawn by coverage; a larger one, or one smaller than the font, takes the nearest font pixel.
pub const MAX_WIDTH: usize = 64;
pub const MAX_HEIGHT: usize = 128;
/// A cell pixel's coverage when every font pixel under it is lit: 8 × 16, the column and row weights' totals.
pub const FULL: u32 = 8 * 16;

/// For each of `cells` cell pixels along one axis: the first font pixel under it and the weights of that one and the
/// next. A cell pixel's weights add up to `font`; one font pixel's, over all cell pixels, add up to `cells`.
pub fn weights(cells: usize, font: usize, out: &mut [(u8, u8, u8)]) {
    for (i, slot) in out.iter_mut().enumerate().take(cells) {
        let (start, end) = (i * font, (i + 1) * font);
        let first = start / cells;
        let weight = ((first + 1) * cells).min(end) - start;
        *slot = (first as u8, weight as u8, (font - weight) as u8);
    }
}

/// The lit share of one cell pixel in 1/FULL: the font's pixels under it, by area.
pub fn coverage(rows: &[u8; 16], col: (u8, u8, u8), row: (u8, u8, u8)) -> u32 {
    let lit = |r: usize, c: usize| r < 16 && c < 8 && rows[r] & (0x80 >> c) != 0;
    let mut share = 0;
    for (r, wr) in [(row.0 as usize, row.1), (row.0 as usize + 1, row.2)] {
        for (c, wc) in [(col.0 as usize, col.1), (col.0 as usize + 1, col.2)] {
            if wr != 0 && wc != 0 && lit(r, c) { share += wr as u32 * wc as u32; }
        }
    }
    share
}

/// `color` over `background` by `share` of FULL, channel by channel (0x00RRGGBB), rounded to the nearest.
pub fn mix(color: u32, background: u32, share: u32) -> u32 {
    let channel = |shift: u32| {
        let (front, back) = ((color >> shift) & 0xFF, (background >> shift) & 0xFF);
        ((front * share + back * (FULL - share) + FULL / 2) / FULL) << shift
    };
    channel(16) | channel(8) | channel(0)
}
