//! Where a video is (267-APP-0283): it goes on by the machine's clock, kept in what the sound's device says has been heard,
//! which it tells a buffer at a time. No system calls: tested on the host by tests/gallery_host.rs.

/// The place it stood at, in microseconds from the video's start, and when it went on from there; None: it stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock { at: u64, since: Option<u64> }

impl Clock {
    /// Stands at a place.
    pub fn stand(at: u64) -> Self { Self { at, since: None } }
    /// Goes on from where it is, at the machine's time `now` in nanoseconds.
    pub fn go(&mut self, now: u64) { self.at = self.place(now); self.since = Some(now); }
    pub fn stop(&mut self, now: u64) { *self = Self::stand(self.place(now)); }
    pub fn goes(&self) -> bool { self.since.is_some() }

    pub fn place(&self, now: u64) -> u64 { self.at + self.since.map_or(0, |since| now.saturating_sub(since) / 1000) }

    /// The device has played the sound up to `heard` and is in the `buffer` microseconds after it: the place is among them.
    pub fn keep(&mut self, now: u64, heard: u64, buffer: u64) {
        let place = self.place(now);
        let kept = place.clamp(heard, heard + buffer);
        if self.goes() && kept != place { *self = Self { at: kept, since: Some(now) }; }
    }
}
