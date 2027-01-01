//! Host tests of the pictures that are lists of things to draw (libmind/src/metafile/, 000-APP-0414): EMF and WMF files that the tests
//! make themselves, what is drawn of them, and files that are cut, changed or made of anything at all.
//! Real files: `MIND_FILES=list MIND_TO=directory … --ignored` draws each as a picture there.
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../libmind/src/faces.rs"]
mod faces;
#[path = "../common/font16.rs"]
mod font16;
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/letters.rs"]
mod letters;
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[path = "metafile_files.rs"]
mod metafile_files;
#[path = "../libmind/src/moving.rs"]
mod moving;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/outline.rs"]
mod outline;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/raster.rs"]
mod raster;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }

use metafile::{open, size, How, Mark, Sheet};
use metafile_files::{told, Emf, Wmf};

const WHITE: u32 = 0xFF_FFFF;
const RED: u32 = 0xFF_0000;
const GREEN: u32 = 0x00_FF00;
const BLUE: u32 = 0x00_00FF;

/// Draws it on white, so many dots wide.
fn seen(sheet: &Sheet, wide: usize) -> (Vec<u32>, usize, usize) {
    let high = (wide as f64 * sheet.high / sheet.wide).round().max(1.0) as usize;
    let mut dots = vec![WHITE; wide * high];
    assert!(metafile::draw(sheet, &mut dots, wide, high));
    (dots, wide, high)
}
/// The colour at a place that is told in hundredths of its width and height.
fn at((dots, wide, high): &(Vec<u32>, usize, usize), x: usize, y: usize) -> u32 { dots[y * high / 100 * wide + x * wide / 100] }
fn count(dots: &[u32], rgb: u32) -> usize { dots.iter().filter(|dot| **dot == rgb).count() }

#[test]
fn a_wmf_is_drawn_as_it_says() {
    let mut all = Wmf::new();
    // Red on the left half with a wide blue line around, a green ellipse on the right, a line across.
    all.brush(0, RED).pen(1, 0, 40, BLUE).say(0x41B, &[900, 900, 100, 100]).pen(2, 5, 0, 0).brush(3, GREEN).say(0x418, &[900, 1900, 100, 1100]).pen(4, 0, 60, 0).say(0x214, &[500, 0]).say(0x213, &[500, 2000]);
    let file = all.file();
    assert_eq!(size(&file), Some((144.0, 72.0)));
    let sheet = open(&file).unwrap();
    assert!(sheet.whole);
    assert_eq!(sheet.drawn.len(), 4);
    let dots = seen(&sheet, 400);
    assert_eq!([(25, 30), (25, 70), (75, 30), (95, 85), (2, 2), (50, 50), (5, 30), (57, 12)].map(|(x, y)| at(&dots, x, y)), [RED, RED, GREEN, WHITE, WHITE, 0, BLUE, WHITE]);
    // Without that head its size is that of its window, in dots of which an inch has 96.
    assert_eq!(size(&all.bare()), Some((1500.0, 750.0)));
    // Two of these make no picture: nothing says how large it is.
    assert_eq!((size(&Wmf(Vec::new()).bare()), open(&Wmf(Vec::new()).bare())), (None, None));
    // What is unknown in it is passed by, and told.
    assert!(!open(&all.say(0x999, &[1]).file()).unwrap().whole);
}

#[test]
fn an_emf_within_a_wmf_is_what_is_drawn() {
    let own = Emf::new().bare().brush(1, GREEN).say(43, &[0, 0, 1000, 500]).file();
    let mut all = Wmf::new();
    all.brush(0, RED).say(0x41B, &[1000, 2000, 0, 0]);
    let mut with = Wmf::new();
    for (nth, part) in own.chunks(100).enumerate() {
        let mut data = vec![15, 0];
        data.extend((34 + part.len() as u16).to_le_bytes());
        data.extend(b"WMFC");
        for n in [1u32, 0x1_0000] { data.extend(n.to_le_bytes()); }
        data.extend([0; 2]);
        for n in [0u32, own.len().div_ceil(100) as u32, part.len() as u32, (own.len() - (100 * (nth + 1)).min(own.len())) as u32, own.len() as u32] { data.extend(n.to_le_bytes()); }
        data.extend(part);
        with.bytes(0x626, &data);
    }
    with.0.extend(all.0.drain(..));
    let sheet = open(&with.file()).unwrap();
    assert_eq!(at(&seen(&sheet, 200), 50, 50), GREEN);
    assert!((sheet.wide - 100.0 / 25.4 * 72.0).abs() < 0.01);
}

