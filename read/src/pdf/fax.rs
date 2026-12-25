//! Pictures of two colours packed as a fax does (ITU-T T.4 and T.6; ISO 32000-1, 7.4.6): runs of dots alike, by themselves
//! or by where the runs of the row above end. JBIG2 packs some of its pictures so too.
use alloc::vec::Vec;

/// The codes of runs of white: of 0 to 63 dots, then of 64, 128 and so on to 1728. A 1 stands before each code.
const WHITE: [u16; 91] = [
    0x135, 0x47, 0x17, 0x18, 0x1B, 0x1C, 0x1E, 0x1F, 0x33, 0x34, 0x27, 0x28, 0x48, 0x43, 0x74, 0x75, 0x6A, 0x6B, 0xA7, 0x8C, 0x88, 0x97, 0x83, 0x84,
    0xA8, 0xAB, 0x93, 0xA4, 0x98, 0x102, 0x103, 0x11A, 0x11B, 0x112, 0x113, 0x114, 0x115, 0x116, 0x117, 0x128, 0x129, 0x12A, 0x12B, 0x12C, 0x12D,
    0x104, 0x105, 0x10A, 0x10B, 0x152, 0x153, 0x154, 0x155, 0x124, 0x125, 0x158, 0x159, 0x15A, 0x15B, 0x14A, 0x14B, 0x132, 0x133, 0x134, 0x3B, 0x32,
    0x57, 0xB7, 0x136, 0x137, 0x164, 0x165, 0x168, 0x167, 0x2CC, 0x2CD, 0x2D2, 0x2D3, 0x2D4, 0x2D5, 0x2D6, 0x2D7, 0x2D8, 0x2D9, 0x2DA, 0x2DB, 0x298,
    0x299, 0x29A, 0x58, 0x29B,
];
/// The same of black.
const BLACK: [u16; 91] = [
    0x437, 0xA, 0x7, 0x6, 0xB, 0x13, 0x12, 0x23, 0x45, 0x44, 0x84, 0x85, 0x87, 0x104, 0x107, 0x218, 0x417, 0x418, 0x408, 0x867, 0x868, 0x86C, 0x837,
    0x828, 0x817, 0x818, 0x10CA, 0x10CB, 0x10CC, 0x10CD, 0x1068, 0x1069, 0x106A, 0x106B, 0x10D2, 0x10D3, 0x10D4, 0x10D5, 0x10D6, 0x10D7, 0x106C,
    0x106D, 0x10DA, 0x10DB, 0x1054, 0x1055, 0x1056, 0x1057, 0x1064, 0x1065, 0x1052, 0x1053, 0x1024, 0x1037, 0x1038, 0x1027, 0x1028, 0x1058, 0x1059,
    0x102B, 0x102C, 0x105A, 0x1066, 0x1067, 0x40F, 0x10C8, 0x10C9, 0x105B, 0x1033, 0x1034, 0x1035, 0x206C, 0x206D, 0x204A, 0x204B, 0x204C, 0x204D,
    0x2072, 0x2073, 0x2074, 0x2075, 0x2076, 0x2077, 0x2052, 0x2053, 0x2054, 0x2055, 0x205A, 0x205B, 0x2064, 0x2065,
];
/// Runs of 1792 to 2560 dots, of both.
const LONG: [u16; 13] = [
    0x808, 0x80C, 0x80D, 0x1012, 0x1013, 0x1014, 0x1015, 0x1016, 0x1017, 0x101C, 0x101D, 0x101E, 0x101F,
];

/// The longest code.
const LOOK: usize = 13;
/// Dots in a row.
pub const WIDEST: usize = 1 << 16;

/// How it is packed, as a PDF file says it.
#[derive(Clone, Copy, Debug)]
pub struct Way { /** Below 0 each row by the one above, 0 by itself, above 0 either, as a bit tells. */ pub k: i64, pub columns: usize, /** Rows begin on whole bytes. */ pub aligned: bool, /** Each row has a mark at its end. */ pub marked: bool, /** There is a mark at the end of all. */ pub ended: bool }

