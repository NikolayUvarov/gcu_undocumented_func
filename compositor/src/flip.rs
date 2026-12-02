// The flip's bookkeeping (display.wit 1.6, 100004-KRN-0323, for DRV's 100004-DRV-0125): a driver scans the first screen
// from buffers it flips at vertical blank, buffer 0 the boot framebuffer and 1.. in the region init lends both. Each
// buffer keeps the rows' columns changed since it was last drawn; the compositor draws only the buffer after the one
// shown, which the driver does not hold, and hands it over. No memory but the damage table is touched here.

/// Buffers at most: the boot framebuffer's and three of the region's.
pub const BUFFERS_MAX: usize = 4;
/// A row with nothing to draw: its first column past its last.
pub const NONE: [u32; 2] = [u32::MAX, 0];

/// Which buffers there are, which the DE scans, which the last answer handed over, the frames counted and the one each
/// buffer holds.
pub struct Book { pub count: usize, pub shown: usize, pub handed: Option<usize>, pub height: usize, frame: u64, held: [u64; BUFFERS_MAX] }

impl Book {
    /// `count` buffers of `height` rows, `damage` a table of `count * height` spans: buffer 0 holds the frame, the
    /// others nothing yet, so all of each is to draw.
    pub fn new(count: usize, width: usize, height: usize, damage: &mut [[u32; 2]]) -> Book {
        for b in 0..count {
            for y in 0..height { damage[b * height + y] = if b == 0 { NONE } else { [0, width as u32 - 1] }; }
        }
        Book { count, shown: 0, handed: None, height, frame: 0, held: [0; BUFFERS_MAX] }
    }
    /// What changed in each row, added to every buffer's damage.
    pub fn add(&mut self, damage: &mut [[u32; 2]], spans: impl Fn(usize) -> [u32; 2]) {
        let mut changed = false;
        for y in 0..self.height {
            let [first, last] = spans(y);
            if first > last { continue; }
            changed = true;
            for b in 0..self.count {
                let d = &mut damage[b * self.height + y];
                *d = [d[0].min(first), d[1].max(last)];
            }
        }
        if changed { self.frame += 1; }
    }
    /// A rectangle (columns x0..=x1 of rows y0..=y1) added to every buffer's damage: the marks' corner.
    pub fn add_box(&mut self, damage: &mut [[u32; 2]], (x0, y0, x1, y1): (u32, usize, u32, usize)) {
        self.add(damage, |y| if y >= y0 && y <= y1 { [x0, x1] } else { NONE });
    }
    /// The driver scans `shown` now and holds nothing else; false for a buffer past the count.
    pub fn shown(&mut self, shown: usize) -> bool {
        if shown >= self.count { return false; }
        self.shown = shown;
        self.handed = None;
        true
    }
    /// The buffer to draw next: the one after the shown, unless the driver holds it.
    pub fn next(&self) -> Option<usize> {
        let next = (self.shown + 1) % self.count;
        (self.count > 1 && Some(next) != self.handed).then_some(next)
    }
    /// Whether a frame came since the one the DE scans: then the next buffer is drawn, with its own damage.
    pub fn pending(&self) -> bool { self.frame > self.held[self.shown] }
    /// Buffer `b` drawn with the latest frame and handed over: its damage cleared.
    pub fn drawn(&mut self, damage: &mut [[u32; 2]], b: usize) {
        for d in &mut damage[b * self.height..(b + 1) * self.height] { *d = NONE; }
        self.held[b] = self.frame;
        self.handed = Some(b);
    }
    /// Buffer `b`'s damage, for drawing it.
    pub fn damage_of<'a>(&self, damage: &'a [[u32; 2]], b: usize) -> &'a [[u32; 2]] { &damage[b * self.height..(b + 1) * self.height] }
}

/// Whether a driver's buffers fit: the first screen's shape, `count` of them in a region of `region` bytes.
pub fn fits(count: u8, width: u32, height: u32, pitch: u32, screen: (usize, usize, usize), region: usize) -> bool {
    let (w, h, stride) = screen;
    count >= 1 && count as usize + 1 <= BUFFERS_MAX && width as usize == w && height as usize == h && pitch as usize == stride * 4
        && (count as usize).checked_mul(pitch as usize * height as usize).is_some_and(|bytes| bytes <= region)
}
