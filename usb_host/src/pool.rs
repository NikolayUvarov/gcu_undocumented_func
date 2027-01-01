//! The pages of an xHCI's DMA region that go to device contexts, rings and streams (000-DRV-0190): a bit for each free
//! one, more than a word holds. No system calls: tests/usb_isoch_host.rs.

const WORDS: usize = 3;
/// The pages a pool can name.
pub const MOST: usize = WORDS * 64;

#[derive(Clone, Copy)]
pub struct Pool([u64; WORDS]);

impl Pool {
    /// Pages `from` to `to` free, the others taken (`to` at most MOST).
    pub fn new(from: usize, to: usize) -> Self {
        let mut pool = Pool([0; WORDS]);
        for page in from..to.min(MOST) { pool.give(page); }
        pool
    }
    /// The first free page, taken.
    pub fn take(&mut self) -> Option<usize> {
        let word = self.0.iter().position(|&w| w != 0)?;
        let bit = self.0[word].trailing_zeros() as usize;
        self.0[word] &= !(1 << bit);
        Some(word * 64 + bit)
    }
    pub fn give(&mut self, page: usize) { if let Some(word) = self.0.get_mut(page / 64) { *word |= 1 << (page % 64); } }
    pub fn count(&self) -> usize { self.0.iter().map(|w| w.count_ones() as usize).sum() }
}