pub struct Fax<'a> { data: &'a [u8], at: usize, way: Way, codes: [Vec<u16>; 2], /** Where the colour changes in the last row, the first time to black. */ pub row: Vec<u32>, flat: bool, over: bool, started: bool }

enum Step { Pass, Across, Down(i32), Bad }

impl<'a> Fax<'a> {
    pub fn new(data: &'a [u8], way: Way) -> Self {
        let codes = [&WHITE, &BLACK].map(|own| {
            let mut table = alloc::vec![0u16; 1 << LOOK];
            for (i, &code) in own.iter().chain(&LONG).enumerate() {
                let long = 15 - code.leading_zeros() as usize;
                let from = (code as usize ^ 1 << long) << (LOOK - long);
                // What a run is: its number of dots, or of 64 of them with a mark, and how long its code is.
                let run = if i < 64 { i } else { (i - 63) | 1 << 7 };
                table[from..from + (1 << (LOOK - long))].fill((run << 4 | long) as u16);
            }
            table
        });
        Self { data, at: 0, way, codes, row: Vec::new(), flat: way.k >= 0, over: false, started: false }
    }

    fn look(&self, count: usize) -> usize {
        let byte = |i: usize| self.data.get(self.at / 8 + i).copied().unwrap_or(0) as usize;
        let four = byte(0) << 24 | byte(1) << 16 | byte(2) << 8 | byte(3);
        four >> (32 - self.at % 8 - count) & ((1 << count) - 1)
    }
    fn is_over(&self) -> bool { self.at >= self.data.len() * 8 }
    fn align(&mut self) { self.at = self.at.next_multiple_of(8); }

    // The mark at the end of a row, after any number of zeros that fill it up.
    fn mark(&mut self) -> bool {
        let mut at = self.at;
        while at < self.data.len() * 8 && at - self.at < 1 << 16 {
            let byte = self.data[at / 8] as u32 & 0xFF >> (at % 8);
            if byte != 0 { at = at / 8 * 8 + byte.leading_zeros() as usize - 24; if at - self.at < 11 { return false; } self.at = at + 1; return true; }
            at = at / 8 * 8 + 8;
        }
        false
    }

    // A run of a colour; None: no such code.
    fn run(&mut self, black: bool) -> Option<usize> {
        let mut all = 0;
        loop {
            let own = self.codes[black as usize][self.look(LOOK)] as usize;
            if own == 0 || self.is_over() { return None; }
            self.at += own & 15;
            let run = own >> 4;
            if run & 1 << 7 == 0 { return Some(all + run); }
            all += (run & 0x7F) * 64;
            if all > WIDEST { return None; }
        }
    }

    fn step(&mut self) -> Step {
        let own = self.look(7);
        let (step, long) = match own {
            64.. => (Step::Down(0), 1), 48.. => (Step::Down(1), 3), 32.. => (Step::Down(-1), 3), 16.. => (Step::Across, 3), 8.. => (Step::Pass, 4),
            6.. => (Step::Down(2), 6), 4.. => (Step::Down(-2), 6), 3 => (Step::Down(3), 7), 2 => (Step::Down(-3), 7), _ => (Step::Bad, 0),
        };
        if self.is_over() { return Step::Bad; }
        self.at += long;
        step
    }

    // A row by itself; whether it is whole.
    fn alone(&mut self) -> bool {
        self.row.clear();
        let wide = self.way.columns;
        let (mut at, mut black) = (0, false);
        while at < wide {
            let Some(run) = self.run(black) else { return false };
            at = (at + run).min(wide);
            if at < wide || black { self.row.push(at as u32); } else { break; }
            black = !black;
        }
        true
    }

