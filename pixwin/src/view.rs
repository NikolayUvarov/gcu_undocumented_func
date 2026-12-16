//! pixwin's parts that need no system (205-APP-0194): its options, the synthetic source's picture and clock, where a
//! frame goes in a view, the marker and the pace of the view's refreshes. tests/pixwin_host.rs builds this file.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The largest view: a pixel window's surface holds at most this (`mind::window::MAX_PIXELS`).
pub const MAX_SIZE: (usize, usize) = (1920, 1200);
pub const MIN_SIZE: usize = 16;
/// An arrow moves the marker this many pixels.
pub const STEP: usize = 8;
/// wm gives a pointer's position in a window as the cell of its grid under it (`mind::window::pointer_at`), whatever the
/// window's kind: 8 × 16 pixels at a scale of 100 %. The marker goes to that cell's middle.
pub const CELL: (usize, usize) = (8, 16);
/// The synthetic source's bars, left to right, and the view's colour around the picture.
pub const BARS: [u32; 4] = [0xE0_40_40, 0x40_C0_40, 0x40_60_E0, 0xE0_C0_40];
pub const BACKGROUND: u32 = 0x10_14_18;
pub const MARKER: (u32, u32) = (0xFF_FF_FF, 0x00_00_00);
/// The bars move this many pixels a frame.
pub const SHIFT: usize = 4;

pub const USAGE: &str = "usage: pixwin [-r refreshes/s] [-z WxH] [-f frames/s] [-s | -c n] [-o seconds]";

/// Where the picture comes from: a camera when one was lent (the first unless -c names another), or the synthetic source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Auto, Synthetic, Camera(u8) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// At most this many refreshes of the view a second.
    pub rate: u32,
    /// The source's frame size, which is the view's first size too.
    pub size: (usize, usize),
    /// The source's frames a second (None: 25 for the synthetic source, 10 for a camera).
    pub frames: Option<u32>,
    pub source: Source,
    /// A view the window manager closed opens again after this many seconds while the source goes on (None: closing the
    /// view ends the program).
    pub reopen: Option<u32>,
}

pub fn options(args: &str) -> Result<Options, String> {
    let mut o = Options { rate: 10, size: (320, 240), frames: None, source: Source::Auto, reopen: None };
    let mut words = args.split_whitespace();
    let usage = || String::from(USAGE);
    let number = |word: Option<&str>, low: u32, high: u32| word.and_then(|w| w.parse::<u32>().ok()).filter(|n| (low..=high).contains(n)).ok_or_else(usage);
    while let Some(word) = words.next() {
        match word {
            "-r" => o.rate = number(words.next(), 1, 60)?,
            "-f" => o.frames = Some(number(words.next(), 1, 60)?),
            "-o" => o.reopen = Some(number(words.next(), 1, 3600)?),
            "-s" => o.source = Source::Synthetic,
            "-c" => o.source = Source::Camera(number(words.next(), 0, 255)? as u8),
            "-z" => {
                let (w, h) = words.next().and_then(|s| s.split_once(['x', 'X'])).ok_or_else(usage)?;
                let (w, h) = (w.parse::<usize>().map_err(|_| usage())?, h.parse::<usize>().map_err(|_| usage())?);
                if !(MIN_SIZE..=MAX_SIZE.0).contains(&w) || !(MIN_SIZE..=MAX_SIZE.1).contains(&h) {
                    return Err(format!("-z: from {MIN_SIZE}x{MIN_SIZE} to {}x{}", MAX_SIZE.0, MAX_SIZE.1));
                }
                o.size = (w, h);
            }
            _ => return Err(usage()),
        }
    }
    Ok(o)
}

/// Frame `n` of the synthetic source: four bars moving right, and under them the frame's number in 32 cells, white for
/// a 1, so that a look at the picture tells one frame from the next.
pub fn synthetic(n: u64, width: usize, height: usize, out: &mut [u32]) {
    let counter = (height / 8).clamp(1, 16);
    let shift = (n as usize).wrapping_mul(SHIFT) % width;
    for y in 0..height {
        let row = &mut out[y * width..(y + 1) * width];
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = if y + counter < height { BARS[(x + width - shift) % width * BARS.len() / width] }
                     else if n >> (31 - x * 32 / width) & 1 == 1 { 0xFF_FF_FF } else { 0 };
        }
    }
}

/// The synthetic source's clock: frame n is due at `start` + n periods, whatever the view does.
#[derive(Clone, Copy, Debug)]
pub struct Ticks { pub start: u64, pub period: u64 }

impl Ticks {
    pub fn new(start: u64, rate: u32) -> Self { Self { start, period: 1_000_000_000 / rate.max(1) as u64 } }
    /// The frame due at `now`.
    pub fn number(&self, now: u64) -> u64 { now.saturating_sub(self.start) / self.period }
    /// When the frame after `now`'s is due.
    pub fn next_at(&self, now: u64) -> u64 { self.start + (self.number(now) + 1) * self.period }
}

