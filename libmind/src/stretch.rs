//! Sound played faster or slower at its own pitch (269-APP-0271), for speech: pieces of it are laid one after another,
//! nearer together or farther apart than they were, each where its waveform best goes on from the one before, and faded
//! into it (WSOLA: Verhelst and Hermans, "Waveform similarity overlap-add", ICASSP 1993). Integers only; no system calls:
//! tests/stretch_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The speeds taken, in per cent.
pub const SLOWEST: u32 = 50;
pub const FASTEST: u32 = 200;
/// What a key goes faster or slower by.
const STEP: u32 = 25;
/// Milliseconds of a piece, of the fade between two, and of the search for the best place of the next: a period of the
/// lowest voice (70 Hz) fits the search.
const PIECE_MS: usize = 40;
const FADE_MS: usize = 10;
const SEARCH_MS: usize = 15;
/// The search compares every so many frames first, then every frame about the best place found.
const COARSE: usize = 6;

/// Interleaved left and right in, the same out, `percent` times as fast.
pub struct Stretch {
    percent: u32, piece: usize, fade: usize, search: usize,
    // The sound not used up yet, the frame of the input it begins at, and where the next piece is looked for, in
    // hundredths of a frame.
    held: Vec<i16>, base: u64, next: u64,
    // What followed the last piece in the input, which the next one fades in over, and the frame it began at.
    tail: Vec<i16>, follows: u64,
}

impl Stretch {
    pub fn new(rate: u32, percent: u32) -> Self {
        let frames = |ms: usize| rate as usize * ms / 1000;
        Self { percent: percent.clamp(SLOWEST, FASTEST), piece: frames(PIECE_MS), fade: frames(FADE_MS).max(1), search: frames(SEARCH_MS), held: Vec::new(), base: 0, next: 0, tail: Vec::new(), follows: 0 }
    }

    pub fn percent(&self) -> u32 { self.percent }

    /// The speed from the next piece on.
    pub fn set(&mut self, percent: u32) { self.percent = percent.clamp(SLOWEST, FASTEST); }

    /// The input's frame that is heard next, to within the search.
    pub fn position(&self) -> u64 { self.next / 100 }

    /// Forgets the sound held: the next begins at the input's frame `at`.
    pub fn seek(&mut self, at: u64) { self.held.clear(); self.tail.clear(); (self.base, self.next) = (at, at * 100); }

    /// More of the input, and what can be made of it so far into `out`.
    pub fn take(&mut self, samples: &[i16], out: &mut Vec<i16>) {
        self.held.extend_from_slice(&samples[..samples.len() & !1]);
        while self.step(out) {}
    }

    /// The input has ended: what is left of it, less than a piece, a search and a fade (65 ms), as it is.
    pub fn finish(&mut self, out: &mut Vec<i16>) {
        let from = ((self.next / 100).saturating_sub(self.base) as usize).min(self.held.len() / 2);
        let end = self.held.len() / 2;
        let rest = self.held[self.best(from, end) * 2..].to_vec();
        self.lay(&rest, out);
        self.seek(self.base + end as u64);
    }

    // One piece, if all it may need is there.
    fn step(&mut self, out: &mut Vec<i16>) -> bool {
        let from = (self.next / 100).saturating_sub(self.base) as usize;
        let have = self.held.len() / 2;
        if have < from + self.search + self.piece + self.fade { return false; }
        let at = self.best(from, have);
        let piece = self.held[at * 2..(at + self.piece) * 2].to_vec();
        self.lay(&piece, out);
        let end = at + self.piece;
        self.tail.clear();
        self.tail.extend_from_slice(&self.held[end * 2..(end + self.fade) * 2]);
        self.follows = self.base + end as u64;
        // At its own speed the next piece follows this one, frame for frame; else it is looked for from where this one was.
        self.next = if self.percent == 100 { self.follows * 100 } else { self.next + self.piece as u64 * self.percent as u64 };
        let used = ((self.next / 100 - self.base) as usize).min(have);
        self.held.drain(..used * 2);
        self.base += used as u64;
        true
    }

    // `piece` into the output, faded in over what followed the last one.
    fn lay(&mut self, piece: &[i16], out: &mut Vec<i16>) {
        let fade = self.tail.len().min(piece.len()) / 2;
        for i in 0..fade {
            for c in 0..2 {
                let (old, new) = (self.tail[i * 2 + c] as i32, piece[i * 2 + c] as i32);
                out.push((old + (new - old) * i as i32 / fade as i32) as i16);
            }
        }
        out.extend_from_slice(&piece[fade * 2..]);
    }

    // The frame from `from` on, within the search, whose sound is most like what followed the last piece.
    fn best(&self, from: usize, have: usize) -> usize {
        let last = (from + self.search).min(have.saturating_sub(self.fade));
        if self.tail.is_empty() || last <= from || self.base + from as u64 == self.follows { return from; }
        let like = |at: usize, step: usize| -> i64 {
            let (mut both, mut own) = (0i64, 1i64);
            // Each side by itself: in their sum what is opposite in them would be lost.
            for (tail, held) in self.tail.chunks_exact(2).zip(self.held[at * 2..].chunks_exact(2)).step_by(step) {
                for side in 0..2 {
                    let (t, s) = (tail[side] as i64, held[side] as i64);
                    both += t * s;
                    own += s * s;
                }
            }
            // The correlation by the loudness there, so that a louder place is not taken for a likelier one.
            (both as i128 * 256 / root(own as u64) as i128) as i64
        };
        let pick = |places: &mut dyn Iterator<Item = usize>, step: usize| places.map(|at| (like(at, step), at)).fold((i64::MIN, from), |best, one| if one.0 > best.0 { one } else { best }).1;
        let near = pick(&mut (from..=last).step_by(COARSE), COARSE);
        pick(&mut (near.saturating_sub(COARSE).max(from)..=(near + COARSE).min(last)), 1)
    }
}

/// The next speed a key asks for, in per cent.
pub fn step(percent: u32, faster: bool) -> u32 { if faster { percent + STEP } else { percent.saturating_sub(STEP) }.clamp(SLOWEST, FASTEST) }

/// Per cent as times: `1`, `1.25`, `0.5`.
pub fn times(percent: u32) -> String {
    let text = format!("{}.{:02}", percent / 100, percent % 100);
    String::from(text.trim_end_matches('0').trim_end_matches('.'))
}

fn root(n: u64) -> u64 { let mut x = n.max(1); let mut y = x.div_ceil(2); while y < x { x = y; y = (x + n / x) / 2; } x }
