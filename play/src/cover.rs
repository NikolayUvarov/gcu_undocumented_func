//! The cover in a file's tags on play's screen (268-APP-0264): a JPEG or PNG shrunk as its rows come, so that a large one
//! is never held whole, and drawn with the quarter blocks (U+2580 to U+259F), four dots of two colours in a cell. No
//! system calls: tested on the host by tests/play_host.rs.
use alloc::vec::Vec;
use mind::{jpegdec, png};

/// The longest side kept, in dots: twice what the largest cover on the screen has.
const SIDE: usize = 128;
/// The widest or tallest picture read.
const LIMIT: usize = 4096;
/// Pixels decoded between two calls of `between`.
const PART: usize = 1 << 16;

pub struct Cover {
    /// "JPEG" or "PNG", and the size it is stored at.
    pub kind: &'static str, pub stored: (usize, usize),
    width: usize, height: usize, dots: Vec<u32>,
}

/// The block for each choice of the dots (1 the upper left, 2 the upper right, 4 the lower left, 8 the lower right).
const BLOCKS: [char; 8] = [' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛'];

fn channels(p: u32) -> [u32; 3] { [p >> 16 & 255, p >> 8 & 255, p & 255] }

/// Sums of a colour's channels, and how many pixels are in them.
#[derive(Clone, Copy, Default)]
struct Sum { channels: [u32; 3], count: u32 }

impl Sum {
    fn add(&mut self, p: u32) { for (sum, c) in self.channels.iter_mut().zip(channels(p)) { *sum += c; } self.count += 1; }
    fn mean(&self) -> u32 { self.channels.iter().fold(0, |p, &sum| p << 8 | (sum + self.count / 2) / self.count.max(1)) }
}

impl Cover {
    /// `between` is called every `PART` pixels: a large picture takes longer than the sound that is queued.
    pub fn decode(data: &[u8], between: &mut dyn FnMut()) -> Result<Self, &'static str> {
        let (kind, stored) = if let Some(size) = png::size(data) { ("PNG", size) } else if let Some(size) = jpegdec::size(data) { ("JPEG", size) } else { return Err("neither a JPEG nor a PNG") };
        let (w, h) = stored;
        if w == 0 || h == 0 || w > LIMIT || h > LIMIT { return Err("too large a picture, or an empty one"); }
        // Shrunk to SIDE on its longer side, never enlarged.
        let longest = w.max(h).max(SIDE);
        let (width, height) = ((w * SIDE / longest).max(1), (h * SIDE / longest).max(1));
        let columns: Vec<usize> = (0..w).map(|x| x * width / w).collect();
        let (mut sums, mut dots, mut decoded) = (alloc::vec![Sum::default(); width], Vec::with_capacity(width * height), 0);
        let mut row = |y: usize, row: &[u32]| {
            for (&column, &p) in columns.iter().zip(row) { sums[column].add(p); }
            // The last row of a row of dots.
            if (y + 1) * height / h > y * height / h {
                dots.extend(sums.iter().map(Sum::mean));
                sums.fill(Sum::default());
            }
            decoded += w;
            if decoded >= PART { decoded = 0; between(); }
        };
        if kind == "PNG" { png::decode(data, 0, LIMIT, &mut row)?; } else { jpegdec::decode(data, LIMIT, &mut row)?; }
        if dots.len() != width * height { return Err("a picture of fewer rows than it says"); }
        Ok(Self { kind, stored, width, height, dots })
    }

    /// The cells it takes in at most `cols` by `rows`, its shape kept: a cell is twice as tall as wide.
    pub fn fit(&self, cols: usize, rows: usize) -> (usize, usize) { fit(self.stored, cols, rows) }

    /// The cells of a picture `cols` by `rows`, in order: the character, its colour and the ground's.
    pub fn cells(&self, cols: usize, rows: usize) -> impl Iterator<Item = (usize, usize, char, u32, u32)> + '_ {
        // The mean of the dots kept that fall in a dot shown, one of them at least.
        let dot = move |x: usize, y: usize| {
            let span = |at: usize, of: usize, side: usize| { let from = at * side / of; from..((at + 1) * side / of).max(from + 1) };
            let mut sum = Sum::default();
            for y in span(y, rows * 2, self.height) { for x in span(x, cols * 2, self.width) { sum.add(self.dots[y * self.width + x]); } }
            sum.mean()
        };
        (0..rows).flat_map(move |y| (0..cols).map(move |x| {
            let (ch, fg, bg) = block([dot(x * 2, y * 2), dot(x * 2 + 1, y * 2), dot(x * 2, y * 2 + 1), dot(x * 2 + 1, y * 2 + 1)]);
            (x, y, ch, fg, bg)
        }))
    }
}

/// The cells a picture of size (`w`, `h`) takes in at most `cols` by `rows`.
pub fn fit((w, h): (usize, usize), cols: usize, rows: usize) -> (usize, usize) {
    if w == 0 || h == 0 { return (0, 0); }
    let rows = rows.min(cols * h / (2 * w));
    if rows == 0 { (0, 0) } else { (((2 * rows * w + h / 2) / h).max(1), rows) }
}

/// The block and the two colours nearest to four dots: of the eight ways to part them, the one whose dots differ least from
/// their part's mean.
pub fn block(dots: [u32; 4]) -> (char, u32, u32) {
    let mut best = (u32::MAX, ' ', 0, 0);
    for (mask, ch) in BLOCKS.into_iter().enumerate() {
        let mut parts = [Sum::default(); 2];
        for (i, &p) in dots.iter().enumerate() { parts[mask >> i & 1].add(p); }
        let (bg, fg) = (parts[0].mean(), if mask == 0 { parts[0].mean() } else { parts[1].mean() });
        let error = dots.iter().enumerate().map(|(i, &p)| channels(p).into_iter().zip(channels(if mask >> i & 1 == 1 { fg } else { bg })).map(|(a, b)| a.abs_diff(b).pow(2)).sum::<u32>()).sum();
        if error < best.0 { best = (error, ch, fg, bg); }
    }
    (best.1, best.2, best.3)
}