#[test]
fn an_emf_is_drawn_as_it_says() {
    let mut all = Emf::new();
    // A window of 200 by 100 on all of it, a triangle and a path of two squares one within the other.
    all.say(17, &[8]).say(9, &[200, 100]).say(11, &[1000, 500]).bare().brush(1, RED).polygon(&[(0, 0), (100, 0), (0, 100)]);
    all.brush(2, BLUE).say(59, &[]);
    for [left, top, right, low] in [[120, 10, 190, 90], [140, 30, 170, 70]] { all.say(27, &[left, top]).say(54, &[right, top]).say(54, &[right, low]).say(54, &[left, low]).say(61, &[]); }
    all.say(60, &[]).say(62, &[0, 0, 0, 0]);
    let sheet = open(&all.file()).unwrap();
    assert!(sheet.whole && (sheet.wide - 283.46).abs() < 0.01 && (sheet.high - 141.73).abs() < 0.01);
    // Without the record that says that it ends it is a part, also if it is cut where a record begins.
    assert!(!open(&all.file()[..all.file().len() - 20]).unwrap().whole);
    let dots = seen(&sheet, 400);
    assert_eq!([(10, 10), (40, 90), (65, 50), (77, 50), (90, 85), (98, 50)].map(|(x, y)| at(&dots, x, y)), [RED, WHITE, BLUE, WHITE, BLUE, WHITE]);
    // A world that is turned a quarter around, as letters on the side of an axis are.
    let mut turned = Emf::new();
    let data: Vec<u8> = [0f32, 1.0, -1.0, 0.0, 1000.0, 0.0].iter().flat_map(|n| n.to_le_bytes()).collect();
    turned.bare().brush(1, RED).bytes(35, &data).say(43, &[0, 0, 100, 1000]);
    let dots = seen(&open(&turned.file()).unwrap(), 200);
    assert_eq!([(50, 10), (50, 30)].map(|(x, y)| at(&dots, x, y)), [RED, WHITE]);
    // What is saved comes back; a number below nothing says how many.
    let mut kept = Emf::new();
    kept.bare().brush(1, RED).say(33, &[]).brush(2, BLUE).say(33, &[]).brush(3, GREEN).say(34, &[-2]).say(43, &[0, 0, 1000, 500]);
    assert_eq!(at(&seen(&open(&kept.file()).unwrap(), 100), 50, 50), RED);
}

#[test]
fn clips_hold_together_and_leave_holes() {
    let mut all = Emf::new();
    all.bare().brush(1, RED).say(30, &[100, 100, 900, 400]);
    // A row of dots after another is taken out of it, more of them than clips may be within one another.
    for row in 0..300 { all.say(29, &[300, 100 + row, 500 + row, 101 + row]); }
    all.say(43, &[0, 0, 1000, 500]);
    let sheet = open(&all.file()).unwrap();
    assert!(sheet.whole);
    let (dots, wide, _) = seen(&sheet, 1000);
    for y in 0..500 { for x in 0..1000 {
        let inside = (100..900).contains(&x) && (100..400).contains(&y) && !(300..400 + y).contains(&x);
        assert_eq!(dots[y * wide + x], if inside { RED } else { WHITE }, "{x} {y}");
    } }
    // One that is given up, and one that is no rectangle.
    let mut other = Emf::new();
    other.bare().brush(1, RED).say(33, &[]).say(30, &[0, 0, 10, 10]).say(34, &[-1]).say(59, &[]).say(42, &[0, 0, 1000, 500]).say(60, &[]).say(67, &[1]).say(43, &[0, 0, 1000, 500]);
    let dots = seen(&open(&other.file()).unwrap(), 200);
    assert_eq!([(50, 50), (2, 5), (98, 95)].map(|(x, y)| at(&dots, x, y)), [RED, WHITE, WHITE]);
}

