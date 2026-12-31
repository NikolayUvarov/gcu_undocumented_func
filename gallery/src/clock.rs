//! Where a video is (267-APP-0283): it goes on by the machine's clock, kept in what the sound's device says has been heard,
//! which it tells a buffer at a time. No system calls: tested on the host by tests/gallery_host.rs.

/// The place it stood at, in microseconds from the video's start, and when it went on from there; None: it stands. Its
/// speed, in per cent of the machine's time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock { at: u64, since: Option<u64>, speed: u32 }

impl Clock {
    /// Stands at the start, at its own speed.
    pub fn new() -> Self { Self { at: 0, since: None, speed: 100 } }
    /// Stands at a place.
    pub fn stand(&mut self, at: u64) { (self.at, self.since) = (at, None); }
    pub fn speed(&self) -> u32 { self.speed }
    /// Another speed from where it stands.
    pub fn set(&mut self, percent: u32) { self.speed = percent; }
    /// How long it goes until the place is so many microseconds further, in the machine's.
    pub fn takes(&self, us: u64) -> u64 { us * 100 / self.speed as u64 }
    /// Goes on from where it is, at the machine's time `now` in nanoseconds.
    pub fn go(&mut self, now: u64) { self.at = self.place(now); self.since = Some(now); }
    pub fn stop(&mut self, now: u64) { self.stand(self.place(now)); }
    pub fn goes(&self) -> bool { self.since.is_some() }

    pub fn place(&self, now: u64) -> u64 { self.at + self.since.map_or(0, |since| now.saturating_sub(since) * self.speed as u64 / 100_000) }

    /// The device has played the sound up to `heard` and is in the `buffer` microseconds of the video after it: the place is
    /// among them.
    pub fn keep(&mut self, now: u64, heard: u64, buffer: u64) {
        let place = self.place(now);
        let kept = place.clamp(heard, heard + buffer);
        if self.goes() && kept != place { (self.at, self.since) = (kept, Some(now)); }
    }
}