/// Where a source frame goes in a view: scaled to fit it whole, its aspect kept, in the middle; the source column of
/// each pixel across and the source row of each pixel down (the nearest one, so at its own size a frame is copied).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fit { pub x: usize, pub y: usize, pub columns: Vec<usize>, pub rows: Vec<usize> }

pub fn fit(view: (usize, usize), source: (usize, usize)) -> Fit {
    let (vw, vh, sw, sh) = (view.0.max(1), view.1.max(1), source.0.max(1), source.1.max(1));
    let (w, h) = if vw * sh <= vh * sw { (vw, (vw * sh / sw).max(1)) } else { ((vh * sw / sh).max(1), vh) };
    Fit { x: (vw - w) / 2, y: (vh - h) / 2, columns: (0..w).map(|x| x * sw / w).collect(), rows: (0..h).map(|y| y * sh / h).collect() }
}

/// The view's pixels (`view.0` a row): the frame at its place, the background around it and the marker over it.
pub fn draw(out: &mut [u32], view: (usize, usize), fit: &Fit, frame: &[u32], source_width: usize, marker: (usize, usize)) {
    let (width, height) = view;
    let (x1, y1) = (fit.x + fit.columns.len(), fit.y + fit.rows.len());
    for y in 0..height {
        let row = &mut out[y * width..(y + 1) * width];
        if y < fit.y || y >= y1 { row.fill(BACKGROUND); continue; }
        row[..fit.x].fill(BACKGROUND);
        row[x1..].fill(BACKGROUND);
        let line = &frame[fit.rows[y - fit.y] * source_width..];
        for (pixel, &column) in row[fit.x..x1].iter_mut().zip(&fit.columns) { *pixel = line[column]; }
    }
    // A cross: a white line a pixel wide in a black one three wide, so it shows on any picture.
    let (mx, my) = marker;
    let mut put = |x: usize, y: usize, colour: u32| if x < width && y < height { out[y * width + x] = colour; };
    for (arm, colour, thick) in [(9usize, MARKER.1, 1usize), (8, MARKER.0, 0)] {
        for d in 0..=2 * arm {
            for t in 0..=2 * thick {
                let along = (mx + d).wrapping_sub(arm);
                let across = (my + t).wrapping_sub(thick);
                put(along, across, colour);
                put((mx + t).wrapping_sub(thick), (my + d).wrapping_sub(arm), colour);
            }
        }
    }
}

/// The marker: a point of the view that arrows move and a click puts down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker { pub x: usize, pub y: usize }

impl Marker {
    pub fn centre(view: (usize, usize)) -> Self { Self { x: view.0 / 2, y: view.1 / 2 } }
    /// Moved by (dx, dy) steps, kept inside the view; whether it moved.
    pub fn step(&mut self, dx: isize, dy: isize, view: (usize, usize)) -> bool {
        let to = |at: usize, d: isize, size: usize| (at as isize + d * STEP as isize).clamp(0, size.max(1) as isize - 1) as usize;
        let before = *self;
        (self.x, self.y) = (to(self.x, dx, view.0), to(self.y, dy, view.1));
        *self != before
    }
    /// Put at the middle of the cell wm names, inside the view; whether it moved.
    pub fn at_cell(&mut self, cell: (usize, usize), view: (usize, usize)) -> bool {
        let before = *self;
        self.x = (cell.0 * CELL.0 + CELL.0 / 2).min(view.0.max(1) - 1);
        self.y = (cell.1 * CELL.1 + CELL.1 / 2).min(view.1.max(1) - 1);
        *self != before
    }
    /// The view took another size: the marker keeps its share of it.
    pub fn resized(&mut self, from: (usize, usize), to: (usize, usize)) {
        self.x = (self.x * to.0 / from.0.max(1)).min(to.0.max(1) - 1);
        self.y = (self.y * to.1 / from.1.max(1)).min(to.1.max(1) - 1);
    }
}

/// When the view is drawn: only after something changed, and at most `rate` times a second.
#[derive(Clone, Copy, Debug)]
pub struct Pace { period: u64, last: Option<u64>, changed: bool, fresh: bool, pub refreshes: u64 }

impl Pace {
    pub fn new(rate: u32) -> Self { Self { period: 1_000_000_000 / rate.max(1) as u64, last: None, changed: false, fresh: false, refreshes: 0 } }
    /// The view changed: its size, its marker or its state.
    pub fn change(&mut self) { self.changed = true; }
    /// The source has a new frame.
    pub fn fresh(&mut self) { self.fresh = true; }
    /// Paused: a new frame waiting to be drawn is not drawn, since the picture stays as it was; the view's own changes still are.
    pub fn pause(&mut self) { self.fresh = false; }
    /// Nanoseconds until the next refresh is due: None while nothing changed, 0 when it is due now.
    pub fn due_in(&self, now: u64) -> Option<u64> {
        if !self.changed && !self.fresh { return None; }
        Some(self.last.map_or(0, |last| (last + self.period).saturating_sub(now)))
    }
    pub fn drawn(&mut self, now: u64) { (self.last, self.changed, self.fresh) = (Some(now), false, false); self.refreshes += 1; }
}