#[test]
fn what_is_left_of_a_rectangle_covers_it_once() {
    let mut state = 77u64;
    let mut roll = |n: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state % n };
    for _ in 0..3000 {
        let holes: Vec<[f64; 4]> = (0..roll(7)).map(|_| { let (x, y) = (roll(14) as f64 - 2.0, roll(14) as f64 - 2.0); [x, y, x + 1.0 + roll(6) as f64, y + 1.0 + roll(6) as f64] }).collect();
        let left = metafile::left(&holes, [0.0, 0.0, 10.0, 10.0]);
        for y in 0..10 { for x in 0..10 {
            let on = |all: &[[f64; 4]]| all.iter().filter(|one| one[0] <= x as f64 && one[2] >= x as f64 + 1.0 && one[1] <= y as f64 && one[3] >= y as f64 + 1.0).count();
            assert_eq!(on(&left), usize::from(on(&holes) == 0), "{holes:?} {left:?} {x} {y}");
        } }
    }
}

#[test]
fn what_is_turned_twice_is_as_it_was() {
    const XOR: i32 = 7;
    let mut all = Emf::new();
    // A gradient drawn twice with a shape between, which is how some programs fill that shape with it.
    all.bare();
    let strips = |all: &mut Emf| for nth in 0..50 { all.brush(1, 0x10_2030 + 0x04_0000 * nth as u32).say(20, &[XOR]).polygon(&[(20 * nth, 0), (20 * nth + 20, 0), (20 * nth + 7, 500), (20 * nth - 13, 500)]); };
    strips(&mut all);
    all.say(20, &[13]).brush(2, 0).polygon(&[(200, 100), (800, 200), (500, 400)]);
    strips(&mut all);
    let sheet = open(&all.file()).unwrap();
    for wide in [100, 333, 1000] {
        let dots = seen(&sheet, wide);
        assert_eq!([(5, 5), (95, 95), (20, 80)].map(|(x, y)| at(&dots, x, y)), [WHITE; 3]);
        // All that is not the shape, whose edge is mixed with what is beside it.
        assert!(count(&dots.0, WHITE) > dots.0.len() * 80 / 100, "{wide}: {}", count(&dots.0, WHITE));
        let middle = at(&dots, 50, 50);
        assert!(middle != WHITE && middle != 0, "{middle:06x}");
    }
    assert!(sheet.drawn.iter().any(|one| matches!(one.mark, Mark::Ground { ink, .. } if ink.how == How::Turned)));
}

#[test]
fn dots_are_put_with_their_masks() {
    let place = [0, 0, 500, 500];
    // A mask that is white where nothing is drawn, and the picture: an icon as Windows draws it.
    let (mask, own) = ([WHITE, 0, 0, WHITE], [0, RED, BLUE, 0]);
    for (first, second) in [(0x88_00C6, 0xEE_0086), (0x88_00C6, 0x66_0046)] {
        let mut all = Emf::new();
        all.bare().brush(1, GREEN).say(43, &[0, 0, 1000, 500]).dots(77, first, place, (2, 2), &mask).dots(77, second, place, (2, 2), &own);
        let sheet = open(&all.file()).unwrap();
        assert!(sheet.whole && sheet.drawn.len() == 2);
        let dots = seen(&sheet, 1000);
        assert_eq!([(5, 10), (45, 10), (5, 90), (45, 90), (75, 50)].map(|(x, y)| at(&dots, x, y)), [GREEN, RED, BLUE, GREEN, GREEN], "{second:x}");
    }
    // Dots that say themselves how far they are seen through, each as dark as that leaves it.
    let mut all = Emf::new();
    all.bare().brush(1, WHITE).say(43, &[0, 0, 1000, 500]).dots(114, 0x01FF_0000, place, (2, 2), &[0xFF00_00FF, 0, 0x8080_0000, 0xFF00_FF00]);
    let dots = seen(&open(&all.file()).unwrap(), 1000);
    assert_eq!([(5, 10), (45, 10), (45, 90)].map(|(x, y)| at(&dots, x, y)), [BLUE, WHITE, GREEN]);
    let half = at(&dots, 5, 90);
    assert!(half >> 16 == 0xFF && (0x7D..=0x80).contains(&(half & 0xFF)), "{half:06x}");
}

