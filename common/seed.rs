// The loader's random seed (100000-KRN-0279): from the firmware's random protocol, the device tree's rng-seed and a seed
// file on the boot volume that is renewed before it is used. Free of UEFI and of any hash, which the caller gives, so
// the host tests (tests/random_host.rs) check the one policy.

/// The seed file, in the slots' directory, and its size: 32 bytes the image script writes and the loader renews.
pub const FILE: &str = "MIND\\RANDOM";
pub const LEN: usize = 32;

/// BootInfo.random_source: which sources went into the seed (0: none, and the kernel's generator stays unseeded).
pub const FROM_EFI_RNG: u32 = 1;
pub const FROM_TREE: u32 = 2;
pub const FROM_FILE: u32 = 4;

/// A hash of the parts, in order: SHA-256 in the loader.
pub type Hash<'a> = &'a dyn Fn(&[&[u8]]) -> [u8; 32];

const THIS: &[u8] = b"MIND RANDOM SEED: THIS BOOT";
const NEXT: &[u8] = b"MIND RANDOM SEED: THE NEXT BOOT";
const ALL: &[u8] = b"MIND RANDOM SEED: COMBINED";

/// What became of the seed file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum File {
    /// No file: a volume without slots, or an image written without one.
    Absent,
    /// Not 32 bytes: left as it is and not used.
    Malformed,
    /// The next seed was written and read back the same: this boot's part is used.
    Renewed,
    /// The write or its reading back failed: the file's seed is not used, as the next boot could use it again.
    NotRenewed(&'static str),
}

impl File {
    pub fn name(self) -> &'static str {
        match self { File::Absent => "NO SEED FILE", File::Malformed => "THE SEED FILE NOT 32 BYTES: NOT USED", File::Renewed => "THE SEED FILE, RENEWED", File::NotRenewed(_) => "THE SEED FILE NOT RENEWED: NOT USED" }
    }
}

/// This boot's part of the file's seed and the next boot's file, apart by their labels; `fresh` (the other sources and
/// the counter) goes into both, so a file read off the card does not tell the next one when the firmware gave bytes.
pub fn split(hash: Hash, old: &[u8; LEN], fresh: &[u8]) -> ([u8; 32], [u8; 32]) {
    (hash(&[THIS, old, fresh]), hash(&[NEXT, old, fresh]))
}

/// The file's part: renewed first, used only when the new file reads back as written.
pub fn from_file(hash: Hash, old: Option<&[u8]>, fresh: &[u8], write: &mut dyn FnMut(&[u8; LEN]) -> Result<(), &'static str>,
                 read_back: &mut dyn FnMut() -> Option<[u8; LEN]>) -> (Option<[u8; 32]>, File) {
    let Some(old) = old else { return (None, File::Absent) };
    let Ok(old) = <[u8; LEN]>::try_from(old) else { return (None, File::Malformed) };
    let (this, next) = split(hash, &old, fresh);
    if let Err(why) = write(&next) { return (None, File::NotRenewed(why)); }
    if read_back() != Some(next) { return (None, File::NotRenewed("read back otherwise")); }
    (Some(this), File::Renewed)
}

/// The seed handed over: every source's bytes and the file's part, hashed together; None when no source gave any.
pub fn combine(hash: Hash, efi_rng: Option<&[u8]>, tree: Option<&[u8]>, file: Option<&[u8; 32]>, counter: u64) -> Option<([u8; 32], u32)> {
    let source = efi_rng.map_or(0, |_| FROM_EFI_RNG) | tree.map_or(0, |_| FROM_TREE) | file.map_or(0, |_| FROM_FILE);
    if source == 0 { return None; }
    let tag = source.to_le_bytes();
    Some((hash(&[ALL, &tag, efi_rng.unwrap_or(&[]), tree.unwrap_or(&[]), file.map_or(&[][..], |f| &f[..]), &counter.to_le_bytes()]), source))
}

/// The sources' names, in order.
pub fn names(source: u32) -> impl Iterator<Item = &'static str> {
    [(FROM_EFI_RNG, "EFI_RNG_PROTOCOL"), (FROM_TREE, "THE TREE'S rng-seed"), (FROM_FILE, "THE SEED FILE")].into_iter().filter(move |(bit, _)| source & bit != 0).map(|(_, name)| name)
}

/// The kernel's line on its generator's seed.
pub fn describe(source: u32, out: &mut dyn core::fmt::Write) -> core::fmt::Result {
    if source == 0 { return out.write_str("MIND CORE KERNEL: RANDOM: NO SEED FROM THE LOADER: SYSCALL_RANDOM REFUSES\n"); }
    out.write_str("MIND CORE KERNEL: RANDOM: SEEDED FROM")?;
    for (i, name) in names(source).enumerate() { write!(out, "{}{}", if i == 0 { " " } else { ", " }, name)?; }
    out.write_str("\n")
}
