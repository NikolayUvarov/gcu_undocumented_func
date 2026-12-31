//! A program's `.mind_request` note (`mind::request!`): `MINDREQ2`, two words of flags and a memory quota (100005-KRN-0416).

/// The note's magic.
pub const REQUEST_MAGIC: &[u8; 8] = b"MINDREQ2";
/// The note before the second word (100005-KRN-0416): the loader refuses a program that has it, naming it.
pub const REQUEST_MAGIC_OLD: &[u8; 8] = b"MINDREQ1";
/// The note's size: the magic, the flags, the memory quota in MiB and the second word, little-endian.
pub const REQUEST_NOTE: usize = 20;

/// A flag of the second word of requests (100005-KRN-0416), a type apart from the first word's `REQUEST_*`, so that one
/// word's flag cannot be written into the other: `mind::request!(REQUEST_WINDOW, more: more::BENCH)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct More(pub u32);

impl More {
    pub const NONE: More = More(0);
    /// Both flags.
    pub const fn and(self, other: More) -> More { More(self.0 | other.0) }
    /// Whether the second word `raw` (`loader::inspect_more_requests`) has this flag.
    pub const fn in_word(self, raw: u32) -> bool { raw & self.0 == self.0 && self.0 != 0 }
}

/// The second word's flags (100005-KRN-0416).
pub mod more {
    use super::More;
    /// A copy of the shell's `effector_gw` client badged `BADGE_BENCH` in SLOT_BENCH: Effector's bench lines (100005-KRN-0416, for 100005-APP-0213).
    pub const BENCH: More = More(1);
    /// The audio gateway's client that captures sound, badged `BADGE_CAPTURE`, in SLOT_MICROPHONE (205-KRN-0429): the shell
    /// lends it, as it lends the camera, and the compositor shows the microphone mark while a capture is open.
    pub const MICROPHONE: More = More(2);
    /// One worker of itself (`process::start_worker`), from the loader, out of the program's own memory quota and with what
    /// the program hands it alone: for the parsing of what comes from outside (000-KRN-0448). The owner's line in
    /// data/memory.conf gives one per CPU instead.
    pub const WORKER: More = More(4);
}

/// Contents of the `.mind_request` section: magic, flags, memory quota, the second word (`REQUEST_NOTE` bytes).
pub const fn request_note(flags: u32, memory_mib: u32, more: More) -> [u8; REQUEST_NOTE] {
    let (f, m, w) = (flags.to_le_bytes(), memory_mib.to_le_bytes(), more.0.to_le_bytes());
    let g = REQUEST_MAGIC;
    [g[0], g[1], g[2], g[3], g[4], g[5], g[6], g[7], f[0], f[1], f[2], f[3], m[0], m[1], m[2], m[3], w[0], w[1], w[2], w[3]]
}

/// A `.mind_request` section's contents read: (flags, MiB, second word); an older or other note is refused, named.
pub fn read_request_note(note: &[u8]) -> Result<(u32, u32, u32), &'static str> {
    if note.starts_with(REQUEST_MAGIC_OLD) { return Err("A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN"); }
    if note.len() < REQUEST_NOTE || &note[..8] != REQUEST_MAGIC { return Err("A REQUEST NOTE THAT IS NOT MINDREQ2"); }
    let word = |at: usize| u32::from_le_bytes([note[at], note[at + 1], note[at + 2], note[at + 3]]);
    Ok((word(8), word(12), word(16)))
}