    // A row by the one above.
    fn below(&mut self) -> bool {
        let above = core::mem::take(&mut self.row);
        let wide = self.way.columns as i32;
        let (mut at, mut black, mut next) = (-1i32, false, 0usize);
        while at < wide {
            // The first change above, right of here, to the colour that is not ours.
            while next > 0 && above.get(next - 1).is_some_and(|&one| one as i32 > at) { next -= 1; }
            while next < above.len() && (above[next] as i32 <= at || (next % 2 == 1) != black) { next += 1; }
            let of = |i: usize| above.get(i).map_or(wide, |&one| one as i32);
            match self.step() {
                Step::Pass => at = of(next + 1),
                Step::Down(by) => {
                    let to = (of(next) + by).clamp(at.max(0), wide);
                    if to < wide || black { self.row.push(to as u32); }
                    (at, black) = (to, !black);
                }
                Step::Across => {
                    let from = at.max(0) as usize;
                    let Some(first) = self.run(black) else { return false };
                    let Some(second) = self.run(!black) else { return false };
                    let one = (from + first).min(wide as usize);
                    let two = (one + second).min(wide as usize);
                    self.row.push(one as u32);
                    self.row.push(two as u32);
                    at = two as i32;
                }
                Step::Bad => return false,
            }
            if self.row.len() > wide as usize + 8 { return false; }
        }
        true
    }

    /// Reads the next row into `row`; false: there is no more.
    pub fn next(&mut self) -> bool {
        if self.over { return false; }
        if !self.started {
            self.started = true;
            if self.mark() { self.way.marked = true; }
            if self.way.k > 0 { self.flat = self.look(1) == 1; self.at += 1; }
        }
        // Two marks one after another end all rows, by the one above; six, each by itself.
        if self.way.k < 0 && self.way.ended && self.look(12) == 1 { self.over = true; return false; }
        if self.is_over() { self.over = true; return false; }
        let whole = if self.flat { self.alone() } else { self.below() };
        // A run of no dots changes no colour.
        if self.row.windows(2).any(|two| two[0] == two[1]) {
            let mut row: Vec<u32> = Vec::with_capacity(self.row.len());
            for &at in &self.row { if row.last() == Some(&at) { row.pop(); } else { row.push(at); } }
            self.row = row;
        }
        if self.way.k < 0 {
            if whole { if self.way.aligned { self.align(); } } else { self.over = true; }
            return whole || !self.row.is_empty();
        }
        // After what cannot be read the next mark is looked for.
        if !whole { while !self.is_over() && self.look(12) != 1 { self.at += 1; } }
        // Without marks what fills up a byte is not taken for the beginning of one.
        if self.way.aligned && !self.way.marked { self.align(); }
        let mut marks = 0;
        while self.mark() {
            marks += 1;
            if self.way.k > 0 { self.flat = self.look(1) == 1; self.at += 1; }
            if marks > 1 { self.over = true; break; }
        }
        if marks == 0 && self.way.aligned { self.align(); }
        if marks == 0 && self.way.k > 0 { self.flat = self.look(1) == 1; self.at += 1; }
        true
    }

    /// Goes past the mark at the end of all, if it is there; how many bytes were read.
    pub fn end(&mut self) -> usize { if self.look(12) == 1 { self.at += 12; if self.look(12) == 1 { self.at += 12; } } self.at.div_ceil(8).min(self.data.len()) }

    /// The last row as bits, 1 where it is black.
    pub fn bits(&self, out: &mut [u8]) { out.fill(0); for run in self.row.chunks(2) { fill(out, run[0] as usize, run.get(1).map_or(self.way.columns, |&to| to as usize)); } }
}

/// Sets bits of a row from one to before another.
pub fn fill(out: &mut [u8], from: usize, to: usize) {
    let to = to.min(out.len() * 8);
    if from >= to { return; }
    let (first, last) = (from / 8, (to - 1) / 8);
    let (left, right) = (0xFF >> (from % 8), 0xFFu8 << (7 - (to - 1) % 8));
    if first == last { out[first] |= left & right; return; }
    out[first] |= left;
    out[first + 1..last].fill(0xFF);
    out[last] |= right;
}
