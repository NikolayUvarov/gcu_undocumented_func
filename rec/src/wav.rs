//! A recording's file (269-APP-0270): 16-bit PCM in a WAV whose header is completed when the recording stops. Until then
//! its lengths are `OPEN`, so a file a power cut or a crash left is told by its header and completed from its size at the
//! next start. No system calls: tests/rec_host.rs.

/// The header's bytes, before the sound.
pub const HEADER: usize = 44;
/// The lengths in the header while the file is being written: a reader takes the sound to the file's end.
pub const OPEN: u32 = u32::MAX;
/// The most sound one file may hold: FAT and WAV both count to 4 GiB.
pub const MOST: u64 = u32::MAX as u64 - 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format { pub rate: u32, pub channels: u16 }

impl Format {
    /// Bytes of one sample of every channel.
    pub fn frame(self) -> usize { self.channels as usize * 2 }
    /// Bytes of a second.
    pub fn second(self) -> u64 { self.rate as u64 * self.frame() as u64 }
}

/// The header of `sound` bytes; None: they are still being written.
pub fn header(format: Format, sound: Option<u32>) -> [u8; HEADER] {
    let mut h = [0; HEADER];
    let (all, data) = sound.map_or((OPEN, OPEN), |n| (n + HEADER as u32 - 8, n));
    h[..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&all.to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&format.channels.to_le_bytes());
    h[24..28].copy_from_slice(&format.rate.to_le_bytes());
    h[28..32].copy_from_slice(&(format.second() as u32).to_le_bytes());
    h[32..34].copy_from_slice(&(format.frame() as u16).to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..].copy_from_slice(&data.to_le_bytes());
    h
}

/// What a file with a recording's name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Completed: the frames in it.
    Whole(Format, u64),
    /// Its stop never came, or the header counts other than what is there: the frames to keep. In FLAC those its head
    /// says, 0 for none: a `rec` that found it still being written completed it too early.
    Cut(Format, u64),
    /// Cut before any sound was in it.
    Empty,
    /// Not written by `rec`: left as it is.
    Other,
}

/// What a file is, from its first bytes (`head`, as many as there are up to `HEADER`) and its size.
pub fn state(head: &[u8], size: u64) -> State {
    if size == 0 { return State::Empty; }
    let Some(head) = head.get(..HEADER) else { return State::Other };
    let half = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    let word = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let format = Format { rate: word(24), channels: half(22) };
    if !(1..=2).contains(&format.channels) || !(1..=192_000).contains(&format.rate) { return State::Other; }
    let data = word(40);
    // Every byte but the two lengths is as `header` writes it.
    if head != header(format, (data != OPEN).then_some(data).filter(|n| n.checked_add(HEADER as u32).is_some())) { return State::Other; }
    let there = (size - HEADER as u64).min(MOST);
    let frames = there / format.frame() as u64;
    if data as u64 == there { return State::Whole(format, frames); }
    if frames == 0 { State::Empty } else { State::Cut(format, frames) }
}
