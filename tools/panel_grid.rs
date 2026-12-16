//! Full physical screen probe for phone bring-up (100005-MOB-0077). Coordinates are zero-based pixels.
use alloc::format;

pub const PITCH: [usize; 3] = [24, 12, 6];
pub const PAGES: usize = 4 + 2 * PITCH.len();
pub const RGB_CMY: [u32; 6] = [0xff0000, 0x00ff00, 0x0000ff, 0x00ffff, 0xff00ff, 0xffff00];
pub const STEP_MS: usize = 8_000;
pub const WHITE: u32 = 0xffffff;
const DARK: u32 = 0x081522;
const CYAN: u32 = 0x41e1ff;
const GOLD: u32 = 0xffc063;
const FRAMES: [usize; 11] = [0, 4, 8, 12, 16, 24, 32, 40, 48, 64, 80];

#[derive(Clone, Copy)]
pub struct Probe {
    start: usize,
    page: usize,
    pressed: bool,
    discard: bool,
    manual: bool,
}

impl Probe {
    pub fn new(now: usize, pressed: bool) -> Self {
        Self { start: now, page: 0, pressed, discard: pressed, manual: false }
    }

    // Two unattended passes, or a minute from the last manual change.
    pub fn page(&self, now: usize) -> Option<usize> {
        let elapsed = now.saturating_sub(self.start);
        if self.manual {
            (elapsed < 60_000).then_some(self.page)
        } else {
            (elapsed < 2 * PAGES * STEP_MS).then_some(elapsed / STEP_MS % PAGES)
        }
    }

    pub fn next(&mut self, now: usize) -> bool {
        let Some(page) = self.page(now) else { return false };
        if page + 1 == PAGES { return false; }
        self.page = page + 1;
        self.manual = true;
        self.start = now;
        true
    }

    // Advance on a complete tap. Ignore the release of the key that opened the probe.
    pub fn touch(&mut self, now: usize, down: bool) -> bool {
        let was = core::mem::replace(&mut self.pressed, down);
        if !was || down { return true; }
        core::mem::take(&mut self.discard) || self.next(now)
    }
}

// A known tick on the frame is useful even if glass covers the end of the line.
pub fn colour(page: usize, w: usize, h: usize, x: usize, y: usize) -> u32 {
    if x >= w || y >= h { return 0; }
    let dx = x.min(w - x - 1);
    let dy = y.min(h - y - 1);
    let edge = dx.min(dy);
    if edge == 0 { return WHITE; }
    // Each pair lights every square exactly once. No smoothing and no unmeasurable partial padding.
    if page >= 4 {
        let Some(&pitch) = PITCH.get((page - 4) / 2) else { return 0 };
        let (col, row) = (x / pitch, y / pitch);
        if (col ^ row ^ page) & 1 != 0 { return 0; }
        return RGB_CMY[(col / 2 + 2 * (row / 2) + 3 * (row % 2)) % 6];
    }
    if page == 0 {
        if let Ok(i) = FRAMES.binary_search(&edge) {
            return [WHITE, CYAN, GOLD][i % 3];
        }
        return DARK;
    }
    // A broad lit margin distinguishes a physical mask from a gap between grid lines.
    if page == 3 { return if edge < 96 { 0xdceaf4 } else { DARK }; }
    let (step, phase) = if page == 1 { (16, 0) } else { (8, 4) };
    let (a, b) = ((x % 64 + 64 - phase) % 64, (y % 64 + 64 - phase) % 64);
    if a < 2 || b < 2 { return if page == 1 { CYAN } else { GOLD }; }
    if a % step == 0 || b % step == 0 { return if edge < 96 { WHITE } else { 0x486172 }; }
    DARK
}

// Draw into a native surface without any knowledge of the cutout, desktop grid, DPI or font scale.
pub fn draw(page: usize, w: usize, h: usize, mut pixel: impl FnMut(usize, usize, u32), mut text: impl FnMut(usize, usize, &str)) {
    for y in 0..h {
        for x in 0..w { pixel(x, y, colour(page, w, h, x, y)); }
    }
    if w < 320 || h < 320 || page >= PAGES { return; }
    let squares;
    let label = if page < 4 { ["FRAMES  0 4 8 12 16 24 32 40 48 64 80", "GRID 16 PX   MAJOR 64   ORIGIN 0,0",
                 "GRID 8 PX   MAJOR 64   ORIGIN 4,4", "LIT EDGE 96 PX   OUTER LINE 1 PX"][page] } else {
        squares = format!("RGBCMY    {} PX    PHASE {}", PITCH[(page - 4) / 2], if page % 2 == 0 { "A" } else { "B" });
        &squares
    };
    let line = |s: &str| (w - 8 * s.len()) / 2;
    let title = format!("{} x {}    {}/{}", w, h, page + 1, PAGES);
    let hint = if page + 1 == PAGES { "TAP TO FINISH   ESC TO EXIT" } else { "TAP FOR NEXT   ESC TO EXIT" };
    let cy = h / 2;
    // Four asymmetric fiducials and numbered rulers, inside the bright strip.
    if w >= 480 && h >= 480 {
        // Keep rulers off the outer 96 pixels, including on the smallest panels with markers.
        let phase = if page == 2 { 4 } else { 0 };
        for x in (128 + phase..w - 112).step_by(64) {
            for y in [104, h - 120] { let n = format!("{x}"); text(x - n.len() * 4, y, &n); }
        }
        for y in (128 + phase..h - 112).step_by(64) {
            if y.abs_diff(cy) > 54 {
                for x in [101, w - 138] { text(x, y - 8, &format!("{y}")); }
            }
        }
        for (i, (cx, cy)) in [(80,80),(w-81,80),(w-81,h-81),(80,h-81)].into_iter().enumerate() {
            for y in cy - 13..=cy + 13 {
                for x in cx - 13..=cx + 13 {
                    let d = x.abs_diff(cx).max(y.abs_diff(cy));
                    let bright = (7..=10).contains(&d) || d <= 2;
                    pixel(x, y, if bright { WHITE } else { 0 });
                }
            }
            let dir = if cx < w / 2 { 1isize } else { -1 };
            for dot in 0..=i {
                let mid = cx.wrapping_add_signed(dir * (20 + dot as isize * 8));
                for y in cy-2..=cy+2 { for x in mid-2..=mid+2 { pixel(x, y, GOLD); } }
            }
        }
    }
    for (row, s) in [(cy - 30, title.as_str()), (cy - 8, label), (cy + 14, hint)] {
        text(line(s), row, s);
    }
}
