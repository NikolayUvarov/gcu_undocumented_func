//! The arithmetic decoder that JBIG2 and JPEG 2000 share (ITU-T T.88, Annex E; T.800, Annex C): bits by how likely each is.

// How likely the rarer of two values is, and where to go from a state after the likely and the rare one; a mark: the likely
// value changes.
const STATES: [(u16, u8, u8, bool); 47] = [
    (0x5601, 1, 1, true), (0x3401, 2, 6, false), (0x1801, 3, 9, false), (0x0AC1, 4, 12, false), (0x0521, 5, 29, false), (0x0221, 38, 33, false), (0x5601, 7, 6, true), (0x5401, 8, 14, false),
    (0x4801, 9, 14, false), (0x3801, 10, 14, false), (0x3001, 11, 17, false), (0x2401, 12, 18, false), (0x1C01, 13, 20, false), (0x1601, 29, 21, false), (0x5601, 15, 14, true), (0x5401, 16, 14, false),
    (0x5101, 17, 15, false), (0x4801, 18, 16, false), (0x3801, 19, 17, false), (0x3401, 20, 18, false), (0x3001, 21, 19, false), (0x2801, 22, 19, false), (0x2401, 23, 20, false), (0x2201, 24, 21, false),
    (0x1C01, 25, 22, false), (0x1801, 26, 23, false), (0x1601, 27, 24, false), (0x1401, 28, 25, false), (0x1201, 29, 26, false), (0x1101, 30, 27, false), (0x0AC1, 31, 28, false), (0x09C1, 32, 29, false),
    (0x08A1, 33, 30, false), (0x0521, 34, 31, false), (0x0441, 35, 32, false), (0x02A1, 36, 33, false), (0x0221, 37, 34, false), (0x0141, 38, 35, false), (0x0111, 39, 36, false), (0x0085, 40, 37, false),
    (0x0049, 41, 38, false), (0x0025, 42, 39, false), (0x0015, 43, 40, false), (0x0009, 44, 41, false), (0x0005, 45, 42, false), (0x0001, 45, 43, false), (0x5601, 46, 46, false),
];

// A state with the value that is likely in it: how likely the rare one is, and the two next ones.
const NEXT: [(u32, u8, u8); 94] = {
    let mut all = [(0, 0, 0); 94];
    let mut i = 0;
    while i < 94 {
        let (rare, after, other, turns) = STATES[i / 2];
        let value = (i % 2) as u8;
        all[i] = (rare as u32, after * 2 + value, other * 2 + if turns { 1 - value } else { value });
        i += 1;
    }
    all
};

pub struct Mq<'a> { data: &'a [u8], at: usize, code: u32, wide: u32, left: u32 }

impl<'a> Mq<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let mut own = Self { data, at: 0, code: (data.first().copied().unwrap_or(0xFF) as u32) << 16, wide: 0x8000, left: 0 };
        own.byte();
        own.code <<= 7;
        own.left -= 7;
        own
    }

    fn byte(&mut self) {
        let of = |i: usize| self.data.get(i).copied().unwrap_or(0xFF) as u32;
        if of(self.at) == 0xFF {
            // After FF a byte above 8F is a mark: from there on ones come.
            if of(self.at + 1) > 0x8F { self.code += 0xFF00; self.left = 8; } else { self.at += 1; self.code += of(self.at) << 9; self.left = 7; }
        } else { self.at += 1; self.code += of(self.at) << 8; self.left = 8; }
    }

    fn shift(&mut self) {
        loop {
            if self.left == 0 { self.byte(); }
            self.wide <<= 1;
            self.code <<= 1;
            self.left -= 1;
            if self.wide & 0x8000 != 0 { return; }
        }
    }

    /// The next bit, by what was seen before it in the same surroundings.
    #[inline]
    pub fn bit(&mut self, seen: &mut u8) -> u32 {
        let (rare, after, other) = NEXT[*seen as usize];
        let likely = *seen as u32 & 1;
        self.wide -= rare;
        if self.code >> 16 >= rare {
            self.code -= rare << 16;
            if self.wide & 0x8000 != 0 { return likely; }
            let bit = if self.wide < rare { *seen = other; 1 - likely } else { *seen = after; likely };
            self.shift();
            bit
        } else {
            let bit = if self.wide < rare { *seen = after; likely } else { *seen = other; 1 - likely };
            self.wide = rare;
            self.shift();
            bit
        }
    }
}
