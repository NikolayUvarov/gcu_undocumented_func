//! Host tests of the compositor's row copy (compositor/src/compare.rs, 000-KRN-0381): compared a u64 at a time, it finds
//! the same changed columns and leaves the same shadow as a pixel-wise copy, at odd widths, an odd start and with no
//! valid shadow.
#[path = "../compositor/src/compare.rs"]
mod compare;

// The pixel-wise copy the compositor made before (000-KRN-0186's loop).
fn pixelwise(screen: &[u32], shadow: &mut [u32], valid: bool) -> [u32; 2] {
    let mut span = [screen.len() as u32, 0];
    for x in 0..screen.len() {
        if !valid || screen[x] != shadow[x] { shadow[x] = screen[x]; span = [span[0].min(x as u32), x as u32]; }
    }
    span
}

// A small xorshift, so the cases are the same on every run.
struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } }

#[test]
fn the_word_wise_copy_matches_the_pixel_wise_one() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for case in 0..4000 {
        let width = (rng.next() % 70) as usize;
        let start = (rng.next() % 2) as usize; // an odd start: the row's first pixel not 8-byte aligned
        let valid = case % 7 != 0;
        // Backing stores of u64, so index 0 is 8-byte aligned and `start` decides the row's alignment.
        let mut screen_store = vec![0u64; (width + start + 1) / 2 + 1];
        let mut shadow_store = vec![0u64; (width + start + 1) / 2 + 1];
        let screen = unsafe { core::slice::from_raw_parts_mut((screen_store.as_mut_ptr() as *mut u32).add(start), width) };
        let shadow = unsafe { core::slice::from_raw_parts_mut((shadow_store.as_mut_ptr() as *mut u32).add(start), width) };
        for x in 0..width { shadow[x] = rng.next() as u32 & 0xFF_FFFF; screen[x] = shadow[x]; }
        // A few changed pixels, sometimes none, sometimes at the edges.
        for _ in 0..(rng.next() % 4) { if width > 0 { let x = (rng.next() as usize) % width; screen[x] ^= 1 + (rng.next() as u32 & 0xFF); } }
        if width > 0 && case % 5 == 0 { screen[0] ^= 0x10; }
        if width > 0 && case % 11 == 0 { screen[width - 1] ^= 0x20; }
        let mut expected_shadow = shadow.to_vec();
        let expected = pixelwise(screen, &mut expected_shadow, valid);
        let got = unsafe { compare::copy_row(screen.as_ptr(), shadow.as_mut_ptr(), width, valid) };
        assert_eq!(got, expected, "case {case}: width {width}, start {start}, valid {valid}");
        assert_eq!(shadow, &expected_shadow[..], "case {case}: the shadow");
    }
}

#[test]
fn an_unchanged_row_reports_no_span_and_a_blank_shadow_takes_every_pixel() {
    let screen: Vec<u32> = (0..64).collect();
    let mut shadow = screen.clone();
    assert_eq!(unsafe { compare::copy_row(screen.as_ptr(), shadow.as_mut_ptr(), 64, true) }, [64, 0]);
    let mut blank = vec![0u32; 64];
    assert_eq!(unsafe { compare::copy_row(screen.as_ptr(), blank.as_mut_ptr(), 64, false) }, [0, 63]);
    assert_eq!(blank, screen);
}
