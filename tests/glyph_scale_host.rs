//! Host tests of an 8 × 16 glyph over a larger cell by coverage (common/glyph_scale.rs, 100005-KRN-0391): the weights
//! along an axis, every stroke of the font as heavy as its neighbours at 150 %, whole multiples exact, and the mix.
#[allow(dead_code)]
#[path = "../common/font16.rs"]
mod font16;
#[allow(dead_code)]
#[path = "../common/glyph_scale.rs"]
mod glyph_scale;

use glyph_scale::{coverage, mix, weights, FULL};

fn axis(cells: usize, font: usize) -> Vec<(u8, u8, u8)> {
    let mut out = vec![(0, 0, 0); cells];
    weights(cells, font, &mut out);
    out
}

// The weight each font pixel gets over all the cell pixels.
fn per_font_pixel(cells: usize, font: usize) -> Vec<u32> {
    let mut total = vec![0u32; font + 1];
    for (first, a, b) in axis(cells, font) {
        total[first as usize] += a as u32;
        total[first as usize + 1] += b as u32;
    }
    total
}

#[test]
fn each_cell_pixel_weighs_one_font_pixel_width() {
    for (cells, font) in [(12, 8), (24, 16), (10, 8), (20, 16), (9, 8), (63, 8), (127, 16), (8, 8), (16, 16)] {
        for (first, a, b) in axis(cells, font) {
            assert_eq!(a as usize + b as usize, font, "{cells}/{font}");
            assert!((first as usize) < font, "{cells}/{font}");
            assert!(b == 0 || (first as usize) + 1 < font, "{cells}/{font}: a weight past the font's last pixel");
        }
    }
}

#[test]
fn every_font_pixel_weighs_the_same() {
    // A one-pixel stroke anywhere in the font comes out as heavy as any other: the reason for the change.
    for (cells, font) in [(12, 8), (24, 16), (10, 8), (20, 16), (40, 16), (36, 8)] {
        let total = per_font_pixel(cells, font);
        assert!(total[..font].iter().all(|&t| t == cells as u32), "{cells}/{font}: {total:?}");
        assert_eq!(total[font], 0);
    }
}

#[test]
fn a_stroke_at_150_percent_has_the_same_ink_in_every_column() {
    // A vertical stroke of one font column, at each of the 8 columns: the same total coverage at 12 × 24.
    let (cols, rows) = (axis(12, 8), axis(24, 16));
    let mut inks = Vec::new();
    for column in 0..8 {
        let glyph = [0x80u8 >> column; 16];
        inks.push(cols.iter().flat_map(|&c| rows.iter().map(move |&r| (c, r))).map(|(c, r)| coverage(&glyph, c, r)).sum::<u32>());
    }
    assert!(inks.iter().all(|&ink| ink == inks[0]), "{inks:?}");
    assert_eq!(inks[0], 12 * 24 * FULL / 8);
}

#[test]
fn whole_multiples_are_exact_copies() {
    for (width, height) in [(16, 32), (24, 48), (8, 32)] {
        let (cols, rows) = (axis(width, 8), axis(height, 16));
        for ch in ['A', 'g', 'W', '#', 'ж'] {
            let glyph = *font16::glyph(ch);
            for (py, &r) in rows.iter().enumerate() {
                for (px, &c) in cols.iter().enumerate() {
                    let lit = glyph[py * 16 / height] & (0x80 >> (px * 8 / width)) != 0;
                    assert_eq!(coverage(&glyph, c, r), if lit { FULL } else { 0 }, "{ch} {width}x{height} at {px},{py}");
                }
            }
        }
    }
}

#[test]
fn a_full_glyph_covers_every_pixel_and_an_empty_one_none() {
    let (cols, rows) = (axis(12, 8), axis(24, 16));
    for (&c, &r) in cols.iter().zip(rows.iter()) {
        assert_eq!(coverage(&[0xFF; 16], c, r), FULL);
        assert_eq!(coverage(&[0; 16], c, r), 0);
    }
}

#[test]
fn the_mix_by_channel() {
    assert_eq!(mix(0x00FF_FFFF, 0, FULL), 0x00FF_FFFF);
    assert_eq!(mix(0x00FF_FFFF, 0x0012_3456, 0), 0x0012_3456);
    assert_eq!(mix(0x00FF_8000, 0x0000_0080, FULL / 2), 0x0080_4040);
    assert_eq!(mix(0x00C8_6432, 0x0000_0000, FULL / 4), 0x0032_190D);
}

#[test]
fn the_pixels_qemu_smoke_reads_at_150_percent_are_pure() {
    // tests/qemu_smoke.py's screen_text reads font pixel c at cell pixel ceil(c × 12 / 8) (and rows alike): each lies
    // wholly inside that font pixel, so it keeps the letter's or the background's own colour.
    for (cells, font) in [(12, 8), (24, 16)] {
        let axis = axis(cells, font);
        for c in 0..font {
            let (first, a, b) = axis[(c * cells).div_ceil(font)];
            assert_eq!((first as usize, a as usize, b), (c, font, 0), "{cells}/{font} at {c}");
        }
    }
}