#[test]
fn words_are_as_wide_as_the_file_says() {
    let around = |steps: &[i32], align: i32| {
        let mut all = Emf::new();
        all.say(18, &[1]).say(22, &[align]).say(24, &[told(RED) as i32]).font(1, -100, "Arial").words("nnnn", (200, 300), steps);
        let sheet = open(&all.file()).unwrap();
        assert!(sheet.whole);
        let (dots, wide, _) = seen(&sheet, 1000);
        let [mut left, mut top, mut right, mut low] = [1000, 1000, 0, 0];
        for (nth, dot) in dots.iter().enumerate() { if *dot != WHITE { let (x, y) = (nth % wide, nth / wide); (left, top, right, low) = (left.min(x), top.min(y), right.max(x), low.max(y)); } }
        assert!(count(&dots, RED) > 100);
        [left, top, right, low].map(|n| n as i32)
    };
    // Letters stand on the line, or hang from it; n is half as high as an em.
    let near = |own: [i32; 4], wanted: [i32; 4]| assert!(own.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= 12), "{own:?} {wanted:?}");
    near(around(&[56; 4], 24), [207, 247, 417, 300]);
    near(around(&[56; 4], 0), [207, 337, 417, 390]);
    // Farther from one another, and so close that they are made narrower.
    near(around(&[100; 4], 24), [207, 247, 549, 300]);
    near(around(&[40; 4], 24), [205, 247, 356, 300]);
    // Ended where they are told to be, and around it.
    near(around(&[56; 4], 24 + 2), [-17 + 5, 247, 193, 300]);
    near(around(&[56; 4], 24 + 6), [95, 247, 305, 300]);
}

#[test]
fn bitmaps_of_every_kind_are_read() {
    // One dot of each in a WMF: how many bits a dot has, the rest of the head, the palette and the rows.
    let bitmap = |bits: u16, packing: u32, colours: u32, rest: &[u8]| {
        let mut data: Vec<u8> = Vec::new();
        for n in [0x20u16, 0xCC, 0, 1, 2, 0, 0, 1000, 2000, 0, 0] { data.extend(n.to_le_bytes()); }
        for n in [40u32, 2, 1, 1 | u32::from(bits) << 16, packing, 0, 0, 0, colours, 0] { data.extend(n.to_le_bytes()); }
        data.extend(rest);
        let sheet = open(&Wmf::new().bytes(0xF43, &data).file()).unwrap();
        assert!(sheet.whole, "{bits} {packing}");
        let dots = seen(&sheet, 200);
        [at(&dots, 10, 50), at(&dots, 90, 50)]
    };
    let two = [0, 0, 0xFF, 0, 0xFF, 0, 0, 0];
    let palette = |rest: &[u8]| [&two[..], rest].concat();
    assert_eq!(bitmap(1, 0, 2, &palette(&[0x40, 0, 0, 0])), [RED, BLUE]);
    assert_eq!(bitmap(4, 0, 2, &palette(&[0x10, 0, 0, 0])), [BLUE, RED]);
    assert_eq!(bitmap(8, 0, 2, &palette(&[1, 0, 0, 0])), [BLUE, RED]);
    assert_eq!(bitmap(8, 1, 2, &palette(&[1, 1, 1, 0, 0, 1])), [BLUE, RED]);
    assert_eq!(bitmap(8, 1, 2, &palette(&[0, 3, 1, 0, 0, 0, 0, 1])), [BLUE, RED]);
    assert_eq!(bitmap(4, 2, 2, &palette(&[2, 0x10, 0, 1])), [BLUE, RED]);
    assert_eq!(bitmap(16, 0, 0, &[0x00, 0x7C, 0xE0, 0x03]), [RED, GREEN]);
    assert_eq!(bitmap(16, 3, 0, &[0, 0xF8, 0, 0, 0xE0, 7, 0, 0, 0x1F, 0, 0, 0, 0, 0xF8, 0x1F, 0]), [RED, BLUE]);
    assert_eq!(bitmap(24, 0, 0, &[0, 0, 0xFF, 0, 0xFF, 0, 0, 0]), [RED, GREEN]);
    assert_eq!(bitmap(32, 0, 0, &[0, 0, 0xFF, 0, 0xFF, 0, 0, 0]), [RED, BLUE]);
}

