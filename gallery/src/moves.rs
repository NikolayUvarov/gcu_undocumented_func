//! When the pictures of a moving GIF or WebP follow one another (267-APP-0389): each stays as long as its file says, and after the
//! last one the first comes again, as often as the file says. No system calls: tested on the host by tests/gallery_host.rs.

/// Which picture of how many is shown, from 0, and when the next one is due, in the caller's milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moves { pub at: usize, pub of: usize, /** How often all are shown after the first time, and how often still; none: for ever. */ again: Option<u32>, left: Option<u32>, /** None: it stands. */ due: Option<u64> }

impl Moves {
    /// The first of `of` pictures stands. `repeats` is what `mind::moving::count` says.
    pub fn new(of: usize, repeats: Option<u16>) -> Self {
        let again = repeats.map_or(Some(0), |times| (times > 0).then_some(times.into()));
        Self { at: 0, of: of.max(1), again, left: again, due: None }
    }

    /// How often all are shown; none: for ever.
    pub fn times(&self) -> Option<u32> { self.again.map(|again| again + 1) }
    pub fn goes(&self) -> bool { self.due.is_some() }
    /// All were shown as often as the file says.
    pub fn over(&self) -> bool { !self.goes() && self.left == Some(0) && self.at + 1 == self.of }

    /// The picture shown stays for `pause` more, and the others follow; from the first at once if all were shown.
    pub fn go(&mut self, now: u64, pause: u32) {
        let over = self.over();
        if over { self.left = self.times(); }
        self.due = Some(now + if over { 0 } else { pause.into() });
    }
    pub fn stop(&mut self) { self.due = None; }

    /// The picture that is due, if one is; after the last time the last one stays, and it stands.
    pub fn next(&mut self, now: u64) -> Option<usize> {
        self.due.filter(|&due| now >= due)?;
        // The rest of it could not be read.
        if self.of == 1 { self.stop(); return None; }
        if self.at + 1 < self.of { return Some(self.at + 1); }
        if self.left == Some(0) { self.stop(); return None; }
        Some(0)
    }

    /// The picture `at` is shown for `pause`, from when it was due if that is not long ago.
    pub fn shown(&mut self, at: usize, now: u64, pause: u32) {
        if let Some(due) = self.due {
            if at == 0 { self.left = self.left.map(|left| left.saturating_sub(1)); }
            let pause = u64::from(pause);
            self.due = Some(if due + pause > now { due + pause } else { now + pause });
        }
        self.at = at.min(self.of - 1);
    }

    /// The pictures from `of` on cannot be read: they are as if they were not there.
    pub fn ends(&mut self, of: usize) { self.of = of.max(1); self.at = self.at.min(self.of - 1); }

    /// It stands from now on; the picture so many further on or back, round the ends.
    pub fn step(&mut self, by: isize) -> usize {
        self.stop();
        (self.at as isize + by).rem_euclid(self.of as isize) as usize
    }

    /// The milliseconds until the next one is due; none while it stands.
    pub fn wait(&self, now: u64) -> Option<u64> { self.due.map(|due| due.saturating_sub(now)) }
}
