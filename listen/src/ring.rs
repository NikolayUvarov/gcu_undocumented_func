//! `listen`'s words and its recording's arithmetic (551-APP-0161): a time as `listen` takes it, how much of a recording
//! is kept when memory holds less than the whole, and the kept part put back in order. No system calls:
//! tests/listen_ring_host.rs.

/// The longest time `listen` takes, a day.
pub const TIME_MAX_S: usize = 24 * 60 * 60;

/// The most of a recording kept for its playback: ten minutes, less when memory holds less.
pub const KEEP_MAX_S: usize = 10 * 60;

/// A time in seconds: `12`, `90s`, `5m`; 1 s to a day.
pub fn time(word: &str) -> Option<usize> {
    let (digits, unit) = match word.as_bytes().last()? {
        b's' => (&word[..word.len() - 1], 1),
        b'm' => (&word[..word.len() - 1], 60),
        _ => (word, 1),
    };
    if digits.is_empty() || digits.len() > 6 || !digits.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let seconds = digits.parse::<usize>().ok()?.checked_mul(unit)?;
    (1..=TIME_MAX_S).contains(&seconds).then_some(seconds)
}

/// A time in words: `90 S`, `5 MIN`, `5 MIN 30 S`.
pub fn said(seconds: usize) -> alloc::string::String {
    match (seconds / 60, seconds % 60) {
        (0, s) => alloc::format!("{s} S"),
        (m, 0) => alloc::format!("{m} MIN"),
        (m, s) => alloc::format!("{m} MIN {s} S"),
    }
}

/// What a recording until a key keeps for its playback: its last minute.
pub const KEEP_UNTIL_KEY_S: usize = 60;

/// The samples a recording of `seconds` asks room for, at `per_second` samples a second: the whole of it, at most
/// `KEEP_MAX_S`; until a key (None), its last `KEEP_UNTIL_KEY_S`.
pub fn wanted(seconds: Option<usize>, per_second: usize) -> usize { seconds.unwrap_or(KEEP_UNTIL_KEY_S).min(KEEP_MAX_S) * per_second }

/// A ring of samples: what was written last, `capacity` of it at most.
pub struct Ring { pub capacity: usize, pub head: usize, pub written: u64 }

impl Ring {
    pub fn new(capacity: usize) -> Ring { Ring { capacity, head: 0, written: 0 } }
    /// `chunk` written into `buffer` (of `capacity` samples) after what was there, the oldest overwritten.
    pub fn write(&mut self, buffer: &mut [i16], chunk: &[i16]) {
        // All of it counts as written; of a chunk longer than the ring, its end alone stays.
        self.written += chunk.len() as u64;
        if self.capacity == 0 { return; }
        let chunk = &chunk[chunk.len().saturating_sub(self.capacity)..];
        let first = chunk.len().min(self.capacity - self.head);
        buffer[self.head..self.head + first].copy_from_slice(&chunk[..first]);
        buffer[..chunk.len() - first].copy_from_slice(&chunk[first..]);
        self.head = (self.head + chunk.len()) % self.capacity;
    }
    /// How many samples are kept: all written, or the ring's whole.
    pub fn kept(&self) -> usize { (self.written as usize).min(self.capacity) }
    /// Whether some of what was written is gone.
    pub fn lost(&self) -> bool { self.written > self.capacity as u64 }
    /// The kept samples in the order they came, from the buffer's start.
    pub fn in_order<'a>(&self, buffer: &'a mut [i16]) -> &'a [i16] {
        if self.lost() { buffer[..self.capacity].rotate_left(self.head); }
        &buffer[..self.kept()]
    }
}