/// Files that are cut, and files that are changed: `MIND_ROUNDS` of them.
fn hurt(files: &[Vec<u8>], rounds: u64) {
    let seed = std::env::var("MIND_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(9u64);
    for round in 0..rounds {
        let mut state = (seed.wrapping_mul(1_000_003) + round).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut roll = |n: usize| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state >> 8) as usize % n.max(1) };
        let mut file = files[roll(files.len())].clone();
        match roll(4) {
            0 => file.truncate(roll(file.len())),
            1 => for _ in 0..1 + roll(20) { let nth = roll(file.len()); file[nth] = roll(256) as u8; },
            // Numbers that are at an end of what there is.
            2 => for _ in 0..1 + roll(8) { let nth = roll(file.len().saturating_sub(4)) & !1; if let Some(four) = file.get_mut(nth..nth + 4) { four.copy_from_slice(&[0u32, 1, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x7FFF, 0xFF7F_FFFF, 0x7F80_0000][roll(8)].to_le_bytes()); } },
            // A part of it again elsewhere.
            _ => { let (from, long) = (roll(file.len()), roll(400)); let part = file[from..(from + long).min(file.len())].to_vec(); let to = roll(file.len()); file.splice(to..to, part); }
        }
        let start = std::time::Instant::now();
        let _ = size(&file);
        let Some(sheet) = open(&file) else { continue };
        assert!(sheet.wide > 0.0 && sheet.high > 0.0 && sheet.wide.is_finite() && sheet.high.is_finite());
        let (wide, high) = (1 + roll(300), 1 + roll(300));
        let mut dots = vec![WHITE; wide * high];
        let _ = metafile::draw(&sheet, &mut dots, wide, high);
        let took = start.elapsed();
        if took.as_secs() > 4 { println!("more than 4 s: round {round}, {took:?}, {} marks", sheet.drawn.len()); }
    }
}
fn rounds(few: u64) -> u64 { std::env::var("MIND_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(few) }

#[test]
fn files_that_are_damaged_do_no_harm() {
    let mut a = Wmf::new();
    a.brush(0, RED).pen(1, 1, 40, BLUE).say(0x41B, &[900, 900, 100, 100]).say(0x418, &[900, 1900, 100, 1100]).say(0x817, &[0, 0, 500, 500, 900, 900, 100, 100]).say(0x61C, &[50, 50, 900, 900, 100, 100]).say(0x324, &[4, 0, 0, 100, 0, 100, 100, 0, 100]).say(0x538, &[2, 3, 3, 0, 0, 9, 9, 0, 9, 50, 50, 90, 90, 50, 90]);
    a.bytes(0x2FB, b"\x9C\xFF\0\0\0\0\0\0\x90\x01\0\0\0\0\0\0\0\x12Times New Roman\0").say(0x12D, &[2]).say(0x1E, &[]).say(0x416, &[500, 500, 0, 0]).say(0x415, &[100, 100, 0, 0]);
    a.bytes(0xA32, b"\x64\0\x64\0\x04\0\0\0Word\x28\0\x28\0\x28\0\x28\0").say(0x127, &[-1]).say(0x220, &[5, 5]);
    let mut b = Emf::new();
    b.say(17, &[7]).say(9, &[200, 100]).say(11, &[1000, 500]).brush(1, RED).polygon(&[(0, 0), (100, 0), (0, 100)]).say(33, &[]).say(30, &[0, 0, 100, 100]).say(29, &[10, 10, 20, 20]).say(29, &[10, 20, 30, 30]).say(26, &[3, 3]).say(59, &[]).say(42, &[0, 0, 90, 90]).say(60, &[]).say(67, &[4]);
    b.dots(77, 0x88_00C6, [0, 0, 50, 50], (2, 2), &[WHITE, 0, 0, WHITE]).dots(77, 0xEE_0086, [0, 0, 50, 50], (2, 2), &[0, RED, BLUE, 0]).dots(114, 0x01FF_0000, [0, 0, 50, 50], (2, 2), &[1, 2, 3, 4]).font(3, -30, "Courier New").words("Word \u{2211}", (20, 50), &[20; 6]);
    b.say(95, &[4, 0, 0, 0, 0, 0x1_0107, 3, 0, told(BLUE) as i32, 0, 2, 9, 4]).say(37, &[4]).say(20, &[7]).say(45, &[0, 0, 90, 90, 90, 0, 0, 90]).say(44, &[0, 0, 90, 90, 9, 9]).say(34, &[-1]);
    b.say(118, &[0, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0xFF00, 100, 100, 0xFF00, 0, 0, 1]);
    let files = [a.file(), a.bare(), b.file()];
    for file in &files { assert!(open(file).is_some_and(|sheet| sheet.drawn.len() > 5), "{:?}", open(file).map(|sheet| sheet.drawn.len())); }
    hurt(&files, rounds(3000));
    // All their beginnings.
    for file in &files { for end in 0..file.len() { let _ = open(&file[..end]); } }
}

/// Small files that want much: each record of them a large picture, a long outline that is moved, or a clip within a clip.
#[test]
fn what_small_files_may_want_has_bounds() {
    let mut runs = Wmf::new();
    let mut data: Vec<u8> = Vec::new();
    for n in [0x20u16, 0xCC, 0, 4096, 4096, 0, 0, 1000, 2000, 0, 0] { data.extend(n.to_le_bytes()); }
    for n in [40u32, 4096, 4096, 1 | 8 << 16, 1, 0, 0, 0, 1, 0, 0xFF, 1] { data.extend(n.to_le_bytes()); }
    for _ in 0..2000 { runs.bytes(0xF43, &data); }
    let mut moved = Emf::new();
    moved.bare().brush(1, 0xFF_0000).say(59, &[]);
    let long: Vec<(i16, i16)> = (0..30_000).map(|nth| ((nth * 7 % 1000) as i16, (nth * 13 % 500) as i16)).collect();
    moved.polygon(&long).say(60, &[]).say(67, &[1]);
    for _ in 0..20_000 { moved.say(26, &[1, 0]).say(43, &[0, 0, 1000, 500]); }
    let mut deep = Emf::new();
    deep.bare().brush(1, 0xFF_0000);
    for nth in 0..3000 { deep.say(59, &[]).say(42, &[nth % 90, 0, 1000, 500]).say(60, &[]).say(67, &[1]).say(43, &[0, 0, 1000, 500]); }
    let mut holes = Emf::new();
    holes.bare().brush(1, 0xFF_0000);
    for nth in 0..20_000 { holes.say(29, &[nth % 997, nth % 499, nth % 997 + 1, nth % 499 + 1]).say(43, &[0, 0, 1000, 500]); }
    for (nth, file) in [runs.file(), moved.file(), deep.file(), holes.file()].iter().enumerate() {
        let start = std::time::Instant::now();
        let sheet = open(file).unwrap();
        let read = start.elapsed();
        let mut dots = vec![WHITE; 400 * 200];
        let _ = metafile::draw(&sheet, &mut dots, 400, 200);
        println!("{nth}: {} bytes, {} marks, read in {read:?}, drawn in {:?}", file.len(), sheet.drawn.len(), start.elapsed() - read);
        assert!(!sheet.whole && start.elapsed().as_secs() < 60, "{nth}: {:?}", start.elapsed());
    }
}

/// The same with the real files of a list.
#[test]
#[ignore]
fn real_files_that_are_damaged_do_no_harm() {
    let files: Vec<Vec<u8>> = std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().filter_map(|name| std::fs::read(name).ok()).filter(|file| file.len() < 400_000).collect();
    hurt(&files, rounds(2000));
}

/// Real files as pictures, `MIND_DPI` dots an inch.
#[test]
#[ignore]
fn files_are_drawn() {
    let (list, to) = (std::env::var("MIND_FILES").unwrap(), std::env::var("MIND_TO").unwrap());
    let dpi: f64 = std::env::var("MIND_DPI").ok().and_then(|n| n.parse().ok()).unwrap_or(96.0);
    for name in std::fs::read_to_string(list).unwrap().lines() {
        let data = std::fs::read(name).unwrap();
        let start = std::time::Instant::now();
        let short = name.rsplit('/').next().unwrap();
        let Some(sheet) = metafile::open(&data) else { println!("{short} none {:?}", metafile::size(&data)); continue };
        let read = start.elapsed();
        let scale = (dpi / 72.0).min(2000.0 / sheet.wide).min(2000.0 / sheet.high);
        let (wide, high) = (((sheet.wide * scale) as usize).max(1), ((sheet.high * scale) as usize).max(1));
        let mut dots = vec![0xFF_FFFF; wide * high];
        let _ = metafile::draw(&sheet, &mut dots, wide, high);
        println!("{short} {:.1}x{:.1} {} {} {:?} {:?}", sheet.wide, sheet.high, sheet.drawn.len(), if sheet.whole { "whole" } else { "part" }, read, start.elapsed());
        let mut out = format!("P6 {wide} {high} 255\n").into_bytes();
        out.extend(dots.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]));
        std::fs::write(format!("{to}/{short}.ppm"), out).unwrap();
    }
}
