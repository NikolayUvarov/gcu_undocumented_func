// A row of the task's screen copied into the shadow where it differs (000-KRN-0381): compared a u64 (two pixels) at a
// time, and four pixels a step while nothing differs, so a held task waits for far fewer reads and branches than the
// 4.95 million pixel-wise steps at 3440x1440 (MOB's A733). No `mind` here: tests/compositor_compare_host.rs includes it.

/// Copies the row's `width` pixels from `screen` into `shadow` where they differ, all of them unless `valid`; the first
/// and last column changed, or `[width, 0]` when none did. `screen` and `shadow` share their alignment (both page-aligned
/// buffers at the same index); the task's pixels are read volatile, since a forced copy runs while it draws.
pub unsafe fn copy_row(screen: *const u32, shadow: *mut u32, width: usize, valid: bool) -> [u32; 2] {
    let mut span = [width as u32, 0];
    let mark = |x: usize, span: &mut [u32; 2]| *span = [span[0].min(x as u32), x as u32];
    // Two pixels: x and x + 1, the low and high halves of a little-endian u64.
    let pair = |x: usize, a: u64, b: u64, span: &mut [u32; 2]| {
        if !valid || a != b {
            core::ptr::write(shadow.add(x) as *mut u64, a);
            if !valid || a as u32 != b as u32 { mark(x, span); }
            if !valid || a >> 32 != b >> 32 { mark(x + 1, span); }
        }
    };
    let word = |x: usize| (core::ptr::read_volatile(screen.add(x) as *const u64), core::ptr::read(shadow.add(x) as *const u64));
    let one = |x: usize, span: &mut [u32; 2]| {
        let pixel = core::ptr::read_volatile(screen.add(x));
        if !valid || pixel != core::ptr::read(shadow.add(x)) { core::ptr::write(shadow.add(x), pixel); mark(x, span); }
    };
    let mut x = 0;
    if width > 0 && (screen as usize) % 8 != 0 { one(0, &mut span); x = 1; }
    while x + 4 <= width {
        let ((a0, b0), (a1, b1)) = (word(x), word(x + 2));
        if !valid || a0 != b0 || a1 != b1 { pair(x, a0, b0, &mut span); pair(x + 2, a1, b1, &mut span); }
        x += 4;
    }
    if x + 2 <= width { let (a, b) = word(x); pair(x, a, b, &mut span); x += 2; }
    if x < width { one(x, &mut span); }
    span
}
